//! Runs the zone scripts (`ACTN`).
//!
//! Model, checked against the script interpreter of `DESKADV.EXE` (code segment 3 from
//! 0x2918; the events start in segment 4):
//!
//! - An event starts a check of all actions of the zone, in stored order. The events are:
//!   the hero enters the zone, the hero walks against a cell with an object, the hero
//!   stands on a cell, and the hero uses an item on a cell. The original sends "stands
//!   on" in every tick of play, also when the hero does not move. Each hit step of an
//!   attack sends "use item on" with the item of the weapon.
//! - A disabled action is skipped. The conditions of an action are checked when the
//!   check reaches it, so it sees the changes of the actions before it. If all are true,
//!   all its instructions run.
//! - A zone change is an animation of 11 frames. At frame 5 the original runs the
//!   arrival check ("zone set up", "zone entered") and then a first "after zone change"
//!   check, in which "move hero" ends its action. At frame 10 it runs the "after zone
//!   change" check again, in full. Each frame is one tick (`seg4:0x26FE` for a door,
//!   `seg4:0x291A` at the start of a game, counter `+0x92`); in the frame ticks the hero
//!   and the characters do not act.
//! - "disable action" takes effect when the action ends normally.
//! - "take item at" ends the check after its action. The item then blinks at its cell
//!   until the player presses the action button, and only then the hero gets it.
//! - "change zone" puts the hero on the new cell at once, but the zone changes only
//!   after the check.
//! - Dialog text and `wait` stop the original program until they end. A text pauses the
//!   check, and it goes on in a later tick. A `wait` (and each step of "walk hero") gives
//!   an [`Event::Wait`] with the state to show, and the check goes on in the same tick:
//!   the original timer gives no tick during the wait.
//! - Condition opcodes that the interpreter does not know (7, and above 22) are true.

use std::time::Duration;

use da_formats::GameData;
use da_formats::action::Command;
use da_formats::opcode::{conditions as c, instructions as i};

use crate::controls::Point;
use crate::generator;
use crate::random::Random;
use crate::state::Event;
use crate::world::{
    Direction, FLOOR_LAYER, GameEnd, OBJECT_LAYER, Position, World, WorldMap, ZoneState,
};
use crate::yoda;

/// The damage that "lose game" does to the hero before it ends the game.
const LOSE_GAME_DAMAGE: i16 = 300;

/// One unit of the `wait` and `walk hero` delays. The original measures it with a clock,
/// not in ticks, so it does not change with the game speed.
pub const WAIT_UNIT: Duration = Duration::from_millis(100);

/// Instructions after which the original does not do the push that started the check.
const PREVENT_PUSH: [u16; 7] = [
    i::PLACE_TILE,
    i::MOVE_TILE,
    i::REMOVE_TILE,
    i::DRAW_TILE_OVER,
    i::HERO_SAYS,
    i::CHARACTER_SAYS,
    i::TAKE_ITEM_AT,
];

/// The last condition opcode that the original interpreter knows.
const LAST_KNOWN_CONDITION: u16 = 22;
/// A condition opcode inside the known range that the interpreter treats as true.
const ALWAYS_TRUE_CONDITION: u16 = 7;

/// Ticks of frames 0 to 4 of a zone change, before the checks at frame 5. Frame 0 is the
/// tick after the step through the door, or the first tick of a game.
pub const ZONE_CHANGE_TICKS_BEFORE_CHECKS: u32 = 5;
/// Ticks of frames 6 to 9 of a zone change, between the checks at frame 5 and frame 10.
pub const ZONE_CHANGE_TICKS_BETWEEN_CHECKS: u32 = 4;

/// The checks that a zone change starts. A door starts the first three, in this order;
/// an edge starts only [`EntryCheck::Edge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCheck {
    /// Frame 5: "zone set up" and "zone entered".
    Arrival,
    /// Frame 5: "after zone change"; "move hero" ends its action.
    FirstLook,
    /// Frame 10: "after zone change".
    SecondLook,
    /// After a walk over the edge of the zone into the next world cell (`seg4:0x47B8`):
    /// "zone set up" and "zone entered", with no "after zone change" checks.
    Edge,
}

/// The frame counter of Yoda Stories when a check at frame 5 of a zone change asks for
/// another zone change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextChange {
    /// The counter goes on, and the next change starts at frame 1.
    GoesOn,
    /// After "change zone" (0x4073CE): the next change starts at frame 0 if only the first
    /// look asks for it, and at frame 1 if the arrival asks for it.
    RestartsAfterLook,
    /// At the start of a game (0x403220): the next change starts at frame 0.
    Restarts,
}

/// The event that started a check, for the conditions that test events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Trigger {
    /// The first visit to the zone.
    pub set_up: bool,
    /// The hero came into the zone.
    pub entered: bool,
    /// A check after the zone change.
    pub after_zone_change: bool,
    /// The cell that the hero stands on.
    pub standing: Option<Position>,
    /// The cell that the hero walked against.
    pub bumped: Option<Position>,
    /// The cell that the hero used an item on, and the item.
    pub used_item: Option<(Position, u16)>,
}

/// The zone and the world cell that the conditions of a script test. The interpreter tests
/// the current ones; a program that plans ahead can test others.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub zone: u16,
    pub state: &'a ZoneState,
    pub cell: Option<&'a generator::Cell>,
}

