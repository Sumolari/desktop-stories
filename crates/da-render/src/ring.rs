//! The play area with a ring of one tile around it, for the new UI: the clear 9 × 9 view
//! of [`crate::play_area_frame`], and around it what is really next to the view. The front
//! end draws the fog over the ring.
//!
//! All parts are in one plane of zone pixels. The current zone has its top left pixel at
//! (0, 0). The zone that a walk over an edge goes to touches that edge, and the walk keeps
//! the other coordinate of the hero cell: so the zone on the right has its top left pixel
//! at (current width, 0), and the zone above at (0, −its height). The ring shows the plane
//! around the view origin of the scene.

use da_engine::{Heading, OBJECT_LAYER, Point, ROOM_KIND, Scene, SideZones, SlideScene};
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::tile::{TILE_SIZE, Tile};
use da_formats::zone::{Cell, LAYERS, Zone};

use crate::bubble::TextView;
use crate::zone::{MissingTile, Shift, TRANSPARENT_INDEX, render_cells};
use crate::{BLACK, VIEW_SIZE, play_area_frame, shows_ring};

/// The width and the height of a [`RingFrame`]: the view and one tile on each side.
pub const RING_SIZE: usize = VIEW_SIZE + 2 * TILE_SIZE;
/// The pixels of the ring on each side of the view.
const BAND: i32 = 32;
const VIEW: i32 = 9 * BAND;

/// What one side of the ring shows. The ring on a side is the band of one tile between
/// the view and the edge of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// The current zone goes on: on this side, the band is in the zone.
    ZoneContinues,
    /// The band reaches the border of the current zone on this side, and a zone is after
    /// the border. The ring shows the first tiles of that zone.
    NextZone,
    /// The band reaches the border of the current zone on this side, and the hero cannot
    /// go over that border to a zone of the world. The ring shows nothing after the border,
    /// and the front end draws there a wall with the no-entry mark.
    Wall,
    /// The band reaches the border of a room (zone kind [`ROOM_KIND`]) on this side. The
    /// ring pixels after the border are opaque black: a black bar. The front end draws no
    /// fog, no wall and no mark over the black bar.
    Closed,
}

/// The [`Edge`] of each side of the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingEdges {
    pub up: Edge,
    pub down: Edge,
    pub left: Edge,
    pub right: Edge,
}

/// The current zone in the ring: the rectangle of its pixels, in pixels of the
/// [`RingFrame`] (the right and bottom edges are outside), and the edge of each side. The
/// rectangle can go past the picture. Each border line of the zone is on a side of this
/// rectangle. Smooth movement moves the view by less than one tile, so a border can be
/// in the ring at a position that is not a tile edge.
///
/// In the edge slide, the current zone is the zone that the hero goes to, and the
/// rectangle moves with the slide: its border with the zone that the hero left crosses the
/// view. The edges tell only about the borders of the current zone, not about the borders
/// of the zone that the hero left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingZone {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub edges: RingEdges,
    /// The border tiles where the next zone is, but the hero cannot go over the border.
    pub blocked: BlockedTiles,
}

/// For each side of the current zone, the border tiles where a walk over the edge does not
/// go to the next zone: the arrival cell in the next zone has a tile in its object layer
/// (`cross_edge` of the engine), or the next zone has no such cell. Bit `i` is tile `i` of the
/// side, from the left or from the top of the current zone. Only for the sides with
/// [`Edge::NextZone`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlockedTiles {
    pub up: u64,
    pub down: u64,
    pub left: u64,
    pub right: u64,
}

/// The zone kinds of the start-up scene (9), the won screen (13, zone `YouWin`) and the
/// lost screen (14, zone `TryAgain`): their ring is [`RingStyle::BlackBars`].
const BLACK_BAR_ZONE_KINDS: [u16; 3] = [9, 13, 14];

