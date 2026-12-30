//! Options (`da_ui_model::screens::options_view`), drawn on the CPU and compared with golden
//! pictures: each tab of the popup at 1440 × 900, and the bottom sheet at 390 × 844 (device
//! pixel ratio 3). With `DA_UI_SIDE_BY_SIDE=1`, each test also writes its picture next to the
//! closest reference screenshot of the deleted JS UI into
//! `docs/ui-rework/reference/side-by-side/`.

mod common;

use std::path::PathBuf;
use std::rc::Rc;

use da_frontend::{BindingTable, KeyStyle, Language, LanguageChoice, Synthesizer, Toggles};
use da_ui_model::dialogs::dialog_placement;
use da_ui_model::layout::{Viewport, compute_layout};
use da_ui_model::options::OptionsTab;
use da_ui_model::screens::options_view::{OptionsPage, OptionsValues, OptionsView};
use da_ui_model::screens::sheet::{self, SheetCtx};
use da_ui_model::theme::PAGE;
use da_ui_model::{
    Damage, DrawItem, IntRect, Paint, Part, PartId, RectF, Rgba, Scene, Shape, TextureId,
};

/// The world seed that the Game tab shows.
const SEED: i32 = 123_456_789;
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use common::check_golden;

/// The values of the reference screenshots: full volumes, difficulty 50, speed 50, the
/// Modern synthesizer.
fn values(debug: bool) -> OptionsValues {
    OptionsValues {
        volumes: [100; 3],
        difficulty: 50,
        speed_step: 5,
        toggles: Toggles::default(),
        debug,
        synthesizer: Synthesizer::Modern,
        // With the driver file of Windows 3.11 only.
        synthesizers: Synthesizer::ALL.map(|synthesizer| synthesizer != Synthesizer::Windows95),
        language: LanguageChoice::Automatic,
        invincible: None,
    }
}

fn draw(viewport: Viewport, tab: OptionsTab, debug: bool) -> Pixmap {
    draw_copied(viewport, tab, debug, false)
}

/// [`draw`]; `copied`: the Copy seed button shows that it copied the seed.
fn draw_copied(viewport: Viewport, tab: OptionsTab, debug: bool, copied: bool) -> Pixmap {
    draw_with(viewport, tab, debug, copied, None)
}

/// [`draw_copied`]; `opener`: the Options button of the HUD and its picture.
fn draw_with(
    viewport: Viewport,
    tab: OptionsTab,
    debug: bool,
    copied: bool,
    opener: Option<(RectF, &[DrawItem])>,
) -> Pixmap {
    draw_values(viewport, tab, &values(debug), copied, opener)
}

/// [`draw_with`] with the settings `values`. A game with cheats is Yoda Stories, with its skin.
fn draw_values(
    viewport: Viewport,
    tab: OptionsTab,
    values: &OptionsValues,
    copied: bool,
    opener: Option<(RectF, &[DrawItem])>,
) -> Pixmap {
    // The 1440 × 900 window stands for a desktop system (Quit and Minimize show), the
    // 390 × 844 sheet for a phone (they do not).
    let desktop = viewport.width >= 1000.0;
    let layout = compute_layout(viewport);
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = viewport.dpr as f32;
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(dpr);
    let painter = Painter::new(Rc::clone(&text));
    let placement = dialog_placement(Some(layout.options_popup));
    let yoda = values.invincible.is_some();

    let ctx = SheetCtx {
        layout: &layout,
        painter: &painter,
        placement,
        focus: None,
        hover: None,
        continue_prompt: None,
        back_prompt: None,
        second_prompt: None,
        focus_look: None,
        hologram: yoda,
    };
    let table = BindingTable::default();
    let mut page = OptionsPage::new();
    page.set_tab(tab);
    page.reset();
    let mut out = page.build(&OptionsView {
        sheet: &ctx,
        values,
        table: &table,
        key_style: KeyStyle::Names,
        connected: None,
        sound_font_note: None,
        automatic_language: Language::English,
        seed: Some(SEED),
        jedi_items: "The Force, Blaster, Blaster Rifle, Thermal Detonator × 5",
        copy: true,
        copied,
        files: desktop,
        share: false,
        quit: desktop,
        minimize: desktop,
        opener,
    });
    if yoda {
        da_ui_model::hologram::paint_dialog(&mut out.part.items, sheet::unit(&layout));
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "screen sizes"
    )]
    let (width, height) = (
        (viewport.width * viewport.dpr).round() as u32,
        (viewport.height * viewport.dpr).round() as u32,
    );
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
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(dpr);
    renderer.set_text(Rc::clone(&text));
    renderer.set_texture(TextureId::Holocron, common::holocron());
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
    let left = Pixmap::load_png(docs.join("options").join(reference)).expect("the reference");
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

