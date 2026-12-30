//! The data holocron, the journal of *Yoda Stories* (`da_ui_model::screens::journal_view::holo`),
//! drawn on the CPU, compared with golden pictures. The data is fake: invented talks, a small
//! world map and a fake tile atlas (nothing of the original game).

mod common;

use std::rc::Rc;

use da_engine::generator::Point;
use da_frontend::{
    BindingTable, CellMark, JournalEntry, JournalRequest, KeyStyle, MapCell, MapOverview, Speaker,
    Terrain,
};
use da_i18n::Language;
use da_ui_model::focus_look::{FocusLook, resolve};
use da_ui_model::input::detect::InputKind;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::layout::{Insets, Viewport, compute_layout};
use da_ui_model::screens::journal_view::book::Frame;
use da_ui_model::screens::journal_view::holo::{Kind, tab_rect};
use da_ui_model::screens::journal_view::map_sheet::cell_id;
use da_ui_model::screens::journal_view::{
    JournalScreen, JournalView, Section, journal_prompts, speaker_tile,
};
use da_ui_model::skin::Skin;
use da_ui_model::{Damage, Scene, TextureId};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text};

use tiny_skia::Pixmap;

use common::check_golden;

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

/// Places round the town at cell 44: one that needs an item, one that is done, two that the
/// hero did not visit.
fn fake_map() -> MapOverview {
    let mut cells: Vec<MapCell> = (0..SIDE * SIDE)
        .map(|_| MapCell {
            zone: None,
            visited: false,
            mark: None,
            ..zone(0)
        })
        .collect();
    let places = [23, 33, 34, 35, 42, 43, 44, 45, 46, 53, 54, 55, 64, 74];
    for (number, index) in (1_u16..).zip(places) {
        cells[index] = zone(number);
    }
    cells[44].mark = Some(CellMark::Town);
    cells[34] = MapCell {
        mark: Some(CellMark::Puzzle { solved: false }),
        text: Some("needs a part to open the way".to_owned()),
        needed_item: Some(441),
        people: vec![701],
        ..zone(3)
    };
    cells[54].mark = Some(CellMark::Puzzle { solved: true });
    for index in [23, 74] {
        cells[index].visited = false;
        cells[index].mark = Some(CellMark::Unvisited);
    }
    MapOverview {
        cells,
        hero: Point { x: 4, y: 4 },
        has_map: true,
    }
}

/// Invented talks, oldest first, with three open requests and one done request.
fn fake_journal() -> (Vec<JournalEntry>, Vec<JournalRequest>) {
    let talks: [(u32, usize, Speaker, bool, &str); 8] = [
        (
            0,
            44,
            Speaker::Hero,
            false,
            "The ship is safe behind the hill. Now I can look round.",
        ),
        (
            1,
            43,
            Speaker::Tile(700),
            true,
            "The generator stopped this morning. Without a POWER CONVERTER it stays dark here.",
        ),
        (
            2,
            34,
            Speaker::Tile(701),
            true,
            "Halt! This gate opens only for a person who carries an ID CARD. I had one, but the \
             wind took it over the river. Bring me another one and you can go through. I wait here.",
        ),
        (
            3,
            54,
            Speaker::Tile(702),
            true,
            "My LANTERN fell in the well. Can you get a new one?",
        ),
        (
            4,
            54,
            Speaker::Tile(702),
            false,
            "That is a good one. The path is yours.",
        ),
        (
            5,
            45,
            Speaker::Tile(703),
            true,
            "A SHOVEL! Give me a SHOVEL and I dig for you.",
        ),
        (
            6,
            46,
            Speaker::Tile(704),
            false,
            "Do not go south at night.",
        ),
        (6, 46, Speaker::Tile(704), false, "At noon it is worse."),
    ];
    let lines = (0..)
        .zip(talks)
        .map(
            |(sequence, (talk, cell, speaker, request, text))| JournalEntry {
                sequence,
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

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature of `Play::zone_terrain`"
)]
fn fake_terrain(zone: u16) -> Option<Terrain> {
    Some(Terrain::YODA[usize::from(zone) % Terrain::YODA.len()])
}

struct Shot {
    viewport: Viewport,
    input: InputKind,
    section: Section,
    /// The cell to click on the map: it opens the details.
    details: Option<usize>,
    /// The Siri Remote has the focus on the tabs.
    on_tabs: bool,
    /// The state of the lift on the Apple TV.
    look: FocusLook,
    language: Language,
    has_map: bool,
}

/// Draws the data holocron as `shot` says, with the colors and the lifts that the UI gives.
fn draw(shot: &Shot) -> Pixmap {
    da_i18n::set_current(shot.language);
    da_i18n::set_words(Skin::DeepSpace.words());
    let layout = compute_layout(shot.viewport.with_skin(Skin::DeepSpace));
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = shot.viewport.dpr as f32;
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(dpr);
    let painter = Painter::new(Rc::clone(&text));
    let table = BindingTable::default();
    let prompts = journal_prompts(shot.input, &table, PadFamily::Xbox, KeyStyle::Names);
    let map = fake_map();
    let (lines, requests) = fake_journal();
    let look = shot.viewport.tv.then_some(shot.look);
    let view = JournalView {
        layout: &layout,
        painter: &painter,
        input: shot.input,
        prompts: &prompts,
        lines: &lines,
        requests: &requests,
        map: shot.has_map.then_some(&map),
        has_map: shot.has_map,
        terrain: &fake_terrain,
        item_name: &|_| "ID Card".to_owned(),
        teleports: &[42],
        mention_named: &|_| None,
        written_names: &[],
        face: &|speaker| speaker_tile(speaker, Some(93)),
        focus_look: look,
    };
    let mut screen = JournalScreen::new();
    screen.set_section(shot.section);
    let mut out = screen.build(&view);
    if let Some(cell) = shot.details {
        screen.click(cell_id(cell));
        out = screen.build(&view);
    }
    if shot.on_tabs {
        screen.preview_section(shot.section);
        out = screen.build(&view);
    }
    let mark = out.take_focus_mark();
    let mut parts: Vec<_> = std::iter::once(out.part).chain(mark).collect();
    for part in &mut parts {
        Skin::DeepSpace.paint_journal(&mut part.items, &layout);
    }
    resolve(&mut parts, look);

    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(dpr);
    renderer.set_text(Rc::clone(&text));
    renderer.set_texture(TextureId::Tiles, common::tiles(24));
    renderer.set_texture(TextureId::Holocron, common::holocron());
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
        parts,
    };
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
}

