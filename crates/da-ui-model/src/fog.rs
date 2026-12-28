//! The math of the fog ring of the play area, with no drawing: the late fade, the dissolve
//! masks, the fake corner tiles, the sepia color matrix, and the regions of the fog, the
//! walls, the black bars and the debug border lines for each ring style. `da-ui-rendering`
//! draws with these values on the CPU and on the GPU. Port of `web/ui/fog/math.js` (git history).
//!
//! All sizes are in device pixels of the play-area canvas ([`PlayCanvas`]). A `block` is one
//! game pixel (device px per game px); a `tile` is one game tile.
//!
//! The look comes from `docs/ui-rework/decisions/play-area-and-hud.md` (fog, late fade, pixel
//! dissolve, walls) and `layout-and-scaling.md` (fog ring of 0.5 to 1 tile, fade over the
//! outer 0.55 tile). The core makes the ring picture: [`da_frontend::Play::play_area_ring`].

pub use da_frontend::{
    BlockedTiles, Edge, OldZone, Picture, PlayAreaRing, PlayAreaTiles, RING_SIZE, RingEdges,
    RingPicture, RingRect, RingStep, RingStyle, RingZone,
};

use crate::layout::{GAME_TILE, Layout, VIEW_TILES, canvas_geometry, fog_rule};
use crate::{IntRect, Rgba};

/// The values of the fog look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogLook {
    /// The late fade has [`Self::strength_at_knee`] at this part of the fade length from the
    /// outer border.
    pub knee_of_fade: f64,
    pub strength_at_knee: f64,
    /// The fade length is at most this part of a tile, and never more than the ring width.
    pub fade_of_tile: f64,
    /// The irregular border: the fade starts up to this part of its length further in.
    pub jitter_of_fade: f64,
    /// The jitter changes smoothly over this many blocks along the border.
    pub jitter_period: f64,
    /// The color of the next tiles dissolves into the sepia fog over this part of a tile.
    pub color_of_tile: f64,
    pub seed: i32,
}

pub const FOG_LOOK: FogLook = FogLook {
    knee_of_fade: 0.3 / 0.55,
    strength_at_knee: 0.35,
    fade_of_tile: fog_rule::FADE,
    jitter_of_fade: 0.2,
    jitter_period: 6.0,
    color_of_tile: 0.3,
    seed: 0x5eed,
};

/// The colors and the sizes of the fog, the walls and the marks (boards `Main`, `Edges` and
/// `EdgeFade`). The sizes are CSS px for a tile of 64 CSS px; [`PlayCanvas::css_scale`] makes
/// them smaller for smaller tiles. Alpha values of the JS look are rounded to 8 bits.
pub mod look {
    use crate::Rgba;

    /// `rgba(214, 196, 156, 0.94)`.
    pub const PARCHMENT: Rgba = Rgba {
        r: 214,
        g: 196,
        b: 156,
        a: 240,
    };
    /// The CSS filter of the ring content under the parchment:
    /// `grayscale(1) sepia(0.85) contrast(0.8) brightness(1.08)`.
    pub const GRAYSCALE: f32 = 1.0;
    pub const SEPIA: f32 = 0.85;
    pub const CONTRAST: f32 = 0.8;
    pub const BRIGHTNESS: f32 = 1.08;
    /// The opacity of the sepia content over the parchment.
    pub const SEPIA_ALPHA: f32 = 0.62;
    /// `rgba(74, 53, 32, 0.85)`: the dashed border line of a next zone (debug toggle
    /// `zone-border-lines`).
    pub const BORDER_LINE: Rgba = Rgba {
        r: 74,
        g: 53,
        b: 32,
        a: 217,
    };
    pub const BORDER_LINE_WIDTH: f64 = 2.0;
    pub const BORDER_LINE_DASH: f64 = 6.0;
    pub const BORDER_LINE_GAP: f64 = 4.0;
    pub const WALL_LIGHT: Rgba = Rgba::rgb(0x3A, 0x2F, 0x22);
    pub const WALL_DARK: Rgba = Rgba::rgb(0x24, 0x1D, 0x16);
    pub const WALL_STRIPE: f64 = 6.0;
    pub const WALL_SHADOW: Rgba = Rgba::rgb(0x12, 0x0F, 0x0B);
    pub const WALL_SHADOW_WIDTH: f64 = 4.0;
    pub const NO_ENTRY: Rgba = Rgba::rgb(0xE8, 0x82, 0x6A);
    pub const NO_ENTRY_SIZE: f64 = 28.0;
    pub const NO_ENTRY_MIN_SIZE: f64 = 18.0;
    /// The no-entry mark is an SVG of this many units: a circle of radius 9 at (12, 12)
    /// and a slash from (5.6, 5.6) to (18.4, 18.4), with a stroke of 2.5 units.
    pub const NO_ENTRY_UNITS: f64 = 24.0;
    /// The opacity of the tile above or below in a fake corner tile.
    pub const CORNER_DOWN_ALPHA: f32 = 0.5;
}

/// The size of the ring picture side in game pixels: the view and one tile on each side.
pub const RING_PICTURE: i32 = 11 * GAME_TILE.cast_signed();
const SIDE_OF_VIEW: i32 = (VIEW_TILES * GAME_TILE).cast_signed();
const TILE: i32 = GAME_TILE.cast_signed();

/// The clear view in the canvas: a square at (`x`, `y`) with sides of `size` device px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewSquare {
    pub x: i32,
    pub y: i32,
    pub size: i32,
}

impl ViewSquare {
    fn right(self) -> i32 {
        self.x + self.size
    }

    fn bottom(self) -> i32 {
        self.y + self.size
    }
}

/// The canvas of the play area: the clear view and the fog ring, in whole device px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayCanvas {
    pub width: i32,
    pub height: i32,
    /// The view square has 9 game tiles on each side.
    pub view: ViewSquare,
    /// Device px per game px.
    pub block: i32,
    /// Device pixels for each point.
    pub dpr: f64,
    pub tone: FogTone,
}

/// The colors of the fog: the ground, and the matrix that tints the gray zone content over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogTone {
    pub parchment: Rgba,
    pub tint: ColorMatrix,
}

impl FogTone {
    /// Old paper with sepia ink.
    pub const PAPER: Self = Self {
        parchment: look::PARCHMENT,
        tint: sepia_matrix(look::SEPIA),
    };
}

impl PlayCanvas {
    /// The canvas with the view at (`view_x`, `view_y`) and `block` device px per game px.
    #[must_use]
    pub fn new(width: i32, height: i32, view_x: i32, view_y: i32, block: i32, dpr: f64) -> Self {
        Self {
            width,
            height,
            view: ViewSquare {
                x: view_x,
                y: view_y,
                size: SIDE_OF_VIEW * block,
            },
            block,
            dpr,
            tone: FogTone::PAPER,
        }
    }

    /// The canvas of the play area of `layout` ([`canvas_geometry`]); `None` when the layout
    /// has no play area.
    #[must_use]
    pub fn from_layout(layout: &Layout) -> Option<Self> {
        let (play, view, tile) = (layout.rects.play?, layout.rects.view?, layout.tile?);
        let dpr = layout.viewport.dpr;
        let geometry = canvas_geometry(play, view, dpr);
        let canvas = Self::new(
            geometry.device.width.cast_signed(),
            geometry.device.height.cast_signed(),
            geometry.view_in_canvas.0,
            geometry.view_in_canvas.1,
            tile.device_px_per_game_px.cast_signed(),
            dpr,
        );
        Some(Self {
            tone: layout.viewport.skin.fog_tone(),
            ..canvas
        })
    }

