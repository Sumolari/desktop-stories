//! The dialogs (`da_ui_model::screens::dialog_view`), drawn on the CPU at 1440 × 900 over a
//! plain page, compared with golden pictures. The state comes from a fake core.
//!
//! With `DA_UI_SIDE_BY_SIDE=1`, the test also writes each picture next to the reference
//! screenshot of the deleted JS UI into `docs/ui-rework/reference/side-by-side/`, for a check
//! by eye (answer 52). The references show the HUD behind the dialog; these pictures do not.

mod common;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use da_engine::GameEnd;
use da_formats::help::Help;
use da_ui_model::dialogs::{DialogCore, DialogId, Dialogs, GameView, dialog_placement};
use da_ui_model::input::prompts::PromptSymbol;
use da_ui_model::input::symbols::KeyCap;
use da_ui_model::layout::{Viewport, compute_layout};
use da_ui_model::screens::dialog_view::{self, DialogExtras, widget_id};
use da_ui_model::screens::sheet::SheetCtx;
use da_ui_model::screens::{ScreenCore, ScreenStack};
use da_ui_model::{Damage, DrawItem, IntRect, Part, PartId, Scene, theme};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use common::check_golden;

/// The state of the game that the dialogs read.
#[derive(Default)]
struct FakeCore {
    view: GameView,
    can_save: bool,
}

impl ScreenCore for FakeCore {
    fn set_journal_open(&mut self, _open: bool) {}
    fn set_overlay_open(&mut self, _open: bool, _time: Duration) {}
}

impl DialogCore for FakeCore {
    fn game_view(&self) -> GameView {
        self.view.clone()
    }
    fn answer_dialog(&mut self, _ok: bool, _time: Duration) {}
    fn new_world_command(&mut self, _time: Duration) {}
    fn replay_story_command(&mut self, _time: Duration) {}
    fn world_size(&self) -> u16 {
        2
    }
    fn set_world_size(&mut self, _size: u16) {}
    fn can_save_world(&self) -> bool {
        self.can_save
    }
    fn save_world_command(&mut self, _time: Duration) {}
    fn open_world(&mut self, _bytes: &[u8], _time: Duration) {}
    fn opened_without_journal(&self) -> bool {
        true
    }
    fn help_file(&self) -> Option<&Help> {
        None
    }
}

/// The dialogs with `dialog` open, as the game would open it.
fn dialogs(dialog: DialogId, can_save: bool) -> Dialogs {
    let mut core = FakeCore {
        can_save,
        ..FakeCore::default()
    };
    let mut stack = ScreenStack::new();
    let mut dialogs = Dialogs::new();
    let time = Duration::ZERO;
    match dialog {
        DialogId::StoryComplete => {
            core.view.ended = Some(GameEnd::Won);
            core.view.score = Some(1234);
            dialogs.follow_game(&mut core, &mut stack, time);
        }
        DialogId::GameMessage => {
            core.view.dialog = vec![
                "¿Quieres empezar una nueva aventura?".to_owned(),
                "Se perderá la partida actual.".to_owned(),
                "Sí: Enter, S o Y   No: N".to_owned(),
            ];
            dialogs.follow_game(&mut core, &mut stack, time);
        }
        _ => dialogs.open(&mut core, &mut stack, dialog, time),
    }
    dialogs
}

/// Draws `dialog` on a plain page with the keyboard prompts, the focus on the primary
/// button.
fn draw(dialog: DialogId, can_save: bool) -> Pixmap {
    let viewport = Viewport::new(1440.0, 900.0, 1.0);
    let layout = compute_layout(viewport);
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(1.0);
    let painter = Painter::new(Rc::clone(&text));
    let ctx = SheetCtx {
        layout: &layout,
        painter: &painter,
        placement: dialog_placement(Some(layout.options_popup)),
        focus: Some(widget_id::CONTINUE),
        continue_prompt: Some(PromptSymbol::Keys(vec![vec![KeyCap::Text("E".to_owned())]])),
        back_prompt: None,
    };
    let extras = DialogExtras {
        can_save,
        menu_keys: true,
        ctrl: "⌃",
        close_button: false,
    };
    let sheet = dialog_view::build(&ctx, &dialogs(dialog, can_save), dialog, &extras)
        .expect("a dialog sheet");
    let (width, height) = (1440, 900);
    let window = IntRect::new(0, 0, width, height);
    let scene = Scene {
        width,
        height,
        parts: vec![
            Part {
                id: PartId(1),
                bounds: window,
                items: vec![DrawItem::FillRect {
                    rect: window,
                    color: theme::PAGE,
                }],
            },
            Part {
                id: PartId(200),
                bounds: window,
                items: sheet.items,
            },
        ],
    };
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(1.0);
    renderer.set_text(Rc::clone(&text));
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
}

/// With `DA_UI_SIDE_BY_SIDE=1`: the reference screenshot on the left, the Rust picture on the
/// right, into the internal folder `docs/ui-rework/reference/side-by-side/`.
fn side_by_side(name: &str, pixels: &Pixmap) {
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
    let left =
        Pixmap::load_png(docs.join("dialogs").join(format!("{name}.png"))).expect("the reference");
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
    out.save_png(folder.join(format!("dialog-{name}.png")))
        .expect("the side-by-side picture");
}

fn check(dialog: DialogId, can_save: bool, name: &str) {
    let pixels = draw(dialog, can_save);
    check_golden(&format!("dialog-{name}-1440x900"), &pixels);
    side_by_side(&format!("{name}-1440x900"), &pixels);
}

#[test]
fn new_game() {
    check(DialogId::NewGame, true, "new-game");
}

#[test]
fn save_game() {
    check(DialogId::SaveGame, true, "save-game");
}

#[test]
fn save_game_when_the_game_cannot_save() {
    let pixels = draw(DialogId::SaveGame, false);
    check_golden("dialog-cannot-save-1440x900", &pixels);
}

#[test]
fn open_game() {
    check(DialogId::OpenGame, true, "open-game");
}

#[test]
fn no_journal() {
    check(DialogId::NoJournal, true, "no-journal");
}

#[test]
fn story_complete() {
    check(DialogId::StoryComplete, true, "story-complete");
}

#[test]
fn game_over() {
    check(DialogId::GameOver, true, "game-over");
}

#[test]
fn game_message() {
    check(DialogId::GameMessage, true, "game-message");
}
