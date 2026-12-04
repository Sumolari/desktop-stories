use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use da_formats::GameData;
use da_formats::daw::Container;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::szdd;
use da_render as render;
use da_script::InputScript;

mod action_report;
mod character_report;
mod puzzle_report;
mod zone_report;
use zone_report::MarkColors;

const USAGE: &str = "usage:
  da-tool expand <output-dir> <file>...
  da-tool sections <daw-file>
  da-tool render <daw-file> <exe-file> <output-dir>
  da-tool play <daw-file> <exe-file> <input-script> <output-dir>
  da-tool random-input <seed> <ticks> [zone]

Files can be packed (SZDD, for example desktop.da_) or unpacked.

play runs the game with the buttons of an input script (see random-input for the
format) and writes:
  trace.txt     one line for the start and one for each tick: input, state, events
  replay.mp4    the run as an AV1 video at game speed, with a status bar: tick number,
                buttons held, zone and hero position (needs ffmpeg with SVT-AV1)

random-input writes an input script with random buttons and timing to standard output.
The same seed always gives the same script.

render writes PNG files to check the decoded data:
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

const ATLAS_COLUMNS: usize = 32;
const SWATCH_SIZE: usize = 16;
const PALETTE_COLUMNS: usize = 16;
const OVERVIEW_COLUMNS: usize = 20;
const OVERVIEW_SCALE: usize = 4;
/// Space between zones on the overview sheet, filled with palette index 0.
const OVERVIEW_GAP: usize = 4;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["expand", output_dir, inputs @ ..] if !inputs.is_empty() => expand(output_dir, inputs),
        ["sections", daw] => sections(daw),
        ["render", daw, exe, output_dir] => render_all(daw, exe, output_dir),
        ["play", daw, exe, script, output_dir] => play(daw, exe, script, output_dir),
        ["random-input", seed, ticks] => random_input(seed, ticks, "0"),
        ["random-input", seed, ticks, zone] => random_input(seed, ticks, zone),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("da-tool: {error}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &str) -> Result<Vec<u8>> {
    Ok(fs::read(path).map_err(|error| format!("{path}: {error}"))?)
}

fn load_game(daw: &str, exe: &str) -> Result<GameData> {
    Ok(GameData::from_bytes(&read(daw)?, &read(exe)?)?)
}

fn play(daw: &str, exe: &str, script: &str, output_dir: &str) -> Result<()> {
    let game = load_game(daw, exe)?;
    let text = fs::read_to_string(script).map_err(|error| format!("{script}: {error}"))?;
    let script = InputScript::parse(&text).map_err(|error| format!("{script}: {error}"))?;
    let start = script.start(&game).ok_or_else(|| match script.weapon {
        Some(item) => format!(
            "cannot start in zone {}, or no weapon has item {item}",
            script.zone
        ),
        None => format!("cannot start in zone {}", script.zone),
    })?;
    let ticks = start.run(&game, script.commands());

    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;
    fs::write(
        output_dir.join("trace.txt"),
        da_replay::trace(&start, &ticks),
    )?;
    println!("wrote trace.txt ({} ticks)", ticks.len());
    da_replay::write_video(&game, &start, &ticks, &output_dir.join("replay.mp4"))?;
    println!("wrote replay.mp4");
    Ok(())
}

fn random_input(seed: &str, ticks: &str, zone: &str) -> Result<()> {
    let script = InputScript::random(seed.parse()?, zone.parse()?, ticks.parse()?);
    print!("{script}");
    Ok(())
}

fn expand(output_dir: &str, inputs: &[&str]) -> Result<()> {
    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;
    for input in inputs {
        let input = Path::new(input);
        let output = expand_file(input, &output_dir)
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

fn sections(daw: &str) -> Result<()> {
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

fn render_all(daw: &str, exe: &str, output_dir: &str) -> Result<()> {
    let game = load_game(daw, exe)?;
    let output_dir = PathBuf::from(output_dir);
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
    let writer = BufWriter::new(File::create(path)?);
    let mut encoder = png::Encoder::new(
        writer,
        u32::try_from(image.width)?,
        u32::try_from(image.height)?,
    );
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = palette.0.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
    encoder.set_palette(rgb);
    encoder.write_header()?.write_image_data(&image.pixels)?;
    Ok(())
}
