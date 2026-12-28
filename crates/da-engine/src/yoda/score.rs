//! The score of a won game (0x425300).

use crate::random::Random;
use crate::world::World;

/// The program subtracts the times in the wrong order (0x42587B), so the time part always has
/// its largest value.
const TIME_POINTS: u16 = 200;
const MOST_SCORE: u16 = 1000;
/// The points for each step of the visited cells, the solved cells and the difficulty.
const VISITED_POINTS: u16 = 10;
const SOLVED_POINTS: u16 = 30;
const DIFFICULTY_POINTS: u16 = 40;

/// The step from 1 to 10 of a percentage: 0 to 10 is the first one, 10.1 to 20 the second
/// one. A number between two steps, or above 100, has none.
fn step(percentage: f64) -> u16 {
    (1..=10_u16)
        .find(|&step| {
            let last = f64::from(step * 10);
            let first = if step == 1 { 0.0 } else { last - 9.9 };
            (first..=last).contains(&percentage)
        })
        .unwrap_or(0)
}

fn percentage(part: usize, all: usize) -> f64 {
    let number = |count: usize| f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    number(part) * 100.0 / number(all)
}

pub(crate) fn score(world: &World, random: &mut Random) -> u16 {
    let (visited, solved) = world.map.as_ref().map_or((0, 0), |map| {
        let cells = || {
            map.cells
                .iter()
                .filter(|cell| cell.zone.is_some_and(|zone| zone > 0))
        };
        let visited = cells().filter(|cell| cell.visited).count();
        let solved = cells().filter(|cell| cell.solved && cell.finished).count();
        (
            step(percentage(visited, cells().count())),
            step(percentage(solved, usize::from(map.score_weight))),
        )
    });
    let difficulty = world
        .yoda
        .as_ref()
        .map_or(0, |yoda| yoda.mean_difficulty)
        .div_ceil(10)
        .max(1);
    let sum = TIME_POINTS
        + visited * VISITED_POINTS
        + solved * SOLVED_POINTS
        + difficulty * DIFFICULTY_POINTS;
    if sum < MOST_SCORE {
        (sum + random.rand() % 9).min(MOST_SCORE)
    } else {
        MOST_SCORE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percentage_between_two_steps_has_no_points() {
        let steps = [0.0, 10.0, 10.05, 10.1, 55.0, 90.1, 100.0, 101.0].map(step);
        assert_eq!(steps, [1, 1, 0, 2, 6, 10, 10, 0]);
    }
}
