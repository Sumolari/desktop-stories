//! The layout of the game screen: the kind of layout, the tile size, the fog ring and the
//! rectangles of all parts. It is pure math: no window, no state.
//!
//! Units: the layout works in points (CSS px on the web). Points = device px / DPR. One game
//! tile is 32 game pixels. The tile on screen is always a whole multiple of 32 device px, the
//! largest that fits. The clear view is 9 × 9 tiles; around it is a fog ring of 0.5 to 1 tile
//! (on a phone in landscape, the fog that makes the play area as high as the screen).
//! The fog may go into the safe-area insets and up to 4 px past the viewport height in total;
//! nothing interactive goes outside the safe area, but on a phone in landscape the play area is
//! as high as the screen, so the clear view can go into the bottom inset.
//!
//! The rules come from `docs/ui-rework/decisions/layout-and-scaling.md`. This is a port of the
//! deleted `web/ui/layout.js`, `geometry.js` and the size check of `too-small.js` (read them
//! with `git show 43f7f98:web/ui/layout.js`). The numbers and the order of the float
//! operations are the same as in the JS, so the results are the same.

use crate::IntRect;
use crate::skin::Skin;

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
    /// tvOS, T1: two slim rails beside the play area (decisions/input-siri-remote.md).
    TvRails,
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
            Self::TvRails => "tv-rails",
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
/// The smallest viewport, in points, where the Options popup fits: its 520-point width with
/// a margin, and room for the title, the tabs and some rows (answer 63). In a smaller
/// viewport Options is a bottom sheet.
pub const OPTIONS_POPUP_FITS: Size = Size { w: 560.0, h: 480.0 };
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

/// The text widths that set the height of the title block (`hud::title`), in em of the font
/// size. They are the room for the name, kept from an older, longer name so that the layout
/// and the logo room do not change; a test of `da-ui-rendering` (`tests/hud.rs`) checks with
/// the real fonts that the name fits.
pub mod title_rule {
    /// The room for the name on one line in the title font (Josefin Sans 700, tracking 0.1 em).
    pub const NAME_EM: f64 = 13.85;
    /// The room for the longer line of the name on two lines, in the title font.
    pub const LONG_LINE_EM: f64 = 7.95;
    /// The label of the Options button in `language` ("OPTIONS", "OPCIONES"), in the
    /// button font.
    #[must_use]
    pub const fn options_em(language: da_i18n::Language) -> f64 {
        match language {
            da_i18n::Language::English => 5.07,
            da_i18n::Language::Spanish => 5.90,
        }
    }
}

/// The looks of the title block, as `hud::title` draws them for a block height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleLook {
    /// The name (20 px) over the buttons. The block gets the height of two lines of the name
    /// when the name does not fit on one line.
    Big,
    /// The name (16 px) over smaller buttons, on one or two lines as `Big`.
    Medium,
    /// The name (16 px) on two lines, with the buttons on its right.
    Bar,
    /// `Bar` in a side column: the pads above and below the buttons are as wide as the pads
    /// at the sides.
    PaddedBar,
}

impl TitleLook {
    /// The height of the title block for a block `width` points wide.
    #[must_use]
    pub fn height(self, width: f64) -> f64 {
        use title_rule::NAME_EM;
        let (name_px, room, one_line, two_lines) = match self {
            Self::Big => (20.0, width - 32.0, 104.0, 128.0),
            Self::Medium => (16.0, width - 20.0, 72.0, 90.0),
            Self::Bar => return 56.0,
            Self::PaddedBar => return 44.0 + 2.0 * 12.0,
        };
        if NAME_EM * name_px <= room {
            one_line
        } else {
            two_lines
        }
    }

    /// The narrowest block of the bar look: the 12 px pads, the longer line of the name at
    /// 16 px, 8 px gaps, the 44 px sound button and the Options button (15 px label in the
    /// current language, 32 px of pads).
    #[must_use]
    pub fn bar_width() -> f64 {
        use title_rule::{LONG_LINE_EM, options_em};
        let options = options_em(da_i18n::current());
        (24.0 + LONG_LINE_EM * 16.0 + 8.0 + 44.0 + 8.0 + options * 15.0 + 32.0).ceil()
    }

    /// The look of a title block in a side column `width` points wide: the bar when it fits,
    /// else the name over the buttons.
    #[must_use]
    pub fn for_column(width: f64) -> Self {
        if width >= Self::bar_width() {
            Self::PaddedBar
        } else {
            Self::Big
        }
    }
}

/// The height of the title block in a side column `width` points wide.
fn column_title_height(width: f64) -> f64 {
    TitleLook::for_column(width).height(width)
}

/// Blocks of the side columns, shared by the layouts that stack them.
pub mod blocks {
    pub const HEALTH_HEIGHT: f64 = 136.0;
    /// The health and weapon block on one row (short columns).
    pub const HEALTH_LINE_HEIGHT: f64 = 56.0;
    pub const COLUMN_GAP: f64 = 16.0;
    pub const INVENTORY_MIN_HEIGHT: f64 = 96.0;
    /// The space between the side columns and the top and bottom of the screen.
    pub const SIDE_EDGE: f64 = 16.0;
}

/// tvOS, T1 (board `TvLayouts`): the left rail has the health and the weapon, the right
/// rail the selected item and the legend. Both rails start at the top of the clear view.
/// tvOS: the play area and one sidebar on its right with health and weapon, the inventory
/// (icons, with the use line of the selected item) and the legend in two rows at the bottom
/// (answer D7, 2026-12-13).
pub mod tv_rails {
    /// The HUD parts of the sidebar, the text bubble and the dialogs draw this much larger
    /// than on a computer screen, for a screen that is far from the player. The sizes below
    /// are before this scale.
    pub const SCALE: f64 = 1.6;
    pub const SIDE: f64 = 440.0;
    pub const GAP: f64 = 24.0;
    pub const INVENTORY_MIN: f64 = 120.0;
    /// The legend: two rows of two items.
    pub const LEGEND_HEIGHT: f64 = 70.0;
    /// The icon columns of the inventory.
    pub const INVENTORY_COLUMNS: u32 = 7;
}

pub mod two_columns {
    pub const SIDE: f64 = 340.0;
    pub const GAP: f64 = 32.0;
    pub const LEGEND_GAP: f64 = 12.0;
    pub const LEGEND_HEIGHT: f64 = 56.0;
    /// Two columns need an inventory with its prompt line (`hud::inventory`); else the
    /// layout has three columns.
    pub const MIN_INVENTORY: f64 = 160.0;
}

pub mod three_columns {
    /// The left column is this wide, or as wide as the bar look of the title when it fits.
    pub const LEFT: f64 = 200.0;
    pub const RIGHT: f64 = 300.0;
    pub const GAP: f64 = 32.0;
    pub const LEGEND_HEIGHT: f64 = 128.0;
    /// The Map and Journal buttons under the title, side by side, as the corner buttons of
    /// two columns.
    pub const BUTTONS: f64 = 64.0;
    pub const BUTTON_GAP: f64 = 24.0;
    /// The key badge sticks out under the buttons by this much (`hud::corner`).
    pub const BADGE_ROOM: f64 = 8.0;
}

/// Three columns for narrow landscape screens: the left column has the title and the
/// legend, the right column the health and weapon and the inventory with one item in each
/// row.
pub mod narrow_three_columns {
    pub const EDGE: f64 = 8.0;
    pub const GAP: f64 = 8.0;
    pub const LEFT_MIN: f64 = 150.0;
    pub const LEFT_MAX: f64 = 200.0;
    pub const RIGHT_MIN: f64 = 180.0;
    /// A right column narrower than this has the health and the weapon on two rows.
    pub const HEALTH_LINE_FROM: f64 = 240.0;
    pub const LEGEND_MIN_HEIGHT: f64 = 100.0;
    /// The Map and Journal buttons under the title are as big as fits, from `MIN_BUTTONS` to
    /// `MAX_BUTTONS`, and leave `LEGEND_ROOM` for the legend: the rows of the longest legend
    /// (keyboard, with "Walk" under the keys).
    pub const MIN_BUTTONS: f64 = 32.0;
    pub const MAX_BUTTONS: f64 = 64.0;
    pub const BUTTON_GAP: f64 = 16.0;
    pub const LEGEND_ROOM: f64 = 170.0;
}

