use std::time::Duration;

use da_formats::GameData;

use crate::attack;
use crate::characters;
use crate::command::Command;
use crate::input::Buttons;
use crate::items;
use crate::random::{Random, RandomKind};
use crate::script::{
    EntryCheck, Message, Pause, ScriptRun, Trigger, ZONE_CHANGE_TICKS_BETWEEN_CHECKS,
};
use crate::world::{CharacterBump, Direction, GameEnd, OBJECT_LAYER, Position, Step, World};

/// The tick length when the player has not set one. The original gets each tick from a
/// Windows timer. The player sets its interval with "Opciones → Velocidad del Juego…",
/// and the game keeps it as `GameSpeed` in its INI file, with this default.
pub const DEFAULT_TICK_LENGTH: Duration = Duration::from_millis(140);
/// The shortest tick length (fastest game) that the original allows.
pub const MIN_TICK_LENGTH: Duration = Duration::from_millis(96);
/// The longest tick length (slowest game) that the original allows.
pub const MAX_TICK_LENGTH: Duration = Duration::from_millis(185);
/// The sound that the original plays when the hero pushes an object (`PUSH.WAV`).
const PUSH_SOUND: u16 = 1;
/// `INDYHURT.WAV`.
pub(crate) const HURT_SOUND: u16 = 4;

/// Everything that decides what happens next. Two equal states that get the same
/// buttons always give equal next states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    /// Number of ticks since the start.
    pub tick: u64,
    /// The time of one tick. Change it with [`GameState::set_tick_length`].
    tick_length: Duration,
    /// For the random parts of the game. Kept in the state so that a replay gives the same
    /// results. Any generator can replace it, for example to debug a run.
    pub random: Random,
    pub world: World,
    /// The buttons of the previous tick, to find the buttons pressed in this tick.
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
}

/// What happened during one tick, for tests and traces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Moved {
        to: Position,
    },
    /// The hero turned to `facing`, but could not move.
    Blocked {
        facing: Direction,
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
    /// The game ended. The original then plays [`GameEnd::sound`] and, for a won game, adds
    /// 1 to the number of won games.
    GameEnded {
        end: GameEnd,
    },
}

/// A [`GameState`] as plain data, to save it and load it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameStateParts {
    pub tick: u64,
    pub tick_length: Duration,
    pub random: Random,
    pub world: World,
    pub previous_input: Buttons,
    pub script: Option<ScriptRun>,
    pub wait: u32,
    pub message: Option<Message>,
    pub found_item: Option<(u16, Position)>,
}

/// The result of one command: the command, what happened, and the new state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub command: Command,
    pub events: Vec<Event>,
    pub state: GameState,
}

/// When more than one direction is held, the first one in this list wins.
const DIRECTION_PRIORITY: [(Buttons, Direction); 4] = [
    (Buttons::UP, Direction::Up),
    (Buttons::DOWN, Direction::Down),
    (Buttons::LEFT, Direction::Left),
    (Buttons::RIGHT, Direction::Right),
];

impl GameState {
    /// The state at tick 0, with the hero in `zone` and the random generator of the
    /// original for `seed`. Returns `None` if the zone does not exist or has no free cell.
    /// The scripts of the zone run in the first tick.
    #[must_use]
    pub fn new(game: &GameData, zone: u16, seed: u64) -> Option<Self> {
        Self::with_random(game, zone, RandomKind::default().build(seed))
    }

    /// As [`GameState::new`], with `random` as the random generator.
    #[must_use]
    pub fn with_random(game: &GameData, zone: u16, random: Random) -> Option<Self> {
        let mut state = Self {
            tick: 0,
            tick_length: DEFAULT_TICK_LENGTH,
            random,
            world: World::new(game, zone)?,
            previous_input: Buttons::NONE,
            script: None,
            wait: 0,
            message: None,
            found_item: None,
        };
        state.script = Some(state.entry_check());
        Some(state)
    }