    /// One game tile in device px.
    #[must_use]
    pub fn tile(&self) -> i32 {
        TILE * self.block
    }

    /// The scale of the CSS sizes of [`look`]: 1 for a tile of 64 CSS px or more.
    #[must_use]
    pub fn css_scale(&self) -> f64 {
        (f64::from(self.tile()) / self.dpr / 64.0).min(1.0)
    }

    /// The canvas position of the top-left pixel of the ring picture.
    #[must_use]
    pub fn ring_origin(&self) -> (i32, i32) {
        (self.view.x - self.tile(), self.view.y - self.tile())
    }

    /// The canvas as a rectangle at (0, 0).
    #[must_use]
    pub fn rect(&self) -> IntRect {
        rect(0, 0, self.width, self.height)
    }

    /// The view as a rectangle.
    #[must_use]
    pub fn view_rect(&self) -> IntRect {
        rect(self.view.x, self.view.y, self.view.size, self.view.size)
    }
}

/// The strength of the late fade at `distance` from the outer border, for a fade `length`.
#[must_use]
pub fn late_fade(distance: f64, length: f64) -> f64 {
    if length.is_nan() || length <= 0.0 || distance >= length {
        return 1.0;
    }
    if distance <= 0.0 {
        return 0.0;
    }
    let t = distance / length;
    let (knee, at_knee) = (FOG_LOOK.knee_of_fade, FOG_LOOK.strength_at_knee);
    if t < knee {
        at_knee * t / knee
    } else {
        at_knee + (1.0 - at_knee) * (t - knee) / (1.0 - knee)
    }
}

/// A number in [0, 1) for integer coordinates; the same inputs give the same number. The
/// bits are those of the JS version (`Math.imul` on 32-bit integers).
#[must_use]
pub fn hash01(x: i32, y: i32, seed: i32) -> f64 {
    let mut h = x.cast_unsigned().wrapping_mul(0x27d4_eb2d)
        ^ y.cast_unsigned().wrapping_mul(0x1656_67b1)
        ^ seed.cast_unsigned().wrapping_mul(0x9e37_79b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    f64::from(h) / 4_294_967_296.0
}

/// A whole number of the f64 `value` as JS `value | 0` does for the values here.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the values are block numbers, far inside the i32 range"
)]
fn whole(value: f64) -> i32 {
    value as i32
}

/// Smooth noise in [0, 1) along one axis, with one random value each `period` steps.
fn smooth_noise(t: f64, period: f64, seed: i32) -> f64 {
    let step = (t / period).floor();
    let f = t / period - step;
    let s = f * f * (3.0 - 2.0 * f);
    let step = whole(step);
    hash01(step, 0, seed) * (1.0 - s) + hash01(step.wrapping_add(1), 0, seed) * s
}

/// A value for each side of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides<T> {
    pub left: T,
    pub top: T,
    pub right: T,
    pub bottom: T,
}

/// The ring width on each side of the view: the canvas cuts the ring.
#[must_use]
pub fn bands(canvas: &PlayCanvas) -> Sides<i32> {
    let view = canvas.view;
    Sides {
        left: view.x,
        top: view.y,
        right: canvas.width - view.right(),
        bottom: canvas.height - view.bottom(),
    }
}

/// The fade length on each side: 0.55 tile, or the whole ring when it is narrower.
#[must_use]
pub fn fade_lengths(ring_bands: Sides<i32>, tile: i32) -> Sides<f64> {
    let length = |band: i32| {
        (FOG_LOOK.fade_of_tile * f64::from(tile))
            .min(f64::from(band))
            .max(0.0)
    };
    Sides {
        left: length(ring_bands.left),
        top: length(ring_bands.top),
        right: length(ring_bands.right),
        bottom: length(ring_bands.bottom),
    }
}

/// The block grid that covers the canvas: one block for each game pixel, on the grid of the
/// view. Block (0, 0) has its top-left corner at canvas (`x`, `y`), which can be outside the
/// canvas when the canvas cuts the ring inside a block. The view starts at block
/// (`view_column`, `view_row`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockGrid {
    pub x: i32,
    pub y: i32,
    pub view_column: i32,
    pub view_row: i32,
    pub columns: i32,
    pub rows: i32,
}

impl BlockGrid {
    /// The view in blocks.
    #[must_use]
    pub fn view(&self) -> ViewSquare {
        ViewSquare {
            x: self.view_column,
            y: self.view_row,
            size: SIDE_OF_VIEW,
        }
    }

    /// The block position of the top-left pixel of the ring picture.
    #[must_use]
    pub fn ring_origin(&self) -> (i32, i32) {
        (self.view_column - TILE, self.view_row - TILE)
    }

