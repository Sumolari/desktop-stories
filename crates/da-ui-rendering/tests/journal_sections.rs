//! The Hints section and the Map sheet of the journal screen
//! (`da_ui_model::screens::journal_view::{hints, map_sheet}`), drawn on the CPU, compared
//! with golden pictures. The data is fake: journal lines with gate requests, a small world
//! map made with the core types and a fake tile atlas (no art of the original game).
//!
//! With `DA_UI_SIDE_BY_SIDE=1`, each test also writes its picture next to the closest
//! reference screenshot of the deleted JS UI into `docs/ui-rework/reference/side-by-side/`.

mod common;

use std::path::PathBuf;
use std::rc::Rc;

use da_engine::generator::Point;
use da_frontend::{
    BindingTable, CellMark, JournalEntry, JournalRequest, KeyStyle, MapCell, MapOverview, Speaker,
    Terrain,
};
use da_ui_model::hud::TILES_PER_ROW;
use da_ui_model::input::detect::InputKind;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::layout::{Insets, Viewport, compute_layout};
use da_ui_model::screens::journal_view::map_sheet::cell_id;
use da_ui_model::screens::journal_view::{
    JournalScreen, JournalView, Section, journal_prompts, speaker_tile,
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

/// A small fake world: a cross of visited zones around the town at cell 44, a puzzle with
/// a needed item and a person at 34, a zone that the hero did not visit at 23.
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
    for index in [23, 33, 34, 35, 42, 43, 44, 45, 46, 53, 54, 55, 64, 74] {
        number += 1;
        cells[index] = zone(number);
    }
    cells[44].mark = Some(CellMark::Town);
    cells[34] = MapCell {
        mark: Some(CellMark::Puzzle { solved: false }),
        text: Some("necesita una pieza para pasar".to_owned()),
        needed_item: Some(441),
        people: vec![701],
        ..zone(3)
    };
    cells[54].mark = Some(CellMark::Puzzle { solved: true });
    cells[23] = MapCell {
        visited: false,
        mark: Some(CellMark::Unvisited),
        ..zone(30)
    };
    MapOverview {
        cells,
        hero: Point { x: 4, y: 4 },
        has_map: true,
    }
}

/// The talks of the reference screenshots, oldest first, with the requests of the gate
/// puzzles: three open requests and one done request with its answer.
fn fake_journal() -> (Vec<JournalEntry>, Vec<JournalRequest>) {
    let talks: [(u32, usize, Speaker, bool, &str); 7] = [
        (
            0,
            44,
            Speaker::Hero,
            false,
            "Ah, mi casa lejos de mi hogar...",
        ),
        (
            1,
            43,
            Speaker::Tile(700),
            true,
            "Necesito un cristal de combustible atómico, lo que vosotros llamáis ZAFIRO ESTELAR.",
        ),
        (
            2,
            34,
            Speaker::Tile(701),
            true,
            "Hola, Dr. Jones. Soy un autor americano que está investigando los templos mayas. \
             Hay un CRÁNEO DE CRISTAL en particular que me encantaría conseguir. Si me ayuda, \
             le llevaré a bordo. ¿Hay trato?",
        ),
        (
            3,
            54,
            Speaker::Tile(702),
            true,
            "Hace poco robaron un AMULETO de unas excavaciones cercanas. Tráemelo y te dejaré \
             pasar...",
        ),
        (
            4,
            54,
            Speaker::Tile(702),
            false,
            "Bueno. Gringo, puedes pasar.",
        ),
        (
            5,
            45,
            Speaker::Tile(703),
            true,
            "Mi PALA se rompió. Tráeme otra y te diré dónde cavar.",
        ),
        (6, 46, Speaker::Character(4), false, "Hola, Dr. Jones."),
    ];
    let lines: Vec<JournalEntry> = talks
        .iter()
        .enumerate()
        .map(
            |(sequence, &(talk, cell, speaker, request, text))| JournalEntry {
                sequence: u32::try_from(sequence).unwrap(),
                talk,
                zone: u16::try_from(cell).unwrap(),
                map_cell: Some(cell),
                speaker,
                name: None,
                text: text.to_owned(),
                request,
                item: None,
            },
        )
        .collect();
    let requests = [
        (43, 1, false),
        (34, 2, false),
        (54, 3, true),
        (45, 5, false),
    ]
    .into_iter()
    .map(|(cell, entry, done)| JournalRequest { cell, entry, done })
    .collect();
    (lines, requests)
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
    let rows = 24;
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

/// How to show the journal in one test.
struct Shot {
    viewport: Viewport,
    input: InputKind,
    section: Section,
    /// The cell to click on the Map sheet: it opens the details.
    details: Option<usize>,
}

/// Draws the journal screen on `shot.section`.
fn draw(shot: &Shot) -> Pixmap {
    let layout = compute_layout(shot.viewport);
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = shot.viewport.dpr as f32;
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(dpr);
    let painter = Painter::new(Rc::clone(&text));
    let table = BindingTable::default();
    let prompts = journal_prompts(shot.input, &table, PadFamily::Xbox, KeyStyle::Names);
    let map = fake_map();
    let (lines, requests) = fake_journal();
    let item_name = |tile: u16| {
        if tile == 441 {
            "Máscara".to_owned()
        } else {
            "Pala".to_owned()
        }
    };
    let view = JournalView {
        layout: &layout,
        painter: &painter,
        input: shot.input,
        prompts: &prompts,
        lines: &lines,
        requests: &requests,
        map: Some(&map),
        has_map: true,
        terrain: &fake_terrain,
        item_name: &item_name,
        teleports: &[],
        mention_named: &|_| None,
        written_names: &[],
        face: &|speaker| speaker_tile(speaker, Some(93)),
        focus_look: None,
    };
    let mut screen = JournalScreen::new();
    screen.set_seed(7);
    screen.set_section(shot.section);
    let mut out = screen.build(&view);
    if let Some(cell) = shot.details {
        screen.click(cell_id(cell));
        out = screen.build(&view);
    }
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(dpr);
    renderer.set_text(Rc::clone(&text));
    renderer.set_texture(TextureId::Tiles, tiles());
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "screen sizes"
    )]
    let (width, height) = (
        (shot.viewport.width * shot.viewport.dpr).round() as u32,
        (shot.viewport.height * shot.viewport.dpr).round() as u32,
    );
    // The focus mark of the section goes over it, as the UI shows it.
    let mark = out.take_focus_mark();
    let scene = Scene {
        width,
        height,
        parts: std::iter::once(out.part).chain(mark).collect(),
    };
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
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
    let left = Pixmap::load_png(docs.join("journal").join(reference)).expect("the reference");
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