/// The tablet portrait layout for keyboard, mouse and gamepad: under the play area, the
/// title, the health and the legend on the left, the inventory on the right.
pub mod tablet_portrait_keys {
    pub const LEFT: f64 = 340.0;
    /// The inventory takes at least this part of the viewport width.
    pub const MIN_INVENTORY_PART: f64 = 0.5;
    pub const LEGEND_MIN_HEIGHT: f64 = 128.0;
    pub const ITEM_COLUMNS: u32 = 2;
}

/// The phone portrait layout for keyboard, mouse and gamepad.
pub mod portrait_keys {
    pub const LEGEND_HEIGHT: f64 = 110.0;
    /// The legend of the touch layout while a gamepad or keys play
    /// ([`super::Layout::hide_touch_controls`]): one line.
    pub const LINE_LEGEND_HEIGHT: f64 = 48.0;
    pub const INVENTORY_MAX: f64 = 260.0;
    /// The items show their names in this number of columns.
    pub const ITEM_COLUMNS: u32 = 2;
}

pub mod touch_landscape {
    pub const SIDE: f64 = 320.0;
    pub const EDGE: f64 = 16.0;
    pub const MIN_GAP: f64 = 32.0;
    pub const CONTROL: f64 = 172.0;
    pub const BUTTONS: f64 = 56.0;
    pub const BUTTON_GAP: f64 = 12.0;
    pub const HINT_HEIGHT: f64 = 40.0;
    pub const HINT_GAP: f64 = 12.0;
}

pub mod tablet_landscape {
    pub const EDGE: f64 = 16.0;
    pub const GAP: f64 = 16.0;
    pub const MIN_SIDE: f64 = 200.0;
    pub const CONTROL: f64 = 172.0;
    pub const MIN_CONTROL: f64 = 120.0;
    pub const BUTTONS: f64 = 56.0;
    pub const COLUMN_GAP: f64 = 12.0;
    /// Health and weapon on one row: the 32 px ring with the 14 px pads of that look on all
    /// sides (`hud::health`).
    pub const HEALTH_HEIGHT: f64 = 60.0;
    pub const HINT_HEIGHT: f64 = 40.0;
    /// The walk pad and Attack are this much above the bottom of their columns, nearer to
    /// the thumbs of hands that hold the tablet.
    pub const LIFT: f64 = 40.0;
}

pub mod phone_landscape {
    pub const EDGE: f64 = 8.0;
    pub const SAFE_EDGE: f64 = 4.0;
    pub const GAP: f64 = 8.0;
    pub const COLUMN_GAP: f64 = 8.0;
    pub const MIN_SIDE: f64 = 120.0;
    pub const MAX_CONTROL: f64 = 124.0;
    pub const MIN_CONTROL: f64 = 88.0;
    pub const HEALTH_HEIGHT: f64 = 88.0;
    pub const HINT_HEIGHT: f64 = 32.0;
    pub const HINT_GAP: f64 = 6.0;
    pub const BUTTONS: f64 = 44.0;
    /// The pad is at most the column width less this.
    pub const CONTROL_INSET: f64 = 10.0;
    pub const THREE_ITEM_COLUMNS_FROM: f64 = 170.0;
    /// The part of the free room beside the game area that goes between the walk pad (or
    /// Attack) and the side of the screen: half of the part of the larger layouts
    /// (`super::TOUCH_EDGE_SHARE`), so the controls are nearer to the thumbs (the user,
    /// 2026-12-13).
    pub const TOUCH_EDGE_SHARE: f64 = super::TOUCH_EDGE_SHARE / 2.0;
    /// The left column with a gamepad or keys: the name on two lines at 16 px over the
    /// smaller sound and Options buttons (`hud::title`, stacked look).
    pub const PAD_SIDE: f64 = 160.0;
    /// The thinnest fog of the play area, which is as high as the screen.
    pub const MIN_FOG: f64 = 2.0;
    /// The lowest legend in the left column with a gamepad or keys: one item on each of four
    /// lines. A lower free part shows no legend.
    pub const PAD_LEGEND_MIN_HEIGHT: f64 = 112.0;
}

pub mod tablet_portrait {
    pub const TOP: f64 = 24.0;
    pub const EDGE: f64 = 16.0;
    pub const GAP: f64 = 16.0;
    pub const TITLE_WIDTH: f64 = 360.0;
    pub const ROW_HEIGHT: f64 = 56.0;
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
    pub const ROW_GAP: f64 = 8.0;
    /// With touch, the rows of the title, the health and the inventory are closer, so that
    /// the touch controls keep their room.
    pub const TOUCH_ROW_GAP: f64 = 2.0;
    /// With touch: the title takes two lines, so the inventory is one row. It is higher than
    /// the row, so that the shadows of the items have room (`hud::inventory`).
    pub const INVENTORY_HEIGHT: f64 = 92.0;
    pub const MIN_GAP: f64 = 8.0;
    pub const CONTROLS_EDGE: f64 = 16.0;
    pub const BUTTONS: f64 = 48.0;
    pub const BUTTONS_GAP: f64 = 4.0;
    pub const CONTROL: f64 = 160.0;
    pub const BOTTOM: f64 = 12.0;
}

pub mod compact_portrait {
    pub const TOP: f64 = 8.0;
    pub const GAP: f64 = 8.0;
    pub const EDGE: f64 = 8.0;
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
    /// The screen is a TV (tvOS): a landscape screen gets the layout [`LayoutKind::TvRails`].
    pub tv: bool,
    /// The look of the game. The layout does not use it: it goes to all drawing code with
    /// the layout.
    pub skin: Skin,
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
            tv: false,
            skin: Skin::default(),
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
            tv: false,
            skin: Skin::default(),
        }
    }

    #[must_use]
    pub fn with_touch(self, touch: bool) -> Self {
        Self { touch, ..self }
    }

    #[must_use]
    pub fn with_tv(self, tv: bool) -> Self {
        Self { tv, ..self }
    }

    #[must_use]
    pub fn with_skin(self, skin: Skin) -> Self {
        Self { skin, ..self }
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

/// All parts, in the order of `PART_NAMES` in `layout.js`, then the parts of this port.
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
    /// The item columns of the inventory, for the layouts that set them ([`Layout::inventory_mode`]).
    pub inventory_columns: Option<u32>,
    pub rects: Regions,
}

