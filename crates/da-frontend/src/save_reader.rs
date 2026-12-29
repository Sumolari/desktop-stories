//! What the save picker shows of a world file: its game area, its puzzles and its world size.
//! It needs the data of the game of the file, and no running game.

use da_engine::random::{CRand, Random};
use da_engine::{Scene, WorldMap, world_file};
use da_formats::save_extension::{self, ChunkId};
use da_formats::{GameData, GameKind};
use da_render::RgbImage;

use crate::Play;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldSummary {
    /// The world size of New game (1 to 3). `None`: a file of the original, or of an earlier
    /// version of the port, does not tell it.
    pub world_size: Option<u16>,
    /// The puzzles of the world (its gates and the goal) and how many are solved.
    pub puzzles: usize,
    pub solved: usize,
}

/// Reads the saves of a game that is not in play.
pub struct SaveReader {
    game: GameData,
}

impl SaveReader {
    #[must_use]
    pub const fn new(game: GameData) -> Self {
        Self { game }
    }

    #[must_use]
    pub const fn game_kind(&self) -> GameKind {
        self.game.kind
    }

    /// As [`Play::world_file_picture`].
    #[must_use]
    pub fn picture(&self, bytes: &[u8]) -> Option<RgbImage> {
        picture(&self.game, bytes)
    }

    /// As [`Play::world_file_summary`].
    #[must_use]
    pub fn summary(&self, bytes: &[u8]) -> Option<WorldSummary> {
        summary(&self.game, bytes)
    }
}

impl Play {
    /// The game area of the world file `bytes`, for a save that has no thumbnail in the
    /// cache of the front end. `None` for a file that is not a world.
    #[must_use]
    pub fn world_file_picture(&self, bytes: &[u8]) -> Option<RgbImage> {
        picture(&self.game, bytes)
    }

    /// The size and the puzzles of the world file `bytes`, for the save picker. `None` for
    /// a file that is not a world.
    #[must_use]
    pub fn world_file_summary(&self, bytes: &[u8]) -> Option<WorldSummary> {
        summary(&self.game, bytes)
    }
}

fn picture(game: &GameData, bytes: &[u8]) -> Option<RgbImage> {
    let file = save_extension::split(bytes);
    let state = world_file::load(file.original, game, Random::from(CRand::new(1))).ok()?;
    // An opened world starts with the zone change, which first shows the start-up
    // image: the thumbnail shows the zone as the game shows it after the change.
    let mut scene = Scene::new(game, &state);
    scene.start_up_image = false;
    scene.zone_change_frame = None;
    crate::game_area(game, &scene)
}

fn summary(game: &GameData, bytes: &[u8]) -> Option<WorldSummary> {
    let file = save_extension::split(bytes);
    let state = world_file::load(file.original, game, Random::from(CRand::new(1))).ok()?;
    let cells = state.world.map.iter().flat_map(WorldMap::planet_cells);
    let gates: Vec<bool> = cells
        .filter(|cell| cell.gate.is_some())
        .map(|cell| cell.solved)
        .collect();
    let extension = file.extension.ok().flatten();
    Some(WorldSummary {
        world_size: extension
            .and_then(|extension| extension.get(ChunkId::WORLD_SIZE).and_then(world_size)),
        puzzles: gates.len(),
        solved: gates.iter().filter(|&&solved| solved).count(),
    })
}

/// The world size in the payload of [`ChunkId::WORLD_SIZE`].
pub(crate) fn world_size(payload: &[u8]) -> Option<u16> {
    payload.try_into().ok().map(u16::from_le_bytes)
}