fn check(name: &str, reference: &str, viewport: Viewport, tab: OptionsTab, debug: bool) {
    let pixels = draw(viewport, tab, debug);
    check_golden(name, &pixels);
    side_by_side(name, reference, &pixels);
}

fn desk() -> Viewport {
    Viewport::new(1440.0, 900.0, 1.0)
}

#[test]
fn options_sound_1440x900() {
    check(
        "options-sound-1440x900",
        "desk-1440x900-sound.png",
        desk(),
        OptionsTab::Sound,
        false,
    );
}

#[test]
fn options_game_1440x900() {
    check(
        "options-game-1440x900",
        "desk-1440x900-game.png",
        desk(),
        OptionsTab::Game,
        false,
    );
}

/// The Copy seed button after a copy: a check and "Seed copied" in green, as wide as before.
#[test]
fn options_game_seed_copied_1440x900() {
    check_golden(
        "options-game-seed-copied-1440x900",
        &draw_copied(desk(), OptionsTab::Game, false, true),
    );
}

#[test]
fn options_controls_1440x900() {
    check(
        "options-controls-1440x900",
        "desk-1440x900-controls.png",
        desk(),
        OptionsTab::Controls,
        false,
    );
}

#[test]
fn options_debug_1440x900() {
    check(
        "options-debug-1440x900",
        "debug-1440x900-debug.png",
        desk(),
        OptionsTab::Debug,
        true,
    );
}

#[test]
fn options_sheet_sound_390x844() {
    check(
        "options-sheet-sound-390x844",
        "phone-390x844-sound.png",
        Viewport::new(390.0, 844.0, 3.0),
        OptionsTab::Sound,
        false,
    );
}

#[test]
fn options_sheet_controls_390x844() {
    check(
        "options-sheet-controls-390x844",
        "phone-390x844-controls.png",
        Viewport::new(390.0, 844.0, 3.0),
        OptionsTab::Controls,
        false,
    );
}

/// Settings as a popover under the Options button (here a gold box in the place of the
/// button of the HUD at 1440 × 900), with the button over the blur.
#[test]
fn options_popover_1440x900() {
    let button = RectF::new(1138.0, 76.0, 107.0, 42.0);
    let items = [DrawItem::Fill {
        shape: Shape::Rect(button),
        paint: Paint::Solid(Rgba::rgb(217, 164, 65)),
    }];
    check_golden(
        "options-popover-1440x900",
        &draw_with(
            desk(),
            OptionsTab::Sound,
            false,
            false,
            Some((button, &items)),
        ),
    );
}

/// The Game tab of Yoda Stories, in a window as high as all its rows: the cheats are last.
#[test]
fn the_game_tab_of_yoda_stories_has_the_cheats() {
    let values = OptionsValues {
        invincible: Some(true),
        ..values(false)
    };
    let pixels = draw_values(
        Viewport::new(1000.0, 1300.0, 1.0),
        OptionsTab::Game,
        &values,
        false,
        None,
    );
    check_golden("options-game-cheats-1000x1300", &pixels);
    for (name, width, height) in [("phone", 390.0, 844.0), ("wide-phone", 844.0, 390.0)] {
        let phone = Viewport::new(width, height, 1.0);
        let pixels = draw_values(phone, OptionsTab::Game, &values, false, None);
        check_golden(&format!("options-yoda-{name}"), &pixels);
    }
}

#[test]
fn the_game_tab_on_a_phone_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    let phone = Viewport::new(390.0, 844.0, 1.0);
    let pixels = draw(phone, OptionsTab::Game, false);
    check_golden("options-game-phone-es", &pixels);
}
