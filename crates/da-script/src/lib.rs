//! Input scripts: text files with the start of a run and the commands of the player.
//! They give a start [`GameState`] and the [`Command`]s for it.
//!
//! An input script is a text file. `#` starts a comment. Lines:
//!
//! ```text
//! seed 42        random seed of the game (optional, default 0)
//! zone 8         start zone (optional, default 0)
//! tick 140       tick length in milliseconds, 96 to 185 (optional, default 140)
//! difficulty 50  difficulty, 1 to 100 (optional, default 50)
//! weapon 449     equip the weapon whose item is tile 449, the whip (optional, default
//!                none)
//! item 696       give the hero item 696 at the start (optional, one line per item)
//! world 7        start in the world that the generator of the original makes from seed 7
//!                (when a seed fails, the next one), in the center zone; then `seed`,
//!                `zone` and `random` have no effect: the game goes on with the C library
//!                rand() as the generator left it (optional, default none)
//! world-size 2   size of the generated world: 1 is the smallest, 3 the largest
//!                (optional, default 2)
//! games-won 0    games that the player won, for the choice of the goal (optional,
//!                default 0)
//! used-zones 70 11 196
//!                the zones of the last world, as the generator reads them from
//!                `DESKADV.INI` (optional, default none)
//! recent-goals 134 106
//!                the goal puzzles of the last worlds, the oldest first (optional,
//!                default none)
//! random c       random generator (optional): `c` (default) for the C library rand() of
//!                the original, `splitmix` for SplitMix64, or `sequence 5 0 32767` for
//!                these numbers again and again, to debug a run
//! 12 right       hold Right for 12 ticks
//! 3 -            hold nothing for 3 ticks
//! 4 up+left      hold Up and Left for 4 ticks
//! 1 action       press the action button (closes a message)
//! 4 push+left    push the object on the left
//! 4 attack       attack with the weapon, which takes 4 ticks
//! drop 696       drop item 696 on the hero before the next tick
//! press up       press Up before the next tick; a hold line after it keeps it held
//! release up     release Up before the next tick
//! press other    a key that gives no button goes down before the next tick
//! release other  it goes up: as any key up in the original, this ends the walk
//! mouse move 140 96
//!                a mouse message before the next tick: `move`, `left-down`, `left-up`
//!                or `right-down`, at a pixel of the play area (the view of 288 × 288
//!                pixels around the hero; 0 0 is its top left
//!                corner)
//! deactivate     the window of the game becomes inactive before the next tick: the game
//!                pauses, and a carried item goes back to the inventory
//! activate       the window becomes active again, and the game goes on
//! pause          "Pausa" before the next tick: the game pauses, or goes on when it is
//!                paused
//! cheat goyoda   a cheat of Yoda Stories before the next tick: `goyoda`, `goyoda-off` or
//!                `gojedi`
//! ```
//!
//! A hold line presses the buttons that are new since the last line, and releases the
//! buttons that it does not hold, before its first tick. The engine repeats the last key
//! pressed in each tick while it is held, as the system does for the original.

use std::fmt;
use std::time::Duration;

use da_engine::{
    Buttons, Cheat, Command, GameState, MouseAction, MouseEvent, OTHER_KEY, Point, RandomKind, Rng,
    generator,
};
use da_formats::GameData;

