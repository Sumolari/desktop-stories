//! The walk over all zones of the world: the shortest way from the hero to each cell that
//! the hero can reach, with the doors, the tunnels, the zone edges and the scripts that
//! change the zone. It follows the walk rules of [`da_engine::World::walk`] on the zones as
//! they are now.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};

use crate::goals::Key;
use da_engine::generator::{CELLS, Point, SIDE};
use da_engine::{
    Heading, OBJECT_LAYER, Place, PlacedCharacter, Position, ROOM_KIND, Trigger, World, WorldMap,
    ZoneState, yoda,
};
use da_formats::action::Action;
use da_formats::character::{Character, ITEM_FRAME};
use da_formats::opcode::{conditions as c, instructions as i};
use da_formats::tile::flags;
use da_formats::zone_extras::hotspot_kind;
use da_formats::{GameData, GameKind};

/// The movement value of `CHAR` for a character that does not move.
const SITS: u16 = 4;
/// A machine of Yoda Stories, for example a gear wheel: only its frame changes.
const ANIMATION: u16 = 12;
/// An object goes only where this layer has a tile, and a character only where its tile
/// does not stop characters.
pub const FLOOR_LAYER: usize = 0;

/// The costs are in ticks, with an estimate for the danger.
const STEP: u32 = 1;
const ZONE_CHANGE: u32 = 11;
const EDGE: u32 = 3;
const BEHIND_A_CHARACTER: u32 = 12;
const NEAR_AN_ENEMY: u32 = 3;
const TELEPORTER: u32 = 8;

/// The walk directions, the straight ones first: they are better for a push and an attack.
pub const HEADINGS: [Heading; 8] = [
    Heading::UP,
    Heading::DOWN,
    Heading::LEFT,
    Heading::RIGHT,
    Heading::UP_LEFT,
    Heading::UP_RIGHT,
    Heading::DOWN_LEFT,
    Heading::DOWN_RIGHT,
];

/// A cell of a zone, and the world cell that counts as the current one there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub zone: u16,
    pub at: Position,
    pub map: Option<usize>,
}

/// The walks that did not work: the zone, the cell and the direction.
pub type Blocked = HashSet<(u16, Position, (i8, i8))>;

/// What brings the hero to the next spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Walk(Heading),
    /// Walks into an object whose script takes the hero away.
    Bump(Heading),
    /// The script of the cell takes the hero away.
    Stay,
    /// Walks against the object ahead with the push button.
    Push(Heading),
    /// Walks away from the object behind with the push button.
    Pull(Heading),
    /// Uses the item on the cell.
    Use {
        item: u16,
        at: Position,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Node {
    pub spot: Spot,
    pub cost: u32,
    from: Option<(usize, Move)>,
    back: Option<usize>,
}

/// What starts the script of a [`Passage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    Stand,
    Bump,
    Use(u16),
}

/// A cell whose script takes the hero to another cell: a raft, a rope, a trap door.
struct Passage {
    cell: Position,
    /// The script runs only when the hero is on this cell.
    from: Option<Position>,
    start: Start,
    to: u16,
    at: Position,
    /// The script turns on the hotspot at `at` before it moves the hero there.
    opens: bool,
}

/// The zones of the world as they are now.
pub struct Atlas<'a> {
    pub game: &'a GameData,
    pub world: &'a World,
    zones: HashMap<u16, Option<Cow<'a, ZoneState>>>,
    passages: HashMap<u16, Vec<Passage>>,
    rides: Rides,
}

/// Where a script of a zone brought the hero before: the zone and the number of the
/// script, then the zone and the cell. Scripts of more zones can work on one ride, as the
/// glider of zone 600.
pub type Rides = HashMap<(u16, usize), (u16, Position)>;

impl<'a> Atlas<'a> {
    pub fn new(game: &'a GameData, world: &'a World) -> Self {
        Self {
            game,
            world,
            zones: HashMap::new(),
            passages: HashMap::new(),
            rides: Rides::new(),
        }
    }

    pub fn with_rides(self, rides: Rides) -> Self {
        Self { rides, ..self }
    }

    fn load(&mut self, zone: u16) {
        if self.zones.contains_key(&zone) {
            return;
        }
        let state = self.world.zone_now(self.game, zone);
        self.put(zone, state);
    }

    /// Loads `zone` as it is after a door from `from`: a sector counter of 0 or more goes
    /// with the hero of Yoda Stories.
    fn load_behind(&mut self, from: u16, zone: u16) {
        if self.zones.contains_key(&zone) {
            return;
        }
        self.load(zone);
        let counter = self.zone(from).map_or(-1, |state| state.sector_counter);
        if self.world.yoda.is_some()
            && counter >= 0
            && zone != self.world.zone
            && let Some(state) = self.zone(zone)
            && state.sector_counter != counter
        {
            let mut state = state.clone();
            state.sector_counter = counter;
            self.replace(zone, state);
        }
    }

    fn put(&mut self, zone: u16, state: Option<Cow<'a, ZoneState>>) {
        self.zones.insert(zone, state);
        let passages = self.passages_of(zone);
        self.passages.insert(zone, passages);
    }

    /// Plans with `state` for `zone`.
    pub fn replace(&mut self, zone: u16, state: ZoneState) {
        self.put(zone, Some(Cow::Owned(state)));
    }

    /// `None` before [`Atlas::routes`] came to the zone.
    pub fn zone(&self, zone: u16) -> Option<&ZoneState> {
        self.zones.get(&zone)?.as_deref()
    }

