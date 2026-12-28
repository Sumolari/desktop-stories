//! The palette animation of `DESKADV.EXE` (`seg4:0x8E40`): water, fire and other tiles
//! move because the timer turns some ranges of palette colors in each tick. The game
//! does it when it made its own palette (`seg3:0x5086`), which it always does.
//!
//! In each tick, the colors of each fast range move one place up: color `i` gets the
//! color that `i - 1` had, and the first color of the range gets the last one. In every
//! second tick (a counter that starts at 0, when it was odd), the slow range moves one
//! place down, and the two colors of the swap range change places. The original then
//! gives colors 160 to 245 to the screen.
//!
//! The engine has no clock of its own for this: the step is the game tick. The original
//! runs it in the timer modes 1, 2, 3, 4, 8 and 9 only, so it pauses in some states (for
//! example an attack or a text) where the engine tick goes on.
//!
//! `YODESK.EXE` (0x40F010) has other ranges, and its counter runs the slow ranges in the odd
//! ticks, the first one included. It sends colors 10 to 14 and 160 to 245 to the screen: color
//! 15, the last one of a range, turns in the table but keeps its look on the screen.

use std::ops::RangeInclusive;

use da_formats::GameKind;
use da_formats::palette::Palette;

/// The ranges that turn. Two colors in a range change places.
struct Cycle {
    /// One place up in each tick.
    fast: &'static [RangeInclusive<usize>],
    /// One place up in every second tick.
    slow: &'static [RangeInclusive<usize>],
    /// One place down in every second tick.
    slow_down: &'static [RangeInclusive<usize>],
    /// The slow ranges move in the first tick, not in the second one.
    slow_first: bool,
    /// The color of the table that the program does not send to the screen.
    kept_on_screen: Option<usize>,
}

#[expect(
    clippy::single_range_in_vec_init,
    reason = "a list of ranges, here with one"
)]
const INDY: Cycle = Cycle {
    fast: &[160..=167, 224..=228, 229..=237],
    slow: &[244..=245],
    slow_down: &[238..=243],
    slow_first: false,
    kept_on_screen: None,
};
const YODA: Cycle = Cycle {
    fast: &[
        10..=15,
        202..=203,
        204..=205,
        206..=207,
        224..=228,
        238..=243,
    ],
    slow: &[198..=199, 200..=201, 215..=223, 229..=237, 244..=245],
    slow_down: &[],
    slow_first: true,
    kept_on_screen: Some(15),
};

/// `palette` of `game` after `step` ticks of the animation.
#[must_use]
pub fn animated_palette(game: GameKind, palette: &Palette, step: u64) -> Palette {
    let cycle = match game {
        GameKind::Indy => INDY,
        GameKind::Yoda => YODA,
    };
    let mut colors = palette.0;
    let slow_steps = u64::midpoint(step, u64::from(cycle.slow_first));
    for (ranges, steps) in [(cycle.fast, step), (cycle.slow, slow_steps)] {
        for range in ranges {
            let colors = &mut colors[range.clone()];
            colors.rotate_right(places(steps, colors.len()));
        }
    }
    for range in cycle.slow_down {
        let colors = &mut colors[range.clone()];
        colors.rotate_left(places(slow_steps, colors.len()));
    }
    if let Some(index) = cycle.kept_on_screen {
        colors[index] = palette.0[index];
    }
    Palette(colors)
}

/// The places that `steps` moves of one place give in a range of `length` colors.
fn places(steps: u64, length: usize) -> usize {
    let length = u64::try_from(length).unwrap_or(u64::MAX);
    usize::try_from(steps % length).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use da_formats::palette::{COLORS, Rgb};

    use super::*;

    /// A palette where each color holds its own index in red.
    fn indexes() -> Palette {
        Palette(std::array::from_fn(|index| Rgb {
            r: u8::try_from(index).unwrap(),
            g: 0,
            b: 0,
        }))
    }

    fn red(palette: &Palette, index: usize) -> usize {
        usize::from(palette.0[index].r)
    }

    fn animated_palette(palette: &Palette, step: u64) -> Palette {
        super::animated_palette(GameKind::Indy, palette, step)
    }

    #[test]
    fn the_ranges_of_yoda_stories_turn_from_the_first_tick() {
        let start = indexes();
        let one = super::animated_palette(GameKind::Yoda, &start, 1);
        assert_eq!((red(&one, 10), red(&one, 11)), (15, 10));
        assert_eq!(red(&one, 15), 15, "the screen keeps this color");
        assert_eq!(red(&one, 160), 160);
        assert_eq!((red(&one, 202), red(&one, 238)), (203, 243));
        assert_eq!((red(&one, 198), red(&one, 229)), (199, 237));
        let two = super::animated_palette(GameKind::Yoda, &start, 2);
        assert_eq!((red(&two, 202), red(&two, 238)), (202, 242));
        assert_eq!((red(&two, 198), red(&two, 229)), (199, 237));
    }

    #[test]
    fn fast_ranges_move_up_in_each_tick() {
        let start = indexes();
        assert_eq!(animated_palette(&start, 0), start);
        let one = animated_palette(&start, 1);
        assert_eq!(red(&one, 161), 160);
        assert_eq!(red(&one, 160), 167);
        assert_eq!(red(&one, 224), 228);
        assert_eq!(red(&one, 229), 237);
        assert_eq!(
            red(&one, 238),
            238,
            "the slow range waits for the second tick"
        );
        assert_eq!(animated_palette(&start, 8).0[160..=167], start.0[160..=167]);
    }

    #[test]
    fn the_slow_range_moves_down_and_the_pair_swaps_in_every_second_tick() {
        let start = indexes();
        let two = animated_palette(&start, 2);
        assert_eq!(red(&two, 238), 239);
        assert_eq!(red(&two, 243), 238);
        assert_eq!((red(&two, 244), red(&two, 245)), (245, 244));
        let four = animated_palette(&start, 4);
        assert_eq!(red(&four, 238), 240);
        assert_eq!((red(&four, 244), red(&four, 245)), (244, 245));
    }

    #[test]
    fn other_colors_do_not_change() {
        let start = indexes();
        let later = animated_palette(&start, 12_345);
        for index in (0..160).chain(168..224).chain(246..COLORS) {
            assert_eq!(red(&later, index), index);
        }
    }
}
