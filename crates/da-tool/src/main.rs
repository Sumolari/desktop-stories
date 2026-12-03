use std::error::Error;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use da_formats::GameData;
use da_formats::daw::Container;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::{render, szdd};

const USAGE: &str = "usage:
  da-tool expand <output-dir> <file>...
  da-tool sections <daw-file>
  da-tool export-images <daw-file> <exe-file> <output-dir>
  da-tool export-zones <daw-file> <exe-file> <output-dir>

Files can be packed (SZDD, for example desktop.da_) or unpacked.";

const ATLAS_COLUMNS: usize = 32;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["expand", output_dir, inputs @ ..] if !inputs.is_empty() => expand(output_dir, inputs),
        ["sections", daw] => sections(daw),
        ["export-images", daw, exe, output_dir] => export_images(daw, exe, output_dir),
        ["export-zones", daw, exe, output_dir] => export_zones(daw, exe, output_dir),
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

fn export_images(daw: &str, exe: &str, output_dir: &str) -> Result<()> {
    let game = load_game(daw, exe)?;
    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;

    write_png(
        &output_dir.join("startup.png"),
        &game.startup_image,
        &game.palette,
    )?;
    let atlas = render::tile_atlas(&game.tiles, ATLAS_COLUMNS);
    write_png(&output_dir.join("tiles.png"), &atlas, &game.palette)?;
    println!(
        "wrote startup.png and tiles.png ({} tiles, {ATLAS_COLUMNS} for each row)",
        game.tiles.len()
    );
    Ok(())
}

fn export_zones(daw: &str, exe: &str, output_dir: &str) -> Result<()> {
    let game = load_game(daw, exe)?;
    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;
    for (index, zone) in game.zones.iter().enumerate() {
        let image = render::render_zone(zone, &game.tiles)
            .map_err(|error| format!("zone {index}: {error}"))?;
        let name = format!("zone-{index:03}-kind-{:02}.png", zone.kind);
        write_png(&output_dir.join(name), &image, &game.palette)?;
    }
    println!("wrote {} zones", game.zones.len());
    Ok(())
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
