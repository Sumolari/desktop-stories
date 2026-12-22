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
//! - Text: the press continues (gamepad South). The text follows the thumb on the touch
//!   surface, as a drag on a touch screen: each [`SWIPE_STEP`] of a move up shows the next
//!   line (the scroll controls of the right stick, as on a gamepad). Back opens the pause
//!   menu.
//! - A screen: the press is gamepad South (Continue or the focused control), Back is
//!   gamepad East (Close), and a short Play/Pause is gamepad West (the screens give it
//!   their own action). A swipe moves the focus as in tvOS: the first [`LEAVE_STEP`] of the
//!   thumb in one direction, then each [`FOCUS_STEP`], is one press of the D-pad that way
//!   (the focused control holds the focus more than the next one takes it); the place of the thumb
//!   alone (the left stick) does nothing. The D-pad buttons of a gamepad that stands in for
//!   the remote still move the focus.

use std::time::Duration;

use da_input::{Change, Control, ControlEvent, Device, Direction8, GamepadButton, Stick};

/// How long Play/Pause must stay down to turn push mode on (P1: half a second).
pub const PUSH_HOLD: Duration = Duration::from_millis(500);

/// The move of the thumb on the touch surface for one line of a text, in stick units (the
/// whole surface is 2).
pub const SWIPE_STEP: f32 = 0.12;

/// The move of the thumb on the touch surface for the first focus step of a swipe on a
/// screen, in stick units.
pub const LEAVE_STEP: f32 = 0.55;

/// The move of the thumb for each next focus step of the same swipe, in stick units.
pub const FOCUS_STEP: f32 = 0.4;

/// How much longer the focus steps are on controls with more gravity (the journal tabs:
/// the user, 2026-12-22, a swipe changed the section by mistake).
pub const HEAVY: f32 = 1.6;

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

/// The thumb on the touch surface of a remote at one poll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub device: Device,
    /// The left stick axes: up and left are -1; both 0 with no thumb.
    pub at: (f32, f32),
    pub time: Duration,
}

impl Thumb {
    /// No thumb on the surface.
    pub const NONE: Self = Self {
        device: Device::gamepad(0),
        at: (0.0, 0.0),
        time: Duration::ZERO,
    };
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
    /// The place of the thumb at the last step of a swipe on a text or a screen.
    swipe: Option<(f32, f32)>,
    /// The swipe on a screen moved the focus at least once.
    swipe_moved: bool,
    /// The place of the thumb at the last poll.
    thumb: (f32, f32),
    /// The focus is on controls with more gravity ([`HEAVY`]).
    heavy: bool,
}

impl RemoteInput {
    /// Whether push mode is on (the HUD shows it).
    #[must_use]
    pub const fn push_mode(&self) -> bool {
        matches!(self.push, Push::On { .. })
    }

    /// In the game, the part of [`PUSH_HOLD`] that Play/Pause has stayed down at `now`
    /// (0 to 1), and 1 in push mode; None when Play/Pause is up.
    #[must_use]
    pub fn push_hold(&self, now: Duration) -> Option<f32> {
        if self.push_mode() {
            return Some(1.0);
        }
        let since = self.play_pause_since.filter(|_| !self.hold_used)?;
        (self.context == Some(RemoteContext::Game))
            .then(|| (now.saturating_sub(since).as_secs_f32() / PUSH_HOLD.as_secs_f32()).min(1.0))
    }

    /// With `heavy`, the focus is on controls with more gravity: a focus step needs a
    /// longer move of the thumb ([`HEAVY`]).
    pub const fn set_heavy(&mut self, heavy: bool) {
        self.heavy = heavy;
    }

    /// On a screen, the thumb from the place of the last focus step, in focus steps (the
    /// pull of the focus look); 0 with no thumb on the surface.
    #[must_use]
    pub fn pull(&self) -> (f32, f32) {
        match (self.context, self.swipe) {
            (Some(RemoteContext::Screen), Some((x, y))) => (
                (self.thumb.0 - x) / self.focus_step(),
                (self.thumb.1 - y) / self.focus_step(),
            ),
            _ => (0.0, 0.0),
        }
    }