    /// The number of blocks.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::try_from(self.columns * self.rows).unwrap_or(0)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The block grid of `canvas`.
#[must_use]
pub fn block_grid(canvas: &PlayCanvas) -> BlockGrid {
    let block = f64::from(canvas.block);
    let view_column = whole((f64::from(canvas.view.x) / block).ceil());
    let view_row = whole((f64::from(canvas.view.y) / block).ceil());
    let x = canvas.view.x - view_column * canvas.block;
    let y = canvas.view.y - view_row * canvas.block;
    BlockGrid {
        x,
        y,
        view_column,
        view_row,
        columns: whole((f64::from(canvas.width - x) / block).ceil()),
        rows: whole((f64::from(canvas.height - y) / block).ceil()),
    }
}

/// The two dissolve masks of the ring, one alpha byte (0 or 255) for each block of
/// [`BlockGrid`] (row by row):
/// - `fog`: the parchment fog. Full in the inner part of the ring, then the late fade on both
///   axes as random blocks that drop out toward the outer border, with an irregular border.
/// - `color`: the tiles in color next to the view; they dissolve into the sepia fog.
///
/// The fade uses the distance of the outer side of each block to the canvas border, so the
/// blocks on the border are always out. The view is 0 in both masks. The masks depend only on
/// the arguments, so they do not flicker.
#[derive(Clone, Debug, PartialEq)]
pub struct FogMasks {
    pub grid: BlockGrid,
    pub fog: Vec<u8>,
    pub color: Vec<u8>,
    pub tone: FogTone,
}

/// One axis of a block, for the fade.
struct Axis {
    start: f64,
    end: f64,
    low: f64,
    high: f64,
    size: f64,
    length_low: f64,
    length_high: f64,
    along: i32,
    seeds: [i32; 2],
}

/// The masks of `canvas` with the seed `seed` ([`FOG_LOOK`] has the default).
#[must_use]
pub fn fog_masks(canvas: &PlayCanvas, seed: i32) -> FogMasks {
    let grid = block_grid(canvas);
    let mut fog = vec![0; grid.len()];
    let mut color = vec![0; grid.len()];
    let lengths = fade_lengths(bands(canvas), canvas.tile());
    let color_length = FOG_LOOK.color_of_tile * f64::from(canvas.tile());
    let view = canvas.view;
    let (view_x, view_y) = (f64::from(view.x), f64::from(view.y));
    let (view_right, view_bottom) = (f64::from(view.right()), f64::from(view.bottom()));
    let (width, height) = (f64::from(canvas.width), f64::from(canvas.height));
    let jitter = |along: i32, length: f64, side_seed: i32| {
        FOG_LOOK.jitter_of_fade
            * length
            * smooth_noise(f64::from(along), FOG_LOOK.jitter_period, seed + side_seed)
    };
    let fade_on_axis = |axis: &Axis| {
        if axis.end <= axis.low {
            late_fade(
                axis.start - jitter(axis.along, axis.length_low, axis.seeds[0]),
                axis.length_low,
            )
        } else if axis.start >= axis.high {
            late_fade(
                axis.size - axis.end - jitter(axis.along, axis.length_high, axis.seeds[1]),
                axis.length_high,
            )
        } else {
            1.0
        }
    };
    let block = canvas.block;
    let mut index = 0;
    for row in 0..grid.rows {
        let by = row - grid.view_row;
        let top = f64::from(grid.y + row * block).max(0.0);
        let bottom = f64::from(grid.y + (row + 1) * block).min(height);
        let center_y = f64::midpoint(top, bottom);
        for column in 0..grid.columns {
            let at = index;
            index += 1;
            let bx = column - grid.view_column;
            let left = f64::from(grid.x + column * block).max(0.0);
            let right = f64::from(grid.x + (column + 1) * block).min(width);
            let center_x = f64::midpoint(left, right);
            let in_view = center_x >= view_x
                && center_x < view_right
                && center_y >= view_y
                && center_y < view_bottom;
            if in_view {
                continue;
            }
            let across = Axis {
                start: left,
                end: right,
                low: view_x,
                high: view_right,
                size: width,
                length_low: lengths.left,
                length_high: lengths.right,
                along: by,
                seeds: [1, 2],
            };
            let down = Axis {
                start: top,
                end: bottom,
                low: view_y,
                high: view_bottom,
                size: height,
                length_low: lengths.top,
                length_high: lengths.bottom,
                along: bx,
                seeds: [3, 4],
            };
            let strength = fade_on_axis(&across) * fade_on_axis(&down);
            if hash01(bx, by, seed) >= strength {
                continue;
            }
            fog[at] = u8::MAX;
            let out_x = (view_x - center_x).max(center_x - view_right).max(0.0);
            let out_y = (view_y - center_y).max(center_y - view_bottom).max(0.0);
            if hash01(bx, by, seed + 7) < 1.0 - out_x.hypot(out_y) / color_length {
                color[at] = u8::MAX;
            }
        }
    }
    FogMasks {
        grid,
        fog,
        color,
        tone: canvas.tone,
    }
}

/// A rectangle with a size of at least 0.
#[must_use]
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> IntRect {
    IntRect::new(x, y, w.max(0).cast_unsigned(), h.max(0).cast_unsigned())
}

/// The parts of `r` outside `view`: at most 4 rectangles that do not overlap.
#[must_use]
pub fn outside_view(r: IntRect, view: ViewSquare) -> Vec<IntRect> {
    let (width, height) = (r.width.cast_signed(), r.height.cast_signed());
    let (right, bottom) = (r.x + width, r.y + height);
    let middle_top = r.y.max(view.y);
    let middle_bottom = bottom.min(view.bottom());
    let below = r.y.max(view.bottom());
    let after = r.x.max(view.right());
    [
        rect(r.x, r.y, width, bottom.min(view.y) - r.y),
        rect(r.x, below, width, bottom - below),
        rect(
            r.x,
            middle_top,
            right.min(view.x) - r.x,
            middle_bottom - middle_top,
        ),
        rect(after, middle_top, right - after, middle_bottom - middle_top),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect()
}

/// A side of the ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingSide {
    Top,
    Bottom,
    Left,
    Right,
}

impl RingSide {
    /// The sides in the order of the JS version.
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    /// The side across the zone.
    #[must_use]
    pub fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Left and right are vertical sides.
    #[must_use]
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// Top and left are before the view.
    #[must_use]
    pub fn is_before(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }

    fn edge(self, edges: RingEdges) -> Edge {
        match self {
            Self::Top => edges.up,
            Self::Bottom => edges.down,
            Self::Left => edges.left,
            Self::Right => edges.right,
        }
    }

    fn blocked(self, blocked: BlockedTiles) -> u64 {
        match self {
            Self::Top => blocked.up,
            Self::Bottom => blocked.down,
            Self::Left => blocked.left,
            Self::Right => blocked.right,
        }
    }
}

/// A wall or a black bar: the canvas part after the zone border on `side`. `border` is the
/// canvas coordinate of the zone border on that side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SideRegion {
    pub side: RingSide,
    pub rect: IntRect,
    pub border: i32,
}

/// A dashed border line at the zone border on `side`, in the next zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorderLine {
    pub side: RingSide,
    pub border: i32,
}

/// Where the fog, the walls, the black bars and the border lines go. A next zone has fog, a
/// border line, and a wall part on each run of its [`BlockedTiles`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RingRegions {
    /// The rectangle that has fog; a wall or a black bar cuts it at the zone border.
    pub fog: IntRect,
    pub walls: Vec<SideRegion>,
    pub closed: Vec<SideRegion>,
    /// Drawn only with [`PlayAreaRing::border_lines`].
    pub lines: Vec<BorderLine>,
}