fn check(name: &str, shot: &Shot) {
    check_golden(name, &draw(shot));
}

fn computer(section: Section) -> Shot {
    Shot {
        viewport: Viewport::new(1280.0, 800.0, 1.0),
        input: InputKind::Keyboard,
        section,
        details: None,
        on_tabs: false,
        look: FocusLook {
            pull: (0.0, 0.0),
            rise: 1.0,
        },
        language: Language::English,
        has_map: true,
    }
}

fn phone(section: Section) -> Shot {
    let insets = Insets {
        top: 59.0,
        right: 0.0,
        bottom: 34.0,
        left: 0.0,
    };
    Shot {
        viewport: Viewport::new(393.0, 852.0, 2.0).with_safe_area(insets),
        input: InputKind::Touch,
        ..computer(section)
    }
}

fn wide_phone(section: Section) -> Shot {
    let insets = Insets {
        top: 0.0,
        right: 59.0,
        bottom: 21.0,
        left: 59.0,
    };
    Shot {
        viewport: Viewport::new(852.0, 393.0, 2.0).with_safe_area(insets),
        input: InputKind::Touch,
        ..computer(section)
    }
}

/// An Apple TV: 1920 × 1080 points and the safe area of tvOS.
fn tv(section: Section) -> Shot {
    let insets = Insets {
        top: 60.0,
        right: 80.0,
        bottom: 60.0,
        left: 80.0,
    };
    Shot {
        viewport: Viewport::new(1920.0, 1080.0, 1.0)
            .with_tv(true)
            .with_safe_area(insets),
        input: InputKind::Gamepad,
        ..computer(section)
    }
}

#[test]
fn people_on_a_computer() {
    check("holocron-people-1280x800", &computer(Section::People));
}

#[test]
fn hints_on_a_computer() {
    check("holocron-hints-1280x800", &computer(Section::Hints));
}

#[test]
fn map_on_a_computer() {
    check("holocron-map-1280x800", &computer(Section::Map));
}

#[test]
fn map_details_on_a_computer_in_spanish() {
    let shot = Shot {
        details: Some(34),
        input: InputKind::Mouse,
        language: Language::Spanish,
        ..computer(Section::Map)
    };
    check("holocron-map-details-es-1280x800", &shot);
}

#[test]
fn people_on_a_phone() {
    check("holocron-people-393x852", &phone(Section::People));
}

#[test]
fn hints_on_a_phone() {
    check("holocron-hints-393x852", &phone(Section::Hints));
}

