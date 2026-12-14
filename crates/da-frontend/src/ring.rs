//! The play area with a ring of one tile around it, for a shell that draws the fog of
//! the new UI (see [`da_render::play_area_ring_frame`]).

use da_formats::image::IndexedImage;
use da_render::{MissingTile, RingFrame, RingPicture, RingStyle, RingTiles, RingZone};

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
    /// Draw the dashed border lines of the next zones ([`crate::Toggle::ZoneBorderLines`]).
    pub border_lines: bool,
}

/// The ring of [`Play::play_area_ring`] with no text, for a GPU: the steps that draw its
/// palette indexes ([`da_render::ring_tiles`]) and the palette of the scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayAreaTiles {
    pub ring: RingTiles,
    /// The color of each of the 256 palette indexes, opaque RGBA.
    pub palette: Vec<[u8; 4]>,
    /// Draw the dashed border lines of the next zones ([`crate::Toggle::ZoneBorderLines`]).
    pub border_lines: bool,
}

impl Play {
    /// The ring of [`Self::play_area_ring`] with no text, as steps for a GPU. The tiles
    /// of the steps are the tiles of [`Self::tile_indexes`].
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of a zone.
    pub fn play_area_tiles(&self) -> Result<PlayAreaTiles, MissingTile> {
        let (ring, palette) = if let Some((scene, shifts, _)) = self.shown_scene() {
            let sides = self
                .session
                .as_ref()
                .map(da_session::Session::state)
                .map_or_default(|state| state.world.side_zones_of(&self.game, scene.zone));
            (
                da_render::ring_tiles(&self.game, &scene, &shifts, &sides)?,
                da_render::window_palette(&da_render::scene_palette(&self.game, &scene)),
            )
        } else {
            let frame = RingFrame::around(&self.game.startup_image);
            (
                RingTiles {
                    zone: frame.zone,
                    style: frame.style,
                    picture: RingPicture::Frame(frame),
                },
                self.game.palette.clone(),
            )
        };
        Ok(PlayAreaTiles {
            ring,
            palette: (0..=u8::MAX)
                .map(|index| {
                    let color = palette.color(index);
                    [color.r, color.g, color.b, u8::MAX]
                })
                .collect(),
            border_lines: self.toggles.is_on(crate::Toggle::ZoneBorderLines),
        })
    }

    /// All tiles of the game as palette indexes, `columns` tiles in each row: the tiles of
    /// [`Self::play_area_tiles`] (tile `i` at column `i % columns`, row `i / columns`).
    #[must_use]
    pub fn tile_indexes(&self, columns: usize) -> IndexedImage {
        da_render::tile_atlas(&self.game.tiles, columns)
    }