impl Layout {
    /// A touch layout while a gamepad or a key plays: no walk hint, walk pad or Attack. The
    /// inventory takes their place down to the bottom of its column (in portrait, down to a
    /// one-line legend at the bottom of the screen, with the item prompt under it, and with the
    /// named item columns of [`portrait_keys`] in place of one row; `keyboard`: the legend
    /// has two lines, for the walk keys in an inverted T), and Map and Journal go to the corners of the
    /// play area, as in the desktop layouts (a tap still opens them).
    pub fn hide_touch_controls(&mut self, keyboard: bool) {
        let regions = &mut self.rects;
        regions.walk_hint = None;
        regions.walk_pad = None;
        regions.attack = None;
        if let (Some(view), Some(tile), Some(fog)) = (regions.view, self.tile, self.fog) {
            let (map, journal) =
                corner_buttons(view, tile.css, fog.width, self.viewport.safe_box());
            regions.map_button = Some(map);
            regions.journal_button = Some(journal);
        }
        let Some(inventory) = regions.inventory.as_mut() else {
            return;
        };
        if let Some(column) = regions
            .side_columns
            .iter()
            .find(|column| (column.x - inventory.x).abs() < EPSILON)
        {
            inventory.h = column.bottom() - inventory.y;
            return;
        }
        let mut bottom = self.viewport.safe_box().bottom() - portrait::EDGE * self.scale;
        if matches!(self.kind, LayoutKind::Portrait | LayoutKind::PortraitScaled) {
            self.inventory_columns = Some(portrait_keys::ITEM_COLUMNS);
            let height = if keyboard {
                portrait_keys::LEGEND_HEIGHT
            } else {
                portrait_keys::LINE_LEGEND_HEIGHT
            } * self.scale;
            let legend = Rect::new(inventory.x, bottom - height, inventory.w, height);
            regions.legend = Some(legend);
            bottom = legend.y - portrait::MIN_GAP * self.scale;
        }
        match regions.item_prompt.as_mut() {
            Some(prompt) if prompt.y >= inventory.bottom() - EPSILON => {
                let gap = prompt.y - inventory.bottom();
                prompt.y = bottom - prompt.h;
                // The gamepad prompts (LB, RB, RT) are longer than the touch prompt.
                prompt.w = inventory.right() - prompt.x;
                inventory.h = inventory.h.max(prompt.y - gap - inventory.y);
            }
            _ => inventory.h = inventory.h.max(bottom - inventory.y),
        }
    }

