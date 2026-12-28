//! The command-line program: runs input scripts to streams of game states, draws streams
//! as videos or PNG files, writes text traces, and examines the data files of the game.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use da_control::{Controller, trace};
use da_engine::{Command, GameState, Scene, generator};
use da_formats::daw::Container;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::profile::Profile;
use da_formats::szdd;
use da_formats::{GameData, GameKind};
use da_media::VideoWriter;
use da_render as render;
use da_render::RgbImage;
use da_script::InputScript;
use da_stream::{Format, ReadError, Reader, Writer, control};

mod action_report;
mod character_report;
mod puzzle_report;
mod resource_report;
mod world_report;
mod zone_report;
use zone_report::MarkColors;

const DATA_HELP: &str = "Writes PNG files and reports to check the decoded data:
  palette.png   the 256 colors, 16 for each row, index 0 at the top left
  startup.png   the start-up image
  tiles.png     all tiles, 32 for each row
  zones.png     all zones at quarter size, 20 for each row
  zones/        each zone at full size, as zone-NNN-kind-KK-NAME.png
  zones-marked/ the same zones with a red outline on each hotspot and a
                yellow outline on each character placement
  zones.txt     hotspots, character placements and tile lists of each zone
  items/        each tile that has a name, as TTTT-NAME.png
  characters/   the 24 frames of each character, 3 rows of 8, as CC-NAME.png
  characters.txt  the values of each character, and the sound list
  puzzles.txt   each puzzle with its name, item and texts
  actions.txt   the opcode table, then the scripts of each zone: conditions (if)
                and instructions (do), with readable opcode names
  names.txt     all names: tiles, zones, puzzles, actions";

const RUN_HELP: &str =
    "Runs an input script and writes the stream of game states: a header with the
start state, then one entry for each command (command, events, full state).

An input script is a text file. `#` starts a comment. Lines:
  seed 42        random seed of the game (optional, default 0)
  zone 8         start zone (optional, default 0)
  tick 140       tick length in milliseconds, 96 to 185 (optional, default 140)
  difficulty 50  difficulty, 1 to 100 (optional, default 50)
  weapon 449     equip the weapon whose item is tile 449 (optional)
  item 696       give the hero item 696 at the start (optional, one line per item)
  random c       random generator: c (default), splitmix, or sequence 5 0 32767
  12 right       hold Right for 12 ticks (also: up, down, left, up-left, up-right,
                 down-left, down-right, action, push, attack, map, cancel; join them
                 with +; - for nothing). New buttons count as pressed, missing ones as
                 released
  drop 696       drop item 696 on the hero before the next tick
  press up       press Up before the next tick
  release up     release Up before the next tick
  press other    a key that gives no button goes down before the next tick
  release other  it goes up: as any key up in the original, this ends the walk
  mouse move 140 96
                 a mouse message before the next tick (move, left-down, left-up or
                 right-down) at a pixel of the play area (the view of 288 × 288
                 pixels; 0 0 is its top left corner)

The stream format is --format, or else the extension of --output (.jsonl, .binpb,
.pb), or else JSON Lines. The schema is crates/da-stream/proto/da/stream/v1/stream.proto.";

const SERVE_HELP: &str =
    "Keeps a live game and answers requests: one request on each line of standard
input, one response on each line of standard output, in the same order. The messages
are those of crates/da-stream/proto/da/control/v1/control.proto, as JSON Lines
(protobuf JSON mapping) or, with --format protobuf, as length-delimited protobuf.

