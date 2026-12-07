//! The clocks of the original under Windows 3.11, as measured in QEMU.
//!
//! The timer chip of the PC gives a BIOS tick after 65 536 periods of its 1 193 182 Hz
//! clock (about 54.9 ms). The other clocks change only at a BIOS tick:
//!
//! - Windows counts milliseconds: it adds 54.925 ms at each BIOS tick and gives the whole
//!   milliseconds, so the count goes up by 55 or 54. The timer of the game
//!   (`SetTimer` with the game speed as the interval) is due at the first BIOS tick at
//!   which this count has gone up by the interval or more since the timer was due last.
//!   So the interval 140 ms gives a tick each 3 BIOS ticks (165 ms), and 110 ms gives a
//!   tick each 2 BIOS ticks, or 3 when the count went up by only 109.
//! - Windows keeps one timer message at most. The ticks that fall due while the program
//!   is busy (for example in a script wait) give one tick when it is free again, and the
//!   timer keeps its times.
//! - The script waits (`seg3:0x332E`, `seg3:0x377C`) read the clock of the C library
//!   (`seg2:0x5D86`, from the DOS time). The clock driver of MS-DOS gives the hundredths
//!   of a second as BIOS ticks × 5 × 65 536 / 59 659, rounded down. A wait ends at the
//!   first BIOS tick at which that clock has gone up by the wait time or more.
//!
//! The engine counts BIOS ticks from 0 and starts both counts there. On a real computer,
//! the DOS count starts at midnight and the Windows count when Windows starts, so the
//! shorter steps come at other BIOS ticks there.

use std::time::Duration;

const WINDOWS_MICROSECONDS_PER_BIOS_TICK: u128 = 54_925;
const DOS_TICK_FACTOR: u128 = 5 * 65_536;
const DOS_TICK_DIVISOR: u128 = 59_659;
const BIOS_TICK_NANOS: u64 = 54_925_401;
/// The usual step of the Windows millisecond count.
const WINDOWS_STEP_MS: u128 = 55;

/// The time of one BIOS tick.
pub const BIOS_TICK: Duration = Duration::from_nanos(BIOS_TICK_NANOS);

/// The time from BIOS tick 0 to BIOS tick `tick`.
#[must_use]
pub fn time_of(tick: u64) -> Duration {
    Duration::from_nanos(tick.saturating_mul(BIOS_TICK_NANOS))
}

/// The last BIOS tick at or before `time`.
#[must_use]
pub fn tick_at(time: Duration) -> u64 {
    u64::try_from(time.as_nanos() / u128::from(BIOS_TICK_NANOS)).unwrap_or(u64::MAX)
}

/// The usual time between two timer ticks with `interval`: the fewest BIOS ticks of
/// 55 ms that last `interval` or more.
#[must_use]
pub fn usual_tick_time(interval: Duration) -> Duration {
    let ticks = interval.as_millis().div_ceil(WINDOWS_STEP_MS).max(1);
    time_of(u64::try_from(ticks).unwrap_or(u64::MAX))
}

fn windows_ms(tick: u64) -> u128 {
    u128::from(tick) * WINDOWS_MICROSECONDS_PER_BIOS_TICK / 1000
}

fn dos_ms(tick: u64) -> u128 {
    u128::from(tick) * DOS_TICK_FACTOR / DOS_TICK_DIVISOR * 10
}

/// The first BIOS tick after `from` at which `clock` has gone up by `time` or more.
fn first_tick_after(from: u64, time: Duration, clock: fn(u64) -> u128) -> u64 {
    let start = clock(from);
    let fewest = u64::try_from(time.as_millis() / WINDOWS_STEP_MS).unwrap_or(u64::MAX);
    let mut tick = from.saturating_add(fewest.max(1));
    while clock(tick) - start < time.as_millis() {
        tick += 1;
    }
    tick
}

/// The game timer, in BIOS ticks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Timer {
    /// The BIOS tick at which the timer was due last.
    pub due: u64,
    /// The BIOS tick at which the program is free again: the end of the last tick, with
    /// its waits.
    pub free: u64,
}

impl Timer {
    /// The BIOS tick of the next tick with `interval`.
    #[must_use]
    pub fn next_tick(&self, interval: Duration) -> u64 {
        first_tick_after(self.due, interval, windows_ms).max(self.free)
    }

    /// Goes to the next tick with `interval`. Returns the time from the end of the last
    /// tick to it.
    pub fn tick(&mut self, interval: Duration) -> Duration {
        let mut due = first_tick_after(self.due, interval, windows_ms);
        loop {
            let next = first_tick_after(due, interval, windows_ms);
            if next > self.free {
                break;
            }
            due = next;
        }
        let at = due.max(self.free);
        let since_free = at - self.free;
        self.due = due;
        self.free = at;
        time_of(since_free)
    }

    /// A script wait of `time` in the current tick. Returns the time that it lasts.
    pub fn wait(&mut self, time: Duration) -> Duration {
        if time.as_millis() == 0 {
            return Duration::ZERO;
        }
        let end = first_tick_after(self.free, time, dos_ms);
        let lasted = end - self.free;
        self.free = end;
        time_of(lasted)
    }