    /// The inventory takes the place of the legend under it.
    pub fn hide_legend(&mut self) {
        let regions = &mut self.rects;
        if let Some(legend) = regions.legend.take()
            && let Some(inventory) = regions.inventory.as_mut()
            && legend.y >= inventory.bottom() - EPSILON
        {
            inventory.h = legend.bottom() - inventory.y;
        }
    }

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

/// Keeps the vertical span of a column inside the box, `edge` from its top and bottom.
fn clamp_to_box(r: Rect, outer: Rect, edge: f64) -> Rect {
    let top = r.y.max(outer.y + edge);
    let bottom = r.bottom().min(outer.bottom() - edge);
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
    let title = with_title.then(|| take(column_title_height(column.w)));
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

fn tv_rails(tile_pt: f64, space: Space) -> Option<Parts> {
    let [side, gap, inventory_min, legend_height] = [
        tv_rails::SIDE,
        tv_rails::GAP,
        tv_rails::INVENTORY_MIN,
        tv_rails::LEGEND_HEIGHT,
    ]
    .map(|size| size * tv_rails::SCALE);
    let health_height = blocks::HEALTH_HEIGHT * tv_rails::SCALE;
    let column_gap = blocks::COLUMN_GAP * tv_rails::SCALE;
    let area = space.content;
    let width_limit = fog_limit(area.w - side - gap - blocks::SIDE_EDGE, tile_pt);
    let fog = landscape_fog(tile_pt, area.h, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let (play, view) = place_play(
        area.x + (area.w - play_size - gap - side) / 2.0,
        area.y + (area.h - play_size) / 2.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    // The sidebar has the height of the view; when its parts do not fit, the height of the
    // area (small tiles).
    let need = health_height + inventory_min + legend_height + 2.0 * column_gap;
    let (top, height) = if need <= view.h + EPSILON {
        (view.y, view.h)
    } else {
        (area.y + blocks::SIDE_EDGE, area.h - 2.0 * blocks::SIDE_EDGE)
    };
    let right = clamp_to_box(
        Rect::new(play.right() + gap, top, side, height),
        area,
        blocks::SIDE_EDGE,
    );
    if right.x < play.right() - EPSILON {
        return None;
    }
    let health = Rect::new(right.x, right.y, side, health_height);
    let legend = Rect::new(right.x, right.bottom() - legend_height, side, legend_height);
    let inventory_y = health.bottom() + column_gap;
    let inventory = Rect::new(
        right.x,
        inventory_y,
        side,
        legend.y - column_gap - inventory_y,
    );
    if inventory.h < inventory_min - EPSILON {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::TvRails, fog, play, view);
    parts.scale = Some(tv_rails::SCALE);
    let regions = &mut parts.rects;
    regions.side_columns = vec![right];
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.legend = Some(legend);
    Some(parts)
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
        blocks::SIDE_EDGE,
    );
    let (title, health, inventory) = stack_column(column, true, true);
    if inventory.h < two_columns::MIN_INVENTORY - EPSILON {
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
    use three_columns::{BADGE_ROOM, BUTTON_GAP, BUTTONS, GAP, LEFT, LEGEND_HEIGHT, RIGHT};
    let area = space.content;
    let width_limit = fog_limit(area.w - LEFT - RIGHT - 2.0 * GAP, tile_pt);
    let fog = landscape_fog(tile_pt, area.h, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let free = area.w - 2.0 * blocks::SIDE_EDGE - play_size - 2.0 * GAP - RIGHT;
    let left_w = if free >= TitleLook::bar_width() - EPSILON {
        LEFT.max(TitleLook::bar_width())
    } else {
        LEFT
    };
    let x = area.x + (area.w - left_w - GAP - play_size - GAP - RIGHT) / 2.0 + left_w + GAP;
    let (play, view) = place_play(
        x,
        area.y + (area.h - play_size) / 2.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    let left_column = clamp_to_box(
        Rect::new(x - GAP - left_w, play.y, left_w, play_size),
        area,
        blocks::SIDE_EDGE,
    );
    let right_column = clamp_to_box(
        Rect::new(x + play_size + GAP, play.y, RIGHT, play_size),
        area,
        blocks::SIDE_EDGE,
    );
    let (_, health, inventory) = stack_column(right_column, false, true);
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT - EPSILON {
        return None;
    }
    let title = Rect::new(
        left_column.x,
        left_column.y,
        left_w,
        column_title_height(left_w),
    );
    let buttons_y = title.bottom() + blocks::COLUMN_GAP;
    let buttons_x = left_column.x + (left_w - 2.0 * BUTTONS - BUTTON_GAP) / 2.0;
    let map = Rect::new(buttons_x, buttons_y, BUTTONS, BUTTONS);
    let journal = Rect::new(map.right() + BUTTON_GAP, buttons_y, BUTTONS, BUTTONS);
    let legend_y = map.bottom() + BADGE_ROOM + blocks::COLUMN_GAP;
    let legend = Rect::new(
        left_column.x,
        legend_y,
        left_w,
        left_column.bottom() - legend_y,
    );
    if legend.h < LEGEND_HEIGHT - EPSILON {
        return None;
    }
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

/// Three columns for short and narrow screens (844 × 390, 692 × 384). The left column has
/// the title, the Map and Journal buttons under it, and the legend. The right column has the
/// health and weapon (on one row, or on two rows in a narrow column), and the inventory.
fn narrow_three_columns(tile_pt: f64, space: Space) -> Option<Parts> {
    use narrow_three_columns::{
        BUTTON_GAP, EDGE, GAP, HEALTH_LINE_FROM, LEFT_MAX, LEFT_MIN, LEGEND_MIN_HEIGHT,
        LEGEND_ROOM, MAX_BUTTONS, MIN_BUTTONS, RIGHT_MIN,
    };
    let area = space.content;
    let width_limit = fog_limit(
        area.w - 2.0 * EDGE - 2.0 * GAP - LEFT_MIN - RIGHT_MIN,
        tile_pt,
    );
    let fog = landscape_fog(tile_pt, area.h, width_limit)?;
    let play_size = VIEW * tile_pt + 2.0 * fog;
    let sides = area.w - 2.0 * EDGE - 2.0 * GAP - play_size;
    let left_w = LEFT_MAX.min(sides - RIGHT_MIN);
    if left_w < LEFT_MIN - EPSILON {
        return None;
    }
    let right_w = sides - left_w;
    let x = area.x + EDGE + left_w + GAP;
    let (play, view) = place_play(
        x,
        area.y + (area.h - play_size) / 2.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    let (top, bottom) = (area.y + EDGE, area.bottom() - EDGE);
    let left = Rect::new(area.x + EDGE, top, left_w, bottom - top);
    let right = Rect::new(x + play_size + GAP, top, right_w, bottom - top);
    let title = Rect::new(left.x, top, left_w, TitleLook::Medium.height(left_w));
    let health_h = if right_w < HEALTH_LINE_FROM {
        phone_landscape::HEALTH_HEIGHT
    } else {
        blocks::HEALTH_LINE_HEIGHT
    };
    let health = Rect::new(right.x, top, right_w, health_h);
    let inventory_y = health.bottom() + GAP;
    let inventory = Rect::new(right.x, inventory_y, right_w, bottom - inventory_y);
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT - EPSILON {
        return None;
    }
    let buttons_y = title.bottom() + GAP;
    let side = min_of(&[
        MAX_BUTTONS,
        (left_w - BUTTON_GAP) / 2.0,
        bottom - LEGEND_ROOM - GAP - three_columns::BADGE_ROOM - buttons_y,
    ]);
    if side < MIN_BUTTONS - EPSILON {
        return None;
    }
    let map = Rect::new(
        left.x + (left_w - 2.0 * side - BUTTON_GAP) / 2.0,
        buttons_y,
        side,
        side,
    );
    let journal = Rect::new(map.right() + BUTTON_GAP, buttons_y, side, side);
    let legend_y = map.bottom() + three_columns::BADGE_ROOM + GAP;
    let legend = Rect::new(left.x, legend_y, left_w, bottom - legend_y);
    if legend.h < LEGEND_MIN_HEIGHT - EPSILON {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::ThreeColumns, fog, play, view);
    let regions = &mut parts.rects;
    regions.legend = Some(legend);
    regions.side_columns = vec![left, right];
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

/// Desktop landscape: for each tile size, two columns win when they fit, else three
/// columns, else three narrow columns.
fn desktop_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    two_columns(tile_pt, space)
        .or_else(|| three_columns(tile_pt, space))
        .or_else(|| narrow_three_columns(tile_pt, space))
}

/// The width of the walk hint text ("Or tap a tile to walk to it", `hud::legend`), with a small
/// margin.
const HINT_TEXT_WIDTH: f64 = 156.0;

/// The part of the free room beside the game area that goes between a touch control and the
/// side of the screen: the control is twice as far from the game area as from the side.
const TOUCH_EDGE_SHARE: f64 = 1.0 / 3.0;

/// The gap between a control and the game area: `room` is the space between the game area
/// and the side, and `edge_share` of the free room goes between the control and the side.
fn inner_gap(room: f64, control: f64, edge_share: f64) -> f64 {
    (1.0 - edge_share) * (room - control)
}

/// Moves the Attack group sideways so that `edge_share` of the free room is between Attack
/// and the right side of `area` ([`inner_gap`]); Map and Journal move with it.
fn space_attack(group: AttackGroup, area: Rect, play: Rect, edge_share: f64) -> AttackGroup {
    let reach = group.attack.x - group.map.x;
    // When the room is short, Map and Journal stay off the game area: Attack goes nearer to
    // the side than the rule says.
    let x = (play.right() + inner_gap(area.right() - play.right(), group.attack.w, edge_share))
        .max(play.right() + reach)
        .min(area.right() - group.attack.w);
    let dx = x - group.attack.x;
    let shift = |r: Rect| Rect::new(r.x + dx, r.y, r.w, r.h);
    AttackGroup {
        attack: shift(group.attack),
        map: shift(group.map),
        journal: shift(group.journal),
        top: group.top,
    }
}

/// The walk pad with `edge_share` of the free room between it and the left side of `area`
/// ([`inner_gap`]), as Attack on the right; at the height of Attack (or on its bottom when the pad is bigger), and the walk
/// hint centered over it, as wide as `column` when that fits. Gives (pad, hint).
fn mirror_pad(
    area: Rect,
    play: Rect,
    attack: Rect,
    control: f64,
    column: Rect,
    hint: (f64, f64),
    edge_share: f64,
) -> (Rect, Rect) {
    let (hint_height, hint_gap) = hint;
    let center_x = play.x - inner_gap(play.x - area.x, control, edge_share) - control / 2.0;
    // A pad bigger than Attack has its bottom on the bottom of Attack, so it stays inside.
    let center_y = (attack.y + attack.h / 2.0).min(attack.bottom() - control / 2.0);
    let walk_pad = Rect::new(
        center_x - control / 2.0,
        center_y - control / 2.0,
        control,
        control,
    );
    let hint_w = min_of(&[
        column.w,
        2.0 * (center_x - area.x),
        2.0 * (play.x - center_x),
    ]);
    // Near the left side there is no room for the whole hint centered over the pad: it starts
    // at the side, as near to the middle of the pad as it can be.
    let (hint_x, hint_w) = if hint_w < HINT_TEXT_WIDTH {
        (area.x, HINT_TEXT_WIDTH)
    } else {
        (center_x - hint_w / 2.0, hint_w)
    };
    let walk_hint = Rect::new(
        hint_x,
        walk_pad.y - hint_gap - hint_height,
        hint_w,
        hint_height,
    );
    (walk_pad, walk_hint)
}

/// The sizes of the Attack group of a touch layout.
#[derive(Clone, Copy)]
struct AttackSizes {
    control: f64,
    min_control: f64,
    buttons: f64,
    gap: f64,
}

/// The Attack group of a touch layout.
#[derive(Clone, Copy)]
struct AttackGroup {
    attack: Rect,
    map: Rect,
    journal: Rect,
    /// The top of the highest of the three.
    top: f64,
}

/// Attack at the bottom right of `column` with its bottom at `bottom`, and the Map and
/// Journal buttons on its left, Map over Journal, so that Attack is nearest to the right thumb
/// and the two buttons are near it. Attack can move right up to `right_limit` and get smaller
/// down to `min_control`. Gives `None` when the group does not fit.
fn attack_group(
    column: Rect,
    bottom: f64,
    right_limit: f64,
    sizes: AttackSizes,
) -> Option<AttackGroup> {
    let AttackSizes {
        control,
        min_control,
        buttons,
        gap,
    } = sizes;
    let control = control.min(right_limit - column.x - buttons - gap);
    if control < min_control - EPSILON {
        return None;
    }
    let attack_right = (column.x + buttons + gap + control)
        .max(column.right())
        .min(right_limit);
    let attack = Rect::new(attack_right - control, bottom - control, control, control);
    let stack = 2.0 * buttons + gap;
    let stack_y = (attack.y + (control - stack) / 2.0).min(bottom - stack);
    let x = attack.x - gap - buttons;
    let map = Rect::new(x, stack_y, buttons, buttons);
    let journal = Rect::new(x, map.bottom() + gap, buttons, buttons);
    Some(AttackGroup {
        attack,
        map,
        journal,
        top: attack.y.min(stack_y),
    })
}

/// Touch on a large landscape screen (1440 × 900): the title and the walk pad on the left,
/// the health, the inventory and the Attack group on the right.
fn touch_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    use touch_landscape::{
        BUTTON_GAP, BUTTONS, CONTROL, EDGE, HINT_GAP, HINT_HEIGHT, MIN_GAP, SIDE,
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
    let left = clamp_to_box(
        Rect::new(area.x + EDGE, play.y, SIDE, play_size),
        area,
        EDGE,
    );
    let right = clamp_to_box(
        Rect::new(area.right() - EDGE - SIDE, play.y, SIDE, play_size),
        area,
        EDGE,
    );
    let title = Rect::new(left.x, left.y, SIDE, column_title_height(SIDE));
    let health = Rect::new(right.x, right.y, SIDE, blocks::HEALTH_HEIGHT);
    let group = attack_group(
        right,
        right.bottom(),
        right.right(),
        AttackSizes {
            control: CONTROL,
            min_control: CONTROL,
            buttons: BUTTONS,
            gap: BUTTON_GAP,
        },
    )?;
    let group = space_attack(group, area, play, TOUCH_EDGE_SHARE);
    let (walk_pad, walk_hint) = mirror_pad(
        area,
        play,
        group.attack,
        CONTROL,
        left,
        (HINT_HEIGHT, HINT_GAP),
        TOUCH_EDGE_SHARE,
    );
    if walk_hint.y < title.bottom() + blocks::COLUMN_GAP - EPSILON || walk_pad.right() > play.x {
        return None;
    }
    let inventory_y = health.bottom() + blocks::COLUMN_GAP;
    let inventory = Rect::new(
        right.x,
        inventory_y,
        SIDE,
        group.top - blocks::COLUMN_GAP - inventory_y,
    );
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::TouchLandscape, fog, play, view);
    let regions = &mut parts.rects;
    regions.side_columns = vec![left, right];
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.walk_hint = Some(walk_hint);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(group.attack);
    regions.map_button = Some(group.map);
    regions.journal_button = Some(group.journal);
    Some(parts)
}

/// Touch on a tablet in landscape: the title and the walk pad on the left, the health, the
/// inventory and the Attack group on the right. The pad and the group are [`LIFT`] above the
/// bottom of the columns when that fits.
///
/// [`LIFT`]: tablet_landscape::LIFT
fn tablet_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    tablet_landscape_lifted(tile_pt, space, tablet_landscape::LIFT)
        .or_else(|| tablet_landscape_lifted(tile_pt, space, 0.0))
}

fn tablet_landscape_lifted(tile_pt: f64, space: Space, raise: f64) -> Option<Parts> {
    use tablet_landscape::{
        BUTTONS, COLUMN_GAP, CONTROL, EDGE, GAP, HEALTH_HEIGHT, HINT_HEIGHT, MIN_CONTROL, MIN_SIDE,
    };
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
    let left = clamp_to_box(
        Rect::new(area.x + EDGE, play.y, side, play_size),
        area,
        EDGE,
    );
    let right = clamp_to_box(
        Rect::new(area.right() - EDGE - side, play.y, side, play_size),
        area,
        EDGE,
    );
    let title = Rect::new(left.x, left.y, side, column_title_height(side));
    let health = Rect::new(right.x, right.y, side, HEALTH_HEIGHT);
    let group = attack_group(
        right,
        right.bottom() - raise,
        area.right() - EDGE / 2.0,
        AttackSizes {
            control: CONTROL,
            min_control: MIN_CONTROL,
            buttons: BUTTONS,
            gap: COLUMN_GAP,
        },
    )?;
    let group = space_attack(group, area, play, TOUCH_EDGE_SHARE);
    let (walk_pad, walk_hint) = mirror_pad(
        area,
        play,
        group.attack,
        CONTROL,
        left,
        (HINT_HEIGHT, COLUMN_GAP),
        TOUCH_EDGE_SHARE,
    );
    if walk_hint.y < title.bottom() + COLUMN_GAP - EPSILON || walk_pad.right() > play.x {
        return None;
    }
    let inventory_y = health.bottom() + COLUMN_GAP;
    let inventory = Rect::new(
        right.x,
        inventory_y,
        side,
        group.top - COLUMN_GAP - inventory_y,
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
    regions.attack = Some(group.attack);
    regions.map_button = Some(group.map);
    regions.journal_button = Some(group.journal);
    Some(parts)
}

/// Touch on a phone in landscape: the title, the health and the walk pad on the left, the play
/// area, the inventory and the Attack group on the right. The walk pad and Attack are near the
/// sides ([`phone_landscape::TOUCH_EDGE_SHARE`]). When the parts have the room, the play area
/// is square and as high as the screen, and the left column is as narrow as with a gamepad
/// ([`phone_landscape::PAD_SIDE`]; the user, 2026-12-13); else the play area is in the middle
/// with the fog ring of the other layouts.
fn phone_landscape(tile_pt: f64, space: Space) -> Option<Parts> {
    phone_landscape_with(tile_pt, space, true)
        .or_else(|| phone_landscape_with(tile_pt, space, false))
}

/// The play area of [`phone_landscape`]: as high as the screen with the fog that fills the
/// rest, its left side at `full_height_x` (when given), or centered in the width with the fog
/// ring of the other layouts and its clear view inside the safe area. Gives (fog, play, view).
fn phone_play(
    tile_pt: f64,
    space: Space,
    width_limit: f64,
    full_height_x: Option<f64>,
) -> Option<(f64, Rect, Rect)> {
    let area = space.content;
    let (width, height) = (space.width, space.height);
    if let Some(x) = full_height_x {
        let fog = (height - VIEW * tile_pt) / 2.0;
        if fog < phone_landscape::MIN_FOG - EPSILON {
            return None;
        }
        let (play, view) = place_play(x, 0.0, tile_pt, fog, space.snap, Rounding::Nearest);
        // The clear view can go into the bottom inset only (the bar of the home screen).
        let inside = view.y >= area.y - EPSILON
            && view.x >= area.x - EPSILON
            && view.right() <= area.right() + EPSILON;
        return inside.then_some((fog, play, view));
    }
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
    Some((fog, play, view))
}

/// [`phone_landscape`] with the play area of [`phone_play`].
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the parts, top to bottom"
)]
fn phone_landscape_with(tile_pt: f64, space: Space, full_height: bool) -> Option<Parts> {
    use phone_landscape::{
        BUTTONS, COLUMN_GAP, CONTROL_INSET, EDGE, GAP, HEALTH_HEIGHT, HINT_GAP, HINT_HEIGHT,
        MAX_CONTROL, MIN_CONTROL, MIN_SIDE, PAD_SIDE, SAFE_EDGE, THREE_ITEM_COLUMNS_FROM,
        TOUCH_EDGE_SHARE,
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
    let play_x = full_height.then_some(left_edge + PAD_SIDE + GAP);
    let (fog, play, view) = phone_play(tile_pt, space, width_limit, play_x)?;
    let (left_side, right_side) = if full_height {
        (PAD_SIDE, width - right_edge - play.right() - GAP)
    } else {
        let side = (play.x - left_edge).min(width - right_edge - play.right()) - GAP;
        (side, side)
    };
    if left_side.min(right_side) < MIN_SIDE - EPSILON {
        return None;
    }
    let left = Rect::new(left_edge, top, left_side, bottom - top);
    let right = Rect::new(
        width - right_edge - right_side,
        top,
        right_side,
        bottom - top,
    );
    let title = Rect::new(left.x, top, left_side, TitleLook::Medium.height(left_side));
    let health = Rect::new(
        left.x,
        title.bottom() + COLUMN_GAP,
        left_side,
        HEALTH_HEIGHT,
    );
    // Under the health: the walk hint and the walk pad. With the play area as high as a short
    // screen (956 × 330 in Safari on an iPhone 16 Pro Max), only the pad fits: the hint goes.
    let room = left.bottom() - health.bottom() - COLUMN_GAP;
    let with_hint = !full_height || room - HINT_HEIGHT - HINT_GAP >= MIN_CONTROL - EPSILON;
    let control = min_of(&[
        MAX_CONTROL,
        left_side - CONTROL_INSET,
        if with_hint {
            room - HINT_HEIGHT - HINT_GAP
        } else {
            room
        },
    ]);
    if control < MIN_CONTROL - EPSILON {
        return None;
    }
    let group = attack_group(
        right,
        right.bottom(),
        area.right() - SAFE_EDGE,
        AttackSizes {
            control,
            min_control: MIN_CONTROL,
            buttons: BUTTONS,
            gap: COLUMN_GAP,
        },
    )?;
    let group = space_attack(group, area, play, TOUCH_EDGE_SHARE);
    let (walk_pad, walk_hint) = mirror_pad(
        area,
        play,
        group.attack,
        control,
        left,
        (HINT_HEIGHT, HINT_GAP),
        TOUCH_EDGE_SHARE,
    );
    let below_health = if with_hint { walk_hint.y } else { walk_pad.y };
    if below_health < health.bottom() + COLUMN_GAP - EPSILON || walk_pad.right() > play.x {
        return None;
    }
    let inventory = Rect::new(right.x, top, right_side, group.top - COLUMN_GAP - top);
    if inventory.h < blocks::INVENTORY_MIN_HEIGHT {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::PhoneLandscape, fog, play, view);
    parts.inventory_columns = Some(if right_side >= THREE_ITEM_COLUMNS_FROM {
        3
    } else {
        2
    });
    let regions = &mut parts.rects;
    regions.side_columns = vec![left, right];
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.walk_hint = with_hint.then_some(walk_hint);
    regions.walk_pad = Some(walk_pad);
    regions.attack = Some(group.attack);
    regions.map_button = Some(group.map);
    regions.journal_button = Some(group.journal);
    Some(parts)
}

/// A phone in landscape while a gamepad or keys play (no touch controls; the user,
/// 2026-12-13): a narrow left column (the title, the health, Map and Journal), the play area
/// as high as the screen and square (the largest whole tile multiple; the fog fills the rest),
/// and the inventory in the rest of the width. The play area goes into the safe-area insets;
/// with no touch controls nothing there takes a tap.
fn phone_landscape_pad(tile_pt: f64, space: Space) -> Option<Parts> {
    use phone_landscape::{
        BUTTONS, COLUMN_GAP, EDGE, GAP, HEALTH_HEIGHT, MIN_FOG, MIN_SIDE, PAD_LEGEND_MIN_HEIGHT,
        PAD_SIDE, SAFE_EDGE, THREE_ITEM_COLUMNS_FROM,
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
    let fog = (height - VIEW * tile_pt) / 2.0;
    if fog < MIN_FOG - EPSILON {
        return None;
    }
    let left = Rect::new(left_edge, top, PAD_SIDE, bottom - top);
    let (play, view) = place_play(
        left.right() + GAP,
        0.0,
        tile_pt,
        fog,
        space.snap,
        Rounding::Nearest,
    );
    let right_x = play.right() + GAP;
    let right = Rect::new(right_x, top, width - right_edge - right_x, bottom - top);
    if right.w < MIN_SIDE - EPSILON || right.h < blocks::INVENTORY_MIN_HEIGHT {
        return None;
    }
    let title = Rect::new(left.x, top, PAD_SIDE, TitleLook::Medium.height(PAD_SIDE));
    let health = Rect::new(left.x, title.bottom() + COLUMN_GAP, PAD_SIDE, HEALTH_HEIGHT);
    let map = Rect::new(left.x, bottom - BUTTONS, BUTTONS, BUTTONS);
    let journal = Rect::new(map.right() + COLUMN_GAP, map.y, BUTTONS, BUTTONS);
    if health.bottom() + COLUMN_GAP > map.y + EPSILON {
        return None;
    }
    let mut parts = Parts::new(LayoutKind::PhoneLandscape, fog, play, view);
    parts.inventory_columns = Some(if right.w >= THREE_ITEM_COLUMNS_FROM {
        3
    } else {
        2
    });
    let regions = &mut parts.rects;
    regions.side_columns = vec![left, right];
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(right);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    let legend_y = health.bottom() + COLUMN_GAP;
    let legend_bottom = map.y - three_columns::BADGE_ROOM - COLUMN_GAP;
    regions.legend = (legend_bottom - legend_y >= PAD_LEGEND_MIN_HEIGHT - EPSILON)
        .then(|| Rect::new(left.x, legend_y, PAD_SIDE, legend_bottom - legend_y));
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

/// The tablet portrait (820 × 1180). Under the play area: the title and the health block on
/// the left, the inventory on the right; with touch, the touch controls at the bottom.
fn tablet_portrait(tile_pt: f64, space: Space) -> Option<Parts> {
    use tablet_portrait::{
        BOTTOM, BUTTON_GAP, BUTTONS, BUTTONS_TO_ATTACK, CONTROL, EDGE, GAP, HINT_HEIGHT,
        HINT_WIDTH, ROW_HEIGHT, TITLE_WIDTH, TOP,
    };
    use tablet_portrait_keys::ITEM_COLUMNS;
    if !space.touch {
        return tablet_portrait_keys(tile_pt, space);
    }
    let area = space.content;
    let controls_bottom = controls_bottom(space, BOTTOM);
    let rows = ROW_HEIGHT + GAP + blocks::HEALTH_HEIGHT;
    let below = GAP + rows + GAP + CONTROL;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, controls_bottom - below)?;
    let row_y = play.bottom() + GAP;
    let title = Rect::new(area.x + EDGE, row_y, TITLE_WIDTH, ROW_HEIGHT);
    let health = Rect::new(
        title.x,
        title.bottom() + GAP,
        TITLE_WIDTH,
        blocks::HEALTH_HEIGHT,
    );
    let inventory = Rect::new(
        title.right() + GAP,
        row_y,
        area.right() - EDGE - title.right() - GAP,
        rows,
    );
    if inventory.w <= 0.0 {
        return None;
    }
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
    parts.inventory_columns = Some(ITEM_COLUMNS);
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

/// The tablet portrait for keyboard, mouse and gamepad (820 × 1180). Under the play area: on
/// the left the title, the health and weapon block (two rows) and the legend, on the right
/// the inventory with its prompt line. The Map and Journal buttons are on the corners of the
/// fog.
fn tablet_portrait_keys(tile_pt: f64, space: Space) -> Option<Parts> {
    use tablet_portrait::{BOTTOM, EDGE, GAP, TOP};
    use tablet_portrait_keys::{ITEM_COLUMNS, LEFT, LEGEND_MIN_HEIGHT, MIN_INVENTORY_PART};
    let area = space.content;
    let bottom = controls_bottom(space, BOTTOM);
    let content_w = area.w - 2.0 * EDGE;
    let left_w = LEFT.min(content_w - GAP - MIN_INVENTORY_PART * space.width);
    let title_h = column_title_height(left_w);
    let below = GAP + title_h + GAP + blocks::HEALTH_HEIGHT + GAP + LEGEND_MIN_HEIGHT;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, bottom - below)?;
    let row_y = play.bottom() + GAP;
    let title = Rect::new(area.x + EDGE, row_y, left_w, title_h);
    let health = Rect::new(title.x, title.bottom() + GAP, left_w, blocks::HEALTH_HEIGHT);
    let legend_y = health.bottom() + GAP;
    let legend = Rect::new(title.x, legend_y, left_w, bottom - legend_y);
    let inventory_x = title.right() + GAP;
    let inventory = Rect::new(
        inventory_x,
        row_y,
        area.right() - EDGE - inventory_x,
        bottom - row_y,
    );
    let (map, journal) = corner_buttons(view, tile_pt, fog, area);
    let mut parts = Parts::new(LayoutKind::TabletPortrait, fog, play, view);
    parts.inventory_columns = Some(ITEM_COLUMNS);
    let regions = &mut parts.rects;
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.legend = Some(legend);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

/// The phone portrait for keyboard, mouse and gamepad: the title, the health and weapon
/// line (as high as the title), an inventory of named items in columns with its prompt line,
/// and a short legend at the bottom. The Map button is at the bottom-left corner of the fog,
/// the Journal button at the bottom-right corner.
fn portrait_keys(tile_pt: f64, space: Space) -> Option<Parts> {
    use portrait::{BOTTOM, CONTROLS_EDGE, EDGE, GAP, MIN_GAP, ROW_GAP, TOP};
    use portrait_keys::{INVENTORY_MAX, ITEM_COLUMNS, LEGEND_HEIGHT};
    let area = space.content;
    let bottom = controls_bottom(space, BOTTOM);
    let width = area.w - 2.0 * EDGE;
    let title_h = TitleLook::Bar.height(width);
    let rows = 2.0 * title_h + blocks::INVENTORY_MIN_HEIGHT;
    let below = GAP + rows + 2.0 * ROW_GAP + MIN_GAP + LEGEND_HEIGHT;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, bottom - below)?;
    let title = Rect::new(area.x + EDGE, play.bottom() + GAP, width, title_h);
    let health = Rect::new(title.x, title.bottom() + ROW_GAP, width, title_h);
    let legend = Rect::new(
        area.x + CONTROLS_EDGE,
        bottom - LEGEND_HEIGHT,
        area.w - 2.0 * CONTROLS_EDGE,
        LEGEND_HEIGHT,
    );
    let inventory_y = health.bottom() + ROW_GAP;
    let inventory_h = INVENTORY_MAX.min(legend.y - MIN_GAP - inventory_y);
    let inventory = Rect::new(title.x, inventory_y, width, inventory_h);
    let (_, journal) = corner_buttons(view, tile_pt, fog, area);
    let map_side = journal.w.min(view.x - area.x);
    let map = Rect::new(view.x - map_side, journal.y, map_side, map_side);
    let mut parts = Parts::new(LayoutKind::Portrait, fog, play, view);
    parts.inventory_columns = Some(ITEM_COLUMNS);
    let regions = &mut parts.rects;
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    regions.legend = Some(legend);
    regions.map_button = Some(map);
    regions.journal_button = Some(journal);
    Some(parts)
}

/// The phone portrait (390 × 844). Health and weapon have their own block between the title
/// and the inventory (answer 45), as high as the title. With touch, the selected-item prompt
/// is on its own line above the walk hint, and the two lines are as high as the Map and
/// Journal buttons.
fn portrait(tile_pt: f64, space: Space) -> Option<Parts> {
    use portrait::{
        BOTTOM, BUTTONS, BUTTONS_GAP, CONTROL, CONTROLS_EDGE, EDGE, GAP, INVENTORY_HEIGHT, MIN_GAP,
        TOP, TOUCH_ROW_GAP,
    };
    if !space.touch {
        return portrait_keys(tile_pt, space);
    }
    let area = space.content;
    let controls_bottom = controls_bottom(space, BOTTOM);
    let controls_height = BUTTONS + BUTTONS_GAP + CONTROL;
    let width = area.w - 2.0 * EDGE;
    let title_h = TitleLook::Bar.height(width);
    let rows = 2.0 * title_h + INVENTORY_HEIGHT;
    let below = GAP + rows + 2.0 * TOUCH_ROW_GAP + MIN_GAP + controls_height;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, controls_bottom - below)?;
    // The free space is shared out: the four gaps from the play area to the controls are equal.
    let gap = (controls_bottom - controls_height - play.bottom() - rows) / 4.0;
    let title = Rect::new(area.x + EDGE, play.bottom() + gap, width, title_h);
    let health = Rect::new(title.x, title.bottom() + gap, title.w, title_h);
    let inventory = Rect::new(title.x, health.bottom() + gap, title.w, INVENTORY_HEIGHT);
    let controls = Rect::new(
        area.x + CONTROLS_EDGE,
        controls_bottom - controls_height,
        area.w - 2.0 * CONTROLS_EDGE,
        controls_height,
    );
    let mut parts = Parts::new(LayoutKind::Portrait, fog, play, view);
    if 2.0 * CONTROL > controls.w + EPSILON {
        return None;
    }
    let regions = &mut parts.rects;
    regions.title = Some(title);
    regions.health = Some(health);
    regions.inventory = Some(inventory);
    let walk_pad = Rect::new(controls.x, controls_bottom - CONTROL, CONTROL, CONTROL);
    let attack = Rect::new(controls.right() - CONTROL, walk_pad.y, CONTROL, CONTROL);
    // Map and Journal, and the two hint lines on their left, are in the middle of the free
    // space between the inventory and Attack.
    let buttons_y = inventory.bottom() + (attack.y - inventory.bottom() - BUTTONS) / 2.0;
    let map = Rect::new(attack.x, buttons_y, BUTTONS, BUTTONS);
    // The Map picture has room around it in its rect: the lines go up to the rect.
    let lines_width = map.x - controls.x;
    let item_prompt = Rect::new(controls.x, buttons_y, lines_width, BUTTONS / 2.0);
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
        buttons_y,
        BUTTONS,
        BUTTONS,
    ));
    Some(parts)
}

fn compact_portrait(tile_pt: f64, space: Space) -> Option<Parts> {
    use compact_portrait::{
        BOTTOM, BUTTON_GAP, BUTTONS, CONTROLS_EDGE, EDGE, GAP, INVENTORY_HEIGHT, MAX_CONTROL,
        MIN_CONTROL, MIN_GAP, TOP,
    };
    let area = space.content;
    let title_h = TitleLook::Bar.height(area.w - 2.0 * EDGE);
    let controls_bottom = controls_bottom(space, BOTTOM);
    let control = MAX_CONTROL.min((area.w - 2.0 * CONTROLS_EDGE - BUTTONS - 2.0 * MIN_GAP) / 2.0);
    if control < MIN_CONTROL - EPSILON {
        return None;
    }
    let below = GAP + title_h + GAP + INVENTORY_HEIGHT + MIN_GAP + control;
    let (fog, play, view) = portrait_play(tile_pt, space, TOP, controls_bottom - below)?;
    let title = Rect::new(
        area.x + EDGE,
        play.bottom() + GAP,
        area.w - 2.0 * EDGE,
        title_h,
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
    /// Short touch landscape screens: the tablet layout when it fits, else the phone layout.
    ShortTouchLandscape,
    TabletPortrait,
    Portrait,
    PortraitScaled,
    CompactPortrait,
    TvRails,
}

/// Which builder to use. Desktop landscape picks two or three columns for each tile size.
fn choose_builder(width: f64, height: f64, touch: bool, tv: bool) -> Option<Builder> {
    use kind_rule::{
        PORTRAIT_HEIGHT, PORTRAIT_SCALED_FROM, PORTRAIT_WIDTH, TABLET_LANDSCAPE_HEIGHT,
        TABLET_PORTRAIT_WIDTH, TOUCH_LANDSCAPE_HEIGHT, TOUCH_LANDSCAPE_WIDTH,
    };
    let (w, h) = (width, height);
    if tv && w > h {
        return Some(Builder::TvRails);
    }
    if !touch && w > h {
        if w < SMALLEST_LANDSCAPE.w || h < SMALLEST_LANDSCAPE.h {
            return None;
        }
        return Some(Builder::DesktopLandscape);
    }
    if touch && w > h {
        if w >= TOUCH_LANDSCAPE_WIDTH && h >= TOUCH_LANDSCAPE_HEIGHT {
            return Some(Builder::TouchLandscape);
        }
        return Some(if h >= TABLET_LANDSCAPE_HEIGHT {
            Builder::TabletLandscape
        } else {
            Builder::ShortTouchLandscape
        });
    }
    if touch && w >= TABLET_PORTRAIT_WIDTH {
        return Some(Builder::TabletPortrait);
    }
    if w >= PORTRAIT_WIDTH && h >= PORTRAIT_HEIGHT {
        return Some(if w >= TABLET_PORTRAIT_WIDTH {
            Builder::TabletPortrait
        } else {
            Builder::Portrait
        });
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

/// The Options popup when it fits in `viewport`, else the bottom sheet.
fn options_popup(viewport: &Viewport) -> OptionsPopup {
    if viewport.width >= OPTIONS_POPUP_FITS.w && viewport.height >= OPTIONS_POPUP_FITS.h {
        OptionsPopup::Centered
    } else {
        OptionsPopup::Sheet
    }
}

/// Computes the layout for a viewport.
///
/// The JS version threw an error for a size or a DPR that is not greater than 0. This
/// version gives a [`LayoutKind::NotSupported`] layout for those, and for sizes that are not
/// finite: a host can have a window of 0 × 0 (for example when it is minimized).
#[must_use]
pub fn compute_layout(viewport: Viewport) -> Layout {
    let options_popup = options_popup(&viewport);
    let valid = [viewport.width, viewport.height, viewport.dpr]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0);
    if !valid {
        return not_supported(viewport, options_popup);
    }
    let Some(builder) =
        choose_builder(viewport.width, viewport.height, viewport.touch, viewport.tv)
    else {
        return not_supported(viewport, options_popup);
    };
    first_fit(viewport, options_popup, |tile, space| match builder {
        Builder::DesktopLandscape => desktop_landscape(tile, space),
        Builder::TouchLandscape => touch_landscape(tile, space),
        Builder::TabletLandscape => tablet_landscape(tile, space),
        Builder::ShortTouchLandscape => {
            tablet_landscape(tile, space).or_else(|| phone_landscape(tile, space))
        }
        Builder::TabletPortrait => tablet_portrait(tile, space),
        Builder::Portrait => portrait(tile, space),
        Builder::PortraitScaled => portrait_scaled(tile, &viewport),
        Builder::CompactPortrait => compact_portrait(tile, space),
        Builder::TvRails => tv_rails(tile, space),
    })
}

/// The layout of a phone in landscape while a gamepad or keys play
/// ([`phone_landscape_pad`]); not supported when the viewport is no such phone or the parts
/// do not fit. The UI then uses the touch layout with no touch controls
/// ([`Layout::hide_touch_controls`]).
#[must_use]
pub fn phone_pad_layout(viewport: Viewport) -> Layout {
    let options_popup = options_popup(&viewport);
    let phone = viewport.width > viewport.height
        && viewport.height < kind_rule::TABLET_LANDSCAPE_HEIGHT
        && [viewport.width, viewport.height, viewport.dpr]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0);
    if !phone {
        return not_supported(viewport, options_popup);
    }
    first_fit(viewport, options_popup, phone_landscape_pad)
}

/// The layout of the largest tile multiple for which `build` gives the parts.
fn first_fit(
    viewport: Viewport,
    options_popup: OptionsPopup,
    build: impl Fn(f64, Space) -> Option<Parts>,
) -> Layout {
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
        let Some(parts) = build(tile, space) else {
            continue;
        };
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

#[cfg(test)]
mod phone_pad_tests {
    use super::*;

    /// An iPhone 16 Pro Max in landscape (956 × 400 points with the bars of Safari; the
    /// insets are a guess): with a gamepad the play area is square and as high as the screen,
    /// with the largest whole tile multiple, and the inventory is as high as its column.
    #[test]
    fn with_a_gamepad_a_phone_shows_a_square_play_area_of_full_height() {
        let viewport = Viewport::new(956.0, 400.0, 3.0).with_safe_area(Insets {
            top: 0.0,
            right: 62.0,
            bottom: 21.0,
            left: 62.0,
        });
        let layout = phone_pad_layout(viewport);
        assert_eq!(layout.tile.map(|tile| tile.device), Some(128));
        let rects = &layout.rects;
        let play = rects.play.unwrap();
        assert_eq!((play.y, play.w, play.h), (0.0, 400.0, 400.0));
        assert_eq!(rects.side_columns[0].w, phone_landscape::PAD_SIDE);
        assert_eq!(rects.inventory.unwrap().h, rects.side_columns[1].h);
        assert!(rects.walk_pad.is_none() && rects.attack.is_none());
        assert!(rects.map_button.is_some() && rects.journal_button.is_some());
        assert!(!phone_pad_layout(Viewport::new(400.0, 800.0, 3.0)).is_supported());
    }

    /// The same phone with touch: the play area is square and as high as the screen, and the
    /// free room between the walk pad (or Attack) and the side is 1/6 of the room beside the
    /// game area, half of the 1/3 of the larger layouts.
    #[test]
    fn with_touch_a_phone_shows_a_square_play_area_and_the_controls_near_the_sides() {
        let viewport = Viewport::new(956.0, 400.0, 3.0)
            .with_safe_area(Insets {
                top: 0.0,
                right: 62.0,
                bottom: 21.0,
                left: 62.0,
            })
            .with_touch(true);
        let layout = compute_layout(viewport);
        assert_eq!(layout.kind, LayoutKind::PhoneLandscape);
        assert_eq!(layout.tile.map(|tile| tile.device), Some(128));
        let rects = &layout.rects;
        let play = rects.play.unwrap();
        assert_eq!((play.y, play.w, play.h), (0.0, 400.0, 400.0));
        let area = viewport.safe_box();
        let (pad, attack) = (rects.walk_pad.unwrap(), rects.attack.unwrap());
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} is not {b}");
        near(pad.x - area.x, (play.x - area.x - pad.w) / 6.0);
        near(
            area.right() - attack.right(),
            (area.right() - play.right() - attack.w) / 6.0,
        );
        let map = rects.map_button.unwrap();
        assert!(map.right() < attack.x && map.x > play.right());
    }

    /// Safari on an iPhone 16 Pro Max in portrait (440 × 796, the `?debug` box): with a
    /// gamepad, the inventory goes down to the bottom of the screen and the item prompt is
    /// under it.
    #[test]
    fn with_a_gamepad_the_portrait_inventory_goes_down_to_the_bottom() {
        let touch = compute_layout(Viewport::new(440.0, 796.0, 3.0).with_touch(true));
        let mut pad = touch.clone();
        pad.hide_touch_controls(false);
        let (before, after) = (touch.rects.inventory.unwrap(), pad.rects.inventory.unwrap());
        let prompt = pad.rects.item_prompt.unwrap();
        assert_eq!(after.y, before.y);
        assert!(
            after.h > 2.0 * before.h,
            "{} is not much taller than {}",
            after.h,
            before.h
        );
        assert!(prompt.y > after.bottom());
        assert!(touch.inventory_mode().row);
        assert!(!pad.inventory_mode().row && pad.inventory_mode().named);
        let edge = portrait::EDGE * pad.scale;
        let legend = pad.rects.legend.expect("a legend at the bottom");
        assert!((796.0 - edge - legend.bottom()).abs() < 1e-6);
        assert!(prompt.bottom() < legend.y);
        let mut keys = touch.clone();
        keys.hide_touch_controls(true);
        assert!(
            keys.rects.legend.unwrap().h > legend.h,
            "the keyboard legend has two lines"
        );
    }

    /// The real viewport of Safari on an iPhone 16 Pro Max in landscape, with its bars (the
    /// `?debug` box, 2026-12-13): the play area is as high as the screen with tiles of 96
    /// device px; the walk hint does not fit over the walk pad, so it is not shown.
    #[test]
    fn in_safari_a_short_phone_screen_keeps_the_full_height_and_drops_the_walk_hint() {
        let viewport = Viewport::new(956.0, 330.0, 3.0)
            .with_safe_area(Insets {
                top: 0.0,
                right: 62.0,
                bottom: 20.0,
                left: 62.0,
            })
            .with_touch(true);
        let layout = compute_layout(viewport);
        assert_eq!(layout.kind, LayoutKind::PhoneLandscape);
        assert_eq!(layout.tile.map(|tile| tile.device), Some(96));
        let rects = &layout.rects;
        let play = rects.play.unwrap();
        assert_eq!((play.y, play.h), (0.0, 330.0));
        assert!(rects.walk_hint.is_none());
        assert_eq!(rects.side_columns[0].w, phone_landscape::PAD_SIDE);
        let (health, pad) = (rects.health.unwrap(), rects.walk_pad.unwrap());
        assert!(pad.y >= health.bottom() && pad.w >= phone_landscape::MIN_CONTROL);
    }
}
