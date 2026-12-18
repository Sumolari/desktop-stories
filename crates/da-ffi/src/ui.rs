//! The Rust UI in a native Apple app (section 8.2 of `docs/ui-rework/rust-ui-plan.md`). The
//! work that is the same on all hosts is in `da_ui_host`; this module gives it to Swift.
//!
//! The app calls these methods in this order, all on the main thread:
//! 1. [`Game::ui_start`].
//! 2. The renderer: [`Game::ui_attach_metal_layer`] with the `CAMetalLayer` of the game
//!    view; if that fails, [`Game::ui_use_cpu`].
//! 3. [`Game::ui_set_viewport`] at the start and at each change of size, scale or safe area.
//! 4. `ui_key`, `ui_pointer`, `ui_wheel`, `ui_gamepad`, `ui_gamepad_removed` and `ui_focus`
//!    for the input, with the time of the app clock.
//! 5. [`Game::ui_frame`] once for each display frame. It runs the game ticks (do not call
//!    [`Game::frame`] too). The GPU path presents the frame itself. On the CPU path, when
//!    it gives `true`, show [`Game::ui_cpu_frame`].
//! 6. After each frame: [`Game::ui_cursor`], [`Game::ui_take_requests`] and
//!    [`Game::take_requests`].
//!
//! Positions from the app are in points; this module multiplies them by the scale of the
//! screen, as the UI works in device pixels.

use da_ui_host::UiHost;
use da_ui_model::input::{
    InputEvent, Mods, PointerButton, PointerButtons, PointerKind, PointerPhase, WheelUnit,
};
use da_ui_model::layout::{Insets, Viewport};
use da_ui_model::ui::{Cursor, HostRequest, Platform, Ui};

use crate::{Game, GameError, duration, failed};

/// The UI state, which only the thread that made it may use (the UI model and the renderer
/// are not `Send`). This is the only unsafe code of the module: see [`MainThread`].
pub(crate) type UiSlot = std::sync::Mutex<Option<MainThread<UiHost>>>;

/// The Apple system of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiPlatform {
    MacOs,
    Ios,
    TvOs,
}

/// The kind of a pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiPointerKind {
    Mouse,
    Touch,
    Pen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiPointerPhase {
    Down,
    Move,
    Up,
    Cancel,
    /// The pointer left the view.
    Leave,
}

/// The shape of the pointer over the game view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiCursor {
    Arrow,
    /// A pointing hand: something can be pressed.
    Hand,
    /// A closed hand: an item can be taken.
    Grab,
    NotAllowed,
    Hidden,
}

/// A request of the UI to the app.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum UiRequest {
    /// Show an open box for a world file, then give the bytes to [`Game::ui_open_file`].
    OpenFile,
    /// Show a save box for `name` with `bytes`.
    SaveFile {
        name: String,
        bytes: Vec<u8>,
    },
    OpenUrl {
        url: String,
    },
    Fullscreen {
        on: bool,
    },
    Mute {
        on: bool,
    },
    CopyText {
        text: String,
    },
    Quit,
}

/// An item of the menu of the app: it does what its button in Options does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiMenuCommand {
    NewGame,
    Save,
    Open,
    Help,
    About,
    Options,
    Pause,
    Resume,
}

/// A topic of the help file, for the help search of the app menu.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiHelpTopic {
    pub index: u32,
    pub title: String,
    /// The words of the topic, with no pictures.
    pub text: String,
}

/// The size of the last frame in device pixels, and its scale on the screen.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct UiFrameSize {
    pub width: u32,
    pub height: u32,
    /// 1, or less after "Continue with smaller tiles": show the frame at this scale.
    pub scale: f64,
}

/// The last frame of the CPU back end: premultiplied RGBA, row by row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The native hosts know their devices: unlike a web page (see
/// [`da_ui_model::ui::Ui::set_pointers`]), a touch screen with a fine pointer has one.
fn set_pointers(ui: &mut Ui, touch_screen: bool, fine_pointer: bool) {
    if touch_screen && fine_pointer {
        ui.set_keyboard_on_touch_screen();
    } else {
        ui.set_pointers(touch_screen, fine_pointer);
    }
}