/// What the ring of a [`RingFrame`] shows, and what the front end draws over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingStyle {
    /// The ring shows the zone plane around the view, and [`RingFrame::zone`] tells its
    /// edges. The front end draws the fog over the ring, and the walls. It draws nothing
    /// over the black bars of the [`Edge::Closed`] sides.
    Fog,
    /// The ring is opaque black: a zone change hides the edge of the play area in this
    /// frame, as the hidden rings of the play area.
    ZoneChange,
    /// The ring is opaque black, and the front end draws no fog and no walls: the zone
    /// has kind 9 (start-up scene), 13 (`YouWin`) or 14 (`TryAgain`).
    BlackBars,
    /// The ring shows nothing (transparent): the world map and the start-up image. The
    /// front end fills it.
    Empty,
}

/// The play area with its ring: [`RING_SIZE`] × [`RING_SIZE`] pixels. The view of
/// [`play_area_frame`] is at ([`TILE_SIZE`], [`TILE_SIZE`]), with no change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingFrame {
    pub image: IndexedImage,
    /// For each pixel: true when the pixel shows something. A ring pixel shows nothing
    /// after a [`Edge::Wall`] border, at a corner of the ring that is in no zone that the
    /// ring knows, and around the world map and the start-up image. Around a room, all the
    /// ring pixels out of the room show black.
    pub shown: Vec<bool>,
    /// `None` when the play area shows no zone with edges: the world map, the start-up
    /// image, the zones of [`RingStyle::BlackBars`], and the frames of a zone change that
    /// hide the edge of the play area. [`Self::style`] tells which.
    pub zone: Option<RingZone>,
    /// `Some` [`Self::zone`] only with [`RingStyle::Fog`].
    pub style: RingStyle,
}

impl RingFrame {
    /// `view` in the middle of a ring that shows nothing ([`RingStyle::Empty`]).
    #[must_use]
    pub fn around(view: &IndexedImage) -> Self {
        let mut ring = Self {
            image: IndexedImage {
                width: RING_SIZE,
                height: RING_SIZE,
                pixels: vec![TRANSPARENT_INDEX; RING_SIZE * RING_SIZE],
            },
            shown: vec![false; RING_SIZE * RING_SIZE],
            zone: None,
            style: RingStyle::Empty,
        };
        for (y, row) in view.pixels.chunks(view.width.max(1)).enumerate() {
            for (x, &pixel) in row.iter().enumerate() {
                let (x, y) = (x + TILE_SIZE, y + TILE_SIZE);
                if x < RING_SIZE && y < RING_SIZE {
                    ring.image.pixels[y * RING_SIZE + x] = pixel;
                    ring.shown[y * RING_SIZE + x] = true;
                }
            }
        }
        ring
    }

    /// Makes the pixels of the ring that show nothing opaque black.
    fn fill_black(&mut self, style: RingStyle) {
        for (pixel, shown) in self.image.pixels.iter_mut().zip(&mut self.shown) {
            if !*shown {
                *pixel = BLACK;
                *shown = true;
            }
        }
        self.style = style;
    }
}

/// A side of the current zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Up,
    Down,
    Left,
    Right,
}

/// The pixels of a zone in the plane.
enum Pixels<'a> {
    /// A picture of the zone, with its sprites.
    Picture(IndexedImage),
    /// The cells of a zone without sprites. Only the pixels that the ring shows are
    /// read, so the zone is not drawn.
    Cells(&'a Zone),
}

/// A zone in the plane, with its top left pixel at (`left`, `top`).
/// A rectangle of the plane.
#[derive(Clone, Copy)]
struct Area {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

struct Placed<'a> {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    pixels: Pixels<'a>,
    /// The side of the current zone that this zone touches; `None` for the current zone.
    side: Option<Side>,
}