    /// The state one tick later, when `input` is held during this tick.
    ///
    /// Order in a tick: a message or a found item waits for the action button; a wait
    /// counts down; a script check in progress goes on. If no check is left, the
    /// characters act, and then the hero attacks or walks: a hit step, a bump or a new
    /// zone starts a check. Last, if the hero did not attack, the cell that the hero
    /// stands on starts a check.
    #[must_use]
    pub fn step(&self, game: &GameData, input: Buttons) -> Outcome {
        let mut state = self.clone();
        let mut events = Vec::new();
        state.tick += 1;
        let pressed = input.without(state.previous_input);
        state.previous_input = input;
        if let Some(end) = state.world.ending.take() {
            state.world.ended = Some(end);
            events.push(Event::GameEnded { end });
            events.push(Event::Sound { sound: end.sound() });
        }

        if state.message.is_some() {
            if !pressed.contains(Buttons::ACTION) {
                return Outcome {
                    command: Command::Tick(input),
                    events,
                    state,
                };
            }
            state.message = None;
        }
        if let Some((item, _)) = state.found_item {
            if !pressed.contains(Buttons::ACTION) {
                return Outcome {
                    command: Command::Tick(input),
                    events,
                    state,
                };
            }
            state.found_item = None;
            state.world.inventory.push(item);
            events.push(Event::ItemAdded { item });
        }
        if state.wait > 0 {
            state.wait -= 1;
            return Outcome {
                command: Command::Tick(input),
                events,
                state,
            };
        }
        state.run_scripts(game, &mut events);
        let mut attacked = false;
        if state.script.is_none() {
            if state.world.ended.is_none() {
                state.move_characters(game, &mut events);
                attacked = state.world.swing.is_some()
                    || (input.contains(Buttons::ATTACK) && attack::start(&mut state.world));
            }
            state.script = if attacked {
                attack::step(&mut state.world, game, &mut events)
                    .map(|trigger| ScriptRun::new(state.world.zone, trigger))
            } else {
                state.walk(game, input, &mut events)
            };
            state.run_scripts(game, &mut events);
        }
        if state.script.is_none() && !attacked {
            state.script = Some(ScriptRun::new(
                state.world.zone,
                Trigger {
                    standing: Some(state.world.hero.position),
                    ..Trigger::default()
                },
            ));
            state.run_scripts(game, &mut events);
        }
        Outcome {
            command: Command::Tick(input),
            events,
            state,
        }
    }