#[uniffi::export]
impl Game {
    /// Starts the Rust UI for `platform`. `touch_screen` tells that the main pointer is a
    /// touch screen, and `fine_pointer` that the device has a mouse, a trackpad or a
    /// keyboard. Both together: a tablet with a keyboard, which starts with the keyboard
    /// prompts and keeps the touch layout where the desktop layout does not fit.
    /// `debug` is the debug mode of the build (a debug build of the app).
    pub fn ui_start(
        &self,
        platform: UiPlatform,
        touch_screen: bool,
        fine_pointer: bool,
        debug: bool,
    ) {
        let platform = match platform {
            UiPlatform::MacOs => Platform::MacOs,
            UiPlatform::Ios => Platform::Ios,
            UiPlatform::TvOs => Platform::TvOs,
        };
        let mut host = UiHost::new(platform, clock, debug);
        set_pointers(host.ui_mut(), touch_screen, fine_pointer);
        host.ui_mut().set_title_art(Some(da_title_logo::ART));
        let mut inner = self.lock();
        inner.play.set_debug_mode(debug);
        // Before the first world: the modern UI has no music guard, so the start music plays.
        inner.play.set_ui_mode(da_frontend::UiMode::Modern);
        drop(inner);
        *self.ui_slot() = Some(MainThread::new(host));
    }

    /// Tells the pointers of the device again, as [`Game::ui_start`] does: for a mouse, a
    /// trackpad or a keyboard that connects after the start. As there, it has an effect only
    /// before the first input.
    pub fn ui_set_pointers(&self, touch_screen: bool, fine_pointer: bool) {
        self.with_ui(|host, _| set_pointers(host.ui_mut(), touch_screen, fine_pointer));
    }