/// The regions of the ring of `zone` (in pixels of the ring picture) in a canvas of `width` ×
/// `height`. `ring` is the canvas position of the top-left pixel of the ring picture, and
/// `block` its scale. In the edge slide ([`RingZone::old`]) the border between the two
/// zones cuts the canvas in two halves: each zone has the regions of its own edges in its
/// half only, and none on its side toward the other zone.
#[must_use]
pub fn ring_regions(
    zone: &RingZone,
    ring: (i32, i32),
    block: i32,
    width: i32,
    height: i32,
) -> RingRegions {
    let to_canvas = |left: i32, top: i32, right: i32, bottom: i32| Sides {
        left: ring.0 + left * block,
        right: ring.0 + right * block,
        top: ring.1 + top * block,
        bottom: ring.1 + bottom * block,
    };
    let mut regions = RingRegions {
        fog: IntRect::new(0, 0, 0, 0),
        walls: Vec::new(),
        closed: Vec::new(),
        lines: Vec::new(),
    };
    let mut cut = Sides {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    let canvas = Canvas { width, height };
    let current = to_canvas(zone.left, zone.top, zone.right, zone.bottom);
    match zone.old {
        None => {
            let part = ZonePart {
                border: current,
                edges: zone.edges,
                blocked: zone.blocked,
                half: rect(0, 0, width, height),
                toward_other: None,
            };
            part.add_regions(&mut regions, &mut cut, canvas, block);
        }
        Some(old) => {
            let old_border = to_canvas(old.left, old.top, old.right, old.bottom);
            let toward_old = if old.bottom <= zone.top {
                RingSide::Top
            } else if old.top >= zone.bottom {
                RingSide::Bottom
            } else if old.right <= zone.left {
                RingSide::Left
            } else {
                RingSide::Right
            };
            let (current_half, old_half) = canvas.split(toward_old, &current);
            ZonePart {
                border: current,
                edges: zone.edges,
                blocked: zone.blocked,
                half: current_half,
                toward_other: Some(toward_old),
            }
            .add_regions(&mut regions, &mut cut, canvas, block);
            ZonePart {
                border: old_border,
                edges: old.edges,
                blocked: old.blocked,
                half: old_half,
                toward_other: Some(toward_old.opposite()),
            }
            .add_regions(&mut regions, &mut cut, canvas, block);
        }
    }
    regions.fog = rect(
        cut.left,
        cut.top,
        cut.right - cut.left,
        cut.bottom - cut.top,
    );
    regions
}

#[derive(Clone, Copy)]
struct Canvas {
    width: i32,
    height: i32,
}

impl Canvas {
    fn clamp_x(self, x: i32) -> i32 {
        x.clamp(0, self.width.max(0))
    }

    fn clamp_y(self, y: i32) -> i32 {
        y.clamp(0, self.height.max(0))
    }

    /// The two halves of the canvas at the border on side `side` of `border`: the half of
    /// the zone of `border`, then the half after that side.
    fn split(self, side: RingSide, border: &Sides<i32>) -> (IntRect, IntRect) {
        let (width, height) = (self.width, self.height);
        match side {
            RingSide::Top => {
                let y = self.clamp_y(border.top);
                (rect(0, y, width, height - y), rect(0, 0, width, y))
            }
            RingSide::Bottom => {
                let y = self.clamp_y(border.bottom);
                (rect(0, 0, width, y), rect(0, y, width, height - y))
            }
            RingSide::Left => {
                let x = self.clamp_x(border.left);
                (rect(x, 0, width - x, height), rect(0, 0, x, height))
            }
            RingSide::Right => {
                let x = self.clamp_x(border.right);
                (rect(0, 0, x, height), rect(x, 0, width - x, height))
            }
        }
    }
}

/// A zone of the ring for [`ring_regions`]: its borders on the canvas, its edges, and the
/// half of the canvas that it has (all of it, but in the edge slide).
struct ZonePart {
    border: Sides<i32>,
    edges: RingEdges,
    blocked: BlockedTiles,
    half: IntRect,
    /// In the edge slide: the side toward the other zone, which has no region.
    toward_other: Option<RingSide>,
}

impl ZonePart {
    fn add_regions(
        &self,
        regions: &mut RingRegions,
        cut: &mut Sides<i32>,
        canvas: Canvas,
        block: i32,
    ) {
        let border = self.border;
        let (width, height) = (canvas.width, canvas.height);
        for side in RingSide::ALL {
            if Some(side) == self.toward_other {
                continue;
            }
            // A side across the border between the two zones: its regions stop at that
            // border, so they do not cut the fog, which goes on in the other half.
            let across = self
                .toward_other
                .is_some_and(|other| other.is_vertical() != side.is_vertical());
            let (at, outside) = match side {
                RingSide::Left => (border.left, rect(0, 0, canvas.clamp_x(border.left), height)),
                RingSide::Right => {
                    let x = canvas.clamp_x(border.right);
                    (border.right, rect(x, 0, width - x, height))
                }
                RingSide::Top => (border.top, rect(0, 0, width, canvas.clamp_y(border.top))),
                RingSide::Bottom => {
                    let y = canvas.clamp_y(border.bottom);
                    (border.bottom, rect(0, y, width, height - y))
                }
            };
            let in_half = |part: IntRect| part.intersection(&self.half).filter(|p| !p.is_empty());
            match side.edge(self.edges) {
                edge @ (Edge::Wall | Edge::Closed) => {
                    if !across {
                        let clamped = if side.is_vertical() {
                            canvas.clamp_x(at)
                        } else {
                            canvas.clamp_y(at)
                        };
                        match side {
                            RingSide::Left => cut.left = clamped,
                            RingSide::Right => cut.right = clamped,
                            RingSide::Top => cut.top = clamped,
                            RingSide::Bottom => cut.bottom = clamped,
                        }
                    }
                    let Some(rect) = in_half(outside) else {
                        continue;
                    };
                    let region = SideRegion {
                        side,
                        rect,
                        border: at,
                    };
                    if edge == Edge::Wall {
                        regions.walls.push(region);
                    } else {
                        regions.closed.push(region);
                    }
                }
                Edge::NextZone => {
                    if !across {
                        regions.lines.push(BorderLine { side, border: at });
                    }
                    let start = if side.is_vertical() {
                        border.top
                    } else {
                        border.left
                    };
                    for (first, count) in tile_runs(side.blocked(self.blocked)) {
                        let along = (start + first * TILE * block, count * TILE * block);
                        let part = if side.is_vertical() {
                            rect(outside.x, along.0, outside.width.cast_signed(), along.1)
                        } else {
                            rect(along.0, outside.y, along.1, outside.height.cast_signed())
                        };
                        if let Some(rect) = in_half(part) {
                            regions.walls.push(SideRegion {
                                side,
                                rect,
                                border: at,
                            });
                        }
                    }
                }
                Edge::ZoneContinues => {}
            }
        }
    }
}

/// The runs of set bits in `bits`: the first bit and the count of each run.
fn tile_runs(mut bits: u64) -> Vec<(i32, i32)> {
    let mut runs = Vec::new();
    while bits != 0 {
        let first = bits.trailing_zeros();
        let count = (bits >> first).trailing_ones();
        runs.push((first.cast_signed(), count.cast_signed()));
        bits &= !(u64::MAX >> (64 - count) << first);
    }
    runs
}

/// What the renderer draws in the ring for a ring style of the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingPlan {
    /// The fog over the ring, then the black bars of the closed sides (rooms) and the walls.
    Fog(RingZone),
    /// The ring picture as it is, with no fog: the opaque black ring of a door zone change
    /// (answer 28) and the black bars of zone kinds 9, 13 and 14 (answer 29).
    Opaque,
    /// Nothing in the ring: the world map and the start-up image.
    Empty,
}

/// The walls of a ring of `style` and `zone` on `canvas`, in canvas px: empty when the
/// ring has no wall.
#[must_use]
pub fn ring_walls(
    canvas: &PlayCanvas,
    style: RingStyle,
    zone: Option<RingZone>,
) -> Vec<SideRegion> {
    match ring_plan(style, zone) {
        RingPlan::Fog(zone) => {
            ring_regions(
                &zone,
                canvas.ring_origin(),
                canvas.block,
                canvas.width,
                canvas.height,
            )
            .walls
        }
        RingPlan::Opaque | RingPlan::Empty => Vec::new(),
    }
}

/// The plan for `style` and `zone` of [`PlayAreaRing`]. A fog style with no zone draws the
/// picture as it is, as the JS version did.
#[must_use]
pub fn ring_plan(style: RingStyle, zone: Option<RingZone>) -> RingPlan {
    match (style, zone) {
        (RingStyle::Fog, Some(zone)) => RingPlan::Fog(zone),
        (RingStyle::Empty, _) => RingPlan::Empty,
        _ => RingPlan::Opaque,
    }
}

/// The ring picture, straight RGBA of [`RING_PICTURE`] × [`RING_PICTURE`], with a fake tile
/// in each corner where the ring knows nothing (the transparent pixels): the tile across the
/// corner mirrored, under the tile above or below it mirrored at
/// [`look::CORNER_DOWN_ALPHA`]. The result is in straight RGBA floats from 0 to 1.
#[must_use]
pub fn fill_corners(rgba: &[u8]) -> Vec<[f32; 4]> {
    let side = usize::try_from(RING_PICTURE).unwrap_or(0);
    let tile = usize::try_from(TILE).unwrap_or(0);
    let pixel = |x: usize, y: usize| -> [f32; 4] {
        let at = (y * side + x) * 4;
        rgba.get(at..at + 4).map_or([0.0; 4], |p| {
            [p[0], p[1], p[2], p[3]].map(|c| f32::from(c) / 255.0)
        })
    };
    let mut filled: Vec<[f32; 4]> = (0..side * side)
        .map(|i| pixel(i % side, i / side))
        .collect();
    let far = side - tile;
    for (x, y) in [(0, 0), (far, 0), (0, far), (far, far)] {
        let across_x = if x == 0 { tile } else { far - tile };
        let down_y = if y == 0 { tile } else { far - tile };
        for v in 0..tile {
            for u in 0..tile {
                let across = pixel(across_x + tile - 1 - u, y + v);
                let mut down = pixel(x + u, down_y + tile - 1 - v);
                down[3] *= look::CORNER_DOWN_ALPHA;
                let corner = over(down, across);
                let at = (y + v) * side + x + u;
                filled[at] = over(filled[at], corner);
            }
        }
    }
    filled
}

