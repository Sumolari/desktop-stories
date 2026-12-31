//! The host API of the Rust UI on the web (section 8.1 of `docs/ui-rework/rust-ui-plan.md`).
//! The work that is the same on all hosts is in `da_ui_host`.
//!
//! The page (`web/app/ui-host.js`) calls these functions in this order:
//! 1. [`WebGame::ui_start`] with the platform name of the browser, its pointers, and the debug mode (`?debug`).
//! 2. The renderer: [`WebGame::connect_gpu`] on a canvas (WebGPU, then WebGL2) and
//!    [`WebGame::ui_use_gpu`]; if that fails, [`WebGame::ui_use_cpu`] for a 2D canvas.
//! 3. [`WebGame::ui_set_viewport`] at the start and at each change of size, DPR or safe area.
//! 4. The `ui_key`, `ui_pointer`, `ui_wheel`, `ui_gamepad`, `ui_gamepad_removed` and
//!    `ui_focus` functions for the input, with the time of the page clock.
//! 5. [`WebGame::ui_frame`] once for each `requestAnimationFrame`. It runs the game ticks
//!    (do not call [`WebGame::frame`] too). The GPU path presents the frame itself. On the
//!    CPU path, when it gives `true`, copy each rect of [`WebGame::ui_dirty`] with
//!    [`WebGame::ui_pixels`] and `putImageData`.
//! 6. After each frame: [`WebGame::ui_cursor`], [`WebGame::ui_take_requests`] and
//!    [`WebGame::ui_a11y`] (the DOM mirror). The mirror sends actions with
//!    [`WebGame::ui_a11y_action`].
//!
//! Positions from the page are in CSS pixels; this module multiplies them by the DPR, as the
//! UI works in device pixels. Bounds in the accessibility JSON are in CSS pixels.

use std::fmt::Write as _;

use accesskit::TreeUpdate;
use accesskit::{Action, ActionData, ActionRequest, Live, Node, NodeId, Role, Toggled, TreeId};
use da_formats::GameKind;
use da_ui_host::UiHost;
use da_ui_model::Rgba;
use da_ui_model::input::gamepad_ids::RemoteKind;
use da_ui_model::input::{
    InputEvent, Mods, PointerButton, PointerButtons, PointerKind, PointerPhase, WheelUnit,
};
use da_ui_model::layout::{Insets, Viewport};
use da_ui_model::save_name::{self, NameClock, SaveKind};
use da_ui_model::screens::files::Given;
use da_ui_model::skin::Skin;
use da_ui_model::ui::{Cursor, Platform, SoundFontNote};
use wasm_bindgen::Clamped;
use wasm_bindgen::prelude::*;

use crate::{WebGame, duration};

/// The state of the Rust UI in the page.
pub(crate) type WebUi = UiHost;

/// A clock in ms: `performance.now` in the page.
#[cfg(target_arch = "wasm32")]
fn clock() -> f64 {
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = performance, js_name = now)]
        fn performance_now() -> f64;
    }
    performance_now()
}

#[cfg(not(target_arch = "wasm32"))]
fn clock() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// The time now in ms since 1970 UTC: `Date.now` in the page.
#[cfg(target_arch = "wasm32")]
fn now_ms() -> i64 {
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = Date, js_name = now)]
        fn date_now() -> f64;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a date in ms fits in i64")]
    let now = date_now() as i64;
    now
}

#[cfg(not(target_arch = "wasm32"))]
const fn now_ms() -> i64 {
    0
}

#[wasm_bindgen]
impl WebGame {
    /// The name of a save is that of an autosave.
    #[must_use]
    pub fn is_autosave(name: &str) -> bool {
        save_name::is_autosave(name)
    }

    /// The name of a new autosave with the world file `bytes`. `utc_offset_minutes` as in
    /// [`Self::ui_set_time_zone`].
    #[must_use]
    pub fn new_autosave_name(bytes: &[u8], utc_offset_minutes: i32) -> String {
        let game = if da_engine::world_file::is_of(GameKind::Yoda, bytes) {
            GameKind::Yoda
        } else {
            GameKind::Indy
        };
        let clock = NameClock {
            now_ms,
            utc_offset_minutes,
        };
        let now = clock.local_seconds();
        save_name::save_name(game, SaveKind::Automatic, now, |_| false)
    }

