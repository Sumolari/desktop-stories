//! A computer player that tries to win a world, for tests of the whole program. It reads
//! the game state and tells what a person would do next; a host gives that to the game as
//! real input.
//!
//! The player knows the whole world, also the zones that the hero did not visit. Each
//! time, it lists what can bring the game forward ([`goals`]), takes the one with the
//! shortest way ([`route`]), and goes there. It does not know the end of a script before it
//! runs, so it looks at the world again after each goal.

mod fight;
mod goals;
mod push;
mod route;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};

use da_engine::{Buttons, GameEnd, GameState, Heading, Position, ZoneState};
use da_formats::GameData;
use da_formats::character::ITEM_FRAME;
use da_formats::tile::flags;
use da_formats::zone_extras::hotspot_kind;

pub use goals::{Deed, Goal, Key};
use goals::{Tries, goals};
use route::{Atlas, Blocked, Move, Routes, Spot};

/// What the player does until the next tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Holds these buttons of the game and no others.
    Hold(Buttons),
    CloseText,
    TakeFoundItem,
    CloseMap,
    UseOnHero {
        item: u16,
    },
    UseAt {
        item: u16,
        at: Position,
    },
    /// The play is over.
    Stop(Ending),
}

/// How a play ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ending {
    Won,
    Lost,
    /// The player knows nothing more to do.
    Stuck,
}

#[derive(Debug)]
struct Plan {
    goal: Goal,
    /// The spots where the steps start, and the steps.
    way: VecDeque<(Spot, Move)>,
    end: Option<Spot>,
    /// The ticks since the last step of the way.
    still: u32,
    /// The shortest rest of the way, and the ticks since then, with the fights.
    nearest: usize,
    stall: u32,
    /// The ticks since the deed started.
    deed: u32,
}

#[derive(Debug)]
pub struct Player {
    plan: Option<Plan>,
    tries: Tries,
    /// Counts the changes of the world that can open new ways.
    progress: u64,
    marks: HashMap<u16, u64>,
    world_mark: u64,
    /// The walks that did not work, until the next progress.
    blocked: Blocked,
    idle: u32,
    /// How often the player tried all failed goals again since the last change of the items
    /// or of the world map.
    forgiven: u32,
    health_tried: bool,
    /// The buttons for the next ticks, from the look ahead near an enemy.
    moves: VecDeque<Buttons>,
    /// The ticks that the hero can still use for a fight before he walks on.
    fight: u32,
    calm: u32,
    /// Searches for pushes that found nothing: the zone and what it depends on.
    no_push: HashSet<(u16, u64)>,
    /// A fight took the hero from the way of a push in this zone.
    pushing: Option<u16>,
    /// How often the player started for a goal from the same cell since the last progress.
    starts: HashMap<(Key, u16, Position), u32>,
    trace: Vec<String>,
}