    pub fn actions(&self, zone: u16) -> &'a [Action] {
        self.game.actions.get(&zone).map_or(&[], Vec::as_slice)
    }

    pub fn map(&self) -> Option<&'a WorldMap> {
        self.world.map.as_ref()
    }

    /// The cells of known zones where a bump takes the hero to `at` of `zone`: the zone, the
    /// bumped cell, and the only cell for the bump.
    pub fn bumps_to(
        &self,
        zone: u16,
        at: Position,
    ) -> impl Iterator<Item = (u16, Position, Option<Position>)> {
        self.passages.iter().flat_map(move |(&from, passages)| {
            passages
                .iter()
                .filter(move |passage| {
                    from != zone
                        && passage.start == Start::Bump
                        && (passage.to, passage.at) == (zone, at)
                })
                .map(move |passage| (from, passage.cell, passage.from))
        })
    }

    /// The conditions of `action` that `trigger` does not decide are true in `zone`, and
    /// the trigger is right. A condition on a random number can come true later, when the
    /// zone makes a new random number after its set-up.
    pub fn can_run(
        &self,
        action: &Action,
        trigger: &Trigger,
        zone: u16,
        map: Option<usize>,
    ) -> bool {
        let Some(state) = self.zone(zone) else {
            return false;
        };
        let place = Place {
            zone,
            state,
            cell: self
                .map()
                .zip(map)
                .map(|(world, index)| &world.cells[index]),
        };
        let known = state.set_up && !self.rolls_again(zone)
            || self.world.yoda.is_some() && !self.waits_for_roll(action, trigger, zone);
        action.conditions.iter().all(|condition| {
            // The way ends on that cell ([`hero_cell`]).
            condition.opcode == c::HERO_IS_AT
                || (!known && matches!(condition.opcode, c::RANDOM_ROLLED..=c::RANDOM_BELOW))
                || trigger.holds(condition, self.world, place)
        })
    }

    /// The cells where a script takes the hero away.
    pub fn leaves_at(&self, zone: u16) -> Vec<Position> {
        self.passages
            .get(&zone)
            .into_iter()
            .flatten()
            .filter(|passage| passage.start == Start::Stand)
            .map(|passage| passage.cell)
            .collect()
    }

    /// A hotspot of this kind takes the hero to another place.
    pub const fn takes_away(kind: u32) -> bool {
        matches!(
            kind,
            hotspot_kind::DOOR_IN
                | hotspot_kind::DOOR_OUT
                | hotspot_kind::TUNNEL_ENTRANCE
                | hotspot_kind::TUNNEL_EXIT
        )
    }

    /// The scripts of Yoda Stories also use the random number as a second counter. A new
    /// random number makes `action` run only when a roll of the zone can give it, and a
    /// script without a trigger does not wait for the hero.
    fn waits_for_roll(&self, action: &Action, trigger: &Trigger, zone: u16) -> bool {
        let most = self
            .actions(zone)
            .iter()
            .flat_map(|action| &action.instructions)
            .filter(|command| command.opcode == i::ROLL_RANDOM)
            .map(|command| command.arguments[0])
            .max()
            .unwrap_or(0);
        let set_up = self.zone(zone).is_some_and(|state| state.set_up);
        (!set_up || *trigger != Trigger::default())
            && (1..=most).any(|random| {
                action.conditions.iter().all(|condition| {
                    let wanted = condition.arguments[0];
                    match condition.opcode {
                        c::RANDOM_ABOVE => random > wanted,
                        c::RANDOM_IS => random == wanted,
                        c::RANDOM_BELOW => random < wanted,
                        _ => true,
                    }
                })
            })
    }

    fn rolls_again(&self, zone: u16) -> bool {
        let has = |commands: &[da_formats::action::Command], opcode: u16| {
            commands.iter().any(|command| command.opcode == opcode)
        };
        self.actions(zone).iter().any(|action| {
            has(&action.instructions, i::ROLL_RANDOM) && !has(&action.conditions, c::ZONE_SET_UP)
        })
    }

    fn passages_of(&self, zone: u16) -> Vec<Passage> {
        let Some(state) = self.zone(zone) else {
            return Vec::new();
        };
        let map = cell_of(self.world, zone, None);
        let links = self.links(zone, state, map);
        self.actions(zone)
            .iter()
            .enumerate()
            .filter(|(index, _)| state.actions_enabled.get(*index) == Some(&true))
            .filter_map(|(index, action)| {
                let ride = self.rides.get(&(zone, index)).copied();
                let (mover, (to, at)) = ride
                    .map(|place| (action, place))
                    .or_else(|| end_of_chain(&links, action, zone))?;
                let (trigger, cell, start) = self.start_of(action, map)?;
                self.can_run(action, &trigger, zone, map)
                    .then_some(Passage {
                        cell,
                        from: hero_cell(action),
                        start,
                        to,
                        at,
                        opens: self.opens_at(mover, to, at),
                    })
            })
            .collect()
    }

    /// The scripts of the zone that wait for a value, with the value.
    fn links(&self, zone: u16, state: &ZoneState, map: Option<usize>) -> Vec<(Mark, &'a Action)> {
        self.actions(zone)
            .iter()
            .zip(&state.actions_enabled)
            .filter(|(_, enabled)| **enabled)
            .filter_map(|(action, _)| Some((self.link(action, zone, map)?, action)))
            .collect()
    }

    /// `action` starts a chain of scripts that only takes the hero to another zone, as the
    /// lifts of zone 473.
    pub fn starts_ride(&self, action: &'a Action, zone: u16) -> bool {
        const BRINGS: [u16; 9] = [
            i::ENABLE_HOTSPOT,
            i::ENABLE_CHARACTER,
            i::WIN_GAME,
            i::ADD_ITEM,
            i::REMOVE_ITEM,
            i::TAKE_ITEM_AT,
            i::MARK_PUZZLE_SOLVED,
            i::SET_SECTOR_COUNTER,
            i::ADD_TO_SECTOR_COUNTER,
        ];
        let Some(state) = self.zone(zone).filter(|_| self.world.yoda.is_some()) else {
            return false;
        };
        let links = self.links(zone, state, cell_of(self.world, zone, None));
        let chain = chain_from(&links, action);
        chain.len() > 1
            && end_of_chain(&links, action, zone).is_some_and(|(_, (to, _))| to != zone)
            && uses_up_all(&links, &chain)
            && chain
                .iter()
                .flat_map(|action| &action.instructions)
                .all(|command| !BRINGS.contains(&command.opcode))
    }

    /// `action` boards the ship: the chain that it starts ends with the hero on a hotspot of
    /// the ship. Each side of the ship has such a script.
    pub fn boards_ship(&self, action: &'a Action, zone: u16) -> bool {
        let Some(state) = self.zone(zone).filter(|_| self.world.yoda.is_some()) else {
            return false;
        };
        let links = self.links(zone, state, cell_of(self.world, zone, None));
        end_of_chain(&links, action, zone).is_some_and(|(_, (to, at))| {
            to == zone
                && state.hotspots.iter().any(|hotspot| {
                    yoda::SHIP_KINDS.contains(&hotspot.kind)
                        && (usize::from(hotspot.x), usize::from(hotspot.y)) == (at.x, at.y)
                })
        })
    }

    /// `action` starts a chain of scripts that only talk or make a sound, as the locked
    /// doors of zone 474.
    pub fn only_talks(&self, action: &'a Action, zone: u16) -> bool {
        const TALK: [u16; 8] = [
            i::SET_COUNTER,
            i::SET_RANDOM,
            i::HERO_SAYS,
            i::CHARACTER_SAYS,
            i::PLAY_SOUND,
            i::REDRAW_CELL,
            i::UPDATE_SCREEN,
            i::WAIT,
        ];
        let Some(state) = self.zone(zone).filter(|_| self.world.yoda.is_some()) else {
            return false;
        };
        let talks = |action: &Action| {
            action
                .instructions
                .iter()
                .all(|command| TALK.contains(&command.opcode))
        };
        if !talks(action) {
            return false;
        }
        let links = self.links(zone, state, cell_of(self.world, zone, None));
        let chain = chain_from(&links, action);
        chain.len() > 1 && uses_up_all(&links, &chain) && chain.into_iter().all(talks)
    }

    /// `action` shuts (or `opens`) a way to another zone: it changes the object on the cell
    /// that the hero bumps to leave, as the button of a lift in zone 474.
    pub fn changes_way(&self, action: &Action, zone: u16, opens: bool) -> bool {
        let Some(state) = self.zone(zone).filter(|_| self.world.yoda.is_some()) else {
            return false;
        };
        action
            .instructions
            .iter()
            .filter(|command| command.opcode == i::PLACE_TILE)
            .any(|command| {
                let [x, y, layer, tile, _] = command.arguments;
                usize::try_from(layer).ok() == Some(OBJECT_LAYER)
                    && self
                        .actions(zone)
                        .iter()
                        .zip(&state.actions_enabled)
                        .filter(|(way, enabled)| {
                            **enabled
                                && way.conditions.iter().any(|condition| {
                                    let [bump_x, bump_y, object, ..] = condition.arguments;
                                    condition.opcode == c::BUMP_INTO
                                        && (bump_x, bump_y) == (x, y)
                                        && (object == tile) == opens
                                        && position(x, y).is_some_and(|at| {
                                            let now = state.tile(at, OBJECT_LAYER).map(i32::from);
                                            (now == Some(i32::from(object))) != opens
                                        })
                                })
                        })
                        .any(|(way, _)| {
                            moves_hero_to(way, zone).is_some_and(|(to, _)| to != zone)
                                || self.starts_ride(way, zone)
                        })
            })
    }

    /// The zones where Yoda Stories ends: the goal zone and the zones behind its doors.
    pub fn last_zones(&self) -> BTreeSet<u16> {
        const GOAL: u16 = 10;
        let mut zones = BTreeSet::new();
        let cells = self
            .map()
            .filter(|_| self.world.yoda.is_some())
            .map_or(&[][..], |map| &map.cells[..]);
        let mut open: Vec<u16> = (cells.iter())
            .filter(|cell| cell.kind == Some(GOAL))
            .filter_map(|cell| cell.zone)
            .collect();
        while let Some(zone) = open.pop() {
            if zones.insert(zone)
                && let Some(state) = self.zone(zone)
            {
                let doors = state
                    .hotspots
                    .iter()
                    .filter(|hotspot| hotspot.kind == hotspot_kind::DOOR_IN);
                open.extend(doors.filter_map(|door| door.argument));
            }
        }
        zones
    }

    pub fn count(&self, item: u16) -> usize {
        let items = &self.world.inventory;
        items.iter().filter(|&&held| held == item).count()
    }

    /// An enabled script of `zone` wants `item`.
    pub fn uses_item(&self, zone: u16, item: u16) -> bool {
        self.zone(zone).is_some_and(|state| {
            self.actions(zone)
                .iter()
                .zip(&state.actions_enabled)
                .filter(|(_, enabled)| **enabled)
                .any(|(action, _)| {
                    self.item_use(action, None)
                        .is_some_and(|(it, _)| it == item)
                })
        })
    }

    /// The script `action` of `zone` puts an object back on a cell that the script `last`
    /// made free, as the second press on the switch of zone 46.
    pub fn undoes(&self, zone: u16, action: usize, last: usize) -> bool {
        let actions = self.actions(zone);
        let Some((action, last)) = actions.get(action).zip(actions.get(last)) else {
            return false;
        };
        let object_layer = i16::try_from(OBJECT_LAYER).unwrap_or(-1);
        let cells = |action: &Action, opcode: u16| -> Vec<(i16, i16)> {
            action
                .instructions
                .iter()
                .filter(|command| command.opcode == opcode && command.arguments[2] == object_layer)
                .map(|command| (command.arguments[0], command.arguments[1]))
                .collect()
        };
        let free = cells(last, i::REMOVE_TILE);
        cells(action, i::PLACE_TILE)
            .iter()
            .any(|cell| free.contains(cell))
    }

    /// `action` takes the hero to a zone that looks different for each cell where he
    /// arrives, as the room of zone 368 with its two doors.
    pub fn chooses_room(&self, action: &Action, zone: u16) -> bool {
        let Some((to, _)) = moves_hero_to(action, zone).filter(|&(to, _)| to != zone) else {
            return false;
        };
        let arrivals: HashSet<[i16; 2]> = self
            .actions(to)
            .iter()
            .filter(|entry| {
                let has = |opcode: u16| {
                    entry
                        .conditions
                        .iter()
                        .any(|condition| condition.opcode == opcode)
                };
                has(c::AFTER_ZONE_CHANGE) && has(c::HERO_IS_AT)
            })
            .flat_map(|entry| &entry.conditions)
            .filter(|condition| condition.opcode == c::HERO_IS_AT)
            .map(|condition| [condition.arguments[0], condition.arguments[1]])
            .collect();
        self.world.yoda.is_some() && arrivals.len() > 1
    }

    /// `action` takes the hero to a room only once, as Boba Fett in zone 377: the hero must
    /// go before he leaves the zone another way.
    pub fn opens_once(&self, action: &Action, zone: u16) -> bool {
        action
            .instructions
            .iter()
            .any(|command| command.opcode == i::DISABLE_ACTION)
            && self.chooses_room(action, zone)
    }

    pub fn opens_way(&self, key: Key) -> bool {
        let Key::Script { zone, action } = key else {
            return false;
        };
        self.actions(zone)
            .get(action)
            .is_some_and(|action| self.changes_way(action, zone, true))
    }

    /// What starts `action`, when it has no trigger and nothing else stops it.
    fn link(&self, action: &Action, zone: u16, map: Option<usize>) -> Option<Mark> {
        let (index, mark) =
            action
                .conditions
                .iter()
                .enumerate()
                .find_map(|(index, condition)| {
                    let memory = match condition.opcode {
                        c::COUNTER_IS => Memory::Counter,
                        c::RANDOM_IS => Memory::Random,
                        c::SECTOR_COUNTER_IS => Memory::SectorCounter,
                        _ => return None,
                    };
                    Some((index, (memory, condition.arguments[0])))
                })?;
        let mut rest = Action {
            conditions: action.conditions.clone(),
            instructions: Vec::new(),
        };
        rest.conditions.remove(index);
        (cell_trigger(action).is_none()
            && self.item_use(action, map).is_none()
            && self.can_run(&rest, &Trigger::default(), zone, map))
        .then_some(mark)
    }

    /// What the hero does to start `action`.
    fn start_of(&self, action: &Action, map: Option<usize>) -> Option<(Trigger, Position, Start)> {
        if let Some((item, cell)) = self.item_use(action, map) {
            let trigger = Trigger {
                used_item: Some((cell, item)),
                ..Trigger::default()
            };
            return Some((trigger, cell, Start::Use(item)));
        }
        let (trigger, cell, bump) = trigger_at(action)?;
        let start = if bump { Start::Bump } else { Start::Stand };
        Some((trigger, cell, start))
    }

    /// The item and the cell of a "use item on" condition, when the hero has the item.
    pub fn item_use(&self, action: &Action, map: Option<usize>) -> Option<(u16, Position)> {
        let condition = action
            .conditions
            .iter()
            .find(|condition| condition.opcode == c::USE_ITEM_ON)?;
        let [x, y, _, _, item] = condition.arguments;
        let wanted = if item == -1 {
            let (world, index) = self.map().zip(map)?;
            world.cells[index].needed_item
        } else {
            u16::try_from(item).ok()
        };
        let inventory = &self.world.inventory;
        let item = match wanted {
            Some(item) => *inventory.iter().find(|&&held| held == item)?,
            None => *inventory.iter().find(|&&held| self.spare(held))?,
        };
        Some((item, position(x, y)?))
    }

    /// The weapon of `item`, when a script sees it only in a swing: the scripts of Yoda
    /// Stories do not see a drop of a weapon.
    pub fn swung_weapon(&self, item: u16) -> Option<&'a Character> {
        self.world.yoda.as_ref()?;
        self.tile_has(item, flags::WEAPON)
            .then(|| {
                self.game
                    .characters
                    .values()
                    .find(|character| character.frames[ITEM_FRAME] == Some(item))
            })
            .flatten()
    }

    /// No puzzle needs the item: a script that takes any item can have it. A weapon or a
    /// healing item is not spare.
    fn spare(&self, item: u16) -> bool {
        let cells = self.map().map_or(&[][..], |map| &map.cells[..]);
        let needed_by_cell = cells
            .iter()
            .any(|cell| !cell.solved && cell.needed_item == Some(item));
        let needed_by_script = cells
            .iter()
            .filter_map(|cell| cell.zone)
            .flat_map(|zone| self.actions(zone))
            .flat_map(|action| &action.conditions)
            .any(|condition| {
                matches!(condition.opcode, c::USE_ITEM_ON | c::HAS_ITEM)
                    && condition
                        .arguments
                        .contains(&i16::try_from(item).unwrap_or(-1))
            });
        let gives_hints = self.world.yoda.is_some() && item == yoda::HINT_ITEM;
        !needed_by_cell
            && !needed_by_script
            && !gives_hints
            && !self.tile_has(item, flags::WEAPON | flags::HEALING)
    }

    /// The shortest ways from the hero to all cells that he can reach.
    pub fn routes(&mut self, blocked: &Blocked) -> Routes {
        let start = Spot {
            zone: self.world.zone,
            at: self.world.hero.position,
            map: self.map().map(|map| map.current.index()),
        };
        let mut doors: Vec<(u16, Position, Option<usize>)> = Vec::new();
        let mut back = None;
        for (zone, at) in self.world.doors_back() {
            doors.push((zone, at, back));
            back = Some(doors.len() - 1);
        }
        self.search(Search::new(doors), start, back, None, blocked)
    }

    /// The ways from the hero in his zone only, and one step out of it.
    pub fn routes_here(&mut self) -> Routes {
        let start = Spot {
            zone: self.world.zone,
            at: self.world.hero.position,
            map: self.map().map(|map| map.current.index()),
        };
        self.search(
            Search::new(Vec::new()),
            start,
            None,
            Some(start.zone),
            &HashSet::new(),
        )
    }

    /// The ways from `start` in its zone only, and one step out of it. `start` is a node of
    /// `routes` or another cell of the same visit of the zone.
    pub fn routes_in_zone(&mut self, routes: &Routes, node: Node, at: Position) -> Routes {
        let start = Spot { at, ..node.spot };
        let search = Search::new(routes.doors.clone());
        self.search(search, start, node.back, Some(start.zone), &HashSet::new())
    }

    fn search(
        &mut self,
        mut search: Search,
        start: Spot,
        back: Option<usize>,
        only: Option<u16>,
        blocked: &Blocked,
    ) -> Routes {
        self.load(start.zone);
        search.add(start, back, 0, None);
        while let Some(Reverse((cost, index))) = search.open.pop() {
            let node = search.routes.nodes[index];
            if node.cost < cost || only.is_some_and(|zone| zone != node.spot.zone) {
                continue;
            }
            self.expand(&mut search, index, blocked);
        }
        let mut nearest: BTreeMap<u16, usize> = BTreeMap::new();
        let nodes = &search.routes.nodes;
        for (index, node) in nodes.iter().enumerate() {
            let best = nearest.entry(node.spot.zone).or_insert(index);
            if node.cost < nodes[*best].cost {
                *best = index;
            }
        }
        search.routes.nearest = nearest;
        search.routes
    }

    fn expand(&mut self, search: &mut Search, index: usize, blocked: &Blocked) {
        let node = search.routes.nodes[index];
        let Spot { zone, at, map } = node.spot;
        self.load(zone);
        // The ship takes the hero away: a way ends on it.
        if node.from.is_some() && self.ship_at(zone, at) {
            return;
        }
        let passages: Vec<(Start, Position, u16, Position, bool)> = self.passages[&zone]
            .iter()
            .filter(|passage| passage.from.is_none_or(|from| from == at))
            .map(|passage| {
                let Passage {
                    from: _,
                    cell,
                    start,
                    to,
                    at,
                    opens,
                } = *passage;
                (start, cell, to, at, opens)
            })
            .collect();
        for &(start, cell, to, arrival, opens) in &passages {
            let step = match start {
                Start::Stand if cell == at => Move::Stay,
                Start::Use(item) if next_to(cell, at) => Move::Use { item, at: cell },
                _ => continue,
            };
            let spot = self.after_script(zone, (to, arrival, opens), map);
            search.add(
                spot,
                node.back,
                node.cost + ZONE_CHANGE,
                Some((index, step)),
            );
            if start == Start::Stand {
                return;
            }
        }
        for heading in HEADINGS {
            if blocked.contains(&(zone, at, (heading.dx, heading.dy))) {
                continue;
            }
            let Some(ahead) = heading.from(at).filter(|target| {
                self.zone(zone)
                    .is_some_and(|state| state.zone.cell(target.x, target.y).is_some())
            }) else {
                if let Some(spot) = self.over_edge(node.spot, heading) {
                    search.add(
                        spot,
                        node.back,
                        node.cost + EDGE,
                        Some((index, Move::Walk(heading))),
                    );
                }
                continue;
            };
            if let Some(&(_, _, to, arrival, opens)) = passages
                .iter()
                .find(|(start, cell, ..)| *start == Start::Bump && *cell == ahead)
            {
                let spot = self.after_script(zone, (to, arrival, opens), map);
                let bump = Some((index, Move::Bump(heading)));
                search.add(spot, node.back, node.cost + ZONE_CHANGE, bump);
                continue;
            }
            self.enter_cell(search, index, node, heading, ahead);
        }
    }

    fn enter_cell(
        &mut self,
        search: &mut Search,
        index: usize,
        node: Node,
        heading: Heading,
        target: Position,
    ) {
        let Spot { zone, map, .. } = node.spot;
        let walk = Some((index, Move::Walk(heading)));
        let Some(state) = self.zone(zone) else {
            return;
        };
        let mut cost = node.cost + STEP;
        if state.tile(target, OBJECT_LAYER).is_some() {
            if !self.walks_away(state, target) {
                return;
            }
            cost += BEHIND_A_CHARACTER;
        }
        if zone == self.world.zone && enemy_near(state, target) {
            cost += NEAR_AN_ENEMY;
        }
        let found = state.hotspot_at(target).copied();
        if self.world.yoda.is_some()
            && found.is_some_and(|hotspot| yoda::hero_stays_out_of(hotspot.kind))
        {
            return;
        }
        let plain = Spot {
            at: target,
            ..node.spot
        };
        match found.map(|hotspot| (hotspot.kind, hotspot.argument)) {
            Some((
                kind @ (hotspot_kind::TUNNEL_ENTRANCE | hotspot_kind::TUNNEL_EXIT),
                Some(to),
            )) => {
                let spot = self.tunnel(kind, to, map);
                search.add(
                    spot.unwrap_or(plain),
                    node.back,
                    cost + if spot.is_some() { ZONE_CHANGE } else { 0 },
                    walk,
                );
            }
            Some((hotspot_kind::DOOR_IN, Some(to))) => {
                self.load_behind(zone, to);
                let arrival = self.zone(to).and_then(|state| state.arrival(self.game));
                let Some(cell) = arrival else {
                    search.add(plain, node.back, cost, walk);
                    return;
                };
                search.routes.doors.push((zone, target, node.back));
                let back = Some(search.routes.doors.len() - 1);
                let spot = Spot {
                    zone: to,
                    at: cell,
                    map: cell_of(self.world, to, map),
                };
                search.add(spot, back, cost + ZONE_CHANGE, walk);
            }
            Some((hotspot_kind::DOOR_OUT, argument))
                if node.back.is_some() || argument.is_some() =>
            {
                // A script took the hero into the room: the exit still has the zone of the
                // last visit through the door.
                let last_visit = || {
                    let to = argument?;
                    Some((to, self.world.zone_now(self.game, to)?.door, None))
                };
                let Some((to, cell, back)) = node
                    .back
                    .and_then(|back| search.routes.doors.get(back).copied())
                    .or_else(last_visit)
                else {
                    return;
                };
                self.load_behind(zone, to);
                let spot = Spot {
                    zone: to,
                    at: cell,
                    map: cell_of(self.world, to, map),
                };
                search.add(spot, back, cost + ZONE_CHANGE, walk);
            }
            Some((hotspot_kind::TELEPORTER, _)) => {
                search.add(plain, node.back, cost + TELEPORTER, walk);
            }
            _ => search.add(plain, node.back, cost, walk),
        }
    }

    /// An enabled ship hotspot of Yoda Stories is on the cell.
    fn ship_at(&self, zone: u16, at: Position) -> bool {
        self.world.yoda.is_some()
            && self
                .zone(zone)
                .and_then(|state| state.hotspot_at(at))
                .is_some_and(|hotspot| yoda::SHIP_KINDS.contains(&hotspot.kind))
    }

    /// Where the hero is after a script of `from` put him on a cell of `to`: a tunnel there
    /// takes him on.
    fn after_script(
        &mut self,
        from: u16,
        (to, at, opens): (u16, Position, bool),
        map: Option<usize>,
    ) -> Spot {
        let map = if to == from {
            map
        } else {
            cell_of(self.world, to, map)
        };
        self.load_behind(from, to);
        let tunnel = self
            .zone(to)
            .and_then(|state| {
                if opens {
                    state.hotspots.iter().find(|hotspot| {
                        (usize::from(hotspot.x), usize::from(hotspot.y)) == (at.x, at.y)
                    })
                } else {
                    state.hotspot_at(at)
                }
            })
            .filter(|hotspot| {
                matches!(
                    hotspot.kind,
                    hotspot_kind::TUNNEL_ENTRANCE | hotspot_kind::TUNNEL_EXIT
                )
            })
            .and_then(|hotspot| Some((hotspot.kind, hotspot.argument?)));
        tunnel
            .and_then(|(kind, to)| self.tunnel(kind, to, map))
            .unwrap_or(Spot { zone: to, at, map })
    }

    /// Whether `action` turns on a hotspot of zone `to` at `at`.
    fn opens_at(&self, action: &Action, to: u16, at: Position) -> bool {
        let Some(state) = self.zone(to) else {
            return false;
        };
        action
            .instructions
            .iter()
            .filter(|command| command.opcode == i::ENABLE_HOTSPOT)
            .filter_map(|command| usize::try_from(command.arguments[0]).ok())
            .filter_map(|index| state.hotspots.get(index))
            .any(|hotspot| (usize::from(hotspot.x), usize::from(hotspot.y)) == (at.x, at.y))
    }

    /// The cell where the entry script of a zone leaves the hero.
    fn entry_script(&self, zone: u16, map: Option<usize>) -> Option<Position> {
        let entered = Trigger {
            after_zone_change: true,
            ..Trigger::default()
        };
        let enabled = &self.zone(zone)?.actions_enabled;
        self.actions(zone)
            .iter()
            .zip(enabled)
            .filter(|(action, enabled)| {
                **enabled
                    && action
                        .conditions
                        .iter()
                        .any(|condition| condition.opcode == c::AFTER_ZONE_CHANGE)
            })
            .filter(|(action, _)| self.can_run(action, &entered, zone, map))
            .find_map(|(action, _)| moves_hero_to(action, zone))
            .filter(|&(to, _)| to == zone)
            .map(|(_, at)| at)
    }

    fn tunnel(&mut self, kind: u32, to: u16, map: Option<usize>) -> Option<Spot> {
        if !self.map()?.cells.iter().any(|cell| cell.zone == Some(to)) {
            return None;
        }
        let exit = if kind == hotspot_kind::TUNNEL_ENTRANCE {
            hotspot_kind::TUNNEL_EXIT
        } else {
            hotspot_kind::TUNNEL_ENTRANCE
        };
        self.load(to);
        let hotspot = self
            .zone(to)?
            .hotspots
            .iter()
            .find(|hotspot| hotspot.kind == exit)?;
        let exit = Position {
            x: usize::from(hotspot.x),
            y: usize::from(hotspot.y),
        };
        let map = cell_of(self.world, to, map);
        Some(Spot {
            zone: to,
            at: self.entry_script(to, map).unwrap_or(exit),
            map,
        })
    }

    fn over_edge(&mut self, spot: Spot, heading: Heading) -> Option<Spot> {
        let state = self.zone(spot.zone)?;
        if state.zone.kind == ROOM_KIND {
            return None;
        }
        let current = spot.map?;
        let (dx, dy) = (isize::from(heading.dx), isize::from(heading.dy));
        let x = spot.at.x.checked_add_signed(dx);
        let y = spot.at.y.checked_add_signed(dy);
        let inside_x = x.filter(|&x| x < state.zone.width);
        let inside_y = y.filter(|&y| y < state.zone.height);
        let (across, down) = match (inside_x, inside_y) {
            (Some(_), None) => (0, dy),
            (None, Some(_)) => (dx, 0),
            _ => return None,
        };
        let next = Point {
            x: (current % SIDE).checked_add_signed(across)?,
            y: (current / SIDE).checked_add_signed(down)?,
        };
        if next.x >= SIDE || next.y >= SIDE {
            return None;
        }
        debug_assert!(next.index() < CELLS);
        let zone = self.map()?.cells[next.index()].zone?;
        self.load(zone);
        let target = self.zone(zone)?;
        let at = Position {
            x: match across {
                -1 => target.zone.width.checked_sub(1)?,
                1 => 0,
                _ => inside_x?,
            },
            y: match down {
                -1 => target.zone.height.checked_sub(1)?,
                1 => 0,
                _ => inside_y?,
            },
        };
        target.tile(at, OBJECT_LAYER).is_none().then_some(Spot {
            zone,
            at,
            map: Some(next.index()),
        })
    }

    /// A character that moves stands on the cell, or his shot is there. The shot of a zone
    /// that the hero left in the meantime stays until he comes back.
    pub fn walks_away(&self, state: &ZoneState, cell: Position) -> bool {
        state.characters.iter().any(|placed| {
            let shot = placed.shot;
            let shoots = shot.ticks > 0 && (shot.dx, shot.dy) != (0, 0) && shot.position == cell;
            (placed.position == cell || shoots)
                && placed.enabled
                && placed.character.is_some()
                && !sits(self.game, state, placed)
        })
    }

    pub fn tile_has(&self, tile: u16, flag: u32) -> bool {
        self.game
            .tiles
            .get(usize::from(tile))
            .is_some_and(|tile| tile.flags & flag != 0)
    }

    /// The tile blocks the hero, and the hero can push it.
    pub fn pushable(&self, tile: u16) -> bool {
        self.tile_has(tile, flags::PUSHABLE)
    }
}

