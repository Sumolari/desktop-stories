use std::time::Duration;

use da_formats::{GameData, GameKind};

use crate::attack;
use crate::characters;
use crate::command::Command;
use crate::controls::{
    self, Carried, Controls, EndScreen, FOUND_ITEM_BLINK_TICKS, Heading, KEY_REPEAT_DELAY,
    MouseAction, MouseEvent, Point, Pose,
};
use crate::generator;
use crate::input::Buttons;
use crate::inventory::{self, ScrollPart};
use crate::items;
use crate::map_view::{self, MapClick};
use crate::random::{Random, RandomKind};
use crate::rules::Rules;
use crate::script::{
    EntryCheck, Message, NextChange, Pause, ScriptRun, Trigger, ZONE_CHANGE_TICKS_BEFORE_CHECKS,
    ZONE_CHANGE_TICKS_BETWEEN_CHECKS,
};
use crate::talk;
use crate::timer::Timer;
use crate::window;
use crate::world::{CharacterBump, GameEnd, OBJECT_LAYER, Position, Step, World, WorldMap};
use crate::yoda;

/// The interval of the game timer when the player has not set one. The original gets
/// each tick from a Windows timer (see [`crate::timer`]). The player sets its interval
/// with "Opciones → Velocidad del Juego…", and the game keeps it as `GameSpeed` in its INI file, with this default.
pub const DEFAULT_TICK_LENGTH: Duration = Duration::from_millis(140);
/// The shortest timer interval (fastest game) of the speed dialog of the original
/// (`seg4:0x93E0`).
pub const MIN_TICK_LENGTH: Duration = Duration::from_millis(96);
/// The shortest timer interval that the original takes from `GameSpeed` in its INI file
/// (`seg3:0x48C6`), one less than the speed dialog allows.
pub const MIN_PROFILE_TICK_LENGTH: Duration = Duration::from_millis(95);
/// The longest timer interval (slowest game) that the original allows.
pub const MAX_TICK_LENGTH: Duration = Duration::from_millis(185);
/// The score of Indiana Jones counts the difficulty at each sound of this number
/// (`seg3:0xE554`).
const SCORED_SOUND: u16 = 0;
/// The zone kinds of the won screen (zone `YouWin`) and the lost screen (zone `TryAgain`).
const WON_ZONE_KIND: u16 = 13;
const LOST_ZONE_KIND: u16 = 14;
/// The won screen counts its ticks up to this number (`seg4:0x2774`).
const MOST_WON_TICKS: u8 = 51;
/// A click on the won screen goes back to the game only after more ticks than this.
const WON_SCREEN_TICKS: u8 = 50;
/// Zone `Ending15H`: a game won in this zone stays on the won screen (`seg4:0x50F4`).
const NO_RETURN_ZONE: u16 = 338;
/// The frame counter of a zone change (`+0x92`) after its last frame: frame 10 adds 1 to
/// it (`seg4:0x272E`, `seg4:0x2A8C`). The map and the found item blink count with the same
/// word, and opening the map does not clear it.
const TICKS_AFTER_ZONE_CHANGE: u8 = 11;

/// The steps of the slide of the play area after a walk over the edge of the zone.
pub const EDGE_SLIDE_STEPS: u8 = 18;
/// The pixels that the play area moves in one step of the slide.
pub const EDGE_SLIDE_STEP_PIXELS: usize = 16;
/// The wait after each step of the slide, on the clock of the script waits.
const EDGE_SLIDE_STEP_TIME: Duration = Duration::from_millis(50);

/// The slide of the play area after a walk over the edge of the zone into the next world
/// cell (`seg4:0x47B8`). The original first runs the arrival check with the hero hidden
/// (`+0xC38`), and then moves the old picture out and the new zone in, all inside one timer
/// message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeSlide {
    /// The zone that the hero left, and the hero cell in it.
    pub from: u16,
    pub at: Position,
    /// The direction of the zone change, also after a diagonal step: the new zone comes in
    /// from that side.
    pub heading: Heading,
    /// The steps done, 0 to [`EDGE_SLIDE_STEPS`].
    pub step: u8,
}

/// Everything that decides what happens next. Two equal states that get the same
/// buttons always give equal next states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    /// Number of ticks since the start.
    pub tick: u64,
    /// The step of the palette animation: the number of ticks that started without a
    /// text on the screen. The original turns the palette in the timer modes 1 to 4, 8
    /// and 9 (`seg4:0x24BC`), not in mode 5, when a script text shows.
    pub palette_step: u64,
    /// The interval of the game timer (the game speed). Change it with
    /// [`GameState::set_tick_length`].
    tick_length: Duration,
    /// The times of the ticks and of the waits (see [`crate::timer`]).
    pub timer: Timer,
    /// In a zone change with frames, until frame 5: the zone and the hero cell that the
    /// screen shows (see [`GameState::zone_change_frame`]).
    pub leaving: Option<(u16, Position)>,
    /// The frame of a zone change that the last tick drew. Read it with
    /// [`GameState::zone_change_frame`].
    zone_change_frame: Option<u8>,
    /// For the random parts of the game. Kept in the state so that a replay gives the same
    /// results. Any generator can replace it, for example to debug a run.
    pub random: Random,
    pub world: World,
    /// The buttons held after the last command, to find the buttons that the next tick
    /// presses and releases.
    pub previous_input: Buttons,
    /// The script check in progress. The hero cannot move while there is one.
    pub script: Option<ScriptRun>,
    /// Ticks until the script goes on.
    pub wait: u32,
    /// Text on the screen. The game stops until the player presses the action button.
    pub message: Option<Message>,
    /// An item that blinks at a cell. The game stops until the player presses the action
    /// button, and then the hero gets the item.
    pub found_item: Option<(u16, Position)>,
    /// The state of the keys, the mouse and the walk (see [`crate::controls`]).
    pub controls: Controls,
    /// The replay flag of the original (game `+0x10C6`): "Repetir Historia" and "Abrir
    /// Mundo" set it, and the end of the start frames clears it (`seg4:0x2AC2`). While
    /// it is set, the start frames run no entry checks and do not place the characters
    /// (`seg4:0x03E9`, `0x042D`, `0x04BC`, `0x0535`).
    pub replay: bool,
    /// The slide after a walk over the edge of the zone, while it is in progress.
    pub edge_slide: Option<EdgeSlide>,
}

/// What happened during one tick, for tests and traces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Moved {
        to: Position,
    },
    /// The hero tried to walk in `heading`, but an object or the edge of the zone is in
    /// the way.
    Blocked {
        heading: Heading,
    },
    ChangedZone {
        from: u16,
        to: u16,
    },
    /// The hero pushed an object from one cell to the next.
    Pushed {
        from: Position,
        to: Position,
    },
    /// A script showed an item at a cell, for the hero to take.
    ItemShown {
        item: u16,
        at: Position,
    },
    /// The conditions of an action were true, and its instructions started.
    ActionStarted {
        zone: u16,
        action: usize,
    },
    Said {
        text: String,
    },
    Sound {
        sound: u16,
    },
    /// A `WAVE` resource of `DESKADV.EXE`, which the original plays without the sound
    /// list.
    ProgramWave {
        resource: u16,
    },
    ItemAdded {
        item: u16,
    },
    ItemRemoved {
        item: u16,
    },
    /// A script used an instruction that the engine does not have yet.
    NotImplemented {
        opcode: u16,
    },
    /// A script `wait`, or a step of "walk hero", stopped the original program for `time` (whole BIOS
    /// ticks, see [`crate::timer`]): the timer gives no tick then, and the screen shows `state`. The check goes on in the
    /// same tick.
    Wait {
        time: Duration,
        state: Box<GameState>,
    },
    /// The game ended. For a won game, the original then counts it (see
    /// [`Rules::games_won_after`]) and writes the count to `DESKADV.INI`.
    GameEnded {
        end: GameEnd,
    },
}

/// A [`GameState`] as plain data, to save it and load it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameStateParts {
    pub tick: u64,
    pub palette_step: u64,
    pub tick_length: Duration,
    pub timer: Timer,
    pub leaving: Option<(u16, Position)>,
    pub zone_change_frame: Option<u8>,
    pub random: Random,
    pub world: World,
    pub previous_input: Buttons,
    pub script: Option<ScriptRun>,
    pub wait: u32,
    pub message: Option<Message>,
    pub found_item: Option<(u16, Position)>,
    pub controls: Controls,
    pub replay: bool,
    pub edge_slide: Option<EdgeSlide>,
}

/// The result of one command: the command, what happened, and the new state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub command: Command,
    pub events: Vec<Event>,
    pub state: GameState,
}

impl GameState {
    /// The state at tick 0, with the hero in `zone` and the random generator of the
    /// original for `seed`. Returns `None` if the zone does not exist or has no free cell.
    /// The scripts of the zone run at frame 5 of the start, in tick 6.
    #[must_use]
    pub fn new(game: &GameData, zone: u16, seed: u64) -> Option<Self> {
        Self::with_random(game, zone, RandomKind::default().build(seed))
    }

    /// As [`GameState::new`], with `random` as the random generator.
    #[must_use]
    pub fn with_random(game: &GameData, zone: u16, random: Random) -> Option<Self> {
        Some(Self::from_world(World::new(game, zone)?, random))
    }

    /// The state at tick 0 of a generated world: the hero in the center zone at
    /// [`Rules::hero_start`], the zones with the changes of `zones`, and the random
    /// generator as the world generator left it, as in the original. Returns `None` if
    /// the center cell has no zone.
    #[must_use]
    pub fn start_world(
        game: &GameData,
        world: &generator::GeneratedWorld,
        zones: &generator::ZoneMemory,
    ) -> Option<Self> {
        let mut start = World::with_changes(game, world.start_zone()?, zones.changes(game))?;
        let generator::Point { x, y } = Rules::of(game.kind).hero_start;
        start.hero.position = Position { x, y };
        start.map = Some(WorldMap::new(world));
        if let Some(yoda) = &mut start.yoda {
            yoda.silent_items = true;
            yoda.games_won = world.games_won;
        }
        Some(Self::from_world(start, Random::from(world.random)))
    }

    pub(crate) fn from_world(world: World, random: Random) -> Self {
        let mut state = Self {
            tick: 0,
            palette_step: 0,
            tick_length: DEFAULT_TICK_LENGTH,
            timer: Timer::default(),
            leaving: None,
            zone_change_frame: None,
            random,
            world,
            previous_input: Buttons::NONE,
            script: None,
            wait: 0,
            message: None,
            found_item: None,
            controls: Controls {
                repeat_delay: KEY_REPEAT_DELAY,
                ..Controls::default()
            },
            replay: false,
            edge_slide: None,
        };
        state.script = Some(ScriptRun {
            next_change: NextChange::Restarts,
            ..state.door_check()
        });
        state
    }

    /// The state one tick later, when `input` is held during this tick.
    ///
    /// Order in a tick: the buttons that changed since the last command count as pressed
    /// or released, and the system repeats the last key held (see [`crate::controls`]); a
    /// message waits for the action button and a found item for the attack button or a
    /// click; a wait counts down; a script
    /// check in progress goes on. If no check is left, the characters act, and then the
    /// hero attacks, walks (walking mode) or stands (standing mode): a hit step, a bump or
    /// a new zone starts a check. Last, in the standing mode, the cell that the hero stands
    /// on starts a check.
    #[must_use]
    pub fn step(&self, game: &GameData, input: Buttons) -> Outcome {
        let mut state = self.clone();
        let mut events = Vec::new();
        state.tick += 1;
        let tick = state.timer.tick(state.tick_length);
        state.start_yoda_tick(game, &mut events);
        // The play time leaves out the pause and the time while the window is not active
        // or a screen of the new UI is open (the user, 2026-12-26). The original reads the
        // clock, so it counts them.
        if state.controls.inactive || state.controls.paused {
            return Outcome {
                command: Command::Tick(input),
                events,
                state,
            };
        }
        state.world.score.played += tick;
        // The original shows a text of a check in a modal dialog inside the tick, so a
        // text after "win game" or "lose game" closes before the timer ends the game.
        let ending = if state.message.is_none() {
            state.world.ending.take()
        } else {
            None
        };
        // Timer modes 6, 7 and 11 do not turn the palette, and neither does the tick that
        // ends the game.
        if ending.is_none()
            && !state.in_zone_change_frames()
            && state.message.is_none()
            && !state.controls.map_open
            && state.controls.end_screen.is_none()
        {
            state.palette_step += 1;
        }
        state.follow_buttons(game, input, &mut events);
        let text_was_open = state.message.is_some();
        if let Some(end) = ending {
            state.end_game(game, end, &mut events);
        } else if state.controls.map_open {
            state.map_tick(game);
        } else if let Some(screen) = state.controls.end_screen {
            if screen.end == GameEnd::Won {
                state.controls.map_ticks = (state.controls.map_ticks + 1).min(MOST_WON_TICKS);
            }
        } else if state.controls.carried.is_some() {
            // Timer mode 4 only turns the palette and draws the item (`seg4:0x26DA`).
            state.controls.pressed = Buttons::NONE;
        } else {
            state.run_tick(game, &mut events);
        }
        if text_was_open && state.message.is_none() {
            state.mouse_move_after_text();
        }
        if !state.normal_play() {
            state.controls.walking = false;
        }
        state.zone_change_frame = state.drawn_frame(self.zone_change_frame, &events);
        if self.in_zone_change_frames() && !state.in_zone_change_frames() {
            state.controls.map_ticks = TICKS_AFTER_ZONE_CHANGE;
        }
        state.count_item_sounds(&events);
        Outcome {
            command: Command::Tick(input),
            events,
            state,
        }
    }

