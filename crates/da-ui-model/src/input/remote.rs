//! The Siri Remote in the game: layout A and push mode P1 (decisions/input-siri-remote.md).
//!
//! The host gives the remote as a gamepad (see [`super::symbols`] for the button slots):
//! South is the press, West is Play/Pause, Start is Back or MENU, and the directions are
//! the D-pad and the left stick. [`RemoteInput::translate`] turns these controls into the
//! gamepad controls that the bindings of the core know:
//!
//! - Game: the press attacks (gamepad West). A short Play/Pause uses the selected item
//!   (gamepad right trigger, on the release). Play/Pause held for [`PUSH_HOLD`] turns push
//!   mode on: the push control (gamepad East) stays down until the hero stops (all
//!   directions up after a walk). Back opens the pause menu ([`RemoteCommand::PauseMenu`]).
//! - Text: the press continues (gamepad South). Back opens the pause menu.
//! - A screen: the press is gamepad South (Continue or the focused control), Back is
//!   gamepad East (Close), and a short Play/Pause is gamepad West (the screens give it
//!   their own action).

use std::time::Duration;

use da_input::{Change, Control, ControlEvent, Device, GamepadButton, Stick};

/// How long Play/Pause must stay down to turn push mode on (P1: half a second).
pub const PUSH_HOLD: Duration = Duration::from_millis(500);

/// Where the remote input goes now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteContext {
    /// No screen is open and no text of the game shows.
    Game,
    /// No screen is open, and a text of the game shows.
    Text,
    /// A screen (the pause menu, the journal, Options or a dialog) is open.
    Screen,
}

/// An action of the remote that the UI does itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    PauseMenu,
}

/// The state of push mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Push {
    #[default]
    Off,
    /// The push control is down. `walked`: a direction was down since then.
    On { walked: bool },
}

/// The state of one remote.
#[derive(Clone, Debug, Default)]
pub struct RemoteInput {
    device: Option<Device>,
    context: Option<RemoteContext>,
    /// Play/Pause is down since this time.
    play_pause_since: Option<Duration>,
    /// The hold of Play/Pause turned push mode on: its release does not use the item.
    hold_used: bool,
    push: Push,
    /// The direction controls that are down.
    directions: Vec<Control>,
}

impl RemoteInput {
    /// Whether push mode is on (the HUD shows it).
    #[must_use]
    pub const fn push_mode(&self) -> bool {
        matches!(self.push, Push::On { .. })
    }

    /// Turns the controls of one poll of the remote into controls for the bindings, and
    /// gives the commands for the UI.
    pub fn translate(
        &mut self,
        events: Vec<ControlEvent>,
        context: RemoteContext,
    ) -> (Vec<ControlEvent>, Vec<RemoteCommand>) {
        let mut out = Vec::with_capacity(events.len());
        let mut commands = Vec::new();
        if context != RemoteContext::Game
            && let Some(device) = self.device
        {
            let time = events.first().map_or(Duration::ZERO, |event| event.time);
            self.end_push(device, time, &mut out);
        }
        self.context = Some(context);
        for event in events {
            self.device = Some(event.device);
            let as_pad = |button| ControlEvent {
                control: Control::Gamepad(button),
                ..event
            };
            match event.control {
                control if is_direction(control) => {
                    self.direction(event, &mut out);
                }
                Control::Gamepad(GamepadButton::South) => out.push(as_pad(match context {
                    RemoteContext::Game => GamepadButton::West,
                    RemoteContext::Text | RemoteContext::Screen => GamepadButton::South,
                })),
                Control::Gamepad(GamepadButton::West) => self.play_pause(event, &mut out),
                Control::Gamepad(GamepadButton::Start) => match context {
                    RemoteContext::Screen => out.push(as_pad(GamepadButton::East)),
                    RemoteContext::Game | RemoteContext::Text => {
                        if event.change == Change::Down {
                            commands.push(RemoteCommand::PauseMenu);
                        }
                    }
                },
                // The remote has no other controls.
                _ => {}
            }
        }
        (out, commands)
    }

    /// Turns push mode on when Play/Pause has stayed down for [`PUSH_HOLD`] in the game.
    /// Call it at each frame: no poll comes while the remote does not change.
    pub fn tick(&mut self, now: Duration) -> Vec<ControlEvent> {
        let (Some(since), Some(device)) = (self.play_pause_since, self.device) else {
            return Vec::new();
        };
        if self.hold_used
            || self.context != Some(RemoteContext::Game)
            || now.saturating_sub(since) < PUSH_HOLD
        {
            return Vec::new();
        }
        self.hold_used = true;
        self.push = Push::On {
            walked: !self.directions.is_empty(),
        };
        vec![ControlEvent {
            device,
            control: Control::Gamepad(GamepadButton::East),
            change: Change::Down,
            time: now,
        }]
    }

    fn direction(&mut self, event: ControlEvent, out: &mut Vec<ControlEvent>) {
        match event.change {
            Change::Down => {
                if !self.directions.contains(&event.control) {
                    self.directions.push(event.control);
                }
                if let Push::On { walked } = &mut self.push {
                    *walked = true;
                }
                out.push(event);
            }
            Change::Up => {
                self.directions.retain(|&control| control != event.control);
                out.push(event);
                if self.directions.is_empty() && self.push == (Push::On { walked: true }) {
                    self.end_push(event.device, event.time, out);
                }
            }
        }
    }

