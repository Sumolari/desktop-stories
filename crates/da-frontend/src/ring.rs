//! The play area with a ring of one tile around it, for a shell that draws the fog of
//! the new UI (see [`da_render::play_area_ring_frame`]).

use da_render::{MissingTile, RingFrame, RingStyle, RingZone};

use crate::{Picture, Play};

/// The play area of [`Play::play_area`] with one tile of the plane around it:
/// [`da_render::RING_SIZE`] × [`da_render::RING_SIZE`] pixels. The pixels of
/// [`Play::play_area`] are at ([`da_formats::tile::TILE_SIZE`],
/// [`da_formats::tile::TILE_SIZE`]), with no change. A ring pixel that shows nothing is
/// transparent black: after a wall, at a corner that is in no zone that the ring knows,
/// and around the world map and the start-up image. The shell fills these pixels, for
/// example with a wall or with a corner tile mirrored from the next ring tiles. Around a
/// room the ring pixels out of the room are opaque black ([`da_render::Edge::Closed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayAreaRing {
    pub picture: Picture,
    /// The current zone in the picture and the edge of each side, or `None` when the play
    /// area shows no zone with edges (see [`RingFrame::zone`]).
    pub zone: Option<RingZone>,
    /// What the ring shows and what the shell draws over it: the fog only with
    /// [`RingStyle::Fog`]; no fog and no walls with [`RingStyle::BlackBars`].
    pub style: RingStyle,
}

impl Play {
    /// [`Play::play_area`] with the ring around it. With `with_text` the text bubble of
    /// the original shows in the play area, as in [`Play::play_area`].
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of a zone.
    pub fn play_area_ring(&self, with_text: bool) -> Result<PlayAreaRing, MissingTile> {
        let (ring, palette) = match self.shown_scene() {
            Some((scene, shifts, text)) => {
                // Until frame 5 of a zone change the scene shows the zone that the hero
                // left, and the zones next to the current zone are not next to it.
                let sides = self
                    .session
                    .as_ref()
                    .map(da_session::Session::state)
                    .filter(|state| state.world.zone == scene.zone)
                    .map_or_default(|state| state.world.side_zones(&self.game));
                let text = with_text.then_some(text);
                (
                    da_render::play_area_ring_frame(&self.game, &scene, &shifts, text, &sides)?,
                    da_render::window_palette(&da_render::scene_palette(&self.game, &scene)),
                )
            }
            None => (
                RingFrame::around(&self.game.startup_image),
                self.game.palette.clone(),
            ),
        };
        let rgba = ring
            .image
            .pixels
            .iter()
            .zip(&ring.shown)
            .flat_map(|(&index, &shown)| {
                if shown {
                    let color = palette.color(index);
                    [color.r, color.g, color.b, u8::MAX]
                } else {
                    [0; 4]
                }
            })
            .collect();
        Ok(PlayAreaRing {
            picture: Picture {
                width: ring.image.width,
                height: ring.image.height,
                rgba,
            },
            zone: ring.zone,
            style: ring.style,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use da_engine::test_game;
    use da_formats::tile::{TILE_PIXELS, TILE_SIZE, Tile};
    use da_render::{Edge, RING_SIZE, RingEdges, RingStyle};

    use crate::Play;

    /// A game in zone 0 of the test game, with zone kind `kind`, after the zone change.
    fn playing_in_zone_of_kind(kind: u16) -> Play {
        let mut game = test_game::game();
        game.tiles.resize_with(200, || Tile {
            flags: 0,
            pixels: Box::new([5; TILE_PIXELS]),
        });
        game.zones[0].kind = kind;
        let mut play = Play::new(game, 0);
        play.start(0).unwrap();
        for step in 1..=100 {
            play.advance_to(Duration::from_millis(50) * step);
        }
        play
    }

    #[test]
    fn the_ring_of_the_start_up_scene_and_the_end_screens_is_opaque_with_no_zone() {
        for kind in [9, 13, 14] {
            let ring = playing_in_zone_of_kind(kind).play_area_ring(false).unwrap();
            assert_eq!(ring.style, RingStyle::BlackBars, "kind {kind}");
            assert_eq!(ring.zone, None);
            assert!(ring.picture.rgba.chunks(4).all(|pixel| pixel[3] == u8::MAX));
        }
    }

    #[test]
    fn the_ring_of_a_room_has_black_bars_and_closed_edges() {
        let ring = playing_in_zone_of_kind(da_engine::ROOM_KIND)
            .play_area_ring(false)
            .unwrap();
        assert_eq!(ring.style, RingStyle::Fog);
        assert!(ring.picture.rgba.chunks(4).all(|pixel| pixel[3] == u8::MAX));
        assert_eq!(
            &ring.picture.rgba[..4],
            [0, 0, 0, u8::MAX],
            "a black corner"
        );
        assert_eq!(
            ring.zone.expect("a zone").edges,
            RingEdges {
                up: Edge::Closed,
                down: Edge::Closed,
                left: Edge::Closed,
                right: Edge::Closed,
            }
        );
    }

    /// Zone 0 of the test game is 3 × 3 cells, and a game that starts in a zone has no
    /// world map: so the ring has walls on all sides.
    #[test]
    fn the_ring_has_the_play_area_in_its_middle_and_walls_around_a_small_zone() {
        let play = playing_in_zone_of_kind(test_game::game().zones[0].kind);
        let view = play.play_area(false).unwrap();
        let ring = play.play_area_ring(false).unwrap();
        let picture = &ring.picture;
        assert_eq!((picture.width, picture.height), (RING_SIZE, RING_SIZE));
        for (y, row) in view.rgba.chunks(view.width * 4).enumerate() {
            let start = ((y + TILE_SIZE) * RING_SIZE + TILE_SIZE) * 4;
            assert_eq!(row, &picture.rgba[start..start + row.len()], "row {y}");
        }
        assert_eq!(&picture.rgba[..4], [0; 4], "the top left corner");
        assert_eq!(ring.style, RingStyle::Fog);
        let zone = ring.zone.expect("a zone");
        assert_eq!(
            (zone.left, zone.top, zone.right, zone.bottom),
            (32, 32, 128, 128)
        );
        assert_eq!(
            zone.edges,
            RingEdges {
                up: Edge::Wall,
                down: Edge::Wall,
                left: Edge::Wall,
                right: Edge::Wall,
            }
        );
    }
}
