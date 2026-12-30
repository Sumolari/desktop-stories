//! Help and About (`da_ui_model::screens::help`, `da_ui_model::screens::about`), drawn on
//! the CPU at 1440 × 900, compared with golden pictures.
//!
//! The always-on tests use a small fake help file. The tests with the help file of the game
//! need `binary/deskadv.hl_`, which is not in the repository: they are ignored by default,
//! as in `crates/da-frontend/tests/original_data.rs`. Put the file in `binary/` and run
//! `cargo test -- --ignored`. With `DA_UI_SIDE_BY_SIDE=1`, each test also writes its
//! picture next to the closest reference screenshot of the deleted JS UI into
//! `docs/ui-rework/reference/side-by-side/`.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use da_formats::help::{Help as HelpFile, Picture, Span, Topic};
use da_ui_model::dialogs::{DialogPlacement, HelpNavigation, about_notices};
use da_ui_model::hologram::paint_dialog;
use da_ui_model::layout::{Viewport, compute_layout};
use da_ui_model::screens::about::{AboutScreen, AboutView};
use da_ui_model::screens::help::{HelpScreen, HelpView, PageOut, picture_rgba, picture_texture};
use da_ui_model::screens::sheet::SheetCtx;
use da_ui_model::theme::PAGE;
use da_ui_model::{Damage, DrawItem, IntRect, Part, PartId, Scene, TextureId};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text, Texture};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use common::check_golden;

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 900;

fn text(words: &str) -> Span {
    Span::Text(words.to_owned())
}

fn link(words: &str, topic: usize, popup: bool) -> Span {
    Span::Link {
        text: words.to_owned(),
        topic: Some(topic),
        popup,
    }
}

/// A fake help file: contents, a topic with pictures and links, and a note.
fn fake_help() -> HelpFile {
    let mut pictures = BTreeMap::new();
    for (number, color) in [(1, [0x6B, 0x5A, 0x3E]), (2, [0x2A, 0x1D, 0x10])] {
        let pixels = (0_usize..24 * 24)
            .map(|at| {
                let (x, y) = (at % 24, at / 24);
                let edge = x == 0 || y == 0 || x == 23 || y == 23;
                let dot = x.abs_diff(12) + y.abs_diff(12) < 6;
                if edge || dot {
                    color
                } else {
                    [0xD8, 0xCB, 0x9C]
                }
            })
            .collect();
        pictures.insert(
            number,
            Picture {
                width: 24,
                height: 24,
                pixels,
            },
        );
    }
    let filler = "The zones that you visit get light on the map, and some of them show \
                  special marks. Here is what each one of them means for your travel.";
    HelpFile {
        title: "Help".to_owned(),
        topics: vec![
            Topic {
                title: "Help Contents".to_owned(),
                paragraphs: vec![
                    vec![text("Contents")],
                    vec![link("THE STORY", 1, false)],
                    vec![link("HOW TO PLAY", 1, false)],
                    vec![link("THE MAP", 1, false)],
                    vec![link("KEYBOARD", 1, false)],
                ],
            },
            Topic {
                title: "The marks of the map".to_owned(),
                paragraphs: vec![
                    vec![text(filler)],
                    vec![
                        Span::Picture(1),
                        Span::Tab,
                        text("Home - the base of the expedition. All games start here. Talk "),
                        text("with everyone that you meet; see the "),
                        link("hints", 2, true),
                        text(" and the "),
                        link("keyboard", 0, false),
                        text(" topic."),
                    ],
                    vec![
                        Span::Picture(1),
                        Span::Tab,
                        Span::Picture(2),
                        Span::Tab,
                        text(&format!("Puzzles - {filler} {filler}")),
                    ],
                    vec![text(filler)],
                    vec![text(filler)],
                    vec![text(filler)],
                ],
            },
            Topic {
                title: "Hints".to_owned(),
                paragraphs: vec![vec![text("Talk with people two times.")]],
            },
        ],
        pictures,
    }
}

/// The help file of the game from `binary/`.
fn original_help() -> HelpFile {
    let path = da_test_data::INDY_SPANISH.folder().join("deskadv.hl_");
    let bytes = std::fs::read(path).expect("the original help file");
    let bytes = da_formats::szdd::expand_if_packed(&bytes).expect("an SZDD file");
    da_formats::help::read(&bytes).expect("a help file")
}

fn renderer(text: &Rc<Text>) -> CpuRenderer {
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(1.0);
    renderer.set_text(Rc::clone(text));
    renderer.set_texture(TextureId::Holocron, common::holocron());
    renderer
}

fn draw(renderer: &mut CpuRenderer, (width, height): (u32, u32), out: PageOut) -> Pixmap {
    let background = Part {
        id: PartId(1),
        bounds: IntRect::new(0, 0, width, height),
        items: vec![DrawItem::FillRect {
            rect: IntRect::new(0, 0, width, height),
            color: PAGE,
        }],
    };
    let scene = Scene {
        width,
        height,
        parts: vec![background, out.part],
    };
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
}

