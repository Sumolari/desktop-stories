//! A computer player that tries to win a world, for tests of the whole program. It reads
//! the game state and tells what a person would do next; a host gives that to the game as
//! real input.
//!
//! The player knows the whole world, also the zones that the hero did not visit. Each
//! time, it lists what can bring the game forward ([`goals`]), takes the one with the
//! shortest way ([`route`]), and goes there. It does not know the end of a script before it
//! runs, so it looks at the world again after each goal.

mod ahead;
mod fight;
mod goals;
mod moment;
mod push;
mod route;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};

use da_engine::generator::{Cell, SIDE};
use da_engine::{
    Buttons, GameEnd, GameState, Heading, OBJECT_LAYER, Position, WHIP_ITEM, WorldMap, ZoneState,
};
use da_formats::GameData;
use da_formats::character::ITEM_FRAME;
use da_formats::opcode::conditions as c;
use da_formats::tile::flags;
use da_formats::zone_extras::hotspot_kind;

pub use goals::{Deed, Goal, Key};
use goals::{Tries, goals};
use route::{Atlas, Blocked, HEADINGS, Move, Rides, Routes, Spot};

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
    /// Turns the hero to a cell with the mouse, without a step.
    Face {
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
    /// The ticks that the hero waited for the right moment.
    waited: u32,
    /// The ticks since the deed started.
    deed: u32,
    /// The hero goes to a person who heals.
    heal: bool,
    /// The swings at enemies who stood on the way.
    swings: u32,
    /// The pattern counts of a push, for the record when all its moves are done.
    filled: Option<(u16, push::Filled)>,
    /// The damage of the hunted character, and the ticks of the hunt since it changed.
    hunt: Option<(i32, u32)>,
}

impl Plan {
    fn to(goal: Goal, routes: &Routes) -> Self {
        Self {
            goal,
            end: Some(routes.spot(goal.node)),
            way: routes.way(goal.node).into(),
            still: 0,
            nearest: usize::MAX,
            stall: 0,
            waited: 0,
            deed: 0,
            heal: false,
            swings: 0,
            filled: None,
            hunt: None,
        }
    }
}

/// Random choices of a play that roams: it takes a random goal, walks to random places and
/// uses items at random places, to find what a plan does not find.
#[derive(Debug)]
struct Roam {
    random: u64,
}

impl Roam {
    /// A number below `below` (xorshift).
    fn next(&mut self, below: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        usize::try_from(self.random % u64::try_from(below.max(1)).unwrap_or(1)).unwrap_or(0)
    }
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
    /// The flights to Dagobah and back since the last new state of the world.
    flights: u32,
    /// Whether the hero was on Dagobah in the last tick.
    on_dagobah: Option<bool>,
    /// The items and the world map in all the states that the player saw: an old state is
    /// no progress, as after a flight.
    known_worlds: HashSet<u64>,
    /// How often the player tried all failed goals again since the last change of the items
    /// or of the world map.
    forgiven: u32,
    /// The zone of the last plan against an enemy in the way, and its number of enemies.
    guarded: Option<(u16, usize)>,
    /// The last script that a deed started: its zone and number.
    started: Option<(u16, usize)>,
    /// The last script of each zone that a deed started.
    last_scripts: HashMap<u16, usize>,
    rides: Rides,
    /// The deeds of [`ahead::find`] that are left, and the states that it looked at.
    thoughts: VecDeque<ahead::Step>,
    /// How often the hero went for the first of them.
    thought_tries: u32,
    thought_of: HashSet<u64>,
    /// How often a list started with this deed.
    thought_first: HashMap<Key, u32>,
    health_tried: Option<i16>,
    /// The health when the hero last asked a person who heals, and how often he asked at
    /// that health; `None` when the hero is well.
    heal_tried: Option<(i16, u32)>,
    /// How often a person healed the hero since the last progress.
    healed: i16,
    roam: Option<Roam>,
    /// Ticks to stand still after a text or a change of the zone counter.
    settle: u32,
    /// The zone and its counter in the last tick.
    counter: (u16, i16),
    /// The zone and the sector counter in the last tick.
    sector: (u16, i16),
    /// The values of the sector counter that permitted the tries again.
    sectors: HashSet<(u16, i16)>,
    /// The zone where the hero was before this one, until he does something here.
    came_from: Option<u16>,
    /// An intent of the roam for the next tick.
    pending: Option<Intent>,
    /// The buttons for the next ticks, from the look ahead near an enemy.
    moves: VecDeque<Buttons>,
    /// The ticks that the hero can still use for a fight before he walks on.
    fight: u32,
    /// The ticks that the hero goes on without a look at the enemies.
    brave: u32,
    calm: u32,
    /// Searches for pushes that found nothing: the zone and what it depends on.
    no_push: HashSet<(u16, u64)>,
    /// The layouts that pushes made since the items or the solved cells changed. Two
    /// pushes can undo each other and still change the zone each time, as the rocks of
    /// zone 26 that turn its stairs on and off.
    pushed: HashSet<Key>,
    /// The same for the deep searches, for each zone and the items: a new try does not
    /// clear it.
    no_deep_push: HashSet<(u16, u64)>,
    /// For each zone, the most of each pattern of objects that a push filled.
    filled: HashMap<u16, push::Filled>,
    /// A fight took the hero from the way of a push in this zone.
    pushing: Option<u16>,
    /// How many pushes the player planned in each zone since the last progress.
    pushes_in: HashMap<u16, u32>,
    /// The zone of the last push, and the goals before it.
    before_push: Option<(u16, HashSet<Key>)>,
    /// How often the player started for a goal from the same cell since the last progress.
    starts: HashMap<(Key, u16, Position), u32>,
    trace: Vec<String>,
}

