//! The layout of the game screen: the kind of layout, the tile size, the fog ring and the
//! rectangles of all parts. It is pure math: no window, no state.
//!
//! Units: the layout works in points (CSS px on the web). Points = device px / DPR. One game
//! tile is 32 game pixels. The tile on screen is always a whole multiple of 32 device px, the
//! largest that fits. The clear view is 9 × 9 tiles; around it is a fog ring of 0.5 to 1 tile.
//! The fog may go into the safe-area insets and up to 4 px past the viewport height in total;
//! nothing interactive goes outside the safe area.
//!
//! The rules come from `docs/ui-rework/decisions/layout-and-scaling.md`. This is a port of the
//! deleted `web/ui/layout.js`, `geometry.js` and the size check of `too-small.js` (read them
//! with `git show 43f7f98:web/ui/layout.js`). The numbers and the order of the float
//! operations are the same as in the JS, so the results are the same.

use crate::IntRect;

#[cfg(test)]
mod tests;

/// The kinds of layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayoutKind {
    TwoColumns,
    ThreeColumns,
    TouchLandscape,
    TabletLandscape,
    PhoneLandscape,
    TabletPortrait,
    Portrait,
    PortraitScaled,
    CompactPortrait,
    NotSupported,
}

impl LayoutKind {
    /// The name that the JS UI used (`LAYOUTS` in `layout.js`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TwoColumns => "two-columns",
            Self::ThreeColumns => "three-columns",
            Self::TouchLandscape => "touch-landscape",
            Self::TabletLandscape => "tablet-landscape",
            Self::PhoneLandscape => "phone-landscape",
            Self::TabletPortrait => "tablet-portrait",
            Self::Portrait => "portrait",
            Self::PortraitScaled => "portrait-scaled",
            Self::CompactPortrait => "compact-portrait",
            Self::NotSupported => "not-supported",
        }
    }
}

/// One game tile in game pixels (`TILE_SIZE` in `da-formats`).
pub const GAME_TILE: u32 = 32;
/// The clear view is this number of tiles on each side.
pub const VIEW_TILES: u32 = 9;
/// The play area can go this number of points past the viewport height in total.
pub const MAX_VERTICAL_OVERFLOW: f64 = 4.0;
/// The smallest tile is this multiple of 32 device px (answer 60: keep the JS value; the JS
/// tried the multiples down to 1).
pub const MIN_TILE_MULTIPLE: u32 = 1;
/// The Options popup is a bottom sheet when the shorter side of the viewport is under this
/// number of points (answer 60).
pub const OPTIONS_SHEET_BELOW: f64 = 600.0;
/// The smallest landscape viewport with a layout, in points at DPR 1 (layout rule 5). The
/// SDL3 host sets this as the minimum window size (answer 61).
pub const SMALLEST_LANDSCAPE: Size = Size { w: 692.0, h: 384.0 };

/// The width of the fog ring in tiles, and the outer part of a tile that fades.
pub mod fog_rule {
    pub const MIN: f64 = 0.5;
    pub const MAX: f64 = 1.0;
    pub const FADE: f64 = 0.55;
}

/// Thresholds that choose the layout kind.
pub mod kind_rule {
    pub const PORTRAIT_WIDTH: f64 = 390.0;
    pub const PORTRAIT_HEIGHT: f64 = 844.0;
    pub const PORTRAIT_SCALED_FROM: f64 = 0.9;
    pub const TOUCH_LANDSCAPE_WIDTH: f64 = 1440.0;
    pub const TOUCH_LANDSCAPE_HEIGHT: f64 = 900.0;
    pub const TABLET_LANDSCAPE_HEIGHT: f64 = 700.0;
    pub const TABLET_PORTRAIT_WIDTH: f64 = 700.0;
}

/// Blocks of the side columns, shared by the layouts that stack them.
pub mod blocks {
    pub const TITLE_HEIGHT: f64 = 104.0;
    pub const HEALTH_HEIGHT: f64 = 136.0;
    pub const COLUMN_GAP: f64 = 16.0;
    pub const INVENTORY_MIN_HEIGHT: f64 = 96.0;
}

pub mod two_columns {
    pub const SIDE: f64 = 340.0;
    pub const GAP: f64 = 32.0;
    pub const LEGEND_GAP: f64 = 12.0;
    pub const LEGEND_HEIGHT: f64 = 56.0;
}

pub mod three_columns {
    pub const LEFT: f64 = 200.0;
    pub const RIGHT: f64 = 300.0;
    pub const GAP: f64 = 32.0;
    pub const LEGEND_HEIGHT: f64 = 128.0;
}

pub mod touch_landscape {
    pub const SIDE: f64 = 308.0;
    pub const EDGE: f64 = 16.0;
    pub const MIN_GAP: f64 = 32.0;
    pub const CONTROL: f64 = 172.0;
    pub const BUTTONS: f64 = 64.0;
    pub const BUTTON_GAP: f64 = 20.0;
    pub const BUTTONS_TO_ATTACK: f64 = 24.0;
    pub const HINT_HEIGHT: f64 = 40.0;
    pub const HINT_GAP: f64 = 12.0;
}

pub mod tablet_landscape {
    pub const EDGE: f64 = 16.0;
    pub const GAP: f64 = 16.0;
    pub const MIN_SIDE: f64 = 200.0;
    pub const CONTROL: f64 = 172.0;
    pub const BUTTONS: f64 = 56.0;
    pub const COLUMN_GAP: f64 = 12.0;
    pub const HINT_HEIGHT: f64 = 40.0;
}

pub mod phone_landscape {
    pub const EDGE: f64 = 8.0;
    pub const SAFE_EDGE: f64 = 4.0;
    pub const GAP: f64 = 8.0;
    pub const COLUMN_GAP: f64 = 8.0;
    pub const MIN_SIDE: f64 = 120.0;
    pub const MAX_CONTROL: f64 = 124.0;
    pub const MIN_CONTROL: f64 = 88.0;
    pub const TITLE_HEIGHT: f64 = 72.0;
    /// In a column narrower than [`NARROW_BELOW`], the name of the game takes two lines.
    pub const NARROW_TITLE_HEIGHT: f64 = 90.0;
    pub const NARROW_BELOW: f64 = 172.0;
    pub const HEALTH_HEIGHT: f64 = 88.0;
    pub const HINT_HEIGHT: f64 = 32.0;
    pub const HINT_GAP: f64 = 6.0;
    pub const BUTTONS: f64 = 44.0;
    /// The pad and Attack are at most the column width less this.
    pub const CONTROL_INSET: f64 = 10.0;
    pub const THREE_ITEM_COLUMNS_FROM: f64 = 170.0;
}