    fn run_tick(&mut self, game: &GameData, events: &mut Vec<Event>) {
        self.world.swing = self
            .world
            .swing
            .filter(|&swing| !yoda::swing_is_over(swing));
        let pressed = std::mem::take(&mut self.controls.pressed);
        // The original shows a text in a dialog inside the tick that started it. The rest of
        // the check runs when the dialog closes, and in that tick nothing else acts.
        let closed_text = self.message.is_some();
        if closed_text && !self.close_message(game, pressed) {
            return;
        }
        let clicked = std::mem::take(&mut self.controls.take_item);
        if let Some((item, _)) = self.found_item {
            if !pressed.contains(Buttons::ATTACK) && !clicked {
                self.blink_found_item();
                return;
            }
            self.found_item = None;
            items::add(&mut self.world, game, item, events);
            // The item that the current world cell gives finishes the cell (`seg4:0x6090`,
            // `seg4:0x89C4`).
            if let Some(map) = &mut self.world.map
                && map.current_cell().given_item == Some(item)
            {
                map.current_cell_mut().finished = true;
            }
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        // Frame 5 of a zone change: the original changes its current zone (`+0x1A2`).
        self.leaving = None;
        let last_frame = self
            .script
            .as_ref()
            .is_some_and(|script| script.entry == Some(EntryCheck::SecondLook));
        self.run_scripts(game, events);
        if last_frame || closed_text {
            return;
        }
        let mut attacked = false;
        let mut walked = false;
        if self.script.is_none() {
            if self.controls.mouse_walk {
                self.controls.walking = true;
            }
            self.move_characters(game, events);
            attacked = self.world.swing.is_some();
            self.script = if attacked {
                attack::step(&mut self.world, game, events)
                    .map(|trigger| ScriptRun::new(self.world.zone, trigger))
            } else if self.controls.walking {
                walked = true;
                self.walk(game, events)
            } else {
                self.world.hero.pose = Pose::standing(self.world.hero.heading);
                items::hotspot_pass(&mut self.world, game, events);
                None
            };
            self.run_scripts(game, events);
        }
        if self.script.is_none() && !attacked && !walked {
            if let Some(yoda) = &mut self.world.yoda {
                yoda.silent_items = false;
            }
            self.script = Some(ScriptRun::new(
                self.world.zone,
                Trigger {
                    standing: Some(self.world.hero.position),
                    ..Trigger::default()
                },
            ));
            self.run_scripts(game, events);
        }
    }

    /// The state after `command`.
    #[must_use]
    pub fn apply(&self, game: &GameData, command: Command) -> Outcome {
        let mut state = self.clone();
        let events = match command {
            Command::Tick(buttons) => return self.step(game, buttons),
            Command::DropItemOnHero { item } => state.drop_item_on_hero(game, item),
            Command::Press(buttons) => {
                let mut events = Vec::new();
                for key in buttons.each() {
                    state.key_down(game, key, false, &mut events);
                }
                events
            }
            Command::Release(buttons) => {
                for key in buttons.each() {
                    state.key_up(key);
                }
                Vec::new()
            }
            // The system repeats only the last key pressed, and the original does
            // nothing else for a key down without a button.
            Command::OtherKey { down: true } => {
                state.controls.repeat = None;
                Vec::new()
            }
            Command::OtherKey { down: false } => {
                if !state.text_is_modal() {
                    state.any_key_up();
                }
                Vec::new()
            }
            Command::Mouse(event) => state.mouse(game, event),
            Command::Active(active) => {
                if !active {
                    state.controls.carried = None;
                }
                state.controls.inactive = !active;
                Vec::new()
            }
            Command::Pause => {
                if state.controls.paused {
                    state.controls.paused = false;
                } else if state.can_pause() {
                    state.controls.paused = true;
                }
                Vec::new()
            }
            Command::Cheat(cheat) => crate::yoda::use_cheat(&mut state.world, game, cheat),
        };
        state.count_item_sounds(&events);
        Outcome {
            command,
            events,
            state,
        }
    }

    /// Applies each command (or the buttons of one tick) in order, and returns every
    /// outcome.
    #[must_use]
    pub fn run(
        &self,
        game: &GameData,
        commands: impl IntoIterator<Item = impl Into<Command>>,
    ) -> Vec<Outcome> {
        let mut state = self.clone();
        commands
            .into_iter()
            .map(|command| {
                let outcome = state.apply(game, command.into());
                state = outcome.state.clone();
                outcome
            })
            .collect()
    }

    /// The player drops `item` from the inventory on the hero, between two ticks. The
    /// original allows it only in normal play: not during a text, a found item, a script
    /// check, a wait, an attack, or on the end screen. Returns what happened; nothing when
    /// the drop is not allowed or the hero does not have the item.
    pub fn drop_item_on_hero(&mut self, game: &GameData, item: u16) -> Vec<Event> {
        let mut events = Vec::new();
        if self.normal_play() && self.world.inventory.contains(&item) {
            self.drop_on_hero(game, item, &mut events);
        }
        events
    }

    fn drop_on_hero(&mut self, game: &GameData, item: u16, events: &mut Vec<Event>) {
        if game.kind == GameKind::Yoda && yoda::takes_any_cell(item) {
            self.drop_on_any_cell(game, item, Some(self.world.hero.position), events);
        } else {
            self.message = items::drop_on_hero(&mut self.world, game, item, events);
        }
    }

    /// Not during a text, a found item, a script check, a wait, an attack, the map, or on
    /// the end screen. Only normal play has the standing and walking modes.
    fn normal_play(&self) -> bool {
        !self.controls.map_open
            && self.message.is_none()
            && self.found_item.is_none()
            && self.script.is_none()
            && self.wait == 0
            && self.world.swing.is_none_or(yoda::swing_is_over)
            && self.controls.end_screen.is_none()
            && self.controls.carried.is_none()
    }

    fn count_item_sounds(&mut self, events: &[Event]) {
        if self.world.yoda.is_some() {
            return;
        }
        let difficulty = self.world.difficulty();
        for event in events {
            if *event
                == (Event::Sound {
                    sound: SCORED_SOUND,
                })
            {
                self.world.score.add_item_sound(difficulty);
            }
        }
    }

    /// The end of the game, at the start of the tick after "win game" or "lose game"
    /// (`seg4:0x20A8`). The hero is hidden, and the zone of the won or lost screen becomes
    /// the current zone: after a won game with the frames of a door (`seg4:0x0000`), then
    /// the score; after a lost game at once. The original then shows the screen in timer
    /// mode 7, so the check in progress does not go on.
    fn end_game(&mut self, game: &GameData, end: GameEnd, events: &mut Vec<Event>) {
        let mut screen = EndScreen {
            end,
            score: None,
            zone: self.world.zone,
            hero: self.world.hero.position,
        };
        self.world.ended = Some(end);
        self.world.hero.visible = false;
        self.controls.mouse_walk = false;
        self.script = None;
        self.message = None;
        self.wait = 0;
        self.found_item = None;
        events.push(Event::GameEnded { end });
        let kind = match end {
            GameEnd::Won => WON_ZONE_KIND,
            GameEnd::Lost => LOST_ZONE_KIND,
        };
        let zone = game.zones.iter().position(|zone| zone.kind == kind);
        let from = self.world.zone;
        let end_zone = zone
            .and_then(|zone| u16::try_from(zone).ok())
            .filter(|&zone| self.world.enter(game, zone, Some(Position { x: 0, y: 0 })));
        if let Some(to) = end_zone {
            events.push(Event::ChangedZone { from, to });
        }
        events.push(Event::Sound {
            sound: Rules::of(game.kind).end_sound(end),
        });
        if end == GameEnd::Won {
            let weight = self.world.map.as_ref().map_or(0, |map| map.score_weight);
            if let Some(yoda) = &mut self.world.yoda {
                yoda.games_won = yoda.games_won.wrapping_add(1);
            }
            if end_zone.is_some() {
                self.run_won_screen_checks(game, events);
            }
            if self.world.yoda.is_some() {
                screen.score = Some(yoda::score(&self.world, &mut self.random));
            } else {
                screen.score = Some(self.world.score.score(weight));
            }
        }
        self.controls.map_ticks = 0;
        self.controls.end_screen = Some(screen);
    }

    /// The checks of the zone change to the won screen, which are all in the tick that ends
    /// the game (`seg4:0x21E6`; Yoda Stories: 0x406AF3). A script of that zone flies an X-wing
    /// over it in Yoda Stories; the zone of Indiana Jones has no scripts.
    fn run_won_screen_checks(&mut self, game: &GameData, events: &mut Vec<Event>) {
        for mut check in [
            self.entry_check(),
            self.look_check(EntryCheck::FirstLook),
            self.look_check(EntryCheck::SecondLook),
        ] {
            while let Pause::Wait(time) =
                check.resume(game, &mut self.world, &mut self.random, events)
            {
                self.show_during(time, events);
            }
        }
    }

    /// The state as it is now stays on the screen for `time`.
    fn show_during(&mut self, time: Duration, events: &mut Vec<Event>) {
        let time = self.timer.wait(time);
        self.world.score.played += time;
        let mut shown = self.clone();
        shown.zone_change_frame = None;
        events.push(Event::Wait {
            time,
            state: Box::new(shown),
        });
    }

    /// A press of the left button on the end screen (`seg4:0x50BE`). On the won screen,
    /// after [`WON_SCREEN_TICKS`] ticks, the hero goes back to the cell where the game was
    /// won, and the game goes on in the standing mode. The original sets the zone without
    /// the zone change mode, so no check runs.
    fn end_screen_click(&mut self, game: &GameData, screen: EndScreen) -> Vec<Event> {
        let mut events = Vec::new();
        if screen.end != GameEnd::Won
            || self.controls.map_ticks <= WON_SCREEN_TICKS
            || screen.zone == NO_RETURN_ZONE
        {
            return events;
        }
        let from = self.world.zone;
        if self.world.enter(game, screen.zone, Some(screen.hero)) {
            events.push(Event::ChangedZone {
                from,
                to: screen.zone,
            });
        }
        self.world.hero.visible = true;
        self.controls.end_screen = None;
        events
    }

    /// The key messages for the buttons of a tick: the released buttons, then the pressed
    /// ones; else the repeat of the last key pressed, if it is still held.
    fn follow_buttons(&mut self, game: &GameData, input: Buttons, events: &mut Vec<Event>) {
        let released = self.previous_input.without(input);
        let pressed = input.without(self.previous_input);
        for key in released.each() {
            self.key_up(key);
        }
        for key in pressed.each() {
            self.key_down(game, key, false, events);
        }
        if pressed.is_empty()
            && let Some(key) = self.controls.repeat.filter(|&key| input.contains(key))
        {
            self.controls.repeat_held += self.tick_length;
            if self.controls.repeat_held >= self.controls.repeat_delay {
                self.key_down(game, key, true, events);
            }
        }
    }

    /// `WM_KEYDOWN` of one button (`seg4:0x877C`). While a text is open, only the dialog
    /// gets it (see [`Self::text_is_modal`]).
    fn key_down(&mut self, game: &GameData, key: Buttons, repeat: bool, events: &mut Vec<Event>) {
        self.previous_input = self.previous_input.with(key);
        if self.text_is_modal() {
            if !repeat && [Buttons::ACTION, Buttons::CANCEL].contains(&key) {
                self.controls.pressed = self.controls.pressed.with(key);
            }
            if !repeat {
                self.controls.repeat_held = Duration::ZERO;
            }
            self.controls.repeat = Some(key);
            return;
        }
        if !repeat {
            self.controls.pressed = self.controls.pressed.with(key);
            self.controls.repeat_held = Duration::ZERO;
        }
        self.controls.repeat = Some(key);
        if let Some(heading) = key.walk_heading() {
            self.controls.key = Some(heading);
            self.controls.keyboard = true;
            if self.normal_play() {
                self.controls.walking = true;
            }
        } else if key == Buttons::ATTACK && self.normal_play() && !self.controls.walking {
            attack::start(&mut self.world);
        } else if key == Buttons::MAP {
            self.map_key(game, repeat, events);
        }
    }

    /// The M key (`seg4:0x8A54`), also when the system repeats it: closes the map, or
    /// opens it in the standing mode when the first item is the locator. Yoda Stories waits
    /// for the release of the key (0x40EC38).
    fn map_key(&mut self, game: &GameData, repeat: bool, events: &mut Vec<Event>) {
        if repeat && game.kind == GameKind::Yoda {
            return;
        }
        let sounds = Rules::of(game.kind).sounds;
        if self.controls.map_open && self.message.is_none() {
            self.controls.map_open = false;
            self.controls.map_teleport = false;
            events.extend(sounds.map_closes.map(|sound| Event::Sound { sound }));
        } else if self.normal_play()
            && !self.controls.walking
            && map_view::has_map(game, &self.world)
        {
            self.controls.map_open = true;
            events.extend(sounds.map_opens.map(|sound| Event::Sound { sound }));
        }
    }

    /// A step onto a teleporter with the locator as the first item (`seg4:0x8154`) plays
    /// `SCHWING.WAV` and opens the map for a teleport. The walk ends. The original then
    /// waits in a loop of 2000 calls while a sound plays; the engine does not wait.
    fn open_teleport_map(&mut self, game: &GameData, events: &mut Vec<Event>) {
        if !map_view::has_map(game, &self.world) {
            return;
        }
        events.push(Event::Sound {
            sound: Rules::of(game.kind).sounds.teleporter,
        });
        let controls = &mut self.controls;
        controls.map_open = true;
        controls.map_teleport = true;
        controls.walking = false;
        controls.mouse_walk = false;
    }

    /// The action button closes the text with OK, and the cancel button with cancel; returns
    /// whether the text closed. OK gives the item of the text ([`Message::gives`]). The
    /// text dialog of the game (`seg4:0x9F05`) then
    /// ends the mouse walk (`+0x3A`), the keyboard mode (`+0x42`) and the kept walk key
    /// (`+0x46`, `+0x40`); it also clears Shift (`+0x94`), which the engine reads from the
    /// buttons. The script interpreter clears none of them (`seg3:0x32DB`).
    /// Windows sends a mouse move to the window under the cursor when a dialog closes. So
    /// the game gets the cursor and the state of the left button again, and a release while
    /// the text was open ends the mouse walk. QEMU: one call of `seg4:0x699C` after Enter
    /// closed a text with the cursor in the play area, and no call in 15 s with no input.
    fn mouse_move_after_text(&mut self) {
        if let Some(cursor) = self.controls.cursor {
            self.mouse_move(cursor, self.controls.left_button);
        }
    }

    fn close_message(&mut self, game: &GameData, pressed: Buttons) -> bool {
        let ok = pressed.contains(Buttons::ACTION);
        if !ok && !pressed.contains(Buttons::CANCEL) {
            return false;
        }
        let Some(message) = self.message.take() else {
            return false;
        };
        self.hide_hint();
        if message.game_dialog {
            self.controls.mouse_walk = false;
            self.controls.keyboard = false;
            self.controls.key = None;
        }
        // In Yoda Stories, all the ways to close the text are the same (0x408990).
        if let Some(found) = message.gives.filter(|_| ok || game.kind == GameKind::Yoda) {
            if let Some(map) = &mut self.world.map {
                let cell = map.current_cell_mut();
                cell.solved = true;
                cell.finished = true;
            }
            // A check that has no action left shows the item, as after an item drop.
            let actions = game.actions.get(&self.world.zone).map_or(0, Vec::len);
            self.script = Some(ScriptRun {
                action: actions,
                found_item: Some(found),
                ..ScriptRun::new(self.world.zone, Trigger::default())
            });
        }
        true
    }

    /// A tick of the map (`seg4:0x278E`): only the blink of the current cell changes. A
    /// text of the map stops the blink until the action button closes it.
    fn map_tick(&mut self, game: &GameData) {
        let pressed = std::mem::take(&mut self.controls.pressed);
        if self.message.is_some() && !self.close_message(game, pressed) {
            return;
        }
        let controls = &mut self.controls;
        controls.map_ticks = controls.map_ticks.saturating_add(1);
        if controls.map_ticks >= map_view::BLINK_TICKS {
            controls.map_blink = !controls.map_blink;
            controls.map_ticks = 0;
        }
    }

    /// A press of the left button on the map (see [`map_view::click`]). A text shows in a
    /// bubble over the map (`seg4:0x9E6A`), and the map waits for it.
    ///
    /// A teleport (`seg4:0x53CE`) puts the hero on the teleporter and goes on in the
    /// standing mode: the original sets the zone without the zone change mode, so no
    /// entry check runs, and the door stack stays as it is.
    fn map_click(&mut self, game: &GameData, at: Point) -> Vec<Event> {
        let mut events = Vec::new();
        let teleport = std::mem::take(&mut self.controls.map_teleport);
        self.controls.mouse_walk = false;
        match map_view::click(game, &self.world, at, teleport) {
            MapClick::Close => {
                self.controls.map_open = false;
                let sound = Rules::of(game.kind).sounds.map_closes;
                events.extend(sound.map(|sound| Event::Sound { sound }));
            }
            MapClick::Teleport {
                zone,
                position,
                cell,
            } => {
                self.controls.map_open = false;
                let from = self.world.zone;
                if self.world.enter(game, zone, Some(position)) {
                    if game.kind == GameKind::Yoda {
                        events.push(Event::Sound {
                            sound: Rules::of(game.kind).sounds.item_used,
                        });
                    }
                    events.push(Event::ChangedZone { from, to: zone });
                    if let Some(map) = &mut self.world.map {
                        map.current = cell;
                    }
                }
            }
            MapClick::Text { text, anchor } => {
                self.message = Some(Message {
                    anchor,
                    text,
                    game_dialog: true,
                    gives: None,
                });
            }
            MapClick::Nothing => {}
        }
        events
    }

    /// `WM_KEYUP` of one button (`seg4:0x8D78`): any key ends the walk.
    fn key_up(&mut self, key: Buttons) {
        self.previous_input = self.previous_input.without(key);
        if self.controls.repeat == Some(key) {
            self.controls.repeat = None;
        }
        if !self.text_is_modal() {
            self.any_key_up();
        }
    }

    /// A text is open. Its dialog is modal (`DoModal`, `seg1:0x4606`): the main window is
    /// disabled and gets no key and no mouse messages; the dialog gets them. Windows
    /// repeats only the last key that went down, and when it is still held after the text
    /// closes, the main window gets its repeats.
    fn text_is_modal(&self) -> bool {
        self.message.is_some()
    }

    /// `WM_KEYUP` of any key, also of a key that gives no button.
    fn any_key_up(&mut self) {
        let controls = &mut self.controls;
        controls.keyboard = false;
        controls.key = None;
        if controls.walking {
            controls.walking = false;
            controls.mouse_walk = false;
        }
    }

    /// A mouse message, after the cursor question that Windows asks before it.
    fn mouse(&mut self, game: &GameData, MouseEvent { action, at }: MouseEvent) -> Vec<Event> {
        if self.text_is_modal() || self.controls.paused {
            // The main window does not get the message (QEMU: `+0x3A` stays 1 after a release
            // during a text). The engine keeps the cursor and the left button for the move
            // after the text, which reads them (`MK_LBUTTON`, `seg4:0x6A18`).
            match action {
                MouseAction::LeftDown => self.controls.left_button = true,
                MouseAction::LeftUp => self.controls.left_button = false,
                MouseAction::RightDown => {}
                MouseAction::Move => self.controls.cursor = Some(at),
            }
            return Vec::new();
        }
        let in_window = window::from_play_area(at);
        if self.scroll_bar_mouse(action, in_window) {
            return Vec::new();
        }
        self.keep_or_put_back(in_window);
        self.set_cursor();
        match action {
            MouseAction::Move => self.mouse_move(at, self.controls.left_button),
            MouseAction::LeftDown => {
                self.controls.left_button = true;
                self.controls.inventory_press = false;
                self.controls.item_click = self.found_item_at(at);
                if let Some(screen) = self.controls.end_screen {
                    return self.end_screen_click(game, screen);
                }
                if self.controls.map_open {
                    if self.message.is_none() {
                        return self.map_click(game, at);
                    }
                    return Vec::new();
                }
                if !self.normal_play() {
                    return Vec::new();
                }
                if self.controls.walking {
                    self.controls.walking = false;
                } else if window::INVENTORY.contains(in_window) {
                    self.controls.inventory_press = true;
                } else if controls::near_play_area(at) {
                    let controls = &mut self.controls;
                    controls.mouse_walk = true;
                    controls.step_counter = controls.step_counter.wrapping_add(1);
                    controls.walking = true;
                }
            }
            MouseAction::LeftUp => {
                let standing = self.normal_play() && !self.controls.walking;
                let on_item = self.found_item_at(at);
                let controls = &mut self.controls;
                controls.take_item |= std::mem::take(&mut controls.item_click) && on_item;
                controls.left_button = false;
                controls.mouse_walk = false;
                controls.walking = false;
                if let Some(carried) = controls.carried.take() {
                    return self.drop_carried(game, carried.item, at, in_window);
                }
                let pressed = std::mem::take(&mut self.controls.inventory_press);
                if standing && pressed && window::INVENTORY.contains(in_window) {
                    let mut events = Vec::new();
                    self.inventory_click(game, in_window, &mut events);
                    return events;
                }
            }
            MouseAction::RightDown => {
                if game.kind == GameKind::Yoda && self.controls.map_open {
                    self.controls.map_open = false;
                    self.controls.map_teleport = false;
                } else if self.normal_play() && !self.controls.walking {
                    attack::start(&mut self.world);
                }
            }
        }
        Vec::new()
    }

    /// The scroll bar is a control of its own, so it gets the mouse messages on it, and
    /// all of them while it holds the thumb. It works in every mode, but not during a text,
    /// which disables the window. Returns true when the scroll bar took the message.
    fn scroll_bar_mouse(&mut self, action: MouseAction, at: Point) -> bool {
        let count = self.world.inventory.len();
        let scroll = self.controls.inventory_scroll;
        if let Some(grab) = self.controls.scroll_thumb {
            let position = inventory::thumb_position(at.y - grab, count);
            self.controls.inventory_scroll =
                inventory::scrolled(scroll, count, ScrollPart::Thumb, position);
            if action == MouseAction::LeftUp {
                self.controls.scroll_thumb = None;
            }
            return true;
        }
        if self.message.is_some() || !window::SCROLL_BAR.contains(at) {
            return false;
        }
        match action {
            MouseAction::LeftDown => match inventory::part_at(at, scroll, count) {
                Some(ScrollPart::Thumb) => {
                    self.controls.scroll_thumb = Some(at.y - inventory::thumb(scroll, count).top);
                }
                Some(part) => {
                    self.controls.inventory_scroll = inventory::scrolled(scroll, count, part, 0);
                }
                None => {}
            },
            // A button up after a press out of the scroll bar goes to the window.
            MouseAction::LeftUp => return !self.controls.left_button,
            MouseAction::Move | MouseAction::RightDown => {}
        }
        true
    }

    /// The cursor question with an item carried (`seg4:0x6668`): the item goes back to the
    /// inventory when the cursor leaves the window (unless the left button holds the
    /// walk), and when the last cursor position is above y 14 or right of x 472 above
    /// y 240, both in window pixels.
    fn keep_or_put_back(&mut self, in_window: Point) {
        if self.controls.carried.is_none() {
            return;
        }
        let out_of_window = !window::CLIENT.contains(in_window) && !self.controls.mouse_walk;
        let last = self.controls.cursor.map(window::from_play_area);
        let in_put_back_area = last.is_some_and(|at| at.y < 14 || (at.x > 472 && at.y < 240));
        if out_of_window || in_put_back_area {
            self.controls.carried = None;
        }
    }

    /// A button up on the inventory after a press there, in the standing mode
    /// (`seg4:0x5A2F`): the locator opens the world map, and another item goes to the
    /// cursor.
    fn inventory_click(&mut self, game: &GameData, at: Point, events: &mut Vec<Event>) {
        let Some((index, &item)) = inventory::index_at(at, self.controls.inventory_scroll)
            .and_then(|index| Some((index, self.world.inventory.get(index)?)))
        else {
            return;
        };
        if items::is_locator(game, item) {
            let controls = &mut self.controls;
            controls.map_teleport = false;
            controls.map_open = true;
            controls.mouse_walk = false;
            let sound = Rules::of(game.kind).sounds.map_opens;
            events.extend(sound.map(|sound| Event::Sound { sound }));
        } else {
            self.controls.carried = Some(Carried {
                item,
                index: u16::try_from(index).unwrap_or(u16::MAX),
            });
            events.extend(yoda::carry_sound(game, item, &mut self.random));
        }
    }

    /// A button up with an item carried (`seg4:0x5C60`): the item leaves the cursor, and
    /// the place under it decides what happens. Out of the weapon box and the health
    /// meter, the zone cell under the point gets the item (see [`items::DropPlace`]); the
    /// original divides negative pixels toward 0, so the pixels just left of or above the
    /// zone count as cell 0.
    fn drop_carried(
        &mut self,
        game: &GameData,
        item: u16,
        at: Point,
        in_window: Point,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let on_panel = window::WEAPON_BOX.contains(in_window) || window::HEALTH.contains(in_window);
        let origin = controls::view_origin(self.zone_width(), self.world.hero.position);
        let cell = |pixel: i32| usize::try_from(pixel / controls::CELL).ok();
        let target = cell(at.x + origin.x)
            .zip(cell(at.y + origin.y))
            .map(|(x, y)| Position { x, y });
        if game.kind == GameKind::Yoda && yoda::takes_any_cell(item) {
            let target = target.filter(|_| !on_panel && controls::in_play_area(at));
            self.drop_on_any_cell(game, item, target, &mut events);
            return events;
        }
        if window::WEAPON_BOX.contains(in_window) {
            items::drop_on_weapon_box(&mut self.world, game, item, &mut events);
            return events;
        }
        if window::HEALTH.contains(in_window)
            && items::drop_on_health(&mut self.world, game, item, &mut events)
        {
            return events;
        }
        let no_go = Event::Sound {
            sound: Rules::of(game.kind).sounds.no_go,
        };
        match items::DropPlace::of(self.world.hero.position, target) {
            items::DropPlace::Hero => self.drop_on_hero(game, item, &mut events),
            items::DropPlace::Near(_)
                if game.kind == GameKind::Yoda && item == yoda::weapon::FORCE =>
            {
                events.push(no_go);
            }
            items::DropPlace::Near(target) => {
                let drop = items::drop_near(&mut self.world, game, item, target, &mut events);
                self.message = drop.message;
                self.script = Some(ScriptRun {
                    found_item: drop.found,
                    drop_sound: Some(drop.sound),
                    ..ScriptRun::new(
                        self.world.zone,
                        Trigger {
                            used_item: Some((target, item)),
                            ..Trigger::default()
                        },
                    )
                });
                // The original runs the check at once, after the text.
                if self.message.is_none() {
                    self.run_scripts(game, &mut events);
                }
            }
            items::DropPlace::Far => events.push(no_go),
        }
        events
    }

    /// The cursor at `at` is on the cell of a found item (`seg4:0x58DA`, `seg4:0x5FC2`).
    fn found_item_at(&self, at: Point) -> bool {
        let origin = controls::view_origin(self.zone_width(), self.world.hero.position);
        let cell = |pixel: i32| usize::try_from(pixel / controls::CELL).ok();
        self.found_item.is_some_and(|(_, item)| {
            cell(at.x + origin.x) == Some(item.x) && cell(at.y + origin.y) == Some(item.y)
        })
    }

    /// `WM_MOUSEMOVE` (`seg4:0x699C`) with the cursor at `at`, and the left button down
    /// when `left`.
    fn mouse_move(&mut self, at: Point, left: bool) {
        let origin = controls::view_origin(self.zone_width(), self.world.hero.position);
        self.mouse_move_in_view(at, left, origin);
    }

    /// The two mouse moves that Windows sends during a new game when the cursor is over
    /// the main window, with the cursor at `at`. The view origin (`+0x1076`) is still
    /// 0 0, so the direction comes from the hero cell at that view (checked in QEMU,
    /// `parity/hdwatch2.gdb`).
    pub fn new_game_mouse_moves(&mut self, at: Point) {
        self.mouse_move_in_view(at, false, Point::default());
    }

    fn mouse_move_in_view(&mut self, at: Point, left: bool, origin: Point) {
        let hero = self.world.hero.position;
        let controls = &mut self.controls;
        controls.cursor = Some(at);
        controls.key = None;
        if controls.keyboard {
            controls.walking = false;
        }
        controls.keyboard = false;
        if !controls::in_play_area(at) && !controls.mouse_walk {
            return;
        }
        controls.mouse_walk = left;
        self.world.hero.heading = controls::mouse_heading_in_view(origin, hero, at);
    }

    /// `WM_SETCURSOR` (`seg4:0x6668`): out of the keyboard mode, the hero shows the frame
    /// of its direction.
    fn set_cursor(&mut self) {
        let Some(cursor) = self.controls.cursor else {
            return;
        };
        let near = controls::near_play_area(cursor);
        if !self.normal_play() || self.controls.keyboard || !(near || self.controls.mouse_walk) {
            return;
        }
        let step = if self.controls.walking {
            self.controls.step_counter
        } else {
            0
        };
        self.world.hero.pose = Pose {
            heading: self.world.hero.heading,
            step,
        };
    }

    fn zone_width(&self) -> usize {
        self.world.current_zone().width
    }

    #[must_use]
    pub fn to_parts(&self) -> GameStateParts {
        let Self {
            tick,
            palette_step,
            tick_length,
            timer,
            leaving,
            zone_change_frame,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
            controls,
            replay,
            edge_slide,
        } = self.clone();
        GameStateParts {
            tick,
            palette_step,
            tick_length,
            timer,
            leaving,
            zone_change_frame,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
            controls,
            replay,
            edge_slide,
        }
    }

    /// The state of `parts`, with the tick length limited as
    /// [`GameState::set_tick_length`] does.
    #[must_use]
    pub fn from_parts(parts: GameStateParts) -> Self {
        let GameStateParts {
            tick,
            palette_step,
            tick_length,
            timer,
            leaving,
            zone_change_frame,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
            controls,
            replay,
            edge_slide,
        } = parts;
        let mut state = Self {
            tick,
            palette_step,
            tick_length,
            timer,
            leaving,
            zone_change_frame,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
            controls,
            replay,
            edge_slide,
        };
        state.set_tick_length(tick_length);
        state
    }

    /// The interval of the game timer.
    #[must_use]
    pub fn tick_length(&self) -> Duration {
        self.tick_length
    }

    /// Sets the interval of the game timer, limited to the widest range of the original
    /// game ([`MIN_PROFILE_TICK_LENGTH`] to [`MAX_TICK_LENGTH`]).
    pub fn set_tick_length(&mut self, length: Duration) {
        self.tick_length = length.clamp(MIN_PROFILE_TICK_LENGTH, MAX_TICK_LENGTH);
    }

    /// A tick of the walking mode (`seg4:0x24E0`): counts the step, takes a kept walk key
    /// as the direction, and walks one cell (`seg4:0x733E`). Returns the script check that
    /// the step starts: a bump into an object, or the entry into another zone.
    fn walk(&mut self, game: &GameData, events: &mut Vec<Event>) -> Option<ScriptRun> {
        let controls = &mut self.controls;
        controls.step_counter = controls.step_counter.wrapping_add(1);
        if controls.step_counter > 3 {
            controls.step_counter = 0;
        }
        if let Some(heading) = controls.key.take() {
            self.world.hero.heading = heading;
            controls.mouse_walk = false;
        }
        let heading = self.world.hero.heading;
        if heading == Heading::NONE {
            self.world.hero.pose = Pose::standing(heading);
            return None;
        }
        let pushing = self.previous_input.contains(Buttons::PUSH) && !heading.is_diagonal();
        let script = self.step_hero(game, heading, pushing, events);
        self.follow_cursor();
        script
    }

    /// The step of one cell in `heading` (`seg4:0x733E`). Returns the script check that the
    /// step starts: a bump into an object, or the entry into another zone.
    fn step_hero(
        &mut self,
        game: &GameData,
        heading: Heading,
        pushing: bool,
        events: &mut Vec<Event>,
    ) -> Option<ScriptRun> {
        items::hotspot_pass(&mut self.world, game, events);
        let from = self.world.zone;
        let start = self.world.hero.position;
        let ahead = heading
            .from(self.world.hero.position)
            .filter(|&cell| self.world.zone_state().tile(cell, OBJECT_LAYER).is_some());
        let step = self
            .world
            .walk(game, heading, self.controls.step_counter, pushing);
        match step {
            Step::Moved => {
                let to = self.world.hero.position;
                events.push(Event::Moved { to });
                None
            }
            Step::Pulled(pull) => {
                let to = self.world.hero.position;
                events.push(Event::Moved { to });
                events.push(Event::Pushed {
                    from: pull.from,
                    to: pull.to,
                });
                events.push(push_sound(game));
                None
            }
            Step::Teleporter => {
                let to = self.world.hero.position;
                events.push(Event::Moved { to });
                self.open_teleport_map(game, events);
                None
            }
            Step::FoundItem { item, at } => {
                if at == self.world.hero.position {
                    events.push(Event::Moved { to: at });
                }
                self.show_found_item(item, at, events);
                None
            }
            Step::Blocked => {
                events.push(Event::Blocked { heading });
                ahead.map(|cell| ScriptRun {
                    push: heading.cardinal().filter(|_| pushing),
                    ..ScriptRun::new(
                        from,
                        Trigger {
                            bumped: Some(cell),
                            ..Trigger::default()
                        },
                    )
                })
            }
            Step::ChangedZone => {
                self.leaving = heading.from(start).map(|door| (from, door));
                events.push(Event::ChangedZone {
                    from,
                    to: self.world.zone,
                });
                self.world.find_current_cell();
                Some(self.door_check())
            }
            Step::CrossedEdge { side } => {
                events.push(Event::ChangedZone {
                    from,
                    to: self.world.zone,
                });
                self.edge_slide = Some(EdgeSlide {
                    from,
                    at: start,
                    heading: side,
                    step: 0,
                });
                // The slide into the new zone ends in the standing mode (`seg4:0x4C48`).
                self.controls.walking = false;
                Some(ScriptRun {
                    entry: Some(EntryCheck::Edge),
                    ..self.entry_check()
                })
            }
            Step::NoGo => {
                events.push(Event::Blocked { heading });
                events.push(Event::Sound {
                    sound: Rules::of(game.kind).sounds.no_go,
                });
                None
            }
        }
    }

    /// After each walk step out of the keyboard mode, the cursor sets the direction again
    /// from the new hero cell (`seg4:0x86DB`).
    fn follow_cursor(&mut self) {
        if !self.controls.keyboard
            && let Some(cursor) = self.controls.cursor
        {
            self.mouse_move(cursor, true);
        }
        self.set_cursor();
    }

    /// After a bump check that did not stop the walk, push, take an item or move the hero
    /// (`seg4:0x767D`), the hero tries the cells to the side of the bumped cell with the move
    /// check of the characters (`seg3:0x2710`), and steps diagonally into the first empty
    /// one. The hero keeps its direction and its frame. When the check emptied the bumped
    /// cell, the hero goes onto it, and a hotspot there takes no effect (`seg4:0x85EC`).
    fn step_aside(&mut self, game: &GameData, bumped: Position, events: &mut Vec<Event>) {
        let from = characters::cell(self.world.hero.position);
        let ahead = characters::cell(bumped);
        let step = (ahead.0 - from.0, ahead.1 - from.1);
        match characters::check_move(&self.world, from, step, self.move_side()) {
            characters::MoveCheck::Stop => {}
            characters::MoveCheck::Free => {
                self.world.hero.position = bumped;
                self.world.hero.pose = Pose {
                    heading: self.world.hero.heading,
                    step: self.controls.step_counter,
                };
                events.push(Event::Moved { to: bumped });
                self.follow_cursor();
            }
            characters::MoveCheck::Turn((dx, dy)) => {
                let turned = Heading::new(
                    i8::try_from(step.0 + dx).unwrap_or(0),
                    i8::try_from(step.1 + dy).unwrap_or(0),
                );
                self.script = self.step_hero(game, turned, false, events);
                self.world.hero.pose.heading = self.world.hero.heading;
                self.follow_cursor();
            }
        }
    }

    /// The first side that the move check tries: the parity of `GetTickCount()`. The real
    /// count starts when Windows starts, so the engine uses ticks × interval as that clock
    /// (the checks in QEMU set the count to an even value).
    fn move_side(&self) -> i32 {
        let clock = u128::from(self.tick) * self.tick_length.as_millis();
        if clock.is_multiple_of(2) { 1 } else { -1 }
    }

    /// The characters of the zone act before the hero, as in the timer tick of the
    /// original in normal play.
    fn move_characters(&mut self, game: &GameData, events: &mut Vec<Event>) {
        let side = self.move_side();
        characters::tick(&mut self.world, game, &mut self.random, side, events);
    }

    /// Whether "Pausa" can pause the game: its menu item is on (`seg4:0x931C`): not in the
    /// modes 1, 4 to 7 and 9. The engine also keeps it off in the frames of a game start
    /// (mode 11), where the original has it on.
    fn can_pause(&self) -> bool {
        self.world_commands_allowed() && self.controls.end_screen.is_none()
    }

    /// Whether the menu items "Nuevo Mundo", "Abrir Mundo" and "Repetir Historia" are on
    /// (`seg5:0x0C8A`, `seg5:0x0CF4`, `seg5:0x0D5E`): not in the modes 1, 4, 5, 6, 9 and
    /// 11, and not in mode 7 with the map (`+0x4C` = 4 or 1). A key of an item that is
    /// off does nothing.
    #[must_use]
    pub fn world_commands_allowed(&self) -> bool {
        self.controls.carried.is_none()
            && self.message.is_none()
            && !self.in_zone_change_frames()
            && !self.controls.map_open
            && self.found_item.is_none()
    }

    /// The tick draws a frame of a zone change (timer modes 6 and 11): the check of frame 5
    /// or of frame 10 is still to run.
    fn in_zone_change_frames(&self) -> bool {
        self.script.as_ref().is_some_and(|script| {
            matches!(
                script.entry,
                Some(EntryCheck::Arrival | EntryCheck::SecondLook)
            )
        })
    }

    /// Whether the frames of a zone change or of a game start (timer modes 6 and 11) still
    /// run: their last check, at frame 10, is still to come.
    #[must_use]
    pub fn in_zone_change(&self) -> bool {
        self.in_zone_change_frames()
    }

    /// The frame (0 to 10) of a zone change that the last tick drew (`seg4:0x0000`).
    /// Frames 0 to 4 put black on ring 0 to 4 of the play area, from the edge in, over
    /// the last picture of the old zone; frame 5 changes the zone; frames 6 to 9 show the
    /// new zone from ring 4 to ring 1, and frame 10 draws nothing more. The next tick
    /// draws the whole view. `None` also in the tick of the step, which draws the old zone
    /// with the hero on the door cell, and after a script wait, which draws the whole view
    /// (`seg3:0x3372`). The original runs entry scripts only at frame 5 and frame 10, so
    /// a wait comes only there.
    #[must_use]
    pub fn zone_change_frame(&self) -> Option<u8> {
        self.zone_change_frame
    }

    /// Whether the play area shows the start-up image: at the start of a game, until
    /// frame 4 covers it, as the original does (mode 11, `seg4:0x291A`).
    #[must_use]
    pub fn shows_start_up_image(&self) -> bool {
        let before_frame_0 = self.script.as_ref().is_some_and(|script| {
            script.entry == Some(EntryCheck::Arrival)
                && self.wait >= ZONE_CHANGE_TICKS_BEFORE_CHECKS
        });
        self.leaving.is_none()
            && match self.zone_change_frame {
                Some(frame) => frame <= 4,
                None => before_frame_0,
            }
    }

    fn drawn_frame(&self, last: Option<u8>, events: &[Event]) -> Option<u8> {
        if events
            .iter()
            .any(|event| matches!(event, Event::Wait { .. }))
        {
            return None;
        }
        match self.frame_of_checks() {
            None if last == Some(9) => Some(10),
            // Frames 6 to 9 only copy the square of their rings to the screen, so the
            // whole view of a wait at frame 5 stays.
            Some(6..=9) if last.is_none() => None,
            frame => frame,
        }
    }

    /// The frame of a zone change from the entry check in progress and its wait.
    fn frame_of_checks(&self) -> Option<u8> {
        let wait = u8::try_from(self.wait).unwrap_or(u8::MAX);
        match self.script.as_ref()?.entry? {
            EntryCheck::Arrival => 4_u8.checked_sub(wait),
            EntryCheck::FirstLook => Some(5),
            EntryCheck::SecondLook => 9_u8.checked_sub(wait.min(4)),
            EntryCheck::Edge => None,
        }
    }

    /// The zone change of the "change zone" action: the original sets the target zone (game
    /// `+0x90`) and timer mode 6. The hero keeps its cell, and the frames and the entry
    /// checks follow. Returns false (and nothing changes) if the hero cannot enter `zone`.
    pub fn change_zone(&mut self, game: &GameData, zone: u16, events: &mut Vec<Event>) -> bool {
        self.change_zone_at(true, game, zone, events)
    }

    fn change_zone_at(
        &mut self,
        frame_0: bool,
        game: &GameData,
        zone: u16,
        events: &mut Vec<Event>,
    ) -> bool {
        let from = self.world.zone;
        let at = self.world.hero.position;
        if game.kind == GameKind::Yoda {
            self.world.draw_items_before_set_up(game, zone);
        }
        let entered = if frame_0 {
            self.world.enter_with_counter(game, zone, at)
        } else {
            self.world.enter(game, zone, Some(at))
        };
        if !entered {
            return false;
        }
        self.leaving = Some((from, at));
        events.push(Event::ChangedZone {
            from,
            to: self.world.zone,
        });
        self.world.find_current_cell();
        self.script = Some(ScriptRun {
            next_change: NextChange::RestartsAfterLook,
            ..self.door_check()
        });
        if !frame_0 {
            self.wait -= 1;
        }
        true
    }

    /// The first look or the zone change that follows a check of Yoda Stories, if there is
    /// one. A zone change sets its own timer mode again after its checks (0x402AF0,
    /// 0x40A530). So the item that a check shows is lost, and also the zone change that the
    /// check of an edge asks for. The first look runs also when the arrival asks for another
    /// zone.
    fn next_check_of_yoda(
        &mut self,
        game: &GameData,
        script: &ScriptRun,
        events: &mut Vec<Event>,
    ) -> bool {
        match (script.entry, script.next_zone) {
            (Some(EntryCheck::Arrival), next_zone) => {
                self.script = Some(ScriptRun {
                    next_zone,
                    next_change: match script.next_change {
                        NextChange::RestartsAfterLook if next_zone.is_some() => NextChange::GoesOn,
                        next_change => next_change,
                    },
                    ..self.look_check(EntryCheck::FirstLook)
                });
            }
            (Some(EntryCheck::Edge), _) | (_, None) => return false,
            (entry, Some(zone)) => {
                if entry == Some(EntryCheck::FirstLook) {
                    self.place_characters(game);
                    if self.on_current_cell() {
                        self.mark_visited();
                    }
                }
                self.change_zone_after(game, script, zone, events);
            }
        }
        true
    }

    /// The zone change that a check of Yoda Stories asks for. Only a check at frame 5 of
    /// another "change zone" (0x4073CE) or of the start of a game (0x403220) sets the frame
    /// counter back to 0. After the other checks of a zone change, the counter goes on, and
    /// the change starts at frame 1. So it takes one tick less, and frame 0 does not copy the
    /// counter of the zone.
    fn change_zone_after(
        &mut self,
        game: &GameData,
        script: &ScriptRun,
        zone: u16,
        events: &mut Vec<Event>,
    ) {
        let from_frame_0 = script.entry.is_none()
            || (script.entry == Some(EntryCheck::FirstLook)
                && script.next_change != NextChange::GoesOn);
        self.change_zone_at(from_frame_0, game, zone, events);
    }

    /// The entry check of a zone change with frames (a door, a tunnel, "change zone" or
    /// the start of a game): it runs at frame 5, after the ticks of frames 0 to 4.
    fn door_check(&mut self) -> ScriptRun {
        self.wait = ZONE_CHANGE_TICKS_BEFORE_CHECKS;
        self.entry_check()
    }

    /// The first check for the hero coming into the current zone. The first one in a zone
    /// is the set-up.
    fn entry_check(&mut self) -> ScriptRun {
        let zone = self.world.zone_state_mut();
        let set_up = !zone.set_up;
        zone.set_up = true;
        ScriptRun {
            entry: Some(EntryCheck::Arrival),
            ..ScriptRun::new(
                self.world.zone,
                Trigger {
                    set_up,
                    entered: true,
                    ..Trigger::default()
                },
            )
        }
    }

    /// The steps of the edge slide, each one a wait of the original program.
    fn slide(&mut self, events: &mut Vec<Event>) {
        let Some(mut slide) = self.edge_slide else {
            return;
        };
        for step in 1..=EDGE_SLIDE_STEPS {
            slide.step = step;
            self.edge_slide = Some(slide);
            let time = self.timer.wait(EDGE_SLIDE_STEP_TIME);
            self.world.score.played += time;
            events.push(Event::Wait {
                time,
                state: Box::new(self.clone()),
            });
        }
        self.edge_slide = None;
    }

    /// After the checks of a zone entry, the original marks the current world cell as
    /// visited (`seg4:0x04EF` after a door, `seg4:0x4C0B` after an edge).
    /// The current zone is the one of the current world cell, not a room or the start zone.
    fn on_current_cell(&self) -> bool {
        self.world
            .map
            .as_ref()
            .is_some_and(|map| map.current_cell().zone == Some(self.world.zone))
    }

    fn mark_visited(&mut self) {
        if let Some(map) = &mut self.world.map {
            map.current_cell_mut().visited = true;
        }
    }

    /// A check of the current zone after the zone change.
    fn look_check(&self, entry: EntryCheck) -> ScriptRun {
        ScriptRun {
            entry: Some(entry),
            ..ScriptRun::new(
                self.world.zone,
                Trigger {
                    after_zone_change: true,
                    ..Trigger::default()
                },
            )
        }
    }

    /// Goes on with the script check until it pauses or is done. When it is done, a zone
    /// change or a push that the check asked for happens, and a zone change starts the
    /// entry check of the new zone.
    fn run_scripts(&mut self, game: &GameData, events: &mut Vec<Event>) {
        while self.wait == 0
            && self.found_item.is_none()
            && self.message.is_none()
            && let Some(mut script) = self.script.take()
        {
            let pause = if self.replay && script.entry.is_some() {
                Pause::Done
            } else {
                script.resume(game, &mut self.world, &mut self.random, events)
            };
            match pause {
                Pause::Done => self.finish(game, &script, events),
                Pause::Wait(time) => {
                    self.script = Some(script);
                    self.show_during(time, events);
                }
                Pause::Say(message) => {
                    self.message = Some(message);
                    self.script = Some(script);
                    return;
                }
            }
        }
    }
}

impl GameState {
    /// Only a bump can change the zone in Indiana Jones (`seg4:0x74BA`). The original does
    /// not look for a "change zone" after its other checks: the hero then only moves to the
    /// cell of the command in his zone.
    fn finish(&mut self, game: &GameData, script: &ScriptRun, events: &mut Vec<Event>) {
        if script.entry == Some(EntryCheck::SecondLook) {
            self.replay = false;
        }
        // The same instructions stop the walk (`seg4:0x74F8`): mode 2 becomes mode 3.
        if script.trigger.bumped.is_some() && script.prevents_push {
            self.controls.walking = false;
        }
        let yoda = game.kind == GameKind::Yoda;
        if let Some((item, at)) = script
            .found_item
            .filter(|_| !yoda || script.entry.is_none())
        {
            self.show_found_item(item, at, events);
        }
        if yoda && self.next_check_of_yoda(game, script, events) {
        } else if let Some(zone) = script
            .next_zone
            .filter(|_| !yoda && script.trigger.bumped.is_some())
        {
            self.change_zone(game, zone, events);
        } else if self.pass_tunnel(game, script, events) {
        } else if script.entry == Some(EntryCheck::Arrival) {
            self.script = Some(self.look_check(EntryCheck::FirstLook));
        } else if script.entry == Some(EntryCheck::FirstLook) {
            if !self.replay {
                self.place_characters(game);
            }
            self.mark_visited();
            self.wait = ZONE_CHANGE_TICKS_BETWEEN_CHECKS;
            self.script = Some(self.look_check(EntryCheck::SecondLook));
        } else if script.entry == Some(EntryCheck::Edge) {
            // Only at the first visit (`seg4:0x488F`), unlike after a door.
            if script.trigger.set_up {
                self.place_characters(game);
            }
            self.mark_visited();
            self.slide(events);
        } else if let Some(bump) = script
            .trigger
            .bumped
            .filter(|_| !script.prevents_push)
            .and_then(|cell| self.world.character_bump(game, cell))
        {
            match bump {
                CharacterBump::Enemy { damage } => {
                    if damage.is_some() || game.kind == GameKind::Indy {
                        events.push(Event::Sound {
                            sound: Rules::of(game.kind).sounds.hurt,
                        });
                    }
                    if let Some(damage) = damage {
                        self.world
                            .change_health(-i16::try_from(damage).unwrap_or(i16::MAX), events);
                    }
                }
                CharacterBump::Other => self.talk(game, script.trigger.bumped, events),
            }
        } else if let Some(direction) = script.push.filter(|_| !script.prevents_push)
            && let Some(push) = self.world.push(game, direction)
        {
            events.push(Event::Pushed {
                from: push.from,
                to: push.to,
            });
            events.push(push_sound(game));
            items::hotspot_pass(&mut self.world, game, events);
            if push.hero_follows {
                self.world.hero.position = push.from;
                self.world.hero.pose = Pose {
                    heading: self.world.hero.heading,
                    step: self.controls.step_counter,
                };
                events.push(Event::Moved { to: push.from });
            }
        } else if let Some(cell) = script.trigger.bumped
            && script.push.is_none()
            && !script.prevents_push
            && let Some(item) = self.world.find_item(game, cell)
        {
            self.show_found_item(item, cell, events);
        } else if let Some(cell) = script.trigger.bumped
            && script.push.is_none()
            && !script.prevents_push
            && !script.moved_hero
        {
            self.step_aside(game, cell, events);
        }
        if let Some(sound) = script.drop_sound.filter(|_| !script.played_sound) {
            events.push(Event::Sound { sound });
        }
    }