/// With no goal left, the player waits this long for a character to go away or a random
/// script to run.
const IDLE_TICKS: u32 = 60;
/// The hero does not fly to Dagobah again after so many flights without progress.
const MOST_FLIGHTS: u32 = 4;
const PATIENT_FLIGHTS: u32 = 8;
const MOST_FORGIVEN: u32 = 2;
/// The hero does not move: the way is blocked.
const STILL_TICKS: u32 = 6;
/// After this many ticks before an enemy who does not go away, the hero swings, this many
/// times for one plan.
const BLOCKED_TICKS: u32 = 2;
const MOST_SWINGS: u32 = 12;
/// The hero waits not more ticks than this for the right moment of a deed.
const LONGEST_WAIT: u32 = 600;
/// A deed takes not more ticks than this to show an effect.
const DEED_TICKS: u32 = 4;
/// A fight can take this many ticks. Then the hero walks on, and gets one tick back in
/// each [`CALM_TICKS`].
const MOST_FIGHT: u32 = 60;
const CALM_TICKS: u32 = 4;
/// The hero heals himself below this health (300 is full).
pub(crate) const LOW_HEALTH: i16 = 180;
/// After a text or a deed that changed the zone, the hero stands still for this many ticks,
/// as a person reads or looks: the scripts without a trigger run only while the hero stands
/// (`seg4:0x733E`).
const SETTLE_TICKS: u32 = 3;
/// The hero goes to a person who heals below this health. José in the town gives herbs below
/// 202.
const HEAL_AT: i16 = 200;
/// Each time that a person healed the hero without other progress, he goes there this much
/// later, but not later than [`LAST_HEAL`].
const HEAL_LATER: i16 = 30;
const LAST_HEAL: i16 = 70;
/// A walk to a person who heals that gave nothing is tried again after this much damage.
const HEAL_AGAIN: i16 = 40;

