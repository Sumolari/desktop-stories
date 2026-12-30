//! The last planet of *Yoda Stories*, which its worlds do not have. The original has it in
//! section `OPTIONS` of its own profile (see [`crate::statistics`]).

use da_engine::yoda;
use da_formats::GameKind;
use da_formats::profile::Profile;

use crate::statistics::section;

const PLANET: &str = "Terrain";

pub(crate) fn read(profile: &Profile) -> u16 {
    let first = *yoda::PLANETS.start();
    let planet = profile.int(section(GameKind::Yoda), PLANET, i32::from(first));
    u16::try_from(planet)
        .unwrap_or(first)
        .clamp(first, *yoda::PLANETS.end())
}

pub(crate) fn write(planet: u16, profile: &mut Profile) {
    profile.set_int(section(GameKind::Yoda), PLANET, i32::from(planet));
}

/// The planet of the world of a chosen seed: the seed alone decides it, as the rest of that
/// world.
pub(crate) fn of_seed(seed: i32) -> u16 {
    let planets = i32::from(*yoda::PLANETS.end());
    u16::try_from(seed.rem_euclid(planets)).unwrap_or(0) + *yoda::PLANETS.start()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_keeps_the_planet() {
        let mut profile = Profile::parse("");
        assert_eq!(read(&profile), 1);
        write(3, &mut profile);
        assert_eq!(read(&Profile::parse(&profile.text())), 3);
    }

    #[test]
    fn the_seeds_give_all_planets() {
        let planets: Vec<u16> = (0..4).map(of_seed).collect();
        assert_eq!(planets, [1, 2, 3, 1]);
    }
}
