//! The keyboard and the mouse of the pilot: they make the events that a player makes.

use da_engine::{Buttons, Position, cell_center_in_view};
use da_frontend::Play;
use da_player::Intent;
use da_ui_model::IntRect;
use da_ui_model::hud_geometry::PLAY_AREA_PIXELS;
use da_ui_model::input::{
    InputEvent, Mods, PointerButton, PointerButtons, PointerKind, PointerPhase,
};

use crate::record::{Input, key};

/// The keys of the game buttons with the default key settings.
const KEYS: [(Buttons, &str, &str); 12] = [
    (Buttons::UP, "ArrowUp", "ArrowUp"),
    (Buttons::DOWN, "ArrowDown", "ArrowDown"),
    (Buttons::LEFT, "ArrowLeft", "ArrowLeft"),
    (Buttons::RIGHT, "ArrowRight", "ArrowRight"),
    (Buttons::UP_LEFT, "Home", "Home"),
    (Buttons::UP_RIGHT, "PageUp", "PageUp"),
    (Buttons::DOWN_LEFT, "End", "End"),
    (Buttons::DOWN_RIGHT, "PageDown", "PageDown"),
    (Buttons::ACTION, "KeyE", "e"),
    (Buttons::ATTACK, "Space", " "),
    (Buttons::PUSH, "ShiftLeft", "Shift"),
    (Buttons::MAP, "KeyM", "m"),
];

/// The number keys select the first items; the key for the next item selects the others.
const NUMBERED_ITEMS: usize = 9;

#[derive(Debug, Default)]
pub struct Hands {
    held: Buttons,
}

impl Hands {
    /// The events that do `intent`.
    pub fn events(&mut self, intent: Intent, play: &Play) -> Vec<Input> {
        let mut events = Vec::new();
        let tap = |held: Buttons, button: Buttons| {
            if held.contains(button) {
                Buttons::NONE
            } else {
                button
            }
        };
        let hold = match intent {
            Intent::Hold(buttons) => buttons,
            Intent::CloseText => tap(self.held, Buttons::ACTION),
            Intent::TakeFoundItem => tap(self.held, Buttons::ATTACK),
            Intent::CloseMap => tap(self.held, Buttons::MAP),
            Intent::UseOnHero { .. }
            | Intent::UseAt { .. }
            | Intent::Face { .. }
            | Intent::Stop(_) => Buttons::NONE,
        };
        self.hold(hold, &mut events);
        match intent {
            Intent::UseOnHero { item } if select(play, item, &mut events) => {
                press("KeyF", "f", &mut events);
            }
            Intent::UseAt { item, at } if select(play, item, &mut events) => {
                let phases = [
                    PointerPhase::Move,
                    PointerPhase::Down,
                    PointerPhase::Up,
                    PointerPhase::Leave,
                ];
                events.extend(phases.map(|phase| Input::Mouse { phase, cell: at }));
            }
            Intent::Face { at } => events.push(Input::Mouse {
                phase: PointerPhase::Move,
                cell: at,
            }),
            _ => {}
        }
        events
    }

    /// The events that release all the keys.
    pub fn release(&mut self) -> Vec<Input> {
        let mut events = Vec::new();
        self.hold(Buttons::NONE, &mut events);
        events
    }

    fn hold(&mut self, hold: Buttons, events: &mut Vec<Input>) {
        let shift = hold.contains(Buttons::PUSH);
        let (released, added) = (self.held.without(hold), hold.without(self.held));
        // As in the original, the release of any key (also Shift after a pull) ends the walk
        // of a held walk key, and the system repeats only the last key pressed (also Shift
        // pressed during a walk): a player presses the walk key again, after the other keys.
        let again = if released.with(added).is_empty() {
            Buttons::NONE
        } else {
            hold.common(self.held).common(walk_keys())
        };
        let mut send = |buttons: Buttons, down: bool| {
            for (button, code, name) in KEYS {
                if buttons.contains(button) {
                    events.push(key(code, name, down, shift));
                }
            }
        };
        send(released.with(again), false);
        let pressed = added.with(again);
        send(pressed.without(walk_keys()), true);
        send(pressed.common(walk_keys()), true);
        self.held = hold;
    }
}

/// The buttons of the eight walk keys.
fn walk_keys() -> Buttons {
    KEYS[..8]
        .iter()
        .fold(Buttons::NONE, |all, &(button, ..)| all.with(button))
}

/// A key goes down and up.
pub fn press(code: &str, name: &str, events: &mut Vec<Input>) {
    events.push(key(code, name, true, false));
    events.push(key(code, name, false, false));
}