/// The price of a goal in the zone that the hero left just now: he looks around first.
const TURN_BACK: u32 = 80;
/// The price of a script that undoes the last script of its zone.
const UNDONE: u32 = 300;
/// A person who heals can roll a random value first, as José gives herbs one time in
/// three: the hero asks this often before he waits for more damage.
const HEAL_TRIES: u32 = 10;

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
            flights: 0,
            on_dagobah: None,
            known_worlds: HashSet::new(),
            forgiven: 0,
            guarded: None,
            started: None,
            last_scripts: HashMap::new(),
            rides: Rides::new(),
            thoughts: VecDeque::new(),
            thought_tries: 0,
            thought_of: HashSet::new(),
            thought_first: HashMap::new(),
            health_tried: None,
            heal_tried: None,
            healed: 0,
            roam: None,
            settle: 0,
            counter: (0, 0),
            sector: (0, -1),
            sectors: HashSet::new(),
            came_from: None,
            pending: None,
            moves: VecDeque::new(),
            fight: MOST_FIGHT,
            brave: 0,
            calm: 0,
            no_push: HashSet::new(),
            pushed: HashSet::new(),
            no_deep_push: HashSet::new(),
            filled: HashMap::new(),
            pushing: None,
            pushes_in: HashMap::new(),
            before_push: None,
            starts: HashMap::new(),
            trace: Vec::new(),
        }
    }

    /// A player that roams: it makes random choices from `seed` between the goals.
    #[must_use]
    pub fn roaming(seed: u64) -> Self {
        Self {
            roam: Some(Roam {
                random: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            }),
            ..Self::new()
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
            self.settle = SETTLE_TICKS;
            return Intent::CloseText;
        }
        if state.found_item.is_some() {
            return Intent::TakeFoundItem;
        }
        if state.controls.map_open {
            return Intent::CloseMap;
        }
        if let Some(intent) = self.queued() {
            return intent;
        }
        if state.script.is_some() || state.wait > 0 || state.world.swing.is_some() {
            return Intent::Hold(Buttons::NONE);
        }
        self.look(game, state);
        if let Some(intent) = self.care(game, state) {
            return intent;
        }
        self.hurt(game, state);
        self.gets_nearer();
        if let Some(intent) = self.hunt(game, state) {
            return intent;
        }
        self.calm += 1;
        if self.calm >= CALM_TICKS {
            self.calm = 0;
            self.fight = (self.fight + 1).min(MOST_FIGHT);
        }
        self.brave = self.brave.saturating_sub(1);
        if self.fight > 0
            && (self.brave == 0 || state.world.health.value() < LOW_HEALTH)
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
            if let Some(intent) = self.follow(game, state) {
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
                self.pushed.clear();
            }
        }
        if self.idle >= IDLE_TICKS {
            if self.tries.patient {
                return Intent::Stop(Ending::Stuck);
            }
            self.try_all_again();
        }
        Intent::Hold(Buttons::NONE)
    }

    /// The player found nothing more to do with few tries. It tries all again, more often,
    /// until the next new state of the world.
    fn try_all_again(&mut self) {
        self.tries = Tries::patient();
        self.idle = 0;
        self.flights = 0;
        self.forgiven = 0;
        self.blocked.clear();
        self.starts.clear();
        self.no_push.clear();
        self.pushed.clear();
        self.pushes_in.clear();
        self.thought_of.clear();
        self.thought_first.clear();
    }

    /// Notes the try of a goal whose deed starts, and what its plan did.
    fn deed_starts(
        &mut self,
        key: Key,
        heal: bool,
        filled: Option<(u16, push::Filled)>,
        state: &GameState,
    ) {
        self.came_from = None;
        let mark = mark_for(&self.marks, self.world_mark, key);
        if !matches!(key, Key::Fly { .. }) {
            self.tries.count(key, mark);
        }
        if self.thoughts.front().is_some_and(|step| step.key == key) {
            self.thoughts.pop_front();
            self.thought_tries = 0;
        }
        let deed = self.plan.as_ref().map(|plan| plan.goal.deed);
        if state.world.yoda.is_some()
            && let Key::Script { zone, action } = key
        {
            self.last_scripts.insert(zone, action);
        }
        self.started = match (key, deed) {
            (Key::Script { zone, action }, Some(Deed::Bump(_) | Deed::Use { .. })) => {
                Some((zone, action))
            }
            _ => None,
        };
        if matches!(key, Key::Push { .. }) {
            self.pushed.insert(key);
        }
        if heal {
            let health = state.world.health.value();
            let count = self
                .heal_tried
                .filter(|&(before, _)| health <= before)
                .map_or(0, |(_, count)| count);
            self.heal_tried = Some((health, count + 1));
        }
        if let Some((zone, filled)) = filled {
            let best = self.filled.entry(zone).or_default();
            for (index, count) in filled {
                let most = best.entry(index).or_default();
                *most = (*most).max(count);
            }
        }
    }

    /// The moves to the character of a kill plan near the hero. A hunt that does not hurt
    /// the character for a long time goes away, as a character that the weapon cannot reach.
    fn hunt(&mut self, game: &GameData, state: &GameState) -> Option<Intent> {
        const LONGEST_HUNT: u32 = 600;
        let plan = self.plan.as_mut()?;
        let Key::Kill { zone, character } = plan.goal.key else {
            return None;
        };
        if zone != state.world.zone
            || plan.way.len() > fight::hunt_from(game, state, character)
            || fight::distance_to(game, state, character).is_none_or(|far| far > fight::HUNT)
        {
            return None;
        }
        let damage = fight::damage_of(game, state, character);
        let (before, ticks) = plan.hunt.get_or_insert((damage, 0));
        if *before != damage {
            (*before, *ticks) = (damage, 0);
        }
        if *ticks > LONGEST_HUNT {
            let mark = mark_for(&self.marks, self.world_mark, plan.goal.key);
            self.tries.count(plan.goal.key, mark);
            self.plan = None;
            return None;
        }
        self.moves = fight::hunt(game, state, character).into();
        *ticks += u32::try_from(self.moves.len()).unwrap_or(u32::MAX).max(1);
        Some(Intent::Hold(
            self.moves.pop_front().unwrap_or(Buttons::NONE),
        ))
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
    fn look(&mut self, game: &GameData, state: &GameState) {
        let world = &state.world;
        self.tries.strict = world.yoda.is_some();
        let mut hasher = DefaultHasher::new();
        let on_dagobah = (world.map.as_ref())
            .and_then(|map| map.yoda.as_ref())
            .map(|yoda| yoda.on_dagobah);
        if self.on_dagobah.is_some() && on_dagobah != self.on_dagobah {
            self.flights += 1;
        }
        self.on_dagobah = on_dagobah;
        // The hero finds these items again and again: one more is no progress.
        let (supplies, items): (Vec<u16>, Vec<u16>) = world.inventory.iter().partition(|&&item| {
            has_flags(game, item, flags::WEAPON) || has_flags(game, item, flags::HEALING)
        });
        items.hash(&mut hasher);
        let weapons: BTreeSet<u16> = supplies
            .into_iter()
            .filter(|&item| has_flags(game, item, flags::WEAPON))
            .collect();
        weapons.hash(&mut hasher);
        if let Some(map) = &world.map {
            for cell in &map.cells {
                (cell.solved, cell.finished).hash(&mut hasher);
            }
        }
        let world_mark = hasher.finish();
        // The zones of one building share the sector counter: persons in the other rooms
        // look at it too.
        let sector = (world.zone, world.zone_state().sector_counter);
        if sector.0 == self.sector.0 && sector.1 != self.sector.1 && self.sectors.insert(sector) {
            self.tries.forgive();
        }
        if world.zone != self.sector.0 {
            self.came_from = Some(self.sector.0);
        }
        self.sector = sector;
        let zone_mark = mark(world.zone_state());
        let before = self.marks.insert(world.zone, zone_mark);
        if world_mark != self.world_mark || before != Some(zone_mark) {
            let is_new = self.known_worlds.insert(world_mark);
            if is_new {
                self.tries.patient = false;
                self.flights = 0;
            }
            if is_new || (self.tries.patient && world_mark != self.world_mark) {
                self.forgiven = 0;
                self.healed = 0;
                self.pushed.clear();
                self.pushes_in.clear();
                self.tries.chosen.clear();
            }
            self.world_mark = world_mark;
            self.progress += 1;
            self.blocked.clear();
            self.starts.clear();
            self.health_tried = None;
            if self
                .plan
                .as_ref()
                .is_some_and(|plan| plan.deed > 0 && !matches!(plan.goal.deed, Deed::Kill { .. }))
            {
                self.plan = None;
                self.settle = SETTLE_TICKS;
            }
        }
        // A script often moves the hero after a change of the counter, as a vehicle: it
        // runs only while the hero stands.
        let counter = (world.zone, world.zone_state().counter);
        if counter.0 == self.counter.0 && counter.1 != self.counter.1 {
            self.settle = self.settle.max(SETTLE_TICKS);
        }
        self.counter = counter;
    }

    /// Heals the hero and takes the best weapon.
    fn care(&mut self, game: &GameData, state: &GameState) -> Option<Intent> {
        let world = &state.world;
        let has = |item: u16, flag: u32| has_flags(game, item, flag);
        let health = world.health.value();
        if self.health_tried.is_some_and(|before| health > before) {
            self.health_tried = None;
        }
        if health < LOW_HEALTH
            && self.health_tried.is_none()
            && let Some(&item) = world
                .inventory
                .iter()
                .find(|&&item| has(item, flags::HEALING))
        {
            self.health_tried = Some(health);
            return Some(Intent::UseOnHero { item });
        }
        let in_hand = world.weapon.and_then(|number| game.characters.get(&number));
        let holds =
            |item: u16| in_hand.is_some_and(|weapon| weapon.frames[ITEM_FRAME] == Some(item));
        let wanted = self.plan.as_ref().and_then(|plan| match plan.goal.deed {
            Deed::Kill { with, .. } => with,
            Deed::Swing { item, .. } => Some(item),
            _ => None,
        });
        if let Some(item) = wanted {
            return (!holds(item) && world.inventory.contains(&item))
                .then_some(Intent::UseOnHero { item });
        }
        let best = world
            .inventory
            .iter()
            .filter(|&&item| has(item, flags::WEAPON))
            .filter_map(|&item| goals::weapon_of(game, item).map(|weapon| (item, weapon)))
            .max_by_key(|(_, weapon)| weapon.damage)?;
        let now = in_hand.map_or(0, |weapon| weapon.damage);
        (best.1.damage > now).then_some(Intent::UseOnHero { item: best.0 })
    }

    /// The next step of the plan. `None` when there is no plan, or it is at its end.
    #[expect(clippy::too_many_lines, reason = "one check after the other, in order")]
    fn follow(&mut self, game: &GameData, state: &GameState) -> Option<Intent> {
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
            // A script of the zone put an object on the way after the plan was made, as a
            // vehicle that comes back on entry: a bump on it could start a script. A walk
            // into an object on purpose (a bump that starts a script) ends elsewhere.
            let next = plan.way.get(1).map(|&(next, _)| next).or(plan.end);
            if let Move::Walk(heading) = step
                && (spot.zone, spot.at) == here
                && let Some(ahead) = heading.from(spot.at)
                && next.is_some_and(|next| (next.zone, next.at) == (spot.zone, ahead))
                && state.world.zone_state().tile(ahead, OBJECT_LAYER).is_some()
                && !Atlas::new(game, &state.world).walks_away(state.world.zone_state(), ahead)
            {
                self.plan = None;
                return None;
            }
            plan.still += 1;
            if plan.still > BLOCKED_TICKS
                && plan.swings < MOST_SWINGS
                && state.world.yoda.is_some()
                && state.world.weapon.is_some()
                && let Move::Walk(heading) = step
                && let Some(ahead) = heading.from(state.world.hero.position)
                && state.world.zone_state().characters.iter().any(|placed| {
                    placed.position == ahead
                        && fight::is_enemy(game, placed)
                        && goals::can_die(game, placed)
                })
            {
                plan.swings += 1;
                plan.still = 0;
                self.moves = fight::swing().into();
                return Some(Intent::Hold(Buttons::NONE));
            }
            if plan.still > STILL_TICKS {
                if let Move::Walk(heading) | Move::Bump(heading) = step {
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
        // The whip hits in the heading of the hero: a press against the cell ahead turns him.
        // When that starts a text, the mouse turns him back after it, so then the mouse
        // turns him.
        if let Deed::Swing { heading, .. } = plan.goal.deed
            && plan.deed == 0
            && state.world.hero.heading != heading
        {
            plan.still += 1;
            if plan.still > STILL_TICKS {
                let mark = mark_for(&self.marks, self.world_mark, plan.goal.key);
                self.tries.count(plan.goal.key, mark);
                self.plan = None;
                return None;
            }
            let ahead = heading.from(state.world.hero.position);
            return Some(match ahead {
                // A cursor that is there already does not turn him: then a press does.
                Some(at) if state.controls.cursor.is_some() && plan.still <= STILL_TICKS / 2 => {
                    Intent::Face { at }
                }
                _ => Intent::Hold(buttons(heading)),
            });
        }
        if plan.deed == 0
            && plan.waited < LONGEST_WAIT
            && let Deed::Bump(heading) = plan.goal.deed
            && let Key::Script { zone, action } = plan.goal.key
            && zone == state.world.zone
            && moment::is_wrong(game, state, action, buttons(heading))
        {
            plan.waited += 1;
            plan.stall = 0;
            return Some(Intent::Hold(Buttons::NONE));
        }
        if plan.deed == 0 {
            let (key, heal, filled) = (plan.goal.key, plan.heal, plan.filled.take());
            self.deed_starts(key, heal, filled, state);
        }
        let plan = self.plan.as_mut()?;
        plan.deed += 1;
        let first = plan.deed == 1;
        if plan.deed > DEED_TICKS {
            if let Key::Push { zone, .. } = plan.goal.key {
                self.pushing = Some(zone);
            }
            self.plan = None;
            return None;
        }
        // A second bump on the button of a lift shuts it again.
        let is_button = self.tries.ways.contains(&plan.goal.key);
        Some(match plan.goal.deed {
            Deed::Bump(_) if is_button && first && state.controls.walking => {
                plan.deed = 0;
                Intent::Hold(Buttons::NONE)
            }
            Deed::Bump(_) if is_button && !first => Intent::Hold(Buttons::NONE),
            Deed::Bump(heading) => Intent::Hold(buttons(heading)),
            Deed::Use { .. } | Deed::Swing { .. } if state.controls.walking => {
                plan.deed = 0;
                Intent::Hold(Buttons::NONE)
            }
            Deed::Use { item, at } if first => Intent::UseAt { item, at },
            Deed::Swing { .. } if first => Intent::Hold(Buttons::ATTACK),
            Deed::Stand | Deed::Use { .. } | Deed::Swing { .. } | Deed::Kill { .. } => {
                Intent::Hold(Buttons::NONE)
            }
        })
    }

    /// What the player decided before: a still hero after a text, the moves of a fight, and
    /// an intent of the roam.
    fn queued(&mut self) -> Option<Intent> {
        if self.settle > 0 {
            self.settle -= 1;
            return Some(Intent::Hold(Buttons::NONE));
        }
        if let Some(buttons) = self.moves.pop_front() {
            return Some(Intent::Hold(buttons));
        }
        self.pending.take()
    }

    /// A hurt hero leaves the plan and goes to a person who heals.
    fn hurt(&mut self, game: &GameData, state: &GameState) {
        let health = state.world.health.value();
        // A try that healed can work again.
        if self.heal_tried.is_some_and(|(before, _)| health > before) {
            self.healed += 1;
            self.heal_tried = None;
        }
        if health >= HEAL_AT {
            self.heal_tried = None;
        }
        if self.needs_heal(game, state) && !self.plan.as_ref().is_some_and(|plan| plan.heal) {
            self.plan = None;
            self.moves.clear();
        }
    }

    /// The hero is hurt, has no healing item, and did not try a person who heals since the
    /// last damage.
    fn needs_heal(&self, game: &GameData, state: &GameState) -> bool {
        let world = &state.world;
        let health = world.health.value();
        let has_healing = world.inventory.iter().any(|&item| {
            game.tiles
                .get(usize::from(item))
                .is_some_and(|tile| tile.has(flags::HEALING))
        });
        // The droids of Yoda Stories always heal: a hero who goes back to them too early
        // never gets through the enemies.
        let heal_at = if world.yoda.is_some() {
            (HEAL_AT - HEAL_LATER * self.healed).max(LAST_HEAL)
        } else {
            HEAL_AT
        };
        health < heal_at
            && !has_healing
            && self
                .heal_tried
                .is_none_or(|(before, count)| count < HEAL_TRIES || health <= before - HEAL_AGAIN)
    }

    /// Makes a plan to a person who heals, as José in the town.
    fn heal(&mut self, atlas: &Atlas, routes: &Routes, all: &[Goal], state: &GameState) -> bool {
        let Some(goal) = all
            .iter()
            .copied()
            .filter(|goal| matches!(goal.deed, Deed::Bump(_)))
            .filter(
                |goal| matches!(goal.key, Key::Script { zone, action } if goals::heals(atlas, zone, action)),
            )
            .min_by_key(|goal| goal.cost)
        else {
            self.heal_tried = Some((state.world.health.value(), HEAL_TRIES));
            return false;
        };
        self.plan = Some(Plan {
            heal: true,
            ..Plan::to(goal, routes)
        });
        self.note(state);
        true
    }

    /// A random plan of a play that roams. `false`: the plan of a player that solves.
    fn roam(&mut self, routes: &Routes, all: &[Goal], state: &GameState) -> bool {
        let Some(roam) = &mut self.roam else {
            return false;
        };
        let world = &state.world;
        let here: Vec<usize> = (0..routes.nodes().len())
            .filter(|&node| routes.spot(node).zone == world.zone)
            .collect();
        let random_node = |roam: &mut Roam, nodes: &[usize]| -> Option<usize> {
            (!nodes.is_empty()).then(|| nodes[roam.next(nodes.len())])
        };
        let heading = |roam: &mut Roam| HEADINGS[roam.next(HEADINGS.len())];
        let goal = |node: usize, deed: Deed| Goal {
            key: Key::Roam {
                zone: routes.spot(node).zone,
            },
            node,
            deed,
            cost: 0,
            again: false,
        };
        let size = atlas_size(state);
        let chosen = match roam.next(16) {
            0..=3 => {
                let all_nodes: Vec<usize> = (0..routes.nodes().len()).collect();
                random_node(roam, &all_nodes).map(|node| goal(node, Deed::Stand))
            }
            4..=5 => random_node(roam, &here).map(|node| goal(node, Deed::Stand)),
            6..=7 if !world.inventory.is_empty() => {
                let item = world.inventory[roam.next(world.inventory.len())];
                random_node(roam, &here).and_then(|node| {
                    let at = heading(roam).from(routes.spot(node).at)?;
                    (at.x < size.0 && at.y < size.1).then(|| goal(node, Deed::Use { item, at }))
                })
            }
            8 => {
                let whip = heading(roam);
                let item = WHIP_ITEM;
                random_node(roam, &here).map(|node| {
                    goal(
                        node,
                        Deed::Swing {
                            item,
                            heading: whip,
                        },
                    )
                })
            }
            9 if !world.inventory.is_empty() => {
                let item = world.inventory[roam.next(world.inventory.len())];
                self.pending = Some(Intent::UseOnHero { item });
                return false;
            }
            _ => (!all.is_empty()).then(|| all[roam.next(all.len())]),
        };
        let Some(goal) = chosen else {
            return false;
        };
        self.plan = Some(Plan::to(goal, routes));
        self.note(state);
        true
    }

    /// The goals to kill the enemies of the zones where the hero tried a goal in vain.
    fn guards(&self, atlas: &Atlas, routes: &Routes, all: &[Goal]) -> Vec<Goal> {
        let zones: BTreeSet<u16> = all
            .iter()
            .filter(|goal| !goal.again && !matches!(goal.key, Key::Kill { .. }))
            .filter(|goal| !self.tries.allow(goal.key, self.mark_for(goal.key)))
            .map(|goal| goal.key.zone())
            .collect();
        zones
            .into_iter()
            .flat_map(|zone| goals::guards(atlas, routes, zone))
            .collect()
    }

    /// After the death of an enemy, the hero tries the goals of its zone again.
    fn forget_guarded(&mut self, game: &GameData, atlas: &Atlas) {
        let Some((zone, before)) = self.guarded else {
            return;
        };
        let now = atlas
            .zone(zone)
            .map_or(0, |state| goals::living_enemies(game, state).count());
        if now < before {
            self.tries.forget(zone);
            self.guarded = None;
        }
    }

    /// The next deed of the list from the search in copies of the game. It looks once at
    /// each state of a zone.
    fn next_thought(
        &mut self,
        game: &GameData,
        state: &GameState,
        routes: &Routes,
        all: &[Goal],
    ) -> Option<Goal> {
        const MOST_TRIES: u32 = 5;
        let world = &state.world;
        if self.thoughts.is_empty() && self.thought_of.insert(ahead::hash(state)) {
            self.thoughts = ahead::find(game, state).unwrap_or_default().into();
            self.thought_tries = 0;
            if let Some(first) = self.thoughts.front() {
                const MOST: u32 = 4;
                let count = self.thought_first.entry(first.key).or_default();
                *count += 1;
                if *count > MOST {
                    self.thoughts.clear();
                }
            }
            if !self.thoughts.is_empty() {
                self.trace.push(format!("thought: {:?}", self.thoughts));
            }
        }
        // An enemy can take the hero away before the deed, so the step stays in the list
        // until its deed starts.
        let step = *self.thoughts.front()?;
        self.thought_tries += 1;
        if self.thought_tries > MOST_TRIES {
            self.thoughts.clear();
            return None;
        }
        let goal = all
            .iter()
            .find(|goal| goal.key == step.key)
            .and_then(|goal| {
                let (node, _) = routes.node(world.zone, step.from)?;
                Some(Goal {
                    node,
                    deed: step.deed,
                    ..*goal
                })
            });
        if goal.is_none() {
            self.thoughts.clear();
        }
        goal
    }

    /// Remembers where the last script took the hero, when that is another zone. The
    /// flights of the ship are goals and not ways.
    fn note_ride(&mut self, game: &GameData, state: &GameState) {
        let world = &state.world;
        if !world.hero.visible {
            return;
        }
        let has_ship = |zone: u16| {
            game.hotspots
                .get(&zone)
                .into_iter()
                .flatten()
                .any(|hotspot| da_engine::yoda::SHIP_KINDS.contains(&hotspot.kind))
        };
        let ride = |&(zone, _): &(u16, usize)| {
            zone != world.zone && !(world.yoda.is_some() && has_ship(zone) && has_ship(world.zone))
        };
        if let Some(script) = self.started.take().filter(ride) {
            self.rides.insert(script, (world.zone, world.hero.position));
        }
    }

    /// Makes a plan for the best goal.
    #[expect(
        clippy::too_many_lines,
        reason = "one choice after the other, in order"
    )]
    fn choose(&mut self, game: &GameData, state: &GameState) -> bool {
        self.note_ride(game, state);
        let mut atlas = Atlas::new(game, &state.world).with_rides(self.rides.clone());
        self.forget_guarded(game, &atlas);
        let routes = atlas.routes(&self.blocked);
        let all = goals(&atlas, &routes);
        self.tries.ways = (all.iter())
            .filter(|goal| matches!(goal.deed, Deed::Bump(_)) && atlas.opens_way(goal.key))
            .map(|goal| goal.key)
            .collect();
        if self.needs_heal(game, state) && self.heal(&atlas, &routes, &all, state) {
            return true;
        }
        if self.roam(&routes, &all, state) {
            return true;
        }
        let weak = is_weak(game, state);
        let danger = |goal: &Goal| {
            weak && atlas
                .zone(goal.key.zone())
                .is_some_and(|zone| fight::has_enemies(game, zone))
        };
        let is_undone = |goal: &&Goal| match goal.key {
            Key::Script { zone, action } => self
                .last_scripts
                .get(&zone)
                .is_some_and(|&last| last != action && atlas.undoes(zone, action, last)),
            _ => false,
        };
        let undone: HashSet<Key> = all.iter().filter(is_undone).map(|goal| goal.key).collect();
        let most_flights = if self.tries.patient {
            PATIENT_FLIGHTS
        } else {
            MOST_FLIGHTS
        };
        let best = loop {
            let best = all
                .iter()
                .copied()
                .filter(|goal| self.tries.allow(goal.key, self.mark_for(goal.key)))
                .filter(|goal| !self.tries.is_tired_of(goal))
                .filter(|goal| {
                    let is_flight_back = goal.again && matches!(goal.key, Key::Fly { .. });
                    !is_flight_back || self.flights < most_flights
                })
                .min_by_key(|goal| {
                    let undoes = undone.contains(&goal.key);
                    let turns_back = self.came_from == Some(goal.key.zone());
                    let price = u32::from(undoes) * UNDONE + u32::from(turns_back) * TURN_BACK;
                    (
                        danger(goal),
                        goal.cost + self.tries.price(goal.key, self.mark_for(goal.key)) + price,
                    )
                });
            let harm = best.filter(|goal| {
                goal.key.zone() == state.world.zone
                    && ahead::closes_way(game, state, goal, routes.spot(goal.node).at)
            });
            let Some(goal) = harm else {
                break best;
            };
            self.tries.count(goal.key, self.mark_for(goal.key));
        };
        let opened = self.opened_by_push(state.world.zone, &all);
        let best = opened.or(best);
        let go_on = (self.pushing.take() == Some(state.world.zone) || self.tries.is_time_to_push())
            && opened.is_none();
        if (go_on || best.is_none_or(|goal| goal.again)) && self.push(&mut atlas, &routes, &all) {
            self.note(state);
            return true;
        }
        let best = best.filter(|goal| !goal.again).or_else(|| {
            let guard = self
                .guards(&atlas, &routes, &all)
                .into_iter()
                .filter(|_| !weak && state.world.weapon.is_some())
                .filter(|goal| self.tries.allow(goal.key, self.mark_for(goal.key)))
                .min_by_key(|goal| goal.cost);
            self.guarded = guard.map(|goal| {
                let zone = goal.key.zone();
                let count = atlas
                    .zone(zone)
                    .map_or(0, |state| goals::living_enemies(game, state).count());
                (zone, count)
            });
            guard.or(best)
        });
        if let Some(goal) = self.next_thought(game, state, &routes, &all) {
            self.plan = Some(Plan::to(goal, &routes));
            self.note(state);
            return true;
        }
        let Some(goal) = best else {
            return false;
        };
        self.tries.choose(goal.key);
        // The flight can start on the way to the ship, so before the deed.
        if matches!(goal.key, Key::Fly { .. }) {
            self.tries.count(goal.key, self.mark_for(goal.key));
        }
        self.plan = Some(Plan::to(goal, &routes));
        self.note(state);
        true
    }

    /// A goal in `zone` that was not there before the pushes of now: the next push could
    /// close it again.
    fn opened_by_push(&self, zone: u16, all: &[Goal]) -> Option<Goal> {
        let (pushed_in, known) = self.before_push.as_ref()?;
        let nothing_tried = |key| self.tries.price(key, self.mark_for(key)) == 0;
        all.iter()
            .copied()
            .filter(|goal| zone == *pushed_in && goal.key.zone() == zone)
            .filter(|goal| matches!(goal.key, Key::Script { .. }) && !known.contains(&goal.key))
            .filter(|goal| nothing_tried(goal.key))
            .filter(|goal| self.tries.allow(goal.key, self.mark_for(goal.key)))
            .min_by_key(|goal| goal.cost)
    }

    /// Makes a plan that pushes objects.
    fn push(&mut self, atlas: &mut Atlas, routes: &Routes, all: &[Goal]) -> bool {
        /// A zone where so many pushes did not help keeps its objects.
        const MOST_IN_ZONE: u32 = 150;
        let known: HashSet<Key> = all.iter().map(|goal| goal.key).collect();
        let mut zones: Vec<(u32, u16)> = routes
            .zones()
            .filter(|&zone| push::has_objects(atlas, zone))
            .filter(|zone| {
                self.pushes_in
                    .get(zone)
                    .is_none_or(|&count| count < MOST_IN_ZONE)
            })
            .filter_map(|zone| Some((routes.nearest(zone)?.1.cost, zone)))
            .collect();
        zones.sort_unstable();
        let searches = [push::QUICK, push::DEEP]
            .into_iter()
            .flat_map(|most| zones.iter().map(move |&(_, zone)| (most, zone)));
        for (most, zone) in searches {
            let search = if most == push::DEEP {
                let zone_mark = atlas.zone(zone).map_or(0, mark);
                (zone, zone_mark ^ useful_items(atlas, zone))
            } else {
                (zone, depends_on(atlas, routes, zone))
            };
            let failed = if most == push::DEEP {
                &self.no_deep_push
            } else {
                &self.no_push
            };
            if failed.contains(&search) {
                continue;
            }
            let allow =
                |key| self.tries.allow(key, self.mark_for(key)) && !self.pushed.contains(&key);
            let best = self.filled.get(&zone).cloned().unwrap_or_default();
            let Some(shove) = push::find(atlas, routes, &known, zone, most, &best, allow) else {
                if most == push::DEEP {
                    self.no_deep_push.insert(search);
                } else {
                    self.no_push.insert(search);
                }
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
                end: Some(shove.end),
                way: shove.way.into(),
                still: 0,
                nearest: usize::MAX,
                stall: 0,
                waited: 0,
                deed: 0,
                heal: false,
                swings: 0,
                filled: Some((zone, shove.filled)),
                hunt: None,
            });
            *self.pushes_in.entry(zone).or_default() += 1;
            self.before_push = Some((zone, known));
            return true;
        }
        false
    }

    /// The world map: for each cell its zone, `+` when the hero was there, and `!` when he
    /// cannot go there now. Then the items of each cell, with `*` when it is solved and `=`
    /// when it is finished.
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
        let items = |cell: &da_engine::generator::Cell| {
            let zone = cell.zone?;
            let needs = [cell.needed_item, cell.second_needed_item];
            let gives = [cell.given_item, cell.second_given_item];
            if needs.iter().chain(&gives).all(Option::is_none) {
                return None;
            }
            let list = |items: [Option<u16>; 2]| {
                items
                    .into_iter()
                    .flatten()
                    .fold(String::new(), |text, item| {
                        let name = game.tile_names.get(&item).map_or("", String::as_str);
                        format!("{text} {item} {name}")
                    })
            };
            Some(format!(
                "zone {zone} kind {}{}{}: needs{}, gives{}\n",
                cell.kind.unwrap_or(0),
                if cell.solved { "*" } else { "" },
                if cell.finished { "=" } else { "" },
                list(needs),
                list(gives),
            ))
        };
        map.cells
            .chunks(da_engine::generator::SIDE)
            .map(|row| row.iter().map(cell).collect::<String>() + "\n")
            .chain(map.cells.iter().filter_map(items))
            .collect()
    }

    /// A zone as it is now: `o` can be pushed, `#` stops the hero, `.` is in reach, and the
    /// list of the item hotspots and of the characters.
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
        let objects: Vec<_> = push::objects(&atlas, &now)
            .into_iter()
            .map(|at| (at.x, at.y, now.tile(at, da_engine::OBJECT_LAYER)))
            .collect();
        let _ = writeln!(text, "objects to push: {objects:?}");
        // The scripts keep notes in floor tiles.
        let first = game.zones.get(usize::from(zone));
        let floor: Vec<_> = (0..now.zone.height)
            .flat_map(|y| (0..now.zone.width).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                let is = now.zone.cell(x, y)?[0];
                (first?.cell(x, y)?[0] != is).then_some((x, y, is))
            })
            .collect();
        let _ = writeln!(text, "changed floor: {floor:?}");
        for (index, placed) in now.characters.iter().enumerate() {
            let _ = writeln!(
                text,
                "character {index}: {:?} at {},{} enabled {} damage {}",
                placed.character,
                placed.position.x,
                placed.position.y,
                placed.enabled,
                placed.damage
            );
        }
        let off: Vec<usize> = (now.actions_enabled.iter().enumerate())
            .filter(|(_, enabled)| !**enabled)
            .map(|(index, _)| index)
            .collect();
        let _ = writeln!(
            text,
            "counter {}, random {}, sector counter {}, scripts off {off:?}",
            now.counter, now.random, now.sector_counter
        );
        text
    }

    /// The goals in `zone` now, and what a search for pushes finds there, for a look at a
    /// stuck play.
    #[must_use]
    pub fn probe_push(game: &GameData, state: &GameState, zone: u16) -> String {
        let mut atlas = Atlas::new(game, &state.world);
        let routes = atlas.routes(&Blocked::new());
        let all = goals(&atlas, &routes);
        let known: HashSet<Key> = all.iter().map(|goal| goal.key).collect();
        let mut text = String::new();
        if zone == state.world.zone {
            let _ = writeln!(text, "ahead: {:?}", ahead::find(game, state));
        }
        for goal in all.iter().filter(|goal| goal.key.zone() == zone) {
            let _ = writeln!(
                text,
                "goal: {:?} {:?} cost {}",
                goal.key, goal.deed, goal.cost
            );
        }
        let _ = match push::find(
            &mut atlas,
            &routes,
            &known,
            zone,
            push::DEEP,
            &push::Filled::new(),
            |_| true,
        ) {
            Some(shove) => {
                let moves = shove
                    .way
                    .iter()
                    .filter(|(_, step)| matches!(step, Move::Push(_) | Move::Pull(_)));
                write!(
                    text,
                    "pushes: {:?} in {} steps: {:?}",
                    shove.key,
                    shove.way.len(),
                    moves
                        .map(|(spot, step)| (spot.at, step))
                        .collect::<Vec<_>>(),
                )
            }
            None => write!(text, "pushes: nothing new"),
        };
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
            .enumerate()
            .filter(|(index, cell)| {
                !cell.solved && cell.needed_item.is_some() && still_blocks(map, &routes, *index)
            })
            .map(|(_, cell)| cell)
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
        /// After so many starts from one cell the hero goes on past the enemies.
        const CAREFUL_STARTS: u32 = 2;
        const BRAVE_TICKS: u32 = 40;
        let Some(plan) = &self.plan else {
            return;
        };
        let start = (plan.goal.key, state.world.zone, state.world.hero.position);
        let starts = self.starts.entry(start).or_default();
        *starts += 1;
        if *starts > CAREFUL_STARTS {
            self.brave = BRAVE_TICKS;
        }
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

/// A cell without a gate (a block or a tunnel) stops the hero only while he cannot reach
/// its zone, a zone around it, or for a tunnel the zone at its other end, and was never
/// there. The world keeps such a cell unsolved after the hero passed it.
fn still_blocks(map: &WorldMap, routes: &Routes, index: usize) -> bool {
    const TUNNEL_KINDS: [u16; 2] = [6, 7];
    let cell = &map.cells[index];
    if cell.gate.is_some() {
        return true;
    }
    let open = |other: &Cell| {
        other.visited || other.zone.is_none_or(|zone| routes.nearest(zone).is_some())
    };
    let (x, y) = (index % SIDE, index / SIDE);
    let around = [(0, -1), (0, 1), (-1, 0), (1, 0)]
        .into_iter()
        .filter_map(|(dx, dy)| Some((x.checked_add_signed(dx)?, y.checked_add_signed(dy)?)))
        .filter(|&(x, y)| x < SIDE && y < SIDE)
        .map(|(x, y)| &map.cells[y * SIDE + x]);
    let is_tunnel = |other: &Cell| other.kind.is_some_and(|kind| TUNNEL_KINDS.contains(&kind));
    let mut other_ends = map.cells.iter().filter(|other| {
        is_tunnel(cell) && is_tunnel(other) && other.needed_item == cell.needed_item
    });
    !(open(cell) && around.into_iter().all(&open) && other_ends.all(open))
}

/// The hero has no weapon, or he is hurt and has no healing item: he keeps away from
/// enemies when he can.
fn is_weak(game: &GameData, state: &GameState) -> bool {
    const HURT: i16 = 130;
    let world = &state.world;
    let has = |flag: u32| {
        world
            .inventory
            .iter()
            .any(|&item| has_flags(game, item, flag))
    };
    world.weapon.is_none() || (world.health.value() < HURT && !has(flags::HEALING))
}

/// The width and height of the zone of the hero.
fn atlas_size(state: &GameState) -> (usize, usize) {
    let zone = &state.world.zone_state().zone;
    (zone.width, zone.height)
}

fn step_buttons(step: Move) -> Buttons {
    match step {
        Move::Walk(heading) | Move::Bump(heading) => buttons(heading),
        Move::Push(heading) | Move::Pull(heading) => buttons(heading).with(Buttons::PUSH),
        Move::Stay | Move::Use { .. } => Buttons::NONE,
    }
}

fn has_flags(game: &GameData, item: u16, flag: u32) -> bool {
    game.tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.has(flag))
}