impl Placed<'_> {
    /// The pixel at (`x`, `y`) of the plane, if this zone has it.
    fn pixel(&self, tiles: &[Tile], x: i32, y: i32) -> Option<u8> {
        let (x, y) = (x - self.left, y - self.top);
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return None;
        }
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        match &self.pixels {
            Pixels::Picture(image) => image.pixels.get(y * image.width + x).copied(),
            Pixels::Cells(zone) => {
                let cell = zone.cell(x / TILE_SIZE, y / TILE_SIZE)?;
                Some(cell_pixel(tiles, cell, x % TILE_SIZE, y % TILE_SIZE))
            }
        }
    }
}

/// The pixel at (`x`, `y`) of a cell, as [`render_cells`] draws it without sprites: the
/// floor tile, then the other layers without their transparent pixels.
fn cell_pixel(tiles: &[Tile], cell: &Cell, x: usize, y: usize) -> u8 {
    (0..LAYERS).fold(TRANSPARENT_INDEX, |below, layer| {
        let pixel = cell[layer]
            .and_then(|tile| tiles.get(usize::from(tile)))
            .map(|tile| tile.pixels[y * TILE_SIZE + x]);
        match pixel {
            Some(pixel) if layer == 0 || pixel != TRANSPARENT_INDEX => pixel,
            _ => below,
        }
    })
}

fn pixels(cells: usize) -> i32 {
    i32::try_from(cells * TILE_SIZE).unwrap_or(i32::MAX)
}

/// The style of an opaque black ring around the zone of `scene`, if it has one.
fn black_ring_style(game: &GameData, scene: &Scene) -> Option<RingStyle> {
    if scene
        .zone_change_frame
        .is_some_and(|frame| !shows_ring(frame, 0))
    {
        return Some(RingStyle::ZoneChange);
    }
    let kind = game.zones.get(usize::from(scene.zone))?.kind;
    BLACK_BAR_ZONE_KINDS
        .contains(&kind)
        .then_some(RingStyle::BlackBars)
}

/// The play area of [`play_area_frame`] with the ring around it. `sides` are the zones
/// next to the zone of `scene` (see [`da_engine::World::side_zones`]); give
/// [`SideZones::default`] when they are not known, then the ring shows no next zone.
///
/// A room (zone kind [`ROOM_KIND`]) has no next zones, and the ring does not use `sides`.
/// Its borders in the ring are [`Edge::Closed`], with black bars after them.
///
/// In the edge slide, the plane also has the zone that the hero left, where the slide
/// shows it, with the zones next to it ([`SlideScene::sides`]), and the ring moves with the
/// slide. The edges are the edges of the new zone. The slide of the original puts the new
/// zone 1 pixel too far (see `slide_view`), and the view keeps that; the ring does not,
/// so at the border between the view and the ring the new zone can be 1 pixel off.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn play_area_ring_frame(
    game: &GameData,
    scene: &Scene,
    sprite_shifts: &[Shift],
    text: Option<TextView>,
    sides: &SideZones,
) -> Result<RingFrame, MissingTile> {
    let view = play_area_frame(game, scene, sprite_shifts, text)?;
    let mut ring = RingFrame::around(&view);
    if scene.map.is_some() || scene.start_up_image {
        return Ok(ring);
    }
    if let Some(style) = black_ring_style(game, scene) {
        ring.fill_black(style);
        return Ok(ring);
    }
    let current = render_cells(
        scene.width,
        &scene.cells,
        &game.tiles,
        &scene.sprites,
        sprite_shifts,
        &scene.overlays,
    )?;
    let (width, height) = (pixels(scene.width), pixels(scene.height));
    let mut placed = vec![Placed {
        left: 0,
        top: 0,
        width,
        height,
        pixels: Pixels::Picture(current),
        side: None,
    }];
    let room = game
        .zones
        .get(usize::from(scene.zone))
        .is_some_and(|zone| zone.kind == ROOM_KIND);
    let mut camera = scene.view;
    let mut old_zone = None;
    if let Some(slide) = &scene.slide {
        let (old, slide_camera) = slide_parts(game, slide, scene.view, width, height)?;
        old_zone = Some(Area {
            left: old.left,
            top: old.top,
            width: old.width,
            height: old.height,
        });
        placed.push(old);
        camera = slide_camera;
    }
    if !room {
        placed.extend(side_parts(sides, (0, 0), width, height, true));
    }
    if let Some((slide, old)) = scene.slide.as_ref().zip(old_zone).filter(|_| !room) {
        // The zones next to the old zone, also the new zone again, after the new zone.
        placed.extend(side_parts(
            &slide.sides,
            (old.left, old.top),
            old.width,
            old.height,
            false,
        ));
    }
    for (index, pixel) in ring.image.pixels.iter_mut().enumerate() {
        if ring.shown[index] {
            continue;
        }
        let x = camera.x - BAND + i32::try_from(index % RING_SIZE).unwrap_or(0);
        let y = camera.y - BAND + i32::try_from(index / RING_SIZE).unwrap_or(0);
        if let Some(found) = placed.iter().find_map(|zone| zone.pixel(&game.tiles, x, y)) {
            *pixel = found;
            ring.shown[index] = true;
        }
    }
    if room {
        ring.fill_black(RingStyle::Fog);
    }
    let edge = |side: Side, band_start: i32, zone_end: i32| {
        if band_start >= 0 && band_start + BAND <= zone_end {
            Edge::ZoneContinues
        } else if placed.iter().any(|zone| zone.side == Some(side)) {
            Edge::NextZone
        } else if room {
            Edge::Closed
        } else {
            Edge::Wall
        }
    };
    let (left, top) = (BAND - camera.x, BAND - camera.y);
    let edges = RingEdges {
        up: edge(Side::Up, camera.y - BAND, height),
        down: edge(Side::Down, camera.y + VIEW, height),
        left: edge(Side::Left, camera.x - BAND, width),
        right: edge(Side::Right, camera.x + VIEW, width),
    };
    ring.zone = Some(RingZone {
        left,
        top,
        right: left + width,
        bottom: top + height,
        edges,
        blocked: blocked_tiles(sides, scene.width, scene.height, edges),
    });
    ring.style = RingStyle::Fog;
    Ok(ring)
}