/// Scrolls the open text by one line: Shift+S with the default key settings.
pub fn scroll_text_down(events: &mut Vec<Input>) {
    events.push(key("ShiftLeft", "Shift", true, true));
    events.push(key("KeyS", "S", true, true));
    events.push(key("KeyS", "S", false, true));
    events.push(key("ShiftLeft", "Shift", false, false));
}

/// Selects the item, if the hero has it and it is not selected.
fn select(play: &Play, item: u16, events: &mut Vec<Input>) -> bool {
    let Some(index) = play
        .game_state()
        .and_then(|state| state.world.inventory.iter().position(|&each| each == item))
    else {
        return false;
    };
    if play
        .selected_item()
        .is_some_and(|selected| selected.index == index)
    {
        return true;
    }
    let number = index.min(NUMBERED_ITEMS - 1) + 1;
    press(&format!("Digit{number}"), &number.to_string(), events);
    for _ in NUMBERED_ITEMS..=index {
        press("KeyX", "x", events);
    }
    true
}

/// The event of `input` for the UI, or `None` for the mouse when the window shows no zone.
/// `view` is the clear view of the play area on the surface, in device pixels.
pub fn event_of(input: Input, play: &Play, view: Option<IntRect>) -> Option<InputEvent> {
    Some(match input {
        Input::Key {
            code,
            name,
            down,
            shift,
        } => InputEvent::Key {
            code,
            key: name,
            down,
            repeat: false,
            mods: Mods {
                shift,
                ..Mods::default()
            },
        },
        Input::Mouse { phase, cell } => {
            let (x, y) = point_of(play, view, cell)?;
            InputEvent::Pointer {
                id: 1,
                kind: PointerKind::Mouse,
                phase,
                x,
                y,
                button: PointerButton::Primary,
                buttons: PointerButtons {
                    primary: phase == PointerPhase::Down,
                    ..PointerButtons::default()
                },
            }
        }
    })
}

/// The middle of a cell of the zone on the surface.
fn point_of(play: &Play, view: Option<IntRect>, at: Position) -> Option<(f32, f32)> {
    let world = &play.game_state()?.world;
    let width = world.current_zone().width;
    let pixel = cell_center_in_view(width, world.hero.position, at);
    Some(surface_point(view?, pixel.x, pixel.y))
}

/// The middle of a pixel of the play area on the surface.
#[expect(clippy::cast_precision_loss, reason = "screen sizes are small")]
fn surface_point(view: IntRect, x: i32, y: i32) -> (f32, f32) {
    let at = |start: i32, size: u32, pixel: i32| {
        start as f32 + (pixel as f32 + 0.5) / PLAY_AREA_PIXELS as f32 * size as f32
    };
    (at(view.x, view.width, x), at(view.y, view.height, y))
}

#[cfg(test)]
mod tests {
    use da_ui_model::input::play_point::play_area_pixel;

    use super::*;

    #[test]
    fn a_surface_point_is_on_its_play_area_pixel() {
        let view = IntRect {
            x: 131,
            y: 82,
            width: 576,
            height: 576,
        };
        for pixel in [0, 1, 144, 287] {
            let (x, y) = surface_point(view, pixel, 287 - pixel);
            assert_eq!(play_area_pixel(x, y, view), (pixel, 287 - pixel));
        }
    }

    #[test]
    fn a_held_walk_key_is_pressed_again_after_shift_goes_down() {
        let mut hands = Hands::default();
        let mut events = Vec::new();
        hands.hold(Buttons::UP, &mut events);
        hands.hold(Buttons::UP.with(Buttons::PUSH), &mut events);
        assert_eq!(
            events,
            [
                key("ArrowUp", "ArrowUp", true, false),
                key("ArrowUp", "ArrowUp", false, true),
                key("ShiftLeft", "Shift", true, true),
                key("ArrowUp", "ArrowUp", true, true),
            ]
        );
        assert_eq!(hands.release().len(), 2);
        assert_eq!(hands.release(), []);
    }

    #[test]
    fn a_held_walk_key_goes_up_and_down_again_after_the_release_of_another_key() {
        let mut hands = Hands::default();
        let mut events = Vec::new();
        hands.hold(Buttons::DOWN.with(Buttons::PUSH), &mut events);
        events.clear();
        hands.hold(Buttons::DOWN, &mut events);
        assert_eq!(
            events,
            [
                key("ArrowDown", "ArrowDown", false, false),
                key("ShiftLeft", "Shift", false, false),
                key("ArrowDown", "ArrowDown", true, false),
            ]
        );
    }
}
