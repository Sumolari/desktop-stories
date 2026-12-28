//! The journal screen with the People section (`da_ui_model::screens::journal_view`), drawn
//! on the CPU, compared with golden pictures.
//!
//! The always-on tests use fake journal lines, a fake world map made with the core types
//! and a fake tile atlas (no art of the original game). The test with the original game
//! files needs `binary/desktop.da_` and `binary/deskadv.ex_`, which are not in the
//! repository: it is ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`. With `DA_UI_SIDE_BY_SIDE=1`, each test also writes its picture
//! next to the closest reference screenshot of the deleted JS UI into
//! `docs/ui-rework/reference/side-by-side/`.

mod common;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use da_engine::generator::Point;
use da_frontend::{
    BindingTable, CellMark, JournalEntry, KeyStyle, MapCell, MapOverview, Play, Speaker, Terrain,
};
use da_ui_model::a11y::A11yNode;
use da_ui_model::hud::{TILES_PER_ROW, tile_source};
use da_ui_model::input::detect::InputKind;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::layout::{Insets, Viewport, compute_layout};
use da_ui_model::screens::journal_view::{
    JournalOut, JournalScreen, JournalView, Section, journal_prompts, speaker_tile, tab_id,
};
use da_ui_model::{Damage, DrawItem, IntRect, Scene, TextureId, WidgetId};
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

/// A small fake world: a cross of visited zones around the town at cell 44.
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
    cells[34].mark = Some(CellMark::Puzzle { solved: false });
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

/// The talks of the reference screenshots (`final-1440x900-people.png`), oldest first.
fn fake_lines() -> Vec<JournalEntry> {
    let talks: [(u32, usize, Speaker, &str); 9] = [
        (0, 44, Speaker::Hero, "Ah, mi casa lejos de mi hogar..."),
        (
            1,
            45,
            Speaker::Character(4),
            "Hola, Dr. Jones. José a su servicio.",
        ),
        (
            1,
            45,
            Speaker::Character(4),
            "Necesitará más que un látigo para sus viajes.",
        ),
        (
            1,
            45,
            Speaker::Character(4),
            "Busque un ARMA de verdad antes de alejarse del poblado.",
        ),
        (
            2,
            43,
            Speaker::Tile(700),
            "Necesito un cristal de combustible atómico, lo que vosotros llamáis ZAFIRO ESTELAR.",
        ),
        (
            3,
            34,
            Speaker::Tile(701),
            "Hola, Dr. Jones. Soy un autor americano que está investigando los templos mayas. \
             Hay un CRÁNEO DE CRISTAL en particular que me encantaría conseguir. Si me ayuda, \
             le llevaré a bordo. ¿Hay trato?",
        ),
        (
            4,
            54,
            Speaker::Tile(702),
            "Hace poco robaron un AMULETO de unas excavaciones cercanas. Tráemelo y te dejaré \
             pasar...",
        ),
        (5, 54, Speaker::Tile(702), "Bueno. Gringo, puedes pasar."),
        (
            6,
            43,
            Speaker::Tile(700),
            "Mi nave está lista, Dr. Jones. Embarque cuando quiera.",
        ),
    ];
    talks
        .iter()
        .enumerate()
        .map(|(sequence, &(talk, cell, speaker, text))| JournalEntry {
            sequence: u32::try_from(sequence).unwrap(),
            talk,
            zone: u16::try_from(cell).unwrap(),
            map_cell: Some(cell),
            speaker,
            name: (speaker == Speaker::Hero).then(|| "Indy".to_owned()),
            text: text.to_owned(),
            request: false,
            item: None,
        })
        .collect()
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
struct Shot<'a> {
    viewport: Viewport,
    input: InputKind,
    lines: &'a [JournalEntry],
    map: Option<&'a MapOverview>,
    terrain: &'a dyn Fn(u16) -> Option<Terrain>,
    table: &'a BindingTable,
    seed: u32,
}

/// The textures for the item tiles that a frame shows.
type Textures<'a> = &'a dyn Fn(&[u16]) -> Vec<(TextureId, Texture)>;

