//! The numbers that the program of each game has in its code: sounds, tiles, zone kinds and
//! amounts. The addresses of `DESKADV.EXE` are in the modules that use the numbers; the
//! addresses of `YODESK.EXE` (32-bit, image base 0x400000) are here and in the `yoda` modules.

use da_formats::GameKind;

use crate::generator::Point;
use crate::world::GameEnd;

/// The sound numbers that the program plays. `None` where the game plays nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sounds {
    pub item_used: u16,
    pub push: u16,
    pub pick_up: u16,
    pub hurt: u16,
    pub no_go: u16,
    pub death: u16,
    pub won: u16,
    pub lost: u16,
    pub teleporter: u16,
    pub map_opens: Option<u16>,
    pub map_closes: Option<u16>,
    pub new_world: Option<u16>,
}

/// The numbers of one game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub sounds: Sounds,
    /// The item that opens the world map when it is the first one.
    pub locator: u16,
    /// The palette index behind the icons of the map, and the tile behind each icon.
    pub map_background: u8,
    pub map_cell: Option<u16>,
    /// The pixels that the original adds to x and y in the play area to find a map cell:
    /// 12, and the place of the play area in its window (Yoda Stories: 0x40AC50).
    pub map_click_offset: [i32; 2],
    /// The icon tiles by icon number.
    pub map_icons: [u16; 20],
    /// The tile on the current cell of the map while the blink is on.
    pub map_marker: u16,
    /// Items with the class of keys that the map calls tools.
    pub keys_that_are_tools: [u16; 4],
    /// The world cell kind where the giver of the goal is.
    pub goal_giver_kind: u16,
    /// The tiles that show the giver of the goal, for the journal and the map.
    pub goal_giver_face: u16,
    /// The tile that a hotspot of kind 11 gets.
    pub special_item: u16,
    /// The zone kinds in which the standing hero goes through a passage under it.
    pub passage_zone_kinds: &'static [u16],
    /// The healing items and their amounts; other healing items heal by 0.
    pub healing: &'static [(u16, i16)],
    /// The damage of a harmful item that the player drops on the hero and on the meter.
    pub harmful_on_hero: i16,
    pub harmful_on_meter: i16,
    /// The count of won games does not go above this number.
    pub most_games_won: Option<u16>,
    /// The hero cell after a new world.
    pub hero_start: Point,
}

impl Rules {
    #[must_use]
    pub const fn of(game: GameKind) -> &'static Self {
        match game {
            GameKind::Indy => &INDY,
            GameKind::Yoda => &YODA,
        }
    }

    #[must_use]
    pub const fn end_sound(&self, end: GameEnd) -> u16 {
        match end {
            GameEnd::Won => self.sounds.won,
            GameEnd::Lost => self.sounds.lost,
        }
    }

    /// The count of won games after `end`. The program compares signed words.
    #[must_use]
    pub fn games_won_after(&self, end: GameEnd, games_won: u16) -> u16 {
        if end == GameEnd::Lost {
            return games_won;
        }
        let count = games_won.wrapping_add(1);
        match self.most_games_won {
            Some(most) if count.cast_signed() > most.cast_signed() => most,
            _ => count,
        }
    }

    #[must_use]
    pub fn healing_amount(&self, item: u16) -> i16 {
        self.healing
            .iter()
            .find(|(tile, _)| *tile == item)
            .map_or(0, |(_, amount)| *amount)
    }
}

static INDY: Rules = Rules {
    sounds: Sounds {
        item_used: 0,
        push: 1,
        pick_up: 3,
        hurt: 4,
        no_go: 8,
        death: 19,
        won: 17,
        lost: 16,
        teleporter: 0,
        map_opens: None,
        map_closes: None,
        new_world: None,
    },
    locator: 443,
    map_background: 0x4C,
    map_cell: None,
    map_click_offset: [24, 24],
    map_icons: [
        377, 375, 363, 364, 365, 366, 367, 371, 373, 369, 368, 372, 374, 370, 376, 639, 408, 1138,
        1131, 1139,
    ],
    map_marker: 639,
    keys_that_are_tools: [531, 645, 1087, 1075],
    goal_giver_kind: 11,
    goal_giver_face: 791,
    special_item: 696,
    passage_zone_kinds: &[6, 7],
    healing: &[(696, 50), (1085, 75), (1133, 25)],
    harmful_on_hero: 35,
    harmful_on_meter: 35,
    most_games_won: Some(11),
    hero_start: Point { x: 11, y: 5 },
};

/// Sounds: 0x40D310, 0x4097F0, 0x422860, 0x406970, 0x40EC38, 0x40E908, 0x427851. Map:
/// 0x41EF40, 0x415640, 0x407439. Items: 0x426FF0, 0x40BE00, 0x4097F0. Passages: 0x408130 and
/// its callers. Start: 0x4211A3.
static YODA: Rules = Rules {
    sounds: Sounds {
        item_used: 0,
        push: 1,
        pick_up: 3,
        hurt: 4,
        no_go: 6,
        death: 5,
        won: 63,
        lost: 62,
        teleporter: 49,
        map_opens: Some(34),
        map_closes: Some(35),
        new_world: Some(58),
    },
    locator: 421,
    map_background: 0,
    map_cell: Some(836),
    map_click_offset: [20, 19],
    map_icons: [
        832, 829, 817, 818, 819, 820, 821, 825, 827, 823, 822, 826, 828, 824, 830, 837, 831, 835,
        834, 833,
    ],
    map_marker: 837,
    keys_that_are_tools: [531, 645, 1087, 1075],
    goal_giver_kind: 16,
    goal_giver_face: 780,
    special_item: 459,
    passage_zone_kinds: &[6, 7, 11],
    healing: &[
        (505, 100),
        (506, 100),
        (480, 50),
        (482, 50),
        (1196, 50),
        (1197, 50),
        (1198, 50),
        (507, 25),
    ],
    harmful_on_hero: 25,
    harmful_on_meter: 50,
    most_games_won: None,
    hero_start: Point { x: 10, y: 10 },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_won_game_counts_up_to_11_with_a_signed_compare() {
        let won = |games_won| Rules::of(GameKind::Indy).games_won_after(GameEnd::Won, games_won);
        assert_eq!([0, 10, 11, 40].map(won), [1, 11, 11, 11]);
        assert_eq!(won(0x8000), 0x8001);
        assert_eq!(won(0xFFFF), 0);
        let lost = Rules::of(GameKind::Indy).games_won_after(GameEnd::Lost, 3);
        assert_eq!(lost, 3);
    }

    #[test]
    fn yoda_stories_counts_won_games_without_a_limit() {
        let won = |games_won| Rules::of(GameKind::Yoda).games_won_after(GameEnd::Won, games_won);
        assert_eq!([0, 11, 40].map(won), [1, 12, 41]);
    }
}