#[test]
fn map_on_a_phone_in_spanish() {
    let shot = Shot {
        language: Language::Spanish,
        ..phone(Section::Map)
    };
    check("holocron-map-es-393x852", &shot);
    let small = Shot {
        viewport: Viewport::new(320.0, 568.0, 2.0),
        ..shot
    };
    check("holocron-map-es-320x568", &small);
}

#[test]
fn map_details_on_a_phone() {
    let shot = Shot {
        details: Some(34),
        ..phone(Section::Map)
    };
    check("holocron-map-details-393x852", &shot);
}

#[test]
fn people_on_a_phone_on_its_side() {
    check("holocron-people-852x393", &wide_phone(Section::People));
}

#[test]
fn hints_on_a_phone_on_its_side() {
    check("holocron-hints-852x393", &wide_phone(Section::Hints));
}

#[test]
fn map_on_a_phone_on_its_side() {
    check("holocron-map-852x393", &wide_phone(Section::Map));
}

#[test]
fn people_on_a_tv() {
    check("holocron-people-tv-1920x1080", &tv(Section::People));
}

#[test]
fn hints_on_a_tv_with_the_focus_on_the_tabs() {
    let shot = Shot {
        on_tabs: true,
        ..tv(Section::Hints)
    };
    check("holocron-hints-tabs-tv-1920x1080", &shot);
}

#[test]
fn map_on_a_tv() {
    check("holocron-map-tv-1920x1080", &tv(Section::Map));
}

#[test]
fn before_the_locator_in_spanish() {
    for (name, section) in [
        (
            "holocron-people-no-locator-es-tv-1920x1080",
            Section::People,
        ),
        ("holocron-map-no-locator-es-tv-1920x1080", Section::Map),
    ] {
        let shot = Shot {
            has_map: false,
            on_tabs: true,
            language: Language::Spanish,
            ..tv(section)
        };
        check(name, &shot);
    }
}

#[test]
fn before_the_locator_on_a_phone() {
    let shot = Shot {
        has_map: false,
        ..phone(Section::People)
    };
    check("holocron-people-no-locator-393x852", &shot);
}

/// The open tab and the window are one surface: the pixels at the two sides of their join are
/// the same, in each form and for each tab, also while the focused tab grows and moves with the
/// thumb (the user, 2026-12-29).
#[test]
fn the_open_tab_goes_on_into_the_window() {
    for section in Section::ALL {
        let mut shots = vec![
            computer(section),
            phone(section),
            wide_phone(section),
            tv(section),
        ];
        let looks = [
            ((0.0, 0.0), 1.0),
            ((0.0, 0.0), 0.0),
            ((0.0, 0.0), 0.4),
            ((1.0, 1.0), 1.0),
            ((-1.0, -1.0), 1.0),
        ];
        shots.extend(looks.map(|(pull, rise)| Shot {
            on_tabs: true,
            look: FocusLook { pull, rise },
            ..tv(section)
        }));
        for shot in shots {
            let pixels = draw(&shot);
            let layout = compute_layout(shot.viewport.with_skin(Skin::DeepSpace));
            let frame = Frame::new(&layout);
            let kind = frame.hologram.expect("a data holocron");
            let index = Section::ALL.iter().position(|&own| own == section).unwrap();
            let tab = frame.rect(tab_rect(&frame, kind, index, true)).round_out();
            let (left, top) = (u32::try_from(tab.x).unwrap(), u32::try_from(tab.y).unwrap());
            let (right, bottom) = (left + tab.width, top + tab.height);
            let seam: Vec<[(u32, u32); 2]> = if kind == Kind::Tall {
                // The two rows are one period of the lines apart.
                let period = 6;
                (left + 4..right - 4)
                    .map(|x| [(x, bottom - period / 2), (x, bottom + period / 2)])
                    .collect()
            } else {
                // The thumb moves the edges of the tab.
                let inset = if shot.on_tabs { 14 } else { 5 };
                (top + inset..bottom - inset)
                    .map(|y| [(right - 3, y), (right + 2, y)])
                    .collect()
            };
            for [a, b] in seam {
                let color = |(x, y)| {
                    let pixel = pixels.pixel(x, y).expect("a pixel");
                    [pixel.red(), pixel.green(), pixel.blue()]
                };
                let (one, other) = (color(a), color(b));
                let step = one.iter().zip(other).map(|(a, b)| a.abs_diff(b)).max();
                assert!(
                    step <= Some(9),
                    "{kind:?} {section:?} on tabs {} {:?}: {one:?} at {a:?}, {other:?} at {b:?}",
                    shot.on_tabs,
                    shot.look
                );
            }
        }
    }
}