/// `source` over `dest`, in straight RGBA floats.
#[must_use]
pub fn over(source: [f32; 4], dest: [f32; 4]) -> [f32; 4] {
    let alpha = source[3] + dest[3] * (1.0 - source[3]);
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let channel =
        |i: usize| (source[i] * source[3] + dest[i] * dest[3] * (1.0 - source[3])) / alpha;
    [channel(0), channel(1), channel(2), alpha]
}

/// A 3 × 3 color matrix for RGB in [0, 1] (rows give R, G, B).
pub type ColorMatrix = [[f32; 3]; 3];

/// The matrix of CSS `sepia(amount)` (Filter Effects Module Level 1).
#[must_use]
pub const fn sepia_matrix(amount: f32) -> ColorMatrix {
    let k = 1.0 - amount.clamp(0.0, 1.0);
    [
        [0.393 + 0.607 * k, 0.769 - 0.769 * k, 0.189 - 0.189 * k],
        [0.349 - 0.349 * k, 0.686 + 0.314 * k, 0.168 - 0.168 * k],
        [0.272 - 0.272 * k, 0.534 - 0.534 * k, 0.131 + 0.869 * k],
    ]
}

/// The matrix of CSS `grayscale(amount)` (Filter Effects Module Level 1).
#[must_use]
pub fn grayscale_matrix(amount: f32) -> ColorMatrix {
    let k = 1.0 - amount.clamp(0.0, 1.0);
    [
        [
            0.2126 + 0.7874 * k,
            0.7152 - 0.7152 * k,
            0.0722 - 0.0722 * k,
        ],
        [
            0.2126 - 0.2126 * k,
            0.7152 + 0.2848 * k,
            0.0722 - 0.0722 * k,
        ],
        [
            0.2126 - 0.2126 * k,
            0.7152 - 0.7152 * k,
            0.0722 + 0.9278 * k,
        ],
    ]
}

/// `matrix` times `rgb`, clamped to [0, 1].
#[must_use]
pub fn apply_matrix(matrix: &ColorMatrix, rgb: [f32; 3]) -> [f32; 3] {
    matrix.map(|row| (row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2]).clamp(0.0, 1.0))
}

/// The CSS filter of the fog content ([`look::GRAYSCALE`] to [`look::BRIGHTNESS`]) on one
/// color, in sRGB values from 0 to 1. Each function clamps its result, as each filter
/// primitive does.
#[must_use]
pub fn fog_filter(rgb: [f32; 3], tint: &ColorMatrix) -> [f32; 3] {
    let gray = apply_matrix(&grayscale_matrix(look::GRAYSCALE), rgb);
    let tinted = apply_matrix(tint, gray);
    let contrast =
        tinted.map(|c| (look::CONTRAST * c + 0.5 - 0.5 * look::CONTRAST).clamp(0.0, 1.0));
    contrast.map(|c| (look::BRIGHTNESS * c).clamp(0.0, 1.0))
}

/// `css_px` of [`look`] in whole blocks, at least 1.
#[must_use]
pub fn css_px_in_blocks(canvas: &PlayCanvas, css_px: f64) -> i32 {
    whole((css_px * canvas.css_scale() * canvas.dpr / f64::from(canvas.block)).round()).max(1)
}

/// The dashes of the border lines in the block grid: rectangles in blocks. A dash is
/// [`look::BORDER_LINE_DASH`] long, with a gap of [`look::BORDER_LINE_GAP`], and
/// [`look::BORDER_LINE_WIDTH`] wide, in the next zone next to the zone border. `lines` are
/// in blocks too (from [`ring_regions`] with a block of 1).
#[must_use]
pub fn border_dashes(canvas: &PlayCanvas, grid: &BlockGrid, lines: &[BorderLine]) -> Vec<IntRect> {
    let width = css_px_in_blocks(canvas, look::BORDER_LINE_WIDTH);
    let dash = css_px_in_blocks(canvas, look::BORDER_LINE_DASH);
    let step = dash + css_px_in_blocks(canvas, look::BORDER_LINE_GAP);
    let mut dashes = Vec::new();
    for line in lines {
        let across = if line.side.is_before() {
            line.border - width
        } else {
            line.border
        };
        let length = if line.side.is_vertical() {
            grid.rows
        } else {
            grid.columns
        };
        let mut along = 0;
        while along < length {
            dashes.push(if line.side.is_vertical() {
                rect(across, along, width, dash)
            } else {
                rect(along, across, dash, width)
            });
            along += step;
        }
    }
    dashes
}

/// The sizes of the walls on a canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallMetrics {
    /// The width of a stripe across, in device px; the stripes repeat each 2 × `stripe`.
    pub stripe: f64,
    /// The width of the shadow next to the zone border, in device px.
    pub shadow: i32,
    /// The largest side of the no-entry mark, in device px.
    pub mark_side: f64,
}

#[must_use]
pub fn wall_metrics(canvas: &PlayCanvas) -> WallMetrics {
    let (scale, dpr) = (canvas.css_scale(), canvas.dpr);
    WallMetrics {
        stripe: (look::WALL_STRIPE * scale * dpr).max(1.0),
        shadow: whole((look::WALL_SHADOW_WIDTH * scale * dpr).round()).max(1),
        mark_side: (look::NO_ENTRY_MIN_SIZE * dpr)
            .max(look::NO_ENTRY_SIZE * f64::from(canvas.tile()) / 64.0),
    }
}

/// The light stripes of the wall at 45° over a canvas of `width` × `height`, as
/// `repeating-linear-gradient(45deg, light 0 6px, dark 6px 12px)`: from the top left to the
/// bottom right, `stripe` wide across, one each 2 × `stripe`. Each stripe is a polygon of 4
/// points over the dark fill.
#[must_use]
pub fn wall_stripes(width: i32, height: i32, stripe: f64) -> Vec<[(f64, f64); 4]> {
    let (width, height) = (f64::from(width), f64::from(height));
    let step = 2.0 * stripe * std::f64::consts::SQRT_2;
    let along = stripe * std::f64::consts::SQRT_2;
    let mut stripes = Vec::new();
    let mut start = -height;
    while start < width + height {
        stripes.push([
            (start, 0.0),
            (start + along, 0.0),
            (start + along + height, height),
            (start + height, height),
        ]);
        start += step;
    }
    stripes
}

/// The shadow of a wall: a strip of `shadow` px in the wall, next to the zone border.
#[must_use]
pub fn wall_shadow(wall: &SideRegion, shadow: i32) -> IntRect {
    let r = wall.rect;
    let (w, h) = (r.width.cast_signed(), r.height.cast_signed());
    match wall.side {
        RingSide::Top => rect(r.x, wall.border - shadow, w, shadow),
        RingSide::Bottom => rect(r.x, wall.border, w, shadow),
        RingSide::Left => rect(wall.border - shadow, r.y, shadow, h),
        RingSide::Right => rect(wall.border, r.y, shadow, h),
    }
}