pub mod tablet_portrait {
    pub const TOP: f64 = 24.0;
    pub const EDGE: f64 = 16.0;
    pub const GAP: f64 = 16.0;
    pub const TITLE_WIDTH: f64 = 360.0;
    pub const ROW_HEIGHT: f64 = 56.0;
    pub const INVENTORY_HEIGHT: f64 = 152.0;
    pub const CONTROL: f64 = 172.0;
    pub const BOTTOM: f64 = 24.0;
    pub const BUTTONS: f64 = 56.0;
    pub const BUTTON_GAP: f64 = 20.0;
    pub const BUTTONS_TO_ATTACK: f64 = 24.0;
    pub const HINT_WIDTH: f64 = 180.0;
    pub const HINT_HEIGHT: f64 = 48.0;
}

pub mod portrait {
    pub const TOP: f64 = 16.0;
    pub const GAP: f64 = 6.0;
    pub const EDGE: f64 = 8.0;
    pub const TITLE_HEIGHT: f64 = 44.0;
    pub const ROW_GAP: f64 = 8.0;
    pub const HEALTH_HEIGHT: f64 = 40.0;
    pub const INVENTORY_HEIGHT: f64 = 96.0;
    pub const MIN_GAP: f64 = 8.0;
    pub const PROMPT_HEIGHT: f64 = 24.0;
    pub const CONTROLS_EDGE: f64 = 16.0;
    pub const BUTTONS: f64 = 48.0;
    pub const BUTTONS_GAP: f64 = 16.0;
    pub const CONTROL: f64 = 160.0;
    pub const BOTTOM: f64 = 12.0;
}

pub mod compact_portrait {
    pub const TOP: f64 = 8.0;
    pub const GAP: f64 = 8.0;
    pub const EDGE: f64 = 8.0;
    pub const TITLE_HEIGHT: f64 = 44.0;
    pub const INVENTORY_HEIGHT: f64 = 86.0;
    pub const MIN_GAP: f64 = 8.0;
    pub const CONTROLS_EDGE: f64 = 12.0;
    pub const MAX_CONTROL: f64 = 132.0;
    pub const MIN_CONTROL: f64 = 88.0;
    pub const BUTTONS: f64 = 44.0;
    pub const BUTTON_GAP: f64 = 28.0;
    pub const BOTTOM: f64 = 12.0;
}

/// The scale steps of the layout for a window that is too small: 5 % smaller each time, down
/// to 10 %.
pub const FALLBACK_STEP: f64 = 0.95;
pub const FALLBACK_MIN_SCALE: f64 = 0.1;

const EPSILON: f64 = 1e-6;
const VIEW: f64 = 9.0;

/// A width and a height in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

/// A rectangle in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    #[must_use]
    pub fn right(self) -> f64 {
        self.x + self.w
    }

    #[must_use]
    pub fn bottom(self) -> f64 {
        self.y + self.h
    }

    /// True when the rectangle is in `outer`, with a tolerance of 1e-6.
    #[must_use]
    pub fn is_inside(self, outer: Rect) -> bool {
        self.x >= outer.x - EPSILON
            && self.y >= outer.y - EPSILON
            && self.right() <= outer.right() + EPSILON
            && self.bottom() <= outer.bottom() + EPSILON
    }

    /// True when the two rectangles share more than a line, with a tolerance of 1e-6.
    #[must_use]
    pub fn overlaps(self, other: Rect) -> bool {
        self.x < other.right() - EPSILON
            && other.x < self.right() - EPSILON
            && self.y < other.bottom() - EPSILON
            && other.y < self.bottom() - EPSILON
    }

    /// The smallest rectangle of whole device pixels that covers this one.
    #[must_use]
    pub fn to_device(self, dpr: f64) -> IntRect {
        let left = (self.x * dpr + EPSILON).floor();
        let top = (self.y * dpr + EPSILON).floor();
        let right = (self.right() * dpr - EPSILON).ceil();
        let bottom = (self.bottom() * dpr - EPSILON).ceil();
        IntRect {
            x: to_i32(left),
            y: to_i32(top),
            width: to_u32(right - left),
            height: to_u32(bottom - top),
        }
    }

    fn scaled(self, k: f64, dx: f64, dy: f64) -> Self {
        Self::new(dx + self.x * k, dy + self.y * k, self.w * k, self.h * k)
    }
}

/// Safe-area insets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Insets {
    fn divided_by(self, d: f64) -> Self {
        Self {
            top: self.top / d,
            right: self.right / d,
            bottom: self.bottom / d,
            left: self.left / d,
        }
    }
}

/// What the layout needs to know. Sizes are in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    /// Device pixels for each point.
    pub dpr: f64,
    pub safe_area: Insets,
    /// The current input is touch. Keyboard, mouse and gamepad give the same layout.
    pub touch: bool,
    /// Debug mode. The layout does not use it now; the JS layout did not use it either.
    pub debug: bool,
}

impl Viewport {
    /// A viewport in points with no safe-area insets, no touch and no debug mode.
    #[must_use]
    pub fn new(width: f64, height: f64, dpr: f64) -> Self {
        Self {
            width,
            height,
            dpr,
            safe_area: Insets::default(),
            touch: false,
            debug: false,
        }
    }

    /// A viewport from a size and safe-area insets in device pixels.
    #[must_use]
    pub fn from_device_pixels(
        width_px: u32,
        height_px: u32,
        dpr: f64,
        safe_area_px: Insets,
        touch: bool,
        debug: bool,
    ) -> Self {
        Self {
            width: f64::from(width_px) / dpr,
            height: f64::from(height_px) / dpr,
            dpr,
            safe_area: safe_area_px.divided_by(dpr),
            touch,
            debug,
        }
    }

    #[must_use]
    pub fn with_touch(self, touch: bool) -> Self {
        Self { touch, ..self }
    }

    #[must_use]
    pub fn with_safe_area(self, safe_area: Insets) -> Self {
        Self { safe_area, ..self }
    }

    /// The part of the viewport inside the safe area.
    #[must_use]
    pub fn safe_box(&self) -> Rect {
        content_box(self.width, self.height, self.safe_area)
    }
}

/// The size of one tile on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// In points.
    pub css: f64,
    /// In device pixels: a whole multiple of 32.
    pub device: u32,
    pub device_px_per_game_px: u32,
}

/// The fog ring around the clear view, in points: `solid` at full strength, then `fade`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogRing {
    pub width: f64,
    pub solid: f64,
    pub fade: f64,
}

/// How far the framed parts go past the top and the bottom of the viewport, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overflow {
    pub top: f64,
    pub bottom: f64,
    pub total: f64,
}

/// How the Options popup shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsPopup {
    Sheet,
    Centered,
}

/// The parts of the game screen that have a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The clear view and the fog ring.
    Play,
    /// The clear view of 9 × 9 tiles.
    View,
    Title,
    Health,
    Inventory,
    ItemPrompt,
    Legend,
    WalkHint,
    WalkPad,
    Attack,
    MapButton,
    JournalButton,
}