/// With no goal left, the player waits this long for a character to go away or a random
/// script to run.
const IDLE_TICKS: u32 = 60;
const MOST_FORGIVEN: u32 = 2;
/// The hero does not move: the way is blocked.
const STILL_TICKS: u32 = 6;
/// A deed takes not more ticks than this to show an effect.
const DEED_TICKS: u32 = 4;
/// A fight can take this many ticks. Then the hero walks on, and gets one tick back in
/// each [`CALM_TICKS`].
const MOST_FIGHT: u32 = 60;
const CALM_TICKS: u32 = 4;
/// The hero heals himself below this health (300 is full).
const LOW_HEALTH: i16 = 180;

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    #[must_use]
    pub fn new() -> Self {
        Self {
            plan: None,
            tries: Tries::default(),
            progress: 0,
            marks: HashMap::new(),
            world_mark: 0,
            blocked: Blocked::new(),
            idle: 0,
            forgiven: 0,
            health_tried: false,
            moves: VecDeque::new(),
            fight: MOST_FIGHT,
            calm: 0,
            no_push: HashSet::new(),
            pushing: None,
            starts: HashMap::new(),
            trace: Vec::new(),
        }
    }

    /// What the player decided since the last call.
    pub fn take_trace(&mut self) -> Vec<String> {
        std::mem::take(&mut self.trace)
    }

    /// The progress of the play: it grows when something in the world changes.
    #[must_use]
    pub const fn progress(&self) -> u64 {
        self.progress
    }

    /// The next thing to do in `state`. Call it once after each tick.
    pub fn decide(&mut self, game: &GameData, state: &GameState) -> Intent {
        if let Some(screen) = state.controls.end_screen {
            return Intent::Stop(match screen.end {
                GameEnd::Won => Ending::Won,
                GameEnd::Lost => Ending::Lost,
            });
        }
        if state.message.is_some() || state.found_item.is_some() || state.controls.map_open {
            self.moves.clear();
            if self.plan.as_ref().is_some_and(|plan| plan.deed > 0) {
                self.plan = None;
            }
        }
        if state.message.is_some() {
            return Intent::CloseText;
        }
        if state.found_item.is_some() {
            return Intent::TakeFoundItem;
        }
        if state.controls.map_open {
            return Intent::CloseMap;
        }
        if let Some(buttons) = self.moves.pop_front() {
            return Intent::Hold(buttons);
        }
        if state.script.is_some() || state.wait > 0 || state.world.swing.is_some() {
            return Intent::Hold(Buttons::NONE);
        }
        self.look(state);
        if let Some(intent) = self.care(game, state) {
            return intent;
        }
        self.gets_nearer();
        if let Some(Plan {
            goal:
                Goal {
                    key: Key::Kill { zone, character },
                    ..
                },
            way,
            ..
        }) = &self.plan
            && let (zone, character) = (*zone, *character)
            && way.len() <= fight::HUNT
            && zone == state.world.zone
            && fight::distance_to(state, character).is_some_and(|far| far <= fight::HUNT)
        {
            self.moves = fight::hunt(game, state, character).into();
            return Intent::Hold(self.moves.pop_front().unwrap_or(Buttons::NONE));
        }
        self.calm += 1;
        if self.calm >= CALM_TICKS {
            self.calm = 0;
            self.fight = (self.fight + 1).min(MOST_FIGHT);
        }
        if self.fight > 0
            && self.plan.as_ref().is_some_and(|plan| plan.deed == 0)
            && fight::enemy_is_near(game, state)
        {
            let none = VecDeque::new();
            let way = self.plan.as_ref().map_or(&none, |plan| &plan.way);
            let plan = fight::plan(game, state, way);
            let price = if fight::hits(game, state, &plan) {
                1
            } else {
                3
            };
            self.moves = plan.into();
            if let Some(buttons) = self.moves.pop_front() {
                let length = u32::try_from(self.moves.len()).unwrap_or(u32::MAX);
                self.fight = self.fight.saturating_sub(price * (length + 1));
                return Intent::Hold(buttons);
            }
        }
        for _ in 0..2 {
            if let Some(intent) = self.follow(state) {
                self.idle = 0;
                return intent;
            }
            if !self.choose(game, state) {
                break;
            }
        }
        self.idle += 1;
        if self.idle == IDLE_TICKS / 2 {
            self.blocked.clear();
            if self.forgiven < MOST_FORGIVEN {
                self.forgiven += 1;
                self.tries.forgive();
                self.no_push.clear();
            }
        }
        if self.idle >= IDLE_TICKS {
            return Intent::Stop(Ending::Stuck);
        }
        Intent::Hold(Buttons::NONE)
    }

    /// Counts the ticks in which the hero does not come nearer to the goal. A plan that
    /// does not come to its end goes away.
    fn gets_nearer(&mut self) {
        const LONGEST_STALL: u32 = 150;
        let Some(plan) = self.plan.as_mut().filter(|plan| plan.deed == 0) else {
            return;
        };
        if plan.way.len() < plan.nearest {
            plan.nearest = plan.way.len();
            plan.stall = 0;
        }
        plan.stall += 1;
        if plan.stall > LONGEST_STALL {
            let mark = mark_for(&self.marks, self.world_mark, plan.goal.key);
            self.tries.count(plan.goal.key, mark);
            self.plan = None;
        }
    }

    /// What a goal depends on: its zone and the items.
    fn mark_for(&self, key: Key) -> u64 {
        mark_for(&self.marks, self.world_mark, key)
    }

    /// Finds changes of the world since the last tick.
    fn look(&mut self, state: &GameState) {
        let world = &state.world;
        let mut hasher = DefaultHasher::new();
        world.inventory.hash(&mut hasher);
        if let Some(map) = &world.map {
            for cell in &map.cells {
                (cell.solved, cell.finished).hash(&mut hasher);
            }
        }
        let world_mark = hasher.finish();
        let zone_mark = mark(world.zone_state());
        let before = self.marks.insert(world.zone, zone_mark);
        if world_mark != self.world_mark || before != Some(zone_mark) {
            if world_mark != self.world_mark {
                self.forgiven = 0;
            }
            self.world_mark = world_mark;
            self.progress += 1;
            self.blocked.clear();
            self.starts.clear();
            self.health_tried = false;
            if self
                .plan
                .as_ref()
                .is_some_and(|plan| plan.deed > 0 && !matches!(plan.goal.deed, Deed::Kill { .. }))
            {
                self.plan = None;
            }
        }
    }

    /// Heals the hero and takes the best weapon.
    fn care(&mut self, game: &GameData, state: &GameState) -> Option<Intent> {
        let world = &state.world;
        let has = |item: u16, flag: u32| {
            game.tiles
                .get(usize::from(item))
                .is_some_and(|tile| tile.has(flag))
        };
        if world.health.value() < LOW_HEALTH
            && !self.health_tried
            && let Some(&item) = world
                .inventory
                .iter()
                .find(|&&item| has(item, flags::HEALING))
        {
            self.health_tried = true;
            return Some(Intent::UseOnHero { item });
        }
        let weapon_of = |item: u16| {
            game.characters
                .iter()
                .find(|(_, character)| character.frames[ITEM_FRAME] == Some(item))
        };
        let best = world
            .inventory
            .iter()
            .filter(|&&item| has(item, flags::WEAPON))
            .filter_map(|&item| weapon_of(item).map(|(number, weapon)| (item, *number, weapon)))
            .max_by_key(|(_, _, weapon)| weapon.damage)?;
        let now = world
            .weapon
            .and_then(|number| game.characters.get(&number))
            .map_or(0, |weapon| weapon.damage);
        (best.2.damage > now).then_some(Intent::UseOnHero { item: best.0 })
    }

    /// The next step of the plan. `None` when there is no plan, or it is at its end.
    fn follow(&mut self, state: &GameState) -> Option<Intent> {
        let here = (state.world.zone, state.world.hero.position);
        let plan = self.plan.as_mut()?;
        let left = plan.way.len();
        let on_way = fight::pass(&mut plan.way, state);
        if plan.way.len() < left {
            plan.still = 0;
        }
        if !on_way && plan.deed == 0 {
            if plan.end.is_none_or(|end| (end.zone, end.at) != here) {
                if let Key::Push { zone, .. } = plan.goal.key {
                    self.pushing = Some(zone);
                }
                self.plan = None;
                return None;
            }
            plan.way.clear();
        }
        if let Some(&(spot, step)) = plan.way.front() {
            plan.still += 1;
            if plan.still > STILL_TICKS {
                if let Move::Walk(heading) = step {
                    self.blocked
                        .insert((spot.zone, spot.at, (heading.dx, heading.dy)));
                }
                self.plan = None;
                return None;
            }
            return Some(match step {
                Move::Use { item, at } if plan.still == 1 && !state.controls.walking => {
                    Intent::UseAt { item, at }
                }
                Move::Use { .. } if state.controls.walking => {
                    plan.still = 0;
                    Intent::Hold(Buttons::NONE)
                }
                _ => Intent::Hold(step_buttons(step)),
            });
        }
        if plan.deed == 0 {
            let mark = mark_for(&self.marks, self.world_mark, plan.goal.key);
            self.tries.count(plan.goal.key, mark);
        }
        plan.deed += 1;
        let first = plan.deed == 1;
        if plan.deed > DEED_TICKS {
            self.plan = None;
            return None;
        }
        Some(match plan.goal.deed {
            Deed::Bump(heading) => Intent::Hold(buttons(heading)),
            Deed::Use { .. } | Deed::Whip(_) if state.controls.walking => {
                plan.deed = 0;
                Intent::Hold(Buttons::NONE)
            }
            Deed::Use { item, at } if first => Intent::UseAt { item, at },
            Deed::Whip(_) if first => Intent::Hold(Buttons::ATTACK),
            Deed::Stand | Deed::Use { .. } | Deed::Whip(_) | Deed::Kill { .. } => {
                Intent::Hold(Buttons::NONE)
            }
        })
    }

    /// Makes a plan for the best goal.
    fn choose(&mut self, game: &GameData, state: &GameState) -> bool {
        let mut atlas = Atlas::new(game, &state.world);
        let routes = atlas.routes(&self.blocked);
        let all = goals(&atlas, &routes);
        let best = all
            .iter()
            .copied()
            .filter(|goal| self.tries.allow(goal.key, self.mark_for(goal.key)))
            .min_by_key(|goal| goal.cost + self.tries.price(goal.key));
        let go_on = self.pushing.take() == Some(state.world.zone);
        if (go_on || best.is_none_or(|goal| goal.again)) && self.push(&mut atlas, &routes, &all) {
            self.note(state);
            return true;
        }
        let Some(goal) = best else {
            return false;
        };
        let way = routes.way(goal.node);
        self.plan = Some(Plan {
            goal,
            end: Some(routes.spot(goal.node)),
            way: way.into(),
            still: 0,
            nearest: usize::MAX,
            stall: 0,
            deed: 0,
        });
        self.note(state);
        true
    }

    /// Makes a plan that pushes objects.
    fn push(&mut self, atlas: &mut Atlas, routes: &Routes, all: &[Goal]) -> bool {
        let known: HashSet<Key> = all.iter().map(|goal| goal.key).collect();
        let mut zones: Vec<(u32, u16)> = routes
            .zones()
            .filter(|&zone| push::has_objects(atlas, zone))
            .filter_map(|zone| Some((routes.nearest(zone)?.1.cost, zone)))
            .collect();
        zones.sort_unstable();
        for (_, zone) in zones {
            let search = (zone, depends_on(atlas, routes, zone));
            if self.no_push.contains(&search) {
                continue;
            }
            let allow = |key| self.tries.allow(key, self.mark_for(key));
            let Some(shove) = push::find(atlas, routes, &known, zone, allow) else {
                self.no_push.insert(search);
                continue;
            };
            let goal = Goal {
                key: shove.key,
                node: 0,
                deed: Deed::Stand,
                cost: 0,
                again: false,
            };
            self.plan = Some(Plan {
                goal,
                end: None,
                way: shove.way.into(),
                still: 0,
                nearest: usize::MAX,
                stall: 0,
                deed: 0,
            });
            return true;
        }
        false
    }

    /// The world map: for each cell its zone, `+` when the hero was there, and `!` when he
    /// cannot go there now.
    #[must_use]
    pub fn draw_map(game: &GameData, state: &GameState) -> String {
        let mut atlas = Atlas::new(game, &state.world);
        let routes = atlas.routes(&Blocked::new());
        let Some(map) = &state.world.map else {
            return String::new();
        };
        let cell = |cell: &da_engine::generator::Cell| match cell.zone {
            None => "    .  ".to_owned(),
            Some(zone) => format!(
                "{zone:>5}{}{}",
                if cell.visited { '+' } else { ' ' },
                if routes.nearest(zone).is_some() {
                    ' '
                } else {
                    '!'
                },
            ),
        };
        map.cells
            .chunks(da_engine::generator::SIDE)
            .map(|row| row.iter().map(cell).collect::<String>() + "\n")
            .collect()
    }

    /// A zone as it is now: `o` can be pushed, `#` stops the hero, `.` is in reach, and the
    /// list of the item hotspots.
    #[must_use]
    pub fn draw_zone(game: &GameData, state: &GameState, zone: u16) -> String {
        let mut atlas = Atlas::new(game, &state.world);
        let routes = atlas.routes(&Blocked::new());
        let Some(now) = state.world.zone_now(game, zone) else {
            return String::new();
        };
        let mut text = String::new();
        for y in 0..now.zone.height {
            for x in 0..now.zone.width {
                let at = Position { x, y };
                text.push(match now.tile(at, da_engine::OBJECT_LAYER) {
                    Some(tile) if atlas.pushable(tile) => 'o',
                    Some(_) => '#',
                    None if routes.node(zone, at).is_some() => '.',
                    None => ' ',
                });
            }
            text.push('\n');
        }
        for hotspot in &now.hotspots {
            let at = Position {
                x: usize::from(hotspot.x),
                y: usize::from(hotspot.y),
            };
            let _ = writeln!(
                text,
                "{hotspot:?} tile {:?} flags {:x?}",
                now.tile(at, da_engine::OBJECT_LAYER),
                now.tile(at, da_engine::OBJECT_LAYER)
                    .and_then(|tile| game.tiles.get(usize::from(tile)))
                    .map(|tile| tile.flags)
            );
        }
        text
    }

    /// Why the play does not go on: each world cell that still needs an item, in the order
    /// of the story.
    #[must_use]
    pub fn explain(game: &GameData, state: &GameState) -> String {
        let mut atlas = Atlas::new(game, &state.world);
        let routes = atlas.routes(&Blocked::new());
        let Some(map) = &state.world.map else {
            return "no world map".to_owned();
        };
        let mut cells: Vec<_> = map
            .cells
            .iter()
            .filter(|cell| !cell.solved && cell.needed_item.is_some())
            .collect();
        cells.sort_by_key(|cell| cell.gate.unwrap_or(0));
        let name = |item: Option<u16>| {
            item.and_then(|item| game.tile_names.get(&item))
                .map_or("-", String::as_str)
        };
        cells
            .iter()
            .filter_map(|cell| {
                let zone = cell.zone?;
                let item = cell.needed_item?;
                let places = places_of(game, state, &routes, item);
                Some(format!(
                    "zone {zone} kind {} gate {} needs {item} {}{}, gives {}, {}{places}",
                    cell.kind.unwrap_or(0),
                    cell.gate
                        .map_or(-1, |gate| i32::try_from(gate).unwrap_or(-1)),
                    name(cell.needed_item),
                    if state.world.inventory.contains(&item) {
                        " (the hero has it)"
                    } else {
                        ""
                    },
                    name(cell.given_item),
                    if routes.nearest(zone).is_some() {
                        "open"
                    } else {
                        "closed"
                    },
                ))
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn note(&mut self, state: &GameState) {
        const MOST_STARTS: u32 = 4;
        let Some(plan) = &self.plan else {
            return;
        };
        let start = (plan.goal.key, state.world.zone, state.world.hero.position);
        let starts = self.starts.entry(start).or_default();
        *starts += 1;
        if *starts > MOST_STARTS {
            let mark = mark_for(&self.marks, self.world_mark, plan.goal.key);
            self.tries.count(plan.goal.key, mark);
        }
        let Position { x, y } = state.world.hero.position;
        self.trace.push(format!(
            "tick {} zone {} at {x},{y}: {:?} {:?} in {} steps;",
            state.tick,
            state.world.zone,
            plan.goal.key,
            plan.goal.deed,
            plan.way.len(),
        ));
    }
}

fn step_buttons(step: Move) -> Buttons {
    match step {
        Move::Walk(heading) => buttons(heading),
        Move::Push(heading) | Move::Pull(heading) => buttons(heading).with(Buttons::PUSH),
        Move::Stay | Move::Use { .. } => Buttons::NONE,
    }
}

fn mark(zone: &ZoneState) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&zone.actions_enabled, zone.counter).hash(&mut hasher);
    for placed in &zone.characters {
        (placed.character, placed.damage).hash(&mut hasher);
    }
    for hotspot in &zone.hotspots {
        hotspot.enabled.hash(&mut hasher);
    }
    hasher.finish()
}

