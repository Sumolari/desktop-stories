//! The world map screen (`da_ui_model::screens::map_view`), drawn on the CPU, compared with
//! golden pictures.
//!
//! The always-on tests use a fake world map made with the core types and a fake tile atlas
//! (no art of the original game). The test with the original game files needs
//! `binary/desktop.da_` and `binary/deskadv.ex_`, which are not in the repository: it is
//! ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`. With
//! `DA_UI_SIDE_BY_SIDE=1`, each test also writes its picture next to the closest reference
//! screenshot of the deleted JS UI into `docs/ui-rework/reference/side-by-side/`.

mod common;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use da_engine::generator::Point;
use da_frontend::{BindingTable, CellMark, KeyStyle, MapCell, MapOverview, Play, Terrain};
use da_ui_model::hud::{TILES_PER_ROW, tile_source};
use da_ui_model::input::detect::InputKind;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::layout::{Viewport, compute_layout};
use da_ui_model::screens::map_view::{
    MapScreen, MapView, cell_id, map_prompts, miniature_picture, miniature_texture,
};
use da_ui_model::{Damage, Scene, TextureId};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text, Texture};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use common::check_golden;

const TILE: usize = 32;
const SIDE: usize = 10;

fn zone(zone: u16) -> MapCell {
    MapCell {
        zone: Some(zone),
        kind: Some(1),
        visited: true,
        mark: Some(CellMark::Plain),
        locator_tile: None,
        text: None,
        needed_item: None,
        people: Vec::new(),
    }
}

fn not_visited(number: u16) -> MapCell {
    MapCell {
        visited: false,
        mark: Some(CellMark::Unvisited),
        ..zone(number)
    }
}

/// A fake world of 46 zones: a visited cross around the start town with all the marks of
/// the catalog, and zones that the hero did not visit around it. The hero is at the town.
fn fake_map() -> MapOverview {
    let mut cells: Vec<MapCell> = (0..SIDE * SIDE)
        .map(|_| MapCell {
            zone: None,
            visited: false,
            mark: None,
            ..zone(0)
        })
        .collect();
    let mut number = 0_u16;
    let mut next = || {
        number += 1;
        number
    };
    for index in [
        2, 3, 5, 6, 7, 9, 12, 13, 19, 23, 30, 31, 32, 33, 34, 35, 40, 41, 42, 43, 44, 45, 51, 52,
        53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 73, 75, 83, 85, 93, 95,
    ] {
        cells[index] = not_visited(next());
    }
    let visited = [
        (54, CellMark::Town),
        (44, CellMark::Puzzle { solved: false }),
        (43, CellMark::Puzzle { solved: true }),
        (
            45,
            CellMark::Edge {
                direction: da_engine::Direction::Right,
                open: false,
            },
        ),
        (46, CellMark::Plain),
        (47, CellMark::Passage { open: true }),
        (48, CellMark::Passage { open: false }),
        (55, CellMark::Teleporter),
        (64, CellMark::Plain),
        (
            74,
            CellMark::Edge {
                direction: da_engine::Direction::Up,
                open: true,
            },
        ),
        (84, CellMark::Goal { done: false }),
        (53, CellMark::TeleportTarget),
        (34, CellMark::Plain),
        (24, CellMark::Puzzle { solved: false }),
    ];
    for (index, mark) in visited {
        cells[index] = MapCell {
            mark: Some(mark),
            ..zone(next())
        };
    }
    cells[54].text = Some("Lucasio".to_owned());
    cells[54].people = vec![700, 701];
    cells[44].text = Some("necesita una pieza...".to_owned());
    cells[44].needed_item = Some(441);
    cells[44].people = vec![702];
    cells[24].needed_item = Some(442);
    cells[24].text = Some("necesita una herramienta...".to_owned());
    MapOverview {
        cells,
        hero: Point { x: 4, y: 5 },
        has_map: true,
    }
}

/// The terrain of a fake zone: the four terrains in turn.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature of `Play::zone_terrain`"
)]
fn fake_terrain(zone: u16) -> Option<Terrain> {
    Some(Terrain::ALL[usize::from(zone) % Terrain::ALL.len()])
}