    /// After the standing check (`seg4:0x26CD`), after the check of a drop next to the hero
    /// (`seg4:0x4733`), and after a bump check without "take item at" (`seg4:0x74D9`), the
    /// hero goes through a tunnel on its cell. Like a door, this starts the entry checks of
    /// the new zone, and the walk and the bump end. The door mode also replaces the found
    /// item mode of a standing check (`+0x4A` 9 becomes 6), so that item is lost.
    fn pass_tunnel(
        &mut self,
        game: &GameData,
        script: &ScriptRun,
        events: &mut Vec<Event>,
    ) -> bool {
        let after_check = script.trigger.standing.is_some()
            || script.drop_sound.is_some()
            || (script.trigger.bumped.is_some() && script.found_item.is_none());
        let from = self.world.zone;
        let at = self.world.hero.position;
        if !after_check || !self.world.pass_tunnel(game) {
            return false;
        }
        self.leaving = Some((from, at));
        events.push(Event::ChangedZone {
            from,
            to: self.world.zone,
        });
        self.found_item = None;
        self.controls.walking = false;
        self.world.find_current_cell();
        self.script = Some(self.door_check());
        true
    }

    fn place_characters(&mut self, game: &GameData) {
        self.world.zone_state_mut().place_characters(game);
        yoda::characters::reset_frames(&mut self.world, game);
    }