/// All parts, in the order of `PART_NAMES` in `layout.js`.
pub const PARTS: [Part; 12] = [
    Part::Play,
    Part::View,
    Part::Title,
    Part::Health,
    Part::Inventory,
    Part::ItemPrompt,
    Part::Legend,
    Part::WalkHint,
    Part::WalkPad,
    Part::Attack,
    Part::MapButton,
    Part::JournalButton,
];

/// Parts that take clicks or taps. They are always inside the safe area.
pub const INTERACTIVE_PARTS: [Part; 8] = [
    Part::View,
    Part::Title,
    Part::Health,
    Part::Inventory,
    Part::WalkPad,
    Part::Attack,
    Part::MapButton,
    Part::JournalButton,
];

/// The regions of the parts. A part that the layout does not have is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regions {
    pub play: Option<Rect>,
    pub view: Option<Rect>,
    pub title: Option<Rect>,
    pub health: Option<Rect>,
    pub inventory: Option<Rect>,
    pub item_prompt: Option<Rect>,
    pub legend: Option<Rect>,
    pub walk_hint: Option<Rect>,
    pub walk_pad: Option<Rect>,
    pub attack: Option<Rect>,
    pub map_button: Option<Rect>,
    pub journal_button: Option<Rect>,
    pub side_columns: Vec<Rect>,
}

impl Regions {
    #[must_use]
    pub fn get(&self, part: Part) -> Option<Rect> {
        match part {
            Part::Play => self.play,
            Part::View => self.view,
            Part::Title => self.title,
            Part::Health => self.health,
            Part::Inventory => self.inventory,
            Part::ItemPrompt => self.item_prompt,
            Part::Legend => self.legend,
            Part::WalkHint => self.walk_hint,
            Part::WalkPad => self.walk_pad,
            Part::Attack => self.attack,
            Part::MapButton => self.map_button,
            Part::JournalButton => self.journal_button,
        }
    }

    fn map_rects(&self, f: impl Fn(Rect) -> Rect) -> Self {
        let g = |r: Option<Rect>| r.map(&f);
        Self {
            play: g(self.play),
            view: g(self.view),
            title: g(self.title),
            health: g(self.health),
            inventory: g(self.inventory),
            item_prompt: g(self.item_prompt),
            legend: g(self.legend),
            walk_hint: g(self.walk_hint),
            walk_pad: g(self.walk_pad),
            attack: g(self.attack),
            map_button: g(self.map_button),
            journal_button: g(self.journal_button),
            side_columns: self.side_columns.iter().copied().map(&f).collect(),
        }
    }
}

/// The layout of the game screen for one viewport.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub kind: LayoutKind,
    pub viewport: Viewport,
    pub options_popup: OptionsPopup,
    /// `None` when the kind is [`LayoutKind::NotSupported`]; the same for `fog`, `overflow`.
    pub tile: Option<Tile>,
    pub fog: Option<FogRing>,
    pub overflow: Option<Overflow>,
    /// The scale of the parts other than the play area (portrait scaled), else 1.
    pub scale: f64,
    /// The item columns of the phone landscape inventory; `None` in other layouts.
    pub inventory_columns: Option<u32>,
    pub rects: Regions,
}

impl Layout {
    #[must_use]
    pub fn is_supported(&self) -> bool {
        self.kind != LayoutKind::NotSupported
    }
}

/// The result of a builder for one tile size.
struct Parts {
    kind: LayoutKind,
    fog: f64,
    framed: Vec<Rect>,
    rects: Regions,
    scale: Option<f64>,
    inventory_columns: Option<u32>,
}

impl Parts {
    fn new(kind: LayoutKind, fog: f64, play: Rect, view: Rect) -> Self {
        Self {
            kind,
            fog,
            framed: vec![play],
            rects: Regions {
                play: Some(play),
                view: Some(view),
                ..Regions::default()
            },
            scale: None,
            inventory_columns: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rounding {
    Nearest,
    /// Up, to keep the view below a limit.
    Up,
}

/// Puts a point on a whole device pixel. In the portrait scaled layout the parts are laid
/// out in an unscaled space: `screen = dx + v × k`.
#[derive(Clone, Copy)]
struct Snap {
    dpr: f64,
    dx: f64,
    k: f64,
}

impl Snap {
    fn at(self, v: f64, rounding: Rounding) -> f64 {
        (snap_to_device(self.dx + v * self.k, self.dpr, rounding) - self.dx) / self.k
    }
}

fn snap_to_device(v: f64, dpr: f64, rounding: Rounding) -> f64 {
    match rounding {
        Rounding::Nearest => js_round(v * dpr) / dpr,
        Rounding::Up => (v * dpr - EPSILON).ceil() / dpr,
    }
}

/// `Math.round` of JS: halves go up (`-2.5` gives `-2`). `f64::round` takes halves away from 0.
pub(crate) fn js_round(v: f64) -> f64 {
    let floor = v.floor();
    if v - floor >= 0.5 { floor + 1.0 } else { floor }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is a whole number of device pixels, far inside i32"
)]
fn to_i32(v: f64) -> i32 {
    v as i32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is a whole, positive number of device pixels, far inside u32"
)]
fn to_u32(v: f64) -> u32 {
    v as u32
}

fn min_of(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::INFINITY, f64::min)
}

/// Keeps the vertical span of a column inside the box.
fn clamp_to_box(r: Rect, outer: Rect) -> Rect {
    let top = r.y.max(outer.y);
    let bottom = r.bottom().min(outer.bottom());
    Rect::new(r.x, top, r.w, bottom - top)
}

/// The fog width for a tile, or `None` when even half a tile does not fit. `limit` is the
/// widest ring with no overflow; `limit_with_overflow` is the widest ring with the allowed
/// overflow.
fn pick_fog(tile: f64, limit: f64, limit_with_overflow: f64) -> Option<f64> {
    let fog = (tile * fog_rule::MAX).min(limit);
    if fog >= tile * fog_rule::MIN - EPSILON {
        return Some(fog);
    }
    if limit_with_overflow >= tile * fog_rule::MIN - EPSILON {
        return Some(tile * fog_rule::MIN);
    }
    None
}

fn fog_limit(space: f64, tile: f64) -> f64 {
    (space - VIEW * tile) / 2.0
}

/// Puts the play area with its top-left corner near (x, y). The clear view starts on a whole
/// device pixel, so the pixel art stays sharp. Gives (play, view).
fn place_play(x: f64, y: f64, tile: f64, fog: f64, snap: Snap, round_y: Rounding) -> (Rect, Rect) {
    let view = Rect::new(
        snap.at(x + fog, Rounding::Nearest),
        snap.at(y + fog, round_y),
        VIEW * tile,
        VIEW * tile,
    );
    let size = view.w + 2.0 * fog;
    (Rect::new(view.x - fog, view.y - fog, size, size), view)
}