    /// Tells the languages of the system for the app, most preferred first (BCP 47 tags):
    /// the UI uses the first that it has while the player chose the language of the system.
    /// The app gives them at the start and when they change.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI gives sequences as owned vectors"
    )]
    pub fn ui_set_system_languages(&self, tags: Vec<String>) {
        self.with_ui(|host, _| host.ui_mut().set_system_languages(&tags));
    }

    /// Draws with the GPU on `layer`, the address of the `CAMetalLayer` of the game view
    /// (`Unmanaged.passUnretained(layer).toOpaque()`), at `width × height` device pixels.
    /// Call it on the main thread, before the first frame. Gives the adapter and the back
    /// end, for the debug panel.
    ///
    /// # Errors
    /// No UI, no adapter or device, or no surface on the layer: use [`Game::ui_use_cpu`].
    pub fn ui_attach_metal_layer(
        &self,
        layer: u64,
        width: u32,
        height: u32,
    ) -> Result<String, GameError> {
        let mut slot = self.ui_slot();
        let host = slot
            .as_mut()
            .and_then(MainThread::get_mut)
            .ok_or_else(|| failed("the UI has not started on this thread"))?;
        let (renderer, output, choice) = metal::connect(layer, width, height)?;
        let choice = choice.to_string();
        host.use_gpu(&self.lock().play, renderer, output, choice.clone());
        Ok(choice)
    }

    /// Draws with the CPU back end; show [`Game::ui_cpu_frame`]. `reason` goes to the debug
    /// panel.
    pub fn ui_use_cpu(&self, reason: &str) {
        let mut slot = self.ui_slot();
        if let Some(host) = slot.as_mut().and_then(MainThread::get_mut) {
            host.use_cpu(&self.lock().play, reason);
        }
    }

    /// The size of the game view in points, the device pixels for each point, the
    /// safe-area insets in points, and whether the current input is touch.
    #[expect(
        clippy::too_many_arguments,
        reason = "UniFFI gives plain numbers; a record would be one more type for Swift"
    )]
    pub fn ui_set_viewport(
        &self,
        width: f64,
        height: f64,
        scale: f64,
        top: f64,
        right: f64,
        bottom: f64,
        left: f64,
        touch: bool,
    ) {
        self.with_ui(|host, _| {
            let mut viewport = Viewport::new(width, height, scale);
            viewport.safe_area = Insets {
                top,
                right,
                bottom,
                left,
            };
            viewport.touch = touch;
            host.set_viewport(viewport);
        });
    }

    /// A key event: W3C `code` and `key`, down or up, repeat, and the modifier keys.
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "the fields of a key event"
    )]
    pub fn ui_key(
        &self,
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

    /// A pointer event at (`x`, `y`) in points of the game view. `button` is the button
    /// that changed (W3C order: 0 main, 1 middle, 2 secondary); `buttons` is the mask of
    /// the buttons that are down (1 main, 2 secondary, 4 middle).
    #[expect(clippy::too_many_arguments, reason = "the fields of a pointer event")]
    pub fn ui_pointer(
        &self,
        id: u64,
        kind: UiPointerKind,
        phase: UiPointerPhase,
        x: f64,
        y: f64,
        button: u8,
        buttons: u8,
        time_ms: f64,
    ) {
        let Some((x, y)) = self.with_ui(|host, _| (host.device(x), host.device(y))) else {
            return;
        };
        let event = InputEvent::Pointer {
            id,
            kind: match kind {
                UiPointerKind::Mouse => PointerKind::Mouse,
                UiPointerKind::Touch => PointerKind::Touch,
                UiPointerKind::Pen => PointerKind::Pen,
            },
            phase: match phase {
                UiPointerPhase::Down => PointerPhase::Down,
                UiPointerPhase::Move => PointerPhase::Move,
                UiPointerPhase::Up => PointerPhase::Up,
                UiPointerPhase::Cancel => PointerPhase::Cancel,
                UiPointerPhase::Leave => PointerPhase::Leave,
            },
            x,
            y,
            button: match button {
                0 => PointerButton::Primary,
                1 => PointerButton::Middle,
                2 => PointerButton::Secondary,
                other => PointerButton::Other(other),
            },
            buttons: PointerButtons {
                primary: buttons & 1 != 0,
                secondary: buttons & 2 != 0,
                middle: buttons & 4 != 0,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A scroll at (`x`, `y`) in points. With `lines`, `dx` and `dy` are lines (a mouse
    /// wheel); else points (a trackpad).
    pub fn ui_wheel(&self, x: f64, y: f64, dx: f64, dy: f64, lines: bool, time_ms: f64) {
        let Some(event) = self.with_ui(|host, _| {
            #[expect(clippy::cast_possible_truncation, reason = "wheel lines fit in f32")]
            let (dx, dy, unit) = if lines {
                (dx as f32, dy as f32, WheelUnit::Lines)
            } else {
                (host.device(dx), host.device(dy), WheelUnit::Pixels)
            };
            InputEvent::Wheel {
                x: host.device(x),
                y: host.device(y),
                dx,
                dy,
                unit,
            }
        }) else {
            return;
        };
        self.ui_event(event, time_ms);
    }

    /// A poll of a gamepad in the W3C standard mapping: its number, its name (it gives the
    /// button symbols), the button values (0 to 1) and the axes (-1 to 1).
    pub fn ui_gamepad(
        &self,
        index: u32,
        id: String,
        buttons: Vec<f32>,
        axes: Vec<f32>,
        time_ms: f64,
    ) {
        let event = InputEvent::Gamepad {
            index,
            id,
            buttons,
            axes,
        };
        self.ui_event(event, time_ms);
    }

    pub fn ui_gamepad_removed(&self, index: u32, time_ms: f64) {
        self.ui_event(InputEvent::GamepadRemoved { index }, time_ms);
    }

    /// The app got (`active`) or lost the focus.
    pub fn ui_focus(&self, active: bool, time_ms: f64) {
        self.ui_event(InputEvent::Focus { active }, time_ms);
    }

    /// An item of the menu of the app.
    pub fn ui_menu(&self, command: UiMenuCommand, time_ms: f64) {
        use da_ui_model::dialogs::DialogId;
        self.with_ui(|host, inner| {
            let (play, time) = (&mut inner.play, duration(time_ms));
            match command {
                UiMenuCommand::NewGame => host.open_dialog(play, DialogId::NewGame, time),
                UiMenuCommand::Save => host.open_dialog(play, DialogId::SaveGame, time),
                UiMenuCommand::Open => host.open_dialog(play, DialogId::OpenGame, time),
                UiMenuCommand::Help => host.open_dialog(play, DialogId::Help, time),
                UiMenuCommand::About => host.open_dialog(play, DialogId::About, time),
                UiMenuCommand::Options => host.open_options(play, time),
                UiMenuCommand::Pause => play.set_paused(true, time),
                UiMenuCommand::Resume => play.set_paused(false, time),
            }
            inner.collect_requests();
        });
    }

    /// The topics of the help file, with their text. Empty with no help file.
    pub fn ui_help_topics(&self) -> Vec<UiHelpTopic> {
        use da_formats::help::Span;
        let inner = self.lock();
        let Some(help) = inner.play.help_file() else {
            return Vec::new();
        };
        help.topics
            .iter()
            .enumerate()
            .map(|(index, topic)| {
                let text = topic
                    .paragraphs
                    .iter()
                    .map(|paragraph| {
                        paragraph
                            .iter()
                            .map(|span| match span {
                                Span::Text(text) | Span::Link { text, .. } => text.as_str(),
                                Span::LineBreak | Span::Tab => " ",
                                Span::Picture(_) => "",
                            })
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                UiHelpTopic {
                    index: u32::try_from(index).unwrap_or(u32::MAX),
                    title: topic.title.clone(),
                    text,
                }
            })
            .collect()
    }

    /// Opens the help on the topic `index` of [`Self::ui_help_topics`].
    pub fn ui_help_topic(&self, index: u32, time_ms: f64) {
        self.with_ui(|host, inner| {
            let topic = usize::try_from(index).unwrap_or(usize::MAX);
            host.open_help_topic(&mut inner.play, topic, duration(time_ms));
            inner.collect_requests();
        });
    }

    /// The game is paused (for the Pause and Resume items of the menu).
    pub fn ui_paused(&self) -> bool {
        self.lock().play.paused()
    }

    /// Runs the UI and the game to `time_ms` and draws the frame if it changed. Gives whether
    /// there are new pixels: on the CPU path, show [`Game::ui_cpu_frame`] then.
    pub fn ui_frame(&self, time_ms: f64) -> bool {
        self.with_ui(|host, inner| {
            if let Some(bench) = &mut inner.bench {
                inner.play.autoplay(bench, duration(time_ms));
            }
            let changed = host.frame(&mut inner.play, duration(time_ms));
            inner.collect_requests();
            changed
        })
        .unwrap_or(false)
    }

    /// The size and the scale of the last frame.
    pub fn ui_frame_size(&self) -> UiFrameSize {
        self.with_ui(|host, _| {
            let (width, height) = host.size();
            UiFrameSize {
                width,
                height,
                scale: host.scale(),
            }
        })
        .unwrap_or(UiFrameSize {
            width: 0,
            height: 0,
            scale: 1.0,
        })
    }

    /// The last frame of the CPU back end, or `None` on the GPU path.
    pub fn ui_cpu_frame(&self) -> Option<UiPixels> {
        self.with_ui(|host, _| {
            host.cpu_frame().map(|frame| UiPixels {
                width: frame.width(),
                height: frame.height(),
                rgba: frame.data().to_vec(),
            })
        })
        .flatten()
    }

    /// The pixels of the last frame of either back end (it waits for the GPU), for a debug
    /// picture: the terminal of the development Mac cannot take screenshots.
    pub fn ui_snapshot(&self) -> Option<UiPixels> {
        self.with_ui(|host, _| {
            host.frame_pixels().map(|(width, height, rgba)| UiPixels {
                width,
                height,
                rgba,
            })
        })
        .flatten()
    }

    /// The color around the game, as `0xRRGGBB`.
    pub fn ui_page_color(&self) -> u32 {
        self.with_ui(|host, _| {
            let color = host.ui().page_color();
            u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b)
        })
        .unwrap_or(0)
    }

    pub fn ui_cursor(&self) -> UiCursor {
        match self.with_ui(|host, _| host.cursor()) {
            Some(Cursor::Hand) => UiCursor::Hand,
            Some(Cursor::Grab) => UiCursor::Grab,
            Some(Cursor::NotAllowed) => UiCursor::NotAllowed,
            Some(Cursor::Hidden) => UiCursor::Hidden,
            Some(Cursor::Arrow) | None => UiCursor::Arrow,
        }
    }

    /// The requests of the UI to the app since the last call.
    pub fn ui_take_requests(&self) -> Vec<UiRequest> {
        self.with_ui(|host, _| {
            host.take_requests()
                .into_iter()
                .filter_map(request)
                .collect()
        })
        .unwrap_or_default()
    }

    /// The bytes of the world file that the player chose after [`UiRequest::OpenFile`].
    pub fn ui_open_file(&self, bytes: &[u8], time_ms: f64) {
        self.with_ui(|host, inner| {
            host.open_file(&mut inner.play, bytes, duration(time_ms));
            inner.collect_requests();
        });
    }

    /// The text of a paste: the seed field of New game takes its digits.
    pub fn ui_text_entered(&self, text: &str) {
        self.with_ui(|host, _| host.text_entered(text));
    }

    /// The back end that draws, for the debug panel.
    pub fn ui_renderer(&self) -> String {
        self.with_ui(|host, _| host.renderer_choice().to_owned())
            .unwrap_or_default()
    }

    /// The mean time in ms of each part of a frame since the last call; starts a new count.
    pub fn ui_timing(&self) -> String {
        self.with_ui(|host, _| host.take_timing().summary())
            .unwrap_or_default()
    }
}

impl Game {
    fn ui_slot(&self) -> std::sync::MutexGuard<'_, Option<MainThread<UiHost>>> {
        self.ui
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Runs `work` with the UI and the game; `None` before [`Game::ui_start`] or on another
    /// thread. The UI lock comes first, then the game lock, always in this order.
    fn with_ui<T>(&self, work: impl FnOnce(&mut UiHost, &mut crate::Inner) -> T) -> Option<T> {
        let mut slot = self.ui_slot();
        let host = slot.as_mut().and_then(MainThread::get_mut)?;
        let mut inner = self.lock();
        let out = work(host, &mut inner);
        for line in host.take_log() {
            inner.log.push(line);
        }
        Some(out)
    }

    fn ui_event(&self, event: InputEvent, time_ms: f64) {
        self.with_ui(|host, inner| {
            host.event(&mut inner.play, event, duration(time_ms));
            inner.collect_requests();
        });
    }
}

fn request(request: HostRequest) -> Option<UiRequest> {
    Some(match request {
        HostRequest::UploadGamePicture
        | HostRequest::UploadTiles
        | HostRequest::UploadPicture(_)
        | HostRequest::UploadMiniature(_)
        // The web page loads the SoundFont; the app has it in the program.
        | HostRequest::RetrySoundFont => return None,
        HostRequest::OpenFile => UiRequest::OpenFile,
        HostRequest::SaveFile { name, bytes } => UiRequest::SaveFile { name, bytes },
        HostRequest::OpenUrl(url) => UiRequest::OpenUrl { url },
        HostRequest::Fullscreen(on) => UiRequest::Fullscreen { on },
        HostRequest::Mute(on) => UiRequest::Mute { on },
        HostRequest::CopyText(text) => UiRequest::CopyText { text },
        HostRequest::Quit => UiRequest::Quit,
    })
}

/// A clock in ms for the timing of the frames.
fn clock() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// A value that only the thread that made it may use or drop.
///
/// The value is never touched on another thread: [`Self::get_mut`] gives `None` there, and
/// a drop there leaks the value. So the value can move to another thread inside the
/// wrapper (for example in the `Game` that Swift keeps), and the wrapper is `Send` even when
/// the value is not.
pub(crate) struct MainThread<T> {
    owner: std::thread::ThreadId,
    value: Option<T>,
}

impl<T> MainThread<T> {
    fn new(value: T) -> Self {
        Self {
            owner: std::thread::current().id(),
            value: Some(value),
        }
    }

    fn get_mut(&mut self) -> Option<&mut T> {
        if std::thread::current().id() == self.owner {
            self.value.as_mut()
        } else {
            None
        }
    }
}

impl<T> Drop for MainThread<T> {
    fn drop(&mut self) {
        if std::thread::current().id() != self.owner {
            std::mem::forget(self.value.take());
        }
    }
}

// SAFETY: the value is used and dropped only on the thread that made it (see the type).
#[allow(unsafe_code, reason = "the one unsafe item of the UI module")]
unsafe impl<T> Send for MainThread<T> {}

/// The `wgpu` surface on the `CAMetalLayer` of the app.
mod metal {
    use da_ui_rendering::GpuRenderer;
    use da_ui_rendering::gpu::surface::{SurfaceOutput, connect as connect_surface};
    use da_ui_rendering::select::Choice;

    use crate::{GameError, failed};

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    pub(super) fn connect(
        layer: u64,
        width: u32,
        height: u32,
    ) -> Result<(GpuRenderer, SurfaceOutput, Choice), GameError> {
        let layer = std::ptr::with_exposed_provenance_mut::<std::ffi::c_void>(
            usize::try_from(layer).map_err(failed)?,
        );
        if layer.is_null() {
            return Err(failed("no layer"));
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::METAL;
        // The Metal of the iOS and tvOS simulators stops the app at the test of indirect
        // command buffers that wgpu-hal 31 runs when it opens a device. That test does not
        // run with this flag. The flag also limits wgpu to the WebGPU features, which the
        // renderer of the web page uses too.
        #[cfg(target_abi = "sim")]
        {
            descriptor.flags |= wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE;
        }
        let instance = wgpu::Instance::new(descriptor);
        // SAFETY: Swift gives the address of the `CAMetalLayer` of its game view on the main
        // thread, and keeps the view (and so the layer) while the game draws. wgpu checks
        // the class of the layer and keeps its own reference to it.
        #[allow(unsafe_code, reason = "wgpu has no safe target for a CAMetalLayer")]
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        }
        .map_err(failed)?;
        pollster::block_on(connect_surface(&instance, surface, width, height))
            .map_err(|reason| failed(format!("{reason:?}")))
    }

    /// Other systems (the tests on Linux): no Metal.
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "tvos")))]
    pub(super) fn connect(
        _layer: u64,
        _width: u32,
        _height: u32,
    ) -> Result<(GpuRenderer, SurfaceOutput, Choice), GameError> {
        Err(failed("Metal is only on Apple systems"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> std::sync::Arc<Game> {
        std::sync::Arc::new(Game::with_play(da_frontend::Play::new(
            da_engine::test_game::game(),
            0,
        )))
    }

    #[test]
    fn the_cpu_back_end_draws_a_frame_of_the_view_in_device_pixels() {
        let game = game();
        game.ui_start(UiPlatform::MacOs, false, true, false);
        game.ui_use_cpu("test");
        game.ui_set_viewport(800.0, 500.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        assert!(game.ui_frame(16.0), "the first frame has pixels");
        let size = game.ui_frame_size();
        assert_eq!((size.width, size.height), (1600, 1000));
        let frame = game.ui_cpu_frame().expect("a CPU frame");
        assert_eq!((frame.width, frame.height), (1600, 1000));
        assert_eq!(frame.rgba.len(), 1600 * 1000 * 4);
        assert!(game.ui_renderer().starts_with("CPU"));
    }

    /// After a run that did not end cleanly, the classic game starts with the music off;
    /// the new UI turns it on before the first world, so its start music plays.
    #[test]
    fn the_ui_start_turns_the_music_on_before_the_first_world() {
        let game = game();
        game.load_profile("[OPTIONS]\r\nPlayMusic=1\r\nMIDILoad=-1\r\n");
        assert!(
            game.profile_text().contains("PlayMusic=0\r\n"),
            "the guard fired"
        );
        game.ui_start(UiPlatform::MacOs, false, true, false);
        assert!(game.profile_text().contains("PlayMusic=1\r\n"));
    }

    #[test]
    fn another_thread_cannot_use_the_ui() {
        let game = game();
        game.ui_start(UiPlatform::MacOs, false, true, false);
        game.ui_use_cpu("test");
        game.ui_set_viewport(800.0, 500.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
        let other = std::sync::Arc::clone(&game);
        let drawn = std::thread::spawn(move || other.ui_frame(16.0))
            .join()
            .expect("the thread ends");
        assert!(!drawn, "the other thread gets no UI");
        assert!(game.ui_frame(16.0), "the main thread still draws");
        // A drop on another thread leaks the UI and does not touch it.
        std::thread::spawn(move || drop(game))
            .join()
            .expect("the thread ends");
    }

    #[test]
    fn a_click_on_the_mouse_gives_device_pixels() {
        let game = game();
        game.ui_start(UiPlatform::MacOs, false, true, false);
        game.ui_set_viewport(800.0, 500.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        let pixels = game.with_ui(|host, _| host.device(10.5));
        assert_eq!(pixels, Some(21.0));
    }
}