    /// Turns the controls of one poll of the remote into controls for the bindings, and
    /// gives the commands for the UI.
    pub fn translate(
        &mut self,
        events: Vec<ControlEvent>,
        thumb: Thumb,
        context: RemoteContext,
    ) -> (Vec<ControlEvent>, Vec<RemoteCommand>) {
        let mut out = Vec::with_capacity(events.len());
        let mut commands = Vec::new();
        self.swipe(thumb, context, &mut out);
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
                // On a screen, a swipe moves the focus, not the place of the thumb.
                Control::Stick(Stick::Left, _)
                    if context == RemoteContext::Screen && event.change == Change::Down => {}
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

    /// A swipe: on a text the text follows the thumb, on a screen the focus moves.
    fn swipe(&mut self, thumb: Thumb, context: RemoteContext, out: &mut Vec<ControlEvent>) {
        let Thumb {
            device,
            at: (x, y),
            time,
        } = thumb;
        self.thumb = (x, y);
        if context == RemoteContext::Game || (x == 0.0 && y == 0.0) {
            self.swipe = None;
            self.swipe_moved = false;
            return;
        }
        let (mut ax, mut ay) = self.swipe.unwrap_or((x, y));
        let mut tap = |control| {
            for change in [Change::Down, Change::Up] {
                out.push(ControlEvent {
                    device,
                    control,
                    change,
                    time,
                });
            }
        };
        if context == RemoteContext::Text {
            let line = |direction| Control::Stick(Stick::Right, direction);
            while ay - y >= SWIPE_STEP {
                ay -= SWIPE_STEP;
                tap(line(Direction8::Down));
            }
            while y - ay >= SWIPE_STEP {
                ay += SWIPE_STEP;
                tap(line(Direction8::Up));
            }
        } else {
            let pad = |button| Control::Gamepad(button);
            loop {
                let step = self.focus_step();
                let (dx, dy) = (x - ax, y - ay);
                if dy.abs() >= dx.abs() && dy.abs() >= step {
                    self.swipe_moved = true;
                    ay += step.copysign(dy);
                    ax = x;
                    tap(pad(if dy > 0.0 {
                        GamepadButton::DPadDown
                    } else {
                        GamepadButton::DPadUp
                    }));
                } else if dx.abs() >= step {
                    self.swipe_moved = true;
                    ax += step.copysign(dx);
                    ay = y;
                    tap(pad(if dx > 0.0 {
                        GamepadButton::DPadRight
                    } else {
                        GamepadButton::DPadLeft
                    }));
                } else {
                    break;
                }
            }
        }
        self.swipe = Some((ax, ay));
    }

    const fn focus_step(&self) -> f32 {
        let step = if self.swipe_moved {
            FOCUS_STEP
        } else {
            LEAVE_STEP
        };
        if self.heavy { step * HEAVY } else { step }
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
            Thumb::NONE,
            RemoteContext::Game,
        );
        assert_eq!(controls(&out), [(West, Down)]);
        assert_eq!(commands, [RemoteCommand::PauseMenu]);
        let (out, commands) =
            remote.translate(vec![event(Start, Up, 50)], Thumb::NONE, RemoteContext::Game);
        assert!(out.is_empty() && commands.is_empty());
    }

    #[test]
    fn on_a_text_the_press_continues_and_on_a_screen_back_closes() {
        let mut remote = RemoteInput::default();
        let (out, _) = remote.translate(
            vec![event(South, Down, 0)],
            Thumb::NONE,
            RemoteContext::Text,
        );
        assert_eq!(controls(&out), [(South, Down)]);
        let (out, commands) = remote.translate(
            vec![event(Start, Down, 10)],
            Thumb::NONE,
            RemoteContext::Screen,
        );
        assert_eq!(controls(&out), [(East, Down)]);
        assert_eq!(commands, []);
    }