    /// The time zone of the browser, for the names of the saves:
    /// `-new Date().getTimezoneOffset()`. Call it after [`Self::ui_start`].
    pub fn ui_set_time_zone(&mut self, utc_offset_minutes: i32) {
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().set_name_clock(NameClock {
                now_ms,
                utc_offset_minutes,
            });
        }
    }

    /// Starts the Rust UI. `platform` is `navigator.userAgentData.platform` or
    /// `navigator.platform` (it gives the key style of the prompts). `primary_coarse` is
    /// `matchMedia("(pointer: coarse)").matches` (the main pointer is a touch screen) and
    /// `any_fine` is `matchMedia("(any-pointer: fine)").matches` (the device has a mouse
    /// or a trackpad); [`da_ui_model::ui::Ui::set_pointers`] chooses the start input from
    /// them.
    pub fn ui_start(&mut self, platform: &str, primary_coarse: bool, any_fine: bool, debug: bool) {
        let mut host = UiHost::new(
            Platform::Web {
                name: platform.to_owned(),
            },
            clock,
            debug,
        );
        host.ui_mut().set_pointers(primary_coarse, any_fine);
        host.ui_mut()
            .set_title_art(Some(da_ui_model::hud::title_logo::ART));
        self.play
            .set_debug_mode(debug && cfg!(feature = "dev-tools"));
        self.ui = Some(host);
    }

    /// Tells the languages of the browser (`navigator.languages`, most preferred first):
    /// the UI uses the first that it has while the player chose the language of the system.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "wasm-bindgen gives arrays as owned vectors"
    )]
    pub fn ui_set_system_languages(&mut self, tags: Vec<String>) {
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().set_system_languages(&tags);
        }
    }

    /// The names of the files that the game uses, for Options (`Ui::set_game_files`).
    #[expect(
        clippy::needless_pass_by_value,
        reason = "wasm-bindgen takes a list by value"
    )]
    pub fn ui_set_game_files(&mut self, names: Vec<String>) {
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().set_game_files(Given::of(&names));
        }
    }

    /// The code of the language of the UI now (`en` or `es`), for `<html lang>`.
    #[must_use]
    pub fn ui_language(&self) -> String {
        da_i18n::current().code().to_owned()
    }

    /// Debug (`?tv`): the page acts as tvOS and a gamepad stands in for a Siri Remote.
    /// `remote` is `""` (off), `"touch"` (1st generation) or any other word (2nd
    /// generation, the clickpad).
    pub fn ui_set_tv_stand_in(&mut self, remote: &str) {
        let Some(web) = self.ui.as_mut() else {
            return;
        };
        let kind = match remote {
            "" => None,
            "touch" => Some(RemoteKind::Touch),
            _ => Some(RemoteKind::Clickpad),
        };
        web.ui_mut().set_tv_stand_in(kind);
    }

    /// Draws with the CPU back end; the page shows the pixels in a 2D canvas. `reason` goes
    /// to the debug panel.
    pub fn ui_use_cpu(&mut self, reason: &str) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.use_cpu(play, reason);
        }
    }

    /// The back end that draws, and the adapter for the GPU, for the debug panel.
    #[must_use]
    pub fn ui_renderer(&self) -> String {
        self.ui
            .as_ref()
            .map_or_else(String::new, |web| web.renderer_choice().to_owned())
    }

    /// The size of the viewport in CSS pixels, the device pixels for each CSS pixel, the
    /// safe-area insets in CSS pixels, and whether the current input is touch.
    #[expect(
        clippy::too_many_arguments,
        reason = "the page gives plain numbers; a JS object would need serde"
    )]
    pub fn ui_set_viewport(
        &mut self,
        width: f64,
        height: f64,
        dpr: f64,
        top: f64,
        right: f64,
        bottom: f64,
        left: f64,
        touch: bool,
    ) {
        let Some(web) = self.ui.as_mut() else {
            return;
        };
        let mut viewport = Viewport::new(width, height, dpr);
        viewport.safe_area = Insets {
            top,
            right,
            bottom,
            left,
        };
        viewport.touch = touch;
        web.set_viewport(viewport);
    }

    /// A key event: W3C `code` and `key`, down or up, repeat, and the modifier keys.
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "the page gives the fields of a KeyboardEvent"
    )]
    pub fn ui_key(
        &mut self,
        code: &str,
        key: &str,
        down: bool,
        repeat: bool,
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
        time_ms: f64,
    ) {
        let event = InputEvent::Key {
            code: code.to_owned(),
            key: key.to_owned(),
            down,
            repeat,
            mods: Mods {
                shift,
                ctrl,
                alt,
                meta,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A pointer event. `kind` is `PointerEvent.pointerType`; `phase` is `down`, `move`,
    /// `up`, `cancel` or `leave`; (`x`, `y`) is in CSS pixels of the canvas; `button` and
    /// `buttons` are `PointerEvent.button` and `PointerEvent.buttons`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the page gives the fields of a PointerEvent"
    )]
    pub fn ui_pointer(
        &mut self,
        id: u32,
        kind: &str,
        phase: &str,
        x: f64,
        y: f64,
        button: i16,
        buttons: u16,
        time_ms: f64,
    ) {
        let Some(web) = self.ui.as_ref() else {
            return;
        };
        let phase = match phase {
            "down" => PointerPhase::Down,
            "move" => PointerPhase::Move,
            "up" => PointerPhase::Up,
            "cancel" => PointerPhase::Cancel,
            _ => PointerPhase::Leave,
        };
        let kind = match kind {
            "touch" => PointerKind::Touch,
            "pen" => PointerKind::Pen,
            _ => PointerKind::Mouse,
        };
        // W3C order: 0 main, 1 auxiliary (middle), 2 secondary; `buttons` is a bit mask
        // with 1 main, 2 secondary, 4 auxiliary.
        let button = match button {
            0 => PointerButton::Primary,
            1 => PointerButton::Middle,
            2 => PointerButton::Secondary,
            other => PointerButton::Other(u8::try_from(other).unwrap_or(u8::MAX)),
        };
        let event = InputEvent::Pointer {
            id: u64::from(id),
            kind,
            phase,
            x: web.device(x),
            y: web.device(y),
            button,
            buttons: PointerButtons {
                primary: buttons & 1 != 0,
                secondary: buttons & 2 != 0,
                middle: buttons & 4 != 0,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A wheel event at (`x`, `y`) in CSS pixels. `mode` is `WheelEvent.deltaMode`: 0
    /// pixels (CSS pixels, given to the UI in device pixels), 1 lines, 2 pages (given as
    /// lines).
    pub fn ui_wheel(&mut self, x: f64, y: f64, dx: f64, dy: f64, mode: u32, time_ms: f64) {
        let Some(web) = self.ui.as_ref() else {
            return;
        };
        let (dx, dy, unit) = if mode == 0 {
            (web.device(dx), web.device(dy), WheelUnit::Pixels)
        } else {
            #[expect(clippy::cast_possible_truncation, reason = "wheel lines fit in f32")]
            let lines = (dx as f32, dy as f32, WheelUnit::Lines);
            lines
        };
        let event = InputEvent::Wheel {
            x: web.device(x),
            y: web.device(y),
            dx,
            dy,
            unit,
        };
        self.ui_event(event, time_ms);
    }

    /// A poll of a gamepad with the W3C standard mapping: `Gamepad.index`, `Gamepad.id`,
    /// the button values and the axes.
    pub fn ui_gamepad(
        &mut self,
        index: u32,
        id: &str,
        buttons: Vec<f32>,
        axes: Vec<f32>,
        time_ms: f64,
    ) {
        let event = InputEvent::Gamepad {
            index,
            id: id.to_owned(),
            buttons,
            axes,
        };
        self.ui_event(event, time_ms);
    }

    pub fn ui_gamepad_removed(&mut self, index: u32, time_ms: f64) {
        self.ui_event(InputEvent::GamepadRemoved { index }, time_ms);
    }

    /// The page got (`active`) or lost the focus.
    pub fn ui_focus(&mut self, active: bool, time_ms: f64) {
        self.ui_event(InputEvent::Focus { active }, time_ms);
    }

    /// Runs the UI and the game to `time_ms` and draws the frame if it changed. Gives whether
    /// the page has new pixels: on the CPU path, copy [`WebGame::ui_dirty`] then.
    pub fn ui_frame(&mut self, time_ms: f64) -> bool {
        let WebGame {
            play, ui, bench, ..
        } = self;
        let Some(web) = ui.as_mut() else {
            return false;
        };
        if let Some(bench) = bench {
            play.autoplay(bench, duration(time_ms));
        }
        web.frame(play, duration(time_ms))
    }

    /// With `?debug`: the mean time in ms of each part of a frame since the last call, and
    /// how many frames had a new game picture and a new scene. Starts a new count.
    #[must_use]
    pub fn ui_timing(&mut self) -> String {
        self.ui
            .as_mut()
            .map_or_else(String::new, |web| web.take_timing().summary())
    }

    /// The time in ms of the parts of the last [`WebGame::ui_frame`]: ui, fog, upload,
    /// draw and present (as in [`WebGame::ui_timing`]). For the benchmark of the page.
    #[must_use]
    pub fn ui_frame_parts(&self) -> Vec<f64> {
        self.ui
            .as_ref()
            .map_or_else(Vec::new, |web| web.last_frame_parts().to_vec())
    }

    /// The width of the last scene in device pixels: the backing width of the canvas.
    #[must_use]
    pub fn ui_width(&self) -> u32 {
        self.ui.as_ref().map_or(0, |web| web.size().0)
    }

    /// The height of the last scene in device pixels: the backing height of the canvas.
    #[must_use]
    pub fn ui_height(&self) -> u32 {
        self.ui.as_ref().map_or(0, |web| web.size().1)
    }

    /// The scale of the scene on the screen: 1, or less after "Continue with smaller tiles".
    /// The CSS size of the canvas is the scene size × scale / DPR.
    #[must_use]
    pub fn ui_scale(&self) -> f64 {
        self.ui.as_ref().map_or(1.0, UiHost::scale)
    }

    /// The rects of the last CPU frame, four numbers each: x, y, width, height in device
    /// pixels. Empty on the GPU path.
    #[must_use]
    pub fn ui_dirty(&self) -> Vec<u32> {
        let Some(web) = self.ui.as_ref() else {
            return Vec::new();
        };
        web.dirty()
            .iter()
            .flat_map(|rect| {
                let (x, y) = (rect.x.max(0).unsigned_abs(), rect.y.max(0).unsigned_abs());
                [x, y, rect.width, rect.height]
            })
            .collect()
    }

    /// A copy of the RGBA pixels of a rect of the last CPU frame, for `new ImageData(pixels,
    /// width, height)`. Empty if the rect is not in the frame.
    #[must_use]
    pub fn ui_pixels(&self, x: u32, y: u32, width: u32, height: u32) -> Clamped<Vec<u8>> {
        let Some(frame) = self.ui.as_ref().and_then(UiHost::cpu_frame) else {
            return Clamped(Vec::new());
        };
        if x.saturating_add(width) > frame.width() || y.saturating_add(height) > frame.height() {
            return Clamped(Vec::new());
        }
        let (stride, x, width) = (
            to_usize(frame.width()) * 4,
            to_usize(x) * 4,
            to_usize(width) * 4,
        );
        let data = frame.data();
        let mut pixels = Vec::with_capacity(width * to_usize(height));
        for row in y..y + height {
            let start = to_usize(row) * stride + x;
            pixels.extend_from_slice(&data[start..start + width]);
        }
        Clamped(pixels)
    }

    /// The CSS color of the page around the canvas (`Ui::page_color`), as `#rrggbb`.
    #[must_use]
    pub fn ui_page_color(&self) -> String {
        let color = self
            .ui
            .as_ref()
            .map_or(da_ui_model::theme::PAGE, |web| web.ui().page_color());
        css_color(color)
    }

    /// The CSS color of the page under the blur layer of a dialog, while a bottom sheet is
    /// open: the page color is then the color of the sheet.
    #[must_use]
    pub fn ui_covered_page_color(&self) -> Option<String> {
        let ui = self.ui.as_ref()?.ui();
        let sheet = ui.page_color() != ui.skin().color(da_ui_model::theme::PAGE);
        sheet.then(|| css_color(ui.covered_page_color()))
    }

    /// The game of the files with `names`: `indy`, `yoda`, or nothing while it is not known.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "wasm-bindgen takes a list by value"
    )]
    pub fn game_of_files(names: Vec<String>) -> Option<String> {
        Given::of(&names).game.map(name_of_game)
    }

    /// Sorts the files that the player gave: see [`da_frontend::arrange`]. `chosen` is a name
    /// of [`Self::game_of_files`].
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "wasm-bindgen takes these by value"
    )]
    pub fn arrange_files(
        kept: Vec<String>,
        new: Vec<String>,
        chosen: Option<String>,
    ) -> ArrangedFiles {
        let chosen = chosen.and_then(|chosen| {
            let mut games = GAMES.iter();
            games
                .find(|(name, _)| *name == chosen)
                .map(|&(_, kind)| kind)
        });
        ArrangedFiles(da_frontend::arrange(&kept, &new, chosen))
    }

    /// The game that has a file `name` as its game data, program or help.
    #[must_use]
    pub fn game_of_file(name: &str) -> Option<String> {
        da_frontend::game_of_file(name).map(name_of_game)
    }

    /// The color `#rrggbb` of the Rust UI in the skin of `game` (a name of
    /// [`Self::game_of_files`]; another name: the neutral skin).
    #[must_use]
    pub fn skin_color(game: &str, color: &str) -> String {
        let skin = GAMES
            .iter()
            .find(|(name, _)| *name == game)
            .map_or(Skin::Neutral, |&(_, kind)| Skin::of(kind));
        let rgb = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
        let [_, r, g, b] = rgb.to_be_bytes();
        css_color(skin.color(Rgba { r, g, b, a: 255 }))
    }

    /// The icon of `game` (a name of [`Self::game_of_files`]) in its colors: the SVG path and the
    /// color of each shape in turn, in a box of 24 × 24.
    #[must_use]
    pub fn colored_icon(game: &str) -> Vec<String> {
        let kind = GAMES.iter().find(|(name, _)| *name == game);
        kind.map_or_else(Vec::new, |&(_, kind)| {
            da_ui_model::game_icon::colored(kind)
                .into_iter()
                .flat_map(|(shape, color)| [shape.path.to_owned(), css_color(color)])
                .collect()
        })
    }

    /// The CSS `cursor` value for the canvas.
    #[must_use]
    pub fn ui_cursor(&self) -> String {
        match self.ui.as_ref().map_or(Cursor::Arrow, UiHost::cursor) {
            Cursor::Arrow => "default",
            Cursor::Hand => "pointer",
            Cursor::Grab => "grabbing",
            Cursor::NotAllowed => "not-allowed",
            Cursor::Hidden => "none",
        }
        .to_owned()
    }

    /// The requests of the UI to the page since the last call.
    pub fn ui_take_requests(&mut self) -> Vec<request::UiRequest> {
        let Some(web) = self.ui.as_mut() else {
            return Vec::new();
        };
        web.take_requests()
            .into_iter()
            .filter_map(request::UiRequest::new)
            .collect()
    }

    /// The accessibility updates since the last call, as a JSON array (see
    /// `web/app/a11y-mirror.js`), or `None` when none came.
    pub fn ui_a11y(&mut self) -> Option<String> {
        let updates = self.ui.as_mut()?.take_a11y();
        if updates.is_empty() {
            return None;
        }
        let updates: Vec<String> = updates
            .iter()
            .map(|update| tree_json(&update.update, update.scale))
            .collect();
        Some(format!("[{}]", updates.join(",")))
    }

    /// The bounds of the text field on the screen now (the seed field of New game), as x,
    /// y, width and height in CSS px of the page; empty when there is none. The page puts
    /// a transparent text input there, for the Paste menu of a long press.
    #[must_use]
    pub fn ui_text_field(&self) -> Vec<f64> {
        let Some(web) = self.ui.as_ref() else {
            return Vec::new();
        };
        let dpr = web.dpr() / web.scale();
        web.ui().text_field().map_or_else(Vec::new, |rect| {
            [
                f64::from(rect.x),
                f64::from(rect.y),
                f64::from(rect.width),
                f64::from(rect.height),
            ]
            .into_iter()
            .map(|number| number / dpr)
            .collect()
        })
    }

    /// The full accessibility tree as a JSON array of one update, for a new DOM mirror.
    pub fn ui_a11y_full(&mut self) -> Option<String> {
        let full = self.ui.as_mut()?.a11y_full()?;
        Some(format!("[{}]", tree_json(&full.update, full.scale)))
    }

    /// An action of the DOM mirror on the node `id` (the decimal id of the JSON): `click`,
    /// `focus`, `increment`, `decrement`, `setValue` (with `value`), `scrollUp` or
    /// `scrollDown`. Unknown ids and actions do nothing.
    pub fn ui_a11y_action(&mut self, id: &str, action: &str, value: Option<f64>, time_ms: f64) {
        let Ok(id) = id.parse::<u64>() else {
            return;
        };
        let (action, data) = match action {
            "click" => (Action::Click, None),
            "focus" => (Action::Focus, None),
            "increment" => (Action::Increment, None),
            "decrement" => (Action::Decrement, None),
            "setValue" => (Action::SetValue, value.map(ActionData::NumericValue)),
            "scrollUp" => (Action::ScrollUp, None),
            "scrollDown" => (Action::ScrollDown, None),
            _ => return,
        };
        let request = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(id),
            data,
        };
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.a11y_action(play, request, duration(time_ms));
        }
    }

    /// The state of the SoundFont load of the page (`onSoundFontNote` of `audio.js`):
    /// `loading`, `failed` with its `error`, or "" for no note. The Sound tab of Options
    /// shows a note in the language of the UI.
    pub fn ui_set_sound_font_state(&mut self, state: &str, error: &str) {
        let note = match state {
            "loading" => Some(SoundFontNote::Loading),
            "failed" => Some(SoundFontNote::Failed(error.to_owned())),
            _ => None,
        };
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().set_sound_font_note(note);
        }
    }

    /// The text of a paste (Ctrl V, ⌘ V, or the Paste menu of the input over the seed
    /// field): the seed field of New game takes its digits.
    pub fn ui_text_entered(&mut self, text: &str) {
        if let Some(web) = self.ui.as_mut() {
            web.text_entered(text);
        }
    }

    /// The saves of the page (`IndexedDB`), after a `listSaves` request: `ui_saves_begin`,
    /// `ui_saves_add` for each save, then `ui_saves_end`.
    pub fn ui_saves_begin(&mut self) {
        self.saves.clear();
    }

    /// One save: `picture` is its thumbnail (RGBA, `saves::PICTURE_SIDE` px a side), or
    /// empty.
    pub fn ui_saves_add(
        &mut self,
        name: String,
        modified_ms: f64,
        bytes: Vec<u8>,
        picture: Vec<u8>,
    ) {
        #[expect(clippy::cast_possible_truncation, reason = "a date in ms fits in i64")]
        let modified_ms = modified_ms as i64;
        let side = da_ui_model::saves::PICTURE_SIDE;
        let picture = Some(da_ui_model::saves::SavePicture {
            width: side,
            height: side,
            rgba: picture,
        })
        .filter(da_ui_model::saves::SavePicture::is_valid);
        self.saves.push(da_ui_model::saves::SaveFile {
            name,
            modified_ms,
            bytes,
            picture,
        });
    }

    /// The end of the list: the picker shows it. `utc_offset_minutes` is the time zone of
    /// the browser, as `-new Date().getTimezoneOffset()`.
    pub fn ui_saves_end(&mut self, utc_offset_minutes: i32) {
        let saves = std::mem::take(&mut self.saves);
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().set_saves(saves, utc_offset_minutes);
        }
    }

    /// Starts the game, with an autosave from now on: the autosave `name` goes on, or with
    /// empty `bytes` a new world starts, as in the original.
    pub fn ui_start_game(&mut self, name: String, modified_ms: f64, bytes: &[u8], time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        let Some(web) = ui.as_mut() else {
            return;
        };
        let time = duration(time_ms);
        if bytes.is_empty() {
            web.start_game(play, false, time);
        } else {
            #[expect(clippy::cast_possible_truncation, reason = "a date in ms fits in i64")]
            let modified_ms = Some(modified_ms as i64);
            let file = da_ui_model::autosave::AutosaveFile { name, modified_ms };
            web.continue_game(play, file, bytes, time);
        }
    }

    /// Starts the world of a `playGame` request, with an autosave from now on, in place of
    /// [`Self::ui_start_game`]. A negative `seed`: a world as the original makes it.
    pub fn ui_start_chosen_world(&mut self, size: u16, seed: i32, time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            let world = da_ui_model::dialogs::NewWorld {
                game: play.game_kind(),
                size,
                seed: (seed >= 0).then_some(seed),
            };
            web.start_chosen_world(play, world, duration(time_ms));
        }
    }

    /// Opens the save of a `playSave` request, with an autosave from now on, in place of
    /// [`Self::ui_start_game`].
    pub fn ui_start_chosen_save(
        &mut self,
        name: String,
        modified_ms: f64,
        bytes: Vec<u8>,
        time_ms: f64,
    ) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            #[expect(clippy::cast_possible_truncation, reason = "a date in ms fits in i64")]
            let save = da_ui_model::saves::ChosenSave {
                game: play.game_kind(),
                name,
                modified_ms: modified_ms as i64,
                bytes,
            };
            web.start_chosen_save(play, save, duration(time_ms));
        }
    }

    /// The name of the game in play, as [`Self::game_of_files`] gives it.
    #[must_use]
    pub fn game_name(&self) -> String {
        name_of_game(self.play.game_kind())
    }

    /// The answer to `readOtherSaves`: the game data and the program of the game that is not in
    /// play.
    ///
    /// # Errors
    /// When the game cannot use the files.
    pub fn ui_read_other_saves(&mut self, daw: &[u8], exe: &[u8]) -> Result<(), JsError> {
        let reader = da_frontend::SaveReader::new(da_formats::GameData::from_bytes(daw, exe)?);
        if let Some(web) = self.ui.as_mut() {
            da_ui_host::save_worker::read_all(&reader, web.ui_mut());
        }
        Ok(())
    }

    /// Whether the page has the files of both games: New game then lets the player pick one.
    pub fn ui_set_both_games(&mut self, on: bool) {
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().set_both_games(on);
        }
    }

    /// The page goes away: a `keepGame` request can follow, for the page to serve at once.
    pub fn ui_leave(&mut self, time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.leave(play, duration(time_ms));
        }
    }

    /// The answer to a `keepGame` request whose save another page changed.
    pub fn ui_use_new_autosave(&mut self) {
        if let Some(web) = self.ui.as_mut() {
            web.ui_mut().use_new_autosave();
        }
    }

    /// The page read the world file that the player chose after an `openFile` request:
    /// the screens close and the game opens it (in place of [`WebGame::open_world`] while
    /// the Rust UI runs).
    pub fn ui_open_file(&mut self, bytes: &[u8], time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.open_file(play, bytes, duration(time_ms));
        } else {
            play.open_world(bytes, duration(time_ms));
        }
        self.take_requests();
    }
}