/// The no-entry mark of a wall: its center and its side in device px, in the middle of the
/// wall band and of the part of the wall along the view side. `None` when the band or that
/// part is too small for a mark (less than 4 px).
#[must_use]
pub fn no_entry_mark(
    wall: &SideRegion,
    view: ViewSquare,
    metrics: &WallMetrics,
) -> Option<(f64, f64, f64)> {
    let thickness = f64::from(if wall.side.is_vertical() {
        wall.rect.width
    } else {
        wall.rect.height
    });
    let mark = metrics.mark_side.min(thickness * 0.8);
    if mark < 4.0 {
        return None;
    }
    let (start, length, view_start) = if wall.side.is_vertical() {
        (wall.rect.y, wall.rect.height.cast_signed(), view.y)
    } else {
        (wall.rect.x, wall.rect.width.cast_signed(), view.x)
    };
    let shown = (
        start.max(view_start),
        (start + length).min(view_start + view.size),
    );
    if shown.1 - shown.0 < 4 {
        return None;
    }
    let middle = f64::from(shown.0 + shown.1) / 2.0;
    let mark = mark.min(f64::from(shown.1 - shown.0) * 0.8);
    let border = f64::from(wall.border);
    let across = if wall.side.is_before() {
        border - thickness / 2.0
    } else {
        border + thickness / 2.0
    };
    Some(if wall.side.is_vertical() {
        (across, middle, mark)
    } else {
        (middle, across, mark)
    })
}

