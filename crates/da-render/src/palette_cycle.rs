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

use std::ops::RangeInclusive;

use da_formats::palette::Palette;

/// The ranges that move one place up in each tick.
const FAST: [RangeInclusive<usize>; 3] = [160..=167, 224..=228, 229..=237];
/// The range that moves one place down in every second tick.
const SLOW: RangeInclusive<usize> = 238..=243;
/// The two colors that change places in every second tick.
const SWAP: RangeInclusive<usize> = 244..=245;

/// `palette` after `step` ticks of the animation.
#[must_use]
pub fn animated_palette(palette: &Palette, step: u64) -> Palette {
    let mut colors = palette.0;
    let slow_steps = step / 2;
    for range in FAST {
        let colors = &mut colors[range];
        colors.rotate_right(places(step, colors.len()));
    }
    let slow = &mut colors[SLOW];
    slow.rotate_left(places(slow_steps, slow.len()));
    let swap = &mut colors[SWAP];
    swap.rotate_right(places(slow_steps, swap.len()));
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
