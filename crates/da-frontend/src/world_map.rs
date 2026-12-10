//! The world map as data, and small pictures of zones, for a front end that draws its
//! own map.

use da_engine::map_overview::{self, MapOverview};
use da_formats::tile::TILE_SIZE;

use crate::{Picture, Play};

impl Play {
    /// The world map of the current game (see [`map_overview::overview`]); `None` while
    /// the start-up image shows, and for a game that started in a zone.
    #[must_use]
    pub fn world_map(&self) -> Option<MapOverview> {
        let session = self.session.as_ref()?;
        map_overview::overview(&self.game, session.state())
    }

    /// A small picture of `zone` as the game data has it (not as a visit changed it):
    /// `pixels_per_tile` × `pixels_per_tile` pixels for each tile, each pixel the mean
    /// color of its part of the tile. `pixels_per_tile` is kept in 1 to the tile size.
    /// `None` when the zone does not exist or refers to a tile that does not exist.
    #[must_use]
    pub fn zone_miniature(&self, zone: u16, pixels_per_tile: usize) -> Option<Picture> {
        let zone = self.game.zones.get(usize::from(zone))?;
        let image = da_render::render_zone(zone, &self.game.tiles).ok()?;
        let palette = da_render::window_palette(&self.game.palette);
        let block = TILE_SIZE / pixels_per_tile.clamp(1, TILE_SIZE);
        let width = image.width / block;
        let height = image.height / block;
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0_usize; 3];
                for row in y * block..(y + 1) * block {
                    for column in x * block..(x + 1) * block {
                        let color = palette.color(image.pixels[row * image.width + column]);
                        sum[0] += usize::from(color.r);
                        sum[1] += usize::from(color.g);
                        sum[2] += usize::from(color.b);
                    }
                }
                let mean = |total: usize| u8::try_from(total / (block * block)).unwrap_or(u8::MAX);
                rgba.extend([mean(sum[0]), mean(sum[1]), mean(sum[2]), u8::MAX]);
            }
        }
        Some(Picture {
            width,
            height,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use da_engine::test_game::game;

    use super::*;

    #[test]
    fn no_world_map_shows_before_a_game() {
        assert_eq!(Play::new(game(), 0).world_map(), None);
    }

    #[test]
    fn a_zone_miniature_has_the_asked_pixels_for_each_tile() {
        let play = Play::new(game(), 0);
        let zone = &play.game().zones[0];
        for pixels_per_tile in [1, 4] {
            let picture = play.zone_miniature(0, pixels_per_tile).unwrap();
            assert_eq!(picture.width, zone.width * pixels_per_tile);
            assert_eq!(picture.height, zone.height * pixels_per_tile);
            assert_eq!(picture.rgba.len(), picture.width * picture.height * 4);
        }
        assert_eq!(play.zone_miniature(u16::MAX, 1), None);
    }
}