struct Search {
    routes: Routes,
    open: BinaryHeap<Reverse<(u32, usize)>>,
}

impl Search {
    fn new(doors: Vec<(u16, Position, Option<usize>)>) -> Self {
        Self {
            routes: Routes {
                nodes: Vec::new(),
                of_spot: HashMap::new(),
                nearest: BTreeMap::new(),
                doors,
            },
            open: BinaryHeap::new(),
        }
    }

    fn add(&mut self, spot: Spot, back: Option<usize>, cost: u32, from: Option<(usize, Move)>) {
        let key = (spot.zone, spot.at.x, spot.at.y);
        let node = Node {
            spot,
            cost,
            from,
            back,
        };
        let index = match self.routes.of_spot.get(&key) {
            Some(&index) if self.routes.nodes[index].cost <= cost => return,
            Some(&index) => {
                self.routes.nodes[index] = node;
                index
            }
            None => {
                self.routes.nodes.push(node);
                let index = self.routes.nodes.len() - 1;
                self.routes.of_spot.insert(key, index);
                index
            }
        };
        self.open.push(Reverse((cost, index)));
    }
}

/// The result of [`Atlas::routes`].
pub struct Routes {
    nodes: Vec<Node>,
    of_spot: HashMap<(u16, usize, usize), usize>,
    nearest: BTreeMap<u16, usize>,
    /// The doors behind the hero: the zone, the cell, and the door before it.
    doors: Vec<(u16, Position, Option<usize>)>,
}