/// A tile atlas with a round mark in each tile, up to tile 767.
fn tiles() -> Texture {
    let columns = TILES_PER_ROW as usize;
    let rows = 12;
    let (width, height) = (columns * TILE, rows * TILE);
    let mut rgba = vec![0; width * height * 4];
    for tile in 0..columns * rows {
        #[expect(clippy::cast_possible_truncation, reason = "tile numbers are small")]
        let shade = (tile * 37 % 200) as u8;
        let (left, top) = ((tile % columns) * TILE, (tile / columns) * TILE);
        for y in 0..TILE {
            for x in 0..TILE {
                if x.abs_diff(16) + y.abs_diff(16) > 13 {
                    continue;
                }
                let at = ((top + y) * width + left + x) * 4;
                let edge = x.abs_diff(16) + y.abs_diff(16) > 11;
                let pixel = if edge {
                    [0x2A, 0x1D, 0x10, 255]
                } else {
                    [255 - shade, 80 + shade / 2, shade, 255]
                };
                rgba[at..at + 4].copy_from_slice(&pixel);
            }
        }
    }
    Texture::new(
        u32::try_from(width).unwrap(),
        u32::try_from(height).unwrap(),
        rgba,
    )
    .expect("the atlas size")
}

/// How to show the map in one test.
struct Shot<'a> {
    viewport: Viewport,
    input: InputKind,
    /// The cell to click: it opens the details.
    details: Option<usize>,
    map: &'a MapOverview,
    terrain: &'a dyn Fn(u16) -> Option<Terrain>,
    item_name: &'a dyn Fn(u16) -> String,
    miniatures: bool,
    table: &'a BindingTable,
}

impl<'a> Shot<'a> {
    fn fake(map: &'a MapOverview, table: &'a BindingTable, viewport: Viewport) -> Self {
        Self {
            viewport,
            input: InputKind::Keyboard,
            details: None,
            map,
            terrain: &fake_terrain,
            item_name: &|tile| {
                if tile == 441 {
                    "Máscara".into()
                } else {
                    "Pala".into()
                }
            },
            miniatures: false,
            table,
        }
    }
}

/// The textures for the item tiles and the zones of the real pictures that a frame shows.
type Textures<'a> = &'a dyn Fn(&[u16], &[u16]) -> Vec<(TextureId, Texture)>;

/// Draws the map screen; `textures` gives the textures of the tiles and the miniatures.
fn draw(shot: &Shot<'_>, textures: Textures<'_>) -> Pixmap {
    let layout = compute_layout(shot.viewport);
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = shot.viewport.dpr as f32;
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(dpr);
    let painter = Painter::new(Rc::clone(&text));
    let prompts = map_prompts(shot.input, shot.table, PadFamily::Xbox, KeyStyle::Names);
    let view = MapView {
        layout: &layout,
        painter: &painter,
        map: shot.map,
        input: shot.input,
        prompts: &prompts,
        miniatures: shot.miniatures,
        terrain: shot.terrain,
        item_name: shot.item_name,
    };
    let mut screen = MapScreen::new();
    let mut out = screen.build(&view);
    if let Some(cell) = shot.details {
        screen.click(cell_id(cell));
        out = screen.build(&view);
    }
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(dpr);
    renderer.set_text(Rc::clone(&text));
    for (id, texture) in textures(&out.tiles, &out.miniatures) {
        renderer.set_texture(id, texture);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "screen sizes"
    )]
    let (width, height) = (
        (shot.viewport.width * shot.viewport.dpr).round() as u32,
        (shot.viewport.height * shot.viewport.dpr).round() as u32,
    );
    let scene = Scene {
        width,
        height,
        parts: vec![out.part],
    };
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
}

fn fake_textures(_tiles: &[u16], _zones: &[u16]) -> Vec<(TextureId, Texture)> {
    vec![(TextureId::Tiles, tiles())]
}