impl WebGame {
    fn ui_event(&mut self, event: InputEvent, time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.event(play, event, duration(time_ms));
        }
    }

    /// The log lines of the UI since the last call.
    pub(crate) fn take_ui_log(&mut self) -> Vec<String> {
        self.ui.as_mut().map_or_else(Vec::new, UiHost::take_log)
    }
}

/// The names of the games for the page.
const GAMES: [(&str, GameKind); 2] = [("indy", GameKind::Indy), ("yoda", GameKind::Yoda)];

fn name_of_game(game: GameKind) -> String {
    let found = GAMES.iter().find(|(_, kind)| *kind == game);
    found.map_or_else(String::new, |(name, _)| (*name).to_owned())
}

/// What the page does with files that the player gave ([`da_frontend::Arranged`]).
#[wasm_bindgen]
pub struct ArrangedFiles(da_frontend::Arranged);

#[wasm_bindgen]
impl ArrangedFiles {
    /// Two complete games: the player must choose one.
    #[must_use]
    pub fn must_choose(&self) -> bool {
        !self.0.choice.is_empty()
    }

    /// The counts of the sounds, the music and the help files of each game to choose, in the
    /// order "indy", "yoda".
    #[must_use]
    pub fn choice_counts(&self) -> Vec<u32> {
        let count = |files| u32::try_from(files).unwrap_or(u32::MAX);
        let counts = |given: &Given| {
            [
                count(given.sounds),
                count(given.music),
                u32::from(given.help.is_some()),
            ]
        };
        self.0.choice.iter().flat_map(counts).collect()
    }