/// The zones of `sides` in the plane of a current zone of `width` × `height` pixels.
/// The [`BlockedTiles`] of a zone of `columns` × `rows` tiles with the next zones `sides`.
fn blocked_tiles(sides: &SideZones, columns: usize, rows: usize, edges: RingEdges) -> BlockedTiles {
    let mask = |next: Option<&Zone>,
                edge: Edge,
                count: usize,
                arrival: &dyn Fn(&Zone, usize) -> (usize, usize)| {
        let Some(next) = next.filter(|_| edge == Edge::NextZone) else {
            return 0;
        };
        (0..count.min(64))
            .filter(|&tile| {
                let (x, y) = arrival(next, tile);
                next.cell(x, y)
                    .is_none_or(|cell| cell[OBJECT_LAYER].is_some())
            })
            .fold(0, |bits, tile| bits | 1 << tile)
    };
    BlockedTiles {
        up: mask(sides.up.as_ref(), edges.up, columns, &|next, x| {
            (x, next.height.saturating_sub(1))
        }),
        down: mask(sides.down.as_ref(), edges.down, columns, &|_, x| (x, 0)),
        left: mask(sides.left.as_ref(), edges.left, rows, &|next, y| {
            (next.width.saturating_sub(1), y)
        }),
        right: mask(sides.right.as_ref(), edges.right, rows, &|_, y| (0, y)),
    }
}