    /// The talk of the character at `cell` (see [`talk`]).
    fn talk(&mut self, game: &GameData, cell: Option<Position>, events: &mut Vec<Event>) {
        if let Some(message) = cell.and_then(|cell| talk::talk(&self.world, game, cell)) {
            events.push(Event::Said {
                text: message.text.clone(),
            });
            self.message = Some(message);
        }
    }

    /// The item blinks at `at`, and the game stops until the attack button takes it. Each
    /// way into timer mode 9 clears the blink counter and the blink flag first
    /// (`seg4:0x3B67`, `0x443D`, `0x45E8`, `0x72F6`, `0x7642`, `0x7EC5`), so the item shows
    /// for 4 ticks before its first blink.
    fn show_found_item(&mut self, item: u16, at: Position, events: &mut Vec<Event>) {
        events.push(Event::ItemShown { item, at });
        if self.world.yoda.is_some() {
            self.world.swing = None;
        }
        self.found_item = Some((item, at));
        self.controls.found_item_shown = true;
        self.controls.map_ticks = 0;
        self.controls.map_blink = false;
    }

    /// A tick while the found item waits (timer mode 9, `seg4:0x2888`).
    fn blink_found_item(&mut self) {
        let controls = &mut self.controls;
        controls.map_ticks = controls.map_ticks.saturating_add(1);
        if controls.map_ticks >= FOUND_ITEM_BLINK_TICKS {
            controls.map_ticks = 0;
            controls.map_blink = !controls.map_blink;
            controls.found_item_shown = controls.map_blink;
        }
    }
}

fn push_sound(game: &GameData) -> Event {
    Event::Sound {
        sound: Rules::of(game.kind).sounds.push,
    }
}

/// The start state after the entry checks of the start zone, when the hero can move.
#[cfg(test)]
pub(crate) fn ready(game: &GameData, zone: u16, seed: u64) -> GameState {
    let mut state = GameState::new(game, zone, seed)
        .unwrap()
        .step(game, Buttons::NONE)
        .state;
    while state.script.is_some() || state.wait > 0 {
        state = state.step(game, Buttons::NONE).state;
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cheat;
    use crate::test_game::game;
    use da_formats::zone_extras::hotspot_kind;
    use std::collections::BTreeMap;

    const INDY: crate::Sounds = Rules::of(GameKind::Indy).sounds;
    /// As the original door in QEMU (`parity/door2.gdb`): the step tick draws the old zone
    /// with the hero on the door cell, frames 0 to 4 cover it, frame 5 changes the zone.
    #[test]
    fn a_door_shows_the_old_zone_until_frame_5() {
        let game = game();
        let start = ready(&game, 0, 0);
        let door = Heading::UP.from(start.world.hero.position).unwrap();
        let input = std::iter::once(Buttons::UP).chain(std::iter::repeat_n(Buttons::NONE, 12));
        let ticks = start.run(&game, input);
        assert_eq!(ticks[0].state.world.zone, 1);
        let leaving: Vec<Option<(u16, Position)>> =
            ticks.iter().map(|tick| tick.state.leaving).collect();
        assert_eq!(
            leaving[..6],
            [Some((0, door)); 6],
            "the step and frames 0 to 4"
        );
        assert!(leaving[6..].iter().all(Option::is_none), "from frame 5");
        let frames: Vec<Option<u8>> = ticks
            .iter()
            .map(|tick| tick.state.zone_change_frame())
            .collect();
        let expected: Vec<Option<u8>> = std::iter::once(None)
            .chain((0..=10).map(Some))
            .chain(std::iter::once(None))
            .collect();
        assert_eq!(frames, expected);
        let scene = crate::Scene::new(&game, &ticks[0].state);
        assert_eq!((scene.zone, scene.hero), (0, door));
    }

    /// Zone 0, not a tunnel zone, has the hotspot kind 4 above the hero, into zone 1, which
    /// has its kind 3 hotspot at (1, 1). With `on_map`, zone 1 is on the world map.
    fn tunnel(on_map: bool) -> (GameData, GameState) {
        let mut game = game();
        let start = ready(&game, 0, 0);
        let above = Heading::UP.from(start.world.hero.position).unwrap();
        let hotspot = |kind, at: Position, argument| da_formats::zone_extras::Hotspot {
            kind,
            x: u16::try_from(at.x).unwrap(),
            y: u16::try_from(at.y).unwrap(),
            enabled: 1,
            argument,
        };
        game.hotspots = BTreeMap::from([
            (0, vec![hotspot(hotspot_kind::TUNNEL_EXIT, above, Some(1))]),
            (
                1,
                vec![hotspot(
                    hotspot_kind::TUNNEL_ENTRANCE,
                    Position { x: 1, y: 1 },
                    Some(0),
                )],
            ),
        ]);
        let mut start = ready(&game, 0, 0);
        let mut map = WorldMap {
            seed: 0,
            cells: [generator::Cell::default(); generator::CELLS],
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: Vec::new(),
            score_weight: 0,
            yoda: None,
        };
        map.cells[0].zone = on_map.then_some(1);
        start.world.map = Some(map);
        (game, start)
    }

    /// As the original tunnel of zone 17 in QEMU (`parity/tun17d.gdb`, with the world map
    /// test `seg5:0x8C0` made true): the step and the pass are in one tick, which draws
    /// the old zone with the hero on the tunnel cell, then frames 0 to 10 come one in each
    /// tick, and the hero comes out on the kind 3 hotspot.
    #[test]
    fn a_tunnel_changes_the_zone_with_the_frames_of_a_door() {
        let (game, start) = tunnel(true);
        let cell = Heading::UP.from(start.world.hero.position).unwrap();
        let input = std::iter::once(Buttons::UP).chain(std::iter::repeat_n(Buttons::NONE, 12));
        let ticks = start.run(&game, input);
        assert_eq!(ticks[0].state.world.zone, 1);
        assert_eq!(ticks[0].state.leaving, Some((0, cell)));
        let frames: Vec<Option<u8>> = ticks
            .iter()
            .map(|tick| tick.state.zone_change_frame())
            .collect();
        let expected: Vec<Option<u8>> = std::iter::once(None)
            .chain((0..=10).map(Some))
            .chain(std::iter::once(None))
            .collect();
        assert_eq!(frames, expected);
        assert_eq!(ticks[12].state.world.hero.position, Position { x: 1, y: 1 });
    }

    #[test]
    fn the_arrival_solves_the_far_end_of_a_tunnel() {
        for (kind, solved) in [(7, true), (6, false)] {
            let (game, mut start) = tunnel(true);
            start.world.map.as_mut().unwrap().cells[0].kind = Some(kind);
            let arrived = start.step(&game, Buttons::UP).state;
            assert_eq!(arrived.world.map.unwrap().cells[0].solved, solved);
        }
    }

    /// As the original tunnel of zone 17 in QEMU (`parity/tun17c.gdb`): zone 13 was not on
    /// the world map, so `seg4:0x2BF0` ran each tick with the hero on the cell and did
    /// nothing.
    #[test]
    fn a_tunnel_into_a_zone_that_is_not_on_the_world_map_does_nothing() {
        let (game, start) = tunnel(false);
        let ticks = start.run(
            &game,
            std::iter::once(Buttons::UP).chain([Buttons::NONE; 3]),
        );
        assert!(ticks.iter().all(|tick| tick.state.world.zone == 0));
        assert!(ticks.iter().all(|tick| tick.state.leaving.is_none()));
    }

    #[test]
    fn start_runs_the_frames_of_a_zone_change_before_the_hero_walks() {
        let game = game();
        let ticks = GameState::new(&game, 0, 0)
            .unwrap()
            .run(&game, std::iter::repeat_n(Buttons::LEFT, 14));
        let moved: Vec<u64> = ticks
            .iter()
            .filter(|tick| !tick.events.is_empty())
            .map(|tick| tick.state.tick)
            .collect();
        // Frame 0 is tick 1, frame 10 is tick 11, and the hero walks from tick 12, as in
        // the original.
        let frame_10_tick =
            1 + u64::from(ZONE_CHANGE_TICKS_BEFORE_CHECKS + 1 + ZONE_CHANGE_TICKS_BETWEEN_CHECKS);
        assert_eq!(frame_10_tick, 11);
        assert_eq!(moved.first(), Some(&(frame_10_tick + 1)));
    }

    #[test]
    fn step_does_not_change_the_current_state() {
        let game = game();
        let start = ready(&game, 0, 1);
        let before = start.clone();
        let tick = start.step(&game, Buttons::LEFT);
        assert_eq!(start, before);
        assert_eq!(tick.state.tick, start.tick + 1);
        assert_eq!(
            tick.events,
            [Event::Moved {
                to: Position { x: 0, y: 1 }
            }]
        );
    }

    #[test]
    fn the_hero_steps_in_each_tick() {
        let game = game();
        let start = ready(&game, 0, 0);
        let ticks = start.run(&game, [Buttons::LEFT, Buttons::DOWN]);
        let cells: Vec<Position> = ticks
            .iter()
            .map(|tick| tick.state.world.hero.position)
            .collect();
        assert_eq!(cells, [Position { x: 0, y: 1 }, Position { x: 0, y: 2 }]);
    }

    #[test]
    fn tick_length_stays_in_the_range_of_the_original() {
        let mut state = GameState::new(&game(), 0, 0).unwrap();
        assert_eq!(state.tick_length(), DEFAULT_TICK_LENGTH);
        state.set_tick_length(Duration::from_millis(10));
        assert_eq!(state.tick_length(), MIN_PROFILE_TICK_LENGTH);
        state.set_tick_length(Duration::from_secs(1));
        assert_eq!(state.tick_length(), MAX_TICK_LENGTH);
    }

    #[test]
    fn the_last_walk_key_pressed_counts() {
        let game = game();
        let start = ready(&game, 0, 0);
        let both = Buttons::UP.with(Buttons::LEFT);
        let left = [Event::Moved {
            to: Position { x: 0, y: 1 },
        }];
        assert_eq!(
            start.step(&game, both).events,
            left,
            "keys new in the same tick count in the order of their names"
        );
        let ticks = start.run(
            &game,
            [
                Command::Press(Buttons::LEFT),
                Command::Press(Buttons::UP),
                Command::Tick(both),
            ],
        );
        assert_eq!(ticks[2].events, [Event::ChangedZone { from: 0, to: 1 }]);
    }

    #[test]
    fn an_inactive_window_pauses_the_game_and_puts_back_a_carried_item() {
        let game = game();
        let mut start = ready(&game, 0, 0);
        start.controls.carried = Some(Carried { item: 1, index: 0 });
        let ticks = start.run(
            &game,
            [
                Command::Active(false),
                Command::Tick(Buttons::LEFT),
                Command::Tick(Buttons::LEFT),
                Command::Active(true),
                Command::Tick(Buttons::LEFT),
            ],
        );
        assert_eq!(ticks[0].state.controls.carried, None);
        assert!(ticks[1].events.is_empty() && ticks[2].events.is_empty());
        assert_eq!(
            ticks[2].state.world.hero.position,
            start.world.hero.position
        );
        assert_eq!(ticks[2].state.tick, start.tick + 2);
        assert_eq!(
            ticks[4].events,
            [Event::Moved {
                to: Position { x: 0, y: 1 }
            }]
        );
    }

    /// The play time grows with the ticks of the game, not while the game is paused or
    /// not active (a screen of the new UI is open).
    #[test]
    fn the_play_time_stops_while_the_game_is_paused_or_not_active() {
        let game = game();
        let start = ready(&game, 0, 0);
        let ticks = start.run(
            &game,
            [
                Command::Tick(Buttons::NONE),
                Command::Pause,
                Command::Tick(Buttons::NONE),
                Command::Pause,
                Command::Active(false),
                Command::Tick(Buttons::NONE),
                Command::Active(true),
                Command::Tick(Buttons::NONE),
            ],
        );
        let played: Vec<_> = ticks
            .iter()
            .map(|tick| tick.state.world.score.played)
            .collect();
        assert!(played[0] > start.world.score.played, "a tick counts");
        assert_eq!(played[2], played[0], "no time while paused");
        assert_eq!(played[5], played[0], "no time while not active");
        assert!(played[7] > played[0], "the time goes on after");
    }

    #[test]
    fn pausa_pauses_the_game_until_the_next_pausa_but_not_with_a_carried_item() {
        let game = game();
        let start = ready(&game, 0, 0);
        let ticks = start.run(
            &game,
            [
                Command::Pause,
                Command::Tick(Buttons::LEFT),
                Command::Mouse(MouseEvent {
                    action: MouseAction::RightDown,
                    at: Point { x: 10, y: 10 },
                }),
                Command::Pause,
                Command::Tick(Buttons::LEFT),
            ],
        );
        assert!(ticks[0].state.controls.paused);
        assert!(ticks[1].events.is_empty() && ticks[2].events.is_empty());
        assert_eq!(
            ticks[2].state.world.hero.position,
            start.world.hero.position
        );
        assert!(!ticks[3].state.controls.paused);
        assert_eq!(
            ticks[4].events,
            [Event::Moved {
                to: Position { x: 0, y: 1 }
            }]
        );
        let mut carrying = start.clone();
        carrying.controls.carried = Some(Carried { item: 1, index: 0 });
        let paused = carrying.apply(&game, Command::Pause);
        assert!(!paused.state.controls.paused);
    }

    #[test]
    fn the_release_of_any_key_stops_the_walk_and_a_short_press_does_not_walk() {
        let game = game();
        let start = ready(&game, 0, 0);
        let hero = start.world.hero.position;
        let walked = |commands: &[Command]| {
            let ticks = start.run(&game, commands.iter().copied());
            ticks.last().unwrap().state.world.hero.position != hero
        };
        let left = Command::Press(Buttons::LEFT);
        let tick = Command::Tick(Buttons::LEFT);
        assert!(walked(&[left, tick]));
        assert!(!walked(&[
            left,
            Command::Release(Buttons::LEFT),
            Command::Tick(Buttons::NONE)
        ]));
        let release_push = Command::Release(Buttons::PUSH);
        assert!(!walked(&[
            left,
            Command::Press(Buttons::PUSH),
            release_push,
            tick
        ]));
    }

    #[test]
    fn in_a_large_zone_a_click_is_a_point_of_the_view() {
        let mut game = game();
        game.zones[0].width = 18;
        game.zones[0].height = 18;
        game.zones[0].cells = vec![[Some(crate::test_game::FLOOR), None, None]; 18 * 18];
        let mut state = ready(&game, 0, 0);
        state.world.hero.position = Position { x: 10, y: 10 };
        state.found_item = Some((crate::test_game::ITEM, Position { x: 10, y: 11 }));
        // The view origin is (192, 192), so the item cell is at (128, 160) in the view.
        let click = |action| {
            Command::Mouse(MouseEvent {
                action,
                at: Point { x: 133, y: 165 },
            })
        };
        let ticks = state.run(
            &game,
            [click(MouseAction::LeftDown), click(MouseAction::LeftUp)],
        );
        assert!(ticks[1].state.controls.take_item);
    }
    #[test]
    fn a_held_left_button_walks_towards_the_cursor_and_the_hero_turns_to_it() {
        let game = game();
        let start = ready(&game, 0, 0);
        assert_eq!(start.world.hero.position, Position { x: 1, y: 1 });
        let mouse = |action, x, y| {
            Command::Mouse(MouseEvent {
                action,
                at: Point { x, y },
            })
        };
        let ticks = start.run(
            &game,
            [
                mouse(MouseAction::Move, 16, 47),
                mouse(MouseAction::Move, 16, 48),
                mouse(MouseAction::LeftDown, 16, 48),
                Command::Tick(Buttons::NONE),
            ],
        );
        let turned = &ticks[1].state.world.hero;
        assert_eq!(turned.heading, Heading::LEFT);
        assert_eq!(
            turned.pose,
            Pose::standing(Heading::LEFT),
            "the second move turns it"
        );
        let walked = &ticks[3];
        assert_eq!(
            walked.events,
            [Event::Moved {
                to: Position { x: 0, y: 1 }
            }]
        );
        let after = &walked.state;
        assert_eq!(
            after.world.hero.pose.heading,
            Heading::NONE,
            "on the cursor cell"
        );
        let released = after.apply(&game, mouse(MouseAction::LeftUp, 16, 48)).state;
        assert!(!released.controls.walking && !released.controls.mouse_walk);
    }

    #[test]
    fn the_hero_faces_a_pushable_object_only_in_its_heading() {
        let game = game();
        let mut start = ready(&game, 0, 0);
        let ahead = Position { x: 0, y: 2 };
        start.world.hero.position = Position { x: 0, y: 1 };
        start.world.hero.heading = Heading::new(0, 1);
        let zone = start.world.zone_state_mut();
        zone.set_tile(ahead, OBJECT_LAYER, Some(crate::test_game::WALL));
        assert!(!start.world.faces_pushable(&game), "a wall does not move");
        let zone = start.world.zone_state_mut();
        zone.set_tile(ahead, OBJECT_LAYER, Some(crate::test_game::ROCK));
        assert!(start.world.faces_pushable(&game));
        start.world.hero.heading = Heading::new(0, -1);
        assert!(!start.world.faces_pushable(&game), "the hero looks away");
    }

    #[test]
    fn shift_pulls_an_object_behind_the_hero() {
        let mut game = game();
        game.tiles[usize::from(crate::test_game::ROCK)].flags |= da_formats::tile::flags::PUSHABLE;
        let mut start = ready(&game, 0, 0);
        let rock = Position { x: 0, y: 2 };
        start.world.hero.position = Position { x: 0, y: 1 };
        start
            .world
            .zone_state_mut()
            .set_tile(rock, OBJECT_LAYER, Some(crate::test_game::ROCK));
        let ticks = start.run(
            &game,
            [
                Command::Press(Buttons::PUSH),
                Command::Tick(Buttons::PUSH.with(Buttons::UP)),
            ],
        );
        let pulled = Position { x: 0, y: 1 };
        assert_eq!(
            ticks[1].events,
            [
                Event::Moved {
                    to: Position { x: 0, y: 0 }
                },
                Event::Pushed {
                    from: rock,
                    to: pulled
                },
                Event::Sound { sound: INDY.push },
            ]
        );
        let zone = ticks[1].state.world.zone_state();
        assert_eq!(
            zone.tile(pulled, OBJECT_LAYER),
            Some(crate::test_game::ROCK)
        );
        assert_eq!(zone.tile(rock, OBJECT_LAYER), None);
    }

    #[test]
    fn bumping_into_an_item_on_an_item_hotspot_shows_it_until_the_attack_button() {
        let game = game();
        let mut start = ready(&game, 0, 0);
        let left = Position { x: 0, y: 1 };
        let zone = start.world.zone_state_mut();
        zone.set_tile(left, OBJECT_LAYER, Some(crate::test_game::ITEM));
        zone.hotspots.push(da_formats::zone_extras::Hotspot {
            kind: 6,
            x: 0,
            y: 1,
            enabled: 1,
            argument: Some(crate::test_game::ITEM),
        });
        start.controls.map_ticks = 1;
        start.controls.map_blink = true;
        let bump = start.step(&game, Buttons::LEFT);
        assert_eq!(
            bump.events,
            [
                Event::Blocked {
                    heading: Heading::LEFT
                },
                Event::ItemShown {
                    item: crate::test_game::ITEM,
                    at: left
                }
            ]
        );
        assert_eq!(bump.state.world.zone_state().tile(left, OBJECT_LAYER), None);
        let shown = bump
            .state
            .run(&game, [Command::Tick(Buttons::NONE); 8])
            .iter()
            .map(|tick| tick.state.controls.found_item_shown)
            .collect::<Vec<_>>();
        assert_eq!(
            shown,
            [true, true, true, false, false, true, true, false],
            "the item shows for 4 ticks, then blinks every 2 ticks"
        );
        let enter = bump.state.step(&game, Buttons::ACTION);
        assert_eq!(
            enter.state.world.inventory,
            [],
            "the action button does not take it"
        );
        let taken = bump.state.step(&game, Buttons::ATTACK);
        assert_eq!(taken.state.world.inventory, [crate::test_game::ITEM]);
        assert_eq!(taken.state.world.swing, None, "and does not attack");
        let mouse = |action, x| {
            Command::Mouse(MouseEvent {
                action,
                at: Point { x, y: 40 },
            })
        };
        let off_item = [
            mouse(MouseAction::LeftDown, 10),
            mouse(MouseAction::LeftUp, 40),
            Command::Tick(Buttons::NONE),
        ];
        let ticks = bump.state.run(&game, off_item);
        assert_eq!(
            ticks[2].state.world.inventory,
            [],
            "the release is not on the item"
        );
        let click = [
            mouse(MouseAction::LeftDown, 10),
            mouse(MouseAction::LeftUp, 20),
            Command::Tick(Buttons::NONE),
        ];
        let ticks = bump.state.run(&game, click);
        assert_eq!(ticks[2].state.world.inventory, [crate::test_game::ITEM]);
    }

    #[test]
    fn the_palette_stops_while_a_text_shows() {
        let game = game();
        let mut state = ready(&game, 0, 0);
        let start = state.palette_step;
        state = state.step(&game, Buttons::NONE).state;
        assert_eq!(state.palette_step, start + 1);
        state.message = Some(Message {
            anchor: Point::default(),
            text: "Hola".into(),
            game_dialog: false,
            gives: None,
        });
        state = state.step(&game, Buttons::NONE).state;
        assert_eq!(state.palette_step, start + 1, "the text stays");
        state = state.step(&game, Buttons::ACTION).state;
        assert_eq!(state.message, None);
        assert_eq!(
            state.palette_step,
            start + 1,
            "the tick that closes the text"
        );
        state = state.step(&game, Buttons::NONE).state;
        assert_eq!(state.palette_step, start + 2);
    }

    fn with_text(mut state: GameState) -> GameState {
        state.message = Some(Message {
            anchor: Point::default(),
            text: "Hola".into(),
            game_dialog: false,
            gives: None,
        });
        state
    }

    #[test]
    fn an_arrow_while_a_text_is_open_does_not_reach_the_game() {
        let game = game();
        let state = with_text(ready(&game, 0, 0));
        let start = state.world.hero.position;
        let mut state = state.step(&game, Buttons::DOWN).state;
        assert_eq!(state.controls.key, None);
        for input in [Buttons::NONE, Buttons::ACTION, Buttons::NONE, Buttons::NONE] {
            state = state.step(&game, input).state;
        }
        assert_eq!(state.message, None);
        assert_eq!(state.world.hero.position, start);
    }

    #[test]
    fn the_mouse_while_a_text_is_open_does_not_reach_the_game() {
        let game = game();
        let state = with_text(ready(&game, 0, 0));
        let press = Command::Mouse(MouseEvent {
            action: MouseAction::LeftDown,
            at: Point { x: 280, y: 144 },
        });
        let pressed = state.apply(&game, press).state;
        let only_the_button = Controls {
            left_button: true,
            ..state.controls.clone()
        };
        assert_eq!(pressed.controls, only_the_button, "no walk");
        let closed = state.step(&game, Buttons::ACTION).state;
        let pressed = closed.apply(&game, press).state;
        assert_ne!(pressed.controls, closed.controls, "after the text");
    }

    /// Windows repeats only the last key that went down, here the key that closed the text.
    #[test]
    fn an_arrow_held_when_a_text_closes_needs_a_new_press() {
        let game = game();
        let state = with_text(ready(&game, 0, 0));
        let start = state.world.hero.position;
        let held = Buttons::DOWN;
        let mut state = state.step(&game, held).state;
        state = state.step(&game, held.with(Buttons::ACTION)).state;
        assert_eq!(state.message, None);
        assert_eq!(state.world.hero.position, start);
        for _ in 0..3 {
            state = state.step(&game, held).state;
        }
        assert_eq!(state.world.hero.position, start);
        for input in [Buttons::NONE, held, held, held] {
            state = state.step(&game, input).state;
        }
        assert_ne!(state.world.hero.position, start);
    }

    #[test]
    fn nothing_acts_in_the_tick_that_closes_a_text() {
        let game = game();
        let mut state = ready(&game, 0, 0);
        let start = state.world.hero.position;
        // A walk down that started before the text.
        state.previous_input = Buttons::DOWN;
        state.controls.key = Some(crate::controls::Heading::DOWN);
        state.controls.keyboard = true;
        state.controls.walking = true;
        state.message = Some(Message {
            anchor: Point::default(),
            text: "Hola".into(),
            game_dialog: false,
            gives: None,
        });
        state = state.step(&game, Buttons::ACTION.with(Buttons::DOWN)).state;
        assert_eq!(state.message, None);
        assert_eq!(
            state.world.hero.position, start,
            "the tick that closes the text"
        );
        state = state.step(&game, Buttons::ACTION.with(Buttons::DOWN)).state;
        assert_ne!(state.world.hero.position, start);
    }

    /// `seg4:0x9F05` clears the walk words after the text dialog of the game; the script
    /// interpreter does not (`seg3:0x32DB`).
    /// A click walks the hero into a character whose script says a text, and the button
    /// goes up while the text is open. The close sends the game a mouse move with the
    /// button up, so the walk ends and the hero does not bump into the character again.
    #[test]
    fn the_mouse_move_after_a_script_text_ends_a_click_walk() {
        let game = game();
        let mut state = ready(&game, 0, 0);
        let at = |x, y| Point { x, y };
        let mouse = |state: &GameState, action, at| {
            state
                .apply(&game, Command::Mouse(MouseEvent { action, at }))
                .state
        };
        state = mouse(&state, MouseAction::Move, at(280, 144));
        state = mouse(&state, MouseAction::LeftDown, at(280, 144));
        assert!(state.controls.mouse_walk);
        state.message = Some(Message {
            anchor: Point::default(),
            text: "Hola".into(),
            game_dialog: false,
            gives: None,
        });
        state = mouse(&state, MouseAction::LeftUp, at(280, 144));
        assert!(
            state.controls.mouse_walk,
            "the game does not get the release"
        );
        state = state.step(&game, Buttons::ACTION).state;
        assert!(!state.controls.mouse_walk);
        let hero = state.world.hero.position;
        for _ in 0..10 {
            state = state.step(&game, Buttons::NONE).state;
        }
        assert_eq!(state.world.hero.position, hero);
    }

    #[test]
    fn only_a_text_of_the_game_dialog_ends_the_walk_when_it_closes() {
        let game = game();
        let after_text = |game_dialog| {
            let mut state = ready(&game, 0, 0);
            state.controls.key = Some(crate::controls::Heading::DOWN);
            state.controls.keyboard = true;
            state.controls.mouse_walk = true;
            state.message = Some(Message {
                anchor: Point::default(),
                text: "Hola".into(),
                game_dialog,
                gives: None,
            });
            let controls = state.step(&game, Buttons::ACTION).state.controls;
            (controls.key, controls.keyboard, controls.mouse_walk)
        };
        assert_eq!(after_text(true), (None, false, false));
        assert_eq!(
            after_text(false),
            (Some(crate::controls::Heading::DOWN), true, true)
        );
    }

    #[test]
    fn the_palette_stops_in_the_frames_of_the_start() {
        let game = game();
        let ticks = GameState::new(&game, 0, 0)
            .unwrap()
            .run(&game, std::iter::repeat_n(Buttons::NONE, 12));
        let steps: Vec<u64> = ticks.iter().map(|tick| tick.state.palette_step).collect();
        assert_eq!(steps, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn same_start_and_inputs_give_the_same_run() {
        let game = game();
        let mut rng = crate::rng::Rng::new(5);
        let buttons = [Buttons::NONE, Buttons::UP, Buttons::RIGHT, Buttons::ACTION];
        let commands: Vec<Buttons> = (0..300)
            .map(|_| buttons[usize::try_from(rng.below(4)).unwrap()])
            .collect();
        let start = GameState::new(&game, 0, 5).unwrap();
        assert_eq!(
            start.run(&game, commands.clone()),
            start.run(&game, commands)
        );
    }

    /// Zone 0 without doors, with an enemy of `damage` placed left of the hero, and a
    /// character that is not an enemy placed right of the hero.
    fn enemy_left_and_friend_right(damage: u16) -> GameData {
        let mut game = game();
        game.hotspots.clear();
        let frame = |flags: u32| da_formats::tile::Tile {
            flags,
            pixels: Box::new([0; da_formats::tile::TILE_PIXELS]),
        };
        let enemy_tile = u16::try_from(game.tiles.len()).unwrap();
        game.tiles.push(frame(
            da_formats::tile::flags::CHARACTER | da_formats::tile::flags::ENEMY,
        ));
        game.tiles.push(frame(da_formats::tile::flags::CHARACTER));
        let hero = game.characters[&0].clone();
        let character = |tile: u16| da_formats::character::Character {
            damage,
            frames: [Some(tile); da_formats::character::FRAME_COUNT],
            ..hero.clone()
        };
        game.characters.insert(1, character(enemy_tile));
        game.characters.insert(2, character(enemy_tile + 1));
        game.zones[0].cells[5][OBJECT_LAYER] = None;
        let placed = |character, x| da_formats::zone_extras::CharacterPlacement {
            character,
            x,
            y: 1,
            ..Default::default()
        };
        game.zone_extras = vec![da_formats::zone_extras::ZoneExtras {
            characters: vec![placed(1, 0), placed(2, 2)],
            ..Default::default()
        }];
        game
    }

    #[test]
    fn bumping_into_an_enemy_plays_the_hurt_sound_and_damages_the_hero() {
        let game = enemy_left_and_friend_right(20);
        let state = ready(&game, 0, 0);
        let tick = state.step(&game, Buttons::LEFT);
        assert!(tick.events.contains(&Event::Sound { sound: INDY.hurt }));
        assert_eq!(tick.state.world.health.points, 11);
        let tick = tick.state.step(&game, Buttons::RIGHT);
        assert!(!tick.events.contains(&Event::Sound { sound: INDY.hurt }));
        assert_eq!(tick.state.world.health.points, 11);
    }

    #[test]
    fn a_dead_enemy_tile_plays_the_hurt_sound_without_damage() {
        let game = enemy_left_and_friend_right(20);
        let mut state = ready(&game, 0, 0);
        state.world.zone_state_mut().characters[0].character = None;
        let tick = state.step(&game, Buttons::LEFT);
        assert!(tick.events.contains(&Event::Sound { sound: INDY.hurt }));
        assert_eq!(tick.state.world.health, crate::world::Health::FULL);
    }

    /// The test game with a won zone (2) and a lost zone (3).
    fn game_with_end_zones() -> GameData {
        let mut game = game();
        for kind in [WON_ZONE_KIND, LOST_ZONE_KIND] {
            let mut zone = game.zones[1].clone();
            zone.kind = kind;
            game.zones.push(zone);
        }
        game
    }

    const LEFT_CLICK: Command = Command::Mouse(MouseEvent {
        action: MouseAction::LeftDown,
        at: Point { x: 10, y: 10 },
    });

    fn ticks(game: &GameData, state: &GameState, count: usize) -> GameState {
        let outcomes = state.run(game, std::iter::repeat_n(Buttons::NONE, count));
        outcomes
            .last()
            .map_or_else(|| state.clone(), |outcome| outcome.state.clone())
    }

    /// Zone 328 (`Ending14F`) has actions with "hero says" after its "win game" action
    /// that can run in the same check.
    #[test]
    fn a_text_after_the_end_of_the_game_closes_before_the_game_ends() {
        let game = game_with_end_zones();
        let mut state = ready(&game, 0, 0);
        state.world.ending = Some(GameEnd::Won);
        state.message = Some(Message {
            anchor: Point::default(),
            text: "¡Aaaah!".into(),
            game_dialog: false,
            gives: None,
        });
        let waiting = state.step(&game, Buttons::NONE).state;
        assert_eq!(waiting.world.ended, None);
        assert!(waiting.message.is_some());
        let closed = waiting.step(&game, Buttons::ACTION).state;
        assert_eq!((closed.world.ended, &closed.message), (None, &None));
        let end = closed.step(&game, Buttons::NONE).state;
        assert_eq!(end.world.ended, Some(GameEnd::Won));
    }

    #[test]
    fn a_won_game_shows_the_won_zone_and_a_click_after_51_ticks_goes_back() {
        let game = game_with_end_zones();
        let mut state = ready(&game, 0, 0);
        state.world.score.add_item_sound(60);
        state.world.ending = Some(GameEnd::Won);
        let hero = state.world.hero.position;
        let end = state.step(&game, Buttons::NONE);
        assert_eq!(
            end.events,
            [
                Event::GameEnded { end: GameEnd::Won },
                Event::ChangedZone { from: 0, to: 2 },
                Event::Sound { sound: 17 },
            ]
        );
        let screen = end.state;
        assert_eq!(screen.world.zone, 2);
        assert!(!screen.world.hero.visible);
        assert_eq!(screen.palette_step, state.palette_step);
        // Without a map the weight is 0: 300 for the time and 4 × 60 for the difficulty.
        assert_eq!(screen.controls.end_screen.unwrap().score, Some(540));

        let early = ticks(&game, &screen, 50);
        assert!(
            early
                .apply(&game, LEFT_CLICK)
                .state
                .controls
                .end_screen
                .is_some()
        );
        let back = ticks(&game, &early, 1).apply(&game, LEFT_CLICK);
        assert_eq!(back.events, [Event::ChangedZone { from: 2, to: 0 }]);
        let world = &back.state.world;
        assert_eq!((world.zone, world.hero.position), (0, hero));
        assert!(world.hero.visible);
        assert_eq!(world.ended, Some(GameEnd::Won));
        assert_eq!(back.state.controls.end_screen, None);
    }

    #[test]
    fn a_lost_game_shows_the_lost_zone_until_a_new_game() {
        let game = game_with_end_zones();
        let mut state = ready(&game, 0, 0);
        state.world.ending = Some(GameEnd::Lost);
        let end = state.step(&game, Buttons::NONE);
        assert_eq!(
            end.events,
            [
                Event::GameEnded { end: GameEnd::Lost },
                Event::ChangedZone { from: 0, to: 3 },
                Event::Sound { sound: 16 },
            ]
        );
        assert_eq!(end.state.controls.end_screen.unwrap().score, None);
        let later = ticks(&game, &end.state, 60).apply(&game, LEFT_CLICK).state;
        assert_eq!(later.world.zone, 3);
        assert_eq!(later.controls.map_ticks, 0);
        assert!(later.controls.end_screen.is_some());
    }

    #[test]
    fn each_item_sound_counts_the_difficulty_for_the_score() {
        let game = game();
        let mut state = ready(&game, 0, 0);
        state.count_item_sounds(&[
            Event::Sound {
                sound: INDY.item_used,
            },
            Event::Sound { sound: INDY.hurt },
            Event::Sound {
                sound: INDY.item_used,
            },
        ]);
        let score = state.world.score;
        assert_eq!(
            (score.difficulty_count, score.difficulty_sum),
            (2, 2 * crate::world::DEFAULT_DIFFICULTY)
        );
    }

    #[test]
    fn the_cheats_of_yoda_stories_stop_damage_and_give_items() {
        let game = game();
        let mut start = ready(&game, 0, 0);
        let indy = start.apply(&game, Command::Cheat(Cheat::JediItems));
        assert_eq!(indy.state.world, start.world, "not in Indiana Jones");

        start.world.yoda = Some(yoda::YodaState::default());
        let on = Command::Cheat(Cheat::Invincible(true));
        let mut world = start.apply(&game, on).state.world;
        let health = world.health;
        world.hurt(500);
        assert_eq!(world.health, health);
        assert_eq!(world.ending, None);

        let off = Command::Cheat(Cheat::Invincible(false));
        let mut world = start.apply(&game, on).state.apply(&game, off).state.world;
        world.hurt(50);
        assert_ne!(world.health, health);
        world.yoda.as_mut().unwrap().invincible = true;
        let hurt = world.health;
        world.heal(50);
        assert_eq!(world.health, hurt, "no healing, as the original");

        let given = start.apply(&game, Command::Cheat(Cheat::JediItems));
        let added = given.state.world.inventory.len() - start.world.inventory.len();
        assert_eq!(added, yoda::weapon::JEDI_ITEMS.len());
    }
}
