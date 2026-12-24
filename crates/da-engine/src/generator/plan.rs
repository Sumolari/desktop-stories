//! The plan of a world: a 10 × 10 grid of marks that tells which cells get a zone and
//! which cells are puzzle gates, before any zone is chosen.

use super::Dice;

pub const SIDE: usize = 10;
pub const CELLS: usize = SIDE * SIDE;

pub const FREE: u16 = 0;
pub const NORMAL: u16 = 1;
/// A cell that gets a tunnel zone.
pub const TUNNEL: u16 = 101;
/// The end cell of a border strip: it gets the zone at the other end of a tunnel.
pub const STRIP_END: u16 = 102;
pub const STRIP: u16 = 104;
pub const CENTER: u16 = 201;
pub const LINE: u16 = 300;
/// The start of a line that continues to the west.
pub const LINE_WEST: u16 = 301;
pub const LINE_EAST: u16 = 302;
pub const LINE_NORTH: u16 = 303;
pub const LINE_SOUTH: u16 = 304;
/// A cell that must stay free.
pub const KEEP_FREE: u16 = 305;
/// A gate, or a cell with a find zone.
pub const PUZZLE: u16 = 306;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: usize,
    pub y: usize,
}

impl Point {
    #[must_use]
    pub fn index(self) -> usize {
        self.y * SIDE + self.x
    }

    #[must_use]
    pub fn from_index(index: usize) -> Self {
        Self {
            x: index % SIDE,
            y: index / SIDE,
        }
    }

    /// The neighbour in direction (`dx`, `dy`), if it is in the grid.
    #[must_use]
    pub fn step(self, dx: isize, dy: isize) -> Option<Self> {
        let x = self.x.checked_add_signed(dx)?;
        let y = self.y.checked_add_signed(dy)?;
        (x < SIDE && y < SIDE).then_some(Self { x, y })
    }

    /// 1 for the four center cells, 5 on the border (the table at `DS:0x430`).
    #[must_use]
    pub fn ring(self) -> usize {
        let edge = self
            .x
            .min(self.y)
            .min(SIDE - 1 - self.x)
            .min(SIDE - 1 - self.y);
        5 - edge
    }
}

/// West, east, north and south, the order in which the original looks at neighbours.
const NEIGHBOURS: [(isize, isize); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

pub fn cells() -> impl Iterator<Item = Point> {
    (0..CELLS).map(Point::from_index)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    marks: [u16; CELLS],
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            marks: [FREE; CELLS],
        }
    }
}

impl Plan {
    pub fn marks(&self) -> &[u16; CELLS] {
        &self.marks
    }

    pub fn get(&self, point: Point) -> u16 {
        self.marks[point.index()]
    }

    pub fn set(&mut self, point: Point, mark: u16) {
        self.marks[point.index()] = mark;
    }

    /// The mark of the neighbour, or `None` outside the grid.
    fn near(&self, point: Point, dx: isize, dy: isize) -> Option<u16> {
        point.step(dx, dy).map(|near| self.get(near))
    }

    fn set_near(&mut self, point: Point, dx: isize, dy: isize, mark: u16) {
        if let Some(near) = point.step(dx, dy) {
            self.set(near, mark);
        }
    }

    fn is_open(&self, point: Point, dx: isize, dy: isize) -> bool {
        matches!(self.near(point, dx, dy), Some(FREE | KEEP_FREE))
    }

    pub fn touches(&self, point: Point, mark: u16) -> bool {
        NEIGHBOURS
            .iter()
            .any(|&(dx, dy)| self.near(point, dx, dy) == Some(mark))
    }

    pub fn count(&self, marks: &[u16]) -> usize {
        self.marks
            .iter()
            .filter(|mark| marks.contains(mark))
            .count()
    }
}

fn is_normal(mark: u16) -> bool {
    matches!(mark, NORMAL | TUNNEL | CENTER | PUZZLE)
}

/// The two side directions of a step with this `dx`: north and south for a step west or
/// east, west and east for a step north or south.
fn sides(dx: isize) -> [(isize, isize); 2] {
    if dx == 0 {
        [(-1, 0), (1, 0)]
    } else {
        [(0, -1), (0, 1)]
    }
}

/// The counters that the three calls of [`place_ring`] share (`seg3:0x6C76`).
#[derive(Debug, Default)]
pub struct RingCounters {
    pub max_tunnels: usize,
    pub tunnels: usize,
    pub max_lines: usize,
    pub lines: usize,
}

struct RingKind {
    low: usize,
    high: usize,
    line_modulus: u16,
    line_below: u16,
    tunnel_below: u16,
}