    /// The places of the files to keep.
    #[must_use]
    pub fn keep(&self) -> Vec<u32> {
        let places = self.0.keep.iter();
        places
            .filter_map(|&index| u32::try_from(index).ok())
            .collect()
    }

    /// The names of the kept files that go away.
    #[must_use]
    pub fn remove(&self) -> Vec<String> {
        self.0.remove.clone()
    }

    /// A file of an other game, which the page does not keep.
    #[must_use]
    pub fn not_used(&self) -> Option<String> {
        self.0.not_used.clone()
    }
}

fn css_color(color: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(target_arch = "wasm32")]
mod gpu {
    use da_ui_rendering::GpuRenderer;
    use da_ui_rendering::gpu::surface::{SurfaceOutput, connect};
    use wasm_bindgen::prelude::*;

    use crate::WebGame;

    /// A GPU renderer with the surface of a canvas, before the UI takes it.
    #[wasm_bindgen]
    pub struct GpuSurface {
        renderer: GpuRenderer,
        output: SurfaceOutput,
        choice: String,
    }

    #[wasm_bindgen]
    impl GpuSurface {
        /// The adapter and the back end, for the debug panel.
        #[must_use]
        pub fn choice(&self) -> String {
            self.choice.clone()
        }
    }

    #[wasm_bindgen]
    impl WebGame {
        /// Makes a `wgpu` surface on `canvas` with WebGPU (`webgpu`) or WebGL2, and a GPU
        /// renderer for it, with a first size of `width × height` device pixels. A canvas
        /// keeps the first context kind that it gets: after a failure, give a new canvas.
        ///
        /// # Errors
        ///
        /// When the browser has no such API, or no adapter, device or surface format fits.
        pub async fn connect_gpu(
            canvas: web_sys::HtmlCanvasElement,
            webgpu: bool,
            width: u32,
            height: u32,
        ) -> Result<GpuSurface, JsError> {
            if webgpu && !wgpu::util::is_browser_webgpu_supported().await {
                return Err(JsError::new("the browser has no WebGPU"));
            }
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            descriptor.backends = if webgpu {
                wgpu::Backends::BROWSER_WEBGPU
            } else {
                wgpu::Backends::GL
            };
            let instance = wgpu::Instance::new(descriptor);
            let surface = instance
                .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
                .map_err(|error| JsError::new(&error.to_string()))?;
            let (renderer, output, choice) = connect(&instance, surface, width, height)
                .await
                .map_err(|reason| JsError::new(&format!("{reason:?}")))?;
            Ok(GpuSurface {
                renderer,
                output,
                choice: choice.to_string(),
            })
        }

