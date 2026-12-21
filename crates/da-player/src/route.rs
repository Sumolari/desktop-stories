//! The walk over all zones of the world: the shortest way from the hero to each cell that
//! the hero can reach, with the doors, the tunnels, the zone edges and the scripts that
//! change the zone. It follows the walk rules of [`da_engine::World::walk`] on the zones as
//! they are now.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use da_engine::generator::{CELLS, Point, SIDE};
use da_engine::{
    Heading, OBJECT_LAYER, Place, PlacedCharacter, Position, ROOM_KIND, Trigger, World, WorldMap,
    ZoneState,
};
use da_formats::GameData;
use da_formats::action::Action;
use da_formats::opcode::{conditions as c, instructions as i};
use da_formats::tile::flags;
use da_formats::zone_extras::hotspot_kind;

/// The movement value of `CHAR` for a character that does not move.
const SITS: u16 = 4;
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
}

impl<'a> Atlas<'a> {
    pub fn new(game: &'a GameData, world: &'a World) -> Self {
        Self {
            game,
            world,
            zones: HashMap::new(),
            passages: HashMap::new(),
        }
    }

    fn load(&mut self, zone: u16) {
        if self.zones.contains_key(&zone) {
            return;
        }
        let state = self.world.zone_now(self.game, zone);
        self.put(zone, state);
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
        let known = state.set_up && !self.rolls_again(zone);
        action.conditions.iter().all(|condition| {
            (!known && matches!(condition.opcode, c::RANDOM_ROLLED..=c::RANDOM_BELOW))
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
        let enabled = |index: &usize| state.actions_enabled.get(*index) == Some(&true);
        self.actions(zone)
            .iter()
            .enumerate()
            .filter(|(index, _)| enabled(index))
            .filter_map(|(_, action)| {
                let (to, at) = moves_hero_to(action, zone)?;
                let (trigger, cell, start) = if let Some((item, cell)) = self.item_use(action, map)
                {
                    let trigger = Trigger {
                        used_item: Some((cell, item)),
                        ..Trigger::default()
                    };
                    (trigger, cell, Start::Use(item))
                } else {
                    let (trigger, cell, bump) = trigger_at(action)?;
                    let start = if bump { Start::Bump } else { Start::Stand };
                    (trigger, cell, start)
                };
                self.can_run(action, &trigger, zone, map)
                    .then_some(Passage {
                        cell,
                        start,
                        to,
                        at,
                        opens: self.opens_at(action, to, at),
                    })
            })
            .chain(self.chained_passages(zone, map))
            .collect()
    }

    /// Passages of two scripts: one with a trigger sets the counter of the zone, and then
    /// one without a trigger moves the hero when the counter has that value, as the blimp
    /// of the Barón Von Blimp.
    fn chained_passages(&self, zone: u16, map: Option<usize>) -> Vec<Passage> {
        let Some(state) = self.zone(zone) else {
            return Vec::new();
        };
        let enabled = |index: usize| state.actions_enabled.get(index) == Some(&true);
        let actions = self.actions(zone);
        let mut passages = Vec::new();
        for (index, mover) in actions.iter().enumerate() {
            let counter = mover
                .conditions
                .iter()
                .find(|condition| condition.opcode == c::COUNTER_IS)
                .map(|condition| condition.arguments[0]);
            let (Some(counter), Some((to, at))) = (counter, moves_hero_to(mover, zone)) else {
                continue;
            };
            let rest = Action {
                conditions: mover
                    .conditions
                    .iter()
                    .filter(|condition| condition.opcode != c::COUNTER_IS)
                    .cloned()
                    .collect(),
                instructions: Vec::new(),
            };
            if !enabled(index)
                || trigger_at(mover).is_some()
                || self.item_use(mover, map).is_some()
                || !self.can_run(&rest, &Trigger::default(), zone, map)
            {
                continue;
            }
            for (index, setter) in actions.iter().enumerate() {
                let sets = setter.instructions.iter().any(|command| {
                    command.opcode == i::SET_COUNTER && command.arguments[0] == counter
                });
                let Some((trigger, cell, bump)) = trigger_at(setter) else {
                    continue;
                };
                if sets
                    && enabled(index)
                    && moves_hero_to(setter, zone).is_none()
                    && self.can_run(setter, &trigger, zone, map)
                {
                    let start = if bump { Start::Bump } else { Start::Stand };
                    passages.push(Passage {
                        cell,
                        start,
                        to,
                        at,
                        opens: self.opens_at(mover, to, at),
                    });
                }
            }
        }
        passages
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
        !needed_by_cell && !needed_by_script && !self.tile_has(item, flags::WEAPON | flags::HEALING)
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
        for &(zone, at) in self.world.doors_back() {
            doors.push((zone, at, back));
            back = Some(doors.len() - 1);
        }
        self.search(Search::new(doors), start, back, None, blocked)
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
        let passages: Vec<(Start, Position, u16, Position, bool)> = self.passages[&zone]
            .iter()
            .map(|passage| {
                let Passage {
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
            let walk = Some((index, Move::Walk(heading)));
            if blocked.contains(&(zone, at, (heading.dx, heading.dy))) {
                continue;
            }
            let Some(ahead) = heading.from(at).filter(|target| {
                self.zone(zone)
                    .is_some_and(|state| state.zone.cell(target.x, target.y).is_some())
            }) else {
                if let Some(spot) = self.over_edge(node.spot, heading) {
                    search.add(spot, node.back, node.cost + EDGE, walk);
                }
                continue;
            };
            if let Some(&(_, _, to, arrival, opens)) = passages
                .iter()
                .find(|(start, cell, ..)| *start == Start::Bump && *cell == ahead)
            {
                let spot = self.after_script(zone, (to, arrival, opens), map);
                search.add(spot, node.back, node.cost + ZONE_CHANGE, walk);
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
                self.load(to);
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
            Some((hotspot_kind::DOOR_OUT, _)) if node.back.is_some() => {
                let Some(&(to, cell, back)) =
                    node.back.and_then(|back| search.routes.doors.get(back))
                else {
                    return;
                };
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
        self.load(to);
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

    /// A character that moves stands on the cell.
    pub fn walks_away(&self, state: &ZoneState, cell: Position) -> bool {
        state.characters.iter().any(|placed| {
            placed.position == cell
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
    movement(game, placed) == Some(SITS)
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
    let [x, y, ..] = last(i::MOVE_HERO)?;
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
}