fn ring_kind(kind: usize) -> RingKind {
    match kind {
        2 => RingKind {
            low: 3,
            high: 6,
            line_modulus: 9,
            line_below: 2,
            tunnel_below: 1,
        },
        3 => RingKind {
            low: 2,
            high: 7,
            line_modulus: 4,
            line_below: 2,
            tunnel_below: 3,
        },
        _ => RingKind {
            low: 1,
            high: 8,
            line_modulus: 5,
            line_below: 1,
            tunnel_below: 6,
        },
    }
}

const RING_TRIES: usize = 145;

/// Puts `count` cells on the square ring of `kind` (2, 3 or 4), next to cells that are
/// already on the plan (`seg3:0x6C76`).
pub fn place_ring(
    plan: &mut Plan,
    dice: &mut Dice,
    kind: usize,
    count: usize,
    counters: &mut RingCounters,
) {
    let ring = ring_kind(kind);
    let side = ring.high - ring.low + 1;
    let mut left = count;
    let mut tries = 0;
    loop {
        let point = if dice.bit() {
            let x = if dice.bit() { ring.low } else { ring.high };
            Point {
                x,
                y: dice.below(side) + ring.low,
            }
        } else {
            let y = if dice.bit() { ring.low } else { ring.high };
            Point {
                x: dice.below(side) + ring.low,
                y,
            }
        };
        tries += 1;
        if plan.get(point) == FREE {
            let near = first_filled(plan, point);
            if let Some(near) = near
                && place_ring_cell(plan, dice, &ring, kind, point, near, counters)
            {
                left = left.saturating_sub(1);
            }
            let tunnel = plan.get(point) == NORMAL
                && counters.tunnels < counters.max_tunnels
                && dice.below(8) < usize::from(ring.tunnel_below)
                && near.map(|(_, _, mark)| mark) != Some(TUNNEL)
                && kind > 2;
            if tunnel {
                plan.set(point, TUNNEL);
                counters.tunnels += 1;
            }
        }
        if left == 0 || tries >= RING_TRIES {
            return;
        }
    }
}

/// The first filled neighbour (not free and not 305): its direction and mark.
fn first_filled(plan: &Plan, point: Point) -> Option<(isize, isize, u16)> {
    NEIGHBOURS.iter().find_map(|&(dx, dy)| {
        plan.near(point, dx, dy)
            .filter(|&mark| mark != FREE && mark != KEEP_FREE)
            .map(|mark| (dx, dy, mark))
    })
}

/// One try of [`place_ring`] on a free cell, next to its first filled neighbour.
/// `true` when the cell was placed.
fn place_ring_cell(
    plan: &mut Plan,
    dice: &mut Dice,
    ring: &RingKind,
    kind: usize,
    point: Point,
    (dx, dy, mark): (isize, isize, u16),
    counters: &mut RingCounters,
) -> bool {
    // (dx, dy) points from the cell to the neighbour; "away" is the other way.
    let (away_x, away_y) = (-dx, -dy);
    let [side_a, side_b] = sides(dx);
    let sides_open = |plan: &Plan, at: Point| {
        plan.is_open(at, side_a.0, side_a.1) && plan.is_open(at, side_b.0, side_b.1)
    };
    if is_normal(mark) {
        if counters.lines < counters.max_lines
            && dice.below(usize::from(ring.line_modulus)) < usize::from(ring.line_below)
        {
            if point
                .step(dx, dy)
                .is_some_and(|neighbour| neighbour.ring() >= kind)
            {
                return false;
            }
            if sides_open(plan, point) {
                plan.set(point, line_start(dx, dy));
                set_sides(plan, point, dx, KEEP_FREE);
                if let Some(next) = point.step(away_x, away_y) {
                    plan.set(next, LINE);
                    set_sides(plan, next, dx, KEEP_FREE);
                }
                counters.lines += 1;
                return true;
            }
        }
        if NEIGHBOURS
            .iter()
            .any(|&(nx, ny)| plan.near(point, nx, ny).is_some_and(|near| near >= LINE))
        {
            return false;
        }
        plan.set(point, NORMAL);
        return true;
    }
    if (mark == LINE || mark == line_start(dx, dy)) && sides_open(plan, point) {
        plan.set(point, LINE);
        set_sides(plan, point, dx, KEEP_FREE);
        return true;
    }
    false
}

/// The mark of a line that starts next to a neighbour in direction (`dx`, `dy`): the line
/// goes away from that neighbour.
fn line_start(dx: isize, dy: isize) -> u16 {
    match (dx, dy) {
        (-1, 0) => LINE_EAST,
        (1, 0) => LINE_WEST,
        (0, -1) => LINE_SOUTH,
        _ => LINE_NORTH,
    }
}