impl Routes {
    pub fn node(&self, zone: u16, at: Position) -> Option<(usize, Node)> {
        let index = *self.of_spot.get(&(zone, at.x, at.y))?;
        Some((index, self.nodes[index]))
    }

    /// The zones in which the hero can stand.
    pub fn zones(&self) -> impl Iterator<Item = u16> + use<'_> {
        self.nearest.keys().copied()
    }

    /// The nearest cell of the zone.
    pub fn nearest(&self, zone: u16) -> Option<(usize, Node)> {
        let index = *self.nearest.get(&zone)?;
        Some((index, self.nodes[index]))
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn spot(&self, node: usize) -> Spot {
        self.nodes[node].spot
    }

    /// The last move to the node goes from another zone into its zone.
    pub fn comes_from_other_zone(&self, node: usize) -> bool {
        let zone = self.nodes[node].spot.zone;
        self.nodes[node]
            .from
            .is_some_and(|(before, _)| self.nodes[before].spot.zone != zone)
    }

    /// The moves from the hero to the node, each with the spot where it starts.
    pub fn way(&self, node: usize) -> Vec<(Spot, Move)> {
        let mut way = Vec::new();
        let mut at = node;
        while let Some((before, step)) = self.nodes[at].from {
            way.push((self.nodes[before].spot, step));
            at = before;
        }
        way.reverse();
        way
    }
}