/// With `DA_UI_SIDE_BY_SIDE=1`: the reference screenshot on the left, the Rust picture on the
/// right, into the internal folder `docs/ui-rework/reference/side-by-side/`.
fn side_by_side(name: &str, reference: &str, pixels: &Pixmap) {
    if !std::env::var("DA_UI_SIDE_BY_SIDE").is_ok_and(|value| value == "1") {
        return;
    }
    let docs: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "docs",
        "ui-rework",
        "reference",
    ]
    .iter()
    .collect();
    let left = Pixmap::load_png(docs.join("map").join(reference)).expect("the reference");
    let gap = 16;
    let size = IntSize::from_wh(
        left.width() + gap + pixels.width(),
        left.height().max(pixels.height()),
    )
    .expect("a size");
    let mut out = Pixmap::new(size.width(), size.height()).expect("a pixmap");
    out.fill(tiny_skia::Color::WHITE);
    out.draw_pixmap(
        0,
        0,
        left.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    #[expect(clippy::cast_possible_wrap, reason = "a screenshot width")]
    let x = (left.width() + gap) as i32;
    out.draw_pixmap(
        x,
        0,
        pixels.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    let folder = docs.join("side-by-side");
    std::fs::create_dir_all(&folder).expect("the folder");
    out.save_png(folder.join(format!("{name}.png")))
        .expect("the side-by-side picture");
}

#[test]
fn map_1440x900() {
    let (map, table) = (fake_map(), BindingTable::default());
    let shot = Shot::fake(&map, &table, Viewport::new(1440.0, 900.0, 1.0));
    let pixels = draw(&shot, &fake_textures);
    check_golden("map-1440x900", &pixels);
    side_by_side("map-1440x900", "1440x900-revealed.png", &pixels);
}

#[test]
fn map_bubble_1440x900() {
    let (map, table) = (fake_map(), BindingTable::default());
    let shot = Shot {
        details: Some(44),
        ..Shot::fake(&map, &table, Viewport::new(1440.0, 900.0, 1.0))
    };
    let pixels = draw(&shot, &fake_textures);
    check_golden("map-bubble-1440x900", &pixels);
    side_by_side("map-bubble-1440x900", "1440x900-revealed.png", &pixels);
}

/// A phone in portrait at 3 device px for each CSS px, with touch and the details open.
#[test]
fn map_bubble_390x844() {
    let (map, table) = (fake_map(), BindingTable::default());
    let shot = Shot {
        input: InputKind::Touch,
        details: Some(44),
        ..Shot::fake(&map, &table, Viewport::new(390.0, 844.0, 3.0))
    };
    let pixels = draw(&shot, &fake_textures);
    check_golden("map-bubble-390x844", &pixels);
    side_by_side("map-bubble-390x844", "390x844-revealed.png", &pixels);
}

/// The original game, seed 0, the map revealed by the debug tool, with the real zone
/// pictures (debug switch) and the details of the hero cell.
#[test]
#[ignore = "needs the original game files in binary/"]
fn map_original_1440x900() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("an original game file");
    let game = da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_"))
        .expect("the game data");
    let mut play = Play::new(game, 0);
    play.start_world().expect("a new world");
    play.set_debug_mode(true);
    assert!(play.debug_action("reveal-map", Duration::ZERO));
    let map = play.world_map().expect("a world map");
    let hero = map.hero.y * SIDE + map.hero.x;
    let terrain = |zone| play.zone_terrain(zone);
    let item_name = |tile| play.item_name(tile).to_owned();
    let shot = Shot {
        details: Some(hero),
        terrain: &terrain,
        item_name: &item_name,
        miniatures: true,
        ..Shot::fake(
            &map,
            play.binding_table(),
            Viewport::new(1440.0, 900.0, 1.0),
        )
    };
    let textures = |tiles: &[u16], zones: &[u16]| {
        let mut out: Vec<(TextureId, Texture)> = zones
            .iter()
            .map(|&zone| {
                let picture = miniature_picture(&play, zone).expect("a zone picture");
                assert_eq!(picture.texture, miniature_texture(zone));
                (
                    picture.texture,
                    Texture::new(picture.width, picture.height, picture.rgba)
                        .expect("the picture size"),
                )
            })
            .collect();
        let last = tiles.iter().copied().max().unwrap_or(0);
        let width = TILES_PER_ROW as usize * TILE;
        let rows = usize::from(last) / TILES_PER_ROW as usize + 1;
        let mut rgba = vec![0; width * rows * TILE * 4];
        for &tile in tiles {
            let picture = play.item_picture(tile).expect("an item tile");
            let at = tile_source(tile);
            let (x, y) = (at.x.unsigned_abs() as usize, at.y.unsigned_abs() as usize);
            for (row, line) in picture.rgba.chunks_exact(picture.width * 4).enumerate() {
                let start = ((y + row) * width + x) * 4;
                rgba[start..start + line.len()].copy_from_slice(line);
            }
        }
        out.push((
            TextureId::Tiles,
            Texture::new(
                u32::try_from(width).unwrap(),
                u32::try_from(rows * TILE).unwrap(),
                rgba,
            )
            .expect("the atlas size"),
        ));
        out
    };
    let pixels = draw(&shot, &textures);
    check_golden("map-original-1440x900", &pixels);
    side_by_side("map-original-1440x900", "1440x900-miniatures.png", &pixels);
}
