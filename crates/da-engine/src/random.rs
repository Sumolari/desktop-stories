//! Random numbers for the game rules.
//!
//! The rules use the contract of the C library `rand()` of the original: each number is
//! in `0..=RAND_MAX`, and the rules do the same arithmetic with it as the original, for
//! example `rand() % n + 1`. So any generator with this contract can replace the default
//! one. To debug a run, [`Sequence`] gives chosen numbers.
//!
//! To add a generator, implement [`RandomGenerator`] and give it to [`Random::new`].

use std::any::Any;
use std::fmt;

use crate::rng::Rng;

/// The largest number of `rand()` in the original.
pub const RAND_MAX: u16 = 0x7FFF;

pub trait RandomGenerator: fmt::Debug + Clone + PartialEq + Send + Sync + 'static {
    /// The next number, in `0..=RAND_MAX`, as C `rand()`. [`Random`] limits larger numbers to `RAND_MAX`.
    fn rand(&mut self) -> u16;
}

/// The object-safe form of [`RandomGenerator`], so that [`Random`] can hold any generator
/// and still be cloned and compared.
trait AnyGenerator: fmt::Debug + Send + Sync {
    fn rand(&mut self) -> u16;
    fn clone_box(&self) -> Box<dyn AnyGenerator>;
    fn equals(&self, other: &dyn AnyGenerator) -> bool;
    fn as_any(&self) -> &dyn Any;
}

impl<T: RandomGenerator> AnyGenerator for T {
    fn rand(&mut self) -> u16 {
        RandomGenerator::rand(self)
    }

    fn clone_box(&self) -> Box<dyn AnyGenerator> {
        Box::new(self.clone())
    }

    fn equals(&self, other: &dyn AnyGenerator) -> bool {
        other.as_any().downcast_ref::<T>() == Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The generator of a game state. Two `Random` values are equal when they hold the same
/// kind of generator in the same state.
#[derive(Debug)]
pub struct Random(Box<dyn AnyGenerator>);

impl Random {
    #[must_use]
    pub fn new(generator: impl RandomGenerator) -> Self {
        Self(Box::new(generator))
    }

    /// The next number, in `0..=RAND_MAX`.
    pub fn rand(&mut self) -> u16 {
        self.0.rand().min(RAND_MAX)
    }
}

impl Clone for Random {
    fn clone(&self) -> Self {
        Self(self.0.clone_box())
    }
}

impl PartialEq for Random {
    fn eq(&self, other: &Self) -> bool {
        self.0.equals(other.0.as_ref())
    }
}

impl Eq for Random {}

/// The `rand()` of the C library of the original (`seg2:0x635C`): a linear congruential
/// generator with a 32-bit state that gives bits 16 to 30 of the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CRand {
    state: u32,
}

impl CRand {
    /// As `srand(seed)` (`seg2:0x6344`).
    #[must_use]
    pub const fn new(seed: u16) -> Self {
        Self { state: seed as u32 }
    }

    /// The `srand` call of the original for a world seed (`seg3:0x85CC`): the low 16 bits,
    /// negated when the seed is negative.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the original uses the low 16 bits"
    )]
    pub const fn from_world_seed(seed: i32) -> Self {
        let low = seed as u16;
        Self::new(if seed < 0 { low.wrapping_neg() } else { low })
    }
}

impl RandomGenerator for CRand {
    fn rand(&mut self) -> u16 {
        self.state = self
            .state
            .wrapping_mul(0x0003_43FD)
            .wrapping_add(0x0026_9EC3);
        u16::try_from((self.state >> 16) & u32::from(RAND_MAX)).unwrap_or(RAND_MAX)
    }
}

/// Gives `values` in order, and again from the first after the last. With no values it
/// gives 0. To debug a run with chosen random numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    values: Vec<u16>,
    position: usize,
}

impl Sequence {
    #[must_use]
    pub fn new(values: Vec<u16>) -> Self {
        Self {
            values,
            position: 0,
        }
    }
}

impl RandomGenerator for Sequence {
    fn rand(&mut self) -> u16 {
        let Some(&value) = self.values.get(self.position) else {
            return 0;
        };
        self.position = (self.position + 1) % self.values.len();
        value
    }
}

/// `SplitMix64`, with the 15 high bits of each output.
impl RandomGenerator for Rng {
    fn rand(&mut self) -> u16 {
        u16::try_from(self.next_u64() >> 49).unwrap_or(RAND_MAX)
    }
}

/// The generators that an input script can choose with its `random` line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RandomKind {
    /// [`CRand`], seeded as the original seeds it from a world seed.
    #[default]
    CLibrary,
    /// [`Rng`] (`SplitMix64`).
    SplitMix,
    /// [`Sequence`]; the seed is not used.
    Sequence(Vec<u16>),
}

impl RandomKind {
    /// The generator of this kind for `seed`. [`RandomKind::CLibrary`] uses the low 32 bits
    /// of `seed` as the world seed of the original.
    #[must_use]
    pub fn build(&self, seed: u64) -> Random {
        match self {
            Self::CLibrary => Random::new(CRand::from_world_seed(i32::from_ne_bytes(
                u32::try_from(seed & u64::from(u32::MAX))
                    .unwrap_or(0)
                    .to_ne_bytes(),
            ))),
            Self::SplitMix => Random::new(Rng::new(seed)),
            Self::Sequence(values) => Random::new(Sequence::new(values.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first numbers of the Microsoft C `rand()` after `srand(1)`.
    #[test]
    fn c_rand_gives_the_numbers_of_the_microsoft_c_library() {
        let mut random = CRand::new(1);
        let numbers: Vec<u16> = (0..5).map(|_| RandomGenerator::rand(&mut random)).collect();
        assert_eq!(numbers, [41, 18467, 6334, 26500, 19169]);
    }

    #[test]
    fn a_negative_world_seed_is_negated() {
        assert_eq!(CRand::from_world_seed(-5), CRand::new(5));
        assert_eq!(CRand::from_world_seed(0x0001_0007), CRand::new(7));
    }

    #[test]
    fn a_sequence_repeats_and_numbers_stay_below_rand_max() {
        let mut random = Random::new(Sequence::new(vec![3, 40000]));
        let numbers: Vec<u16> = (0..4).map(|_| random.rand()).collect();
        assert_eq!(numbers, [3, RAND_MAX, 3, RAND_MAX]);
        assert_eq!(Random::new(Sequence::new(Vec::new())).rand(), 0);
    }

    #[test]
    fn equal_only_with_the_same_generator_in_the_same_state() {
        let a = Random::new(CRand::new(1));
        let mut b = a.clone();
        assert_eq!(a, b);
        b.rand();
        assert_ne!(a, b);
        assert_ne!(
            Random::new(CRand::new(0)),
            Random::new(Sequence::new(vec![0]))
        );
    }

    #[test]
    fn every_generator_stays_in_range() {
        for kind in [RandomKind::CLibrary, RandomKind::SplitMix] {
            let mut random = kind.build(42);
            assert!((0..1000).all(|_| random.rand() <= RAND_MAX));
        }
    }
}