pub fn position(x: i16, y: i16) -> Option<Position> {
    Some(Position {
        x: usize::try_from(x).ok()?,
        y: usize::try_from(y).ok()?,
    })
}

/// The trigger that the cell conditions of `action` ask for: the cell, and whether the hero
/// bumps into it (else he stands on it). `None` for other triggers.
pub fn trigger_at(action: &Action) -> Option<(Trigger, Position, bool)> {
    cell_trigger(action).or_else(|| Some((Trigger::default(), hero_cell(action)?, false)))
}

/// The cell where the hero must be for `action`: a condition of Yoda Stories, next to a
/// trigger or alone.
pub fn hero_cell(action: &Action) -> Option<Position> {
    let condition = action
        .conditions
        .iter()
        .find(|condition| condition.opcode == c::HERO_IS_AT)?;
    position(condition.arguments[0], condition.arguments[1])
}

/// [`trigger_at`] without the condition of [`hero_cell`].
fn cell_trigger(action: &Action) -> Option<(Trigger, Position, bool)> {
    action.conditions.iter().find_map(|condition| {
        let [x, y, ..] = condition.arguments;
        let cell = position(x, y)?;
        match condition.opcode {
            c::STANDING_ON => Some((
                Trigger {
                    standing: Some(cell),
                    ..Trigger::default()
                },
                cell,
                false,
            )),
            c::BUMP_INTO => Some((
                Trigger {
                    bumped: Some(cell),
                    ..Trigger::default()
                },
                cell,
                true,
            )),
            _ => None,
        }
    })
}