    /// [`Play::play_area`] with the ring around it. With `with_text` the text bubble of
    /// the original shows in the play area, as in [`Play::play_area`].
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of a zone.
    pub fn play_area_ring(&self, with_text: bool) -> Result<PlayAreaRing, MissingTile> {
        let (ring, palette) = match self.shown_scene() {
            Some((scene, shifts, text)) => {
                // Until frame 5 of a zone change the scene shows the zone that the hero
                // left: its ring shows the zones next to it, not next to the current zone.
                let sides = self
                    .session
                    .as_ref()
                    .map(da_session::Session::state)
                    .map_or_default(|state| state.world.side_zones_of(&self.game, scene.zone));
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
        // One table of the 256 colors, then one copy for each shown pixel.
        let colors: Vec<[u8; 4]> = (0..=u8::MAX)
            .map(|index| {
                let color = palette.color(index);
                [color.r, color.g, color.b, u8::MAX]
            })
            .collect();
        let mut rgba = vec![0; ring.image.pixels.len() * 4];
        for ((out, &index), &shown) in rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&ring.image.pixels)
            .zip(&ring.shown)
        {
            if shown {
                *out = colors[usize::from(index)];
            }
        }
        Ok(PlayAreaRing {
            picture: Picture {
                width: ring.image.width,
                height: ring.image.height,
                rgba,
            },
            zone: ring.zone,
            style: ring.style,
            border_lines: self.toggles.is_on(crate::Toggle::ZoneBorderLines),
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
    pub(super) fn playing_in_zone_of_kind(kind: u16) -> Play {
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

#[cfg(test)]
mod original_data {
    use std::path::Path;
    use std::time::Duration;

    use da_engine::{OBJECT_LAYER, Position};
    use da_formats::GameData;
    use da_input::{Change, Device, KeyCode};
    use da_render::RingEdges;

    use crate::Play;

    /// The rings from a walk to the right from the cell of row `y` on the right border of
    /// the start zone, from the first frame in another zone; `None` when the hero does not
    /// slide into the next zone.
    fn rings_of_a_walk_over_the_right_edge(game: &GameData, y: usize) -> Option<Vec<RingEdges>> {
        let mut play = Play::new(game.clone(), 0);
        play.start_world().unwrap();
        let mut time = Duration::ZERO;
        for _ in 0..800 {
            time += Duration::from_millis(10);
            play.advance_to(time);
        }
        play.advance_to(time);
        let world = &mut play.session.as_mut()?.state_mut().world;
        let x = world.current_zone().width - 1;
        world.hero.position = Position { x, y };
        let zone = |play: &Play| {
            play.session
                .as_ref()
                .map(|session| session.state().world.zone)
        };
        let start = zone(&play);
        play.key(
            Device::KEYBOARD,
            Some(KeyCode::ArrowRight),
            None,
            Change::Down,
            time,
        );
        let mut rings = Vec::new();
        for _ in 0..300 {
            time += Duration::from_millis(10);
            play.advance_to(time);
            if zone(&play) != start {
                play.key(
                    Device::KEYBOARD,
                    Some(KeyCode::ArrowRight),
                    None,
                    Change::Up,
                    time,
                );
                let ring = play.play_area_ring(false).ok()?;
                rings.push(ring.zone?.edges);
            }
        }
        (!rings.is_empty()).then_some(rings)
    }

    /// In the edge slide, the sides of the new zone that do not touch the old zone have the
    /// edges that they have after the slide.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_ring_edges_in_the_edge_slide_are_the_edges_after_it() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
        let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
        let game = GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut probe = Play::new(game.clone(), 0);
        probe.start_world().unwrap();
        let world = &probe.session.as_ref().unwrap().state().world;
        let right = world.side_zones(&game).right.expect("a zone on the right");
        let zone = world.current_zone();
        let x = zone.width - 1;
        let free = |zone: &da_formats::zone::Zone, x, y| {
            zone.cell(x, y)
                .is_some_and(|cell| cell[OBJECT_LAYER].is_none())
        };
        let rings = (0..zone.height.min(right.height))
            .filter(|&y| free(zone, x, y) && free(&right, 0, y))
            .find_map(|y| rings_of_a_walk_over_the_right_edge(&game, y))
            .expect("a row where the hero slides into the next zone");
        let after = *rings.last().unwrap();
        for edges in &rings {
            assert_eq!(
                (edges.up, edges.down, edges.right),
                (after.up, after.down, after.right)
            );
        }
    }

    /// The RGBA of the ring steps of `play`, drawn on the CPU as a GPU draws them.
    fn draw_steps(play: &Play) -> Vec<u8> {
        let tiles = play.play_area_tiles().unwrap();
        let side = da_render::RING_SIZE;
        let (mut index, mut shown) = (vec![0_u8; side * side], vec![false; side * side]);
        match &tiles.ring.picture {
            crate::RingPicture::Frame(frame) => {
                index.clone_from(&frame.image.pixels);
                shown.clone_from(&frame.shown);
            }
            crate::RingPicture::Steps(steps) => {
                let mut set = |x: i32, y: i32, value: u8| {
                    let at = usize::try_from(y).unwrap() * side + usize::try_from(x).unwrap();
                    index[at] = value;
                    shown[at] = true;
                };
                for step in steps {
                    match *step {
                        crate::RingStep::Fill { rect, index } => {
                            for y in rect[1]..rect[3] {
                                for x in rect[0]..rect[2] {
                                    set(x, y, index);
                                }
                            }
                        }
                        crate::RingStep::Tile {
                            tile,
                            left,
                            top,
                            transparent,
                            clip,
                        } => {
                            let pixels = &play.game().tiles[usize::from(tile)].pixels;
                            for v in 0..32 {
                                for u in 0..32 {
                                    let (x, y) = (left + u, top + v);
                                    let inside =
                                        x >= clip[0] && y >= clip[1] && x < clip[2] && y < clip[3];
                                    let pixel = pixels[usize::try_from(v * 32 + u).unwrap()];
                                    if inside && (!transparent || pixel != 0) {
                                        set(x, y, pixel);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        index
            .iter()
            .zip(&shown)
            .flat_map(|(&i, &on)| {
                if on {
                    tiles.palette[usize::from(i)]
                } else {
                    [0; 4]
                }
            })
            .collect()
    }

    fn check_steps(play: &Play, what: &str) {
        let tiles = play.play_area_tiles().unwrap();
        let ring = play.play_area_ring(false).unwrap();
        assert_eq!(
            (tiles.ring.zone, tiles.ring.style),
            (ring.zone, ring.style),
            "{what}"
        );
        assert!(
            draw_steps(play) == ring.picture.rgba,
            "{what}: the steps draw the ring"
        );
    }

    #[test]
    fn the_ring_steps_draw_the_ring_of_each_zone_kind() {
        for kind in [0, 9, 13, 14, da_engine::ROOM_KIND] {
            check_steps(
                &super::tests::playing_in_zone_of_kind(kind),
                &format!("kind {kind}"),
            );
        }
    }

    /// The steps draw the ring of the CPU in each frame of a walk through some zones, with
    /// the scroll, the sprites, the next zones, the slides and the zone changes.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_ring_steps_draw_the_ring_of_a_walk() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
        let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
        let game = GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        let mut time = Duration::ZERO;
        let keys = [
            KeyCode::ArrowDown,
            KeyCode::ArrowRight,
            KeyCode::ArrowUp,
            KeyCode::ArrowLeft,
        ];
        let (mut steps, mut slides, mut changes) = (0, 0, 0);
        for (turn, key) in keys.iter().cycle().take(12).enumerate() {
            play.key(Device::KEYBOARD, Some(*key), None, Change::Down, time);
            for frame in 0..150 {
                time += Duration::from_millis(16);
                play.advance_to(time);
                check_steps(&play, &format!("turn {turn} frame {frame}"));
                if let Ok(tiles) = play.play_area_tiles()
                    && matches!(tiles.ring.picture, crate::RingPicture::Steps(_))
                {
                    steps += 1;
                }
                if let Some((scene, _, _)) = play.shown_scene() {
                    slides += usize::from(scene.slide.is_some());
                    changes += usize::from(scene.zone_change_frame.is_some());
                }
            }
            play.key(Device::KEYBOARD, Some(*key), None, Change::Up, time);
        }
        println!(
            "{steps} of 1800 frames with steps, {slides} slide frames, {changes} zone change frames; {}",
            play.status()
        );
        assert!(
            steps > 1700,
            "all frames after the start-up image have steps"
        );
        assert!(
            slides > 10 && changes > 10,
            "the walk has slides and zone changes"
        );
    }
}