    fn play_pause(&mut self, event: ControlEvent, out: &mut Vec<ControlEvent>) {
        match event.change {
            Change::Down => {
                self.play_pause_since = Some(event.time);
                self.hold_used = false;
            }
            Change::Up => {
                let short = self.play_pause_since.take().is_some() && !self.hold_used;
                if !short {
                    return;
                }
                let button = match self.context {
                    Some(RemoteContext::Game) => GamepadButton::RightTrigger,
                    Some(RemoteContext::Screen) => GamepadButton::West,
                    Some(RemoteContext::Text) | None => return,
                };
                for change in [Change::Down, Change::Up] {
                    out.push(ControlEvent {
                        control: Control::Gamepad(button),
                        change,
                        ..event
                    });
                }
            }
        }
    }

    fn end_push(&mut self, device: Device, time: Duration, out: &mut Vec<ControlEvent>) {
        if self.push_mode() {
            self.push = Push::Off;
            out.push(ControlEvent {
                device,
                control: Control::Gamepad(GamepadButton::East),
                change: Change::Up,
                time,
            });
        }
    }
}

const fn is_direction(control: Control) -> bool {
    matches!(
        control,
        Control::Gamepad(
            GamepadButton::DPadUp
                | GamepadButton::DPadDown
                | GamepadButton::DPadLeft
                | GamepadButton::DPadRight
        ) | Control::Stick(Stick::Left, _)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn event(button: GamepadButton, change: Change, time: u64) -> ControlEvent {
        ControlEvent {
            device: Device::gamepad(0),
            control: Control::Gamepad(button),
            change,
            time: ms(time),
        }
    }

    fn controls(events: &[ControlEvent]) -> Vec<(GamepadButton, Change)> {
        events
            .iter()
            .filter_map(|event| match event.control {
                Control::Gamepad(button) => Some((button, event.change)),
                _ => None,
            })
            .collect()
    }

    use Change::{Down, Up};
    use GamepadButton::{DPadRight, East, RightTrigger, South, Start, West};

    #[test]
    fn in_the_game_the_press_attacks_and_back_opens_the_pause_menu() {
        let mut remote = RemoteInput::default();
        let (out, commands) = remote.translate(
            vec![event(South, Down, 0), event(Start, Down, 0)],
            RemoteContext::Game,
        );
        assert_eq!(controls(&out), [(West, Down)]);
        assert_eq!(commands, [RemoteCommand::PauseMenu]);
        let (out, commands) = remote.translate(vec![event(Start, Up, 50)], RemoteContext::Game);
        assert!(out.is_empty() && commands.is_empty());
    }

    #[test]
    fn on_a_text_the_press_continues_and_on_a_screen_back_closes() {
        let mut remote = RemoteInput::default();
        let (out, _) = remote.translate(vec![event(South, Down, 0)], RemoteContext::Text);
        assert_eq!(controls(&out), [(South, Down)]);
        let (out, commands) = remote.translate(vec![event(Start, Down, 10)], RemoteContext::Screen);
        assert_eq!(controls(&out), [(East, Down)]);
        assert_eq!(commands, []);
    }

    #[test]
    fn a_short_play_pause_uses_the_item_on_its_release() {
        let mut remote = RemoteInput::default();
        let (out, _) = remote.translate(vec![event(West, Down, 0)], RemoteContext::Game);
        assert_eq!(out, []);
        assert_eq!(remote.tick(ms(300)), []);
        let (out, _) = remote.translate(vec![event(West, Up, 400)], RemoteContext::Game);
        assert_eq!(controls(&out), [(RightTrigger, Down), (RightTrigger, Up)]);
        assert!(!remote.push_mode());
    }

    #[test]
    fn a_held_play_pause_turns_push_mode_on_until_the_hero_stops() {
        let mut remote = RemoteInput::default();
        remote.translate(vec![event(West, Down, 0)], RemoteContext::Game);
        assert_eq!(controls(&remote.tick(ms(500))), [(East, Down)]);
        assert!(remote.push_mode());
        assert!(remote.tick(ms(600)).is_empty(), "only one push down");
        let (out, _) = remote.translate(vec![event(West, Up, 700)], RemoteContext::Game);
        assert!(out.is_empty(), "the release after a hold uses no item");
        let (out, _) = remote.translate(vec![event(DPadRight, Down, 800)], RemoteContext::Game);
        assert_eq!(controls(&out), [(DPadRight, Down)]);
        assert!(
            remote.push_mode(),
            "push mode stays on while the hero walks"
        );
        let (out, _) = remote.translate(vec![event(DPadRight, Up, 1500)], RemoteContext::Game);
        assert_eq!(controls(&out), [(DPadRight, Up), (East, Up)]);
        assert!(!remote.push_mode());
    }

    #[test]
    fn push_mode_ends_when_a_screen_opens_and_waits_for_a_walk_first() {
        let mut remote = RemoteInput::default();
        remote.translate(vec![event(West, Down, 0)], RemoteContext::Game);
        remote.tick(ms(500));
        let (out, _) = remote.translate(vec![event(Start, Down, 900)], RemoteContext::Game);
        assert!(out.is_empty(), "no walk yet: push mode stays on");
        assert!(remote.push_mode());
        let (out, _) = remote.translate(vec![event(South, Down, 950)], RemoteContext::Screen);
        assert_eq!(controls(&out), [(East, Up), (South, Down)]);
        assert!(!remote.push_mode());
    }

    #[test]
    fn no_push_mode_starts_during_a_text() {
        let mut remote = RemoteInput::default();
        remote.translate(vec![event(West, Down, 0)], RemoteContext::Text);
        assert_eq!(remote.tick(ms(900)), []);
        let (out, _) = remote.translate(vec![event(West, Up, 950)], RemoteContext::Text);
        assert_eq!(out, []);
    }
}
