//! A scripted player for the benchmarks: from the same world seed it plays the same game,
//! on each platform. It does what a player does in the first minutes: it talks to the
//! characters (Marcus first), takes the items they give, equips a weapon, fights, pushes
//! blocks, walks about and goes into the zones next to the current zone.
//!
//! Give [`Play::autoplay`] each frame, before the frame of the front end.

use std::collections::BTreeSet;
use std::time::Duration;

use da_engine::OBJECT_LAYER;
use da_engine::{Buttons, Event, Position};
use da_formats::tile::flags;
use da_formats::zone_extras::hotspot_kind;
use da_input::{Change, Device, DeviceKind, Transition};

use crate::{Action, Play};

/// The world seeds of the benchmarks: three worlds, each with other zones.
pub const BENCHMARK_SEEDS: [i32; 3] = [11, 2024, 90_210];

/// The device of the scripted player.
const DEVICE: Device = Device::new(DeviceKind::Program, 7);
/// The frames that a task can take at most (at 60 frames each second).
const TASK_FRAMES: u64 = 360;
/// The frames between two presses of the action button.
const PRESS_FRAMES: u64 = 30;
/// The frames that a press holds the action button: longer than a game tick, so that the
/// game sees it.
const HOLD_FRAMES: u64 = 12;
/// The buttons that the player presses and lets go.
const PRESSES: Buttons = Buttons::ACTION.with(Buttons::ATTACK);

/// What the scripted player does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    /// Walks into the nearest character that is not an enemy: it talks.
    Talk,
    /// Walks into the nearest item of the zone: the hero takes it.
    Take,
    /// Walks through the nearest door into a building.
    Enter,
    /// Equips a weapon.
    Arm,
    /// Walks next to the nearest enemy and attacks.
    Fight,
    /// Holds the push button and walks into the nearest block that moves, or in one
    /// direction.
    Push(Buttons),
    /// Walks to a free cell of the zone.
    Wander,
    /// Walks to the edge of the zone and on, into the zone next to it.
    Leave(Buttons),
}

/// What the scripted player did, to check that a benchmark plays a real game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoplayStats {
    /// Texts that the characters and the zone scripts said.
    pub texts: u32,
    /// Items that went into the inventory (also the test items of [`Action::TestItems`]).
    pub items: u32,
    /// Zone changes.
    pub zone_changes: u32,
    /// The zones that the hero went into.
    pub zones: BTreeSet<u16>,
    /// Presses of the action button out of texts (attacks).
    pub attacks: u32,
    /// Blocks that the hero pushed or pulled.
    pub pushes: u32,
    /// Whether the hero had a weapon.
    pub armed: bool,
}

/// The state of the scripted player. Make one for each game with [`Autoplay::new`].
#[derive(Debug, Clone)]
pub struct Autoplay {
    random: u32,
    frame: u64,
    task: Task,
    task_start: u64,
    /// The task ended before its time.
    done: bool,
    /// The cell that the task walks to, and whether the hero bumps into it at the end
    /// (it is not free): a talk, a take, a push or an attack.
    goal: Option<(Position, bool)>,
    /// The hero is at the goal, or next to it for a bump.
    arrived: bool,
    arrived_at: u64,
    /// How many times each task ran in each zone.
    done_tasks: std::collections::BTreeMap<(u16, u8), u8>,
    /// The buttons that the player holds.
    held: Buttons,
    /// The frame of the last press of the action button.
    last_press: u64,
    zone: Option<u16>,
    stats: AutoplayStats,
}

impl Autoplay {
    /// A player whose random choices come from `seed`.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self {
            random: seed.wrapping_mul(0x9E37_79B9) | 1,
            frame: 0,
            task: Task::Talk,
            task_start: 0,
            done: false,
            goal: None,
            done_tasks: std::collections::BTreeMap::new(),
            arrived: false,
            arrived_at: 0,
            held: Buttons::NONE,
            last_press: 0,
            zone: None,
            stats: AutoplayStats::default(),
        }
    }

    #[must_use]
    pub const fn stats(&self) -> &AutoplayStats {
        &self.stats
    }

    fn next_random(&mut self) -> u32 {
        // xorshift32: the same numbers on each platform.
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        x
    }

    fn pick<T: Copy>(&mut self, choices: &[T]) -> Option<T> {
        let count = u32::try_from(choices.len())
            .ok()
            .filter(|&count| count > 0)?;
        let index = usize::try_from(self.next_random() % count).ok()?;
        choices.get(index).copied()
    }

    /// Whether the task was done in the current zone the times given, or more.
    fn done_in_zone(&self, task: Task, times: u8) -> bool {
        let key = (self.zone.unwrap_or(0), task_key(task));
        self.done_tasks.get(&key).copied().unwrap_or(0) >= times
    }
}