fn mark(zone: &ZoneState) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&zone.actions_enabled, zone.counter, zone.sector_counter).hash(&mut hasher);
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
    // A person says the same each time: an item for him is another goal.
    if matches!(key, Key::Talk { .. }) {
        return 0;
    }
    marks.get(&key.zone()).copied().unwrap_or(0) ^ world_mark
}

/// The items of the hero that the scripts and the cell of the zone ask for, as a hash.
fn useful_items(atlas: &Atlas, zone: u16) -> u64 {
    let needed = atlas
        .map()
        .and_then(|map| map.cells.iter().find(|cell| cell.zone == Some(zone)))
        .map(|cell| [cell.needed_item, cell.second_needed_item]);
    let asks_for = |item: u16| {
        needed.is_some_and(|needed| needed.contains(&Some(item)))
            || atlas
                .actions(zone)
                .iter()
                .flat_map(|action| &action.conditions)
                .any(|condition| match condition.opcode {
                    c::USE_ITEM_ON => condition.arguments[4] == i16::try_from(item).unwrap_or(-1),
                    c::HAS_ITEM => condition.arguments[0] == i16::try_from(item).unwrap_or(-1),
                    _ => false,
                })
    };
    let items: BTreeSet<u16> = atlas
        .world
        .inventory
        .iter()
        .copied()
        .filter(|&item| asks_for(item))
        .collect();
    let mut hasher = DefaultHasher::new();
    items.hash(&mut hasher);
    hasher.finish()
}