impl Trigger {
    /// Whether the condition `command` is true in `place` after this trigger.
    #[must_use]
    pub fn holds(&self, command: &Command, world: &World, place: Place) -> bool {
        let Place { zone, state, cell } = place;
        let [a0, a1, a2, a3, a4] = command.arguments;
        let has_item =
            |item: i16| item_tile(item).is_some_and(|item| world.inventory.contains(&item));
        match command.opcode {
            c::STANDING_ON => {
                self.standing.is_some()
                    && self.standing == position(a0, a1)
                    && tile_is(state, position(a0, a1), FLOOR_LAYER, a2)
            }
            c::BUMP_INTO => {
                self.bumped.is_some()
                    && self.bumped == position(a0, a1)
                    && tile_is(state, position(a0, a1), OBJECT_LAYER, a2)
            }
            // Item -1 is the item that the current world cell needs; a negative item, also
            // when the cell needs none, accepts any item (`seg3:0x2B95`).
            c::USE_ITEM_ON if world.yoda.is_some() => {
                yoda::scripts::uses_item_on(command, self.used_item, place)
            }
            c::USE_ITEM_ON => self.used_item.is_some_and(|(target, item)| {
                let wanted = if a4 == -1 {
                    word(cell.and_then(|cell| cell.needed_item))
                } else {
                    a4
                };
                position(a0, a1) == Some(target)
                    && layer(a2).is_some_and(|layer| state.tile(target, layer) == item_tile(a3))
                    && (wanted < 0 || item_tile(wanted) == Some(item))
            }),
            // Also: the zone is not on the world map, or the current cell is not visited
            // (`seg3:0x2BF4`).
            c::ZONE_SET_UP => {
                self.set_up
                    && world.map.as_ref().is_none_or(|map| {
                        !map.cells.iter().any(|cell| cell.zone == Some(zone))
                            || cell.is_some_and(|cell| !cell.visited)
                    })
            }
            c::HEALTH_BELOW => world.health.value() < a0,
            c::GAME_WON => world.ended == Some(GameEnd::Won),
            c::GAME_LOST => world.ended == Some(GameEnd::Lost),
            c::ZONE_ENTERED => self.entered,
            c::AFTER_ZONE_CHANGE => self.after_zone_change,
            c::COUNTER_IS => state.counter == a0,
            // Item -1 is the item that the current world cell gives (`seg3:0x2C9F`).
            c::HAS_ITEM if a0 == -1 => cell
                .and_then(|cell| cell.given_item)
                .is_some_and(|item| world.inventory.contains(&item)),
            c::HAS_ITEM => has_item(a0),
            c::PUZZLE_SOLVED => cell.is_some_and(|cell| cell.finished),
            c::REQUIRED_ITEM_IS => cell.is_some_and(|cell| {
                word(cell.needed_item) == a0
                    || (world.yoda.is_some() && word(cell.second_needed_item) == a0)
            }),
            c::MISSION_ITEM_IS => world
                .map
                .as_ref()
                .is_some_and(|map| word(map.goal_item) == a0),
            c::RANDOM_ROLLED => state.random >= 0,
            c::RANDOM_ABOVE => state.random > a0,
            c::RANDOM_IS => state.random == a0,
            c::RANDOM_BELOW => state.random < a0,
            c::CHARACTER_IS_DEAD => usize::try_from(a0)
                .ok()
                .and_then(|index| state.characters.get(index))
                .is_some_and(|placed| placed.character.is_none()),
            c::ALL_CHARACTERS_DEAD => state
                .characters
                .iter()
                .all(|placed| placed.character.is_none()),
            c::TILE_AT_IS => position(a1, a2)
                .zip(layer(a3))
                .is_some_and(|(cell, layer)| state.tile(cell, layer) == item_tile(a0)),
            ALWAYS_TRUE_CONDITION => true,
            c::FIRST_YODA.. => yoda::scripts::holds(command, self.used_item, world, place),
            opcode if opcode > LAST_KNOWN_CONDITION => true,
            // The engine has no click on the play area as a script trigger, so "clicked on"
            // is false. No script of the game uses it.
            _ => false,
        }
    }
}

/// Text that the game shows until the player presses the action button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The play-area pixel where the tail of the text bubble points. The original gives
    /// this point to its bubble dialog (`seg4:0xC3D0`) when the text opens: mostly
    /// [`World::cell_anchor`] of the cell that speaks, or [`World::hero_anchor`].
    pub anchor: Point,
    pub text: String,
    /// The text dialog of the game (`seg4:0x9E6A`: item drops, the inventory and the map)
    /// shows it, not the script interpreter. That dialog ends the walk when it closes.
    pub game_dialog: bool,
    /// The item that blinks at a cell after the text, when the text closes with the action
    /// button and not with cancel: the first item of Marcus (`seg4:0x3A91`). That close
    /// also solves and finishes the current world cell.
    pub gives: Option<(u16, Position)>,
}

/// A check of the actions of one zone that is in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags, one for each effect of the original interpreter"
)]
pub struct ScriptRun {
    pub zone: u16,
    pub trigger: Trigger,
    /// The action that the check is at.
    pub action: usize,
    /// The next instruction of `action`, or `None` if its conditions are not checked yet.
    pub instruction: Option<usize>,
    /// For the checks of a zone change, which one this is.
    pub entry: Option<EntryCheck>,
    /// Set by "disable action": the action is disabled when it ends normally.
    pub disable_action: bool,
    /// Set by "move hero" in the first look: the action ends now.
    pub end_action: bool,
    /// Set by "take item at" in Indiana Jones: no action after this one runs.
    pub last_action: bool,
    /// Set by "take item at": the item and the cell where it blinks.
    pub found_item: Option<(u16, Position)>,
    /// The cell where "walk hero" is now, while it is in progress.
    pub walking: Option<Position>,
    /// Set by "change zone": the zone to go to when the check is done.
    pub next_zone: Option<u16>,
    /// For the checks at frame 5: where a zone change that they ask for starts.
    pub next_change: NextChange,
    /// The push to do when the check is done, if no instruction prevents it.
    pub push: Option<Direction>,
    /// An instruction changed a tile, showed text or ended the check. The original does
    /// not push then.
    pub prevents_push: bool,
    /// An instruction played a sound (bit 0 of the result of `seg3:0x2918`).
    pub played_sound: bool,
    /// "move hero" or "walk hero" ran (bit 2 of the result of `seg3:0x2918`).
    pub moved_hero: bool,
    /// A drop of an item next to the hero started the check (`seg4:0x46CC`): this sound
    /// plays when the check is done, if no instruction played a sound.
    pub drop_sound: Option<u16>,
}

/// Why [`ScriptRun::resume`] stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pause {
    /// All actions are checked.
    Done,
    /// The game stops for this time; the check goes on in the same tick (see
    /// [`crate::Event::Wait`]).
    Wait(Duration),
    Say(Message),
}

impl ScriptRun {
    #[must_use]
    pub fn new(zone: u16, trigger: Trigger) -> Self {
        Self {
            zone,
            trigger,
            action: 0,
            instruction: None,
            entry: None,
            disable_action: false,
            end_action: false,
            last_action: false,
            found_item: None,
            walking: None,
            next_zone: None,
            next_change: NextChange::GoesOn,
            push: None,
            prevents_push: false,
            played_sound: false,
            moved_hero: false,
            drop_sound: None,
        }
    }

    /// Runs until the check is done or an instruction pauses it.
    pub fn resume(
        &mut self,
        game: &GameData,
        world: &mut World,
        random: &mut Random,
        events: &mut Vec<Event>,
    ) -> Pause {
        let actions = game.actions.get(&self.zone).map_or(&[][..], Vec::as_slice);
        loop {
            // The interpreter of Yoda Stories starts no action after the end of the game
            // (0x4238D0).
            let game_ends =
                self.instruction.is_none() && world.yoda.is_some() && world.ending.is_some();
            if world.zone != self.zone || game_ends {
                return Pause::Done;
            }
            let Some(action) = actions.get(self.action) else {
                return Pause::Done;
            };
            let index = if let Some(index) = self.instruction {
                index
            } else {
                let enabled = world.zone_state().actions_enabled.get(self.action) == Some(&true);
                if !enabled
                    || !action
                        .conditions
                        .iter()
                        .all(|command| self.holds(command, world))
                {
                    self.action += 1;
                    continue;
                }
                events.push(Event::ActionStarted {
                    zone: self.zone,
                    action: self.action,
                });
                0
            };
            let Some(command) = action.instructions.get(index) else {
                if self.disable_action
                    && let Some(enabled) =
                        world.zone_state_mut().actions_enabled.get_mut(self.action)
                {
                    *enabled = false;
                }
                if self.end_of_action() {
                    return Pause::Done;
                }
                continue;
            };
            self.instruction = Some(index + 1);
            if let Some(pause) = self.execute(command, game, world, random, events) {
                return pause;
            }
            if self.end_action && self.end_of_action() {
                return Pause::Done;
            }
        }
    }

