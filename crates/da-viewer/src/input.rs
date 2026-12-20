//! The events of SDL as the input events of the UI.

use da_ui_model::input::{
    InputEvent, PointerButton, PointerButtons, PointerKind, PointerPhase, WheelUnit,
};
use sdl3::event::{Event, WindowEvent};
use sdl3::mouse::MouseButton;
use sdl3::video::Window;

use crate::keys;
use crate::pads::Pads;

/// The id of the mouse pointer; a finger has its SDL id plus [`FIRST_FINGER`].
const MOUSE: u64 = 1;
const FIRST_FINGER: u64 = 2;

/// The input devices. They go from the files window to the game window, because SDL tells
/// only one time that a gamepad is there.
pub struct Inputs {
    pub pads: Pads,
    buttons: PointerButtons,
}

impl Inputs {
    pub fn new(pads: Pads) -> Self {
        Self {
            pads,
            buttons: PointerButtons::default(),
        }
    }

    /// The input of `event` in `window`, with positions in device pixels.
    pub fn event(&mut self, event: &Event, window: &Window) -> Option<InputEvent> {
        if let Some(removed) = self.pads.event(event) {
            return Some(removed);
        }
        let density = window.pixel_density();
        match *event {
            Event::KeyDown {
                keycode,
                scancode,
                keymod,
                repeat,
                ..
            } => keys::event(scancode, keycode, keymod, true, repeat),
            Event::KeyUp {
                keycode,
                scancode,
                keymod,
                ..
            } => keys::event(scancode, keycode, keymod, false, false),
            Event::MouseMotion { x, y, .. } => Some(self.mouse(
                PointerPhase::Move,
                PointerButton::Primary,
                (x * density, y * density),
            )),
            Event::MouseButtonDown {
                mouse_btn, x, y, ..
            } => self.mouse_button(mouse_btn, true, (x * density, y * density)),
            Event::MouseButtonUp {
                mouse_btn, x, y, ..
            } => self.mouse_button(mouse_btn, false, (x * density, y * density)),
            Event::MouseWheel {
                x,
                y,
                mouse_x,
                mouse_y,
                ..
            } => Some(InputEvent::Wheel {
                x: mouse_x * density,
                y: mouse_y * density,
                dx: x,
                // SDL: away from the player is positive. W3C: the content up is positive.
                dy: -y,
                unit: WheelUnit::Lines,
            }),
            Event::Window {
                win_event: WindowEvent::MouseLeave,
                ..
            } => Some(self.mouse(PointerPhase::Leave, PointerButton::Primary, (-1.0, -1.0))),
            Event::FingerDown {
                finger_id, x, y, ..
            } => Some(finger(window, finger_id, PointerPhase::Down, (x, y))),
            Event::FingerMotion {
                finger_id, x, y, ..
            } => Some(finger(window, finger_id, PointerPhase::Move, (x, y))),
            Event::FingerUp {
                finger_id, x, y, ..
            } => Some(finger(window, finger_id, PointerPhase::Up, (x, y))),
            Event::FingerCanceled {
                finger_id, x, y, ..
            } => Some(finger(window, finger_id, PointerPhase::Cancel, (x, y))),
            _ => None,
        }
    }

    fn mouse_button(
        &mut self,
        button: MouseButton,
        down: bool,
        at: (f32, f32),
    ) -> Option<InputEvent> {
        let button = match button {
            MouseButton::Left => {
                self.buttons.primary = down;
                PointerButton::Primary
            }
            MouseButton::Right => {
                self.buttons.secondary = down;
                PointerButton::Secondary
            }
            MouseButton::Middle => {
                self.buttons.middle = down;
                PointerButton::Middle
            }
            // The W3C numbers of the side buttons.
            MouseButton::X1 => PointerButton::Other(3),
            MouseButton::X2 => PointerButton::Other(4),
            MouseButton::Unknown => return None,
        };
        let phase = if down {
            PointerPhase::Down
        } else {
            PointerPhase::Up
        };
        Some(self.mouse(phase, button, at))
    }

    fn mouse(&self, phase: PointerPhase, button: PointerButton, (x, y): (f32, f32)) -> InputEvent {
        InputEvent::Pointer {
            id: MOUSE,
            kind: PointerKind::Mouse,
            phase,
            x,
            y,
            button,
            buttons: self.buttons,
        }
    }
}

/// A touch at (`x`, `y`), from 0 to 1 in the window.
fn finger(window: &Window, finger: u64, phase: PointerPhase, (x, y): (f32, f32)) -> InputEvent {
    let (width, height) = window.size_in_pixels();
    #[expect(clippy::cast_precision_loss, reason = "a window size fits in f32")]
    let (width, height) = (width as f32, height as f32);
    InputEvent::Pointer {
        id: finger.wrapping_add(FIRST_FINGER),
        kind: PointerKind::Touch,
        phase,
        x: x * width,
        y: y * height,
        button: PointerButton::Primary,
        buttons: PointerButtons {
            primary: matches!(phase, PointerPhase::Down | PointerPhase::Move),
            ..PointerButtons::default()
        },
    }
}