    #[test]
    fn a_short_play_pause_uses_the_item_on_its_release() {
        let mut remote = RemoteInput::default();
        let (out, _) =
            remote.translate(vec![event(West, Down, 0)], Thumb::NONE, RemoteContext::Game);
        assert_eq!(out, []);
        assert_eq!(remote.tick(ms(300)), []);
        let (out, _) =
            remote.translate(vec![event(West, Up, 400)], Thumb::NONE, RemoteContext::Game);
        assert_eq!(controls(&out), [(RightTrigger, Down), (RightTrigger, Up)]);
        assert!(!remote.push_mode());
    }

    /// The HOLD tag of the legend fills with this part (the user, 2026-12-22).
    #[test]
    fn the_hold_of_play_pause_shows_how_long_it_has_stayed_down() {
        let mut remote = RemoteInput::default();
        assert_eq!(remote.push_hold(ms(0)), None);
        remote.translate(vec![event(West, Down, 0)], Thumb::NONE, RemoteContext::Game);
        assert_eq!(remote.push_hold(ms(0)), Some(0.0));
        assert_eq!(remote.push_hold(ms(250)), Some(0.5));
        remote.tick(ms(500));
        assert_eq!(remote.push_hold(ms(900)), Some(1.0), "push mode");
        remote.translate(
            vec![event(West, Up, 1000)],
            Thumb::NONE,
            RemoteContext::Game,
        );
        remote.translate(
            vec![event(West, Down, 2000)],
            Thumb::NONE,
            RemoteContext::Screen,
        );
        assert_eq!(remote.push_hold(ms(2100)), None, "no push mode on a screen");
    }

    #[test]
    fn a_held_play_pause_turns_push_mode_on_until_the_hero_stops() {
        let mut remote = RemoteInput::default();
        remote.translate(vec![event(West, Down, 0)], Thumb::NONE, RemoteContext::Game);
        assert_eq!(controls(&remote.tick(ms(500))), [(East, Down)]);
        assert!(remote.push_mode());
        assert!(remote.tick(ms(600)).is_empty(), "only one push down");
        let (out, _) =
            remote.translate(vec![event(West, Up, 700)], Thumb::NONE, RemoteContext::Game);
        assert!(out.is_empty(), "the release after a hold uses no item");
        let (out, _) = remote.translate(
            vec![event(DPadRight, Down, 800)],
            Thumb::NONE,
            RemoteContext::Game,
        );
        assert_eq!(controls(&out), [(DPadRight, Down)]);
        assert!(
            remote.push_mode(),
            "push mode stays on while the hero walks"
        );
        let (out, _) = remote.translate(
            vec![event(DPadRight, Up, 1500)],
            Thumb::NONE,
            RemoteContext::Game,
        );
        assert_eq!(controls(&out), [(DPadRight, Up), (East, Up)]);
        assert!(!remote.push_mode());
    }

    #[test]
    fn push_mode_ends_when_a_screen_opens_and_waits_for_a_walk_first() {
        let mut remote = RemoteInput::default();
        remote.translate(vec![event(West, Down, 0)], Thumb::NONE, RemoteContext::Game);
        remote.tick(ms(500));
        let (out, _) = remote.translate(
            vec![event(Start, Down, 900)],
            Thumb::NONE,
            RemoteContext::Game,
        );
        assert!(out.is_empty(), "no walk yet: push mode stays on");
        assert!(remote.push_mode());
        let (out, _) = remote.translate(
            vec![event(South, Down, 950)],
            Thumb::NONE,
            RemoteContext::Screen,
        );
        assert_eq!(controls(&out), [(East, Up), (South, Down)]);
        assert!(!remote.push_mode());
    }