/// Map at the top-right corner of the ring, journal at the bottom-right corner. They stay out
/// of the clear view and inside the safe area. Gives (map, journal).
fn corner_buttons(view: Rect, tile: f64, fog: f64, outer: Rect) -> (Rect, Rect) {
    let side = min_of(&[
        tile,
        fog,
        outer.bottom() - view.bottom(),
        outer.right() - view.right(),
    ]);
    let map_side = side.min(view.y - outer.y);
    (
        Rect::new(view.right(), view.y - map_side, map_side, map_side),
        Rect::new(view.right(), view.bottom(), side, side),
    )
}

/// Title block, then the health and weapon block, then the inventory in the rest.
fn stack_column(
    column: Rect,
    with_title: bool,
    with_health: bool,
) -> (Option<Rect>, Option<Rect>, Rect) {
    let mut y = column.y;
    let mut take = |h: f64| {
        let r = Rect::new(column.x, y, column.w, h);
        y += h + blocks::COLUMN_GAP;
        r
    };
    let title = with_title.then(|| take(blocks::TITLE_HEIGHT));
    let health = with_health.then(|| take(blocks::HEALTH_HEIGHT));
    (
        title,
        health,
        Rect::new(column.x, y, column.w, column.bottom() - y),
    )
}

/// The inputs of the builders that lay out in the content box.
#[derive(Clone, Copy)]
struct Space {
    content: Rect,
    snap: Snap,
    width: f64,
    height: f64,
    touch: bool,
}

/// Fog for a play area centered between other parts: the widest ring that fits `height` with
/// no overflow, else with the allowed overflow.
fn landscape_fog(tile_pt: f64, height: f64, width_limit: f64) -> Option<f64> {
    pick_fog(
        tile_pt,
        fog_limit(height, tile_pt).min(width_limit),
        fog_limit(height + MAX_VERTICAL_OVERFLOW, tile_pt).min(width_limit),
    )
}