/// The character never leaves its cell: it does not move, or no cell next to it takes a
/// character, as a spider between walls on the only way to a door.
pub fn sits(game: &GameData, state: &ZoneState, placed: &PlacedCharacter) -> bool {
    let movement = movement(game, placed);
    let is_machine = game.kind == GameKind::Yoda && movement == Some(ANIMATION);
    is_machine
        || movement == Some(SITS)
        || HEADINGS.into_iter().all(|heading| {
            heading
                .from(placed.position)
                .is_none_or(|next| !takes_character(game, state, next))
        })
}

/// A character can move onto the cell (`characters.rs` of the engine): its object layer is
/// empty or holds another character, and its floor does not stop characters.
fn takes_character(game: &GameData, state: &ZoneState, at: Position) -> bool {
    let floor_allows = state.tile(at, FLOOR_LAYER).is_some_and(|floor| {
        game.tiles
            .get(usize::from(floor))
            .is_some_and(|floor| !floor.has(flags::STOPS_CHARACTERS))
    });
    let other = |placed: &PlacedCharacter| placed.enabled && placed.position == at;
    floor_allows && (state.tile(at, OBJECT_LAYER).is_none() || state.characters.iter().any(other))
}

fn movement(game: &GameData, placed: &PlacedCharacter) -> Option<u16> {
    placed
        .character
        .and_then(|number| game.characters.get(&number))
        .map(|character| character.movement)
}

fn next_to(a: Position, b: Position) -> bool {
    a.x.abs_diff(b.x) <= 1 && a.y.abs_diff(b.y) <= 1
}

/// The action moves the hero only next to the cell that he bumps, so he stays near where
/// he was: as the bars of Marcus's cell, which move away with the hero behind them.
pub fn stays_at_bump(action: &Action) -> bool {
    let changes_zone = action
        .instructions
        .iter()
        .any(|command| command.opcode == i::CHANGE_ZONE);
    !changes_zone
        && moves_hero_to(action, 0)
            .zip(trigger_at(action))
            .is_some_and(|((_, to), (_, cell, bump))| bump && next_to(to, cell))
}

/// Where the scripts of a zone keep what they do next. The scripts of Yoda Stories use
/// the random number and the counter of the sector as the counter of the zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Memory {
    Counter,
    Random,
    SectorCounter,
}

type Mark = (Memory, i16);

/// The values that `action` leaves behind.
fn marks_after(action: &Action) -> Vec<Mark> {
    [
        (i::SET_COUNTER, Memory::Counter),
        (i::SET_RANDOM, Memory::Random),
        (i::SET_SECTOR_COUNTER, Memory::SectorCounter),
    ]
    .into_iter()
    .filter_map(|(opcode, memory)| {
        let set = action
            .instructions
            .iter()
            .rfind(|command| command.opcode == opcode)?;
        Some((memory, set.arguments[0]))
    })
    .collect()
}