    /// Moves to the next action. Returns true when no more actions run in this check.
    fn end_of_action(&mut self) -> bool {
        self.action += 1;
        self.instruction = None;
        self.disable_action = false;
        self.end_action = false;
        self.last_action
    }

    fn holds(&self, command: &Command, world: &World) -> bool {
        let place = Place {
            zone: world.zone,
            state: world.zone_state(),
            cell: current_cell(world),
        };
        self.trigger.holds(command, world, place)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each command of the scripts"
    )]
    fn execute(
        &mut self,
        command: &Command,
        game: &GameData,
        world: &mut World,
        random: &mut Random,
        events: &mut Vec<Event>,
    ) -> Option<Pause> {
        let [a0, a1, a2, a3, a4] = command.arguments;
        self.prevents_push |= PREVENT_PUSH.contains(&command.opcode);
        match command.opcode {
            i::PLACE_TILE => set_tile(
                world.zone_state_mut(),
                position(a0, a1),
                layer(a2),
                item_tile(a3),
            ),
            i::REMOVE_TILE => set_tile(world.zone_state_mut(), position(a0, a1), layer(a2), None),
            i::MOVE_TILE => {
                let state = world.zone_state_mut();
                if let (Some(from), Some(layer)) = (position(a0, a1), layer(a2)) {
                    let tile = state.tile(from, layer);
                    state.set_tile(from, layer, None);
                    set_tile(state, position(a3, a4), Some(layer), tile);
                }
            }
            i::ENABLE_HOTSPOT | i::DISABLE_HOTSPOT => {
                let enabled = u16::from(command.opcode == i::ENABLE_HOTSPOT);
                if let Some(hotspot) = usize::try_from(a0)
                    .ok()
                    .and_then(|index| world.zone_state_mut().hotspots.get_mut(index))
                {
                    hotspot.enabled = enabled;
                }
            }
            // Yoda Stories shows no text after the end of the game (0x424240).
            i::HERO_SAYS | i::CHARACTER_SAYS if world.yoda.is_some() && world.ending.is_some() => {}
            i::HERO_SAYS | i::CHARACTER_SAYS => {
                let anchor = if command.opcode == i::CHARACTER_SAYS {
                    world.cell_anchor(a0.into(), a1.into())
                } else {
                    world.hero_anchor()
                };
                let text = if world.yoda.is_some() {
                    yoda::with_names(game, current_cell(world), &command.text)
                } else {
                    command.text.clone()
                };
                events.push(Event::Said { text: text.clone() });
                return Some(Pause::Say(Message {
                    anchor,
                    text,
                    game_dialog: false,
                    gives: None,
                }));
            }
            i::WAIT => return Some(Pause::Wait(delay(a0))),
            i::SET_COUNTER => world.zone_state_mut().counter = a0,
            i::ADD_TO_COUNTER => {
                let state = world.zone_state_mut();
                state.counter = state.counter.saturating_add(a0);
            }
            i::PLAY_SOUND => {
                events.extend(u16::try_from(a0).map(|sound| Event::Sound { sound }));
                self.played_sound = true;
            }
            // The original divides by 0 when the range is 0; the engine gives 0.
            i::ROLL_RANDOM => {
                let number = i16::try_from(random.rand()).unwrap_or(i16::MAX);
                world.zone_state_mut().random = number
                    .checked_rem(a0)
                    .map_or(0, |remainder| remainder.wrapping_add(1));
            }
            i::HIDE_HERO => world.hero.visible = false,
            i::SHOW_HERO => world.hero.visible = true,
            i::MOVE_HERO => {
                self.moved_hero = true;
                if let Some(cell) = position(a0, a1) {
                    world.hero.position = cell;
                }
                self.end_action = self.entry == Some(EntryCheck::FirstLook);
            }
            // The picture is drawn from the state after every tick, so these change nothing.
            i::UPDATE_SCREEN
            | i::DRAW_TILE_OVER
            | i::REDRAW_CELL
            | i::REDRAW_AREA
            | i::REDRAW_ZONE => draw(command, game, world),
            i::DISABLE_ACTION => self.disable_action = true,
            i::ENABLE_CHARACTER
            | i::DISABLE_CHARACTER
            | i::ENABLE_ALL_CHARACTERS
            | i::DISABLE_ALL_CHARACTERS => set_characters_enabled(command, world),
            i::WALK_HERO => {
                self.moved_hero = true;
                return self.walk_hero(command, world);
            }
            i::WIN_GAME | i::LOSE_GAME => end_game(command, world, events),
            i::ADD_ITEM => add_item(a0, game, world, events),
            i::TAKE_ITEM_AT => self.take_item_at(command, world),
            i::REMOVE_ITEM => remove_item(a0, world, events),
            i::MARK_PUZZLE_SOLVED => mark_solved(world),
            i::CHANGE_ZONE => {
                if let (Ok(zone), Some(cell)) = (u16::try_from(a0), position(a1, a2))
                    && usize::from(zone) < game.zones.len()
                {
                    world.hero.position = cell;
                    self.next_zone = Some(zone);
                }
            }
            i::NO_DROP_SOUND => self.played_sound = true,
            i::SET_SECTOR_COUNTER => world.zone_state_mut().sector_counter = a0,
            i::ADD_TO_SECTOR_COUNTER => {
                let state = world.zone_state_mut();
                state.sector_counter = state.sector_counter.wrapping_add(a0);
            }
            i::SET_RANDOM => world.zone_state_mut().random = a0,
            i::ADD_HEALTH => world.change_health(a0, events),
            opcode => events.push(Event::NotImplemented { opcode }),
        }
        None
    }
}

impl ScriptRun {
    /// A negative item is the item that the current world cell gives; when the cell gives
    /// none, the instruction does nothing and the check goes on (`seg3:0x38B5`). In Yoda
    /// Stories the check always goes on (0x4238D0), and the last item of the check counts.
    fn take_item_at(&mut self, command: &Command, world: &World) {
        let [item, x, y, ..] = command.arguments;
        if let (Some(item), Some(cell)) = (
            item_or_cell(item, world, |cell| cell.given_item),
            position(x, y),
        ) {
            self.last_action = world.yoda.is_none();
            self.found_item = Some((item, cell));
        }
    }

    /// One step of "walk hero": x and y each go one cell toward the end, and the axes that
    /// change move the hero. Repeats the instruction after a wait until the end is
    /// reached. In Yoda Stories a start of -1 is the cell of the hero (0x424240, case
    /// 0x13).
    fn walk_hero(&mut self, command: &Command, world: &mut World) -> Option<Pause> {
        let [x, y, to_x, to_y, delay] = command.arguments;
        let hero = world.hero.position;
        let start = |argument: i16, hero: usize| match argument {
            -1 if world.yoda.is_some() => Some(hero),
            _ => usize::try_from(argument).ok(),
        };
        let (Some(x), Some(y), Some(end)) =
            (start(x, hero.x), start(y, hero.y), position(to_x, to_y))
        else {
            return None;
        };
        let now = self.walking.unwrap_or(Position { x, y });
        if now == end {
            self.walking = None;
            return None;
        }
        let toward = |from: usize, to: usize| match from.cmp(&to) {
            std::cmp::Ordering::Less => from + 1,
            std::cmp::Ordering::Equal => from,
            std::cmp::Ordering::Greater => from - 1,
        };
        let next = Position {
            x: toward(now.x, end.x),
            y: toward(now.y, end.y),
        };
        if next.x != now.x {
            world.hero.position.x = next.x;
        }
        if next.y != now.y {
            world.hero.position.y = next.y;
        }
        self.walking = Some(next);
        self.instruction = self.instruction.map(|index| index - 1);
        Some(Pause::Wait(self::delay(delay)))
    }
}