Examples of JSON requests:
  {\"id\": 1, \"newGame\": \"zone 69\\nitem 1038\\n\"}
  {\"id\": 2, \"apply\": {\"script\": \"4 up\\ndrop 1038\\n\", \"eventsOnly\": true}}
  {\"id\": 3, \"getState\": {}}
  {\"id\": 4, \"picture\": {\"statusBar\": true}}";

const STREAM_INPUT_HELP: &str =
    "The stream file, or - for standard input. Its format is --format, or else its
extension (.jsonl, .binpb, .pb), or else JSON Lines.";

const ATLAS_COLUMNS: usize = 32;
const SWATCH_SIZE: usize = 16;
const PALETTE_COLUMNS: usize = 16;
const OVERVIEW_COLUMNS: usize = 20;
const OVERVIEW_SCALE: usize = 4;
/// Space between zones on the overview sheet, filled with palette index 0.
const OVERVIEW_GAP: usize = 4;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

#[derive(Parser)]
#[command(name = "da-cli", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

/// The two data files of the game. They can be packed (SZDD, for example `desktop.da_`)
/// or unpacked.
#[derive(Args)]
struct GameFiles {
    /// The data file, `desktop.daw`, `desktop.da_` or `yodesk.dta`.
    daw: PathBuf,
    /// The program, `deskadv.exe`, `deskadv.ex_` or `yodesk.exe`.
    exe: PathBuf,
}

#[derive(Subcommand)]
enum Commands {
    /// Runs an input script and writes the stream of game states.
    #[command(long_about = RUN_HELP)]
    Run {
        #[command(flatten)]
        game: GameFiles,
        /// The input script.
        script: PathBuf,
        /// The stream file. Without it, the stream goes to standard output.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// jsonl or protobuf.
        #[arg(long)]
        format: Option<Format>,
    },
    /// Draws a stream of game states as a video or as PNG files, one picture for the
    /// start and one for each tick.
    Render {
        #[command(flatten)]
        game: GameFiles,
        #[arg(long_help = STREAM_INPUT_HELP)]
        stream: PathBuf,
        /// jsonl or protobuf.
        #[arg(long)]
        format: Option<Format>,
        /// Write an AV1 video in an MP4 file, at game speed (needs ffmpeg with SVT-AV1).
        #[arg(long, required_unless_present = "png")]
        video: Option<PathBuf>,
        /// Write one PNG file for each picture into this folder, as tick-NNNNNN.png.
        #[arg(long)]
        png: Option<PathBuf>,
        /// Leave out the status bar below the zone (tick, input, zone, hero, health).
        #[arg(long)]
        no_status: bool,
    },
    /// Writes the text trace of a stream to standard output: one line for the start and
    /// one for each command, with the state after it and the events.
    Trace {
        #[arg(long_help = STREAM_INPUT_HELP)]
        stream: PathBuf,
        /// jsonl or protobuf.
        #[arg(long)]
        format: Option<Format>,
    },
    /// Keeps a live game and answers requests on standard input and output.
    #[command(long_about = SERVE_HELP)]
    Serve {
        #[command(flatten)]
        game: GameFiles,
        /// jsonl (default) or protobuf.
        #[arg(long, default_value = "jsonl")]
        format: Format,
    },
    /// Writes an input script with random buttons and timing to standard output. The same
    /// seed always gives the same script.
    RandomInput {
        seed: u64,
        ticks: u32,
        #[arg(default_value_t = 0)]
        zone: u16,
    },
    /// Expands packed (SZDD) files into a folder.
    Expand {
        output_dir: PathBuf,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Lists the sections of a data file.
    Sections { daw: PathBuf },
    /// Writes the menus, dialogs and strings of the program to standard output, with
    /// their command and string numbers.
    Resources {
        /// The program, `deskadv.exe`, `deskadv.ex_` or `yodesk.exe`.
        exe: PathBuf,
    },
    /// Generates a world as the original game does, and writes its plan, cells and gate
    /// puzzles to standard output. When a seed fails, the next seed is tried, as the
    /// original takes a new seed after a fail.
    World {
        #[command(flatten)]
        game: GameFiles,
        /// The first seed.
        #[arg(long, default_value_t = 1)]
        seed: i32,
        /// 1 is the smallest world, 3 the largest (`WorldSize` in `DESKADV.INI`).
        #[arg(long, default_value_t = 2)]
        size: u16,
        /// The games that the player won (`Count` in `DESKADV.INI`).
        #[arg(long, default_value_t = 0)]
        games_won: u16,
        /// A `DESKADV.INI` file: the world starts from the history in it. Without it, the
        /// history is empty.
        #[arg(long)]
        history: Option<PathBuf>,
        /// Yoda Stories: the planet, 1 to 3.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..=3))]
        planet: u16,
    },
    /// Writes PNG files and reports to check the decoded data.
    #[command(long_about = DATA_HELP)]
    Data {
        #[command(flatten)]
        game: GameFiles,
        output_dir: PathBuf,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Commands::Run {
            game,
            script,
            output,
            format,
        } => run(&game, &script, output.as_deref(), format),
        Commands::Render {
            game,
            stream,
            format,
            video,
            png,
            no_status,
        } => render_stream(
            &game,
            &stream,
            format,
            video.as_deref(),
            png.as_deref(),
            !no_status,
        ),
        Commands::Trace { stream, format } => trace_stream(&stream, format),
        Commands::Serve { game, format } => serve(&game, format),
        Commands::RandomInput { seed, ticks, zone } => {
            print!("{}", InputScript::random(seed, zone, ticks));
            Ok(())
        }
        Commands::Expand { output_dir, files } => expand(&output_dir, &files),
        Commands::Sections { daw } => sections(&daw),
        Commands::Resources { exe } => resources(&exe),
        Commands::World {
            game,
            seed,
            size,
            games_won,
            history,
            planet,
        } => world(&game, seed, size, games_won, history.as_deref(), planet),
        Commands::Data { game, output_dir } => export_data(&game, &output_dir),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("da-cli: {error}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    Ok(fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?)
}

fn load_game(files: &GameFiles) -> Result<GameData> {
    Ok(GameData::from_bytes(
        &read(&files.daw)?,
        &read(&files.exe)?,
    )?)
}

/// `format`, or else the format of the file extension, or else JSON Lines.
fn stream_format(format: Option<Format>, path: Option<&Path>) -> Format {
    format
        .or_else(|| path.and_then(Format::from_path))
        .unwrap_or(Format::JsonLines)
}

fn run(
    files: &GameFiles,
    script_path: &Path,
    output: Option<&Path>,
    format: Option<Format>,
) -> Result<()> {
    let game = load_game(files)?;
    let text = fs::read_to_string(script_path)
        .map_err(|error| format!("{}: {error}", script_path.display()))?;
    let script =
        InputScript::parse(&text).map_err(|error| format!("{}: {error}", script_path.display()))?;
    let start = script.start(&game).ok_or_else(|| match script.weapon {
        Some(item) => format!(
            "cannot start in zone {}, or no weapon has item {item}",
            script.zone
        ),
        None => format!("cannot start in zone {}", script.zone),
    })?;
    let format = stream_format(format, output);
    let sink: Box<dyn Write> = match output {
        Some(path) => Box::new(File::create(path)?),
        None => Box::new(io::stdout().lock()),
    };
    let mut writer = Writer::new(format, BufWriter::new(sink), &start)?;
    let mut state = start;
    for command in script.commands() {
        let outcome = state.apply(&game, command);
        writer.write(&outcome)?;
        state = outcome.state;
    }
    writer.finish()?;
    Ok(())
}

fn open_stream(path: &Path, format: Option<Format>) -> Result<Reader<Box<dyn BufRead>>> {
    let (input, file): (Box<dyn BufRead>, Option<&Path>) = if path == Path::new("-") {
        (Box::new(io::stdin().lock()), None)
    } else {
        let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        (Box::new(BufReader::new(file)), Some(path))
    };
    Ok(Reader::new(stream_format(format, file), input)?)
}

fn render_stream(
    files: &GameFiles,
    stream: &Path,
    format: Option<Format>,
    video_path: Option<&Path>,
    png_dir: Option<&Path>,
    status: bool,
) -> Result<()> {
    let game = load_game(files)?;
    let mut reader = open_stream(stream, format)?;
    let start = reader.start().clone();
    let picture = |state: &GameState, command: Command| -> Result<RgbImage> {
        let scene = Scene::new(&game, state);
        Ok(if status {
            render::frame_with_status(&game, &scene, command)?
        } else {
            RgbImage::from_indexed(
                &render::frame(&game, &scene)?,
                &render::scene_palette(&game, &scene),
            )
        })
    };
    if let Some(dir) = png_dir {
        fs::create_dir_all(dir)?;
    }
    let tick_time = da_engine::timer::usual_tick_time(start.tick_length());
    let mut video: Option<VideoWriter> = None;
    let mut pictures = 0;
    let mut show = |state: &GameState, command: Command, name: String| -> Result<()> {
        let image = picture(state, command)?;
        if let Some(path) = video_path {
            if video.is_none() {
                video = Some(VideoWriter::create(
                    path,
                    image.width,
                    image.height,
                    tick_time,
                )?);
            }
            if let Some(video) = &mut video {
                video.push(&image)?;
            }
        }
        if let Some(dir) = png_dir {
            da_media::write_rgb_png(&dir.join(name), &image)?;
        }
        pictures += 1;
        Ok(())
    };
    let tick_name = |state: &GameState| format!("tick-{:06}.png", state.tick);
    show(
        &start,
        Command::Tick(da_engine::Buttons::NONE),
        tick_name(&start),
    )?;
    for outcome in reader.by_ref() {
        let outcome = outcome?;
        let mut wait_pictures = 0;
        for event in &outcome.events {
            if let da_engine::Event::Wait { time, state } = event {
                // A wait shows its state for its time, in pictures of one tick time.
                let tick = tick_time.as_nanos();
                for _ in 0..(time.as_nanos() + tick / 2) / tick {
                    wait_pictures += 1;
                    let name = format!("tick-{:06}-wait-{wait_pictures:03}.png", state.tick);
                    show(state, outcome.command, name)?;
                }
            }
        }
        if matches!(outcome.command, Command::Tick(_)) {
            show(&outcome.state, outcome.command, tick_name(&outcome.state))?;
        }
    }
    if let Some(video) = video {
        video.finish()?;
    }
    eprintln!("drew {pictures} pictures");
    Ok(())
}

fn serve(files: &GameFiles, format: Format) -> Result<()> {
    let mut controller = Controller::new(load_game(files)?);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let response = match da_stream::read_message::<control::Request>(format, &mut input) {
            Ok(Some(request)) => controller.handle(request),
            Ok(None) => return Ok(()),
            // The bad request was read to its end, so the next one can follow.
            Err(error @ (ReadError::Json(_) | ReadError::Protobuf(_))) => control::Response {
                id: 0,
                kind: Some(control::response::Kind::Error(error.to_string())),
            },
            Err(error) => return Err(error.into()),
        };
        da_stream::write_message(format, &mut output, &response)?;
        output.flush()?;
    }
}

fn trace_stream(stream: &Path, format: Option<Format>) -> Result<()> {
    let reader = open_stream(stream, format)?;
    let mut output = BufWriter::new(io::stdout().lock());
    writeln!(output, "{}", trace::start_line(reader.start()))?;
    for outcome in reader {
        writeln!(output, "{}", trace::outcome_line(&outcome?))?;
    }
    output.flush()?;
    Ok(())
}

fn expand(output_dir: &Path, inputs: &[PathBuf]) -> Result<()> {
    fs::create_dir_all(output_dir)?;
    for input in inputs {
        let input = Path::new(input);
        let output = expand_file(input, output_dir)
            .map_err(|error| format!("{}: {error}", input.display()))?;
        println!("{} -> {}", input.display(), output.display());
    }
    Ok(())
}

fn expand_file(input: &Path, output_dir: &Path) -> Result<PathBuf> {
    let data = fs::read(input)?;
    let name = input
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("file name is not valid UTF-8")?;
    let (output_name, contents) = if szdd::is_szdd(&data) {
        let (header, contents) = szdd::expand(&data)?;
        (szdd::restore_name(name, &header), contents)
    } else {
        (name.to_owned(), data)
    };
    let output = output_dir.join(output_name);
    fs::write(&output, contents)?;
    Ok(output)
}

fn sections(daw: &Path) -> Result<()> {
    let file = read(daw)?;
    let data = szdd::expand_if_packed(&file)?;
    let container = Container::parse(&data)?;
    println!("version {:#x}", container.version);
    for section in &container.sections {
        println!(
            "{}  offset {:>8}  length {:>8}",
            section.tag,
            section.offset,
            section.data.len()
        );
    }
    Ok(())
}

fn world(
    files: &GameFiles,
    seed: i32,
    world_size: u16,
    games_won: u16,
    history: Option<&Path>,
    planet: u16,
) -> Result<()> {
    let game = load_game(files)?;
    let history = match history {
        Some(path) => {
            let profile = Profile::parse(&String::from_utf8_lossy(&read(path)?));
            match game.kind {
                GameKind::Indy => generator::History::read(&profile),
                GameKind::Yoda => generator::History::read_planet(&profile, planet),
            }
        }
        None => generator::History::default(),
    };
    let options = generator::Options {
        world_size,
        games_won,
        history,
        planet,
        ..generator::Options::default()
    };
    let mut zones = generator::ZoneMemory::new(&game);
    let world =
        generator::generate(&game, &mut zones, &options, seed..).ok_or("no seed gives a world")?;
    print!("{}", world_report::world_report(&game, &world));
    Ok(())
}

fn resources(exe: &Path) -> Result<()> {
    let file = read(exe)?;
    let program = szdd::expand_if_packed(&file)?;
    print!("{}", resource_report::resources_report(&program)?);
    Ok(())
}

fn export_data(files: &GameFiles, output_dir: &Path) -> Result<()> {
    let game = load_game(files)?;
    let zones_dir = output_dir.join("zones");
    let marked_dir = output_dir.join("zones-marked");
    let items_dir = output_dir.join("items");
    let characters_dir = output_dir.join("characters");
    for dir in [&zones_dir, &marked_dir, &items_dir, &characters_dir] {
        fs::create_dir_all(dir)?;
    }
    let mark_colors = MarkColors::from_palette(&game.palette);
    let save = |name: &str, image: &IndexedImage| {
        write_png(&output_dir.join(name), image, &game.palette)?;
        println!("wrote {name} ({}x{})", image.width, image.height);
        Ok::<_, Box<dyn Error>>(())
    };

    save("palette.png", &palette_swatches())?;
    save("startup.png", &game.startup_image)?;
    save("tiles.png", &render::tile_atlas(&game.tiles, ATLAS_COLUMNS))?;

    let mut zone_images = Vec::with_capacity(game.zones.len());
    for (index, zone) in game.zones.iter().enumerate() {
        let image = render::render_zone(zone, &game.tiles)
            .map_err(|error| format!("zone {index}: {error}"))?;
        let number = u16::try_from(index)?;
        let zone_name = game
            .zone_names
            .get(&number)
            .map_or(String::new(), |name| format!("-{}", file_name_part(name)));
        let name = format!("zone-{index:03}-kind-{:02}{zone_name}.png", zone.kind);
        write_png(&zones_dir.join(&name), &image, &game.palette)?;
        let marked = zone_report::marked_zone(&image, number, &game, mark_colors);
        write_png(&marked_dir.join(&name), &marked, &game.palette)?;
        zone_images.push(image);
    }
    println!(
        "wrote zones/ and zones-marked/ ({} zones)",
        zone_images.len()
    );
    save("zones.png", &overview(&zone_images))?;
    fs::write(
        output_dir.join("zones.txt"),
        zone_report::zones_report(&game),
    )?;
    println!("wrote zones.txt");

    for (&tile_id, name) in &game.tile_names {
        let tile = game.tiles.get(usize::from(tile_id)).ok_or_else(|| {
            format!("tile name {name:?} is for tile {tile_id}, which does not exist")
        })?;
        let image = render::tile_atlas(std::slice::from_ref(tile), 1);
        let file = format!("{tile_id:04}-{}.png", file_name_part(name));
        write_png(&items_dir.join(file), &image, &game.palette)?;
    }
    println!("wrote items/ ({} named tiles)", game.tile_names.len());

    for (number, character) in &game.characters {
        let image = character_report::frame_sheet(character, &game.tiles)
            .map_err(|error| format!("character {number}: {error}"))?;
        let file = format!("{number:02}-{}.png", file_name_part(&character.name));
        write_png(&characters_dir.join(file), &image, &game.palette)?;
    }
    println!("wrote characters/ ({} characters)", game.characters.len());
    fs::write(
        output_dir.join("characters.txt"),
        character_report::characters_report(&game),
    )?;
    println!("wrote characters.txt");
    fs::write(
        output_dir.join("puzzles.txt"),
        puzzle_report::puzzles_report(&game),
    )?;
    println!("wrote puzzles.txt");
    fs::write(
        output_dir.join("actions.txt"),
        action_report::actions_report(&game),
    )?;
    println!("wrote actions.txt");

    fs::write(output_dir.join("names.txt"), names_report(&game))?;
    println!("wrote names.txt");
    Ok(())
}

/// Keeps letters and digits (also accented ones) and puts `-` in place of other characters.
fn file_name_part(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect()
}

fn names_report(game: &GameData) -> String {
    use std::fmt::Write;
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");

    line(format!("TILE NAMES ({})", game.tile_names.len()));
    for (tile, name) in &game.tile_names {
        line(format!("  tile {tile:4}  {name}"));
    }
    line(format!("\nZONE NAMES ({})", game.zone_names.len()));
    for (number, name) in &game.zone_names {
        let details = game.zones.get(usize::from(*number)).map_or_else(
            || "zone does not exist".to_owned(),
            |zone| format!("kind {:2}  {}x{}", zone.kind, zone.width, zone.height),
        );
        line(format!("  zone {number:3}  {details:<16}  {name}"));
    }
    line(format!("\nPUZZLE NAMES ({})", game.puzzle_names.len()));
    for (number, name) in game.puzzle_names.iter().enumerate() {
        line(format!("  puzzle {number:3}  {name}"));
    }
    let action_count: usize = game.action_names.values().map(BTreeMap::len).sum();
    line(format!(
        "\nACTION NAMES ({action_count} in {} zones)",
        game.action_names.len()
    ));
    for (zone, actions) in &game.action_names {
        for (number, name) in actions {
            line(format!("  zone {zone:3}  action {number:3}  {name}"));
        }
    }
    report
}

/// Each palette index as a square, so that the PNG palette shows the colors.
fn palette_swatches() -> IndexedImage {
    let size = PALETTE_COLUMNS * SWATCH_SIZE;
    let pixels = (0..size * size)
        .map(|pixel| {
            let (x, y) = (pixel % size, pixel / size);
            let index = (y / SWATCH_SIZE) * PALETTE_COLUMNS + x / SWATCH_SIZE;
            u8::try_from(index).expect("16 × 16 swatches give indices below 256")
        })
        .collect();
    IndexedImage {
        width: size,
        height: size,
        pixels,
    }
}

/// Puts the images on one sheet, reduced by taking every `OVERVIEW_SCALE`-th pixel.
/// Each image has a cell the size of the largest reduced image, at its top left.
fn overview(images: &[IndexedImage]) -> IndexedImage {
    let reduce = |length: usize| length / OVERVIEW_SCALE;
    let cell_width = images.iter().map(|i| reduce(i.width)).max().unwrap_or(0) + OVERVIEW_GAP;
    let cell_height = images.iter().map(|i| reduce(i.height)).max().unwrap_or(0) + OVERVIEW_GAP;
    let rows = images.len().div_ceil(OVERVIEW_COLUMNS);
    let width = OVERVIEW_COLUMNS * cell_width;
    let mut pixels = vec![render::TRANSPARENT_INDEX; width * rows * cell_height];
    for (index, image) in images.iter().enumerate() {
        let left = (index % OVERVIEW_COLUMNS) * cell_width;
        let top = (index / OVERVIEW_COLUMNS) * cell_height;
        for y in 0..reduce(image.height) {
            for x in 0..reduce(image.width) {
                let source = (y * image.width + x) * OVERVIEW_SCALE;
                pixels[(top + y) * width + left + x] = image.pixels[source];
            }
        }
    }
    IndexedImage {
        width,
        height: rows * cell_height,
        pixels,
    }
}

fn write_png(path: &Path, image: &IndexedImage, palette: &Palette) -> Result<()> {
    Ok(da_media::write_indexed_png(path, image, palette)?)
}