/// The color of a [`Rgba`] in straight floats from 0 to 1.
#[must_use]
pub fn to_floats(color: Rgba) -> [f32; 4] {
    [color.r, color.g, color.b, color.a].map(|c| f32::from(c) / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Insets, Viewport, compute_layout};

    fn near(actual: f64, expected: f64, message: &str) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "{message}: {actual} is not {expected}"
        );
    }

    #[test]
    fn late_fade_is_0_at_the_border_35_percent_at_the_knee_and_full_at_the_end() {
        near(late_fade(0.0, 55.0), 0.0, "border");
        near(late_fade(30.0, 55.0), 0.35, "knee");
        near(late_fade(55.0, 55.0), 1.0, "end");
        near(late_fade(80.0, 55.0), 1.0, "inner part");
        assert!(late_fade(10.0, 55.0) < late_fade(20.0, 55.0));
        assert!(late_fade(40.0, 55.0) < late_fade(50.0, 55.0));
    }

    #[test]
    fn hash01_is_in_0_to_1_and_gives_the_same_number_for_the_same_inputs() {
        for i in 0..1000 {
            let value = hash01(i, -i * 3, 7);
            assert!((0.0..1.0).contains(&value));
            assert!((value - hash01(i, -i * 3, 7)).abs() < f64::EPSILON);
        }
    }

    /// The crop of the ring by the layout: the canvas covers the fog width of the layout, and
    /// the fade covers 0.55 tile, or the whole ring when it is narrower.
    fn check_crop(viewport: Viewport, block: i32, ring: f64, fade: f64) {
        let layout = compute_layout(viewport);
        assert_eq!(
            layout
                .tile
                .expect("a tile")
                .device_px_per_game_px
                .cast_signed(),
            block
        );
        let canvas = PlayCanvas::from_layout(&layout).expect("a play area");
        let ring_bands = bands(&canvas);
        for (name, band) in [
            ("left", ring_bands.left),
            ("top", ring_bands.top),
            ("right", ring_bands.right),
            ("bottom", ring_bands.bottom),
        ] {
            let band = f64::from(band);
            assert!(
                (band - ring).abs() <= 1.0,
                "{name} ring {band} is not {ring}"
            );
            assert!(
                band >= f64::from(canvas.tile()) / 2.0 - 1.0,
                "{name}: less than half a tile"
            );
        }
        let lengths = fade_lengths(ring_bands, canvas.tile());
        for (name, length) in [
            ("left", lengths.left),
            ("top", lengths.top),
            ("right", lengths.right),
            ("bottom", lengths.bottom),
        ] {
            assert!(
                (length - fade).abs() <= 1.0,
                "{name} fade {length} is not {fade}"
            );
        }
    }

    #[test]
    fn crop_of_the_ring_at_1440_by_900_dpr_1() {
        check_crop(Viewport::new(1440.0, 900.0, 1.0), 2, 64.0, 0.55 * 64.0);
    }

    #[test]
    fn crop_of_the_ring_at_1366_by_638_dpr_1() {
        check_crop(Viewport::new(1366.0, 638.0, 1.0), 2, 32.0, 32.0);
    }

    #[test]
    fn crop_of_the_ring_at_390_by_844_dpr_3() {
        let mut viewport = Viewport::new(390.0, 844.0, 3.0).with_safe_area(Insets {
            top: 47.0,
            bottom: 34.0,
            ..Insets::default()
        });
        viewport.touch = true;
        check_crop(viewport, 3, 96.0, 0.55 * 96.0);
    }

    fn square_canvas(ring: i32, block: i32) -> PlayCanvas {
        let size = SIDE_OF_VIEW * block + 2 * ring;
        PlayCanvas::new(size, size, ring, ring, block, 1.0)
    }

    #[test]
    fn block_grid_has_one_block_for_each_game_pixel_on_the_grid_of_the_view() {
        assert_eq!(
            block_grid(&square_canvas(64, 2)),
            BlockGrid {
                x: 0,
                y: 0,
                view_column: 32,
                view_row: 32,
                columns: 352,
                rows: 352
            }
        );
        // A ring of 50 device px at 3 device px per game px: the canvas cuts the first block.
        assert_eq!(
            block_grid(&square_canvas(50, 3)),
            BlockGrid {
                x: -1,
                y: -1,
                view_column: 17,
                view_row: 17,
                columns: 322,
                rows: 322
            }
        );
    }

    fn sample_masks(ring: i32) -> FogMasks {
        fog_masks(&square_canvas(ring, 2), FOG_LOOK.seed)
    }

    #[test]
    fn fog_masks_have_nothing_in_the_view_nothing_at_the_outer_border_and_full_fog_next_to_the_view()
     {
        let FogMasks {
            grid, fog, color, ..
        } = sample_masks(64);
        let at = |mask: &[u8], column: i32, row: i32| {
            mask[usize::try_from(row * grid.columns + column).unwrap()]
        };
        let last = grid.columns - 1;
        let view = grid.view_column..grid.view_column + SIDE_OF_VIEW;
        for i in view.clone() {
            assert_eq!(at(&fog, i, grid.view_row + 5), 0);
            assert_eq!(at(&color, i, grid.view_row + 5), 0);
            assert_eq!(at(&fog, i, 0), 0, "outer border, top");
            assert_eq!(at(&fog, 0, i), 0, "outer border, left");
            assert_eq!(at(&fog, last, i), 0, "outer border, right");
            assert_eq!(at(&fog, i, last), 0, "outer border, bottom");
            assert_eq!(at(&fog, i, grid.view_row - 1), 255, "next to the view, top");
            assert_eq!(
                at(&fog, grid.view_column - 1, i),
                255,
                "next to the view, left"
            );
        }
        let colored = view
            .filter(|&i| at(&color, i, grid.view_row - 1) != 0)
            .count();
        assert!(
            colored * 100 > 85 * 288,
            "color next to the view: {colored} of 288"
        );
    }

    #[test]
    fn fog_masks_drop_more_blocks_toward_the_outer_border_and_do_not_change() {
        let masks = sample_masks(64);
        let grid = masks.grid;
        let kept = |row: i32| {
            (grid.view_column..grid.view_column + SIDE_OF_VIEW)
                .filter(|column| {
                    masks.fog[usize::try_from(row * grid.columns + column).unwrap()] == 255
                })
                .count()
        };
        assert!(
            kept(2) < kept(7) && kept(7) < kept(15),
            "{} {} {}",
            kept(2),
            kept(7),
            kept(15)
        );
        assert_eq!(sample_masks(64), masks);
        for (color, fog) in masks.color.iter().zip(&masks.fog) {
            if *color != 0 {
                assert_eq!(*fog, 255, "color only where fog is");
            }
        }
    }

    #[test]
    fn fog_masks_of_a_ring_of_half_a_tile_are_all_fade() {
        let FogMasks { grid, fog, .. } = sample_masks(32);
        let row = usize::try_from((grid.view_row - 1) * grid.columns).unwrap();
        let start = row + usize::try_from(grid.view_column).unwrap();
        let full: usize = fog[start..start + 288]
            .iter()
            .map(|&a| usize::from(a == 255))
            .sum();
        assert!(
            full * 10 > 6 * 288,
            "the row next to the view is mostly fog"
        );
        let columns = usize::try_from(grid.columns).unwrap();
        assert!(fog[..columns].iter().all(|&a| a == 0));
    }

    #[test]
    fn outside_view_gives_the_parts_of_a_rectangle_around_the_view() {
        let view = ViewSquare {
            x: 10,
            y: 10,
            size: 20,
        };
        let parts = outside_view(IntRect::new(0, 0, 40, 40), view);
        assert_eq!(
            parts.iter().map(|r| r.width * r.height).sum::<u32>(),
            40 * 40 - 20 * 20
        );
        assert_eq!(
            outside_view(IntRect::new(0, 0, 40, 8), view),
            [IntRect::new(0, 0, 40, 8)]
        );
        assert_eq!(outside_view(IntRect::new(12, 12, 5, 5), view), []);
    }

    /// In the edge slide down from a zone with a wall on the right into a zone with a next
    /// zone on the right: each zone has its walls in its half of the canvas only, the
    /// walls across the border between the zones do not cut the fog, and the side of the
    /// new zone toward the old zone has no wall (its blocked tiles are in the old zone).
    #[test]
    fn in_the_edge_slide_each_zone_has_its_regions_in_its_half() {
        let zone = RingZone {
            left: 32,
            top: 176,
            right: 320,
            bottom: 464,
            edges: RingEdges {
                up: Edge::NextZone,
                down: Edge::ZoneContinues,
                left: Edge::Wall,
                right: Edge::NextZone,
            },
            blocked: BlockedTiles {
                up: 0b1,
                ..BlockedTiles::default()
            },
            old: Some(OldZone {
                left: 32,
                top: -112,
                right: 320,
                bottom: 176,
                edges: RingEdges {
                    up: Edge::Wall,
                    down: Edge::ZoneContinues,
                    left: Edge::Wall,
                    right: Edge::Wall,
                },
                blocked: BlockedTiles::default(),
            }),
        };
        // One canvas px for each ring px.
        let regions = ring_regions(&zone, (0, 0), 1, 352, 352);
        assert_eq!(regions.fog, rect(0, 0, 352, 352));
        let walls: Vec<(RingSide, IntRect)> = regions
            .walls
            .iter()
            .map(|wall| (wall.side, wall.rect))
            .collect();
        assert_eq!(
            walls,
            [
                (RingSide::Left, rect(0, 176, 32, 176)),
                (RingSide::Left, rect(0, 0, 32, 176)),
                (RingSide::Right, rect(320, 0, 32, 176)),
            ]
        );
        assert_eq!(regions.lines, [], "no border line crosses the other zone");
    }

    #[test]
    fn ring_regions_cut_the_fog_at_walls_and_black_bars_and_give_next_zones_a_line() {
        // The view at 64, 64 of the canvas, 2 device px per game px: the ring picture at 0, 0.
        let zone = RingZone {
            left: 20,
            top: 32,
            right: 400,
            bottom: 320,
            edges: RingEdges {
                up: Edge::Wall,
                down: Edge::Closed,
                left: Edge::NextZone,
                right: Edge::ZoneContinues,
            },
            blocked: BlockedTiles::default(),
            old: None,
        };
        let regions = ring_regions(&zone, (0, 0), 2, 704, 704);
        assert_eq!(regions.fog, IntRect::new(0, 64, 704, 640 - 64));
        assert_eq!(
            regions.walls,
            [SideRegion {
                side: RingSide::Top,
                rect: IntRect::new(0, 0, 704, 64),
                border: 64
            }]
        );
        assert_eq!(
            regions.closed,
            [SideRegion {
                side: RingSide::Bottom,
                rect: IntRect::new(0, 640, 704, 64),
                border: 640
            }]
        );
        assert_eq!(
            regions.lines,
            [BorderLine {
                side: RingSide::Left,
                border: 40
            }]
        );
    }

    #[test]
    fn blocked_tiles_of_a_next_zone_side_are_wall_parts_with_a_mark_each() {
        let zone = RingZone {
            left: 20,
            top: 32,
            right: 400,
            bottom: 320,
            edges: RingEdges {
                up: Edge::NextZone,
                down: Edge::Wall,
                left: Edge::Wall,
                right: Edge::Wall,
            },
            blocked: BlockedTiles {
                up: 0b1101,
                ..BlockedTiles::default()
            },
            old: None,
        };
        let regions = ring_regions(&zone, (0, 0), 2, 704, 704);
        let parts: Vec<_> = regions
            .walls
            .iter()
            .filter(|wall| wall.side == RingSide::Top)
            .map(|wall| wall.rect)
            .collect();
        assert_eq!(
            parts,
            [IntRect::new(40, 0, 64, 64), IntRect::new(168, 0, 128, 64)]
        );
        assert_eq!(regions.fog.y, 0, "a partial wall does not cut the fog");
        assert_eq!(tile_runs(u64::MAX), [(0, 64)]);
    }

    // The tests below are new: they cover the parts of `renderer.js` that moved here.

    #[test]
    fn the_ring_plan_follows_the_style_of_the_core() {
        let zone = RingZone {
            left: 0,
            top: 0,
            right: 1,
            bottom: 1,
            edges: RingEdges {
                up: Edge::Closed,
                down: Edge::Closed,
                left: Edge::Closed,
                right: Edge::Closed,
            },
            blocked: BlockedTiles::default(),
            old: None,
        };
        assert_eq!(ring_plan(RingStyle::Fog, Some(zone)), RingPlan::Fog(zone));
        assert_eq!(ring_plan(RingStyle::Fog, None), RingPlan::Opaque);
        assert_eq!(ring_plan(RingStyle::ZoneChange, None), RingPlan::Opaque);
        assert_eq!(ring_plan(RingStyle::BlackBars, None), RingPlan::Opaque);
        assert_eq!(ring_plan(RingStyle::Empty, None), RingPlan::Empty);
    }

    #[test]
    fn fake_corner_tiles_fill_only_the_unknown_pixels_of_the_corners() {
        let side = usize::try_from(RING_PICTURE).unwrap();
        let mut rgba = vec![0_u8; side * side * 4];
        for y in 0..side {
            for x in 0..side {
                let corner = (x < 32 || x >= side - 32) && (y < 32 || y >= side - 32);
                if !corner {
                    let at = (y * side + x) * 4;
                    // Red grows to the right, green grows down.
                    rgba[at..at + 4].copy_from_slice(&[
                        u8::try_from(x % 256).unwrap(),
                        u8::try_from(y % 256).unwrap(),
                        0,
                        255,
                    ]);
                }
            }
        }
        // One known corner pixel stays as it is.
        rgba[..4].copy_from_slice(&[1, 2, 3, 255]);
        let filled = fill_corners(&rgba);
        assert_eq!(filled[0], [1.0 / 255.0, 2.0 / 255.0, 3.0 / 255.0, 1.0]);
        // Pixel (1, 0): the tile across (x 32..64, mirrored) gives red 62; over it, the tile
        // below (y 32..64, mirrored) at half alpha gives red 1 and green 63.
        let pixel = filled[1].map(|c| (c * 255.0).round());
        let expected = [f32::midpoint(62.0, 1.0), 63.0 / 2.0, 0.0];
        for (channel, value) in expected.iter().enumerate() {
            assert!(
                (pixel[channel] - value).abs() <= 0.5,
                "channel {channel}: {pixel:?}"
            );
        }
        assert!((pixel[3] - 255.0).abs() < 0.5);
        for (index, value) in filled.iter().enumerate() {
            let (x, y) = (index % side, index / side);
            let corner = (x < 32 || x >= side - 32) && (y < 32 || y >= side - 32);
            if !corner {
                let at = index * 4;
                assert_eq!(
                    value.map(|c| (c * 255.0).round()),
                    [0, 1, 2, 3].map(|i| f32::from(rgba[at + i]))
                );
            }
        }
    }

    #[test]
    fn the_sepia_matrix_of_amount_1_is_the_css_matrix_and_amount_0_changes_nothing() {
        let white = apply_matrix(&sepia_matrix(1.0), [1.0, 1.0, 1.0]);
        assert_eq!(white, [1.0, 1.0, (0.272_f32 + 0.534 + 0.131).min(1.0)]);
        let color = [0.2, 0.5, 0.7];
        let same = apply_matrix(&sepia_matrix(0.0), color);
        for (a, b) in same.iter().zip(color) {
            assert!((a - b).abs() < 1e-6);
        }
        let gray = fog_filter([0.0, 1.0, 0.0], &FogTone::PAPER.tint);
        assert!(
            gray[0] > gray[1] && gray[1] > gray[2],
            "a warm brown: {gray:?}"
        );
    }

    #[test]
    fn border_dashes_go_in_the_next_zone_next_to_the_border() {
        let canvas = square_canvas(64, 2);
        let grid = block_grid(&canvas);
        let dashes = border_dashes(
            &canvas,
            &grid,
            &[BorderLine {
                side: RingSide::Left,
                border: 20,
            }],
        );
        // 2, 6 and 4 CSS px at 2 device px per game px and DPR 1: 1, 3 and 2 blocks.
        assert_eq!(dashes[0], IntRect::new(19, 0, 1, 3));
        assert_eq!(dashes[1], IntRect::new(19, 5, 1, 3));
        assert_eq!(
            dashes.len(),
            usize::try_from(352_i32.div_euclid(5) + 1).unwrap()
        );
    }

    #[test]
    fn walls_have_a_shadow_at_the_border_and_a_mark_in_the_middle_of_the_band() {
        let canvas = square_canvas(64, 2);
        let metrics = wall_metrics(&canvas);
        assert!((metrics.stripe - 6.0).abs() < 1e-9);
        assert_eq!(metrics.shadow, 4);
        let wall = SideRegion {
            side: RingSide::Top,
            rect: IntRect::new(0, 0, 704, 64),
            border: 64,
        };
        assert_eq!(
            wall_shadow(&wall, metrics.shadow),
            IntRect::new(0, 60, 704, 4)
        );
        let (x, y, side) = no_entry_mark(&wall, canvas.view, &metrics).expect("a mark");
        near(x, 352.0, "x");
        near(y, 32.0, "y");
        near(side, 28.0, "side");
        let thin = SideRegion {
            rect: IntRect::new(0, 0, 704, 4),
            border: 4,
            ..wall
        };
        assert_eq!(no_entry_mark(&thin, canvas.view, &metrics), None);
    }
}

