use std::error::Error;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use da_formats::daw::{Container, Tag};
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::szdd;
use da_formats::tile::{self, TILE_SIZE};
use da_formats::zone::{self, Zone};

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

/// Reads a file and unpacks it when it is an SZDD archive.
fn read_unpacked(path: &str) -> Result<Vec<u8>> {
    let data = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    if szdd::is_szdd(&data) {
        let (_, contents) = szdd::expand(&data).map_err(|error| format!("{path}: {error}"))?;
        Ok(contents)
    } else {
        Ok(data)
    }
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
    let data = read_unpacked(daw)?;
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
    let data = read_unpacked(daw)?;
    let container = Container::parse(&data)?;
    let (palette_offset, palette) = Palette::find_in_executable(&read_unpacked(exe)?)?;
    println!("palette found at offset {palette_offset:#x}");

    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;

    let startup = IndexedImage::startup(container.section(Tag::STARTUP_IMAGE)?.data)?;
    write_png(&output_dir.join("startup.png"), &startup, &palette)?;

    let tiles = tile::parse_tiles(container.section(Tag::TILES)?.data)?;
    let atlas = tile_atlas(&tiles);
    write_png(&output_dir.join("tiles.png"), &atlas, &palette)?;
    println!(
        "wrote startup.png and tiles.png ({} tiles, {ATLAS_COLUMNS} for each row)",
        tiles.len()
    );
    Ok(())
}

fn export_zones(daw: &str, exe: &str, output_dir: &str) -> Result<()> {
    let data = read_unpacked(daw)?;
    let container = Container::parse(&data)?;
    let (_, palette) = Palette::find_in_executable(&read_unpacked(exe)?)?;
    let tiles = tile::parse_tiles(container.section(Tag::TILES)?.data)?;
    let zones = zone::parse_zones(container.section(Tag::ZONES)?.data)?;

    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;
    for (index, zone) in zones.iter().enumerate() {
        let image = render_zone(zone, &tiles).map_err(|error| format!("zone {index}: {error}"))?;
        let name = format!("zone-{index:03}-kind-{:02}.png", zone.kind);
        write_png(&output_dir.join(name), &image, &palette)?;
    }
    println!("wrote {} zones", zones.len());
    Ok(())
}

/// Draws the layers from the bottom up. Assumption, not yet confirmed:
/// palette index 0 is transparent on the layers above the floor.
fn render_zone(zone: &Zone, tiles: &[tile::Tile]) -> Result<IndexedImage> {
    const TRANSPARENT: u8 = 0;
    let width = zone.width * TILE_SIZE;
    let mut pixels = vec![TRANSPARENT; width * zone.height * TILE_SIZE];
    for (cell_index, cell) in zone.cells.iter().enumerate() {
        let left = (cell_index % zone.width) * TILE_SIZE;
        let top = (cell_index / zone.width) * TILE_SIZE;
        for (layer, tile_id) in cell.iter().enumerate() {
            let Some(tile_id) = *tile_id else { continue };
            let tile = tiles
                .get(usize::from(tile_id))
                .ok_or_else(|| format!("tile {tile_id} does not exist"))?;
            for (y, row) in tile.pixels.as_chunks::<TILE_SIZE>().0.iter().enumerate() {
                let start = (top + y) * width + left;
                for (target, &source) in pixels[start..start + TILE_SIZE].iter_mut().zip(row) {
                    if layer == 0 || source != TRANSPARENT {
                        *target = source;
                    }
                }
            }
        }
    }
    Ok(IndexedImage {
        width,
        height: zone.height * TILE_SIZE,
        pixels,
    })
}

fn tile_atlas(tiles: &[tile::Tile]) -> IndexedImage {
    let rows = tiles.len().div_ceil(ATLAS_COLUMNS);
    let width = ATLAS_COLUMNS * TILE_SIZE;
    let height = rows * TILE_SIZE;
    let mut pixels = vec![0; width * height];
    for (index, tile) in tiles.iter().enumerate() {
        let left = (index % ATLAS_COLUMNS) * TILE_SIZE;
        let top = (index / ATLAS_COLUMNS) * TILE_SIZE;
        for (y, row) in tile.pixels.as_chunks::<TILE_SIZE>().0.iter().enumerate() {
            let start = (top + y) * width + left;
            pixels[start..start + TILE_SIZE].copy_from_slice(row);
        }
    }
    IndexedImage {
        width,
        height,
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