/// The zones of `sides` around a zone of `width` × `height` pixels at (`left`, `top`) of the plane.
/// With `of_current` they are the next zones of the current zone, and say on which side.
fn side_parts(
    sides: &SideZones,
    (left, top): (i32, i32),
    width: i32,
    height: i32,
    of_current: bool,
) -> impl Iterator<Item = Placed<'_>> {
    let side_zones = [
        (Side::Up, &sides.up),
        (Side::Down, &sides.down),
        (Side::Left, &sides.left),
        (Side::Right, &sides.right),
    ];
    side_zones.into_iter().filter_map(move |(side, zone)| {
        let zone = zone.as_ref()?;
        let (zone_width, zone_height) = (pixels(zone.width), pixels(zone.height));
        let (x, y) = match side {
            Side::Up => (0, -zone_height),
            Side::Down => (0, height),
            Side::Left => (-zone_width, 0),
            Side::Right => (width, 0),
        };
        Some(Placed {
            left: left + x,
            top: top + y,
            width: zone_width,
            height: zone_height,
            pixels: Pixels::Cells(zone),
            side: of_current.then_some(side),
        })
    })
}

/// The zone that the hero left, where the edge slide shows it, and the view origin of
/// the slide step in the plane. `origin` is the view origin in the new zone, which is
/// `width` × `height` pixels.
///
/// The slide shows the old zone from its own view origin on the other axis, so the old
/// zone is placed to match.
fn slide_parts<'a>(
    game: &GameData,
    slide: &SlideScene,
    origin: Point,
    width: i32,
    height: i32,
) -> Result<(Placed<'a>, Point), MissingTile> {
    let image = render_cells(
        slide.width,
        &slide.cells,
        &game.tiles,
        &slide.sprites,
        &[],
        &[],
    )?;
    let old_width = i32::try_from(image.width).unwrap_or(0);
    let old_height = i32::try_from(image.height).unwrap_or(0);
    let left_to_go = VIEW - i32::try_from(slide.shift.min(VIEW_SIZE)).unwrap_or(VIEW);
    let Heading { dx, dy } = slide.heading;
    let (left, top, camera, old_side) = if dy == 0 {
        let top = origin.y - slide.view.y;
        let camera = Point {
            x: origin.x - i32::from(dx.signum()) * left_to_go,
            y: origin.y,
        };
        if dx > 0 {
            (-old_width, top, camera, Side::Left)
        } else {
            (width, top, camera, Side::Right)
        }
    } else {
        let left = origin.x - slide.view.x;
        let camera = Point {
            x: origin.x,
            y: origin.y - i32::from(dy.signum()) * left_to_go,
        };
        if dy > 0 {
            (left, -old_height, camera, Side::Up)
        } else {
            (left, height, camera, Side::Down)
        }
    };
    let old = Placed {
        left,
        top,
        width: old_width,
        height: old_height,
        pixels: Pixels::Picture(image),
        side: Some(old_side),
    };
    Ok((old, camera))
}

#[cfg(test)]
mod tests {
    use da_engine::{GameState, Heading, Point, Scene, SideZones, SlideScene};
    use da_formats::GameData;
    use da_formats::tile::{TILE_PIXELS, TILE_SIZE, Tile};
    use da_formats::zone::Zone;

    use super::*;

    /// The tile of one color: the color is also the tile number.
    const CURRENT: u8 = 10;
    const RIGHT: u8 = 11;
    const UP: u8 = 12;
    const OLD: u8 = 13;
    const DOWN_LEFT: u8 = 14;

    fn game() -> GameData {
        let mut game = da_engine::test_game::game();
        game.tiles.resize_with(usize::from(DOWN_LEFT) + 1, || Tile {
            flags: 0,
            pixels: Box::new([0; TILE_PIXELS]),
        });
        for color in [CURRENT, RIGHT, UP, OLD, DOWN_LEFT] {
            *game.tiles[usize::from(color)].pixels = [color; TILE_PIXELS];
        }
        game
    }

