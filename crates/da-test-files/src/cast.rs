//! The characters of both games: the hero, weapons and enemies.

use da_formats::character::{Character, CharacterKind, FRAME_COUNT, ITEM_FRAME};

use crate::tiles;
use crate::zones::index;

/// Rows of 8 columns. The standing and walking frames of a character, and the frames of the
/// hero with a weapon.
fn rows(rows: [Option<u16>; 3]) -> [Option<u16>; FRAME_COUNT] {
    std::array::from_fn(|at| rows[at / 8].map(|first| first + index(at % 8)))
}

pub fn hero() -> Character {
    Character {
        name: "HERO".to_owned(),
        kind: CharacterKind::Hero,
        movement: 0,
        frames: rows([Some(tiles::HERO.start); 3]),
        reference: None,
        health: 0,
        damage: 1,
    }
}

pub fn weapon(name: &str, item: u16, has_shot: bool, [sound, damage]: [u16; 2]) -> Character {
    let swing = tiles::SWING.start;
    let mut frames = rows([None, Some(swing), Some(swing)]);
    if has_shot {
        for (column, shot) in [0, 1, 3, 6].into_iter().zip(tiles::SHOT) {
            frames[column] = Some(shot);
        }
    }
    frames[ITEM_FRAME] = Some(item);
    Character {
        name: format!("{name}Weapon"),
        kind: CharacterKind::Weapon,
        movement: 0,
        frames,
        reference: Some(sound),
        health: 0,
        damage,
    }
}

pub fn enemy(name: &str, movement: u16, frames: u16, [health, damage]: [u16; 2]) -> Character {
    Character {
        name: name.to_owned(),
        kind: CharacterKind::Enemy,
        movement,
        frames: rows([Some(frames), None, None]),
        reference: None,
        health,
        damage,
    }
}
