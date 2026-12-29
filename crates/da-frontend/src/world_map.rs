//! The world map as data, and the terrain of zones, for a front end that draws its own
//! map.

use da_engine::map_overview::{self, MapOverview};

use crate::Play;

/// The color of a zone on the maps of the new UI. The game data has no terrain: the
/// terrain of a zone comes from the mean color of the zone tiles, with the thresholds of
/// the mockup that the user chose (`mapgen.js`, decision 41, 2026-12-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terrain {
    Forest,
    Scrub,
    Sand,
    Water,
    /// Only in *Yoda Stories*.
    Snow,
}

impl Terrain {
    /// The terrains of *Desktop Adventures*.
    pub const ALL: [Self; 4] = [Self::Forest, Self::Scrub, Self::Sand, Self::Water];
    /// The terrains of *Yoda Stories*.
    pub const YODA: [Self; 4] = [Self::Forest, Self::Sand, Self::Water, Self::Snow];

    /// A stable name, in lower case.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Forest => "forest",
            Self::Scrub => "scrub",
            Self::Sand => "sand",
            Self::Water => "water",
            Self::Snow => "snow",
        }
    }

    /// The red, green and blue of the terrain color of the style guide.
    #[must_use]
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Forest => [0x4F, 0x6B, 0x2C],
            Self::Scrub => [0x8C, 0x8A, 0x3E],
            Self::Sand => [0xC9, 0xA3, 0x5A],
            Self::Water => [0x3F, 0x7A, 0x78],
            Self::Snow => [0xDD, 0xF3, 0xFF],
        }
    }

    /// The terrain of the mean color `sum` / `count` (sums of red, green and blue), with
    /// the first rule that applies: water when blue > 45 and green > 1.8 × red; forest
    /// when green > 1.5 × red; sand when red > 1.12 × green; else scrub. The comparisons
    /// use the sums, so the mean is exact.
    #[must_use]
    pub fn of_mean(sum: [u64; 3], count: u64) -> Self {
        let [red, green, blue] = sum;
        if blue > 45 * count && 5 * green > 9 * red {
            Self::Water
        } else if 2 * green > 3 * red {
            Self::Forest
        } else if 25 * red > 28 * green {
            Self::Sand
        } else {
            Self::Scrub
        }
    }

    /// The terrain of a zone of *Yoda Stories* (the map tiles that the user chose, 2026-12-29):
    /// sand as in [`Self::of_mean`]; forest when green > 1.12 × the other two; snow when the
    /// mean is above 120 and blue is not below red; else water.
    #[must_use]
    pub fn of_yoda_mean(sum: [u64; 3], count: u64) -> Self {
        let [red, green, blue] = sum;
        if Self::of_mean(sum, count) == Self::Sand {
            Self::Sand
        } else if 25 * green > 28 * red && 25 * green > 28 * blue {
            Self::Forest
        } else if blue >= red && red + green + blue > 360 * count {
            Self::Snow
        } else {
            Self::Water
        }
    }
}

impl Play {
    /// The world map of the current game (see [`map_overview::overview`]); `None` while
    /// the start-up image shows, and for a game that started in a zone. After the debug
    /// tool `reveal-map` (see [`Play::map_revealed`]), each cell with a zone is visited on
    /// this map.
    #[must_use]
    pub fn world_map(&self) -> Option<MapOverview> {
        let session = self.session.as_ref()?;
        map_overview::overview(&self.game, session.state(), self.map_revealed())
    }

    /// The seed that made the world of the current game (the world file keeps it);
    /// `None` while the start-up image shows, and for a game that started in a zone.
    #[must_use]
    pub fn world_seed(&self) -> Option<i32> {
        let session = self.session.as_ref()?;
        session.state().world.map.as_ref().map(|map| map.seed)
    }