fn shot(width: f64, height: f64, dpr: f64, input: InputKind, section: Section) -> Shot {
    Shot {
        viewport: Viewport::new(width, height, dpr),
        input,
        section,
        details: None,
    }
}

/// An Apple TV: 1920 × 1080 points and the safe area of tvOS.
fn tv_viewport() -> Viewport {
    Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        })
}

#[test]
fn journal_hints_tv() {
    let pixels = draw(&Shot {
        viewport: tv_viewport(),
        ..shot(1920.0, 1080.0, 1.0, InputKind::Gamepad, Section::Hints)
    });
    check_golden("journal-hints-tv-1920x1080", &pixels);
}

#[test]
fn journal_map_tv() {
    let pixels = draw(&Shot {
        viewport: tv_viewport(),
        ..shot(1920.0, 1080.0, 1.0, InputKind::Gamepad, Section::Map)
    });
    check_golden("journal-map-tv-1920x1080", &pixels);
}

#[test]
fn journal_hints_1440x900() {
    let pixels = draw(&shot(
        1440.0,
        900.0,
        1.0,
        InputKind::Keyboard,
        Section::Hints,
    ));
    check_golden("journal-hints-1440x900", &pixels);
    side_by_side(
        "journal-hints-1440x900",
        "final-1440x900-hints.png",
        &pixels,
    );
}

#[test]
fn journal_hints_390x844() {
    let pixels = draw(&shot(390.0, 844.0, 3.0, InputKind::Touch, Section::Hints));
    check_golden("journal-hints-390x844", &pixels);
    side_by_side("journal-hints-390x844", "final-390x844-hints.png", &pixels);
}

#[test]
fn journal_map_1440x900() {
    let pixels = draw(&shot(1440.0, 900.0, 1.0, InputKind::Keyboard, Section::Map));
    check_golden("journal-map-1440x900", &pixels);
    side_by_side("journal-map-1440x900", "final-1440x900-map.png", &pixels);
}

#[test]
fn journal_map_details_1440x900() {
    let pixels = draw(&Shot {
        details: Some(34),
        ..shot(1440.0, 900.0, 1.0, InputKind::Mouse, Section::Map)
    });
    check_golden("journal-map-details-1440x900", &pixels);
    side_by_side(
        "journal-map-details-1440x900",
        "final-1440x900-details.png",
        &pixels,
    );
}

#[test]
fn journal_map_390x844() {
    let pixels = draw(&shot(390.0, 844.0, 3.0, InputKind::Touch, Section::Map));
    check_golden("journal-map-390x844", &pixels);
    side_by_side("journal-map-390x844", "final-390x844-map.png", &pixels);
}