        /// Draws with the GPU renderer of `gpu` from now on.
        pub fn ui_use_gpu(&mut self, gpu: GpuSurface) {
            let WebGame { play, ui, .. } = self;
            if let Some(web) = ui.as_mut() {
                web.use_gpu(play, gpu.renderer, gpu.output, gpu.choice);
            }
        }
    }
}

mod request {
    use da_ui_model::ui::HostRequest;
    use wasm_bindgen::prelude::*;

    /// A request of the UI to the page. `kind` is `openFile` (a world file that is not in
    /// the saves), `openUrl` (with `url`), `fullscreen` (with `on`), `mute` (with `on`),
    /// `retrySoundFont`, `copyText` (with `text`: put it on the clipboard), or one of the
    /// saves in `IndexedDB`: `listSaves` (give them with `ui_saves_begin`…), `writeSave`
    /// (`name`, `bytes`, `picture`), `deleteSave` (`name`), `cacheSavePicture` (`name`,
    /// `modified`, `picture`) `exportSave` (`name`, `bytes`: download it) and
    /// `playGame` (`name`: a name of [`WebGame::game_of_files`], `size`, `seed`: load the page
    /// again with that game and call [`WebGame::ui_start_chosen_world`]), `playSave` (`game`,
    /// `name`, `modified`: the same with [`WebGame::ui_start_chosen_save`]) and `readOtherSaves`
    /// (call [`WebGame::ui_read_other_saves`]). A
    /// `picture` is RGBA, `saves::PICTURE_SIDE` px a side, or empty.
    #[wasm_bindgen(getter_with_clone)]
    pub struct UiRequest {
        pub kind: String,
        pub name: String,
        pub game: String,
        pub url: String,
        pub text: String,
        pub on: bool,
        pub bytes: Vec<u8>,
        pub picture: Vec<u8>,
        pub modified: f64,
        pub size: u16,
        pub seed: i32,
    }

    #[expect(clippy::cast_precision_loss, reason = "a date in ms fits in f64")]
    const fn date(ms: i64) -> f64 {
        ms as f64
    }

    impl UiRequest {
        pub(super) fn new(request: HostRequest) -> Option<Self> {
            let mut out = Self {
                kind: String::new(),
                name: String::new(),
                game: String::new(),
                url: String::new(),
                text: String::new(),
                on: false,
                bytes: Vec::new(),
                picture: Vec::new(),
                modified: 0.0,
                size: 0,
                seed: -1,
            };
            match request {
                HostRequest::UploadGamePicture
                | HostRequest::UploadTiles
                | HostRequest::UploadPicture(_)
                // A page cannot close or minimize itself: the UI does not send these to a
                // browser (`Platform::can_quit`).
                | HostRequest::Quit
                | HostRequest::Minimize
                // `UiHost` uploads the thumbnails; a page has no file server.
                | HostRequest::UploadSavePicture(_)
                | HostRequest::UploadIcon(_)
                // The tab of a page keeps its icon (`Platform::app_icons`).
                | HostRequest::SetAppIcon(_)
                | HostRequest::ShareFiles(_)
                | HostRequest::SendLink(_)
                | HostRequest::RestartGame => return None,
                HostRequest::OpenFile => "openFile",
                HostRequest::ChangeFiles => "changeFiles",
                HostRequest::PlayGame(world) => {
                    out.name = super::name_of_game(world.game);
                    out.size = world.size;
                    out.seed = world.seed.unwrap_or(-1);
                    "playGame"
                }
                HostRequest::PlaySave(save) => {
                    out.game = super::name_of_game(save.game);
                    out.name = save.name;
                    out.modified = date(save.modified_ms);
                    "playSave"
                }
                HostRequest::ListSaves => "listSaves",
                HostRequest::ReadOtherSaves => "readOtherSaves",
                HostRequest::WriteSave {
                    name,
                    bytes,
                    picture,
                } => {
                    out.name = name;
                    out.bytes = bytes;
                    out.picture = picture.map_or_else(Vec::new, |picture| picture.rgba);
                    "writeSave"
                }
                HostRequest::KeepGame {
                    name,
                    bytes,
                    modified_ms,
                } => {
                    out.name = name;
                    out.bytes = bytes;
                    out.modified = modified_ms.map_or(0.0, date);
                    "keepGame"
                }
                HostRequest::DeleteSave { name } => {
                    out.name = name;
                    "deleteSave"
                }
                HostRequest::CacheSavePicture {
                    name,
                    modified_ms,
                    picture,
                } => {
                    out.name = name;
                    out.modified = date(modified_ms);
                    out.picture = picture.rgba;
                    "cacheSavePicture"
                }
                HostRequest::ExportSave { name, bytes } => {
                    out.name = name;
                    out.bytes = bytes;
                    "exportSave"
                }
                HostRequest::OpenUrl(url) => {
                    out.url = url;
                    "openUrl"
                }
                HostRequest::Fullscreen(on) => {
                    out.on = on;
                    "fullscreen"
                }
                HostRequest::Mute(on) => {
                    out.on = on;
                    "mute"
                }
                HostRequest::RetrySoundFont => "retrySoundFont",
                HostRequest::CopyText(text) => {
                    out.text = text;
                    "copyText"
                }
            }
            .clone_into(&mut out.kind);
            Some(out)
        }
    }
}

/// One accessibility update as JSON for the DOM mirror:
/// `{"root": id or null, "focus": id, "nodes": [node, …]}`. Ids are decimal strings (a
/// `u64` does not fit in a JS number). A node: `id`, `role` (an ARIA role), `name`,
/// `description`, `value`, `num` (`[value, min, max, step]`), `bounds` (`[x, y, width,
/// height]` in CSS pixels), `children`, `actions`, `disabled`, `selected`, `toggled`,
/// `live`, `modal`, `hidden`. Absent values are `null`.
fn tree_json(update: &TreeUpdate, dpr: f64) -> String {
    let mut json = String::from("{\"root\":");
    match &update.tree {
        Some(tree) => json_id(&mut json, tree.root),
        None => json.push_str("null"),
    }
    json.push_str(",\"focus\":");
    json_id(&mut json, update.focus);
    json.push_str(",\"nodes\":[");
    for (index, (id, node)) in update.nodes.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        node_json(&mut json, *id, node, dpr);
    }
    json.push_str("]}");
    json
}

fn node_json(json: &mut String, id: NodeId, node: &Node, dpr: f64) {
    json.push_str("{\"id\":");
    json_id(json, id);
    let _ = write!(json, ",\"role\":\"{}\"", aria_role(node.role()));
    for (key, value) in [
        ("name", node.label()),
        ("description", node.description()),
        ("value", node.value()),
    ] {
        let _ = write!(json, ",\"{key}\":");
        json_text(json, value);
    }
    json.push_str(",\"num\":");
    match node.numeric_value() {
        Some(value) => {
            let numbers = [
                value,
                node.min_numeric_value().unwrap_or(f64::NAN),
                node.max_numeric_value().unwrap_or(f64::NAN),
                node.numeric_value_step().unwrap_or(f64::NAN),
            ];
            json.push('[');
            for (index, number) in numbers.into_iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json_number(json, number);
            }
            json.push(']');
        }
        None => json.push_str("null"),
    }
    json.push_str(",\"bounds\":");
    match node.bounds() {
        Some(rect) => {
            json.push('[');
            for (index, number) in [rect.x0, rect.y0, rect.x1 - rect.x0, rect.y1 - rect.y0]
                .into_iter()
                .enumerate()
            {
                if index > 0 {
                    json.push(',');
                }
                json_number(json, number / dpr);
            }
            json.push(']');
        }
        None => json.push_str("null"),
    }
    json.push_str(",\"children\":[");
    for (index, child) in node.children().iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json_id(json, *child);
    }
    json.push_str("],\"actions\":[");
    let actions = [
        (Action::Click, "click"),
        (Action::Focus, "focus"),
        (Action::Increment, "increment"),
        (Action::Decrement, "decrement"),
        (Action::SetValue, "setValue"),
        (Action::ScrollUp, "scrollUp"),
        (Action::ScrollDown, "scrollDown"),
    ];
    let mut first = true;
    for (action, name) in actions {
        if node.supports_action(action) {
            if !first {
                json.push(',');
            }
            first = false;
            let _ = write!(json, "\"{name}\"");
        }
    }
    let toggled = match node.toggled() {
        Some(Toggled::True) => "true",
        Some(Toggled::False) => "false",
        Some(Toggled::Mixed) => "\"mixed\"",
        None => "null",
    };
    let selected = match node.is_selected() {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    };
    let live = match node.live() {
        Some(Live::Polite) => "\"polite\"",
        Some(Live::Assertive) => "\"assertive\"",
        Some(Live::Off) | None => "null",
    };
    let _ = write!(
        json,
        "],\"disabled\":{},\"selected\":{selected},\"toggled\":{toggled},\"live\":{live},\
         \"modal\":{},\"hidden\":{}}}",
        node.is_disabled(),
        node.is_modal(),
        node.is_hidden()
    );
}

