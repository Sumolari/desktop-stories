//! Options (`da_ui_model::screens::options_view`), drawn on the CPU and compared with golden
//! pictures: each tab of the popup at 1440 × 900, and the bottom sheet at 390 × 844 (device
//! pixel ratio 3). With `DA_UI_SIDE_BY_SIDE=1`, each test also writes its picture next to the
//! closest reference screenshot of the deleted JS UI into
//! `docs/ui-rework/reference/side-by-side/`.

mod common;

use std::path::PathBuf;
use std::rc::Rc;

use std::time::Duration;

use da_frontend::{
    BindingTable, Chord, KeyStyle, Language, LanguageChoice, Synthesizer, Toggle, Toggles,
    UiAction, Volume,
};
use da_input::{Control, Direction8, KeyCode};
use da_ui_model::dialogs::dialog_placement;
use da_ui_model::focus_look::FocusLook;
use da_ui_model::input::detect::InputKind;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::layout::{Viewport, compute_layout};
use da_ui_model::options::{BindingCore, OptionsTab, PadState};
use da_ui_model::screens::ScreenKey;
use da_ui_model::screens::options_view::{
    OptionsCore, OptionsPage, OptionsValues, OptionsView, ids,
};
use da_ui_model::screens::sheet::{self, SheetCtx};
use da_ui_model::theme::PAGE;
use da_ui_model::{
    Damage, DrawItem, IntRect, Paint, Part, PartId, PointF, RectF, Rgba, Scene, Shape, TextureId,
    WidgetId,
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
    let look = Look {
        copied,
        opener,
        ..Look::default()
    };
    draw_look(viewport, tab, values, &look)
}

/// What a picture shows more than the values.
#[derive(Default)]
struct Look<'a> {
    copied: bool,
    opener: Option<(RectF, &'a [DrawItem])>,
    table: BindingTable,
    input: Option<InputKind>,
    connected: Option<PadFamily>,
    /// What the player does before the picture.
    steps: Vec<Step>,
}

enum Step {
    Press(WidgetId),
    Key(KeyCode),
    /// A key that the game does not know.
    UnknownKey,
    Button(usize),
    /// The time of a frame, in ms.
    Time(u64),
}

/// The row of `action` in the Controls tab.
fn row(action: UiAction) -> Step {
    let index = UiAction::ALL.iter().position(|&other| other == action);
    Step::Press(WidgetId(ids::ROW_FIRST + index.unwrap() as u64))
}

fn take(page: &mut OptionsPage, core: &mut FakeCore, step: &Step) {
    let key = |code| ScreenKey {
        code,
        ..ScreenKey::down(KeyCode::KeyA)
    };
    match *step {
        Step::Press(id) => {
            page.click(core, id, PointF::new(0.0, 0.0));
        }
        Step::Key(pressed) => {
            page.key(core, &key(Some(pressed)));
            page.key(core, &ScreenKey::up(pressed));
        }
        Step::UnknownKey => {
            page.key(core, &key(None));
        }
        Step::Button(button) => {
            let state = PadState {
                buttons: (0..17).map(|index| index == button).collect(),
                axes: Vec::new(),
            };
            page.gamepad(core, 0, &state, false);
        }
        Step::Time(time) => {
            page.tick(Duration::from_millis(time));
        }
    }
}

/// The bindings; the other settings do not change.
struct FakeCore(BindingTable);

impl BindingCore for FakeCore {
    fn binding_table(&self) -> &BindingTable {
        &self.0
    }

    fn set_ui_binding(&mut self, action: UiAction, chords: &[Chord]) {
        self.0.set(action, chords);
    }

    fn reset_ui_binding(&mut self, action: UiAction) {
        self.0.reset(action);
    }

    fn reset_ui_bindings(&mut self) {
        self.0.reset_all();
    }
}

impl OptionsCore for FakeCore {
    fn volume(&self, _: Volume) -> u8 {
        100
    }
    fn set_volume(&mut self, _: Volume, _: u8) {}
    fn difficulty(&self) -> u16 {
        50
    }
    fn set_difficulty(&mut self, _: u16) {}
    fn tick_length(&self) -> Duration {
        Duration::from_millis(140)
    }
    fn set_tick_length(&mut self, _: Duration) {}
    fn toggles(&self) -> Toggles {
        Toggles::default()
    }
    fn set_toggle(&mut self, _: Toggle, _: bool) {}
    fn debug_mode(&self) -> bool {
        false
    }
    fn synthesizer(&self) -> Synthesizer {
        Synthesizer::Modern
    }
    fn synthesizers(&self) -> Vec<Synthesizer> {
        Vec::new()
    }
    fn set_synthesizer(&mut self, _: Synthesizer) {}
    fn language_choice(&self) -> LanguageChoice {
        LanguageChoice::Automatic
    }
    fn set_language_choice(&mut self, _: LanguageChoice) {}
    fn invincible(&self) -> Option<bool> {
        None
    }
}