    /// The program was busy up to BIOS tick `tick`, for example in a front end that was
    /// late: the ticks that fell due meanwhile give one tick.
    pub fn busy_until(&mut self, tick: u64) {
        self.free = self.free.max(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gaps(interval_ms: u64, count: usize) -> Vec<u64> {
        let mut timer = Timer::default();
        let interval = Duration::from_millis(interval_ms);
        (0..count)
            .map(|_| {
                let before = timer.free;
                timer.tick(interval);
                timer.free - before
            })
            .collect()
    }

    /// The BIOS ticks between two timer ticks in QEMU, for each interval (`parity/tm*.gdb`).
    #[test]
    fn the_ticks_come_at_the_bios_ticks_of_the_original() {
        for (interval, ticks) in [(96, 2), (111, 3), (120, 3), (140, 3), (166, 4), (185, 4)] {
            assert!(
                gaps(interval, 200).iter().all(|&gap| gap == ticks),
                "{interval} ms"
            );
        }
    }

    /// In QEMU, 29 ticks of 110 ms had 5 gaps of 3 BIOS ticks, and 29 ticks of 165 ms
    /// had 7 gaps of 4 BIOS ticks: a Windows step of 54 ms is in the gap.
    #[test]
    fn a_step_of_54_ms_makes_a_gap_one_bios_tick_longer() {
        let longer = |interval, usual| {
            let gaps = gaps(interval, 29);
            assert!(gaps.iter().all(|&gap| gap == usual || gap == usual + 1));
            gaps.iter().filter(|&&gap| gap == usual + 1).count()
        };
        assert!((4..=6).contains(&longer(110, 2)));
        assert!((6..=8).contains(&longer(165, 3)));
    }

    /// Zone 17 in QEMU: the tick at BIOS tick 792462 waits 200 ms two times. The next tick
    /// comes at once (792470), and the tick after it at 792471, on the old grid.
    #[test]
    fn after_long_waits_one_tick_comes_at_once_and_the_timer_keeps_its_times() {
        let interval = Duration::from_millis(140);
        let mut timer = Timer {
            due: 792_462,
            free: 792_462,
        };
        assert_eq!(timer.wait(Duration::from_millis(200)), BIOS_TICK * 4);
        assert_eq!(timer.wait(Duration::from_millis(200)), BIOS_TICK * 4);
        assert_eq!(timer.tick(interval), Duration::ZERO);
        assert_eq!(timer.free, 792_470);
        assert_eq!(timer.next_tick(interval), 792_471);
        assert_eq!(timer.tick(interval), BIOS_TICK);
    }

    /// The DOS time that the C clock read in QEMU (`parity/tm3.gdb`) at BIOS ticks
    /// 792462 to 792485, in hundredths of a second since midnight.
    #[test]
    fn the_dos_count_is_that_of_the_original() {
        let read = [
            4_352_636, 4_352_642, 4_352_647, 4_352_653, 4_352_658, 4_352_664, 4_352_669, 4_352_675,
            4_352_680, 4_352_686, 4_352_691, 4_352_697, 4_352_702, 4_352_708, 4_352_713, 4_352_719,
            4_352_724, 4_352_729, 4_352_735, 4_352_740, 4_352_746, 4_352_751, 4_352_757, 4_352_762,
        ];
        for (tick, hundredths) in (792_462..).zip(read) {
            assert_eq!(dos_ms(tick), hundredths * 10, "BIOS tick {tick}");
        }
    }

    /// `GetTickCount` in QEMU (`parity/tm4.gdb`): 67 values 6 BIOS ticks apart; the count
    /// went up by 21750 ms in 396 BIOS ticks, by 329 or 330 ms in each 6.
    #[test]
    fn the_windows_count_goes_up_as_that_of_the_original() {
        assert_eq!(windows_ms(396), 21_750);
        for start in (0..396).step_by(6) {
            let step = windows_ms(start + 6) - windows_ms(start);
            assert!(step == 329 || step == 330, "{step} ms from {start}");
        }
    }

    #[test]
    fn a_wait_of_no_time_takes_no_bios_tick() {
        let mut timer = Timer::default();
        assert_eq!(timer.wait(Duration::ZERO), Duration::ZERO);
        assert_eq!(timer.free, 0);
    }

    #[test]
    fn a_front_end_that_is_late_gets_one_tick() {
        let interval = Duration::from_millis(140);
        let mut timer = Timer::default();
        timer.busy_until(100);
        assert_eq!(timer.tick(interval), Duration::ZERO);
        assert_eq!((timer.due, timer.free), (99, 100));
        assert_eq!(timer.next_tick(interval), 102);
    }

    #[test]
    fn the_usual_tick_time_has_whole_bios_ticks() {
        assert_eq!(usual_tick_time(Duration::from_millis(140)), BIOS_TICK * 3);
        assert_eq!(usual_tick_time(Duration::from_millis(96)), BIOS_TICK * 2);
        assert_eq!(tick_at(time_of(1234)), 1234);
    }
}