/// The game ends at the start of the next tick. "Lose game" first damages the hero.
fn end_game(command: &Command, world: &mut World, events: &mut Vec<Event>) {
    if command.opcode == i::LOSE_GAME {
        world.change_health(-LOSE_GAME_DAMAGE, events);
        world.ending = Some(GameEnd::Lost);
    } else {
        world.ending = Some(GameEnd::Won);
    }
}

/// Sets the enabled flag of one or all placed characters. The tiles do not change: the
/// next zone entry and the character moves use the flag.
fn set_characters_enabled(command: &Command, world: &mut World) {
    let enabled = matches!(
        command.opcode,
        i::ENABLE_CHARACTER | i::ENABLE_ALL_CHARACTERS
    );
    let characters = &mut world.zone_state_mut().characters;
    match command.opcode {
        i::ENABLE_CHARACTER | i::DISABLE_CHARACTER => {
            let index = usize::try_from(command.arguments[0]).ok();
            if let Some(placed) = index.and_then(|index| characters.get_mut(index)) {
                placed.enabled = enabled;
            }
        }
        _ => characters
            .iter_mut()
            .for_each(|placed| placed.enabled = enabled),
    }
}

/// The instructions that change only the screen. "Update screen" copies the screen image
/// to the window, so it changes nothing that the engine keeps.
fn draw(command: &Command, game: &GameData, world: &mut World) {
    let [a0, a1, a2, a3, _] = command.arguments;
    match command.opcode {
        i::DRAW_TILE_OVER => {
            let tile = u16::try_from(a2)
                .ok()
                .filter(|&tile| usize::from(tile) < game.tiles.len());
            if let (Some(cell), Some(tile)) = (position(a0, a1), tile) {
                world.overlays.push((cell, tile));
            }
        }
        i::REDRAW_CELL => {
            if let Some(cell) = position(a0, a1) {
                world.redraw(cell, cell);
            }
        }
        i::REDRAW_AREA => {
            if let (Some(from), Some(to)) = (position(a0, a1), position(a2, a3)) {
                world.redraw(from, to);
            }
        }
        i::REDRAW_ZONE => world.overlays.clear(),
        _ => {}
    }
}

/// The time of a delay argument. Negative values wait for no time.
fn delay(units: i16) -> Duration {
    WAIT_UNIT * u32::try_from(units).unwrap_or(0)
}

/// Sets the cell words `+0x0E` and `+0x10` of the current world cell (`seg3:0x39E0`).
fn mark_solved(world: &mut World) {
    if let Some(map) = &mut world.map {
        let cell = map.current_cell_mut();
        cell.solved = true;
        cell.finished = true;
        if map.yoda.is_some() {
            let cell = map.current_cell_mut();
            cell.second_solved = true;
            cell.second_finished = true;
        }
    }
}

/// A negative item is the item that the current world cell needs (`seg3:0x399A`).
fn remove_item(item: i16, world: &mut World, events: &mut Vec<Event>) {
    let Some(item) = item_or_cell(item, world, |cell| cell.needed_item) else {
        return;
    };
    crate::items::remove(world, item, events);
}

fn add_item(item: i16, game: &GameData, world: &mut World, events: &mut Vec<Event>) {
    if let Some(item) = item_tile(item) {
        crate::items::add(world, game, item, events);
    }
}

/// The current world cell. `None` in a game without a world map.
fn current_cell(world: &World) -> Option<&generator::Cell> {
    world.map.as_ref().map(WorldMap::current_cell)
}

/// A cell field as the original stores it: -1 for no item.
pub(crate) fn word(item: Option<u16>) -> i16 {
    item.map_or(-1, |item| i16::try_from(item).unwrap_or(i16::MAX))
}

/// The item of an instruction argument. A negative argument stands for an item of the
/// current world cell (`field`); `None` when the cell has no such item.
fn item_or_cell(
    item: i16,
    world: &World,
    field: fn(&generator::Cell) -> Option<u16>,
) -> Option<u16> {
    if item < 0 {
        current_cell(world).and_then(field)
    } else {
        item_tile(item)
    }
}

pub(crate) fn position(x: i16, y: i16) -> Option<Position> {
    Some(Position {
        x: usize::try_from(x).ok()?,
        y: usize::try_from(y).ok()?,
    })
}

pub(crate) fn layer(value: i16) -> Option<usize> {
    usize::try_from(value).ok()
}

/// Scripts use -1 for "no tile".
pub(crate) fn item_tile(value: i16) -> Option<u16> {
    u16::try_from(value).ok()
}

fn tile_is(state: &ZoneState, cell: Option<Position>, layer: usize, tile: i16) -> bool {
    let (Some(cell), Some(tile)) = (cell, item_tile(tile)) else {
        return false;
    };
    state.tile(cell, layer) == Some(tile)
}

fn set_tile(
    state: &mut ZoneState,
    cell: Option<Position>,
    layer: Option<usize>,
    tile: Option<u16>,
) {
    if let (Some(cell), Some(layer)) = (cell, layer) {
        state.set_tile(cell, layer, tile);
    }
}

#[cfg(test)]
mod tests {
    use da_formats::action::Action;

    use super::*;
    use std::time::Duration;

    use crate::controls::{KEY_REPEAT_DELAY, MouseAction, MouseEvent, Point};
    use crate::input::Buttons;
    use crate::state::{DEFAULT_TICK_LENGTH, GameState};
    use crate::test_game::{WALL, game};
    use crate::world::Health;

    const ITEM: i16 = 7;

    fn command(opcode: u16, arguments: &[i16]) -> Command {
        let mut all = [0; 5];
        all[..arguments.len()].copy_from_slice(arguments);
        Command {
            opcode,
            arguments: all,
            text: String::new(),
        }
    }

    fn say(text: &str) -> Command {
        Command {
            text: text.into(),
            ..command(i::HERO_SAYS, &[])
        }
    }

    /// The test world without doors, with these actions in zone 0. The hero starts at
    /// (1, 1); the wall is at (2, 1).
    fn game_with(actions: Vec<Action>) -> GameData {
        let mut game = game();
        game.hotspots.clear();
        game.actions.insert(0, actions);
        game
    }

    fn action(conditions: Vec<Command>, instructions: Vec<Command>) -> Action {
        Action {
            conditions,
            instructions,
        }
    }

    /// `state` after frames 0 to 4 and the tick of the entry checks.
    fn after_entry_check(game: &GameData, mut state: GameState) -> GameState {
        for _ in 0..=ZONE_CHANGE_TICKS_BEFORE_CHECKS {
            state = state.step(game, Buttons::NONE).state;
        }
        state
    }