fn json_id(json: &mut String, id: NodeId) {
    let _ = write!(json, "\"{}\"", id.0);
}

fn json_number(json: &mut String, number: f64) {
    if number.is_finite() {
        let _ = write!(json, "{number}");
    } else {
        json.push_str("null");
    }
}

fn json_text(json: &mut String, text: Option<&str>) {
    let Some(text) = text else {
        json.push_str("null");
        return;
    };
    json.push('"');
    for character in text.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            character if u32::from(character) < 0x20 => {
                let _ = write!(json, "\\u{:04x}", u32::from(character));
            }
            character => json.push(character),
        }
    }
    json.push('"');
}

/// The ARIA role of an AccessKit role of the UI (`da_ui_model::a11y::A11yRole`).
const fn aria_role(role: Role) -> &'static str {
    match role {
        Role::Button => "button",
        Role::Link => "link",
        Role::Switch => "switch",
        Role::CheckBox => "checkbox",
        Role::RadioButton => "radio",
        Role::RadioGroup => "radiogroup",
        Role::Slider => "slider",
        Role::TabList => "tablist",
        Role::Tab => "tab",
        Role::TabPanel => "tabpanel",
        Role::Dialog => "dialog",
        Role::AlertDialog => "alertdialog",
        Role::List => "list",
        Role::ListItem => "listitem",
        Role::Heading => "heading",
        Role::Image => "img",
        Role::Status => "status",
        Role::Label => "note",
        _ => "group",
    }
}

#[cfg(test)]
mod tests {
    use accesskit::Rect;
    use da_frontend::Play;
    use da_ui_model::WidgetId;
    use da_ui_model::a11y::{A11yNode, A11yRole, A11yTree};
    use da_ui_model::dialogs::DialogId;
    use da_ui_model::input::detect::InputKind;
    use da_ui_model::screens::ScreenId;
    use da_ui_model::ui::HostRequest;

    use super::request::UiRequest;
    use super::*;

    /// A game in zone 0 with no UI.
    fn game() -> WebGame {
        let mut play = Play::new(da_engine::test_game::game(), 0);
        play.start(0).expect("zone 0");
        WebGame::with_play(play)
    }