/// The scripts that run after each other when `first` starts. A script sets a value, and
/// the scripts of `links` that wait for it run then: the blimp of the Barón Von Blimp, the
/// shuttle of zone 466, the ladder of zone 393.
fn chain_from<'a>(links: &[(Mark, &'a Action)], first: &'a Action) -> Vec<&'a Action> {
    let mut seen = HashSet::new();
    let mut open = VecDeque::from([first]);
    let mut chain = Vec::new();
    while let Some(action) = open.pop_front() {
        chain.push(action);
        for mark in marks_after(action) {
            if seen.insert(mark) {
                let waiting = links.iter().filter(|(wanted, _)| *wanted == mark);
                open.extend(waiting.map(|(_, action)| *action));
            }
        }
    }
    chain
}

/// The last script that moves the hero in the chain that `first` starts, and where the
/// hero is after it.
/// Each value that the scripts of `chain` set starts another script. A value that stays can
/// be the progress of a talk, as at the door of zone 119.
fn uses_up_all(links: &[(Mark, &Action)], chain: &[&Action]) -> bool {
    chain
        .iter()
        .flat_map(|action| marks_after(action))
        .all(|mark| mark.1 == 0 || links.iter().any(|(wanted, _)| *wanted == mark))
}

fn end_of_chain<'a>(
    links: &[(Mark, &'a Action)],
    first: &'a Action,
    zone: u16,
) -> Option<(&'a Action, (u16, Position))> {
    let moves: Vec<(&Action, (u16, Position))> = chain_from(links, first)
        .into_iter()
        .filter_map(|action| Some((action, moves_hero_to(action, zone)?)))
        .collect();
    moves
        .iter()
        .find(|(_, place)| place.0 != zone)
        .or(moves.last())
        .copied()
}

/// Where the instructions of `action` in `zone` leave the hero, when they move him.
pub fn moves_hero_to(action: &Action, zone: u16) -> Option<(u16, Position)> {
    let last = |opcode: u16| {
        action
            .instructions
            .iter()
            .rfind(|command| command.opcode == opcode)
            .map(|command| command.arguments)
    };
    if let Some([to, x, y, ..]) = last(i::CHANGE_ZONE) {
        return Some((u16::try_from(to).ok()?, position(x, y)?));
    }
    let (x, y) = action
        .instructions
        .iter()
        .rev()
        .find_map(|command| match command.opcode {
            i::MOVE_HERO => Some((command.arguments[0], command.arguments[1])),
            i::WALK_HERO => Some((command.arguments[2], command.arguments[3])),
            _ => None,
        })?;
    Some((zone, position(x, y)?))
}

/// The world cell that becomes current after a door into `zone`: the one with the zone in
/// the last row that has it, else the cell of before.
fn cell_of(world: &World, zone: u16, before: Option<usize>) -> Option<usize> {
    let map = world.map.as_ref()?;
    (0..SIDE)
        .rev()
        .find_map(|y| {
            (0..SIDE)
                .map(|x| Point { x, y }.index())
                .find(|&index| map.cells[index].zone == Some(zone))
        })
        .or(before)
        .or_else(|| Some(map.current.index()))
}

fn enemy_near(state: &ZoneState, cell: Position) -> bool {
    state.characters.iter().any(|placed| {
        placed.enabled
            && placed.character.is_some()
            && placed.position.x.abs_diff(cell.x) <= 1
            && placed.position.y.abs_diff(cell.y) <= 1
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use da_formats::action::Command;

    use super::*;

    pub(crate) fn command(opcode: u16, arguments: &[i16]) -> Command {
        let mut all = [0; 5];
        all[..arguments.len()].copy_from_slice(arguments);
        Command {
            opcode,
            arguments: all,
            text: String::new(),
        }
    }

    fn bump_then(instructions: Vec<Command>) -> Action {
        Action {
            conditions: vec![command(c::BUMP_INTO, &[7, 3, 1002])],
            instructions,
        }
    }

    #[test]
    fn a_bump_that_keeps_the_hero_next_to_the_bumped_cell_is_not_a_way() {
        let bars = bump_then(vec![command(i::MOVE_HERO, &[7, 4])]);
        assert!(stays_at_bump(&bars));
        let boat = bump_then(vec![command(i::MOVE_HERO, &[8, 1])]);
        assert!(!stays_at_bump(&boat));
        let door = bump_then(vec![
            command(i::MOVE_HERO, &[7, 4]),
            command(i::CHANGE_ZONE, &[5, 1, 1]),
        ]);
        assert!(!stays_at_bump(&door));
        let switch = Action {
            conditions: vec![command(c::STANDING_ON, &[7, 3, 1053])],
            instructions: vec![command(i::MOVE_HERO, &[7, 4])],
        };
        assert!(!stays_at_bump(&switch));
    }

    /// The bump on the wall at (2, 1) sets the counter, and a script without a trigger
    /// takes the hero to zone 1, as the blimp of zone 200.
    fn blimp_game(with_bump: bool) -> GameData {
        let mut game = da_engine::test_game::game();
        game.hotspots.insert(0, Vec::new());
        let fly = Action {
            conditions: vec![command(c::COUNTER_IS, &[1])],
            instructions: vec![command(i::CHANGE_ZONE, &[1, 1, 1])],
        };
        let board = Action {
            conditions: vec![command(c::BUMP_INTO, &[2, 1, 1])],
            instructions: vec![command(i::SET_COUNTER, &[1])],
        };
        let actions = if with_bump {
            vec![fly, board]
        } else {
            vec![fly]
        };
        game.actions.insert(0, actions);
        game
    }

    /// The jeep of zone 300 turns on its tunnel hotspot and then moves the hero onto it.
    #[test]
    fn a_script_that_turns_on_the_hotspot_at_its_end_opens_it() {
        let game = da_engine::test_game::game();
        let world = World::new(&game, 0).unwrap();
        let mut atlas = Atlas::new(&game, &world);
        atlas.load(0);
        let end = Position { x: 2, y: 1 };
        let drive = |hotspot: i16| Action {
            conditions: Vec::new(),
            instructions: vec![
                command(i::ENABLE_HOTSPOT, &[hotspot]),
                command(i::MOVE_HERO, &[2, 1]),
            ],
        };
        assert!(atlas.opens_at(&drive(1), 0, end));
        assert!(!atlas.opens_at(&drive(0), 0, end));
    }

    #[test]
    fn a_bump_that_starts_a_script_without_a_trigger_is_a_way() {
        let flown = Position { x: 1, y: 1 };
        for (with_bump, way) in [(true, true), (false, false)] {
            let game = blimp_game(with_bump);
            let world = World::new(&game, 0).unwrap();
            let routes = Atlas::new(&game, &world).routes(&Blocked::new());
            assert_eq!(
                routes.node(1, flown).is_some(),
                way,
                "with the bump: {with_bump}"
            );
        }
    }

    /// The bump sets the counter, one script counts on, and the next one moves the hero.
    #[test]
    fn a_chain_of_three_scripts_is_a_way() {
        let mut game = blimp_game(true);
        let count_on = Action {
            conditions: vec![command(c::COUNTER_IS, &[1])],
            instructions: vec![command(i::SET_COUNTER, &[2])],
        };
        let actions = game.actions.get_mut(&0).unwrap();
        actions[0].conditions = vec![command(c::COUNTER_IS, &[2])];
        actions.push(count_on);
        let world = World::new(&game, 0).unwrap();
        let routes = Atlas::new(&game, &world).routes(&Blocked::new());
        assert!(routes.node(1, Position { x: 1, y: 1 }).is_some());
    }

    /// Zone 0 is 3 × 3, with a wandering enemy at (1, 1) and walls on all other cells.
    #[test]
    fn a_wandering_enemy_that_walls_close_in_sits() {
        use da_engine::test_game::{FLOOR, WALL};
        use da_formats::character::CharacterKind;
        use da_formats::tile::Tile;
        use da_formats::zone_extras::{CharacterPlacement, ZoneExtras};

        let mut game = da_engine::test_game::game();
        let mut spider = game.characters[&0].clone();
        spider.kind = CharacterKind::Enemy;
        spider.movement = 3;
        game.characters.insert(1, spider);
        game.zone_extras = vec![ZoneExtras {
            characters: vec![CharacterPlacement {
                character: 1,
                x: 1,
                y: 1,
                ..CharacterPlacement::default()
            }],
            ..ZoneExtras::default()
        }];
        let stops = u16::try_from(game.tiles.len()).unwrap();
        game.tiles.push(Tile {
            flags: flags::FLOOR | flags::STOPS_CHARACTERS,
            pixels: game.tiles[usize::from(FLOOR)].pixels.clone(),
        });
        for cell in [0, 1, 2, 3, 5, 6, 7, 8] {
            game.zones[0].cells[cell] = [Some(FLOOR), Some(WALL), None];
        }
        let sits_now = |game: &GameData| {
            let world = World::new(game, 0).unwrap();
            let state = world.zone_state();
            sits(game, state, &state.characters[0])
        };
        assert!(sits_now(&game));
        game.zones[0].cells[8] = [Some(FLOOR), None, None];
        assert!(!sits_now(&game));
        game.zones[0].cells[8] = [Some(stops), None, None];
        assert!(sits_now(&game));
    }

    /// The test game as Yoda Stories, with these scripts in zone 0 and in zone 1.
    pub(crate) fn yoda_game(first: Vec<Action>, second: Vec<Action>) -> GameData {
        let mut game = da_engine::test_game::game();
        game.kind = GameKind::Yoda;
        game.actions = BTreeMap::from([(0, first), (1, second)]);
        game
    }

    /// The hero in zone 0 of a [`yoda_game`].
    pub(crate) fn yoda_world(game: &GameData) -> World {
        let world = World::new(game, 0).unwrap();
        assert!(world.yoda.is_some());
        world
    }

    fn script(conditions: Vec<Command>, instructions: Vec<Command>) -> Action {
        Action {
            conditions,
            instructions,
        }
    }

    #[test]
    fn a_script_undoes_the_last_one_when_it_puts_an_object_on_the_free_cell() {
        let layer = i16::try_from(OBJECT_LAYER).unwrap();
        let open = bump_then(vec![command(i::REMOVE_TILE, &[1, 2, layer])]);
        let shut = bump_then(vec![command(i::PLACE_TILE, &[1, 2, layer, 1])]);
        let other = bump_then(vec![command(i::PLACE_TILE, &[0, 2, layer, 1])]);
        let game = yoda_game(vec![open, shut, other], Vec::new());
        let world = yoda_world(&game);
        let atlas = Atlas::new(&game, &world);
        assert!(atlas.undoes(0, 1, 0));
        assert!(!atlas.undoes(0, 0, 1));
        assert!(!atlas.undoes(0, 2, 0));
    }

    /// The scripts of the second zone look at `cells` after the hero came in.
    fn game_with_arrivals(cells: &[i16]) -> GameData {
        let arrivals = cells
            .iter()
            .map(|&x| {
                script(
                    vec![
                        command(c::AFTER_ZONE_CHANGE, &[]),
                        command(c::HERO_IS_AT, &[x, 1]),
                    ],
                    vec![command(i::SET_COUNTER, &[x])],
                )
            })
            .collect();
        yoda_game(Vec::new(), arrivals)
    }

    #[test]
    fn a_way_chooses_a_room_when_the_zone_looks_at_the_cell_of_the_arrival() {
        let way = bump_then(vec![command(i::CHANGE_ZONE, &[1, 1, 1])]);
        let last_way = bump_then(vec![
            command(i::CHANGE_ZONE, &[1, 1, 1]),
            command(i::DISABLE_ACTION, &[]),
        ]);
        let game = game_with_arrivals(&[0, 1]);
        let world = yoda_world(&game);
        let atlas = Atlas::new(&game, &world);
        assert!(atlas.chooses_room(&way, 0));
        assert!(!atlas.opens_once(&way, 0));
        assert!(atlas.opens_once(&last_way, 0));

        let one_room = game_with_arrivals(&[1]);
        let world = yoda_world(&one_room);
        assert!(!Atlas::new(&one_room, &world).chooses_room(&way, 0));
    }

    /// As the lifts of zone 473: the bump sets the random number, and a second script waits
    /// for it.
    #[test]
    fn a_chain_of_scripts_is_a_ride_or_only_a_talk() {
        let chain = |last: Vec<Command>| {
            yoda_game(
                vec![
                    script(
                        vec![command(c::BUMP_INTO, &[2, 1, 1])],
                        vec![command(i::SET_RANDOM, &[99])],
                    ),
                    script(vec![command(c::RANDOM_IS, &[99])], last),
                ],
                Vec::new(),
            )
        };
        let stop = || command(i::SET_RANDOM, &[0]);
        for (last, rides, talks) in [
            (
                vec![stop(), command(i::CHANGE_ZONE, &[1, 1, 1])],
                true,
                false,
            ),
            (vec![command(i::HERO_SAYS, &[]), stop()], false, true),
            (vec![command(i::ADD_ITEM, &[3]), stop()], false, false),
        ] {
            let game = chain(last);
            let world = yoda_world(&game);
            let mut atlas = Atlas::new(&game, &world);
            atlas.load(0);
            let first = &atlas.actions(0)[0];
            assert_eq!(atlas.starts_ride(first, 0), rides);
            assert_eq!(atlas.only_talks(first, 0), talks);
        }
    }

    /// A roll of the zone can give 2, but 98 only comes from another script.
    #[test]
    fn a_script_of_yoda_stories_waits_only_for_a_random_number_of_a_roll() {
        let wait = |number: i16| {
            script(
                vec![
                    command(c::BUMP_INTO, &[2, 1, 1]),
                    command(c::RANDOM_IS, &[number]),
                ],
                vec![command(i::ADD_ITEM, &[3])],
            )
        };
        let roll = bump_then(vec![command(i::ROLL_RANDOM, &[3])]);
        let game = yoda_game(vec![wait(2), wait(98), roll], Vec::new());
        let world = yoda_world(&game);
        let mut atlas = Atlas::new(&game, &world);
        atlas.load(0);
        let bump = Trigger {
            bumped: Some(Position { x: 2, y: 1 }),
            ..Trigger::default()
        };
        let can_run = |action: usize| atlas.can_run(&atlas.actions(0)[action], &bump, 0, None);
        assert!(can_run(0));
        assert!(!can_run(1));
    }
}