fn buttons(heading: Heading) -> Buttons {
    match heading {
        Heading::UP => Buttons::UP,
        Heading::DOWN => Buttons::DOWN,
        Heading::LEFT => Buttons::LEFT,
        Heading::RIGHT => Buttons::RIGHT,
        Heading::UP_LEFT => Buttons::UP_LEFT,
        Heading::UP_RIGHT => Buttons::UP_RIGHT,
        Heading::DOWN_LEFT => Buttons::DOWN_LEFT,
        Heading::DOWN_RIGHT => Buttons::DOWN_RIGHT,
        _ => Buttons::NONE,
    }
}

/// The places of `item`: the cells that give it and the hotspots that hold it.
fn places_of(game: &GameData, state: &GameState, routes: &Routes, item: u16) -> String {
    use std::fmt::Write;
    let world = &state.world;
    let mut text = String::new();
    if world.inventory.contains(&item) {
        return text;
    }
    let open = |zone: u16| {
        if routes.nearest(zone).is_some() {
            "open"
        } else {
            "closed"
        }
    };
    let cells = world.map.iter().flat_map(|map| &map.cells);
    for cell in cells {
        let Some(zone) = cell.zone else { continue };
        if cell.given_item == Some(item) {
            let kind = cell.kind.unwrap_or(0);
            let _ = write!(text, " [cell of zone {zone} kind {kind} {}]", open(zone));
        }
    }
    for zone in 0..u16::try_from(game.zones.len()).unwrap_or(u16::MAX) {
        let Some(now) = world.zone_now(game, zone) else {
            continue;
        };
        for hotspot in &now.hotspots {
            if hotspot.argument == Some(item) && hotspot_kind::GIVES_ITEM.contains(&hotspot.kind) {
                let (kind, x, y, on) = (hotspot.kind, hotspot.x, hotspot.y, hotspot.enabled);
                if game.hotspots.get(&zone).is_some_and(|all| {
                    all.iter()
                        .any(|each| (each.x, each.y) == (x, y) && each.argument == Some(item))
                }) && routes.nearest(zone).is_none()
                {
                    continue;
                }
                let _ = write!(
                    text,
                    " [zone {zone} at {x},{y} kind {kind} on {on} {}]",
                    open(zone)
                );
            }
        }
    }
    text
}

fn mark_for(marks: &HashMap<u16, u64>, world_mark: u64, key: Key) -> u64 {
    marks.get(&key.zone()).copied().unwrap_or(0) ^ world_mark
}

/// What a search for pushes depends on: the zone, the items and the cells in reach.
fn depends_on(atlas: &Atlas, routes: &Routes, zone: u16) -> u64 {
    let mut hasher = DefaultHasher::new();
    atlas.zone(zone).map(mark).hash(&mut hasher);
    atlas.world.inventory.hash(&mut hasher);
    let mut cells: Vec<Position> = routes
        .nodes()
        .iter()
        .filter(|node| node.spot.zone == zone)
        .map(|node| node.spot.at)
        .collect();
    cells.sort_unstable_by_key(|at| (at.y, at.x));
    cells.hash(&mut hasher);
    hasher.finish()
}