fn draw_help(help: &HelpFile, topic: usize, hologram: bool) -> Pixmap {
    draw_help_note(help, topic, None, hologram)
}

fn draw_help_note(help: &HelpFile, topic: usize, note: Option<usize>, hologram: bool) -> Pixmap {
    let layout = compute_layout(Viewport::new(f64::from(WIDTH), f64::from(HEIGHT), 1.0));
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(1.0);
    let painter = Painter::new(Rc::clone(&text));
    let ctx = SheetCtx {
        layout: &layout,
        painter: &painter,
        placement: DialogPlacement::Popup,
        focus: None,
        hover: None,
        continue_prompt: None,
        back_prompt: None,
        second_prompt: None,
        focus_look: None,
        hologram,
    };
    let mut navigation = HelpNavigation::new(help.topics.len());
    navigation.go(topic);
    let mut out = HelpScreen::new().build(&HelpView {
        sheet: &ctx,
        help: Some(help),
        navigation: &navigation,
        note,
    });
    if hologram {
        paint_dialog(&mut out.part.items, 1.0);
    }
    let mut renderer = renderer(&text);
    for &number in &out.pictures {
        let (width, height, rgba) = picture_rgba(help, number).expect("a picture");
        renderer.set_texture(
            picture_texture(number),
            Texture::new(width, height, rgba).expect("the picture size"),
        );
    }
    draw(&mut renderer, (WIDTH, HEIGHT), out)
}

fn desk() -> Viewport {
    Viewport::new(f64::from(WIDTH), f64::from(HEIGHT), 1.0)
}

fn draw_about(viewport: Viewport, hologram: bool) -> Pixmap {
    let layout = compute_layout(viewport);
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(1.0);
    let painter = Painter::new(Rc::clone(&text));
    let ctx = SheetCtx {
        layout: &layout,
        painter: &painter,
        placement: DialogPlacement::Popup,
        focus: None,
        hover: None,
        continue_prompt: None,
        back_prompt: None,
        second_prompt: None,
        focus_look: None,
        hologram,
    };
    let notices = about_notices();
    let mut out = AboutScreen::new().build(&AboutView {
        sheet: &ctx,
        notices: &notices,
    });
    if hologram {
        paint_dialog(&mut out.part.items, 1.0);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number of px"
    )]
    let size = (viewport.width as u32, viewport.height as u32);
    draw(&mut renderer(&text), size, out)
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
    let left = Pixmap::load_png(docs.join("dialogs").join(reference)).expect("the reference");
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
fn help_contents_1440x900() {
    let pixels = draw_help(&fake_help(), 0, false);
    check_golden("help-contents-1440x900", &pixels);
    side_by_side(
        "help-contents-1440x900",
        "help-contents-1440x900.png",
        &pixels,
    );
}

#[test]
fn help_topic_1440x900() {
    let pixels = draw_help(&fake_help(), 1, false);
    check_golden("help-topic-1440x900", &pixels);
    side_by_side("help-topic-1440x900", "help-1440x900.png", &pixels);
}

#[test]
fn about_1440x900() {
    let pixels = draw_about(desk(), false);
    check_golden("about-1440x900", &pixels);
    side_by_side("about-1440x900", "about-1440x900.png", &pixels);
}

/// Help and About of *Yoda Stories* are holograms, with light text on dark glass.
#[test]
fn the_pages_of_yoda_stories_are_holograms() {
    let help = draw_help(&fake_help(), 1, true);
    check_golden("help-topic-yoda-1440x900", &help);
    let note = draw_help_note(&fake_help(), 1, Some(0), true);
    check_golden("help-note-yoda-1440x900", &note);
    check_golden("about-yoda-1440x900", &draw_about(desk(), true));
}

#[test]
fn about_on_a_small_phone_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    let phone = Viewport::new(320.0, 780.0, 1.0);
    for (game, hologram) in [("indy", false), ("yoda", true)] {
        check_golden(
            &format!("about-small-phone-{game}-es"),
            &draw_about(phone, hologram),
        );
    }
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn help_original_contents_1440x900() {
    let pixels = draw_help(&original_help(), 0, false);
    check_golden("help-original-contents-1440x900", &pixels);
    side_by_side(
        "help-original-contents-1440x900",
        "help-contents-1440x900.png",
        &pixels,
    );
}

/// The topic of the map marks, as in the reference screenshot.
#[test]
#[ignore = "needs the original game files in binary/"]
fn help_original_map_marks_1440x900() {
    let help = original_help();
    let topic = help
        .topics
        .iter()
        .position(|topic| topic.title.contains("símbolos del mapa"))
        .expect("the topic of the map marks");
    let pixels = draw_help(&help, topic, false);
    check_golden("help-original-map-marks-1440x900", &pixels);
    side_by_side(
        "help-original-map-marks-1440x900",
        "help-1440x900.png",
        &pixels,
    );
}