    /// The start state after frames 0 to 4: the next tick runs the entry checks.
    fn start(game: &GameData) -> GameState {
        let mut state = GameState::new(game, 0, 0).unwrap();
        for _ in 0..ZONE_CHANGE_TICKS_BEFORE_CHECKS {
            state = state.step(game, Buttons::NONE).state;
        }
        state
    }

    fn ready(game: &GameData) -> GameState {
        crate::state::ready(game, 0, 0)
    }

    #[test]
    /// Action 1 has no event condition, so the standing check at the end of the tick
    /// runs it again.
    fn set_up_runs_in_the_check_tick_and_sees_earlier_actions() {
        let game = game_with(vec![
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::SET_COUNTER, &[2])],
            ),
            action(
                vec![command(c::COUNTER_IS, &[2])],
                vec![command(
                    i::PLACE_TILE,
                    &[0, 0, 1, i16::try_from(WALL).unwrap()],
                )],
            ),
        ]);
        let tick = start(&game).step(&game, Buttons::NONE);
        let zone = tick.state.world.zone_state();
        assert_eq!(zone.counter, 2);
        assert_eq!(zone.tile(Position { x: 0, y: 0 }, 1), Some(WALL));
        assert_eq!(
            tick.events,
            [
                Event::ActionStarted { zone: 0, action: 0 },
                Event::ActionStarted { zone: 0, action: 1 },
                Event::ActionStarted { zone: 0, action: 1 },
            ]
        );
    }

    /// The whip hits the wall at (2, 1) in its first and last steps.
    #[test]
    fn an_attack_uses_the_weapon_item_on_the_cells_it_hits() {
        const WHIP: i16 = 449;
        let wall = i16::try_from(WALL).unwrap();
        let mut game = game_with(vec![
            action(
                vec![command(c::USE_ITEM_ON, &[2, 1, 1, wall, WHIP])],
                vec![command(i::ADD_TO_COUNTER, &[1])],
            ),
            action(
                vec![command(c::USE_ITEM_ON, &[2, 1, 1, wall, WHIP + 1])],
                vec![command(i::ADD_TO_COUNTER, &[100])],
            ),
        ]);
        let mut whip = game.characters[&0].clone();
        whip.frames = [None; da_formats::character::FRAME_COUNT];
        whip.frames[da_formats::character::ITEM_FRAME] = Some(u16::try_from(WHIP).unwrap());
        game.characters.insert(99, whip);
        crate::attack::tests::add_weapon_tile(&mut game, u16::try_from(WHIP).unwrap());
        let mut state = ready(&game);
        assert!(
            state
                .world
                .equip_weapon(&game, u16::try_from(WHIP).unwrap())
        );
        state.world.hero.heading = crate::controls::Heading::RIGHT;
        let hero = state.world.hero.position;
        // A walk key pressed during the swing does not walk.
        let attack_and_walk = Buttons::ATTACK.with(Buttons::DOWN);
        let ticks = state.run(
            &game,
            std::iter::once(crate::Command::Press(Buttons::ATTACK)).chain(std::iter::repeat_n(
                crate::Command::Tick(attack_and_walk),
                4,
            )),
        );
        assert!(
            ticks
                .iter()
                .all(|tick| tick.state.world.hero.position == hero)
        );
        let last = &ticks.last().unwrap().state;
        assert_eq!(last.world.zone_state().counter, 2);
        assert_eq!(last.world.swing, None);
        // The walk key held since the swing walks when the system repeats it.
        let mut walked = last.clone();
        let mut held = Duration::ZERO;
        while walked.world.hero.position == hero && held < KEY_REPEAT_DELAY * 2 {
            walked = walked.step(&game, Buttons::DOWN).state;
            held += DEFAULT_TICK_LENGTH;
        }
        assert_ne!(walked.world.hero.position, hero);
    }

    #[test]
    fn bumping_takes_an_item_once() {
        let wall = i16::try_from(WALL).unwrap();
        let game = game_with(vec![action(
            vec![command(c::BUMP_INTO, &[2, 1, wall])],
            vec![
                command(i::TAKE_ITEM_AT, &[ITEM, 2, 1]),
                command(i::DISABLE_ACTION, &[]),
            ],
        )]);
        let bumped = ready(&game).run(&game, std::iter::repeat_n(Buttons::RIGHT, 20));
        let shown = &bumped.last().unwrap().state;
        assert_eq!(shown.found_item, Some((7, Position { x: 2, y: 1 })));
        assert_eq!(shown.world.inventory, [], "not before the attack button");
        let ticks = shown.run(&game, [Buttons::ATTACK, Buttons::NONE, Buttons::RIGHT]);
        let last = &ticks.last().unwrap().state;
        assert_eq!(last.world.inventory, [u16::try_from(ITEM).unwrap()]);
        let added = bumped
            .iter()
            .chain(&ticks)
            .flat_map(|tick| &tick.events)
            .filter(|event| matches!(event, Event::ItemAdded { .. }))
            .count();
        assert_eq!(added, 1);
    }

    #[test]
    fn message_stops_the_game_until_the_action_button() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![say("hola"), command(i::SET_COUNTER, &[5])],
        )]);
        let shown = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(shown.message.as_ref().unwrap().text, "hola");
        assert_eq!(shown.world.zone_state().counter, 0, "the script waits");

        let walked = shown.step(&game, Buttons::LEFT).state;
        assert_eq!(walked.world.hero.position, shown.world.hero.position);

        let closed = walked.step(&game, Buttons::ACTION).state;
        assert_eq!(closed.message, None);
        assert_eq!(closed.world.zone_state().counter, 5, "the script goes on");
    }

    #[test]
    fn holding_the_action_button_does_not_close_the_next_message() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![say("uno"), say("dos")],
        )]);
        let first = start(&game).step(&game, Buttons::ACTION).state;
        assert_eq!(first.message.as_ref().unwrap().text, "uno");
        let held = first.step(&game, Buttons::ACTION).state;
        assert_eq!(held.message.as_ref().unwrap().text, "uno", "no new press");
        let released = held.step(&game, Buttons::NONE).state;
        let second = released.step(&game, Buttons::ACTION).state;
        assert_eq!(second.message.as_ref().unwrap().text, "dos");
    }

    #[test]
    fn a_wait_shows_the_state_of_its_time_and_the_check_goes_on_in_the_same_tick() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::WAIT, &[3]), command(i::SET_COUNTER, &[1])],
        )]);
        let tick = start(&game).step(&game, Buttons::NONE);
        let waits: Vec<(Duration, i16)> = tick
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Wait { time, state } => Some((*time, state.world.zone_state().counter)),
                _ => None,
            })
            .collect();
        assert_eq!(
            waits,
            [(crate::timer::BIOS_TICK * 6, 0)],
            "300 ms last 6 BIOS ticks"
        );
        assert_eq!(tick.state.world.zone_state().counter, 1);
    }

    /// Frames 6 to 9 only copy the square of their rings to the screen (`seg4:0x05C0`), so
    /// the whole view that a wait at frame 5 draws stays until the end of the zone change.
    #[test]
    fn after_a_wait_at_frame_5_the_zone_change_shows_the_whole_view() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::WAIT, &[3])],
        )]);
        let mut state = start(&game);
        let mut frames = Vec::new();
        for _ in 0..7 {
            state = state.step(&game, Buttons::NONE).state;
            frames.push(state.zone_change_frame());
        }
        assert_eq!(frames, [None; 7]);
    }

    #[test]
    fn random_value_selects_one_variant() {
        let game = game_with(vec![
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::ROLL_RANDOM, &[3])],
            ),
            action(
                vec![command(c::ZONE_SET_UP, &[]), command(c::RANDOM_IS, &[1])],
                vec![command(i::SET_COUNTER, &[1])],
            ),
            action(
                vec![command(c::ZONE_SET_UP, &[]), command(c::RANDOM_IS, &[2])],
                vec![command(i::SET_COUNTER, &[2])],
            ),
            action(
                vec![command(c::ZONE_SET_UP, &[]), command(c::RANDOM_IS, &[3])],
                vec![command(i::SET_COUNTER, &[3])],
            ),
        ]);
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..50 {
            let state = after_entry_check(&game, GameState::new(&game, 0, seed).unwrap());
            let zone = state.world.zone_state();
            assert_eq!(zone.counter, zone.random, "only the matching variant ran");
            seen.insert(zone.random);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn unknown_instruction_is_reported() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(99, &[])],
        )]);
        let tick = start(&game).step(&game, Buttons::NONE);
        assert!(tick.events.contains(&Event::NotImplemented { opcode: 99 }));
    }

    #[test]
    fn standing_on_tests_the_floor_tile_in_every_tick() {
        let floor = i16::try_from(crate::test_game::FLOOR).unwrap();
        let game = game_with(vec![action(
            vec![command(c::STANDING_ON, &[1, 1, floor])],
            vec![command(i::ADD_TO_COUNTER, &[1])],
        )]);
        let ticks = ready(&game).run(&game, std::iter::repeat_n(Buttons::NONE, 3));
        let before = ready(&game).world.zone_state().counter;
        assert_eq!(
            ticks.last().unwrap().state.world.zone_state().counter,
            before + 3
        );
    }

    #[test]
    fn bump_into_tests_the_object_layer() {
        let floor = i16::try_from(crate::test_game::FLOOR).unwrap();
        let game = game_with(vec![action(
            vec![command(c::BUMP_INTO, &[2, 1, floor])],
            vec![command(i::SET_COUNTER, &[1])],
        )]);
        let ticks = ready(&game).run(&game, [Buttons::RIGHT]);
        assert_eq!(ticks[0].state.world.zone_state().counter, 0);
    }

    #[test]
    fn take_item_at_ends_the_check_only_in_indiana_jones() {
        let mut game = game_with(vec![
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![
                    command(i::TAKE_ITEM_AT, &[ITEM, 0, 0]),
                    command(i::SET_COUNTER, &[1]),
                ],
            ),
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::SET_COUNTER, &[2])],
            ),
        ]);
        let state = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(
            state.world.zone_state().counter,
            1,
            "the second action did not run"
        );
        assert!(state.found_item.is_some());
        game.kind = da_formats::GameKind::Yoda;
        let state = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(state.world.zone_state().counter, 2);
        assert_eq!(
            state.found_item, None,
            "the zone change of Yoda Stories goes on, and the item is lost"
        );
    }

    #[test]
    fn change_zone_happens_after_the_check_of_a_bump() {
        let bumps_into_the_wall =
            || vec![command(c::BUMP_INTO, &[2, 1, i16::try_from(WALL).unwrap()])];
        let game = game_with(vec![
            action(
                bumps_into_the_wall(),
                vec![command(i::CHANGE_ZONE, &[1, 1, 0])],
            ),
            action(bumps_into_the_wall(), vec![command(i::SET_COUNTER, &[4])]),
        ]);
        let ticks = ready(&game).run(&game, std::iter::repeat_n(Buttons::RIGHT, 20));
        let tick = ticks
            .iter()
            .find(|tick| tick.state.world.zone == 1)
            .expect("the bump changes the zone");
        assert_eq!(tick.state.world.zone, 1);
        assert_eq!(tick.state.world.hero.position, Position { x: 1, y: 0 });
        let second_action = tick
            .events
            .iter()
            .position(|event| *event == Event::ActionStarted { zone: 0, action: 1 });
        let changed = tick
            .events
            .iter()
            .position(|event| matches!(event, Event::ChangedZone { .. }));
        assert!(second_action.unwrap() < changed.unwrap());
    }

    /// As the original with the made-up files of `da-test-files` (QEMU, 2026-12-31).
    #[test]
    fn change_zone_of_a_standing_hero_only_moves_him() {
        let to = Position { x: 1, y: 0 };
        let game = game_with(vec![action(
            vec![command(c::COUNTER_IS, &[0])],
            vec![
                command(i::CHANGE_ZONE, &[1, 1, 0]),
                command(i::SET_COUNTER, &[1]),
            ],
        )]);
        let after = ready(&game).step(&game, Buttons::NONE).state;
        assert_eq!((after.world.zone, after.world.hero.position), (0, to));
    }

    #[test]
    fn unknown_condition_is_true() {
        let game = game_with(vec![action(
            vec![
                command(c::ZONE_SET_UP, &[]),
                command(ALWAYS_TRUE_CONDITION, &[]),
            ],
            vec![command(i::SET_COUNTER, &[1])],
        )]);
        let state = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(state.world.zone_state().counter, 1);
    }

    /// Zone 0 with a rock at (1, 0) and the hero left of it, and these actions.
    fn rock_right_of_hero(actions: Vec<Action>) -> (GameData, GameState) {
        let mut game = game_with(actions);
        game.zones[0].cells[1][1] = Some(crate::test_game::ROCK);
        let mut state = ready(&game);
        state.world.hero.position = Position { x: 0, y: 0 };
        (game, state)
    }

    fn pushed(events: &[Event]) -> bool {
        events
            .iter()
            .any(|event| matches!(event, Event::Pushed { .. }))
    }

    #[test]
    fn push_button_pushes_and_the_hero_follows() {
        let (game, state) = rock_right_of_hero(Vec::new());
        let tick = state.step(&game, Buttons::RIGHT.with(Buttons::PUSH));
        let rock = Position { x: 1, y: 0 };
        assert_eq!(
            tick.events,
            [
                Event::Blocked {
                    heading: crate::controls::Heading::RIGHT
                },
                Event::Pushed {
                    from: rock,
                    to: Position { x: 2, y: 0 },
                },
                Event::Sound { sound: 1 },
                Event::Moved { to: rock },
            ]
        );
    }

    #[test]
    fn no_push_without_the_push_button() {
        let (game, state) = rock_right_of_hero(Vec::new());
        assert!(!pushed(&state.step(&game, Buttons::RIGHT).events));
    }

    #[test]
    fn bump_text_prevents_the_push() {
        let rock = i16::try_from(crate::test_game::ROCK).unwrap();
        let (game, state) = rock_right_of_hero(vec![action(
            vec![command(c::BUMP_INTO, &[1, 0, rock])],
            vec![say("pesa mucho"), command(i::DISABLE_ACTION, &[])],
        )]);
        let shown = state.step(&game, Buttons::RIGHT.with(Buttons::PUSH));
        let closed = shown.state.step(&game, Buttons::ACTION);
        assert!(!pushed(&shown.events) && !pushed(&closed.events));
    }

    #[test]
    fn a_bump_that_changes_a_tile_stops_the_walk() {
        let rock = i16::try_from(crate::test_game::ROCK).unwrap();
        let bump = vec![command(c::BUMP_INTO, &[1, 0, rock])];
        let (game, state) = rock_right_of_hero(vec![action(bump.clone(), Vec::new())]);
        assert!(state.step(&game, Buttons::RIGHT).state.controls.walking);
        let (game, state) = rock_right_of_hero(vec![action(
            bump,
            vec![command(i::PLACE_TILE, &[1, 1, 1, rock])],
        )]);
        assert!(!state.step(&game, Buttons::RIGHT).state.controls.walking);
    }

    /// The `FlyIn` actions: the first look stops at "move hero", the second look runs all.
    #[test]
    fn first_look_ends_the_action_at_move_hero() {
        let game = game_with(vec![action(
            vec![command(c::AFTER_ZONE_CHANGE, &[])],
            vec![
                command(i::ADD_TO_COUNTER, &[1]),
                command(i::MOVE_HERO, &[0, 0]),
                command(i::ADD_TO_COUNTER, &[10]),
            ],
        )]);
        let first = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(first.world.zone_state().counter, 1);
        let ready = ready(&game);
        assert_eq!(ready.world.zone_state().counter, 12);
    }

    #[test]
    fn disable_action_waits_for_the_end_of_the_action() {
        let game = game_with(vec![action(
            vec![command(c::AFTER_ZONE_CHANGE, &[])],
            vec![
                command(i::DISABLE_ACTION, &[]),
                command(i::MOVE_HERO, &[0, 0]),
            ],
        )]);
        let first = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(
            first.world.zone_state().actions_enabled,
            [true],
            "ended early"
        );
        assert_eq!(ready(&game).world.zone_state().actions_enabled, [false]);
    }

    #[test]
    fn walk_hero_moves_one_cell_per_step_on_both_axes() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::WALK_HERO, &[0, 0, 2, 1, 1])],
        )]);
        let mut state = start(&game);
        state.world.hero.position = Position { x: 1, y: 2 };
        let tick = state.step(&game, Buttons::NONE);
        let cells: Vec<Position> = tick
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Wait { state, .. } => Some(state.world.hero.position),
                _ => None,
            })
            .collect();
        assert_eq!(cells[0], Position { x: 1, y: 1 }, "both axes moved");
        assert_eq!(cells.last(), Some(&Position { x: 2, y: 1 }));
        assert_eq!(tick.state.world.hero.position, Position { x: 2, y: 1 });
    }

    #[test]
    fn a_walk_from_minus_one_starts_at_the_hero_only_in_yoda_stories() {
        let mut game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::WALK_HERO, &[-1, -1, 2, 1, 1])],
        )]);
        let end_of_walk = |game: &GameData| {
            let mut state = start(game);
            state.world.hero.position = Position { x: 1, y: 2 };
            state.step(game, Buttons::NONE).state.world.hero.position
        };
        assert_eq!(end_of_walk(&game), Position { x: 1, y: 2 });
        game.kind = da_formats::GameKind::Yoda;
        assert_eq!(end_of_walk(&game), Position { x: 2, y: 1 });
    }

    #[test]
    fn drawn_tiles_stay_until_their_cell_is_drawn_again() {
        let wall = i16::try_from(crate::test_game::WALL).unwrap();
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![
                command(i::DRAW_TILE_OVER, &[0, 0, wall]),
                command(i::DRAW_TILE_OVER, &[2, 2, wall]),
                command(i::DRAW_TILE_OVER, &[1, 2, wall]),
                command(i::REDRAW_AREA, &[0, 0, 1, 1]),
                command(i::REDRAW_CELL, &[1, 2]),
            ],
        )]);
        let state = start(&game).step(&game, Buttons::NONE).state;
        let wall = crate::test_game::WALL;
        assert_eq!(state.world.overlays, [(Position { x: 2, y: 2 }, wall)]);
        assert_eq!(
            state.world.zone_state().tile(Position { x: 2, y: 2 }, 1),
            None
        );
        let mut world = state.world;
        world.enter(&game, 1, None);
        assert_eq!(world.overlays, []);
    }

    #[test]
    fn character_instructions_set_the_enabled_flags() {
        let mut game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![
                command(i::DISABLE_ALL_CHARACTERS, &[]),
                command(i::ENABLE_CHARACTER, &[1]),
                command(i::DISABLE_CHARACTER, &[9]),
            ],
        )]);
        game.zone_extras = vec![crate::world::tests::placements(&[(0, 0), (2, 0)])];
        let state = start(&game).step(&game, Buttons::NONE).state;
        let enabled: Vec<bool> = state
            .world
            .zone_state()
            .characters
            .iter()
            .map(|placed| placed.enabled)
            .collect();
        assert_eq!(enabled, [false, true]);
        assert_eq!(
            state.world.zone_state().tile(Position { x: 0, y: 0 }, 1),
            None
        );
    }

    #[test]
    fn dead_character_conditions_test_the_character_numbers() {
        let mut game = game_with(vec![
            action(
                vec![
                    command(c::ZONE_SET_UP, &[]),
                    command(c::CHARACTER_IS_DEAD, &[0]),
                ],
                vec![command(i::DISABLE_CHARACTER, &[0])],
            ),
            action(
                vec![
                    command(c::ZONE_SET_UP, &[]),
                    command(c::ALL_CHARACTERS_DEAD, &[]),
                ],
                vec![command(i::DISABLE_CHARACTER, &[1])],
            ),
        ]);
        game.zone_extras = vec![crate::world::tests::placements(&[(0, 0), (2, 0)])];
        let mut state = start(&game);
        state.world.zone_state_mut().characters[0].character = None;
        let state = state.step(&game, Buttons::NONE).state;
        let enabled: Vec<bool> = state
            .world
            .zone_state()
            .characters
            .iter()
            .map(|placed| placed.enabled)
            .collect();
        assert_eq!(enabled, [false, true]);
    }

    /// The original ends the game at the start of the timer tick after the script.
    #[test]
    fn win_game_ends_the_game_in_the_next_tick() {
        let game = game_with(vec![
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::WIN_GAME, &[])],
            ),
            action(
                vec![command(c::GAME_WON, &[])],
                vec![command(i::SET_COUNTER, &[5])],
            ),
        ]);
        let first = start(&game).step(&game, Buttons::NONE);
        assert_eq!(
            (first.state.world.ending, first.state.world.ended),
            (Some(GameEnd::Won), None)
        );
        let second = first.state.step(&game, Buttons::NONE);
        assert_eq!(
            (second.state.world.ending, second.state.world.ended),
            (None, Some(GameEnd::Won))
        );
        assert_eq!(
            second.events[..2],
            [
                Event::GameEnded { end: GameEnd::Won },
                Event::Sound { sound: 17 }
            ]
        );
        let ticks = |state: GameState, count| {
            (0..count).fold(state, |state: GameState, _| {
                state.step(&game, Buttons::NONE).state
            })
        };
        // The won screen stops the game until a click after 51 ticks.
        let screen = ticks(second.state, 51);
        assert_eq!(screen.world.zone_state().counter, 0);
        let click = crate::command::Command::Mouse(MouseEvent {
            action: MouseAction::LeftDown,
            at: Point { x: 10, y: 10 },
        });
        let back = screen.apply(&game, click).state;
        assert_eq!(back.controls.end_screen, None);
        assert_eq!(ticks(back, 20).world.zone_state().counter, 5);
    }

    #[test]
    fn lose_game_damages_the_hero_and_ends_the_game() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::LOSE_GAME, &[])],
        )]);
        let state = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(
            state.world.health,
            Health {
                level: 2,
                points: 51
            }
        );
        assert_eq!(state.world.ending, Some(GameEnd::Lost));
    }

    #[test]
    fn health_below_compares_the_health_value() {
        let game = game_with(vec![
            action(
                vec![
                    command(c::ZONE_SET_UP, &[]),
                    command(c::HEALTH_BELOW, &[281]),
                ],
                vec![command(i::DISABLE_ACTION, &[])],
            ),
            action(
                vec![
                    command(c::ZONE_SET_UP, &[]),
                    command(c::HEALTH_BELOW, &[280]),
                ],
                vec![command(i::DISABLE_ACTION, &[])],
            ),
        ]);
        let mut state = start(&game);
        state.world.health = Health {
            level: 1,
            points: 21,
        };
        let state = state.step(&game, Buttons::NONE).state;
        assert_eq!(state.world.zone_state().actions_enabled, [false, true]);
    }

    /// With a chosen sequence, "roll random n" gives `rand() % n + 1` as the original. The
    /// remainder of a signed division has the sign of the number, so a negative range acts
    /// as a positive one.
    #[test]
    fn roll_random_uses_the_injected_generator() {
        let rolled = |range: i16, number: u16| {
            let game = game_with(vec![action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::ROLL_RANDOM, &[range])],
            )]);
            let random = crate::random::Random::new(crate::random::Sequence::new(vec![number]));
            after_entry_check(&game, GameState::with_random(&game, 0, random).unwrap())
                .world
                .zone_state()
                .random
        };
        assert_eq!(rolled(3, 7), 2);
        assert_eq!(rolled(3, 0), 1);
        assert_eq!(rolled(-3, 32767), 2);
        assert_eq!(rolled(0, 5), 0);
    }

    const NEEDED: u16 = 11;
    const GIVEN: u16 = 12;

    /// A game state in zone 0, with zone 0 in the current cell of a world map. The cell
    /// needs [`NEEDED`] and gives [`GIVEN`].
    fn in_world(game: &GameData) -> GameState {
        let mut state = start(game);
        let mut cells = [generator::Cell::default(); generator::CELLS];
        cells[0] = generator::Cell {
            zone: Some(0),
            needed_item: Some(NEEDED),
            given_item: Some(GIVEN),
            ..generator::Cell::default()
        };
        state.world.map = Some(WorldMap {
            seed: 0,
            cells,
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: Some(GIVEN),
            gate_puzzles: Vec::new(),
            score_weight: 0,
            yoda: None,
        });
        state
    }

    fn cell(state: &GameState) -> generator::Cell {
        *state.world.map.as_ref().unwrap().current_cell()
    }

    #[test]
    fn item_minus_one_is_the_needed_or_the_given_item_of_the_world_cell() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![
                command(i::REMOVE_ITEM, &[-1]),
                command(i::TAKE_ITEM_AT, &[-1, 1, 1]),
            ],
        )]);
        let mut state = in_world(&game);
        state.world.inventory = vec![GIVEN, NEEDED];
        let state = state.step(&game, Buttons::NONE).state;
        assert_eq!(state.world.inventory, [GIVEN]);
        assert_eq!(state.found_item, Some((GIVEN, Position { x: 1, y: 1 })));
    }

    #[test]
    fn take_item_minus_one_without_a_world_map_does_nothing_and_the_check_goes_on() {
        let game = game_with(vec![
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::TAKE_ITEM_AT, &[-1, 1, 1])],
            ),
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::SET_COUNTER, &[2])],
            ),
        ]);
        let state = start(&game).step(&game, Buttons::NONE).state;
        assert_eq!(state.found_item, None);
        assert_eq!(state.world.zone_state().counter, 2);
    }

    #[test]
    fn the_world_conditions_read_the_current_cell_and_the_goal() {
        let wanted = |opcode: u16, argument: i16| {
            action(
                vec![command(opcode, &[argument])],
                vec![command(i::ADD_TO_COUNTER, &[1])],
            )
        };
        let game = game_with(vec![
            action(
                vec![command(c::ZONE_SET_UP, &[])],
                vec![command(i::MARK_PUZZLE_SOLVED, &[])],
            ),
            wanted(c::PUZZLE_SOLVED, 0),
            wanted(c::REQUIRED_ITEM_IS, i16::try_from(NEEDED).unwrap()),
            wanted(c::REQUIRED_ITEM_IS, i16::try_from(GIVEN).unwrap()),
            wanted(c::MISSION_ITEM_IS, i16::try_from(GIVEN).unwrap()),
            wanted(c::HAS_ITEM, -1),
        ]);
        let mut state = in_world(&game);
        state.world.inventory = vec![GIVEN];
        let state = state.step(&game, Buttons::NONE).state;
        assert!(cell(&state).solved && cell(&state).finished);
        assert_eq!(
            state.world.zone_state().counter,
            8,
            "all but the wrong required item, in the set-up and the standing check"
        );
    }

    #[test]
    fn use_item_minus_one_wants_the_needed_item_and_any_item_without_one() {
        let used = |item: u16| crate::script::Trigger {
            used_item: Some((Position { x: 1, y: 1 }, item)),
            ..crate::script::Trigger::default()
        };
        let condition = command(c::USE_ITEM_ON, &[1, 1, 1, -1, -1]);
        let game = game_with(Vec::new());
        let mut state = in_world(&game);
        let check =
            |state: &GameState, item| ScriptRun::new(0, used(item)).holds(&condition, &state.world);
        assert!(check(&state, NEEDED));
        assert!(!check(&state, GIVEN));
        state
            .world
            .map
            .as_mut()
            .unwrap()
            .current_cell_mut()
            .needed_item = None;
        assert!(check(&state, GIVEN));
    }

    #[test]
    fn set_up_does_not_hold_again_in_a_visited_world_cell() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::SET_COUNTER, &[2])],
        )]);
        let mut state = in_world(&game);
        state.world.map.as_mut().unwrap().current_cell_mut().visited = true;
        let state = state.step(&game, Buttons::NONE).state;
        assert_eq!(state.world.zone_state().counter, 0);
    }

    #[test]
    fn taking_the_given_item_finishes_the_world_cell() {
        let game = game_with(vec![action(
            vec![command(c::ZONE_SET_UP, &[])],
            vec![command(i::TAKE_ITEM_AT, &[-1, 1, 1])],
        )]);
        let state = in_world(&game).step(&game, Buttons::NONE).state;
        assert!(!cell(&state).finished);
        let state = state.step(&game, Buttons::ATTACK).state;
        assert_eq!(state.world.inventory, [GIVEN]);
        assert!(cell(&state).finished && !cell(&state).solved);
    }
}