    fn zone(side: usize, color: u8) -> Zone {
        Zone {
            width: side,
            height: side,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(u16::from(color)), None, None]; side * side],
        }
    }

    fn scene(game: &GameData, side: usize, view: Point) -> Scene {
        let state = GameState::new(game, 0, 0).unwrap();
        let zone = zone(side, CURRENT);
        Scene {
            width: zone.width,
            height: zone.height,
            cells: zone.cells,
            view,
            sprites: Vec::new(),
            overlays: Vec::new(),
            message: None,
            map: None,
            zone_change_frame: None,
            start_up_image: false,
            slide: None,
            ..Scene::new(game, &state)
        }
    }

    #[test]
    fn blocked_tiles_are_the_arrival_cells_with_an_object_or_outside_the_next_zone() {
        let mut right = zone(3, RIGHT);
        right.cells[3][OBJECT_LAYER] = Some(u16::from(RIGHT));
        let mut up = zone(2, UP);
        up.cells[2 + 1][OBJECT_LAYER] = Some(u16::from(UP));
        let sides = SideZones {
            right: Some(right),
            up: Some(up),
            down: Some(zone(4, DOWN_LEFT)),
            ..SideZones::default()
        };
        let edges = RingEdges {
            up: Edge::NextZone,
            down: Edge::ZoneContinues,
            left: Edge::Wall,
            right: Edge::NextZone,
        };
        let blocked = blocked_tiles(&sides, 4, 4, edges);
        assert_eq!(
            blocked.right, 0b1010,
            "row 1 has an object, row 3 is out of the zone"
        );
        assert_eq!(blocked.up, 0b1110, "the bottom row of the zone above");
        assert_eq!((blocked.down, blocked.left), (0, 0), "no next-zone edge");
    }

    fn at(ring: &RingFrame, x: usize, y: usize) -> Option<u8> {
        let index = y * RING_SIZE + x;
        ring.shown[index].then(|| ring.image.pixels[index])
    }

    const MIDDLE: usize = RING_SIZE / 2;
    const LAST: usize = RING_SIZE - 1;

    #[test]
    fn the_constants_agree_with_the_tile_size() {
        assert_eq!(usize::try_from(BAND).unwrap(), TILE_SIZE);
        assert_eq!(usize::try_from(VIEW).unwrap(), VIEW_SIZE);
    }

    #[test]
    fn the_view_is_the_play_area_with_no_change() {
        let game = game();
        let scene = scene(&game, 18, Point { x: 96, y: 160 });
        let view = play_area_frame(&game, &scene, &[], None).unwrap();
        let ring = play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
        assert_eq!(
            (ring.image.width, ring.image.height),
            (RING_SIZE, RING_SIZE)
        );
        for (y, row) in view.pixels.chunks(VIEW_SIZE).enumerate() {
            for (x, &pixel) in row.iter().enumerate() {
                assert_eq!(at(&ring, x + TILE_SIZE, y + TILE_SIZE), Some(pixel));
            }
        }
    }

    #[test]
    fn inside_a_large_zone_the_ring_shows_the_next_tiles_of_the_zone() {
        let game = game();
        let scene = scene(&game, 18, Point { x: 96, y: 160 });
        let ring = play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
        for (x, y) in [(0, 0), (LAST, LAST), (MIDDLE, 0), (0, MIDDLE)] {
            assert_eq!(at(&ring, x, y), Some(CURRENT), "({x}, {y})");
        }
        let zone = ring.zone.unwrap();
        assert_eq!((zone.left, zone.top), (32 - 96, 32 - 160));
        assert_eq!((zone.right, zone.bottom), (32 - 96 + 576, 32 - 160 + 576));
        assert_eq!(
            zone.edges,
            RingEdges {
                up: Edge::ZoneContinues,
                down: Edge::ZoneContinues,
                left: Edge::ZoneContinues,
                right: Edge::ZoneContinues,
            }
        );
    }

    #[test]
    fn at_the_border_the_ring_shows_the_next_zone_or_nothing() {
        let game = game();
        let scene = scene(&game, 9, Point::default());
        let sides = SideZones {
            right: Some(zone(18, RIGHT)),
            up: Some(zone(9, UP)),
            ..SideZones::default()
        };
        let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
        assert_eq!(at(&ring, LAST, MIDDLE), Some(RIGHT));
        assert_eq!(at(&ring, MIDDLE, 0), Some(UP));
        assert_eq!(at(&ring, 0, MIDDLE), None, "a wall on the left");
        assert_eq!(at(&ring, MIDDLE, LAST), None, "a wall at the bottom");
        assert_eq!(
            at(&ring, LAST, LAST),
            Some(RIGHT),
            "row 9 of the zone on the right"
        );
        assert_eq!(at(&ring, LAST, 0), None, "a corner in no zone");
        let zone = ring.zone.unwrap();
        assert_eq!(
            (zone.left, zone.top, zone.right, zone.bottom),
            (32, 32, 320, 320)
        );
        assert_eq!(
            zone.edges,
            RingEdges {
                up: Edge::NextZone,
                down: Edge::Wall,
                left: Edge::Wall,
                right: Edge::NextZone,
            }
        );
    }

    #[test]
    fn a_view_between_two_cells_puts_the_border_in_the_ring() {
        let game = game();
        let scene = scene(&game, 18, Point { x: 16, y: 0 });
        let ring = play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
        assert_eq!(at(&ring, 15, MIDDLE), None);
        assert_eq!(at(&ring, 16, MIDDLE), Some(CURRENT));
        let zone = ring.zone.unwrap();
        assert_eq!(zone.left, 16);
        assert_eq!(zone.edges.left, Edge::Wall);
    }

    #[test]
    fn in_the_edge_slide_the_ring_moves_with_the_two_zones() {
        let game = game();
        let old = zone(9, OLD);
        let slide = |shift| SlideScene {
            width: old.width,
            cells: old.cells.clone(),
            view: Point::default(),
            sprites: Vec::new(),
            heading: Heading { dx: 1, dy: 0 },
            shift,
            sides: SideZones::default(),
        };
        let sides = SideZones {
            left: Some(zone(9, DOWN_LEFT)),
            ..SideZones::default()
        };
        let mut scene = scene(&game, 9, Point::default());
        scene.slide = Some(slide(0));
        let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
        assert_eq!(at(&ring, 0, MIDDLE), None, "left of the old zone");
        assert_eq!(
            at(&ring, LAST, MIDDLE),
            Some(CURRENT),
            "the new zone comes in"
        );
        let ring_zone = ring.zone.unwrap();
        assert_eq!(ring_zone.left, 320, "the border between the zones");
        assert_eq!(ring_zone.edges.left, Edge::NextZone);
        assert_eq!(ring_zone.edges.right, Edge::ZoneContinues);
        scene.slide = Some(slide(144));
        let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
        assert_eq!(
            at(&ring, 0, MIDDLE),
            Some(OLD),
            "the old zone, not the zone on the left"
        );
        assert_eq!(at(&ring, LAST, MIDDLE), Some(CURRENT));
        assert_eq!(ring.zone.unwrap().left, 32 + 144);
        scene.slide = Some(SlideScene {
            sides: SideZones {
                up: Some(zone(9, UP)),
                ..SideZones::default()
            },
            ..slide(144)
        });
        let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
        assert_eq!(at(&ring, 0, 0), Some(UP), "the zone above the old zone");
        scene.slide = Some(slide(VIEW_SIZE));
        let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
        assert_eq!(at(&ring, 0, MIDDLE), Some(OLD));
        assert_eq!(at(&ring, LAST, MIDDLE), None, "a wall after the new zone");
        assert_eq!(ring.zone.unwrap().edges.right, Edge::Wall);
    }

    #[test]
    fn a_zone_change_hides_the_ring_while_it_hides_the_edge_of_the_view() {
        let game = game();
        let mut scene = scene(&game, 9, Point::default());
        for frame in 0..=10 {
            scene.zone_change_frame = Some(frame);
            let ring =
                play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
            assert_eq!(at(&ring, 0, 0), Some(BLACK), "frame {frame}");
            assert_eq!(ring.zone, None);
            assert_eq!(ring.style, RingStyle::ZoneChange);
        }
        scene.zone_change_frame = None;
        let ring = play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
        assert_eq!(at(&ring, 0, 0), None);
        assert!(ring.zone.is_some());
        assert_eq!(ring.style, RingStyle::Fog);
    }

    #[test]
    fn the_start_up_scene_and_the_end_screens_have_black_bars() {
        let mut game = game();
        let sides = SideZones {
            right: Some(zone(9, RIGHT)),
            ..SideZones::default()
        };
        for kind in BLACK_BAR_ZONE_KINDS {
            let scene = scene(&game, 9, Point::default());
            game.zones[usize::from(scene.zone)].kind = kind;
            let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
            for (x, y) in [(0, 0), (LAST, MIDDLE), (MIDDLE, LAST), (LAST, LAST)] {
                assert_eq!(at(&ring, x, y), Some(BLACK), "kind {kind}, ({x}, {y})");
            }
            assert_eq!(at(&ring, MIDDLE, MIDDLE), Some(CURRENT));
            assert_eq!(ring.zone, None);
            assert_eq!(ring.style, RingStyle::BlackBars);
        }
    }

    #[test]
    fn a_small_room_has_black_bars_on_all_sides() {
        let mut game = game();
        let scene = scene(&game, 9, Point::default());
        game.zones[usize::from(scene.zone)].kind = ROOM_KIND;
        let sides = SideZones {
            right: Some(zone(9, RIGHT)),
            ..SideZones::default()
        };
        let ring = play_area_ring_frame(&game, &scene, &[], None, &sides).unwrap();
        for (x, y) in [
            (0, 0),
            (LAST, MIDDLE),
            (MIDDLE, LAST),
            (0, MIDDLE),
            (LAST, 0),
        ] {
            assert_eq!(at(&ring, x, y), Some(BLACK), "({x}, {y})");
        }
        assert_eq!(at(&ring, MIDDLE, MIDDLE), Some(CURRENT));
        assert_eq!(ring.style, RingStyle::Fog);
        assert_eq!(
            ring.zone.unwrap().edges,
            RingEdges {
                up: Edge::Closed,
                down: Edge::Closed,
                left: Edge::Closed,
                right: Edge::Closed,
            }
        );
    }

    #[test]
    fn a_large_room_keeps_the_zone_where_it_continues() {
        let mut game = game();
        let scene = scene(&game, 18, Point { x: 0, y: 160 });
        game.zones[usize::from(scene.zone)].kind = ROOM_KIND;
        let ring = play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
        assert_eq!(
            at(&ring, 0, MIDDLE),
            Some(BLACK),
            "the black bar on the left"
        );
        assert_eq!(at(&ring, 0, 0), Some(BLACK), "the corner in the black bar");
        assert_eq!(at(&ring, LAST, MIDDLE), Some(CURRENT));
        assert_eq!(at(&ring, MIDDLE, 0), Some(CURRENT));
        assert_eq!(at(&ring, MIDDLE, LAST), Some(CURRENT));
        assert_eq!(
            ring.zone.unwrap().edges,
            RingEdges {
                up: Edge::ZoneContinues,
                down: Edge::ZoneContinues,
                left: Edge::Closed,
                right: Edge::ZoneContinues,
            }
        );
    }

    #[test]
    fn the_world_map_has_no_ring() {
        let game = game();
        let mut scene = scene(&game, 9, Point::default());
        scene.map = Some(da_engine::MapScene {
            icons: vec![None; da_engine::generator::CELLS],
            marker: None,
        });
        let ring = play_area_ring_frame(&game, &scene, &[], None, &SideZones::default()).unwrap();
        assert_eq!(at(&ring, 0, 0), None);
        assert!(at(&ring, MIDDLE, MIDDLE).is_some());
        assert_eq!(ring.zone, None);
        assert_eq!(ring.style, RingStyle::Empty);
    }
}