const DIRECTIONS: [Buttons; 4] = [Buttons::UP, Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT];
/// The middle size, between "Más pequeño" (1) and "Más grande" (3).
const DEFAULT_WORLD_SIZE: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment {
    /// Hold `buttons` for `ticks` ticks.
    Hold { ticks: u32, buttons: Buttons },
    /// Drop `item` from the inventory on the hero, before the next tick.
    Drop { item: u16 },
    /// Press `buttons` before the next tick.
    Press { buttons: Buttons },
    /// Release `buttons` before the next tick.
    Release { buttons: Buttons },
    /// A key that gives no button goes down or up before the next tick.
    OtherKey { down: bool },
    /// The window of the game becomes active or inactive before the next tick.
    Active(bool),
    /// "Pausa" before the next tick.
    Pause,
    /// A cheat of Yoda Stories before the next tick.
    Cheat(Cheat),
    /// A mouse message before the next tick.
    Mouse(MouseEvent),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputScript {
    pub seed: u64,
    pub zone: u16,
    /// `None` keeps the default of the game state.
    pub tick_length: Option<Duration>,
    /// `None` keeps the default of the game state.
    pub difficulty: Option<u16>,
    /// The item of the weapon to equip at the start.
    pub weapon: Option<u16>,
    /// The inventory at the start.
    pub items: Vec<u16>,
    /// The seed of a generated world to start in.
    pub world: Option<i32>,
    /// The size of the generated world (`WorldSize` in `DESKADV.INI`).
    pub world_size: Option<u16>,
    /// The games that the player won (`Count` in `DESKADV.INI`).
    pub games_won: u16,
    /// The history of the last worlds, which the generator reads.
    pub history: generator::History,
    /// The random generator, made from the seed.
    pub random: RandomKind,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Longest held input of a random script, in ticks.
const RANDOM_SEGMENT_MAX: u64 = 40;
/// Longest press of the action button in a random script, in ticks.
const ACTION_PRESS_TICKS: u32 = 2;

/// The directives of a generated world.
const WORLD_DIRECTIVES: [&str; 5] = [
    "world",
    "world-size",
    "games-won",
    "used-zones",
    "recent-goals",
];

impl InputScript {
    fn read_world_directive(&mut self, name: &str, values: &[&str]) -> Result<(), String> {
        let one = || match values {
            [value] => Ok(*value),
            _ => Err(format!("one value, not {}", values.len())),
        };
        match name {
            "world" => self.world = Some(one()?.parse().map_err(|e| format!("{e}"))?),
            "world-size" => self.world_size = Some(one()?.parse().map_err(|e| format!("{e}"))?),
            "games-won" => self.games_won = one()?.parse().map_err(|e| format!("{e}"))?,
            "used-zones" => self.history.used_zones = numbers(values)?,
            "recent-goals" => self.history.recent_goals = numbers(values)?,
            _ => return Err("not a world directive".to_owned()),
        }
        Ok(())
    }

    /// # Errors
    /// Returns the first line that is not a valid directive or segment.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut script = Self::default();
        for (index, line) in text.lines().enumerate() {
            let error = |message: String| ParseError {
                line: index + 1,
                message,
            };
            let content = line.split('#').next().unwrap_or("").trim();
            let words: Vec<&str> = content.split_whitespace().collect();
            match words.as_slice() {
                [] => {}
                ["seed", value] => {
                    script.seed = value.parse().map_err(|e| error(format!("seed: {e}")))?;
                }
                ["zone", value] => {
                    script.zone = value.parse().map_err(|e| error(format!("zone: {e}")))?;
                }
                ["tick", value] => {
                    let milliseconds = value.parse().map_err(|e| error(format!("tick: {e}")))?;
                    script.tick_length = Some(Duration::from_millis(milliseconds));
                }
                ["random", "c"] => script.random = RandomKind::CLibrary,
                ["random", "splitmix"] => script.random = RandomKind::SplitMix,
                ["random", "sequence", values @ ..] => {
                    script.random = RandomKind::Sequence(
                        values
                            .iter()
                            .map(|value| value.parse())
                            .collect::<Result<_, _>>()
                            .map_err(|e| error(format!("random sequence: {e}")))?,
                    );
                }
                ["difficulty", value] => {
                    script.difficulty = Some(
                        value
                            .parse()
                            .map_err(|e| error(format!("difficulty: {e}")))?,
                    );
                }
                ["weapon", value] => {
                    script.weapon = Some(value.parse().map_err(|e| error(format!("weapon: {e}")))?);
                }
                [name, values @ ..] if WORLD_DIRECTIVES.contains(name) => {
                    script
                        .read_world_directive(name, values)
                        .map_err(|e| error(format!("{name}: {e}")))?;
                }
                ["item", value] => {
                    script
                        .items
                        .push(value.parse().map_err(|e| error(format!("item: {e}")))?);
                }
                ["drop", value] => script.segments.push(Segment::Drop {
                    item: value.parse().map_err(|e| error(format!("drop: {e}")))?,
                }),
                ["press", OTHER_KEY] => script.segments.push(Segment::OtherKey { down: true }),
                ["release", OTHER_KEY] => script.segments.push(Segment::OtherKey { down: false }),
                ["activate"] => script.segments.push(Segment::Active(true)),
                ["deactivate"] => script.segments.push(Segment::Active(false)),
                ["pause"] => script.segments.push(Segment::Pause),
                ["cheat", word] => script
                    .segments
                    .push(Segment::Cheat(word.parse().map_err(error)?)),
                ["press", buttons] => script.segments.push(Segment::Press {
                    buttons: buttons.parse().map_err(error)?,
                }),
                ["release", buttons] => script.segments.push(Segment::Release {
                    buttons: buttons.parse().map_err(error)?,
                }),
                ["mouse", action, x, y] => script.segments.push(Segment::Mouse(MouseEvent {
                    action: MouseAction::NAMES
                        .iter()
                        .find(|(_, name)| name == action)
                        .map(|(action, _)| *action)
                        .ok_or_else(|| error(format!("unknown mouse action {action:?}")))?,
                    at: Point {
                        x: x.parse().map_err(|e| error(format!("mouse x: {e}")))?,
                        y: y.parse().map_err(|e| error(format!("mouse y: {e}")))?,
                    },
                })),
                [ticks, buttons] => script.segments.push(Segment::Hold {
                    ticks: ticks
                        .parse()
                        .map_err(|e| error(format!("tick count: {e}")))?,
                    buttons: buttons.parse().map_err(error)?,
                }),
                _ => return Err(error(format!("cannot read {content:?}"))),
            }
        }
        Ok(script)
    }

    /// The state at the start of the run: generated world or zone, random generator, tick
    /// length, difficulty, weapon and items of the script.
    /// Returns `None` if the zone does not exist or has no free cell, if no seed from the
    /// world seed on gives a world, or if no character has the weapon item.
    #[must_use]
    pub fn start(&self, game: &GameData) -> Option<GameState> {
        let mut state = match self.world {
            Some(seed) => {
                let options = generator::Options {
                    world_size: self.world_size.unwrap_or(DEFAULT_WORLD_SIZE),
                    games_won: self.games_won,
                    history: self.history.clone(),
                    ..generator::Options::default()
                };
                let mut zones = generator::ZoneMemory::new(game);
                let world = generator::generate(game, &mut zones, &options, seed..)?;
                GameState::start_world(game, &world, &zones)?
            }
            None => GameState::with_random(game, self.zone, self.random.build(self.seed))?,
        };
        if let Some(length) = self.tick_length {
            state.set_tick_length(length);
        }
        // The scripts hold a key as the QEMU tests sent it: the key down again after each
        // tick, because the QEMU keyboard sends no repeats.
        state.controls.repeat_delay = std::time::Duration::ZERO;
        if let Some(difficulty) = self.difficulty {
            state.world.set_difficulty(difficulty);
        }
        if let Some(item) = self.weapon
            && !state.world.equip_weapon(game, item)
        {
            return None;
        }
        state.world.inventory.extend(&self.items);
        Some(state)
    }

    /// The commands of the script, in order: one for each tick, and one for each drop.
    pub fn commands(&self) -> impl Iterator<Item = Command> + '_ {
        self.segments.iter().flat_map(|segment| match *segment {
            Segment::Hold { ticks, buttons } => {
                std::iter::repeat_n(Command::Tick(buttons), ticks as usize)
            }
            Segment::Drop { item } => std::iter::repeat_n(Command::DropItemOnHero { item }, 1),
            Segment::Press { buttons } => std::iter::repeat_n(Command::Press(buttons), 1),
            Segment::Release { buttons } => std::iter::repeat_n(Command::Release(buttons), 1),
            Segment::OtherKey { down } => std::iter::repeat_n(Command::OtherKey { down }, 1),
            Segment::Active(active) => std::iter::repeat_n(Command::Active(active), 1),
            Segment::Pause => std::iter::repeat_n(Command::Pause, 1),
            Segment::Cheat(cheat) => std::iter::repeat_n(Command::Cheat(cheat), 1),
            Segment::Mouse(event) => std::iter::repeat_n(Command::Mouse(event), 1),
        })
    }

    /// A script of `total_ticks` ticks with random buttons held for random times:
    /// one direction most of the time, sometimes nothing, sometimes two directions,
    /// sometimes a short press of Space (the action and attack buttons).
    /// The same arguments always give the same script.
    #[must_use]
    pub fn random(seed: u64, zone: u16, total_ticks: u32) -> Self {
        let mut rng = Rng::new(seed);
        let mut segments = Vec::new();
        let mut remaining = total_ticks;
        while remaining > 0 {
            let length = u32::try_from(1 + rng.below(RANDOM_SEGMENT_MAX)).unwrap_or(1);
            let kind = rng.below(20);
            let mut direction = || {
                let index = usize::try_from(rng.below(4)).unwrap_or(0);
                DIRECTIONS[index]
            };
            let (length, buttons) = match kind {
                0..=4 => (length, Buttons::NONE),
                5..=16 => (length, direction()),
                17..=18 => (length, direction().with(direction())),
                // A short press of Space, as a player closes a message or takes an item.
                _ => (
                    length.min(ACTION_PRESS_TICKS),
                    Buttons::ACTION.with(Buttons::ATTACK),
                ),
            };
            let ticks = length.min(remaining);
            remaining -= ticks;
            segments.push(Segment::Hold { ticks, buttons });
        }
        Self {
            seed,
            zone,
            segments,
            ..Self::default()
        }
    }
}

