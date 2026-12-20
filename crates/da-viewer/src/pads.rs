//! Reads the open gamepads at each frame and gives them in the W3C standard mapping, as the
//! web page does.

use std::collections::HashMap;

use da_ui_model::input::InputEvent;
use sdl3::GamepadSubsystem;
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};

/// The buttons in the order of the W3C standard mapping. The triggers (`None`) are axes.
const BUTTONS: [Option<Button>; 17] = [
    Some(Button::South),
    Some(Button::East),
    Some(Button::West),
    Some(Button::North),
    Some(Button::LeftShoulder),
    Some(Button::RightShoulder),
    None,
    None,
    Some(Button::Back),
    Some(Button::Start),
    Some(Button::LeftStick),
    Some(Button::RightStick),
    Some(Button::DPadUp),
    Some(Button::DPadDown),
    Some(Button::DPadLeft),
    Some(Button::DPadRight),
    Some(Button::Guide),
];
const LEFT_TRIGGER: usize = 6;
const RIGHT_TRIGGER: usize = 7;

struct Pad {
    gamepad: Gamepad,
    id: String,
}

/// The gamepads by their SDL instance id.
pub struct Pads {
    subsystem: GamepadSubsystem,
    open: HashMap<u32, Pad>,
}

impl Pads {
    pub fn new(subsystem: GamepadSubsystem) -> Self {
        Self {
            subsystem,
            open: HashMap::new(),
        }
    }

    /// Opens a new gamepad, or gives the event of one that went away.
    pub fn event(&mut self, event: &Event) -> Option<InputEvent> {
        match *event {
            Event::GamepadAdded { which, .. } => {
                match self.subsystem.open(which) {
                    Ok(gamepad) => {
                        let id = id(
                            &gamepad.name().unwrap_or_default(),
                            gamepad.vendor_id(),
                            gamepad.product_id(),
                        );
                        self.open.insert(which.raw(), Pad { gamepad, id });
                    }
                    Err(error) => eprintln!("gamepad {}: {error}", which.raw()),
                }
                None
            }
            Event::GamepadRemoved { which, .. } => self
                .open
                .remove(&which.raw())
                .map(|_| InputEvent::GamepadRemoved { index: which.raw() }),
            _ => None,
        }
    }

    /// The state of each gamepad now.
    pub fn poll(&self) -> Vec<InputEvent> {
        self.open
            .iter()
            .map(|(&index, Pad { gamepad, id })| InputEvent::Gamepad {
                index,
                id: id.clone(),
                buttons: BUTTONS
                    .iter()
                    .enumerate()
                    .map(|(place, button)| match (place, button) {
                        (_, Some(button)) => f32::from(u8::from(gamepad.button(*button))),
                        (LEFT_TRIGGER, None) => travel(gamepad.axis(Axis::TriggerLeft)),
                        (RIGHT_TRIGGER, None) => travel(gamepad.axis(Axis::TriggerRight)),
                        (_, None) => 0.0,
                    })
                    .collect(),
                axes: [Axis::LeftX, Axis::LeftY, Axis::RightX, Axis::RightY]
                    .map(|axis| travel(gamepad.axis(axis)))
                    .to_vec(),
            })
            .collect()
    }
}

/// An axis value from -1 to 1.
fn travel(value: i16) -> f32 {
    (f32::from(value) / f32::from(i16::MAX)).max(-1.0)
}

/// The id of a gamepad as Chromium writes it: the UI reads the button symbols from the USB
/// numbers and the name (`da_ui_model::input::gamepad_ids`).
fn id(name: &str, vendor: Option<u16>, product: Option<u16>) -> String {
    match (vendor, product) {
        (Some(vendor), Some(product)) => {
            format!("{name} (STANDARD GAMEPAD Vendor: {vendor:04x} Product: {product:04x})")
        }
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_ui_model::input::gamepad_ids::{PadFamily, gamepad_family};

    #[test]
    fn the_id_tells_the_button_symbols() {
        let dualsense = id("Wireless Controller", Some(0x054c), Some(0x0ce6));
        assert_eq!(gamepad_family(&dualsense), PadFamily::DualSense);
        let xbox = id("Controller", Some(0x045e), Some(0x02ea));
        assert_eq!(gamepad_family(&xbox), PadFamily::Xbox);
        assert_eq!(id("Pad", None, None), "Pad");
    }

    #[test]
    fn an_axis_goes_from_minus_one_to_one() {
        assert!((travel(i16::MAX) - 1.0).abs() < f32::EPSILON);
        assert!((travel(i16::MIN) + 1.0).abs() < f32::EPSILON);
        assert!(travel(0).abs() < f32::EPSILON);
    }
}