/// Draws the journal screen; `textures` gives the textures of the tiles.
fn draw(shot: &Shot<'_>, textures: Textures<'_>) -> Pixmap {
    let (out, text) = build(shot);
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = shot.viewport.dpr as f32;
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(dpr);
    renderer.set_text(Rc::clone(&text));
    for (id, texture) in textures(&out.tiles) {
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

/// The journal screen of `shot`, and the text measure of its painter.
fn build(shot: &Shot<'_>) -> (JournalOut, Rc<Text>) {
    let layout = compute_layout(shot.viewport);
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = shot.viewport.dpr as f32;
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(dpr);
    let painter = Painter::new(Rc::clone(&text));
    let prompts = journal_prompts(shot.input, shot.table, PadFamily::Xbox, KeyStyle::Names);
    let view = JournalView {
        layout: &layout,
        painter: &painter,
        input: shot.input,
        prompts: &prompts,
        lines: shot.lines,
        requests: &[],
        map: shot.map,
        has_map: shot.map.is_some(),
        terrain: shot.terrain,
        item_name: &|_| String::new(),
        teleports: &[],
        mention_named: &|_| None,
        written_names: &[],
        face: &|speaker| speaker_tile(speaker, Some(93)),
        focus_look: None,
    };
    let mut screen = JournalScreen::new();
    screen.set_seed(shot.seed);
    (screen.build(&view), text)
}

fn fake_textures(_tiles: &[u16]) -> Vec<(TextureId, Texture)> {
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

/// The seed of the golden pictures: it gives the most decorations: a coffee ring, the ticket
/// and two clips (checked in `journal_view::tests`).
const SEED: u32 = 48;

#[test]
fn journal_people_tv() {
    let (mut lines, map, table) = (fake_lines(), fake_map(), BindingTable::default());
    // A talk too long for one page: it goes on to the next page (the user, 2026-12-22).
    let mut long = lines[lines.len() - 1].clone();
    long.sequence += 1;
    long.talk += 1;
    long.text = "Hace muchos años, cuando era joven, trabajé en unas excavaciones en el \
        desierto. Encontramos un templo enterrado bajo la arena, con pasillos llenos de \
        trampas y paredes cubiertas de signos que nadie sabía leer. Una noche, el jefe de la \
        expedición desapareció con el MAPA del templo, y nunca volvimos a verle. Dicen que \
        aún vaga por las dunas buscando la cámara secreta. Si la encuentra usted, Dr. Jones, \
        tenga cuidado: nadie que haya entrado ha vuelto para contarlo."
        .to_owned();
    lines.push(long);
    let shot = Shot {
        viewport: Viewport::new(1920.0, 1080.0, 1.0)
            .with_tv(true)
            .with_safe_area(Insets {
                top: 60.0,
                right: 80.0,
                bottom: 60.0,
                left: 80.0,
            }),
        input: InputKind::Gamepad,
        lines: &lines,
        map: Some(&map),
        terrain: &fake_terrain,
        table: &table,
        seed: SEED,
    };
    let pixels = draw(&shot, &fake_textures);
    check_golden("journal-people-tv-1920x1080", &pixels);
}

/// Each side tab holds its whole turned label, in each language, on a TV and on a desk, with
/// the keys or the buttons of the tabs (the TV tabs lost a part of their labels,
/// 2026-12-24).
#[test]
fn each_side_tab_holds_its_whole_label() {
    let (lines, map, table) = (fake_lines(), fake_map(), BindingTable::default());
    let tv = Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        });
    for language in [da_i18n::Language::English, da_i18n::Language::Spanish] {
        da_i18n::set_current(language);
        for (viewport, input) in [
            (tv, InputKind::Gamepad),
            (Viewport::new(1440.0, 900.0, 1.0), InputKind::Keyboard),
            (Viewport::new(1440.0, 900.0, 1.0), InputKind::Gamepad),
        ] {
            let shot = Shot {
                viewport,
                input,
                lines: &lines,
                map: Some(&map),
                terrain: &fake_terrain,
                table: &table,
                seed: SEED,
            };
            let (out, text) = build(&shot);
            let tabs: Vec<IntRect> = Section::ALL
                .iter()
                .map(|&section| {
                    find(&out.node, tab_id(section))
                        .and_then(|node| node.bounds)
                        .expect("a tab with bounds")
                })
                .collect();
            let labels = turned_labels(&out.part.items, &text);
            assert_eq!(
                labels.len(),
                tabs.len(),
                "{language:?} {input:?}: a label on each tab"
            );
            for (label, tab) in labels.iter().zip(&tabs) {
                assert!(
                    tab.intersection(label) == Some(*label),
                    "{language:?} {input:?} {}x{}: label {label:?} out of its tab {tab:?}",
                    viewport.width,
                    viewport.height,
                );
            }
        }
    }
    da_i18n::set_current(da_i18n::Language::English);
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

/// The device pixels of each line in a layer turned −90°, from the top of the scene down: the
/// line runs from the bottom up.
fn turned_labels(items: &[DrawItem], text: &Text) -> Vec<IntRect> {
    let mut labels: Vec<IntRect> = items
        .windows(2)
        .filter_map(|pair| match pair {
            [DrawItem::PushLayer(layer), DrawItem::Text(line)] => {
                let turn = layer
                    .transform
                    .filter(|turn| (turn.degrees + 90.0).abs() < 0.01)?;
                let width = text.layout_line(line).width;
                let (start, end) = (line.origin.x, line.origin.x + width);
                // A turn of −90° around the center takes x to y = center.y − (x − center.x).
                let top = turn.center.y - (end - turn.center.x);
                let bottom = turn.center.y - (start - turn.center.x);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "screen pixels"
                )]
                Some(IntRect::new(
                    turn.center.x as i32,
                    top.floor() as i32,
                    1,
                    (bottom.ceil() - top.floor()) as u32,
                ))
            }
            _ => None,
        })
        .collect();
    labels.sort_by_key(|label| label.y);
    labels
}