fn draw_look(
    viewport: Viewport,
    tab: OptionsTab,
    values: &OptionsValues,
    look: &Look<'_>,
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
        focus_look: viewport.tv.then_some(FocusLook {
            pull: (0.0, 0.0),
            rise: 1.0,
        }),
        hologram: yoda,
    };
    let mut page = OptionsPage::new();
    page.set_tab(tab);
    page.reset();
    let mut core = FakeCore(look.table.clone());
    let build = |page: &mut OptionsPage, core: &FakeCore| {
        page.build(&OptionsView {
            sheet: &ctx,
            values,
            table: &core.0,
            key_style: KeyStyle::Names,
            input: look.input.unwrap_or(InputKind::Keyboard),
            connected: look.connected,
            sound_font_note: None,
            automatic_language: Language::English,
            seed: Some(SEED),
            jedi_items: "The Force, Blaster, Blaster Rifle, Thermal Detonator × 5",
            copy: true,
            copied: look.copied,
            files: desktop,
            share: false,
            app_icon: desktop,
            quit: desktop,
            minimize: desktop,
            opener: look.opener,
        })
    };
    let mut out = build(&mut page, &core);
    for step in &look.steps {
        take(&mut page, &mut core, step);
        out = build(&mut page, &core);
    }
    let mut own: Vec<Part> = [out.part].into_iter().chain(out.question).collect();
    if yoda {
        for part in &mut own {
            da_ui_model::hologram::paint_dialog(&mut part.items, sheet::unit(&layout));
        }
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
    let mut parts = vec![background];
    parts.append(&mut own);
    da_ui_model::focus_look::resolve(&mut parts, ctx.focus_look);
    let scene = Scene {
        width,
        height,
        parts,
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

/// The gamepad icons on a hologram: in one row, and in rows of four on a phone.
#[test]
fn the_gamepad_icons_of_yoda_stories() {
    let values = OptionsValues {
        invincible: Some(false),
        ..values(false)
    };
    for (name, viewport) in [
        ("1440x900", desk()),
        ("phone", Viewport::new(390.0, 844.0, 2.0)),
        ("small-phone", Viewport::new(320.0, 568.0, 2.0)),
    ] {
        let pixels = draw_values(viewport, OptionsTab::Controls, &values, false, None);
        check_golden(&format!("options-yoda-controls-{name}"), &pixels);
    }
}

/// The focus on the open tab of a hologram lifts it on the Apple TV.
#[test]
fn the_focus_on_a_tab_of_yoda_stories_on_a_tv() {
    let values = OptionsValues {
        invincible: Some(false),
        ..values(false)
    };
    let tv = Viewport::new(1920.0, 1080.0, 1.0).with_tv(true);
    let pixels = draw_values(tv, OptionsTab::Game, &values, false, None);
    check_golden("options-yoda-tab-focus-tv", &pixels);
}

/// An action with other keys than its first ones; Reset all can be pressed.
#[test]
fn an_action_with_a_key_of_the_player() {
    let mut table = BindingTable::default();
    let key = Chord::new(Control::Key(KeyCode::KeyK));
    table.set(UiAction::Walk(Direction8::Down), &[key]);
    let look = Look {
        table,
        ..Look::default()
    };
    for (name, viewport) in [
        ("1440x900", desk()),
        ("phone", Viewport::new(390.0, 844.0, 2.0)),
    ] {
        let pixels = draw_look(viewport, OptionsTab::Controls, &values(false), &look);
        check_golden(&format!("options-changed-action-{name}"), &pixels);
    }
}

/// The smallest phone with the longest texts.
#[test]
fn the_settings_on_a_small_phone_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    let phone = Viewport::new(320.0, 780.0, 2.0);
    for (game, invincible) in [("indy", None), ("yoda", Some(false))] {
        let values = OptionsValues {
            invincible,
            ..values(false)
        };
        for (name, tab) in [
            ("game", OptionsTab::Game),
            ("controls", OptionsTab::Controls),
        ] {
            let pixels = draw_values(phone, tab, &values, false, None);
            check_golden(&format!("options-small-phone-{name}-{game}-es"), &pixels);
        }
    }
}

/// The flows of a change of a control: one picture for each step.
#[test]
fn the_change_of_a_key() {
    use Step::{Key, Press, UnknownKey};
    let attack = || row(UiAction::Attack);
    let add = || Press(ids::ADD_KEY);
    let wide = Viewport::new(600.0, 760.0, 1.0);
    let steps: [(&str, Vec<Step>); 10] = [
        ("page", vec![attack()]),
        ("wait", vec![attack(), add()]),
        ("unknown", vec![attack(), add(), UnknownKey]),
        ("other-use", vec![attack(), add(), Key(KeyCode::KeyF)]),
        (
            "moved",
            vec![
                attack(),
                add(),
                Key(KeyCode::KeyF),
                Press(ids::QUESTION_RED),
                Press(ids::DONE),
            ],
        ),
        (
            "no-key",
            vec![attack(), Press(WidgetId(ids::KEY_CHIP_FIRST))],
        ),
        (
            "reset",
            vec![attack(), add(), Key(KeyCode::KeyK), Press(ids::RESET_ONE)],
        ),
        (
            "reset-all",
            vec![
                attack(),
                add(),
                Key(KeyCode::KeyK),
                Press(ids::DONE),
                Press(ids::RESET_ALL),
            ],
        ),
        ("always", vec![row(UiAction::Options)]),
        (
            "no-controls",
            vec![
                row(UiAction::Help),
                Press(WidgetId(ids::KEY_CHIP_FIRST)),
                Press(WidgetId(ids::KEY_CHIP_FIRST)),
                Press(WidgetId(ids::KEY_CHIP_FIRST)),
                Press(WidgetId(ids::PAD_CHIP_FIRST)),
                Press(ids::DONE),
                Press(ids::CLOSE),
            ],
        ),
    ];
    for (name, steps) in steps {
        let look = Look {
            steps,
            ..Look::default()
        };
        let pixels = draw_look(wide, OptionsTab::Controls, &values(false), &look);
        check_golden(&format!("options-key-{name}"), &pixels);
    }
}

#[test]
fn the_change_of_a_key_on_a_small_phone() {
    use Step::{Key, Press};
    let phone = Viewport::new(320.0, 640.0, 2.0);
    let all = || {
        vec![
            row(UiAction::Attack),
            Press(ids::ADD_KEY),
            Key(KeyCode::KeyF),
            Press(ids::QUESTION_RED),
            Press(ids::DONE),
        ]
    };
    for (language, code) in [(Language::English, "en"), (Language::Spanish, "es")] {
        da_i18n::set_current(language);
        for (name, count) in [("page", 1), ("wait", 2), ("other-use", 3), ("moved", 5)] {
            let look = Look {
                input: Some(InputKind::Touch),
                steps: all().into_iter().take(count).collect(),
                ..Look::default()
            };
            let yoda = OptionsValues {
                invincible: Some(false),
                ..values(false)
            };
            let values = if code == "es" { yoda } else { values(false) };
            let pixels = draw_look(phone, OptionsTab::Controls, &values, &look);
            check_golden(&format!("options-key-small-phone-{name}-{code}"), &pixels);
        }
    }
}

/// With a gamepad on a TV, the buttons are first and the wait ends alone.
#[test]
fn the_change_of_a_button_on_a_tv() {
    use Step::{Button, Press, Time};
    let tv = Viewport::new(1920.0, 1080.0, 1.0).with_tv(true);
    let yoda = OptionsValues {
        invincible: Some(false),
        ..values(false)
    };
    let attack = || row(UiAction::Attack);
    let add = || Press(ids::ADD_PAD);
    let right_shoulder = 5;
    let steps: [(&str, PadFamily, Vec<Step>); 5] = [
        ("page", PadFamily::Xbox, vec![attack()]),
        (
            "wait",
            PadFamily::DualSense,
            vec![attack(), add(), Time(0), Time(2000)],
        ),
        (
            "other-use",
            PadFamily::Xbox,
            vec![attack(), add(), Button(right_shoulder)],
        ),
        (
            "moved",
            PadFamily::Xbox,
            vec![
                attack(),
                add(),
                Button(right_shoulder),
                Press(ids::QUESTION_RED),
                Press(ids::DONE),
            ],
        ),
        ("siri-remote", PadFamily::SiriRemote, vec![]),
    ];
    for (name, family, steps) in steps {
        let look = Look {
            input: Some(InputKind::Gamepad),
            connected: Some(family),
            steps,
            ..Look::default()
        };
        let pixels = draw_look(tv, OptionsTab::Controls, &yoda, &look);
        check_golden(&format!("options-button-tv-{name}"), &pixels);
    }
}