    /// The state after `command`.
    #[must_use]
    pub fn apply(&self, game: &GameData, command: Command) -> Outcome {
        match command {
            Command::Tick(buttons) => self.step(game, buttons),
            Command::DropItemOnHero { item } => {
                let mut state = self.clone();
                let events = state.drop_item_on_hero(game, item);
                Outcome {
                    command,
                    events,
                    state,
                }
            }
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
    /// check, a wait, an attack, or after the end of the game. Returns what happened;
    /// nothing when the drop is not allowed or the hero does not have the item.
    pub fn drop_item_on_hero(&mut self, game: &GameData, item: u16) -> Vec<Event> {
        let mut events = Vec::new();
        let normal_play = self.message.is_none()
            && self.found_item.is_none()
            && self.script.is_none()
            && self.wait == 0
            && self.world.swing.is_none()
            && self.world.ended.is_none();
        if normal_play && self.world.inventory.contains(&item) {
            self.message = items::drop_on_hero(&mut self.world, game, item, &mut events);
        }
        events
    }

    #[must_use]
    pub fn to_parts(&self) -> GameStateParts {
        let Self {
            tick,
            tick_length,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
        } = self.clone();
        GameStateParts {
            tick,
            tick_length,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
        }
    }

    /// The state of `parts`, with the tick length limited as
    /// [`GameState::set_tick_length`] does.
    #[must_use]
    pub fn from_parts(parts: GameStateParts) -> Self {
        let GameStateParts {
            tick,
            tick_length,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
        } = parts;
        let mut state = Self {
            tick,
            tick_length,
            random,
            world,
            previous_input,
            script,
            wait,
            message,
            found_item,
        };
        state.set_tick_length(tick_length);
        state
    }

    /// The time of one tick.
    #[must_use]
    pub fn tick_length(&self) -> Duration {
        self.tick_length
    }

    /// Sets the time of one tick, limited to the range of the original game. Waits in
    /// scripts that start later use it.
    pub fn set_tick_length(&mut self, length: Duration) {
        self.tick_length = length.clamp(MIN_TICK_LENGTH, MAX_TICK_LENGTH);
    }

    /// The number of whole ticks that cover `time`.
    fn ticks_for(&self, time: Duration) -> u32 {
        let ticks = time.as_nanos().div_ceil(self.tick_length.as_nanos());
        u32::try_from(ticks).unwrap_or(u32::MAX)
    }

    /// Walks one cell if a direction is held, as the original does in each tick, and returns the script check that the step starts:
    /// a bump into an object, or the entry into another zone.
    fn walk(
        &mut self,
        game: &GameData,
        input: Buttons,
        events: &mut Vec<Event>,
    ) -> Option<ScriptRun> {
        let direction = DIRECTION_PRIORITY
            .iter()
            .find(|(button, _)| input.contains(*button))
            .map(|(_, direction)| *direction)?;
        let from = self.world.zone;
        let pushing = input.contains(Buttons::PUSH);
        let ahead = self
            .world
            .hero
            .position
            .neighbour(direction)
            .filter(|&cell| self.world.zone_state().tile(cell, OBJECT_LAYER).is_some());
        match self.world.walk(game, direction) {
            Step::Moved => {
                let to = self.world.hero.position;
                events.push(Event::Moved { to });
                None
            }
            Step::FoundItem { item, at } => {
                events.push(Event::Moved { to: at });
                self.show_found_item(item, at, events);
                None
            }
            Step::Blocked => {
                events.push(Event::Blocked { facing: direction });
                ahead.map(|cell| ScriptRun {
                    push: pushing.then_some(direction),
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
                events.push(Event::ChangedZone {
                    from,
                    to: self.world.zone,
                });
                Some(self.entry_check())
            }
        }
    }

    /// The characters of the zone act before the hero, as in the timer tick of the
    /// original in normal play. Their move check uses the parity of `GetTickCount()`; the
    /// engine uses the time since the start of the run (ticks × tick length) as that clock.
    fn move_characters(&mut self, game: &GameData, events: &mut Vec<Event>) {
        let clock = u128::from(self.tick) * self.tick_length.as_millis();
        let side = if clock.is_multiple_of(2) { 1 } else { -1 };
        characters::tick(&mut self.world, game, &mut self.random, side, events);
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
            && let Some(mut script) = self.script.take()
        {
            match script.resume(game, &mut self.world, &mut self.random, events) {
                Pause::Done => self.finish(game, &script, events),
                Pause::Wait(time) => {
                    self.wait = self.ticks_for(time);
                    self.script = Some(script);
                    return;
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
    fn finish(&mut self, game: &GameData, script: &ScriptRun, events: &mut Vec<Event>) {
        if let Some((item, at)) = script.found_item {
            self.show_found_item(item, at, events);
        }
        if let Some(zone) = script.next_zone {
            let from = self.world.zone;
            if self.world.enter(game, zone, Some(self.world.hero.position)) {
                events.push(Event::ChangedZone {
                    from,
                    to: self.world.zone,
                });
                self.script = Some(self.entry_check());
            }
        } else if script.entry == Some(EntryCheck::Arrival) {
            self.script = Some(self.look_check(EntryCheck::FirstLook));
        } else if script.entry == Some(EntryCheck::FirstLook) {
            self.world.zone_state_mut().place_characters(game);
            self.wait = ZONE_CHANGE_TICKS_BETWEEN_CHECKS;
            self.script = Some(self.look_check(EntryCheck::SecondLook));
        } else if let Some(bump) = script
            .trigger
            .bumped
            .filter(|_| !script.prevents_push)
            .and_then(|cell| self.world.character_bump(game, cell))
        {
            if let CharacterBump::Enemy { damage } = bump {
                events.push(Event::Sound { sound: HURT_SOUND });
                if let Some(damage) = damage {
                    self.world.hurt(damage);
                }
            }
        } else if let Some(direction) = script.push.filter(|_| !script.prevents_push)
            && let Some(push) = self.world.push(game, direction)
        {
            events.push(Event::Pushed {
                from: push.from,
                to: push.to,
            });
            events.push(Event::Sound { sound: PUSH_SOUND });
            if push.hero_moved {
                events.push(Event::Moved { to: push.from });
            }
        } else if let Some(cell) = script.trigger.bumped
            && script.push.is_none()
            && !script.prevents_push
            && let Some(item) = self.world.find_item(game, cell)
        {
            self.show_found_item(item, cell, events);
        }
    }

    /// The item blinks at `at`, and the game stops until the action button takes it.
    fn show_found_item(&mut self, item: u16, at: Position, events: &mut Vec<Event>) {
        events.push(Event::ItemShown { item, at });
        self.found_item = Some((item, at));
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
    use crate::test_game::game;

    #[test]
    fn start_runs_the_entry_checks_of_a_zone_change() {
        let game = game();
        let ticks = GameState::new(&game, 0, 0)
            .unwrap()
            .run(&game, std::iter::repeat_n(Buttons::LEFT, 7));
        let moved: Vec<u64> = ticks
            .iter()
            .filter(|tick| !tick.events.is_empty())
            .map(|tick| tick.state.tick)
            .collect();
        let first_free_tick = 2 + u64::from(ZONE_CHANGE_TICKS_BETWEEN_CHECKS);
        assert_eq!(moved, [first_free_tick]);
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
        assert_eq!(state.tick_length(), MIN_TICK_LENGTH);
        state.set_tick_length(Duration::from_secs(1));
        assert_eq!(state.tick_length(), MAX_TICK_LENGTH);
    }

    #[test]
    fn up_wins_over_left() {
        let game = game();
        let start = ready(&game, 0, 0);
        let tick = start.step(&game, Buttons::UP.with(Buttons::LEFT));
        assert_eq!(tick.events, [Event::ChangedZone { from: 0, to: 1 }]);
    }

    #[test]
    fn bumping_into_an_item_on_an_item_hotspot_shows_it_until_the_action_button() {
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
        let bump = start.step(&game, Buttons::LEFT);
        assert_eq!(
            bump.events,
            [
                Event::Blocked {
                    facing: Direction::Left
                },
                Event::ItemShown {
                    item: crate::test_game::ITEM,
                    at: left
                }
            ]
        );
        assert_eq!(bump.state.world.zone_state().tile(left, OBJECT_LAYER), None);
        let taken = bump.state.step(&game, Buttons::ACTION);
        assert_eq!(taken.state.world.inventory, [crate::test_game::ITEM]);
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
        let placed =
            |character, x| da_formats::zone_extras::CharacterPlacement { character, x, y: 1 };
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
        assert!(tick.events.contains(&Event::Sound { sound: HURT_SOUND }));
        assert_eq!(tick.state.world.health.points, 11);
        let tick = tick.state.step(&game, Buttons::RIGHT);
        assert!(!tick.events.contains(&Event::Sound { sound: HURT_SOUND }));
        assert_eq!(tick.state.world.health.points, 11);
    }

    #[test]
    fn a_dead_enemy_tile_plays_the_hurt_sound_without_damage() {
        let game = enemy_left_and_friend_right(20);
        let mut state = ready(&game, 0, 0);
        state.world.zone_state_mut().characters[0].character = None;
        let tick = state.step(&game, Buttons::LEFT);
        assert!(tick.events.contains(&Event::Sound { sound: HURT_SOUND }));
        assert_eq!(tick.state.world.health, crate::world::Health::FULL);
    }
}