    #[test]
    fn on_a_text_the_text_follows_the_thumb() {
        let mut remote = RemoteInput::default();
        let mut swipe = |y: f32, context| {
            let (out, _) = remote.translate(
                Vec::new(),
                Thumb {
                    device: Device::gamepad(0),
                    at: (0.1, y),
                    time: ms(0),
                },
                context,
            );
            out.iter()
                .filter(|event| event.change == Down)
                .map(|event| event.control)
                .collect::<Vec<_>>()
        };
        let next = Control::Stick(Stick::Right, Direction8::Down);
        let back = Control::Stick(Stick::Right, Direction8::Up);
        assert_eq!(
            swipe(0.5, RemoteContext::Text),
            [],
            "a touch starts the swipe"
        );
        assert_eq!(
            swipe(0.5 - 2.5 * SWIPE_STEP, RemoteContext::Text),
            [next, next]
        );
        assert_eq!(swipe(0.5 - 0.5 * SWIPE_STEP, RemoteContext::Text), [back]);
        assert_eq!(
            swipe(-0.9, RemoteContext::Game),
            [],
            "no scroll out of a text"
        );
        assert_eq!(swipe(0.5, RemoteContext::Text), [], "a new swipe");
    }

    /// Controls with more gravity (the journal tabs) need a longer move for a step.
    #[test]
    fn heavy_controls_need_a_longer_swipe() {
        let steps = |heavy: bool, to: f32| {
            let mut remote = RemoteInput::default();
            remote.set_heavy(heavy);
            let mut count = 0;
            for at in [0.9, to] {
                let thumb = Thumb {
                    device: Device::gamepad(0),
                    at: (0.0, at),
                    time: ms(0),
                };
                let (out, _) = remote.translate(Vec::new(), thumb, RemoteContext::Screen);
                count += controls(&out)
                    .into_iter()
                    .filter(|&(_, change)| change == Down)
                    .count();
            }
            count
        };
        let one_step = 0.9 - LEAVE_STEP * 1.1;
        assert_eq!(steps(false, one_step), 1);
        assert_eq!(steps(true, one_step), 0, "the tabs hold the focus");
        assert_eq!(steps(true, 0.9 - LEAVE_STEP * HEAVY * 1.05), 1);
    }

    #[test]
    fn on_a_screen_a_swipe_moves_the_focus_and_the_thumb_alone_does_not() {
        let mut remote = RemoteInput::default();
        let mut swipe = |events: Vec<ControlEvent>, at: (f32, f32)| {
            let thumb = Thumb {
                device: Device::gamepad(0),
                at,
                time: ms(0),
            };
            let (out, _) = remote.translate(events, thumb, RemoteContext::Screen);
            controls(&out)
                .into_iter()
                .filter(|&(_, change)| change == Down)
                .map(|(button, _)| button)
                .collect::<Vec<_>>()
        };
        let held = vec![ControlEvent {
            control: Control::Stick(Stick::Left, Direction8::Down),
            ..event(South, Down, 0)
        }];
        assert_eq!(swipe(held, (0.0, 0.9)), [], "a thumb near an edge");
        let top = 0.9 - LEAVE_STEP - FOCUS_STEP;
        assert_eq!(
            swipe(Vec::new(), (0.0, 0.9 - 0.9 * LEAVE_STEP)),
            [],
            "the focused control holds the focus"
        );
        assert_eq!(
            swipe(Vec::new(), (0.1, top)),
            [GamepadButton::DPadUp, GamepadButton::DPadUp]
        );
        assert_eq!(
            swipe(Vec::new(), (0.1 + FOCUS_STEP, top)),
            [GamepadButton::DPadRight]
        );
    }

    #[test]
    fn no_push_mode_starts_during_a_text() {
        let mut remote = RemoteInput::default();
        remote.translate(vec![event(West, Down, 0)], Thumb::NONE, RemoteContext::Text);
        assert_eq!(remote.tick(ms(900)), []);
        let (out, _) =
            remote.translate(vec![event(West, Up, 950)], Thumb::NONE, RemoteContext::Text);
        assert_eq!(out, []);
    }
}