fn set_sides(plan: &mut Plan, point: Point, dx: isize, mark: u16) {
    for (sx, sy) in sides(dx) {
        plan.set_near(point, sx, sy, mark);
    }
}

const BORDER_TRIES: usize = 401;

/// Puts `count` cells on the border of the grid, next to cells on the plan (the loop at
/// `seg3:0x89B8`).
pub fn place_border(plan: &mut Plan, dice: &mut Dice, count: usize) {
    let mut left = count;
    let mut tries = 0;
    loop {
        let on_column = dice.bit();
        let edge = if dice.bit() { 0 } else { SIDE - 1 };
        let along = dice.below(SIDE);
        let point = if on_column {
            Point { x: edge, y: along }
        } else {
            Point { x: along, y: edge }
        };
        tries += 1;
        if plan.get(point) == FREE && place_border_cell(plan, point, on_column) {
            left = left.saturating_sub(1);
        }
        if left == 0 || tries >= BORDER_TRIES {
            return;
        }
    }
}

/// `true` when the cell was placed and the count goes down.
fn place_border_cell(plan: &mut Plan, point: Point, on_column: bool) -> bool {
    let (dx, dy): (isize, isize) = match (on_column, point.x, point.y) {
        (true, 0, _) => (1, 0),
        (true, _, _) => (-1, 0),
        (false, _, 0) => (0, 1),
        (false, _, _) => (0, -1),
    };
    let Some(inner) = plan.near(point, dx, dy) else {
        return false;
    };
    if inner == FREE || inner == KEEP_FREE {
        return false;
    }
    let [side_a, side_b] = sides(dx);
    let side_allows = |plan: &Plan, (sx, sy): (isize, isize)| {
        plan.near(point, sx, sy)
            .is_none_or(|mark| mark == FREE || mark > LINE_NORTH)
    };
    match inner {
        mark if is_normal(mark) => {
            plan.set(point, NORMAL);
            true
        }
        LINE => {
            plan.set(point, LINE);
            set_sides(plan, point, dx, KEEP_FREE);
            false
        }
        LINE_WEST | LINE_EAST | LINE_NORTH | LINE_SOUTH => {
            let continues_outwards = inner == line_start(dx, dy);
            if continues_outwards && side_allows(plan, side_a) && side_allows(plan, side_b) {
                plan.set(point, LINE);
                set_sides(plan, point, dx, KEEP_FREE);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

const STRIP_TRIES: usize = 201;

/// Puts `count` strips of 2 to 4 cells on the border lines (`seg3:0x74AA`).
pub fn place_strips(plan: &mut Plan, dice: &mut Dice, count: usize) {
    for _ in 0..count {
        for _ in 0..STRIP_TRIES {
            if place_strip(plan, dice) {
                break;
            }
        }
    }
}

fn place_strip(plan: &mut Plan, dice: &mut Dice) -> bool {
    let side = dice.below(4);
    let (border, inner, minimum) = match side {
        0 => (column(0), column(1), 3),
        1 => (row(0), row(1), 3),
        2 => (row(SIDE - 1), row(SIDE - 2), 4),
        _ => (column(SIDE - 1), column(SIDE - 2), 4),
    };
    let open = |index: usize| {
        plan.get(border[index]) == FREE && matches!(plan.get(inner[index]), FREE | KEEP_FREE)
    };
    let (mut start, mut length) = (0, 0);
    let mut run_start = 0;
    for index in 0..SIDE {
        if open(index) {
            let run = index + 1 - run_start;
            if run > length {
                (start, length) = (run_start, run);
            }
        } else {
            run_start = index + 1;
        }
    }
    if length < minimum {
        return false;
    }
    let strip = if length == 3 {
        if start != 0 && start != 7 {
            return false;
        }
        2
    } else {
        (length - 2).min(4)
    };
    let end_first = dice.bit();
    if start > 0 && start + strip < SIDE {
        start += 1;
    }
    let end = if end_first { start } else { start + strip - 1 };
    for (index, &point) in border.iter().enumerate().skip(start).take(strip) {
        plan.set(point, if index == end { STRIP_END } else { STRIP });
    }
    true
}

fn column(x: usize) -> [Point; SIDE] {
    std::array::from_fn(|y| Point { x, y })
}

fn row(y: usize) -> [Point; SIDE] {
    std::array::from_fn(|x| Point { x, y })
}

/// Turns some cells into gates and numbers them (`seg5:0x1426`). Returns the gate count;
/// `order[cell]` is the gate number of each gate cell.
pub fn place_gates(plan: &mut Plan, dice: &mut Dice, order: &mut [Option<usize>; CELLS]) -> usize {
    let normal = plan.count(&[NORMAL, STRIP, LINE]);
    let tunnels = plan.count(&[TUNNEL]);
    let lines = plan.count(&[LINE_WEST, LINE_EAST, LINE_NORTH, LINE_SOUTH]);
    let wanted = (signed(dice.below(normal / 5 + 1)) + signed(normal / 4)
        - signed(lines)
        - signed(tunnels)
        - 2)
    .max(4);
    let mut count = 0;

    for point in cells() {
        let (dx, dy, edge_ok): (isize, isize, bool) = match plan.get(point) {
            LINE_WEST => (-1, 0, point.x > 1),
            LINE_EAST => (1, 0, point.x < SIDE - 2),
            LINE_NORTH => (0, -1, point.y > 1),
            LINE_SOUTH => (0, 1, point.y < SIDE - 2),
            _ => continue,
        };
        if plan.near(point, dx, dy) != Some(LINE) {
            continue;
        }
        let far = point.step(2 * dx, 2 * dy).filter(|_| edge_ok);
        let target = match far {
            Some(far) if plan.get(far) == LINE => far,
            _ => point.step(dx, dy).expect("the neighbour is in the grid"),
        };
        make_gate(plan, order, &mut count, target);
    }

    for point in cells() {
        if plan.get(point) != STRIP_END {
            continue;
        }
        let Some(&(dx, dy)) = NEIGHBOURS
            .iter()
            .find(|&&(dx, dy)| plan.near(point, dx, dy) == Some(STRIP))
        else {
            continue;
        };
        let mut last = point;
        while let Some(next) = last.step(dx, dy).filter(|&next| plan.get(next) == STRIP) {
            last = next;
        }
        make_gate(plan, order, &mut count, last);
    }

    let wanted = usize::try_from(wanted).unwrap_or(0);
    let mut tries = 0;
    loop {
        let stop = count >= wanted || tries > 200;
        let point = if tries < 50 {
            let x = dice.below(SIDE);
            let y = if x > 0 && x < SIDE - 1 {
                if dice.bit() { 0 } else { SIDE - 1 }
            } else {
                dice.below(SIDE)
            };
            Point { x, y }
        } else {
            let x = dice.below(SIDE);
            Point {
                x,
                y: dice.below(SIDE),
            }
        };
        if count >= wanted {
            break;
        }
        if !(point.ring() < 3 && tries < 150) {
            if matches!(plan.get(point), NORMAL | LINE) && !plan.touches(point, PUZZLE) {
                make_gate(plan, order, &mut count, point);
                if count >= wanted {
                    break;
                }
            }
            tries += 1;
        }
        if stop {
            break;
        }
    }

    if let Some(last) = count.checked_sub(1) {
        let inner_last =
            cells().find(|&point| order[point.index()] == Some(last) && point.ring() < 3);
        let outer = cells().find(|&point| {
            order[point.index()].is_some_and(|number| number != last) && point.ring() >= 3
        });
        if let (Some(inner_last), Some(outer)) = (inner_last, outer) {
            order.swap(inner_last.index(), outer.index());
        }
    }
    count
}

fn make_gate(plan: &mut Plan, order: &mut [Option<usize>; CELLS], count: &mut usize, point: Point) {
    plan.set(point, PUZZLE);
    order[point.index()] = Some(*count);
    *count += 1;
}

fn signed(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_levels_go_from_the_center_to_the_border() {
        assert_eq!(Point { x: 4, y: 5 }.ring(), 1);
        assert_eq!(Point { x: 0, y: 5 }.ring(), 5);
        assert_eq!(Point { x: 2, y: 7 }.ring(), 3);
    }

    #[test]
    fn a_strip_takes_the_first_longest_run() {
        let mut plan = Plan::default();
        for y in [0, 1, 2, 3, 9] {
            plan.set(Point { x: 0, y }, NORMAL);
        }
        // Side 0 (column 0), end at the first cell.
        let mut dice = Dice::sequence(vec![0, 1]);
        assert!(place_strip(&mut plan, &mut dice));
        let marks: Vec<u16> = (0..SIDE).map(|y| plan.get(Point { x: 0, y })).collect();
        // The run is cells 4 to 8 (length 5), so the strip has 3 cells from 5.
        assert_eq!(marks, [1, 1, 1, 1, 0, STRIP_END, STRIP, STRIP, 0, 1]);
    }
}