    /// The UI of a desktop browser with the 2D canvas, after the first 5 s of the game.
    fn started() -> WebGame {
        let mut game = game();
        game.ui_start("Linux", false, true, false);
        game.ui_use_cpu("test");
        game.ui_set_viewport(1440.0, 900.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
        for step in 0..=250 {
            game.ui_frame(f64::from(step) * 20.0);
        }
        game
    }

    fn screens(game: &WebGame) -> Vec<ScreenId> {
        let web = game.ui.as_ref().expect("the UI");
        web.ui().screens().to_vec()
    }

    fn input(game: &WebGame) -> InputKind {
        game.ui.as_ref().expect("the UI").ui().input()
    }

    fn press_key(game: &mut WebGame, code: &str, time: f64) {
        for down in [true, false] {
            game.ui_key(code, "", down, false, false, false, false, false, time);
        }
    }

    /// The id and the bounds, in device px, of the node with the accessibility name `name`.
    fn node(game: &mut WebGame, name: &str) -> (String, Rect) {
        let full = game.ui.as_mut().expect("the UI").a11y_full();
        let nodes = full.expect("a tree").update.nodes;
        nodes
            .iter()
            .find(|(_, node)| node.label() == Some(name))
            .and_then(|(id, node)| Some((id.0.to_string(), node.bounds()?)))
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    #[test]
    fn before_the_start_the_ui_calls_do_nothing() {
        let mut game = game();
        game.ui_use_cpu("test");
        game.ui_set_system_languages(vec!["es".to_owned()]);
        game.ui_set_tv_stand_in("touch");
        game.ui_set_viewport(800.0, 500.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
        press_key(&mut game, "KeyJ", 0.0);
        game.ui_pointer(1, "mouse", "down", 1.0, 1.0, 0, 1, 0.0);
        game.ui_wheel(1.0, 1.0, 0.0, 1.0, 1, 0.0);
        game.ui_a11y_action("1", "click", None, 0.0);
        game.ui_set_sound_font_state("loading", "");
        game.ui_text_entered("42");
        assert!(!game.ui_frame(16.0));
        assert_eq!(game.ui_renderer(), "");
        assert_eq!(game.ui_timing(), "");
        assert_eq!(game.ui_frame_parts(), Vec::<f64>::new());
        assert_eq!((game.ui_width(), game.ui_height()), (0, 0));
        assert!((game.ui_scale() - 1.0).abs() < f64::EPSILON);
        assert_eq!(game.ui_dirty(), Vec::<u32>::new());
        assert_eq!(game.ui_pixels(0, 0, 1, 1).0, Vec::<u8>::new());
        assert_eq!(game.ui_cursor(), "default");
        assert!(game.ui_take_requests().is_empty());
        assert_eq!(game.ui_a11y(), None);
        assert_eq!(game.ui_a11y_full(), None);
        assert_eq!(game.ui_text_field(), Vec::<f64>::new());
        assert_eq!(game.take_log(), Vec::<String>::new());
        let page = da_ui_model::theme::PAGE;
        assert_eq!(
            game.ui_page_color(),
            format!("#{:02x}{:02x}{:02x}", page.r, page.g, page.b)
        );
    }

    #[test]
    fn the_files_give_the_game_and_its_colors() {
        let game = |name: &str| WebGame::game_of_files(vec![name.to_owned()]);
        assert_eq!(game("yodesk.exe").as_deref(), Some("yoda"));
        assert_eq!(game("desktop.da_").as_deref(), Some("indy"));
        assert_eq!(game("push.wav"), None);
        assert_eq!(WebGame::skin_color("indy", "#d9a441"), "#d9a441");
        assert_eq!(WebGame::colored_icon("yoda").len(), 6);
        assert_ne!(WebGame::skin_color("yoda", "#d9a441"), "#d9a441");
        assert_ne!(WebGame::skin_color("", "#d9a441"), "#d9a441");
    }

    /// Without the UI the game itself opens the file.
    #[test]
    fn a_world_file_opens_with_and_without_the_ui() {
        for start in [game, started] {
            let mut game = start();
            game.take_log();
            game.ui_open_file(b"not a world", 6000.0);
            assert_eq!(
                game.take_log(),
                ["Abrir Mundo: the file is not a world file"]
            );
        }
    }

    #[test]
    fn the_first_frame_is_dirty_and_gives_the_pixels_of_a_rect() {
        let mut game = game();
        game.ui_start("Linux", false, true, false);
        game.ui_use_cpu("test");
        assert_eq!(game.ui_renderer(), "CPU: test");
        game.ui_set_viewport(800.0, 500.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        assert!(game.ui_frame(16.0));
        assert_eq!((game.ui_width(), game.ui_height()), (1600, 1000));
        assert_eq!(game.ui_dirty(), [0, 0, 1600, 1000]);
        let all = game.ui_pixels(0, 0, 1600, 1000).0;
        assert_eq!(all.len(), 1600 * 1000 * 4);
        let part = game.ui_pixels(700, 300, 3, 2).0;
        let row = |y: usize| &all[(y * 1600 + 700) * 4..(y * 1600 + 703) * 4];
        assert!(part == [row(300), row(301)].concat());
        assert!(game.ui_pixels(1599, 0, 2, 1).0.is_empty(), "too wide");
        assert!(game.ui_pixels(0, 999, 1, 2).0.is_empty(), "too high");
        assert_eq!(game.ui_frame_parts().len(), 5);
        assert!(game.ui_timing().contains("of 1 frames"));
    }

    #[test]
    fn the_mirror_presses_a_button_by_its_id() {
        let mut game = started();
        assert!(game.ui_a11y().is_some(), "the updates of the first frames");
        assert_eq!(game.ui_a11y(), None, "only once");
        let full = game.ui_a11y_full().expect("a tree");
        assert!(full.starts_with("[{\"root\":\""), "{full}");
        let (id, _) = node(&mut game, "Options");
        assert!(full.contains(&format!("\"id\":\"{id}\",\"role\":\"button\"")));
        game.ui_a11y_action("no number", "click", None, 6000.0);
        game.ui_a11y_action(&id, "no action", None, 6000.0);
        game.ui_frame(6010.0);
        assert_eq!(screens(&game), []);
        game.ui_a11y_action(&id, "click", None, 6020.0);
        game.ui_frame(6030.0);
        assert_eq!(screens(&game), [ScreenId::Options]);
        assert!(game.ui_a11y().is_some(), "the tree of Options");
    }

    #[test]
    fn the_mirror_changes_a_slider_in_steps_and_to_a_value() {
        use da_frontend::Volume;
        let mut game = started();
        let web = game.ui.as_mut().expect("the UI");
        web.open_options(&mut game.play, duration(6000.0));
        game.ui_frame(6000.0);
        let (tab, _) = node(&mut game, "Sound");
        game.ui_a11y_action(&tab, "click", None, 6000.0);
        game.ui_frame(6000.0);
        let (id, _) = node(&mut game, "Music");
        let volume = |game: &WebGame| game.play.volume(Volume::Music);
        game.ui_a11y_action(&id, "focus", None, 6000.0);
        game.ui_a11y_action(&id, "setValue", Some(40.0), 6000.0);
        assert_eq!(volume(&game), 40);
        game.ui_a11y_action(&id, "increment", None, 6000.0);
        let more = volume(&game);
        assert!(more > 40);
        game.ui_a11y_action(&id, "decrement", None, 6000.0);
        assert_eq!(volume(&game), 40);
        game.ui_a11y_action(&id, "scrollUp", None, 6000.0);
        game.ui_a11y_action(&id, "scrollDown", None, 6000.0);
        assert_eq!(volume(&game), 40, "a slider does not scroll");
    }

    #[test]
    fn a_click_is_in_css_pixels_and_the_cursor_is_a_pointer_over_a_button() {
        let mut game = started();
        game.ui_set_viewport(1440.0, 900.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        game.ui_frame(6000.0);
        let bounds = node(&mut game, "Options").1;
        let (x, y) = (
            f64::midpoint(bounds.x0, bounds.x1) / 2.0,
            f64::midpoint(bounds.y0, bounds.y1) / 2.0,
        );
        let mut mouse = |phase: &str, button, buttons, time| {
            game.ui_pointer(1, "mouse", phase, x, y, button, buttons, time);
            game.ui_frame(time + 1.0);
            (game.ui_cursor(), screens(&game))
        };
        assert_eq!(mouse("move", -1, 0, 6010.0), ("pointer".to_owned(), vec![]));
        for (button, mask) in [(1, 4), (2, 2), (3, 8)] {
            mouse("down", button, mask, 6020.0);
            assert_eq!(mouse("up", button, 0, 6030.0).1, [], "button {button}");
        }
        mouse("down", 0, 1, 6040.0);
        assert_eq!(mouse("cancel", 0, 0, 6050.0).1, [], "a cancelled press");
        mouse("down", 0, 1, 6060.0);
        assert_eq!(mouse("up", 0, 0, 6070.0).1, [ScreenId::Options]);
        assert_eq!(mouse("leave", 0, 0, 6080.0).0, "default");
    }

    #[test]
    fn each_kind_of_input_gives_its_prompts() {
        let mut game = game();
        game.ui_start("iPhone", true, false, false);
        game.ui_set_viewport(844.0, 390.0, 1.0, 0.0, 47.0, 21.0, 47.0, true);
        assert_eq!(input(&game), InputKind::Touch);
        for (kind, prompts) in [
            ("mouse", InputKind::Mouse),
            ("touch", InputKind::Touch),
            ("mouse", InputKind::Mouse),
            ("pen", InputKind::Touch),
        ] {
            game.ui_pointer(7, kind, "down", 1.0, 1.0, 0, 1, 10.0);
            game.ui_pointer(7, kind, "up", 1.0, 1.0, 0, 0, 20.0);
            assert_eq!(input(&game), prompts, "{kind}");
        }
        let mut buttons = vec![0.0; 17];
        buttons[0] = 1.0;
        game.ui_gamepad(0, "Pad", buttons, vec![0.0; 4], 30.0);
        assert_eq!(input(&game), InputKind::Gamepad);
        game.ui_gamepad_removed(0, 40.0);
        game.gamepad_removed(0, 40.0);
        game.ui_focus(false, 50.0);
        game.ui_focus(true, 60.0);
        press_key(&mut game, "KeyX", 70.0);
        assert_eq!(input(&game), InputKind::Keyboard);
    }

    #[test]
    fn the_tv_stand_in_shows_the_gamepad_prompts_of_a_remote() {
        let mut game = started();
        let frame = |game: &mut WebGame, remote: &str, time: f64| {
            game.ui_set_tv_stand_in(remote);
            game.ui_frame(time);
            game.ui_pixels(0, 0, 1440, 900).0
        };
        let desktop = frame(&mut game, "", 6000.0);
        let touch = frame(&mut game, "touch", 6000.0);
        let clickpad = frame(&mut game, "clickpad", 6000.0);
        assert!(desktop != touch);
        assert!(desktop != clickpad);
        // The edges of a partial redraw can differ by one step of a colour.
        let back = frame(&mut game, "", 6000.0);
        assert!(
            back.iter().zip(&desktop).all(|(a, b)| a.abs_diff(*b) <= 1),
            "the desktop layout comes back"
        );
    }

    #[test]
    fn the_ui_takes_the_language_of_the_browser() {
        let mut game = started();
        assert_eq!(game.ui_language(), "en");
        game.ui_set_system_languages(vec!["es-ES".to_owned()]);
        game.ui_frame(6000.0);
        assert_eq!(game.ui_language(), "es");
        node(&mut game, "Opciones");
    }

    #[test]
    fn a_wheel_turn_scrolls_a_page_by_pixels_or_by_lines() {
        for (mode, delta) in [(0, 120.0), (1, 3.0), (2, 3.0)] {
            let mut game = started();
            let web = game.ui.as_mut().expect("the UI");
            web.open_dialog(&mut game.play, DialogId::About, duration(6000.0));
            game.ui_frame(6010.0);
            game.ui_wheel(720.0, 450.0, 0.0, delta, mode, 6020.0);
            assert!(game.ui_frame(6030.0), "mode {mode}");
        }
    }

    #[test]
    fn the_seed_field_gives_its_place_and_takes_a_paste() {
        let mut game = started();
        assert_eq!(game.ui_text_field(), Vec::<f64>::new());
        game.ui_set_viewport(1440.0, 900.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        let web = game.ui.as_mut().expect("the UI");
        web.open_dialog(&mut game.play, DialogId::NewGame, duration(6000.0));
        game.ui_frame(6010.0);
        let field = game.ui_text_field();
        let [x, y, width, height] = field[..] else {
            panic!("four numbers: {field:?}");
        };
        assert!(x > 0.0 && x + width < 1440.0, "CSS px: {field:?}");
        assert!(y > 0.0 && y + height < 900.0, "CSS px: {field:?}");
        game.ui_text_entered("42");
        assert!(game.ui_frame(6020.0), "the field shows the digits");
    }

    #[test]
    fn the_sound_font_state_is_a_note_in_options() {
        let mut game = started();
        game.play.set_debug_mode(true);
        for (state, time) in [("loading", 6000.0), ("failed", 6100.0), ("", 6200.0)] {
            game.ui_set_sound_font_state(state, "no network");
            assert!(game.ui_frame(time), "a new frame for {state:?}");
        }
    }

    #[test]
    fn the_open_dialog_asks_the_page_for_its_saves() {
        let mut game = started();
        let web = game.ui.as_mut().expect("the UI");
        web.open_dialog(&mut game.play, DialogId::OpenGame, duration(6000.0));
        game.ui_frame(6010.0);
        let kinds: Vec<String> = game
            .ui_take_requests()
            .into_iter()
            .map(|request| request.kind)
            .collect();
        assert!(kinds.contains(&"listSaves".to_owned()), "{kinds:?}");
        game.ui_saves_begin();
        game.ui_saves_add("SAVE0001.WLD".to_owned(), 1.0, vec![1, 2, 3], Vec::new());
        game.ui_saves_end(0);
        game.ui_frame(6020.0);
        let ui = game.ui.as_ref().expect("the UI").ui();
        let save = &ui.dialogs().saves().rows()[0];
        assert!(save.broken, "the UI read the save: not a world file");
        press_key(&mut game, "Enter", 6030.0);
        game.ui_frame(6040.0);
        assert_eq!(
            game.ui.as_ref().expect("the UI").ui().screens(),
            [ScreenId::Dialog(DialogId::OpenGame)],
            "a broken save does not open"
        );
    }

    #[test]
    fn each_request_has_its_kind_and_its_data() {
        for request in [
            HostRequest::UploadGamePicture,
            HostRequest::UploadTiles,
            HostRequest::UploadPicture(1),
            HostRequest::Quit,
            HostRequest::Minimize,
        ] {
            assert!(UiRequest::new(request.clone()).is_none(), "{request:?}");
        }
        let new = |request| UiRequest::new(request).expect("a request for the page");
        let save = new(HostRequest::WriteSave {
            name: "A.WLD".to_owned(),
            bytes: vec![1, 2],
            picture: None,
        });
        assert_eq!(
            (save.kind.as_str(), save.name.as_str(), save.bytes),
            ("writeSave", "A.WLD", vec![1, 2])
        );
        let export = new(HostRequest::ExportSave {
            name: "A.WLD".to_owned(),
            bytes: vec![3],
        });
        assert_eq!(
            (export.kind.as_str(), export.bytes),
            ("exportSave", vec![3])
        );
        assert_eq!(new(HostRequest::ListSaves).kind, "listSaves");
        let url = new(HostRequest::OpenUrl("a:b".to_owned()));
        assert_eq!((url.kind.as_str(), url.url.as_str()), ("openUrl", "a:b"));
        let copy = new(HostRequest::CopyText("42".to_owned()));
        assert_eq!((copy.kind.as_str(), copy.text.as_str()), ("copyText", "42"));
        for on in [true, false] {
            let full = new(HostRequest::Fullscreen(on));
            assert_eq!((full.kind.as_str(), full.on), ("fullscreen", on));
            let mute = new(HostRequest::Mute(on));
            assert_eq!((mute.kind.as_str(), mute.on), ("mute", on));
        }
        assert_eq!(new(HostRequest::RetrySoundFont).kind, "retrySoundFont");
        assert_eq!(new(HostRequest::OpenFile).kind, "openFile");
        assert_eq!(new(HostRequest::ChangeFiles).kind, "changeFiles");
    }

    /// One node as JSON, with `change` on it.
    fn json_of(role: Role, change: impl FnOnce(&mut Node)) -> String {
        let mut node = Node::new(role);
        change(&mut node);
        let mut json = String::new();
        node_json(&mut json, NodeId(5), &node, 2.0);
        json
    }

    #[test]
    fn the_mirror_json_has_the_states_of_a_node() {
        let slider = json_of(Role::Slider, |node| {
            node.set_numeric_value(40.0);
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(100.0);
            node.set_bounds(Rect::new(10.0, 20.0, 110.0, 60.0));
            node.add_action(Action::Increment);
            node.add_action(Action::SetValue);
            node.set_disabled();
        });
        assert_eq!(
            slider,
            "{\"id\":\"5\",\"role\":\"slider\",\"name\":null,\"description\":null,\
             \"value\":null,\"num\":[40,0,100,null],\"bounds\":[5,10,50,20],\"children\":[],\
             \"actions\":[\"increment\",\"setValue\"],\"disabled\":true,\"selected\":null,\
             \"toggled\":null,\"live\":null,\"modal\":false,\"hidden\":false}"
        );
        for (toggled, text) in [
            (Toggled::True, "true"),
            (Toggled::False, "false"),
            (Toggled::Mixed, "\"mixed\""),
        ] {
            let json = json_of(Role::Switch, |node| node.set_toggled(toggled));
            assert!(json.contains(&format!("\"toggled\":{text}")), "{json}");
        }
        for selected in [true, false] {
            let json = json_of(Role::Tab, |node| node.set_selected(selected));
            assert!(json.contains(&format!("\"selected\":{selected}")), "{json}");
        }
        for (live, text) in [
            (Live::Polite, "\"polite\""),
            (Live::Assertive, "\"assertive\""),
            (Live::Off, "null"),
        ] {
            let json = json_of(Role::Status, |node| node.set_live(live));
            assert!(json.contains(&format!("\"live\":{text}")), "{json}");
        }
    }

    #[test]
    fn a_text_of_the_mirror_json_is_escaped() {
        let mut json = String::new();
        json_text(&mut json, Some("a\"b\\c\nd\te"));
        assert_eq!(json, "\"a\\\"b\\\\c\\nd\\u0009e\"");
    }

    #[test]
    fn each_role_of_the_ui_has_its_aria_role() {
        for (role, aria) in [
            (Role::Button, "button"),
            (Role::Link, "link"),
            (Role::Switch, "switch"),
            (Role::CheckBox, "checkbox"),
            (Role::RadioButton, "radio"),
            (Role::RadioGroup, "radiogroup"),
            (Role::Slider, "slider"),
            (Role::TabList, "tablist"),
            (Role::Tab, "tab"),
            (Role::TabPanel, "tabpanel"),
            (Role::Dialog, "dialog"),
            (Role::AlertDialog, "alertdialog"),
            (Role::List, "list"),
            (Role::ListItem, "listitem"),
            (Role::Heading, "heading"),
            (Role::Image, "img"),
            (Role::Status, "status"),
            (Role::Label, "note"),
            (Role::Window, "group"),
        ] {
            assert_eq!(aria_role(role), aria);
        }
    }

    #[test]
    fn the_mirror_json_has_roles_names_and_css_bounds() {
        let root = A11yNode::new(WidgetId(1), A11yRole::Window)
            .with_child(A11yNode::new(WidgetId(2), A11yRole::Button).with_name("Say \"hi\""));
        let update = A11yTree::new().full_update(&root, None).unwrap();
        let json = tree_json(&update, 2.0);
        assert!(json.starts_with("{\"root\":\"1\",\"focus\":\"1\",\"nodes\":["));
        assert!(json.contains("\"id\":\"2\",\"role\":\"button\",\"name\":\"Say \\\"hi\\\"\""));
        assert!(json.contains("\"children\":[\"2\"]"));
    }
}