fn two_columns(tile_pt: f64, space: Space) -> Option<Parts> {
    use two_columns::{GAP, LEGEND_GAP, LEGEND_HEIGHT, SIDE};
    let area = space.content;
    let under = LEGEND_GAP + LEGEND_HEIGHT;
    let width_limit = fog_limit(area.w - GAP - SIDE, tile_pt);
    let fog = pick_fog(
        tile_pt,
        fog_limit(area.h - under, tile_pt).min(width_limit),
        fog_limit(area.h + MAX_VERTICAL_OVERFLOW - under, tile_pt).min(width_limit),
    )?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let x = area.x + (area.w - play_size - GAP - SIDE) / 2.0;
    let y = area.y + (area.h - play_size - under) / 2.0;
    let (play, view) = place_play(x, y, tile_pt, fog, space.snap, Rounding::Nearest);
    let legend = Rect::new(
        view.x - tile_pt / 2.0,
        play.bottom() + LEGEND_GAP,
        view.w + tile_pt,
        LEGEND_HEIGHT,
    );
    let column = clamp_to_box(
        Rect::new(x + play_size + GAP, play.y, SIDE, play_size + under),
        area,
    );
    let (title, health, inventory) = stack_column(column, true, true);
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT - EPSILON {
        return None;
    }
    let (map, journal) = corner_buttons(view, tile_pt, fog, area);
    let mut parts = Parts::new(LayoutKind::TwoColumns, fog, play, view);
    parts.framed = vec![play, legend];
    let regions = &mut parts.rects;
    regions.legend = Some(legend);
    regions.side_columns = vec![column];
    regions.title = title;
    regions.health = health;
    regions.inventory = Some(inventory);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

fn three_columns(tile_pt: f64, space: Space) -> Option<Parts> {
    use three_columns::{GAP, LEFT, LEGEND_HEIGHT, RIGHT};
    let area = space.content;
    let width_limit = fog_limit(area.w - LEFT - RIGHT - 2.0 * GAP, tile_pt);
    let fog = landscape_fog(tile_pt, area.h, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let x = area.x + (area.w - LEFT - GAP - play_size - GAP - RIGHT) / 2.0 + LEFT + GAP;
    let (play, view) = place_play(
        x,
        area.y + (area.h - play_size) / 2.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    let left_column = clamp_to_box(Rect::new(x - GAP - LEFT, play.y, LEFT, play_size), area);
    let right_column = clamp_to_box(
        Rect::new(x + play_size + GAP, play.y, RIGHT, play_size),
        area,
    );
    let (_, health, inventory) = stack_column(right_column, false, true);
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT - EPSILON {
        return None;
    }
    let title = Rect::new(left_column.x, left_column.y, LEFT, blocks::TITLE_HEIGHT);
    let legend = Rect::new(
        left_column.x,
        left_column.bottom() - LEGEND_HEIGHT,
        LEFT,
        LEGEND_HEIGHT,
    );
    if legend.y < title.bottom() + blocks::COLUMN_GAP - EPSILON {
        return None;
    }
    let (map, journal) = corner_buttons(view, tile_pt, fog, area);
    let mut parts = Parts::new(LayoutKind::ThreeColumns, fog, play, view);
    let regions = &mut parts.rects;
    regions.legend = Some(legend);
    regions.side_columns = vec![left_column, right_column];
    regions.title = Some(title);
    regions.health = health;
    regions.inventory = Some(inventory);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

/// Desktop landscape: for each tile size, two columns win when they fit, else three columns.
fn desktop_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    two_columns(tile_pt, space).or_else(|| three_columns(tile_pt, space))
}

/// Walk hint and walk pad at the bottom of a column, the pad centered. Gives (pad, hint).
fn pad_at_bottom(column: Rect, control: f64, hint_height: f64, hint_gap: f64) -> (Rect, Rect) {
    let walk_pad = Rect::new(
        column.x + (column.w - control) / 2.0,
        column.bottom() - control,
        control,
        control,
    );
    let walk_hint = Rect::new(
        column.x,
        walk_pad.y - hint_gap - hint_height,
        column.w,
        hint_height,
    );
    (walk_pad, walk_hint)
}

fn touch_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    use touch_landscape::{
        BUTTON_GAP, BUTTONS, BUTTONS_TO_ATTACK, CONTROL, EDGE, HINT_GAP, HINT_HEIGHT, MIN_GAP, SIDE,
    };
    let area = space.content;
    let width_limit = fog_limit(area.w - 2.0 * (EDGE + SIDE + MIN_GAP), tile_pt);
    let fog = landscape_fog(tile_pt, area.h, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let (play, view) = place_play(
        area.x + (area.w - play_size) / 2.0,
        area.y + (area.h - play_size) / 2.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    let left = clamp_to_box(Rect::new(area.x + EDGE, play.y, SIDE, play_size), area);
    let right = clamp_to_box(
        Rect::new(area.right() - EDGE - SIDE, play.y, SIDE, play_size),
        area,
    );
    let (title, health, _) = stack_column(left, true, true);
    let health = health?;
    let (walk_pad, walk_hint) = pad_at_bottom(left, CONTROL, HINT_HEIGHT, HINT_GAP);
    if walk_hint.y < health.bottom() + blocks::COLUMN_GAP - EPSILON {
        return None;
    }
    let group_x = right.x + (SIDE - (BUTTONS + BUTTONS_TO_ATTACK + CONTROL)) / 2.0;
    let attack = Rect::new(
        group_x + BUTTONS + BUTTONS_TO_ATTACK,
        right.bottom() - CONTROL,
        CONTROL,
        CONTROL,
    );
    let map = Rect::new(
        group_x,
        attack.y + (CONTROL - 2.0 * BUTTONS - BUTTON_GAP) / 2.0,
        BUTTONS,
        BUTTONS,
    );
    let journal = Rect::new(group_x, map.bottom() + BUTTON_GAP, BUTTONS, BUTTONS);
    let inventory = Rect::new(
        right.x,
        right.y,
        SIDE,
        attack.y - blocks::COLUMN_GAP - right.y,
    );
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::TouchLandscape, fog, play, view);
    let regions = &mut parts.rects;
    regions.side_columns = vec![left, right];
    regions.title = title;
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.walk_hint = Some(walk_hint);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(attack);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

fn tablet_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    use tablet_landscape::{BUTTONS, COLUMN_GAP, CONTROL, EDGE, GAP, HINT_HEIGHT, MIN_SIDE};
    let area = space.content;
    let width_limit = fog_limit(area.w - 2.0 * (EDGE + GAP + MIN_SIDE), tile_pt);
    let fog = landscape_fog(tile_pt, area.h, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let (play, view) = place_play(
        area.x + (area.w - play_size) / 2.0,
        area.y + (area.h - play_size) / 2.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    let side = (play.x - area.x).min(area.right() - play.right()) - EDGE - GAP;
    let left = clamp_to_box(Rect::new(area.x + EDGE, play.y, side, play_size), area);
    let right = clamp_to_box(
        Rect::new(area.right() - EDGE - side, play.y, side, play_size),
        area,
    );
    let title = Rect::new(left.x, left.y, side, blocks::TITLE_HEIGHT);
    let (walk_pad, walk_hint) = pad_at_bottom(left, CONTROL, HINT_HEIGHT, COLUMN_GAP);
    if walk_hint.y < title.bottom() + COLUMN_GAP - EPSILON {
        return None;
    }
    let health = Rect::new(right.x, right.y, side, blocks::HEALTH_HEIGHT);
    let attack = Rect::new(
        right.x + (side - CONTROL) / 2.0,
        right.bottom() - CONTROL,
        CONTROL,
        CONTROL,
    );
    let buttons_y = attack.y - COLUMN_GAP - BUTTONS;
    let map = Rect::new(attack.x, buttons_y, BUTTONS, BUTTONS);
    let journal = Rect::new(attack.right() - BUTTONS, buttons_y, BUTTONS, BUTTONS);
    let inventory_y = health.bottom() + COLUMN_GAP;
    let inventory = Rect::new(
        right.x,
        inventory_y,
        side,
        buttons_y - COLUMN_GAP - inventory_y,
    );
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::TabletLandscape, fog, play, view);
    let regions = &mut parts.rects;
    regions.side_columns = vec![left, right];
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.walk_hint = Some(walk_hint);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(attack);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

fn phone_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    use phone_landscape::{
        BUTTONS, COLUMN_GAP, CONTROL_INSET, EDGE, GAP, HEALTH_HEIGHT, HINT_GAP, HINT_HEIGHT,
        MAX_CONTROL, MIN_CONTROL, MIN_SIDE, NARROW_BELOW, NARROW_TITLE_HEIGHT, SAFE_EDGE,
        THREE_ITEM_COLUMNS_FROM, TITLE_HEIGHT,
    };
    let area = space.content;
    let (width, height) = (space.width, space.height);
    let left_edge = if area.x > 0.0 {
        area.x + SAFE_EDGE
    } else {
        EDGE
    };
    let right_edge = if width - area.right() > 0.0 {
        width - area.right() + SAFE_EDGE
    } else {
        EDGE
    };
    let top = EDGE.max(area.y);
    let bottom = height - EDGE.max(height - area.bottom());
    let width_limit = fog_limit(
        width - 2.0 * (left_edge.max(right_edge) + GAP + MIN_SIDE),
        tile_pt,
    );
    let fog = landscape_fog(tile_pt, height, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let mut y = (height - play_size) / 2.0;
    y += 0.0_f64.max(area.y - (y + fog));
    y -= 0.0_f64.max(y + fog + VIEW * tile_pt - area.bottom());
    let (play, view) = place_play(
        (width - play_size) / 2.0,
        y,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    if view.y < area.y - EPSILON || view.bottom() > area.bottom() + EPSILON {
        return None;
    }
    if overflow_of(&[play], height).total > MAX_VERTICAL_OVERFLOW + EPSILON {
        return None;
    }
    let side = (play.x - left_edge).min(width - right_edge - play.right()) - GAP;
    if side < MIN_SIDE - EPSILON {
        return None;
    }
    let left = Rect::new(left_edge, top, side, bottom - top);
    let right = Rect::new(width - right_edge - side, top, side, bottom - top);
    let title_height = if side < NARROW_BELOW {
        NARROW_TITLE_HEIGHT
    } else {
        TITLE_HEIGHT
    };
    let title = Rect::new(left.x, top, side, title_height);
    let health = Rect::new(left.x, title.bottom() + COLUMN_GAP, side, HEALTH_HEIGHT);
    let control = min_of(&[
        MAX_CONTROL,
        side - CONTROL_INSET,
        left.bottom() - health.bottom() - COLUMN_GAP - HINT_HEIGHT - HINT_GAP,
    ]);
    if control < MIN_CONTROL - EPSILON {
        return None;
    }
    let (walk_pad, walk_hint) = pad_at_bottom(left, control, HINT_HEIGHT, HINT_GAP);
    let attack = Rect::new(
        right.x + (side - control) / 2.0,
        right.bottom() - control,
        control,
        control,
    );
    let buttons_y = attack.y - COLUMN_GAP - BUTTONS;
    let map = Rect::new(attack.x, buttons_y, BUTTONS, BUTTONS);
    let journal = Rect::new(attack.right() - BUTTONS, buttons_y, BUTTONS, BUTTONS);
    let inventory = Rect::new(right.x, top, side, buttons_y - COLUMN_GAP - top);
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::PhoneLandscape, fog, play, view);
    parts.inventory_columns = Some(if side >= THREE_ITEM_COLUMNS_FROM {
        3
    } else {
        2
    });
    let regions = &mut parts.rects;
    regions.side_columns = vec![left, right];
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.walk_hint = Some(walk_hint);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(attack);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

/// Portrait layouts put the play area at the top, centered in the full width. The fog may go
/// into the top inset; the clear view stays below it. `play_bottom` is the lowest place for
/// the bottom of the play area. Gives (fog, play, view), or `None` when the play area does
/// not fit.
fn portrait_play(
    tile_pt: f64,
    space: Space,
    top: f64,
    play_bottom: f64,
) -> Option<(f64, Rect, Rect)> {
    let area = space.content;
    let limit = min_of(&[
        fog_limit(space.width, tile_pt),
        fog_limit(play_bottom - top, tile_pt),
        play_bottom - area.y - VIEW * tile_pt,
    ]);
    let fog = pick_fog(tile_pt, limit, limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let (play, view) = place_play(
        (space.width - play_size) / 2.0,
        top.max(area.y - fog),
        tile_pt,
        fog,
        space.snap,
        Rounding::Up,
    );
    if view.x < area.x - EPSILON || view.right() > area.right() + EPSILON {
        return None;
    }
    Some((fog, play, view))
}

/// The lowest place for the controls: `bottom` above the viewport bottom, and inside the safe
/// area.
fn controls_bottom(space: Space, bottom: f64) -> f64 {
    space.height - bottom.max(space.height - space.content.bottom())
}

fn tablet_portrait(tile_pt: f64, space: Space) -> Option<Parts> {
    use tablet_portrait::{
        BOTTOM, BUTTON_GAP, BUTTONS, BUTTONS_TO_ATTACK, CONTROL, EDGE, GAP, HINT_HEIGHT,
        HINT_WIDTH, INVENTORY_HEIGHT, ROW_HEIGHT, TITLE_WIDTH, TOP,
    };
    let area = space.content;
    let controls_bottom = controls_bottom(space, BOTTOM);
    let below = GAP + ROW_HEIGHT + GAP + INVENTORY_HEIGHT + GAP + CONTROL;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, controls_bottom - below)?;
    let row_y = play.bottom() + GAP;
    let title = Rect::new(area.x + EDGE, row_y, TITLE_WIDTH, ROW_HEIGHT);
    let health = Rect::new(
        title.right() + GAP,
        row_y,
        area.right() - EDGE - title.right() - GAP,
        ROW_HEIGHT,
    );
    if health.w <= 0.0 {
        return None;
    }
    let inventory = Rect::new(
        area.x + EDGE,
        row_y + ROW_HEIGHT + GAP,
        area.w - 2.0 * EDGE,
        INVENTORY_HEIGHT,
    );
    let walk_pad = Rect::new(area.x + EDGE, controls_bottom - CONTROL, CONTROL, CONTROL);
    let walk_hint = Rect::new(
        walk_pad.right() + GAP,
        walk_pad.y + (CONTROL - HINT_HEIGHT) / 2.0,
        HINT_WIDTH,
        HINT_HEIGHT,
    );
    let attack = Rect::new(area.right() - EDGE - CONTROL, walk_pad.y, CONTROL, CONTROL);
    let buttons_x = attack.x - BUTTONS_TO_ATTACK - BUTTONS;
    let map = Rect::new(
        buttons_x,
        walk_pad.y + (CONTROL - 2.0 * BUTTONS - BUTTON_GAP) / 2.0,
        BUTTONS,
        BUTTONS,
    );
    let journal = Rect::new(buttons_x, map.bottom() + BUTTON_GAP, BUTTONS, BUTTONS);
    if walk_hint.right() > buttons_x + EPSILON {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::TabletPortrait, fog, play, view);
    let regions = &mut parts.rects;
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.walk_hint = Some(walk_hint);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(attack);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

/// The phone portrait (390 × 844). Health and weapon have their own block between the title
/// and the inventory (answer 45). With touch, the selected-item prompt is on its own line
/// above the walk hint, and the two lines are as high as the Map and Journal buttons.
fn portrait(tile_pt: f64, space: Space) -> Option<Parts> {
    use portrait::{
        BOTTOM, BUTTONS, BUTTONS_GAP, CONTROL, CONTROLS_EDGE, EDGE, GAP, HEALTH_HEIGHT,
        INVENTORY_HEIGHT, MIN_GAP, PROMPT_HEIGHT, ROW_GAP, TITLE_HEIGHT, TOP,
    };
    let area = space.content;
    let controls_bottom = controls_bottom(space, BOTTOM);
    let controls_height = BUTTONS + BUTTONS_GAP + CONTROL;
    let rows = TITLE_HEIGHT + HEALTH_HEIGHT + INVENTORY_HEIGHT;
    let below = GAP + rows + 2.0 * ROW_GAP + MIN_GAP + controls_height;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, controls_bottom - below)?;
    let title = Rect::new(
        area.x + EDGE,
        play.bottom() + GAP,
        area.w - 2.0 * EDGE,
        TITLE_HEIGHT,
    );
    let health = Rect::new(title.x, title.bottom() + ROW_GAP, title.w, HEALTH_HEIGHT);
    let inventory = Rect::new(
        title.x,
        health.bottom() + ROW_GAP,
        title.w,
        INVENTORY_HEIGHT,
    );
    let controls = Rect::new(
        area.x + CONTROLS_EDGE,
        controls_bottom - controls_height,
        area.w - 2.0 * CONTROLS_EDGE,
        controls_height,
    );
    let mut parts = Parts::new(LayoutKind::Portrait, fog, play, view);
    if space.touch && 2.0 * CONTROL > controls.w + EPSILON {
        return None;
    }
    let regions = &mut parts.rects;
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    if !space.touch {
        let item_prompt = Rect::new(controls.x, controls.y, controls.w, PROMPT_HEIGHT);
        let legend_y = item_prompt.bottom() + ROW_GAP;
        let (map, journal) = corner_buttons(view, tile_pt, fog, area);
        regions.item_prompt = Some(item_prompt);
        regions.legend = Some(Rect::new(
            controls.x,
            legend_y,
            controls.w,
            controls.bottom() - legend_y,
        ));
        regions.map_button = Some(map);
        regions.journal_button = Some(journal);
        return Some(parts);
    }
    let walk_pad = Rect::new(controls.x, controls_bottom - CONTROL, CONTROL, CONTROL);
    let attack = Rect::new(controls.right() - CONTROL, walk_pad.y, CONTROL, CONTROL);
    let map = Rect::new(attack.x, controls.y, BUTTONS, BUTTONS);
    let lines_width = map.x - ROW_GAP - controls.x;
    let item_prompt = Rect::new(controls.x, controls.y, lines_width, BUTTONS / 2.0);
    regions.item_prompt = Some(item_prompt);
    regions.walk_hint = Some(Rect::new(
        controls.x,
        item_prompt.bottom(),
        lines_width,
        BUTTONS / 2.0,
    ));
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(attack);
    regions.map_button = Some(map);
    regions.journal_button = Some(Rect::new(
        attack.right() - BUTTONS,
        controls.y,
        BUTTONS,
        BUTTONS,
    ));
    Some(parts)
}

fn compact_portrait(tile_pt: f64, space: Space) -> Option<Parts> {
    use compact_portrait::{
        BOTTOM, BUTTON_GAP, BUTTONS, CONTROLS_EDGE, EDGE, GAP, INVENTORY_HEIGHT, MAX_CONTROL,
        MIN_CONTROL, MIN_GAP, TITLE_HEIGHT, TOP,
    };
    let area = space.content;
    let controls_bottom = controls_bottom(space, BOTTOM);
    let control = MAX_CONTROL.min((area.w - 2.0 * CONTROLS_EDGE - BUTTONS - 2.0 * MIN_GAP) / 2.0);
    if control < MIN_CONTROL - EPSILON {
        return None;
    }
    let below = GAP + TITLE_HEIGHT + GAP + INVENTORY_HEIGHT + MIN_GAP + control;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, controls_bottom - below)?;
    let title = Rect::new(
        area.x + EDGE,
        play.bottom() + GAP,
        area.w - 2.0 * EDGE,
        TITLE_HEIGHT,
    );
    let inventory = Rect::new(title.x, title.bottom() + GAP, title.w, INVENTORY_HEIGHT);
    let walk_pad = Rect::new(
        area.x + CONTROLS_EDGE,
        controls_bottom - control,
        control,
        control,
    );
    let attack = Rect::new(
        area.right() - CONTROLS_EDGE - control,
        walk_pad.y,
        control,
        control,
    );
    let buttons_x = (walk_pad.right() + attack.x - BUTTONS) / 2.0;
    let map = Rect::new(
        buttons_x,
        walk_pad.y + (control - 2.0 * BUTTONS - BUTTON_GAP) / 2.0,
        BUTTONS,
        BUTTONS,
    );
    let mut parts = Parts::new(LayoutKind::CompactPortrait, fog, play, view);
    let regions = &mut parts.rects;
    regions.title = Some(title);
    regions.inventory = Some(inventory);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(attack);
    regions.map_button = Some(map);
    regions.journal_button = Some(Rect::new(
        buttons_x,
        map.bottom() + BUTTON_GAP,
        BUTTONS,
        BUTTONS,
    ));
    Some(parts)
}

/// The 390 × 844 portrait, scaled by k to fit and centered. The play area is laid out in the
/// unscaled space with a tile of `tile_pt / k`, so on screen the tile is still `tile_pt`.
fn portrait_scaled(tile_pt: f64, viewport: &Viewport) -> Option<Parts> {
    use kind_rule::{PORTRAIT_HEIGHT, PORTRAIT_WIDTH};
    let (width, height) = (viewport.width, viewport.height);
    let safe = viewport.safe_area;
    let k = (width / PORTRAIT_WIDTH).min(height / PORTRAIT_HEIGHT);
    let dx = (width - PORTRAIT_WIDTH * k) / 2.0;
    let dy = (height - PORTRAIT_HEIGHT * k) / 2.0;
    let inner_safe = Insets {
        top: 0.0_f64.max(safe.top - dy) / k,
        right: 0.0_f64.max(safe.right - dx) / k,
        bottom: 0.0_f64.max(safe.bottom - dy) / k,
        left: 0.0_f64.max(safe.left - dx) / k,
    };
    let space = Space {
        content: content_box(PORTRAIT_WIDTH, PORTRAIT_HEIGHT, inner_safe),
        snap: Snap {
            dpr: viewport.dpr,
            dx,
            k,
        },
        width: PORTRAIT_WIDTH,
        height: PORTRAIT_HEIGHT,
        touch: true,
    };
    let inside = portrait(tile_pt / k, space)?;
    let scale = |regions: Rect| regions.scaled(k, dx, dy);
    let mut rects = inside.rects.map_rects(scale);
    rects.side_columns = Vec::new();
    Some(Parts {
        kind: LayoutKind::PortraitScaled,
        fog: inside.fog * k,
        framed: inside.framed.into_iter().map(scale).collect(),
        rects,
        scale: Some(k),
        inventory_columns: inside.inventory_columns,
    })
}

fn content_box(width: f64, height: f64, safe: Insets) -> Rect {
    Rect::new(
        safe.left,
        safe.top,
        width - safe.left - safe.right,
        height - safe.top - safe.bottom,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Builder {
    DesktopLandscape,
    TouchLandscape,
    TabletLandscape,
    PhoneLandscape,
    TabletPortrait,
    Portrait,
    PortraitScaled,
    CompactPortrait,
}

/// Which builder to use. Desktop landscape picks two or three columns for each tile size.
fn choose_builder(width: f64, height: f64, touch: bool) -> Option<Builder> {
    use kind_rule::{
        PORTRAIT_HEIGHT, PORTRAIT_SCALED_FROM, PORTRAIT_WIDTH, TABLET_LANDSCAPE_HEIGHT,
        TABLET_PORTRAIT_WIDTH, TOUCH_LANDSCAPE_HEIGHT, TOUCH_LANDSCAPE_WIDTH,
    };
    let (w, h) = (width, height);
    if !touch && w > h {
        return Some(Builder::DesktopLandscape);
    }
    if touch && w > h {
        if w >= TOUCH_LANDSCAPE_WIDTH && h >= TOUCH_LANDSCAPE_HEIGHT {
            return Some(Builder::TouchLandscape);
        }
        return Some(if h >= TABLET_LANDSCAPE_HEIGHT {
            Builder::TabletLandscape
        } else {
            Builder::PhoneLandscape
        });
    }
    if touch && w >= TABLET_PORTRAIT_WIDTH {
        return Some(Builder::TabletPortrait);
    }
    if w >= PORTRAIT_WIDTH && h >= PORTRAIT_HEIGHT {
        return Some(Builder::Portrait);
    }
    if !touch {
        return None;
    }
    let k = (w / PORTRAIT_WIDTH).min(h / PORTRAIT_HEIGHT);
    Some(if k >= PORTRAIT_SCALED_FROM {
        Builder::PortraitScaled
    } else {
        Builder::CompactPortrait
    })
}

fn overflow_of(framed: &[Rect], height: f64) -> Overflow {
    let min_y = framed.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let max_bottom = framed
        .iter()
        .map(|r| r.bottom())
        .fold(f64::NEG_INFINITY, f64::max);
    let top = 0.0_f64.max(-min_y);
    let bottom = 0.0_f64.max(max_bottom - height);
    Overflow {
        top,
        bottom,
        total: top + bottom,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is the floor of a positive, finite size; it saturates if it is huge"
)]
fn largest_multiple(viewport: &Viewport) -> u32 {
    (viewport.width.max(viewport.height) * viewport.dpr / f64::from(GAME_TILE * VIEW_TILES)).floor()
        as u32
}

fn not_supported(viewport: Viewport, options_popup: OptionsPopup) -> Layout {
    Layout {
        kind: LayoutKind::NotSupported,
        viewport,
        options_popup,
        tile: None,
        fog: None,
        overflow: None,
        scale: 1.0,
        inventory_columns: None,
        rects: Regions::default(),
    }
}

/// Computes the layout for a viewport.
///
/// The JS version threw an error for a size or a DPR that is not greater than 0. This
/// version gives a [`LayoutKind::NotSupported`] layout for those, and for sizes that are not
/// finite: a host can have a window of 0 × 0 (for example when it is minimized).
#[must_use]
pub fn compute_layout(viewport: Viewport) -> Layout {
    let options_popup = if viewport.width.min(viewport.height) < OPTIONS_SHEET_BELOW {
        OptionsPopup::Sheet
    } else {
        OptionsPopup::Centered
    };
    let valid = [viewport.width, viewport.height, viewport.dpr]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0);
    if !valid {
        return not_supported(viewport, options_popup);
    }
    let Some(builder) = choose_builder(viewport.width, viewport.height, viewport.touch) else {
        return not_supported(viewport, options_popup);
    };
    let space = Space {
        content: viewport.safe_box(),
        snap: Snap {
            dpr: viewport.dpr,
            dx: 0.0,
            k: 1.0,
        },
        width: viewport.width,
        height: viewport.height,
        touch: viewport.touch,
    };
    for multiple in (MIN_TILE_MULTIPLE..=largest_multiple(&viewport)).rev() {
        let device = GAME_TILE * multiple;
        let tile = f64::from(device) / viewport.dpr;
        let parts = match builder {
            Builder::DesktopLandscape => desktop_landscape(tile, space),
            Builder::TouchLandscape => touch_landscape(tile, space),
            Builder::TabletLandscape => tablet_landscape(tile, space),
            Builder::PhoneLandscape => phone_landscape(tile, space),
            Builder::TabletPortrait => tablet_portrait(tile, space),
            Builder::Portrait => portrait(tile, space),
            Builder::PortraitScaled => portrait_scaled(tile, &viewport),
            Builder::CompactPortrait => compact_portrait(tile, space),
        };
        let Some(parts) = parts else { continue };
        let fade = (fog_rule::FADE * tile).min(parts.fog);
        return Layout {
            kind: parts.kind,
            viewport,
            options_popup,
            tile: Some(Tile {
                css: tile,
                device,
                device_px_per_game_px: multiple,
            }),
            fog: Some(FogRing {
                width: parts.fog,
                solid: parts.fog - fade,
                fade,
            }),
            overflow: Some(overflow_of(&parts.framed, viewport.height)),
            scale: parts.scale.unwrap_or(1.0),
            inventory_columns: parts.inventory_columns,
            rects: parts.rects,
        };
    }
    not_supported(viewport, options_popup)
}

/// The canvas that covers the play area (the clear view and the fog ring).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasGeometry {
    /// The canvas in points: it starts on a device pixel and is a whole number of device
    /// pixels wide and high.
    pub css: Rect,
    /// The same canvas in device pixels.
    pub device: IntRect,
    /// The top-left corner of the clear view in the canvas, in device pixels.
    pub view_in_canvas: (i32, i32),
}

/// The canvas of whole device pixels that covers `play`. `view` starts on a device pixel
/// ([`compute_layout`] snaps it), so `view_in_canvas` is a whole number of device pixels.
#[must_use]
pub fn canvas_geometry(play: Rect, view: Rect, dpr: f64) -> CanvasGeometry {
    let device = play.to_device(dpr);
    let left = f64::from(device.x);
    let top = f64::from(device.y);
    CanvasGeometry {
        css: Rect::new(
            left / dpr,
            top / dpr,
            f64::from(device.width) / dpr,
            f64::from(device.height) / dpr,
        ),
        device,
        view_in_canvas: (
            to_i32(js_round(view.x * dpr) - left),
            to_i32(js_round(view.y * dpr) - top),
        ),
    }
}

/// A layout of a larger virtual viewport that the host shows smaller by `scale`.
#[derive(Clone, Debug, PartialEq)]
pub struct FallbackLayout {
    pub layout: Layout,
    pub scale: f64,
}

/// The layout for a window that is too small, when the player continues with smaller tiles.
/// The host lays out a larger virtual viewport (the real one divided by `scale`) with the
/// real DPR, and shows it scaled by `scale`. So the tiles are smaller than 32 device px and
/// are not whole multiples of it: this case is not supported. Gives `None` when no scale
/// works.
#[must_use]
pub fn fallback_layout(viewport: Viewport) -> Option<FallbackLayout> {
    let mut scale = FALLBACK_STEP;
    while scale >= FALLBACK_MIN_SCALE {
        let layout = compute_layout(Viewport {
            width: viewport.width / scale,
            height: viewport.height / scale,
            safe_area: viewport.safe_area.divided_by(scale),
            ..viewport
        });
        if layout.is_supported() {
            return Some(FallbackLayout { layout, scale });
        }
        scale *= FALLBACK_STEP;
    }
    None
}

/// What the host shows for a viewport (the `layOut` choice of the JS shell).
#[derive(Clone, Debug, PartialEq)]
pub struct WindowLayout {
    pub layout: Layout,
    /// The host draws the layout scaled by this (1, or less with smaller tiles).
    pub scale: f64,
    /// Show the "Make the window larger" message: the viewport has no layout and the player
    /// did not choose "Continue with smaller tiles".
    pub too_small: bool,
}

/// The layout to show. `continue_smaller`: the player chose "Continue with smaller tiles".
#[must_use]
pub fn window_layout(viewport: Viewport, continue_smaller: bool) -> WindowLayout {
    let layout = compute_layout(viewport);
    let not_supported = !layout.is_supported();
    let too_small = not_supported && !continue_smaller;
    if not_supported
        && continue_smaller
        && let Some(smaller) = fallback_layout(viewport)
    {
        return WindowLayout {
            layout: smaller.layout,
            scale: smaller.scale,
            too_small,
        };
    }
    WindowLayout {
        layout,
        scale: 1.0,
        too_small,
    }
}