/// The walls of the ring of the play area in a HUD frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameWalls {
    pub walls: Vec<SideRegion>,
}

/// The stripes of the walls as a line pattern that a back end draws (on a GPU, with no
/// picture of the CPU): `repeating-linear-gradient(45deg, light 0 6px, dark 6px 12px)`,
/// as [`wall_stripes`], `stripe` device px wide.
#[must_use]
pub fn wall_pattern(stripe: f64) -> crate::LinePattern {
    #[expect(clippy::cast_possible_truncation, reason = "a stripe is a few px")]
    let stripe = stripe as f32;
    crate::LinePattern {
        angle_deg: 45.0,
        period_px: 2.0 * stripe,
        line_px: stripe,
        color: look::WALL_LIGHT,
        background: Some(look::WALL_DARK),
    }
}

/// The draw items of `walls` on `canvas`, with the top left canvas pixel at `origin`
/// (device px): outside the view, the stripes ([`wall_pattern`]), the shadow next to the
/// zone border and the no-entry mark. The back end draws them over the play-area picture, so
/// no picture of the walls is made on the CPU.
#[must_use]
pub fn wall_items(
    canvas: &PlayCanvas,
    origin: (i32, i32),
    walls: &[SideRegion],
) -> Vec<crate::DrawItem> {
    use crate::{DrawItem, LineCap, Paint, PathCmd, PointF, RectF, Shape, Stroke};

    let metrics = wall_metrics(canvas);
    let stripes = Paint::Lines(wall_pattern(metrics.stripe));
    let moved = |r: IntRect| IntRect::new(r.x + origin.0, r.y + origin.1, r.width, r.height);
    let mut items = Vec::new();
    for wall in walls {
        let parts = outside_view(wall.rect, canvas.view);
        let shadow = wall_shadow(wall, metrics.shadow);
        for part in &parts {
            items.push(DrawItem::Fill {
                shape: Shape::Rect(RectF::from(moved(*part))),
                paint: stripes.clone(),
            });
            // The shadow color is opaque: over the stripes it is the shadow only.
            if let Some(strip) = shadow.intersection(part) {
                items.push(DrawItem::FillRect {
                    rect: moved(strip),
                    color: look::WALL_SHADOW,
                });
            }
        }
        let Some((x, y, side)) = no_entry_mark(wall, canvas.view, &metrics) else {
            continue;
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "canvas coordinates are far inside the f32 range"
        )]
        let (unit, left, top) = (
            (side / look::NO_ENTRY_UNITS) as f32,
            (x - side / 2.0) as f32 + origin.0 as f32,
            (y - side / 2.0) as f32 + origin.1 as f32,
        );
        let at = |x: f32, y: f32| PointF {
            x: left + x * unit,
            y: top + y * unit,
        };
        // The mark of `draw_no_entry` of the CPU fog: a circle and a slash, in 24 units.
        let corner = at(3.0, 3.0);
        let circle = Shape::Ellipse(RectF::new(corner.x, corner.y, 18.0 * unit, 18.0 * unit));
        let slash = Shape::Path(vec![
            PathCmd::MoveTo(at(5.6, 5.6)),
            PathCmd::LineTo(at(18.4, 18.4)),
        ]);
        let stroke = Stroke {
            cap: LineCap::Butt,
            ..Stroke::new(2.5 * unit, Paint::Solid(look::NO_ENTRY))
        };
        // The clear view stays clear: the mark may reach into it.
        for part in &parts {
            items.push(DrawItem::PushClip(Shape::Rect(RectF::from(moved(*part)))));
            for shape in [&circle, &slash] {
                items.push(DrawItem::Stroke {
                    shape: shape.clone(),
                    stroke: stroke.clone(),
                });
            }
            items.push(DrawItem::PopClip);
        }
    }
    items
}