    /// The [`Terrain`] of `zone` (see [`Terrain::of_mean`] and [`Terrain::of_yoda_mean`]): from the mean color of all
    /// pixels of the zone tiles, as the game data has it. `None` when
    /// the zone does not exist, has no cells or refers to a tile that does not exist. A front end can keep the
    /// result: it does not change during the program.
    #[must_use]
    pub fn zone_terrain(&self, zone: u16) -> Option<Terrain> {
        let zone = self.game.zones.get(usize::from(zone))?;
        let palette = da_render::window_palette(&self.game.palette);
        let (sum, count) = da_render::zone_color_sum(zone, &self.game.tiles, &palette).ok()?;
        (count > 0).then(|| match self.game.kind {
            da_formats::GameKind::Indy => Terrain::of_mean(sum, count),
            da_formats::GameKind::Yoda => Terrain::of_yoda_mean(sum, count),
        })
    }

    /// The item that opens the world map: "Mapa" or "Localizador".
    #[must_use]
    pub fn map_item(&self) -> Option<u16> {
        da_engine::locator(&self.game)
    }

    /// The player has the map: the locator is the first item, as the original tests
    /// before it opens the map (see [`MapOverview::has_map`]). False while the start-up
    /// image shows.
    #[must_use]
    pub fn has_map(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| da_engine::map_view::has_map(&self.game, &session.state().world))
    }
}

#[cfg(test)]
mod tests {
    use da_engine::test_game::game;

    use super::*;

    #[test]
    fn no_world_map_shows_before_a_game() {
        assert_eq!(Play::new(game(), 0).world_map(), None);
        assert_eq!(Play::new(game(), 0).world_seed(), None);
    }

    #[test]
    fn a_game_that_starts_in_a_zone_has_no_world_seed() {
        let mut play = Play::new(game(), 0);
        play.start(0).expect("a start zone");
        assert_eq!(play.world_seed(), None);
    }

    #[test]
    fn the_terrain_rules_of_the_mockup_apply_in_order() {
        let of = |rgb: [u64; 3]| Terrain::of_mean(rgb, 1);
        assert_eq!(of([10, 19, 46]), Terrain::Water);
        assert_eq!(of([10, 19, 45]), Terrain::Forest, "blue must be above 45");
        assert_eq!(
            of([10, 18, 46]),
            Terrain::Forest,
            "green must be above 1.8 × red"
        );
        assert_eq!(
            of([10, 15, 0]),
            Terrain::Scrub,
            "green must be above 1.5 × red"
        );
        assert_eq!(of([113, 100, 0]), Terrain::Sand);
        assert_eq!(
            of([112, 100, 0]),
            Terrain::Scrub,
            "red must be above 1.12 × green"
        );
        assert_eq!(
            Terrain::of_mean([21, 39, 91], 2),
            Terrain::Water,
            "the mean (10.5, 19.5, 45.5) is exact"
        );
    }

    #[test]
    fn yoda_stories_has_snow_and_no_scrub() {
        let of = |rgb: [u64; 3]| Terrain::of_yoda_mean(rgb, 1);
        assert_eq!(of([180, 200, 210]), Terrain::Snow);
        assert_eq!(of([140, 100, 60]), Terrain::Sand);
        assert_eq!(of([60, 90, 50]), Terrain::Forest);
        assert_eq!(of([60, 62, 70]), Terrain::Water);
    }

    #[test]
    fn the_terrain_of_a_zone_comes_from_the_mean_color_of_its_tiles() {
        use da_formats::palette::Rgb;
        use da_formats::tile::TILE_PIXELS;

        const SAND_LIKE: u8 = 100;
        let mut game = game();
        game.palette.0[usize::from(SAND_LIKE)] = Rgb {
            r: 210,
            g: 160,
            b: 80,
        };
        for tile in &mut game.tiles {
            *tile.pixels = [SAND_LIKE; TILE_PIXELS];
        }
        let play = Play::new(game, 0);
        assert_eq!(play.zone_terrain(0), Some(Terrain::Sand));
        assert_eq!(play.zone_terrain(u16::MAX), None);
    }

    #[test]
    fn the_player_has_the_map_with_the_locator_first() {
        let mut play = Play::new(game(), 0);
        assert!(!play.has_map());
        play.start(0).unwrap();
        assert!(!play.has_map());
        assert!(play.debug_action("give-map", std::time::Duration::ZERO));
        assert!(play.has_map());
    }
}
