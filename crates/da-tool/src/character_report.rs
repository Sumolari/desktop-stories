//! Frame sheets and a text table of the characters, to check `CHAR`, `CHWP`, `CAUX` and `SNDS`.

use std::fmt::Write;

use da_formats::GameData;
use da_formats::character::{Character, CharacterKind, sound_file_name};
use da_formats::image::IndexedImage;
use da_formats::render::{self, TRANSPARENT_INDEX};
use da_formats::tile::{TILE_PIXELS, Tile};

/// The 24 frames are drawn as 3 rows of this many frames.
pub const FRAMES_PER_ROW: usize = 8;

/// The frames of the character as one image. Missing frames are left empty.
pub fn frame_sheet(character: &Character, tiles: &[Tile]) -> Result<IndexedImage, String> {
    let empty = Tile {
        flags: 0,
        pixels: Box::new([TRANSPARENT_INDEX; TILE_PIXELS]),
    };
    let frames = character
        .frames
        .iter()
        .map(|frame| match frame {
            None => Ok(empty.clone()),
            Some(tile) => tiles
                .get(usize::from(*tile))
                .cloned()
                .ok_or_else(|| format!("frame tile {tile} does not exist")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(render::tile_atlas(&frames, FRAMES_PER_ROW))
}

pub fn character_name(game: &GameData, number: u16) -> &str {
    game.characters
        .get(&number)
        .map_or("(no such character)", |character| character.name.as_str())
}

pub fn characters_report(game: &GameData) -> String {
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");

    line(format!("CHARACTERS ({})", game.characters.len()));
    line(
        "Frames: 3 rows of 8 tile numbers, '-' for none. Health and damage are not confirmed."
            .into(),
    );
    for (number, character) in &game.characters {
        let reference = match (character.kind, character.reference) {
            (_, None) => "none".to_owned(),
            (CharacterKind::Weapon, Some(sound)) => {
                let file = game
                    .sounds
                    .get(usize::from(sound))
                    .map_or("(no such sound)", |path| sound_file_name(path));
                format!("sound {sound} {file}")
            }
            (_, Some(weapon)) => format!("weapon {weapon} {}", character_name(game, weapon)),
        };
        line(format!(
            "\n{number:2} {}  kind {:?}  movement {}  health {}  damage {}  reference: {reference}",
            character.name, character.kind, character.movement, character.health, character.damage
        ));
        for row in character.frames.chunks(FRAMES_PER_ROW) {
            let tiles: Vec<String> = row
                .iter()
                .map(|frame| frame.map_or_else(|| "-".to_owned(), |tile| tile.to_string()))
                .collect();
            line(format!("   frames {}", tiles.join(" ")));
        }
    }

    line(format!("\nSOUNDS ({})", game.sounds.len()));
    for (number, path) in game.sounds.iter().enumerate() {
        line(format!("  sound {number:2}  {path}"));
    }
    report
}