fn numbers(values: &[&str]) -> Result<Vec<u16>, String> {
    values
        .iter()
        .map(|value| value.parse().map_err(|e| format!("{e}")))
        .collect()
}

fn words(numbers: &[u16]) -> String {
    numbers
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for InputScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "seed {}", self.seed)?;
        writeln!(f, "zone {}", self.zone)?;
        if let Some(length) = self.tick_length {
            writeln!(f, "tick {}", length.as_millis())?;
        }
        if let Some(difficulty) = self.difficulty {
            writeln!(f, "difficulty {difficulty}")?;
        }
        if let Some(item) = self.weapon {
            writeln!(f, "weapon {item}")?;
        }
        if let Some(seed) = self.world {
            writeln!(f, "world {seed}")?;
        }
        if let Some(size) = self.world_size {
            writeln!(f, "world-size {size}")?;
        }
        if self.games_won != 0 {
            writeln!(f, "games-won {}", self.games_won)?;
        }
        if !self.history.used_zones.is_empty() {
            writeln!(f, "used-zones {}", words(&self.history.used_zones))?;
        }
        if !self.history.recent_goals.is_empty() {
            writeln!(f, "recent-goals {}", words(&self.history.recent_goals))?;
        }
        for item in &self.items {
            writeln!(f, "item {item}")?;
        }
        match &self.random {
            RandomKind::CLibrary => {}
            RandomKind::SplitMix => writeln!(f, "random splitmix")?,
            RandomKind::Sequence(values) => {
                let values: Vec<String> = values.iter().map(u16::to_string).collect();
                writeln!(f, "random sequence {}", values.join(" "))?;
            }
        }
        for segment in &self.segments {
            match segment {
                Segment::Hold { ticks, buttons } => writeln!(f, "{ticks} {buttons}")?,
                Segment::Drop { item } => writeln!(f, "drop {item}")?,
                Segment::Press { buttons } => writeln!(f, "{}", Command::Press(*buttons))?,
                Segment::Release { buttons } => writeln!(f, "{}", Command::Release(*buttons))?,
                Segment::OtherKey { down } => {
                    writeln!(f, "{}", Command::OtherKey { down: *down })?;
                }
                Segment::Mouse(event) => writeln!(f, "{}", Command::Mouse(*event))?,
                Segment::Active(active) => writeln!(f, "{}", Command::Active(*active))?,
                Segment::Pause => writeln!(f, "{}", Command::Pause)?,
                Segment::Cheat(cheat) => writeln!(f, "{}", Command::Cheat(*cheat))?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_directives_segments_and_comments() {
        let script = InputScript::parse(
            "# test\nseed 42\nzone 8\ntick 96\ndifficulty 70\n\n2 right # walk\n1 -\n3 up+left\n",
        )
        .unwrap();
        assert_eq!((script.seed, script.zone), (42, 8));
        assert_eq!(script.tick_length, Some(Duration::from_millis(96)));
        assert_eq!(script.difficulty, Some(70));
        let ticks: Vec<Command> = script.commands().collect();
        let up_left = Buttons::UP.with(Buttons::LEFT);
        assert_eq!(
            ticks,
            [
                Buttons::RIGHT,
                Buttons::RIGHT,
                Buttons::NONE,
                up_left,
                up_left,
                up_left
            ]
            .map(Command::Tick)
        );
    }

    #[test]
    fn reads_and_writes_the_cheats() {
        let text = "seed 1\nzone 0\ncheat goyoda\n1 -\ncheat goyoda-off\ncheat gojedi\n";
        let script = InputScript::parse(text).unwrap();
        let commands: Vec<Command> = script.commands().collect();
        assert_eq!(
            commands,
            [
                Command::Cheat(Cheat::Invincible(true)),
                Command::Tick(Buttons::NONE),
                Command::Cheat(Cheat::Invincible(false)),
                Command::Cheat(Cheat::JediItems),
            ]
        );
        let again = InputScript::parse(&script.to_string()).unwrap();
        assert!(again.commands().eq(commands));
        assert!(InputScript::parse("seed 1\nzone 0\ncheat other\n").is_err());
    }

    #[test]
    fn reports_the_bad_line() {
        let error = InputScript::parse("seed 1\n2 jump\n").unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("jump"));
    }

    #[test]
    fn reads_and_writes_a_world_start() {
        let script = InputScript::parse(
            "world 7\nworld-size 3\ngames-won 10\nused-zones 70 11\nrecent-goals 134\n2 up\n",
        )
        .unwrap();
        assert_eq!(script.history.used_zones, [70, 11]);
        assert_eq!(script.history.recent_goals, [134]);
        assert_eq!(
            (script.world, script.world_size, script.games_won),
            (Some(7), Some(3), 10)
        );
        assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
    }

    #[test]
    fn written_script_reads_back_the_same() {
        let script = InputScript::random(3, 8, 500);
        assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
    }

    #[test]
    fn chooses_and_writes_the_random_generator() {
        for (line, kind) in [
            ("random c", RandomKind::CLibrary),
            ("random splitmix", RandomKind::SplitMix),
            (
                "random sequence 5 0 32767",
                RandomKind::Sequence(vec![5, 0, 32767]),
            ),
        ] {
            let script = InputScript::parse(line).unwrap();
            assert_eq!(script.random, kind);
            assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
        }
        assert!(InputScript::parse("random sequence 1 x").is_err());
        assert!(InputScript::parse("random dice").is_err());
    }

    #[test]
    fn items_and_drops_give_an_inventory_and_drop_commands() {
        let script = InputScript::parse("item 696\nitem 1038\n1 -\ndrop 1038\n1 -\n").unwrap();
        assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
        assert_eq!(script.items, [696, 1038]);
        assert_eq!(
            script.commands().collect::<Vec<_>>(),
            [
                Command::Tick(Buttons::NONE),
                Command::DropItemOnHero { item: 1038 },
                Command::Tick(Buttons::NONE)
            ]
        );
        let game = da_engine::test_game::game();
        assert_eq!(script.start(&game).unwrap().world.inventory, [696, 1038]);
    }

    #[test]
    fn key_and_mouse_lines_give_commands_between_ticks() {
        let script = InputScript::parse(
            "press up\n2 up\nrelease up\nmouse left-down 140 -4\n1 -\nmouse fly 1 2\n",
        );
        assert_eq!(script.unwrap_err().line, 6);
        let script =
            InputScript::parse("press up\n2 up\nrelease up\nmouse left-down 140 -4\n1 -\n")
                .unwrap();
        assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
        assert_eq!(
            script.commands().collect::<Vec<_>>(),
            [
                Command::Press(Buttons::UP),
                Command::Tick(Buttons::UP),
                Command::Tick(Buttons::UP),
                Command::Release(Buttons::UP),
                Command::Mouse(MouseEvent {
                    action: MouseAction::LeftDown,
                    at: Point { x: 140, y: -4 },
                }),
                Command::Tick(Buttons::NONE),
            ]
        );
    }

    #[test]
    fn other_key_lines_give_key_commands_without_buttons() {
        let script = InputScript::parse("press other\nrelease other\n").unwrap();
        assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
        assert_eq!(
            script.commands().collect::<Vec<_>>(),
            [
                Command::OtherKey { down: true },
                Command::OtherKey { down: false }
            ]
        );
    }

    #[test]
    fn random_script_has_the_requested_length_and_repeats() {
        let script = InputScript::random(9, 0, 777);
        assert_eq!(script.commands().count(), 777);
        assert_eq!(script, InputScript::random(9, 0, 777));
        assert_ne!(script, InputScript::random(10, 0, 777));
    }
}