/// A number for each kind of task, for [`Autoplay::done_in_zone`].
const fn task_key(task: Task) -> u8 {
    match task {
        Task::Talk => 0,
        Task::Take => 1,
        Task::Enter => 2,
        Task::Arm => 3,
        Task::Fight => 4,
        Task::Push(_) => 5,
        Task::Wander => 6,
        Task::Leave(_) => 7,
    }
}

fn distance(a: Position, b: Position) -> usize {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

/// The walk button from `from` toward `to`, on the longer axis.
fn direction(from: Position, to: Position) -> Buttons {
    if from.x.abs_diff(to.x) >= from.y.abs_diff(to.y) {
        if to.x > from.x {
            Buttons::RIGHT
        } else {
            Buttons::LEFT
        }
    } else if to.y > from.y {
        Buttons::DOWN
    } else {
        Buttons::UP
    }
}

impl Play {
    /// Gives the input of `player` for the frame at `time` of the front-end clock. Nothing
    /// happens before the first game.
    pub fn autoplay(&mut self, player: &mut Autoplay, time: Duration) {
        player.frame += 1;
        let Some(session) = &mut self.session else {
            return;
        };
        // As `Play::advance_to`: the end of a wait (a step of the edge slide) shows the next
        // picture, so the UI frame after this one draws it.
        let waits = session.waits_left();
        let outcomes = session.advance_to(&self.game, time);
        self.redraw |= session.waits_left() != waits;
        for event in outcomes.iter().flat_map(|outcome| &outcome.events) {
            let stats = &mut player.stats;
            match event {
                Event::Said { .. } => stats.texts += 1,
                Event::ItemAdded { .. } => stats.items += 1,
                Event::Pushed { .. } => stats.pushes += 1,
                _ => {}
            }
        }
        self.report(&outcomes);
        let Some(session) = &self.session else {
            return;
        };
        let state = session.state();
        let world = &state.world;
        if player.zone != Some(world.zone) {
            if player.zone.is_some() {
                player.stats.zone_changes += 1;
                player.done |= matches!(player.task, Task::Leave(_) | Task::Enter);
            }
            player.zone = Some(world.zone);
            player.stats.zones.insert(world.zone);
        }
        player.stats.armed |= world.weapon.is_some();
        let pressed = player.held.common(PRESSES);
        if !pressed.is_empty() && player.frame >= player.last_press + HOLD_FRAMES {
            self.hold(player, player.held.without(pressed), time);
            return;
        }
        let Some(state) = self.session.as_ref().map(da_session::Session::state) else {
            return;
        };
        if state.message.is_some() || state.found_item.is_some() {
            // The action button closes a text, and the attack button takes a found item.
            let button = if state.message.is_some() {
                Buttons::ACTION
            } else {
                Buttons::ATTACK
            };
            self.cancel_walk();
            self.hold(player, player.held.common(PRESSES), time);
            self.press(player, button, time);
            return;
        }
        if state.script.is_some() {
            // The hero cannot move while a zone script runs.
            return;
        }
        let task_frames = player.frame - player.task_start;
        if player.task_start == 0 || player.done || task_frames > TASK_FRAMES {
            self.hold(player, Buttons::NONE, time);
            self.cancel_walk();
            if player.task_start > 0 {
                player.task = self.next_task(player);
            }
            let key = (player.zone.unwrap_or(0), task_key(player.task));
            *player.done_tasks.entry(key).or_default() += 1;
            player.task_start = player.frame;
            player.done = false;
            player.goal = None;
            player.arrived = false;
            self.start_task(player, time);
            return;
        }
        self.go_on(player, task_frames, time);
    }

    /// The next task for what the zone has: fight the enemies, take the items, talk to the
    /// characters, push a block and go through a door once, walk about, and leave.
    fn next_task(&self, player: &mut Autoplay) -> Task {
        const SIDES: [Buttons; 4] = [Buttons::UP, Buttons::RIGHT, Buttons::DOWN, Buttons::LEFT];
        let side = player.pick(&SIDES).unwrap_or(Buttons::RIGHT);
        let armed = self
            .session
            .as_ref()
            .is_some_and(|session| session.state().world.weapon.is_some());
        let choices = [
            (Task::Arm, !armed && player.stats.texts > 0, 1),
            (Task::Fight, self.nearest_enemy().is_some(), 3),
            (Task::Take, self.nearest_item().is_some(), 2),
            (
                Task::Talk,
                self.nearest_cell(flags::CHARACTER, flags::ENEMY).is_some(),
                1,
            ),
            (
                Task::Push(side),
                self.nearest_cell(flags::PUSHABLE, 0).is_some(),
                1,
            ),
            (Task::Enter, self.door(hotspot_kind::DOOR_IN).is_some(), 1),
            (Task::Wander, true, 1),
        ];
        choices
            .into_iter()
            .find(|&(task, there, times)| there && !player.done_in_zone(task, times))
            .map_or(Task::Leave(side), |(task, _, _)| task)
    }

    fn start_task(&mut self, player: &mut Autoplay, time: Duration) {
        player.goal = match player.task {
            Task::Talk => self
                .nearest_cell(flags::CHARACTER, flags::ENEMY)
                .map(|at| (at, true)),
            Task::Take => self.nearest_item(),
            Task::Enter => self.door(hotspot_kind::DOOR_IN).map(|at| (at, false)),
            Task::Arm => {
                let armed = self
                    .session
                    .as_ref()
                    .is_some_and(|session| session.state().world.weapon.is_some());
                if !armed {
                    self.program(Action::TestItems, time);
                    self.program(Action::NextWeapon, time);
                }
                None
            }
            Task::Fight => self.nearest_enemy().map(|at| (at, true)),
            Task::Push(_) => self.nearest_cell(flags::PUSHABLE, 0).map(|at| (at, true)),
            Task::Wander => self
                .free_cells(None)
                .and_then(|cells| player.pick(&cells))
                .map(|at| (at, false)),
            Task::Leave(side) => self
                .door(hotspot_kind::DOOR_OUT)
                .filter(|&door| Some(door) != self.hero())
                .or_else(|| {
                    self.free_cells(Some(side))
                        .and_then(|cells| player.pick(&cells))
                })
                .map(|at| (at, false)),
        };
        if player.goal.is_none() && !matches!(player.task, Task::Push(_) | Task::Leave(_)) {
            player.done = true;
        }
    }

    fn go_on(&mut self, player: &mut Autoplay, task_frames: u64, time: Duration) {
        if self.walk_target().is_some() {
            return;
        }
        if player.task == Task::Fight && task_frames.is_multiple_of(60) {
            player.goal = self.nearest_enemy().map(|at| (at, true));
            player.arrived = false;
        }
        let hero = self.hero();
        if let (Some((goal, bump)), false, Some(hero)) = (player.goal, player.arrived, hero) {
            let near = if bump {
                distance(hero, goal) == 1
            } else {
                hero == goal
            };
            if near {
                player.arrived = true;
                player.arrived_at = player.frame;
                if bump {
                    // A held walk button bumps as a player does with the keyboard.
                    self.hold(player, direction(hero, goal), time);
                }
                return;
            }
            match self.path_step(hero, goal, bump) {
                Some(next) => self.walk_into(next),
                // The enemies come to the hero.
                None if player.task == Task::Fight => player.arrived = true,
                None => player.done = true,
            }
            return;
        }
        match player.task {
            Task::Fight if player.arrived => {
                player.stats.attacks += u32::from(self.press(player, Buttons::ATTACK, time));
            }
            Task::Push(_)
                if task_frames > 150
                    || (player.arrived && player.frame > player.arrived_at + 120) =>
            {
                player.done = true;
            }
            Task::Push(side) => {
                let toward = match (player.goal, hero) {
                    (Some((goal, _)), Some(hero)) => direction(hero, goal),
                    _ => side,
                };
                self.hold(player, Buttons::PUSH.with(toward), time);
            }
            Task::Leave(side) => self.hold(player, side, time),
            Task::Talk | Task::Take if player.arrived && player.frame > player.arrived_at + 30 => {
                self.hold(player, Buttons::NONE, time);
                player.done = true;
            }
            Task::Talk | Task::Take if player.arrived => {}
            _ if task_frames > 30 => player.done = true,
            _ => {}
        }
    }

    fn hero(&self) -> Option<Position> {
        Some(self.session.as_ref()?.state().world.hero.position)
    }

    /// The first cell of the shortest walk over free cells from `hero` to `goal`, or to a
    /// cell next to it for a bump.
    fn path_step(&self, hero: Position, goal: Position, bump: bool) -> Option<Position> {
        let reached = |at: Position| {
            if bump {
                distance(at, goal) == 1
            } else {
                at == goal
            }
        };
        let (width, from) = self.search(hero, Some(goal))?;
        let index = |at: Position| at.y * width + at.x;
        let mut step = (0..from.len())
            .map(|i| Position {
                x: i % width,
                y: i / width,
            })
            .filter(|&at| from[index(at)].is_some() && reached(at))
            .min_by_key(|&at| distance(at, hero))?;
        while let Some(back) = from[index(step)].filter(|&back| back != hero) {
            step = back;
        }
        Some(step)
    }

    /// A walk search over the free cells of the zone from `hero` (also onto `goal`): the
    /// zone width, and for each cell the cell that the walk comes from, or `None` when the
    /// hero cannot walk there.
    fn search(
        &self,
        hero: Position,
        goal: Option<Position>,
    ) -> Option<(usize, Vec<Option<Position>>)> {
        let zone = self.session.as_ref()?.state().world.zone_state();
        let (width, height) = (zone.zone.width, zone.zone.height);
        let index = |at: Position| at.y * width + at.x;
        let mut from: Vec<Option<Position>> = vec![None; width * height];
        let mut queue = std::collections::VecDeque::from([hero]);
        *from.get_mut(index(hero))? = Some(hero);
        while let Some(at) = queue.pop_front() {
            if Some(at) == goal {
                continue;
            }
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let (Some(x), Some(y)) = (at.x.checked_add_signed(dx), at.y.checked_add_signed(dy))
                else {
                    continue;
                };
                let next = Position { x, y };
                if x < width
                    && y < height
                    && from[index(next)].is_none()
                    && (Some(next) == goal || zone.is_free(&self.game, next))
                {
                    from[index(next)] = Some(at);
                    queue.push_back(next);
                }
            }
        }
        Some((width, from))
    }

    /// Starts and ends the walk of the session to `target`, which ends next to a blocked
    /// target with a bump: a talk, a push or an attack.
    fn walk_into(&mut self, target: Position) {
        if let Some(session) = &mut self.session {
            session.walk_to(target);
        }
    }

    fn program(&mut self, action: Action, time: Duration) {
        for change in [Change::Down, Change::Up] {
            self.input(Transition {
                device: DEVICE,
                action,
                change,
                time,
            });
        }
    }

    /// Holds `buttons` in place of the buttons that `player` holds now.
    fn hold(&mut self, player: &mut Autoplay, buttons: Buttons, time: Duration) {
        if player.held == buttons {
            return;
        }
        for (button, change) in [(player.held, Change::Up), (buttons, Change::Down)] {
            for one in button.each() {
                self.input(Transition {
                    device: DEVICE,
                    action: Action::Button(one),
                    change,
                    time,
                });
            }
        }
        player.held = buttons;
    }

    /// Presses `button` (it goes up after [`HOLD_FRAMES`]) when the last press is old enough;
    /// gives whether it did.
    fn press(&mut self, player: &mut Autoplay, button: Buttons, time: Duration) -> bool {
        if player.frame < player.last_press + PRESS_FRAMES {
            return false;
        }
        player.last_press = player.frame;
        self.hold(player, player.held.with(button), time);
        true
    }

    /// The nearest enabled character of the zone that is an enemy, or an enemy tile.
    fn nearest_enemy(&self) -> Option<Position> {
        let world = &self.session.as_ref()?.state().world;
        let hero = world.hero.position;
        world
            .zone_state()
            .characters
            .iter()
            .filter(|placed| placed.enabled && placed.character.is_some())
            .map(|placed| placed.position)
            .chain(self.nearest_cell(flags::ENEMY, 0))
            .min_by_key(|at| distance(*at, hero))
    }

    /// The nearest cell of the zone whose object tile has all of `with` and none of
    /// `without`.
    fn nearest_cell(&self, with: u32, without: u32) -> Option<Position> {
        let world = &self.session.as_ref()?.state().world;
        let hero = world.hero.position;
        let zone = world.current_zone();
        (0..zone.height)
            .flat_map(|y| (0..zone.width).map(move |x| Position { x, y }))
            .filter(|at| {
                zone.cell(at.x, at.y)
                    .and_then(|cell| cell[OBJECT_LAYER])
                    .and_then(|tile| self.game.tiles.get(usize::from(tile)))
                    .is_some_and(|tile| tile.flags & with == with && tile.flags & without == 0)
            })
            .min_by_key(|at| distance(*at, hero))
    }

    /// The nearest item of the zone: an item tile, or an enabled hotspot that gives an
    /// item. The hero bumps into a cell that is not free, and walks onto a free one.
    fn nearest_item(&self) -> Option<(Position, bool)> {
        let world = &self.session.as_ref()?.state().world;
        let hero = world.hero.position;
        let zone = world.zone_state();
        zone.hotspots
            .iter()
            .filter(|hotspot| {
                hotspot.enabled != 0
                    && hotspot.argument.is_some()
                    && hotspot_kind::GIVES_ITEM.contains(&hotspot.kind)
            })
            .map(|hotspot| Position {
                x: usize::from(hotspot.x),
                y: usize::from(hotspot.y),
            })
            .chain(self.nearest_cell(flags::ITEM, 0))
            .filter(|&at| at != hero)
            .min_by_key(|&at| distance(at, hero))
            .map(|at| (at, !zone.is_free(&self.game, at)))
    }

    /// The nearest door of `kind`: into a building, or out of it.
    fn door(&self, kind: u32) -> Option<Position> {
        let world = &self.session.as_ref()?.state().world;
        let hero = world.hero.position;
        world
            .zone_state()
            .hotspots
            .iter()
            .filter(|hotspot| hotspot.enabled != 0 && hotspot.kind == kind)
            .map(|hotspot| Position {
                x: usize::from(hotspot.x),
                y: usize::from(hotspot.y),
            })
            .min_by_key(|&at| distance(at, hero))
    }

    /// The free cells of the zone, or of one of its edges.
    fn free_cells(&self, edge: Option<Buttons>) -> Option<Vec<Position>> {
        let world = &self.session.as_ref()?.state().world;
        let zone = world.zone_state();
        let (width, height) = (zone.zone.width, zone.zone.height);
        let on_edge = |at: &Position| match edge {
            None => true,
            Some(Buttons::UP) => at.y == 0,
            Some(Buttons::DOWN) => at.y + 1 == height,
            Some(Buttons::LEFT) => at.x == 0,
            Some(_) => at.x + 1 == width,
        };
        let hero = world.hero.position;
        let (_, from) = self.search(hero, None)?;
        let cells: Vec<Position> = (0..height)
            .flat_map(|y| (0..width).map(move |x| Position { x, y }))
            .filter(on_edge)
            .filter(|&at| at != hero && from.get(at.y * width + at.x).is_some_and(Option::is_some))
            .collect();
        (!cells.is_empty()).then_some(cells)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use da_formats::GameData;

    use super::{Autoplay, BENCHMARK_SEEDS, Play};

    /// In one minute of each benchmark seed, the player talks, takes an item, gets a
    /// weapon, attacks and goes into other zones.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_player_plays_a_real_game() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
        let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
        let game = GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        for seed in BENCHMARK_SEEDS {
            let mut play = Play::new(game.clone(), 0);
            play.set_world_seed(seed);
            play.start_world().unwrap();
            let mut player = Autoplay::new(seed.unsigned_abs());
            let frame = Duration::from_micros(16_667);
            let mut time = Duration::ZERO;
            for _ in 0..3600 {
                time += frame;
                play.autoplay(&mut player, time);
                play.advance_to(time);
            }
            let stats = player.stats();
            println!("seed {seed}: {stats:?}");
            assert!(
                stats.texts > 0 && stats.armed && stats.attacks > 0,
                "{stats:?}"
            );
            assert!(stats.zones.len() > 1, "{stats:?}");
        }
    }
}