/// What a search for pushes depends on: the zone, the items and the cells in reach.
fn depends_on(atlas: &Atlas, routes: &Routes, zone: u16) -> u64 {
    let mut hasher = DefaultHasher::new();
    atlas.zone(zone).map(mark).hash(&mut hasher);
    useful_items(atlas, zone).hash(&mut hasher);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_roam_gives_the_same_numbers_for_the_same_seed_and_all_of_a_range() {
        let numbers = |seed| {
            let Some(mut roam) = Player::roaming(seed).roam else {
                panic!("a roaming player");
            };
            (0..200).map(|_| roam.next(8)).collect::<Vec<_>>()
        };
        assert_eq!(numbers(7), numbers(7));
        assert_ne!(numbers(7), numbers(8));
        let seen: HashSet<usize> = numbers(7).into_iter().collect();
        assert_eq!(seen, (0..8).collect());
    }

    #[test]
    fn a_player_that_solves_makes_no_random_choices() {
        assert!(Player::new().roam.is_none());
        assert!(Player::roaming(0).roam.is_some_and(|roam| roam.random != 0));
    }

    #[test]
    fn a_person_says_the_same_after_a_change_of_the_world() {
        let zone = 5;
        let marks = |mark| HashMap::from([(zone, mark)]);
        let talk = Key::Talk { zone, x: 1, y: 2 };
        assert_eq!(mark_for(&marks(3), 7, talk), mark_for(&marks(4), 8, talk));
        let visit = Key::Visit { zone };
        assert_ne!(mark_for(&marks(3), 7, visit), mark_for(&marks(4), 7, visit));
    }

    #[test]
    fn the_buttons_of_each_heading_go_that_way() {
        assert_eq!(buttons(Heading::UP_LEFT), Buttons::UP_LEFT);
        assert_eq!(buttons(Heading::new(0, 0)), Buttons::NONE);
        let push = step_buttons(Move::Push(Heading::RIGHT));
        assert_eq!(push, Buttons::RIGHT.with(Buttons::PUSH));
        assert_eq!(step_buttons(Move::Stay), Buttons::NONE);
    }
}