#[test]
fn journal_people_1440x900() {
    let (lines, map, table) = (fake_lines(), fake_map(), BindingTable::default());
    let shot = Shot {
        viewport: Viewport::new(1440.0, 900.0, 1.0),
        input: InputKind::Keyboard,
        lines: &lines,
        map: Some(&map),
        terrain: &fake_terrain,
        table: &table,
        seed: SEED,
    };
    let pixels = draw(&shot, &fake_textures);
    check_golden("journal-people-1440x900", &pixels);
    side_by_side(
        "journal-people-1440x900",
        "final-1440x900-people.png",
        &pixels,
    );
}

/// A phone in portrait at 3 device px for each CSS px, with touch, before the map is found.
#[test]
fn journal_people_390x844() {
    let (lines, table) = (fake_lines(), BindingTable::default());
    let shot = Shot {
        viewport: Viewport::new(390.0, 844.0, 3.0),
        input: InputKind::Touch,
        lines: &lines,
        map: None,
        terrain: &fake_terrain,
        table: &table,
        seed: SEED,
    };
    let pixels = draw(&shot, &fake_textures);
    check_golden("journal-people-390x844", &pixels);
    side_by_side(
        "journal-people-390x844",
        "final-390x844-people.png",
        &pixels,
    );
}

/// The original game, seed 0, the map revealed by the debug tool, with the talks of the
/// fake lines put on real cells and real tiles of the game (the tiles of the people of the
/// map).
#[test]
#[ignore = "needs the original game files in binary/"]
fn journal_original_1440x900() {
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).expect("an original game file");
    let game = da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_"))
        .expect("the game data");
    let mut play = Play::new(game, 0);
    play.start_world().expect("a new world");
    play.set_debug_mode(true);
    assert!(play.debug_action("reveal-map", Duration::ZERO));
    let map = play.world_map().expect("a world map");
    let people: Vec<(usize, u16, u16)> = map
        .cells
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| Some((index, cell.zone?, *cell.people.first()?)))
        .collect();
    assert!(!people.is_empty(), "the world has people");
    let mut lines = fake_lines();
    for (line, &(cell, zone, tile)) in lines.iter_mut().zip(people.iter().cycle()) {
        line.map_cell = Some(cell);
        line.zone = zone;
        if line.speaker != Speaker::Hero {
            line.speaker = Speaker::Tile(tile);
        }
    }
    let terrain = |zone| play.zone_terrain(zone);
    let shot = Shot {
        viewport: Viewport::new(1440.0, 900.0, 1.0),
        input: InputKind::Keyboard,
        lines: &lines,
        map: Some(&map),
        terrain: &terrain,
        table: play.binding_table(),
        seed: SEED,
    };
    let textures = |tiles: &[u16]| {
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
        vec![(
            TextureId::Tiles,
            Texture::new(
                u32::try_from(width).unwrap(),
                u32::try_from(rows * TILE).unwrap(),
                rgba,
            )
            .expect("the atlas size"),
        )]
    };
    let pixels = draw(&shot, &textures);
    check_golden("journal-original-1440x900", &pixels);
    side_by_side(
        "journal-original-1440x900",
        "final-1440x900-people.png",
        &pixels,
    );
}
