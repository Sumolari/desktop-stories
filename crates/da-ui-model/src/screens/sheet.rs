//! The frame of a dialog or a page (a "sheet"): the dim layer over the game, the dark panel
//! (`.dlg` of the deleted `web/ui/screens/dialogs/dialogs.css`, read it with
//! `git show 43f7f98:web/ui/screens/dialogs/dialogs.css`) and its blocks from top to bottom.
//! It gives the scene items, the hit regions and the accessibility node of the dialog.
//!
//! # API
//!
//! 1. Make a [`SheetCtx`]: the layout, the painter, the placement (popup near the top or
//!    sheet from the bottom), the focused widget and the prompts of the input now.
//! 2. Make a [`Sheet`] ([`Sheet::new`], then change the fields: width, fixed height for a
//!    page, padding, gap, gold border, centered text, close button ✕).
//! 3. Give the [`Block`]s from top to bottom: [`Block::Title`] (with the close button in
//!    its row), [`Block::Kicker`], [`Block::Text`] (wrapped [`Run`]s, see [`text`]),
//!    [`Block::Lines`], [`Block::Note`], [`Block::Choices`] (radio buttons),
//!    [`Block::Buttons`] (a row that wraps, primary or secondary [`Button`]s),
//!    [`Block::Links`], [`Block::Score`], [`Block::Numbers`], [`Block::Slot`] (a fixed
//!    height that the caller fills) and [`Block::Fill`] (the rest of the height of a sheet with a fixed height).
//! 4. [`build`] gives a [`SheetOut`]: `items` (layer, shadow, panel and blocks; put them in
//!    one scene part), `hits` (one region for each enabled control, and one region that
//!    covers the window, so that a click out of the panel does nothing), `node` (role
//!    `Dialog`, modal, with one child for each block), `slots` (the device rect of each
//!    `Slot` and `Fill`, by its key), `focus_order` and `primary`.
//! 5. For a slot: add your items after `items`, your hits to `hits`, and your nodes to
//!    `node.children`. [`parchment`] fills a rect with the paper of the pages.
//!
//! Sizes in [`Sheet`] and in the blocks are CSS px. All output is in device px.
//!
//! The close button shows ✕; with a gamepad it shows the Close prompt and "Back"
//! (`showPrompts` of `dom.js`). The primary button shows the Continue prompt before its
//! label. The focus ring is the `:focus-visible` outline: 2 px gold, 2 px out.

use crate::a11y::{A11yNode, A11yRole};
use crate::dialogs::DialogPlacement;
use crate::hit::HitRegion;
use crate::hud::draw::{
    Ctx, LINE_HEIGHT_EM, PAD_SYMBOL, Text, boxed, hit, inset, round_rect, shadow,
};
use crate::hud::{HudPainter, Symbol};
use crate::input::prompts::PromptSymbol;
use crate::layout::Layout;
use crate::theme::{FontRole, danger, gold, ink, panel, rgba, text as text_color, tracking};
use crate::{
    Backdrop, Dash, DrawItem, FontFamily, GradientStop, IntRect, Layer, LineCap, Paint, PathCmd,
    PointF, Radii, RectF, Rgba, Shape, Stroke, TextLine, TextSpan, TextStyle, WidgetId,
};

mod games;
mod numbers;
mod toggle;
pub use games::GameButton;
pub use numbers::{Number, NumberGroup};
pub use toggle::{ButtonIcon, Toggle};

/// The dark layer over the blurred game behind a dialog: the `--backdrop` color of the JS
/// UI at 45 % (the JS UI had 62 % and no blur). Answer D1, task T1.
pub const BACKDROP: Rgba = Rgba {
    r: 10,
    g: 8,
    b: 6,
    a: 115,
};

/// The standard deviation of the blur behind a dialog, in CSS px (answer D1, task T1).
const BACKDROP_BLUR: f32 = 10.0;

/// The blur and the dark layer over `window` (device px) behind a dialog or the journal;
/// `scale` is the count of device px in a CSS px.
#[must_use]
pub fn backdrop(window: RectF, scale: f32) -> DrawItem {
    DrawItem::Backdrop(Backdrop {
        rect: window.round_out(),
        sigma: BACKDROP_BLUR * scale,
        tint: BACKDROP,
    })
}

/// The color of the dialog texts (`#D8CBB2`).
pub const BODY: Rgba = Rgba::rgb(0xD8, 0xCB, 0xB2);

/// The color of the dark text on gold buttons (`#17130F`).
const ON_GOLD: Rgba = panel::P0;

/// The opacity of a disabled control (`opacity: 0.45`).
const DISABLED_OPACITY: u8 = 115;

/// The CSS `line-height: normal` of Josefin Sans, in em.
const NORMAL_EM: f32 = 1.0;

/// The first id of the nodes of [`Builder::text_id`].
const TEXT_ID_BASE: u64 = 1 << 40;

/// CSS px of a full-width sheet of a hologram out of each side of the screen: more than the
/// widest border.
const SHEET_BLEED: f32 = 3.0;

/// What the sheet needs from the frame.
pub struct SheetCtx<'a> {
    pub layout: &'a Layout,
    pub painter: &'a dyn HudPainter,
    pub placement: DialogPlacement,
    /// The widget with the keyboard focus: it gets the focus ring.
    pub focus: Option<WidgetId>,
    /// The widget under the mouse: it gets the hover look, unless it has the focus.
    pub hover: Option<WidgetId>,
    /// The prompt of Continue (E, Enter, gamepad A) for the primary button; `None` for the
    /// mouse and touch.
    pub continue_prompt: Option<PromptSymbol>,
    /// With a gamepad only: the prompt of Close. The close button then reads "Back", and
    /// a Cancel button ([`PadKey::Back`]) shows it.
    pub back_prompt: Option<PromptSymbol>,
    /// With a gamepad only: the prompt of the second button ([`PadKey::Second`]): X, or
    /// Play/Pause on the Siri Remote (answer D3).
    pub second_prompt: Option<PromptSymbol>,
    /// The focus look of tvOS: the focused control lifts in place of the focus ring.
    pub focus_look: Option<crate::focus_look::FocusLook>,
    /// The window is a hologram ([`crate::hologram`]): the screen is painted with
    /// [`crate::hologram::paint_dialog`].
    pub hologram: bool,
}

impl SheetCtx<'_> {
    /// The sheet units for each CSS px: the layout scale on tvOS (a screen far from the
    /// player), else 1.
    fn on_tv(&self) -> bool {
        self.layout.kind == crate::layout::LayoutKind::TvRails
    }

    pub(crate) fn units(&self) -> f32 {
        units(self.layout)
    }

    pub(crate) fn draw(&self) -> Ctx<'_> {
        let dpr = self.layout.viewport.dpr;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a device pixel ratio fits in f32"
        )]
        let s = dpr as f32 * self.units();
        Ctx {
            layout: self.layout,
            dpr,
            s,
            painter: self.painter,
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a scale fits in f32")]
fn units(layout: &Layout) -> f32 {
    if layout.kind == crate::layout::LayoutKind::TvRails {
        layout.scale as f32
    } else {
        1.0
    }
}

/// The device px for each CSS px of a sheet.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a device pixel ratio fits in f32"
)]
pub fn unit(layout: &Layout) -> f32 {
    layout.viewport.dpr as f32 * units(layout)
}

/// The close button ✕ of a sheet.
#[derive(Clone, Copy, Debug)]
pub struct Close<'a> {
    pub id: WidgetId,
    /// The accessible name (`aria-label`).
    pub label: &'a str,
}

/// The frame of one dialog.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one separate part of the look"
)]
pub struct Sheet<'a> {
    /// The id of the dialog node and of the layer hit region.
    pub id: WidgetId,
    /// The accessible name of the dialog.
    pub label: &'a str,
    pub role: A11yRole,
    /// The width of the popup, at most (CSS px). A sheet from the bottom is 600 px wide, or
    /// this width when it is larger (both at most the window width).
    pub width: f32,
    /// A page: the panel takes this height at most, and [`Block::Fill`] takes the rest.
    /// `None`: the height of the blocks.
    pub height: Option<f32>,
    pub padding: f32,
    /// The space between blocks.
    pub gap: f32,
    /// Story complete: a 2 px gold border.
    pub gold_border: bool,
    /// A warning (the hero is dead, a delete): a hologram is red.
    pub warning: bool,
    /// Story complete: the blocks are centered.
    pub centered: bool,
    pub close: Option<Close<'a>>,
    /// The z of the hit regions: above the HUD (the HUD uses less than 100).
    pub z: i32,
    /// A popup only: the button that opened it, in device px. When the popup fits under
    /// it, the popup is a popover: its top right corner is under the right side of the
    /// button ([`ANCHOR_GAP`]), or else its top left corner under the left side. Else the
    /// popup is centered.
    pub anchor: Option<RectF>,
    /// Items over the blur and under the panel: the button of [`Sheet::anchor`].
    pub above_backdrop: &'a [DrawItem],
    /// A popup only: it shows in the middle of the window, as a question over a sheet.
    pub middle: bool,
}

/// The gap between the anchor button and its popover, in CSS px: the chevron takes most of
/// it.
const ANCHOR_GAP: f32 = 10.0;
/// The chevron on the top edge of a popover that points to its button: its height and the
/// half of its width, in CSS px.
const CHEVRON_HEIGHT: f32 = 8.0;
const CHEVRON_HALF_WIDTH: f32 = 10.0;
/// The space that a popover keeps from the edges of the window, in CSS px.
const ANCHOR_MARGIN: f32 = 16.0;
/// A popover needs at least this height under its button, in CSS px; else the popup is
/// centered.
const ANCHOR_MIN_HEIGHT: f32 = 400.0;

impl<'a> Sheet<'a> {
    /// A dialog with the defaults of `.dlg`: 400 px wide, padding 28, gap 20.
    #[must_use]
    pub const fn new(id: WidgetId, label: &'a str) -> Self {
        Self {
            id,
            label,
            role: A11yRole::Dialog,
            width: 400.0,
            height: None,
            padding: 28.0,
            gap: 20.0,
            gold_border: false,
            warning: false,
            centered: false,
            close: None,
            z: 1000,
            anchor: None,
            above_backdrop: &[],
            middle: false,
        }
    }
}

/// A part of a text: `strong` shows it bold and lighter.
#[derive(Clone, Copy, Debug)]
pub struct Run<'a> {
    pub text: &'a str,
    pub strong: bool,
}

/// A text with one plain run.
#[must_use]
pub fn text(words: &str) -> Block<'_> {
    Block::Text(vec![Run {
        text: words,
        strong: false,
    }])
}

/// A field of digits of [`Block::Field`] (the seed of New game).
#[derive(Clone, Copy, Debug)]
pub struct Field<'a> {
    pub id: WidgetId,
    /// The legend in capitals over the box, and the accessible name.
    pub legend: &'a str,
    pub value: &'a str,
    /// The text that shows when `value` is empty.
    pub empty: &'a str,
    /// A note under the box (empty: none).
    pub note: &'a str,
    /// The block cursor shows on the next empty slot.
    pub cursor: bool,
    /// The field has the focus: a dark layer covers the screen, and the legend and the box
    /// show over it.
    pub spotlight: bool,
    /// The digits are not a valid value (a seed larger than the largest): they show red.
    pub warning: bool,
}

/// The count of slots of [`Block::Field`]: the digits of the largest seed.
pub const SEED_SLOTS: usize = 10;

/// The height of the box of [`Block::Field`] (CSS px).
const FIELD_HEIGHT: f32 = 48.0;
/// The size of the value of [`Block::Field`] (CSS px).
const FIELD_TEXT: f32 = 20.0;

/// One radio button of [`Block::Choices`].
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    pub id: WidgetId,
    pub name: &'a str,
    pub note: &'a str,
    pub checked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Gold, bold, takes the free width of its row.
    Primary,
    /// A border only.
    Secondary,
}

#[derive(Clone, Copy, Debug)]
pub struct Button<'a> {
    pub id: WidgetId,
    pub label: &'a str,
    pub kind: ButtonKind,
    /// A secondary button that takes free width too (Story complete, Game over).
    pub grow: bool,
    pub disabled: bool,
    /// The gamepad button of a secondary button, whose prompt it shows (answer D3).
    pub pad: Option<PadKey>,
    /// The button does something that cannot be undone: red.
    pub danger: bool,
    /// Shows before the label of a primary button. In a secondary button, it shows in place of
    /// the label, which is then only the accessible name.
    pub icon: Option<ButtonIcon>,
}

/// The gamepad button of a secondary button (answer D3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKey {
    /// B, or Back on the Siri Remote: Cancel.
    Back,
    /// X, or Play/Pause on the Siri Remote: the second answer of a dialog with no Cancel.
    Second,
}

impl<'a> Button<'a> {
    #[must_use]
    pub const fn primary(id: WidgetId, label: &'a str) -> Self {
        Self {
            id,
            label,
            kind: ButtonKind::Primary,
            grow: true,
            disabled: false,
            pad: None,
            danger: false,
            icon: None,
        }
    }

    #[must_use]
    pub const fn secondary(id: WidgetId, label: &'a str) -> Self {
        Self {
            id,
            label,
            kind: ButtonKind::Secondary,
            grow: false,
            disabled: false,
            pad: None,
            danger: false,
            icon: None,
        }
    }

    #[must_use]
    pub const fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    #[must_use]
    pub const fn icon(mut self, icon: ButtonIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    #[must_use]
    pub const fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub const fn pad(mut self, key: PadKey) -> Self {
        self.pad = Some(key);
        self
    }
}

/// A gold text link, with its keys after it on the same line (the menu keys of a command,
/// or a gamepad button).
#[derive(Clone, Debug)]
pub struct Link<'a> {
    pub id: WidgetId,
    pub label: &'a str,
    pub keys: Vec<Symbol>,
    pub disabled: bool,
}

/// One block of a sheet.
#[derive(Clone, Debug)]
pub enum Block<'a> {
    /// The title (capitals, `size` CSS px). The close button of the sheet shows in its row.
    Title {
        text: &'a str,
        size: f32,
        color: Rgba,
    },
    /// A small gold label in capitals over the title.
    Kicker(&'a str),
    /// A paragraph, 16 px, line height 1.5, wrapped.
    Text(Vec<Run<'a>>),
    /// Lines of a message, each one wrapped, `gap` CSS px between them. An empty line
    /// keeps its height.
    Lines {
        lines: &'a [String],
        gap: f32,
    },
    /// A note in a dashed box, 14 px.
    Note(&'a str),
    /// Radio buttons under a legend in capitals. With `row`, side by side in one row and
    /// without their notes (the notes stay in the accessibility nodes).
    Choices {
        legend: &'a str,
        choices: Vec<Choice<'a>>,
        row: bool,
    },
    /// The choice of a game as cards with a large icon, under a legend in capitals.
    GameCards {
        legend: &'a str,
        games: [GameButton<'a>; 2],
    },
    /// The choice of a game as a switch, lower than the cards. `legend` is only the
    /// accessible name.
    GameSwitch {
        legend: &'a str,
        games: [GameButton<'a>; 2],
    },
    /// A title of `size` CSS px with the switch at its right.
    TitleSwitch {
        text: &'a str,
        size: f32,
        legend: &'a str,
        games: [GameButton<'a>; 2],
    },
    /// Two stacks of blocks side by side, each one half of the width less
    /// [`COLUMN_GAP`].
    Columns(Vec<Block<'a>>, Vec<Block<'a>>),
    /// A field of digits under a legend in capitals, with a note under it.
    Field(Field<'a>),
    Buttons(Vec<Button<'a>>),
    Toggle(Toggle<'a>),
    /// Links in a row, over a line.
    Links(Vec<Link<'a>>),
    /// A large gold number with a note under it.
    Score {
        value: &'a str,
        note: &'a str,
    },
    Numbers([NumberGroup<'a>; 2]),
    /// A space of `height` CSS px for the caller.
    Slot {
        key: u32,
        height: f32,
    },
    /// The rest of the height of a sheet with a fixed height.
    Fill {
        key: u32,
    },
}

/// The result of [`build`].
#[derive(Clone, Debug, Default)]
pub struct SheetOut {
    /// The panel in device px.
    pub panel: RectF,
    pub items: Vec<DrawItem>,
    pub hits: Vec<HitRegion>,
    /// The dialog node; `None` only from [`SheetOut::default`].
    pub node: Option<A11yNode>,
    /// The rect of each [`Block::Slot`] and [`Block::Fill`], by its key.
    pub slots: Vec<(u32, RectF)>,
    /// The controls in the order of the Tab key.
    pub focus_order: Vec<WidgetId>,
    /// The primary button: it gets the focus first for keyboard and gamepad players.
    pub primary: Option<WidgetId>,
    /// The scroll of a list in the sheet (the Items list).
    pub list: Option<ListScroll>,
    /// The field in the spotlight, when one is.
    pub spotlight: Option<Spotlight>,
    /// The ids of the model pictures that the sheet shows (the save thumbnails).
    pub pictures: Vec<u32>,
    /// The pictures of the app icons that the sheet shows.
    pub icons: Vec<super::dialog_view::icon_choice::IconPicture>,
    /// The places of the app icons, for the moves of the focus.
    pub icon_places: Vec<(WidgetId, RectF)>,
}

/// A field in the spotlight ([`Field::spotlight`]), in device px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spotlight {
    /// The box of the field.
    pub field: RectF,
    /// The window under the dark layer.
    pub window: RectF,
}

/// The scroll of a list in a sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListScroll {
    /// The list view in device px.
    pub view: RectF,
    /// The scroll and its largest value, in CSS px of the sheet.
    pub offset: f32,
    pub max: f32,
    /// Device px for each CSS px of the sheet.
    pub px: f32,
    /// The scroll bar, when the list scrolls.
    pub bar: Option<crate::screens::help::BarPlace>,
}

impl SheetOut {
    /// The rect of the slot `key`.
    #[must_use]
    pub fn slot(&self, key: u32) -> Option<RectF> {
        self.slots
            .iter()
            .find(|(slot, _)| *slot == key)
            .map(|&(_, rect)| rect)
    }

    /// The device bounds of the panel, for a scene part.
    #[must_use]
    pub fn bounds(&self) -> IntRect {
        self.panel.round_out()
    }
}

/// Fills `rect` (device px) with the parchment of the pages (`.parchment` with
/// `border-radius: 6px`, as `.help-paper`), or with the dark glass of a `hologram`. `s` is
/// device px for each CSS px.
pub fn parchment(items: &mut Vec<DrawItem>, rect: RectF, s: f32, hologram: bool) {
    if hologram {
        let border = Some((s, panel::LINE));
        items.extend(boxed(rect, 6.0 * s, Paint::Solid(panel::P1), border));
        return;
    }
    let shape = round_rect(rect, 6.0 * s);
    crate::hud::bubble::paper_fill(items, &shape, rect, s);
}

/// The panel, its layer and its blocks.
#[must_use]
pub fn build(ctx: &SheetCtx<'_>, sheet: &Sheet<'_>, blocks: &[Block<'_>]) -> SheetOut {
    let draw = ctx.draw();
    let mut b = Builder {
        ctx,
        draw: &draw,
        sheet,
        out: SheetOut::default(),
        children: Vec::new(),
        focus_index: 0,
        ring: gold::LIGHT,
        plate: false,
        gap: sheet.gap,
        late: Vec::new(),
    };
    b.build(blocks);
    b.out
}

/// The width in CSS px that `buttons` need in one row.
#[must_use]
pub fn buttons_width(ctx: &SheetCtx<'_>, sheet: &Sheet<'_>, buttons: &[Button<'_>]) -> f32 {
    let draw = ctx.draw();
    let b = Builder {
        ctx,
        draw: &draw,
        sheet,
        out: SheetOut::default(),
        children: Vec::new(),
        focus_index: 0,
        ring: gold::LIGHT,
        plate: false,
        gap: sheet.gap,
        late: Vec::new(),
    };
    buttons
        .iter()
        .map(|button| b.button_width(button, BUTTON_LABEL))
        .sum::<f32>()
        + 10.0 * gaps(buttons.len())
}

/// Whether the names of `links` fit with their keys in one row of `width` CSS px.
#[must_use]
pub fn links_fit(ctx: &SheetCtx<'_>, links: &[Link<'_>], width: f32) -> bool {
    let draw = ctx.draw();
    let column = (width - 16.0 * gaps(links.len())) / count_f32(links.len()).max(1.0);
    links.iter().all(|link| {
        let keys = if link.keys.is_empty() {
            0.0
        } else {
            draw.symbols_width(&link.keys, 4.0) / draw.s + 8.0
        };
        let label = Text::new(&draw, link.label, FontRole::Ui, 15.0, gold::GOLD);
        draw.text_width(&label) / draw.s + keys <= column
    })
}

/// The width of the panel of `sheet` in CSS px.
#[must_use]
pub fn panel_width(ctx: &SheetCtx<'_>, sheet: &Sheet<'_>) -> f32 {
    let draw = ctx.draw();
    let b = Builder {
        ctx,
        draw: &draw,
        sheet,
        out: SheetOut::default(),
        children: Vec::new(),
        focus_index: 0,
        ring: gold::LIGHT,
        plate: false,
        gap: sheet.gap,
        late: Vec::new(),
    };
    b.frame().width
}

/// Whether `blocks` fit in the panel of `sheet` with no cut.
#[must_use]
pub fn fits(ctx: &SheetCtx<'_>, sheet: &Sheet<'_>, blocks: &[Block<'_>]) -> bool {
    let draw = ctx.draw();
    let mut b = Builder {
        ctx,
        draw: &draw,
        sheet,
        out: SheetOut::default(),
        children: Vec::new(),
        focus_index: 0,
        ring: gold::LIGHT,
        plate: false,
        gap: sheet.gap,
        late: Vec::new(),
    };
    let frame = b.frame();
    b.gap = frame.gap;
    let inner = Builder::content_width(&frame);
    let content = b.stack_height(blocks, inner);
    content + frame.pad_top + frame.pad_bottom <= frame.max_height
}

struct Builder<'c, 'a> {
    ctx: &'c SheetCtx<'a>,
    draw: &'c Ctx<'c>,
    sheet: &'c Sheet<'c>,
    out: SheetOut,
    children: Vec<A11yNode>,
    focus_index: u32,
    /// The color of the focus ring of the next control.
    ring: Rgba,
    /// The next control is a tab of a hologram: its rect is that of the plate
    /// ([`crate::hologram::plate`]).
    plate: bool,
    /// The space between blocks of the placement, in CSS px.
    gap: f32,
    /// The items of a field in the spotlight: they show over a dark layer, after the panel.
    late: Vec<DrawItem>,
}

/// The place of the panel in CSS px, and the paddings and gap of the placement.
struct Frame {
    x: f32,
    y: f32,
    width: f32,
    max_height: f32,
    pad_top: f32,
    pad_side: f32,
    pad_bottom: f32,
    gap: f32,
    sheet: bool,
    /// A popover: the x of the center of its button, in CSS px (see [`CHEVRON_HEIGHT`]).
    chevron_x: Option<f32>,
}

impl Builder<'_, '_> {
    fn s(&self) -> f32 {
        self.draw.s
    }

    fn px(&self, css: f32) -> f32 {
        css * self.s()
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "screen coordinates fit in f32"
    )]
    fn frame(&self) -> Frame {
        let viewport = &self.ctx.layout.viewport;
        let z = self.ctx.units();
        let (vw, vh) = (viewport.width as f32 / z, viewport.height as f32 / z);
        let safe = viewport.safe_area;
        match self.ctx.placement {
            DialogPlacement::Popup => {
                let width = self.sheet.width.min(vw - 32.0).max(0.0);
                if let Some(frame) = self.anchored(width, vh) {
                    return frame;
                }
                let top = 48.0_f32.max(0.07 * vh);
                Frame {
                    x: (vw - width) / 2.0,
                    y: top,
                    width,
                    max_height: (vh - top - 16.0).max(0.0),
                    pad_top: self.sheet.padding,
                    pad_side: self.sheet.padding,
                    pad_bottom: self.sheet.padding,
                    gap: self.sheet.gap,
                    sheet: false,
                    chevron_x: None,
                }
            }
            DialogPlacement::Sheet => {
                let width = if self.sheet.height.is_some() {
                    vw
                } else {
                    vw.min(self.sheet.width.max(600.0))
                };
                let side = 20.0_f32.max(safe.left.max(safe.right) as f32 / z);
                // A sheet as wide as the screen shows no side borders: they cannot go on under
                // the bars of a browser, as the panel color does (the page color). A hologram
                // puts them just out of the screen. The other sheets have round corners, which
                // must show in full: they draw only the top of the border.
                let bleed = if width >= vw && self.ctx.hologram {
                    SHEET_BLEED
                } else {
                    0.0
                };
                Frame {
                    x: (vw - width) / 2.0 - bleed,
                    y: 12.0,
                    width: width + 2.0 * bleed,
                    max_height: (vh - 12.0).max(0.0),
                    pad_top: if self.sheet.height.is_some() {
                        14.0
                    } else {
                        24.0
                    },
                    pad_side: side + bleed,
                    pad_bottom: 20.0 + safe.bottom as f32 / z,
                    gap: self.sheet.gap.min(16.0),
                    sheet: true,
                    chevron_x: None,
                }
            }
        }
    }

    /// The frame of a popover under [`Sheet::anchor`], when it fits. None on tvOS: the
    /// popovers show at the center of the screen there (the user, 2026-12-22).
    fn anchored(&self, width: f32, vh: f32) -> Option<Frame> {
        if self.ctx.on_tv() {
            return None;
        }
        let anchor = self.sheet.anchor?;
        let s = self.s();
        #[expect(clippy::cast_possible_truncation, reason = "screen sizes fit in f32")]
        let vw = self.ctx.layout.viewport.width as f32 / self.ctx.units();
        let left = anchor.x / s;
        let right = (anchor.x + anchor.width) / s;
        let top = (anchor.y + anchor.height) / s + ANCHOR_GAP;
        let x = [right - width, left]
            .into_iter()
            .find(|&x| x >= ANCHOR_MARGIN && x + width <= vw - ANCHOR_MARGIN)?;
        let max_height = vh - top - ANCHOR_MARGIN;
        (max_height >= ANCHOR_MIN_HEIGHT).then_some(Frame {
            x,
            y: top,
            width,
            max_height,
            pad_top: self.sheet.padding,
            pad_side: self.sheet.padding,
            pad_bottom: self.sheet.padding,
            gap: self.sheet.gap,
            sheet: false,
            chevron_x: Some(f32::midpoint(left, right)),
        })
    }

    fn content_width(frame: &Frame) -> f32 {
        (frame.width - 2.0 * frame.pad_side).max(0.0)
    }

    fn build(&mut self, blocks: &[Block<'_>]) {
        let frame = self.frame();
        self.gap = frame.gap;
        let inner = Self::content_width(&frame);
        let heights: Vec<f32> = blocks
            .iter()
            .map(|block| self.height(block, inner))
            .collect();
        let gaps = frame.gap * gaps(blocks.len());
        let fixed: f32 = heights.iter().sum::<f32>() + gaps;
        let pads = frame.pad_top + frame.pad_bottom;
        let height = match self.sheet.height {
            Some(page) => page.min(frame.max_height),
            None => (fixed + pads).min(frame.max_height),
        };
        let fills = blocks
            .iter()
            .filter(|block| matches!(block, Block::Fill { .. }))
            .count();
        #[expect(clippy::cast_precision_loss, reason = "a few blocks")]
        let fill_height = if fills == 0 {
            0.0
        } else {
            ((height - pads - fixed) / fills as f32).max(0.0)
        };
        let y = if frame.sheet {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "screen coordinates fit in f32"
            )]
            let vh = self.ctx.layout.viewport.height as f32 / self.ctx.units();
            vh - height
        } else if self.ctx.on_tv() || self.sheet.middle {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "screen coordinates fit in f32"
            )]
            let vh = self.ctx.layout.viewport.height as f32 / self.ctx.units();
            ((vh - height) / 2.0).max(0.0)
        } else {
            frame.y
        };
        let panel_css = RectF::new(frame.x, y, frame.width, height);
        let panel = scale(panel_css, self.s());
        self.out.panel = panel;
        self.frame_items(panel, frame.sheet);
        let hologram = self.ctx.hologram;
        if let Some(x) = frame.chevron_x {
            self.chevron(panel, x * self.s());
        }
        let clip = if hologram {
            Shape::Rect(panel)
        } else {
            round_rect(panel, self.px(20.0))
        };
        self.out.items.push(DrawItem::PushClip(clip));
        let mut top = y + frame.pad_top;
        let left = frame.x + frame.pad_side;
        let has_title = blocks.iter().any(|b| matches!(b, Block::Title { .. }));
        if !has_title {
            self.corner_close(panel_css);
        }
        for (block, &h) in blocks.iter().zip(&heights) {
            let h = if matches!(block, Block::Fill { .. }) {
                fill_height
            } else {
                h
            };
            let rect = RectF::new(left, top, inner, h);
            self.block(block, rect, !has_title);
            top += h + frame.gap;
        }
        self.out.items.push(DrawItem::PopClip);
        if !self.late.is_empty() {
            self.out.items.push(backdrop(self.window(), self.s()));
            self.out.items.append(&mut self.late);
        }
        let node = A11yNode::new(self.sheet.id, self.sheet.role)
            .with_name(self.sheet.label)
            .with_bounds(panel.round_out())
            .with_children(std::mem::take(&mut self.children));
        self.out.node = Some(node);
        let window = self.window();
        self.out
            .hits
            .insert(0, hit(self.sheet.id, window, self.sheet.z, None));
    }

    /// The window in device px.
    fn window(&self) -> RectF {
        let viewport = &self.ctx.layout.viewport;
        let z = self.ctx.units();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "screen coordinates fit in f32"
        )]
        let rect = RectF::new(
            0.0,
            0.0,
            viewport.width as f32 / z,
            viewport.height as f32 / z,
        );
        scale(rect, self.s())
    }

    /// The layer, the shadow and the panel.
    fn frame_items(&mut self, panel: RectF, sheet: bool) {
        let window = self.window();
        self.out.items.push(backdrop(window, self.s()));
        self.out.items.extend_from_slice(self.sheet.above_backdrop);
        if self.ctx.hologram {
            let bottom = crate::hologram::lowest(self.ctx.layout);
            let (red, px) = (self.sheet.warning, self.px(1.0));
            self.out
                .items
                .extend(crate::hologram::dialog_window(panel, bottom, red, px));
            return;
        }
        let radius = self.px(20.0);
        let shape = if sheet {
            Shape::RoundRect {
                rect: panel,
                radii: Radii {
                    top_left: radius,
                    top_right: radius,
                    bottom_right: 0.0,
                    bottom_left: 0.0,
                },
            }
        } else {
            round_rect(panel, radius)
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "panel sizes are small and not negative"
        )]
        let key = 0x5EE7_0000_0000_u64 ^ ((panel.width as u64) << 16) ^ panel.height as u64;
        self.out.items.push(shadow(
            key,
            shape.clone(),
            self.px(20.0),
            self.px(50.0),
            rgba(0, 0, 0, 0.5),
        ));
        self.out.items.push(DrawItem::Fill {
            shape: shape.clone(),
            paint: Paint::Solid(panel::P2),
        });
        let (width, color) = if self.sheet.gold_border {
            (self.px(2.0), gold::GOLD)
        } else {
            (self.px(1.0), panel::LINE_STRONG)
        };
        let border = match shape {
            Shape::RoundRect { rect, radii } => Shape::RoundRect {
                rect: inset(rect, width / 2.0),
                radii: Radii {
                    top_left: (radii.top_left - width / 2.0).max(0.0),
                    top_right: (radii.top_right - width / 2.0).max(0.0),
                    bottom_right: (radii.bottom_right - width / 2.0).max(0.0),
                    bottom_left: (radii.bottom_left - width / 2.0).max(0.0),
                },
            },
            other => other,
        };
        let only_top = sheet && panel.width >= window.width;
        if only_top {
            let top = RectF {
                height: radius,
                ..panel
            };
            self.out.items.push(DrawItem::PushClip(Shape::Rect(top)));
        }
        self.out.items.push(DrawItem::Stroke {
            shape: border,
            stroke: Stroke::new(width, Paint::Solid(color)),
        });
        if only_top {
            self.out.items.push(DrawItem::PopClip);
        }
    }

    /// The chevron of a popover on the top edge of `panel` (device px), with its tip at `x`
    /// (device px) and over the border of the panel: the fill of the panel, and the border
    /// on its two sides.
    fn chevron(&mut self, panel: RectF, x: f32) {
        let half = self.px(CHEVRON_HALF_WIDTH);
        let corner = self.px(20.0) + half;
        let x = x.clamp(
            panel.x + corner,
            (panel.x + panel.width - corner).max(panel.x + corner),
        );
        let border = self.px(1.0);
        if self.ctx.hologram {
            self.out.items.push(DrawItem::Fill {
                shape: Shape::Polygon(vec![
                    PointF::new(x - half, panel.y),
                    PointF::new(x, panel.y - self.px(CHEVRON_HEIGHT)),
                    PointF::new(x + half, panel.y),
                ]),
                paint: Paint::Solid(crate::hologram::chevron_color()),
            });
            return;
        }
        let base = panel.y + border / 2.0;
        let tip = PointF::new(x, panel.y - self.px(CHEVRON_HEIGHT));
        let left = PointF::new(x - half, base);
        let right = PointF::new(x + half, base);
        self.out.items.push(DrawItem::Fill {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(PointF::new(left.x, base + border)),
                PathCmd::LineTo(left),
                PathCmd::LineTo(tip),
                PathCmd::LineTo(right),
                PathCmd::LineTo(PointF::new(right.x, base + border)),
                PathCmd::Close,
            ]),
            paint: Paint::Solid(panel::P2),
        });
        self.out.items.push(DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(left),
                PathCmd::LineTo(tip),
                PathCmd::LineTo(right),
            ]),
            stroke: Stroke::new(border, Paint::Solid(panel::LINE_STRONG)),
        });
    }

    /// The height of a block in CSS px for the content width `width`.
    fn height(&self, block: &Block<'_>, width: f32) -> f32 {
        match block {
            Block::Title { text, size, .. } => {
                let lines = self.title_lines(text, *size, self.title_width(width)).len();
                let height = size * TITLE_LINE_EM * count_f32(lines.max(1));
                if self.sheet.close.is_some() {
                    height.max(44.0)
                } else {
                    height
                }
            }
            Block::Kicker(_) => 13.0 * NORMAL_EM,
            Block::Text(runs) => line_count(&self.wrap_runs(runs, width)) * 16.0 * 1.5,
            Block::Lines { lines, gap } => {
                let width = width - self.message_inset();
                let count: f32 = lines
                    .iter()
                    .map(|line| line_count(&self.wrap_plain(line, width)).max(1.0))
                    .sum();
                count * 16.0 * 1.5 + gap * gaps(lines.len())
            }
            Block::Note(words) => {
                let lines = line_count(&self.wrap_plain_size(words, width - 26.0, 14.0));
                lines * 14.0 * 1.45 + 22.0
            }
            Block::Choices { choices, row, .. } => {
                if *row {
                    13.0 * NORMAL_EM + 8.0 + CHOICE_ROW_HEIGHT
                } else {
                    13.0 * NORMAL_EM
                        + 8.0
                        + CHOICE_HEIGHT * count_f32(choices.len())
                        + 8.0 * gaps(choices.len())
                }
            }
            Block::GameCards { games, .. } => self.game_cards_height(games, width),
            Block::GameSwitch { .. } => Self::game_switch_height(),
            Block::TitleSwitch {
                text, size, games, ..
            } => self.title_switch_height((text, *size), games, width),
            Block::Columns(left, right) => {
                let width = column_width(width);
                self.stack_height(left, width)
                    .max(self.stack_height(right, width))
            }
            Block::Field(field) => {
                let note = if field.note.is_empty() {
                    0.0
                } else {
                    let lines = line_count(&self.wrap_plain_size(field.note, width, 14.0));
                    6.0 + lines * 14.0 * 1.45
                };
                13.0 * NORMAL_EM + 8.0 + FIELD_HEIGHT + note
            }
            Block::Buttons(buttons) => {
                let rows = self.button_rows(buttons, width).0.len();
                48.0 * count_f32(rows) + 10.0 * gaps(rows)
            }
            Block::Toggle(toggle) => self.toggle_height(toggle, width),
            Block::Links(links) => 1.0 + 16.0 + self.link_row(links) + 2.0 * 8.0,
            Block::Score { .. } => 64.0 + 2.0 + 14.0 * NORMAL_EM,
            Block::Numbers(_) => numbers::HEIGHT,
            Block::Slot { height, .. } => *height,
            Block::Fill { .. } => 0.0,
        }
    }

    /// The height of `blocks` one under the other, with the gap of the placement.
    fn stack_height(&self, blocks: &[Block<'_>], width: f32) -> f32 {
        blocks
            .iter()
            .map(|block| self.height(block, width))
            .sum::<f32>()
            + self.gap * gaps(blocks.len())
    }

    /// The right padding of [`Block::Lines`] when the close button is in the corner
    /// (`.dlg-narrow .dlg-message`).
    fn message_inset(&self) -> f32 {
        if self.sheet.close.is_some() {
            44.0
        } else {
            0.0
        }
    }

    fn style(&self, family_role: FontRole, css: f32) -> TextStyle {
        self.draw.style(family_role, css)
    }

    fn ui(&self, css: f32, weight: u16) -> TextStyle {
        TextStyle {
            family: FontFamily::JosefinSans,
            weight,
            size_px: self.px(css),
            letter_spacing_em: 0.0,
        }
    }

    fn wrap_plain(&self, words: &str, width: f32) -> Vec<Vec<Span>> {
        self.wrap_plain_size(words, width, 16.0)
    }

    fn wrap_plain_size(&self, words: &str, width: f32, size: f32) -> Vec<Vec<Span>> {
        let style = self.ui(size, 400);
        wrap(self.ctx.painter, &[(words, style, BODY)], self.px(width))
    }

    fn wrap_runs(&self, runs: &[Run<'_>], width: f32) -> Vec<Vec<Span>> {
        let regular = self.ui(16.0, 400);
        let strong = self.ui(16.0, 700);
        let parts: Vec<(&str, TextStyle, Rgba)> = runs
            .iter()
            .map(|run| {
                if run.strong {
                    (run.text, strong, text_color::LIGHT)
                } else {
                    (run.text, regular, BODY)
                }
            })
            .collect();
        wrap(self.ctx.painter, &parts, self.px(width))
    }

    /// Wrapped lines, each `line_h` CSS px high, from `rect.y`.
    fn lines(&mut self, lines: Vec<Vec<Span>>, rect: RectF, line_h: f32) -> f32 {
        let mut y = rect.y;
        for line in lines {
            let width: f32 = line.iter().map(|span| span.width).sum();
            let x = if self.sheet.centered {
                rect.x + (rect.width - width / self.s()) / 2.0
            } else {
                rect.x
            };
            let size = line
                .first()
                .map_or(16.0, |span| span.style.size_px / self.s());
            let origin = PointF::new(
                self.px(x),
                self.px(y + (line_h - size * LINE_HEIGHT_EM) / 2.0),
            );
            self.out.items.push(DrawItem::Text(TextLine {
                origin,
                spans: line
                    .into_iter()
                    .map(|span| TextSpan {
                        text: span.text,
                        style: span.style,
                        color: span.color,
                        band: None,
                    })
                    .collect(),
                max_width: None,
            }));
            y += line_h;
        }
        y
    }

    /// One line of text in a role, centered on `mid_y` (CSS px), from `x` or centered in
    /// `width` when the sheet is centered.
    fn line(&mut self, words: &str, role: FontRole, css: f32, color: Rgba, rect: RectF) {
        let t = Text::new(self.draw, words, role, css, color).max(self.px(rect.width));
        let w = self.draw.text_width(&t).min(self.px(rect.width));
        let x = if self.sheet.centered {
            self.px(rect.x) + (self.px(rect.width) - w) / 2.0
        } else {
            self.px(rect.x)
        };
        let item = self.draw.text(x, self.px(rect.y + rect.height / 2.0), t);
        self.out.items.push(item);
    }

    fn label_node(&mut self, role: A11yRole, name: &str, rect: RectF) {
        let node = A11yNode::new(self.text_id(self.children_len()), role)
            .with_name(name)
            .with_bounds(scale(rect, self.s()).round_out());
        self.children.push(node);
    }

    /// The id of the node of a block with no control (title, text, group): out of the
    /// ranges of the controls, from the id of the sheet and `index`.
    fn text_id(&self, index: u64) -> WidgetId {
        WidgetId(TEXT_ID_BASE | (self.sheet.id.0 << 8) | (index & 0xFF))
    }

    fn children_len(&self) -> u64 {
        u64::try_from(self.children.len()).unwrap_or(0)
    }

    fn block(&mut self, block: &Block<'_>, rect: RectF, corner_close: bool) {
        match block {
            Block::Title { text, size, color } => self.title(text, *size, *color, rect),
            Block::Kicker(words) => {
                let style_rect = RectF::new(rect.x, rect.y, rect.width, rect.height);
                let t = Text {
                    style: TextStyle {
                        letter_spacing_em: 0.14,
                        ..self.style(FontRole::Label, 13.0)
                    },
                    ..Text::new(self.draw, words, FontRole::Label, 13.0, gold::GOLD)
                };
                let w = self.draw.text_width(&t);
                let x = if self.sheet.centered {
                    self.px(rect.x) + (self.px(rect.width) - w) / 2.0
                } else {
                    self.px(rect.x)
                };
                let item = self
                    .draw
                    .text(x, self.px(style_rect.y + style_rect.height / 2.0), t);
                self.out.items.push(item);
                self.label_node(A11yRole::Label, words, rect);
            }
            Block::Text(runs) => {
                let lines = self.wrap_runs(runs, rect.width);
                self.lines(lines, rect, 16.0 * 1.5);
                let words: String = runs.iter().map(|run| run.text).collect();
                self.label_node(A11yRole::Label, &words, rect);
            }
            Block::Lines { lines, gap } => {
                let inset_right = if corner_close {
                    self.message_inset()
                } else {
                    0.0
                };
                let mut y = rect.y;
                for line in *lines {
                    let width = rect.width - inset_right;
                    let wrapped = self.wrap_plain(line, width);
                    let at = RectF::new(rect.x, y, width, rect.height);
                    let end = self.lines(wrapped, at, 16.0 * 1.5);
                    y = end.max(y + 24.0) + gap;
                }
                let words = lines.join("\n");
                self.label_node(A11yRole::Label, &words, rect);
            }
            Block::Note(words) => self.note(words, rect),
            Block::Choices {
                legend,
                choices,
                row,
            } => self.choices(legend, choices, *row, rect),
            Block::GameCards { legend, games } => self.game_cards(legend, games, rect),
            Block::GameSwitch { legend, games } => self.game_switch(legend, games, rect),
            Block::TitleSwitch {
                text,
                size,
                legend,
                games,
            } => self.title_switch((text, *size), legend, games, rect),
            Block::Columns(left, right) => {
                let width = column_width(rect.width);
                for (stack, x) in [(left, rect.x), (right, rect.x + width + COLUMN_GAP)] {
                    let mut y = rect.y;
                    for block in stack {
                        let height = self.height(block, width);
                        self.block(block, RectF::new(x, y, width, height), corner_close);
                        y += height + self.gap;
                    }
                }
            }
            Block::Field(field) => self.field(field, rect),
            Block::Buttons(buttons) => self.buttons(buttons, rect),
            Block::Toggle(toggle) => self.toggle(toggle, rect),
            Block::Links(links) => self.links(links, rect),
            Block::Score { value, note } => {
                let big = RectF::new(rect.x, rect.y, rect.width, 64.0);
                let t = Text {
                    style: TextStyle {
                        letter_spacing_em: tracking::TITLE,
                        ..self.ui(64.0, 700)
                    },
                    ..Text::new(self.draw, value, FontRole::Ui, 64.0, gold::GOLD)
                };
                let w = self.draw.text_width(&t);
                let x = self.px(big.x) + (self.px(big.width) - w) / 2.0;
                let item = self.draw.text(x, self.px(big.y + 32.0), t);
                self.out.items.push(item);
                let small = RectF::new(rect.x, rect.y + 66.0, rect.width, 14.0);
                self.line(note, FontRole::Ui, 14.0, text_color::MUTED, small);
                self.label_node(A11yRole::Label, &format!("{note}: {value}"), rect);
            }
            Block::Numbers(groups) => self.numbers(groups, rect),
            Block::Slot { key, .. } | Block::Fill { key } => {
                self.out.slots.push((*key, scale(rect, self.s())));
            }
        }
    }

    /// The width of the title text in a content width `width`: the close button takes room.
    fn title_width(&self, width: f32) -> f32 {
        let close_w = self.sheet.close.map_or(0.0, |_| self.close_width());
        (width - if close_w > 0.0 { close_w + 12.0 } else { 0.0 }).max(0.0)
    }

    fn title_style(&self, size: f32) -> TextStyle {
        TextStyle {
            weight: 800,
            ..self.style(FontRole::Title, size)
        }
    }

    /// The lines of a title in `width` CSS px: a long title (as in Spanish) goes on more
    /// lines, not out of the sheet.
    fn title_lines(&self, words: &str, size: f32, width: f32) -> Vec<String> {
        let cased = FontRole::Title.case(words);
        let parts = [(cased.as_str(), self.title_style(size), BODY)];
        wrap(self.ctx.painter, &parts, self.px(width))
            .into_iter()
            .map(|line| line.into_iter().map(|span| span.text).collect())
            .collect()
    }

    fn title(&mut self, words: &str, size: f32, color: Rgba, rect: RectF) {
        let close_w = self.sheet.close.map_or(0.0, |_| self.close_width());
        let text_rect = RectF::new(rect.x, rect.y, self.title_width(rect.width), rect.height);
        let lines = self.title_lines(words, size, text_rect.width);
        let line_h = size * TITLE_LINE_EM;
        let top = rect.y + (rect.height - line_h * count_f32(lines.len())) / 2.0;
        for (index, line) in lines.iter().enumerate() {
            let t = Text {
                style: self.title_style(size),
                ..Text::new(self.draw, line, FontRole::Title, size, color)
            }
            .max(self.px(text_rect.width));
            let w = self.draw.text_width(&t).min(self.px(text_rect.width));
            let x = if self.sheet.centered {
                self.px(text_rect.x) + (self.px(text_rect.width) - w) / 2.0
            } else {
                self.px(text_rect.x)
            };
            let mid_y = top + line_h * (count_f32(index) + 0.5);
            let item = self.draw.text(x, self.px(mid_y), t);
            self.out.items.push(item);
        }
        self.label_node(A11yRole::Heading, words, text_rect);
        if let Some(close) = self.sheet.close {
            let button = RectF::new(
                rect.x + rect.width - close_w,
                rect.y + (rect.height - 44.0) / 2.0,
                close_w,
                44.0,
            );
            self.close_button(close, button);
        }
    }

    /// `.dlg-head-end`: the close button at 14 px from the top right corner.
    fn corner_close(&mut self, panel: RectF) {
        if let Some(close) = self.sheet.close {
            let w = self.close_width();
            let button = RectF::new(panel.x + panel.width - 14.0 - w, panel.y + 14.0, w, 44.0);
            self.close_button(close, button);
        }
    }

    fn back_symbols(&self) -> Vec<Symbol> {
        self.ctx
            .back_prompt
            .as_ref()
            .map_or_else(Vec::new, Ctx::prompt_symbols)
    }

    fn close_width(&self) -> f32 {
        let symbols = self.back_symbols();
        if symbols.is_empty() {
            return 44.0;
        }
        let t = Text::new(
            self.draw,
            da_i18n::text("common-back"),
            FontRole::Button,
            15.0,
            text_color::LIGHT,
        );
        let content =
            self.draw.symbols_width(&symbols, 6.0) + self.px(8.0) + self.draw.text_width(&t);
        (content / self.s() + 24.0).max(44.0)
    }

    fn close_button(&mut self, close: Close<'_>, rect_css: RectF) {
        let start = self.out.items.len();
        let rect = scale(rect_css, self.s());
        let radius = self.px(if self.ctx.hologram {
            crate::hologram::RADIUS
        } else {
            22.0
        });
        self.out.items.extend(boxed(
            rect,
            radius,
            Paint::Solid(panel::P3),
            Some((self.px(1.0), panel::LINE_STRONG)),
        ));
        let symbols = self.back_symbols();
        if symbols.is_empty() {
            self.cross(rect.center(), self.px(6.0));
        } else {
            let t = Text::new(
                self.draw,
                da_i18n::text("common-back"),
                FontRole::Button,
                15.0,
                text_color::LIGHT,
            );
            let content =
                self.draw.symbols_width(&symbols, 6.0) + self.px(8.0) + self.draw.text_width(&t);
            let x = rect.x + (rect.width - content) / 2.0;
            let mid = rect.y + rect.height / 2.0;
            let mut items = Vec::new();
            let end = self.draw.symbols(&mut items, &symbols, x, mid, 6.0);
            items.push(self.draw.text(end + self.px(8.0), mid, t));
            self.out.items.extend(items);
        }
        self.control(
            start,
            close.id,
            A11yRole::Button,
            close.label,
            rect,
            radius,
            false,
        );
    }

    /// ✕ as two lines of `half` device px from the center.
    fn cross(&mut self, center: PointF, half: f32) {
        let path = vec![
            PathCmd::MoveTo(PointF::new(center.x - half, center.y - half)),
            PathCmd::LineTo(PointF::new(center.x + half, center.y + half)),
            PathCmd::MoveTo(PointF::new(center.x + half, center.y - half)),
            PathCmd::LineTo(PointF::new(center.x - half, center.y + half)),
        ];
        self.out.items.push(DrawItem::Stroke {
            shape: Shape::Path(path),
            stroke: Stroke {
                cap: LineCap::Round,
                ..Stroke::new(self.px(1.8), Paint::Solid(text_color::LIGHT))
            },
        });
    }

    /// The hit region, the focus ring and the node of a control (device rect).
    /// The hit region, the focus and the accessibility node of a control whose items start at
    /// `start` in the items of the sheet.
    #[expect(clippy::too_many_arguments, reason = "the parts of one control")]
    fn control(
        &mut self,
        start: usize,
        id: WidgetId,
        role: A11yRole,
        name: &str,
        rect: RectF,
        radius: f32,
        disabled: bool,
    ) {
        let mut node = A11yNode::new(id, role)
            .with_name(name)
            .with_bounds(rect.round_out());
        node.disabled = disabled;
        node.focusable = !disabled;
        if disabled {
            // No focus and no press (the screens ignore a disabled control), but the pointer
            // shows that it is disabled.
            self.out.hits.push(hit(id, rect, self.sheet.z + 1, None));
        } else {
            self.out
                .hits
                .push(hit(id, rect, self.sheet.z + 1, Some(self.focus_index)));
            self.out.focus_order.push(id);
            self.focus_index += 1;
        }
        if self.plate && self.ctx.focus_look.is_none() {
            let px = self.px(1.0);
            if self.ctx.focus == Some(id) {
                let ring = crate::hologram::plate_ring(rect, px);
                self.out.items.splice(start..start, ring);
            } else if self.ctx.hover == Some(id) {
                let hover = crate::hologram::plate_hover(rect, px);
                self.out.items.extend(hover);
            }
        } else if self.ctx.focus == Some(id) && !disabled {
            let (look, px) = (self.ctx.focus_look, self.px(1.0));
            let items = &mut self.out.items;
            crate::focus_look::mark_in(self.ring, items, start, (rect, radius), look, px);
        } else if self.ctx.hover == Some(id) && !disabled {
            let px = self.px(1.0);
            self.out
                .items
                .extend(crate::focus_look::hover(rect, radius, px));
        }
        self.children.push(node);
    }

    fn note(&mut self, words: &str, rect: RectF) {
        let device = scale(rect, self.s());
        let half = self.px(0.5);
        self.out.items.push(DrawItem::Stroke {
            shape: round_rect(inset(device, half), self.px(10.0) - half),
            stroke: Stroke {
                dash: Some(Dash {
                    on: self.px(3.0),
                    off: self.px(3.0),
                    offset: 0.0,
                }),
                ..Stroke::new(self.px(1.0), Paint::Solid(panel::LINE_DASHED))
            },
        });
        let lines = self.wrap_plain_size(words, rect.width - 26.0, 14.0);
        let at = RectF::new(rect.x + 13.0, rect.y + 11.0, rect.width - 26.0, rect.height);
        self.lines(lines, at, 14.0 * 1.45);
        self.label_node(A11yRole::Label, words, rect);
    }

    /// The size of the names of choices: smaller in one row when a name does not fit in its box.
    fn choice_name_size(&self, choices: &[Choice<'_>], row: bool, width: f32) -> f32 {
        let box_width =
            choice_rect(RectF::new(0.0, 0.0, width, 0.0), 0.0, row, 0, choices.len()).width;
        let style = self.ui(17.0, 700);
        let widths = choices
            .iter()
            .map(|choice| self.draw.width(choice.name, &style));
        let widest = widths.fold(0.0, f32::max) / self.s();
        let room = box_width - 18.0 - 10.0 - 2.0 * 8.0;
        if row && widest > room { 14.0 } else { 17.0 }
    }

    /// On a narrow phone the fill and the border alone show the choice.
    fn has_choice_dots(&self, choices: &[Choice<'_>], name_size: f32, across: f32) -> bool {
        let style = self.ui(name_size, 700);
        let widths = choices
            .iter()
            .map(|choice| self.draw.width(choice.name, &style) / self.s());
        widths.fold(0.0, f32::max) + 18.0 + 10.0 + 2.0 * 8.0 <= across
    }

    fn choice_dot(&mut self, dot: RectF, checked: bool) {
        self.out.items.push(DrawItem::Stroke {
            shape: Shape::Ellipse(inset(dot, self.px(1.0))),
            stroke: Stroke::new(self.px(2.0), Paint::Solid(gold::GOLD)),
        });
        if checked {
            self.out.items.push(DrawItem::Fill {
                shape: Shape::Ellipse(inset(dot, self.px(5.0))),
                paint: Paint::Solid(gold::GOLD),
            });
        }
    }

    fn choices(&mut self, legend: &str, choices: &[Choice<'_>], row: bool, rect: RectF) {
        let legend_rect = RectF::new(rect.x, rect.y, rect.width, 13.0 * NORMAL_EM);
        self.line(
            legend,
            FontRole::Label,
            13.0,
            text_color::MUTED,
            legend_rect,
        );
        let mut group = A11yNode::new(self.text_id(255), A11yRole::RadioGroup)
            .with_name(legend)
            .with_bounds(scale(rect, self.s()).round_out());
        let saved = std::mem::take(&mut self.children);
        let top = rect.y + legend_rect.height + 8.0;
        let name_size = self.choice_name_size(choices, row, rect.width);
        let across = choice_rect(rect, top, row, 0, choices.len()).width;
        let dots = !row || self.has_choice_dots(choices, name_size, across);
        for (index, choice) in choices.iter().enumerate() {
            let start = self.out.items.len();
            let box_rect = choice_rect(rect, top, row, index, choices.len());
            let (x, y) = (box_rect.x, box_rect.y);
            let device = scale(box_rect, self.s());
            let (fill, border) = if choice.checked {
                (panel::LINE, gold::GOLD)
            } else {
                (panel::P1, panel::LINE)
            };
            self.out.items.extend(boxed(
                device,
                self.px(12.0),
                Paint::Solid(fill),
                Some((self.px(1.0), border)),
            ));
            let mid = y + box_rect.height / 2.0;
            let name_style = self.ui(name_size, 700);
            let name = self.draw.width(choice.name, &name_style) / self.s();
            let dot_x = if row {
                x + ((box_rect.width - 18.0 - 10.0 - name) / 2.0).max(8.0)
            } else {
                x + 15.0
            };
            let dot = RectF::new(dot_x, mid - 9.0, 18.0, 18.0);
            if dots {
                self.choice_dot(scale(dot, self.s()), choice.checked);
            }
            let words_x = if dots {
                dot_x + 18.0 + if row { 10.0 } else { 14.0 }
            } else {
                x + (box_rect.width - name) / 2.0
            };
            let words_w = box_rect.width - (words_x - x) - if row { 8.0 } else { 14.0 };
            let name_top = if row { mid - 8.5 } else { y + 13.0 };
            let name_rect = RectF::new(words_x, name_top, words_w, 17.0);
            let name_t = Text {
                style: name_style,
                ..Text::new(
                    self.draw,
                    choice.name,
                    FontRole::Ui,
                    name_size,
                    text_color::LIGHT,
                )
            };
            let item = self.draw.text(
                self.px(name_rect.x),
                self.px(name_rect.y + name_rect.height / 2.0),
                name_t,
            );
            self.out.items.push(item);
            if !row {
                let note_rect = RectF::new(words_x, y + 13.0 + 17.0 + 2.0, words_w, 14.0);
                self.line(
                    choice.note,
                    FontRole::Ui,
                    14.0,
                    text_color::MUTED,
                    note_rect,
                );
            }
            self.control(
                start,
                choice.id,
                A11yRole::Radio,
                choice.name,
                device,
                self.px(12.0),
                false,
            );
            if let Some(node) = self.children.last_mut() {
                node.toggled = Some(choice.checked);
                node.description = Some(choice.note.to_owned());
            }
        }
        group.children = std::mem::replace(&mut self.children, saved);
        self.children.push(group);
    }

    /// The legend, the box and the note of a field. A field in the spotlight draws its
    /// legend and its box over the dark layer, after the panel (`late`).
    fn field(&mut self, field: &Field<'_>, rect: RectF) {
        let start = self.out.items.len();
        let legend_rect = RectF::new(rect.x, rect.y, rect.width, 13.0 * NORMAL_EM);
        self.line(
            field.legend,
            FontRole::Label,
            13.0,
            text_color::MUTED,
            legend_rect,
        );
        let top = rect.y + legend_rect.height + 8.0;
        let row = RectF::new(rect.x, top, rect.width, FIELD_HEIGHT);
        let device = scale(row, self.s());
        let border = if field.spotlight {
            (self.px(2.0), gold::GOLD)
        } else {
            (self.px(1.0), panel::LINE)
        };
        self.out.items.extend(boxed(
            device,
            self.px(12.0),
            Paint::Solid(panel::P1),
            Some(border),
        ));
        let words = if field.value.is_empty() && !field.cursor {
            let text = Text::new(
                self.draw,
                field.empty,
                FontRole::Ui,
                FIELD_TEXT,
                text_color::MUTED,
            );
            let item = self
                .draw
                .text(device.x + self.px(16.0), device.center().y, text);
            self.out.items.push(item);
            field.empty
        } else {
            self.field_slots(field, device);
            field.value
        };
        if field.spotlight {
            let late = self.out.items.split_off(start);
            self.late.extend(late);
        }
        if field.spotlight {
            self.out.spotlight = Some(Spotlight {
                field: device,
                window: self.window(),
            });
        }
        let note_rect = RectF::new(rect.x, top + FIELD_HEIGHT + 6.0, rect.width, rect.height);
        let lines = self.wrap_plain_size(field.note, rect.width, 14.0);
        self.lines(lines, note_rect, 14.0 * 1.45);
        self.control(
            start.min(self.out.items.len()),
            field.id,
            A11yRole::Button,
            field.legend,
            device,
            self.px(12.0),
            false,
        );
        if let Some(node) = self.children.last_mut() {
            node.value = Some(crate::a11y::A11yValue::Text(words.to_owned()));
            node.description = Some(field.note.to_owned());
        }
    }

    /// The digits of `field` in [`SEED_SLOTS`] slots of the same width over the box
    /// `device`: each digit in the middle of its slot, a dot in an empty slot, and the
    /// block cursor on the next empty slot.
    fn field_slots(&mut self, field: &Field<'_>, device: RectF) {
        let side = self.px(16.0);
        let slot = (device.width - 2.0 * side) / count_f32(SEED_SLOTS);
        let mid = device.center().y;
        let digit_color = if field.warning {
            ink::NO_ENTRY
        } else {
            text_color::LIGHT
        };
        let mut digits = field.value.chars();
        for index in 0..SEED_SLOTS {
            let left = device.x + side + slot * count_f32(index);
            let at_cursor = field.cursor && index == field.value.len();
            if at_cursor {
                let height = self.px(FIELD_HEIGHT * 0.6);
                let block = RectF::new(
                    left + self.px(2.0),
                    mid - height / 2.0,
                    slot - self.px(4.0),
                    height,
                );
                self.out
                    .items
                    .extend(boxed(block, self.px(4.0), Paint::Solid(gold::GOLD), None));
            }
            if let Some(digit) = digits.next() {
                let mut buffer = [0; 4];
                let words: &str = digit.encode_utf8(&mut buffer);
                let text = Text {
                    style: TextStyle {
                        family: FontFamily::Mono,
                        ..self.ui(FIELD_TEXT, 600)
                    },
                    ..Text::new(self.draw, words, FontRole::Ui, FIELD_TEXT, digit_color)
                };
                let width = self.draw.text_width(&text);
                let item = self.draw.text(left + (slot - width) / 2.0, mid, text);
                self.out.items.push(item);
            } else {
                let dot = self.px(4.0);
                let color = if at_cursor {
                    ON_GOLD
                } else {
                    panel::LINE_STRONG
                };
                self.out.items.push(DrawItem::Fill {
                    shape: Shape::Ellipse(RectF::new(
                        left + (slot - dot) / 2.0,
                        mid - dot / 2.0,
                        dot,
                        dot,
                    )),
                    paint: Paint::Solid(color),
                });
            }
        }
    }

    /// The width of `button` with its label at `size` CSS px.
    fn button_width(&self, button: &Button<'_>, size: f32) -> f32 {
        if button.icon.is_some() && button.kind == ButtonKind::Secondary {
            return toggle::ICON_BUTTON;
        }
        let (t, pad) = self.button_text(button, size);
        let mut w = self.draw.text_width(&t) / self.s() + 2.0 * pad;
        let symbols = self.button_symbols(button);
        if !symbols.is_empty() {
            w += self.draw.symbols_width(&symbols, 6.0) / self.s() + 8.0;
        }
        if button.icon.is_some() {
            w += toggle::LABEL_ICON_ROOM;
        }
        w
    }

    /// The prompt before the label of `button`: Continue on the primary button, else the
    /// prompt of its gamepad button.
    fn button_symbols(&self, button: &Button<'_>) -> Vec<Symbol> {
        let prompt = match (button.kind, button.pad) {
            (ButtonKind::Primary, _) => self.ctx.continue_prompt.as_ref(),
            (ButtonKind::Secondary, Some(PadKey::Back)) => self.ctx.back_prompt.as_ref(),
            (ButtonKind::Secondary, Some(PadKey::Second)) => self.ctx.second_prompt.as_ref(),
            (ButtonKind::Secondary, None) => None,
        };
        prompt.map_or_else(Vec::new, Ctx::prompt_symbols)
    }

    fn button_text<'w>(&self, button: &Button<'w>, size: f32) -> (Text<'w>, f32) {
        match button.kind {
            ButtonKind::Primary => (
                Text {
                    style: TextStyle {
                        weight: 700,
                        ..self.style(FontRole::Button, size)
                    },
                    ..Text::new(
                        self.draw,
                        button.label,
                        FontRole::Button,
                        size,
                        if button.danger {
                            text_color::LIGHT
                        } else {
                            ON_GOLD
                        },
                    )
                },
                16.0,
            ),
            ButtonKind::Secondary => (
                Text::new(
                    self.draw,
                    button.label,
                    FontRole::Button,
                    size,
                    if button.danger {
                        danger::TEXT
                    } else {
                        text_color::LIGHT
                    },
                ),
                18.0,
            ),
        }
    }

    /// The buttons in rows (`flex-wrap: wrap`, gap 10), with their widths in CSS px.
    /// The rows of `buttons` in `width` CSS px, and the size of their labels. Two buttons
    /// stay in one row with a smaller label (down to [`MIN_BUTTON_LABEL`]) when their
    /// labels are long, as in Spanish; else a button that does not fit starts a new row.
    fn button_rows<'b>(
        &self,
        buttons: &'b [Button<'b>],
        width: f32,
    ) -> (Vec<Vec<(&'b Button<'b>, f32)>>, f32) {
        let fits = |size: f32| {
            let total: f32 = buttons
                .iter()
                .map(|button| self.button_width(button, size))
                .sum();
            total + 10.0 * gaps(buttons.len()) <= width
        };
        let size = if buttons.len() == 2 && !fits(BUTTON_LABEL) {
            let mut size = BUTTON_LABEL;
            while size > MIN_BUTTON_LABEL && !fits(size) {
                size -= 0.5;
            }
            if fits(size) { size } else { BUTTON_LABEL }
        } else {
            BUTTON_LABEL
        };
        (self.rows_of(buttons, width, size), size)
    }

    fn rows_of<'b>(
        &self,
        buttons: &'b [Button<'b>],
        width: f32,
        size: f32,
    ) -> Vec<Vec<(&'b Button<'b>, f32)>> {
        let mut rows: Vec<Vec<(&Button<'_>, f32)>> = Vec::new();
        let mut used = 0.0;
        for button in buttons {
            let w = self.button_width(button, size).min(width);
            match rows.last_mut() {
                Some(row) if used + 10.0 + w <= width => {
                    row.push((button, w));
                    used += 10.0 + w;
                }
                _ => {
                    rows.push(vec![(button, w)]);
                    used = w;
                }
            }
        }
        for row in &mut rows {
            let total: f32 = row.iter().map(|(_, w)| w).sum::<f32>() + 10.0 * gaps(row.len());
            let growers = row.iter().filter(|(b, _)| b.grow).count();
            if growers > 0 {
                #[expect(clippy::cast_precision_loss, reason = "a few buttons")]
                let extra = (width - total).max(0.0) / growers as f32;
                for (button, w) in row.iter_mut() {
                    if button.grow {
                        *w += extra;
                    }
                }
            }
        }
        rows
    }

    fn buttons(&mut self, buttons: &[Button<'_>], rect: RectF) {
        let (rows, size) = self.button_rows(buttons, rect.width);
        let mut y = rect.y;
        for row in rows {
            let mut x = rect.x;
            for (button, w) in row {
                self.button(button, RectF::new(x, y, w, 48.0), size);
                x += w + 10.0;
            }
            y += 48.0 + 10.0;
        }
    }

    fn button(&mut self, button: &Button<'_>, rect_css: RectF, size: f32) {
        let start = self.out.items.len();
        let rect = scale(rect_css, self.s());
        let radius = self.px(12.0);
        if button.disabled {
            self.out.items.push(DrawItem::PushLayer(Layer {
                opacity: DISABLED_OPACITY,
                filter: None,
                cache: None,
                transform: None,
                fade: None,
            }));
        }
        match button.kind {
            ButtonKind::Primary => {
                self.out.items.push(DrawItem::Fill {
                    shape: round_rect(rect, radius),
                    paint: Paint::Solid(if button.danger {
                        danger::FILL
                    } else {
                        gold::GOLD
                    }),
                });
                if self.out.primary.is_none() {
                    self.out.primary = Some(button.id);
                }
            }
            ButtonKind::Secondary => self.out.items.extend(boxed(
                rect,
                radius,
                Paint::Solid(Rgba { a: 0, ..panel::P2 }),
                Some((
                    self.px(1.0),
                    if button.danger {
                        danger::LINE
                    } else {
                        panel::LINE_STRONG
                    },
                )),
            )),
        }
        if let Some(icon) = button.icon.filter(|_| button.kind == ButtonKind::Secondary) {
            self.button_icon(icon, rect.center(), text_color::LIGHT);
        } else {
            self.button_label(button, rect, size);
        }
        if button.disabled {
            self.out.items.push(DrawItem::PopLayer);
        }
        if button.danger {
            self.ring = danger::RING;
        }
        self.control(
            start,
            button.id,
            A11yRole::Button,
            button.label,
            rect,
            radius,
            button.disabled,
        );
        self.ring = gold::LIGHT;
    }

    fn button_label(&mut self, button: &Button<'_>, rect: RectF, size: f32) {
        let (t, _) = self.button_text(button, size);
        let symbols = self.button_symbols(button);
        let symbols_w = if symbols.is_empty() {
            0.0
        } else {
            self.draw.symbols_width(&symbols, 6.0) + self.px(8.0)
        };
        let text_w = self.draw.text_width(&t);
        let icon_w = button
            .icon
            .map_or(0.0, |_| self.px(toggle::LABEL_ICON_ROOM));
        let x = rect.x + ((rect.width - symbols_w - icon_w - text_w) / 2.0).max(0.0);
        let mid = rect.y + rect.height / 2.0;
        let mut items = Vec::new();
        let text_x = if symbols.is_empty() {
            x
        } else {
            self.draw.symbols(&mut items, &symbols, x, mid, 6.0) + self.px(8.0)
        };
        if let Some(icon) = button.icon {
            let middle = PointF::new(text_x + self.px(toggle::BUTTON_ICON / 2.0), mid);
            self.button_icon(icon, middle, t.color);
        }
        let text_x = text_x + icon_w;
        items.push(self.draw.text(text_x, mid, t.max(rect.width)));
        self.out.items.extend(items);
    }

    /// The height of the line of links: the same with all inputs, so the sheet keeps its
    /// size when the keys change.
    fn link_row(&self, links: &[Link<'_>]) -> f32 {
        links
            .iter()
            .flat_map(|link| &link.keys)
            .map(|symbol| self.draw.symbol_size(symbol).1 / self.s())
            .fold(self.link_key_room(), f32::max)
    }

    /// The tallest key of a link with any input: a key cap or a gamepad button.
    fn link_key_room(&self) -> f32 {
        let cap = Symbol::KeyCap(crate::input::symbols::KeyCap::of("G"));
        (self.draw.symbol_size(&cap).1 / self.s())
            .max(PAD_SYMBOL)
            .max(15.0 * NORMAL_EM)
    }

    fn links(&mut self, links: &[Link<'_>], rect: RectF) {
        let device = scale(rect, self.s());
        self.out.items.push(DrawItem::FillRect {
            rect: RectF::new(device.x, device.y, device.width, self.px(1.0)).round_out(),
            color: panel::LINE,
        });
        let count = count_f32(links.len()).max(1.0);
        let column = (rect.width - 16.0 * gaps(links.len())) / count;
        let mut x = rect.x;
        let top = rect.y + 1.0 + 16.0;
        let row = self.link_row(links);
        let mid = top + 8.0 + row / 2.0;
        for link in links {
            let start = self.out.items.len();
            let (keys_w, gap) = if link.keys.is_empty() {
                (0.0, 0.0)
            } else {
                (self.draw.symbols_width(&link.keys, 4.0) / self.s(), 8.0)
            };
            let label_max = (column - keys_w - gap).max(0.0);
            let t = Text::new(self.draw, link.label, FontRole::Ui, 15.0, gold::GOLD)
                .max(self.px(label_max));
            let label_w = self.draw.text_width(&t).min(self.px(label_max)) / self.s();
            // The hover and focus rings get room at the sides; the text does not move.
            let area = RectF::new(
                x - LINK_SIDE,
                top,
                label_w + gap + keys_w + 2.0 * LINK_SIDE,
                row + 2.0 * 8.0,
            );
            if link.disabled {
                self.out.items.push(DrawItem::PushLayer(Layer {
                    opacity: DISABLED_OPACITY,
                    filter: None,
                    cache: None,
                    transform: None,
                    fade: None,
                }));
            }
            let item = self.draw.text(self.px(x + keys_w + gap), self.px(mid), t);
            self.out.items.push(item);
            if !link.keys.is_empty() {
                let mut items = Vec::new();
                self.draw
                    .symbols(&mut items, &link.keys, self.px(x), self.px(mid), 4.0);
                self.out.items.extend(items);
            }
            if link.disabled {
                self.out.items.push(DrawItem::PopLayer);
            }
            let area_d = scale(area, self.s());
            self.control(
                start,
                link.id,
                A11yRole::Link,
                link.label,
                area_d,
                self.px(4.0),
                link.disabled,
            );
            x += column + 16.0;
        }
    }
}

/// The room at each side of a link, between its text and its hover or focus ring, in CSS px.
const LINK_SIDE: f32 = 8.0;

/// One piece of a wrapped line.
struct Span {
    text: String,
    style: TextStyle,
    color: Rgba,
    width: f32,
}

/// `words` in lines of at most `width` device px.
pub(super) fn wrap_words(
    measure: &dyn HudPainter,
    words: &str,
    style: TextStyle,
    width: f32,
) -> Vec<String> {
    wrap(measure, &[(words, style, BODY)], width)
        .into_iter()
        .map(|line| line.into_iter().map(|span| span.text).collect())
        .collect()
}

/// The parts in lines of at most `width` device px. Lines break at spaces only; a word
/// longer than the line gets its own line. The spaces between parts stay. The words decide
/// the breaks and each line is measured one time: a measure of the line after each word was
/// most of the shaping of a dialog.
fn wrap(measure: &dyn HudPainter, parts: &[(&str, TextStyle, Rgba)], width: f32) -> Vec<Vec<Span>> {
    let mut lines: Vec<Vec<Span>> = vec![Vec::new()];
    let mut line_w = 0.0;
    let mut space_before = false;
    for &(words, style, color) in parts {
        for (index, word) in words.split(' ').enumerate() {
            space_before |= index > 0;
            if word.is_empty() {
                continue;
            }
            let space = if space_before && line_w > 0.0 {
                " "
            } else {
                ""
            };
            space_before = false;
            let piece = format!("{space}{word}");
            let w = measure.width(word, &style);
            let piece_w = if space.is_empty() {
                w
            } else {
                measure.width(space, &style) + w
            };
            if line_w > 0.0 && line_w + piece_w > width {
                lines.push(vec![Span {
                    text: word.to_owned(),
                    style,
                    color,
                    width: w,
                }]);
                line_w = w;
                continue;
            }
            let line = lines.last_mut().expect("one line at least");
            match line.last_mut() {
                Some(last) if last.style == style && last.color == color => {
                    last.text.push_str(&piece);
                }
                _ => line.push(Span {
                    text: piece,
                    style,
                    color,
                    width: piece_w,
                }),
            }
            line_w += piece_w;
        }
    }
    lines.retain(|line| !line.is_empty());
    for span in lines.iter_mut().flatten() {
        span.width = measure.width(&span.text, &span.style);
    }
    lines
}

/// The size of a button label in CSS px, and the smallest that keeps two buttons in a row.
const BUTTON_LABEL: f32 = 16.0;
const MIN_BUTTON_LABEL: f32 = 13.0;

/// The line height of a title, in ems of its size.
const TITLE_LINE_EM: f32 = 1.2;

fn line_count(lines: &[Vec<Span>]) -> f32 {
    count_f32(lines.len())
}

#[expect(clippy::cast_precision_loss, reason = "small counts")]
pub(super) fn count_f32(count: usize) -> f32 {
    count as f32
}

/// The number of gaps between `count` items, as f32.
fn gaps(count: usize) -> f32 {
    count_f32(count.saturating_sub(1))
}

/// A radio row: padding 12 + name 17 + 2 + note 14 + padding 12 + borders 2.
const CHOICE_HEIGHT: f32 = 59.0;
/// The height of a choice of [`Block::Choices`] in a row.
const CHOICE_ROW_HEIGHT: f32 = 48.0;
/// The space between the two stacks of [`Block::Columns`], in CSS px.
pub const COLUMN_GAP: f32 = 24.0;

/// The box of choice `index` of the `count` choices of [`Block::Choices`] in `rect`,
/// from the height `top` on: one under the other, or side by side with `row`.
fn choice_rect(rect: RectF, top: f32, row: bool, index: usize, count: usize) -> RectF {
    if row {
        let across = (rect.width - 8.0 * gaps(count)) / count_f32(count).max(1.0);
        RectF::new(
            rect.x + count_f32(index) * (across + 8.0),
            top,
            across,
            CHOICE_ROW_HEIGHT,
        )
    } else {
        RectF::new(
            rect.x,
            top + count_f32(index) * (CHOICE_HEIGHT + 8.0),
            rect.width,
            CHOICE_HEIGHT,
        )
    }
}

/// The width of each stack of [`Block::Columns`] in the content width `width`.
fn column_width(width: f32) -> f32 {
    ((width - COLUMN_GAP) / 2.0).max(0.0)
}

/// A rect in CSS px in device px.
fn scale(rect: RectF, s: f32) -> RectF {
    RectF::new(rect.x * s, rect.y * s, rect.width * s, rect.height * s)
}

/// The fade at an edge of a list that scrolls: the panel color at the edge (the top one
/// when `top`), clear at the other side of `fade`. It shows that more content is there.
#[must_use]
pub fn edge_fade(fade: RectF, top: bool) -> DrawItem {
    let (start, end) = (
        PointF::new(fade.x, fade.y),
        PointF::new(fade.x, fade.y + fade.height),
    );
    let (start, end) = if top { (start, end) } else { (end, start) };
    DrawItem::Fill {
        shape: Shape::Rect(fade),
        paint: Paint::Linear {
            start,
            end,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: panel::P2,
                },
                GradientStop {
                    offset: 1.0,
                    color: Rgba { a: 0, ..panel::P2 },
                },
            ],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Viewport, compute_layout};

    /// Text widths of half an em for each letter.
    struct FakePainter;

    impl crate::TextMeasure for FakePainter {
        #[expect(clippy::cast_precision_loss, reason = "short test texts")]
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            text.chars().count() as f32 * style.size_px * 0.5
        }
    }

    impl HudPainter for FakePainter {
        fn symbol_size(&self, _symbol: &Symbol, scale: f32) -> (f32, f32) {
            (20.0 * scale, 20.0 * scale)
        }

        fn symbol(&self, _symbol: &Symbol, _rect: RectF, _scale: f32) -> Vec<DrawItem> {
            Vec::new()
        }
    }

    fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
        if node.id == id {
            return Some(node);
        }
        node.children.iter().find_map(|child| find(child, id))
    }

    /// The middle of the capitals of the text line `words`, in device px.
    fn caps_middle(items: &[DrawItem], words: &str) -> f32 {
        let line = items
            .iter()
            .find_map(|item| match item {
                DrawItem::Text(line) if line.spans[0].text == words => Some(line),
                _ => None,
            })
            .unwrap_or_else(|| panic!("a text line {words}"));
        let size = line.spans[0].style.size_px;
        line.origin.y + size * (LINE_HEIGHT_EM / 2.0 - crate::theme::CAPS_DROP_EM)
    }

    /// `.dlg-button-text { text-box: trim-both cap alphabetic }`: the capitals of each
    /// button label are in the middle of the button, at each DPR.
    #[test]
    #[expect(clippy::cast_precision_loss, reason = "small pixel values")]
    fn button_labels_are_centered_on_their_capitals() {
        const PRIMARY: WidgetId = WidgetId(901);
        const SECONDARY: WidgetId = WidgetId(902);
        for dpr in [1.0, 2.0, 3.0] {
            let layout = compute_layout(Viewport::new(1440.0, 900.0, dpr));
            let ctx = SheetCtx {
                layout: &layout,
                painter: &FakePainter,
                placement: DialogPlacement::Popup,
                focus: None,
                hover: None,
                continue_prompt: None,
                back_prompt: None,
                second_prompt: None,
                focus_look: None,
                hologram: false,
            };
            let sheet = Sheet::new(WidgetId(900), "Test");
            let out = build(
                &ctx,
                &sheet,
                &[Block::Buttons(vec![
                    Button::primary(PRIMARY, "Continue"),
                    Button::secondary(SECONDARY, "Cancel"),
                ])],
            );
            let node = out.node.as_ref().expect("the dialog node");
            for (id, words) in [(PRIMARY, "CONTINUE"), (SECONDARY, "CANCEL")] {
                let bounds = find(node, id)
                    .and_then(|button| button.bounds)
                    .expect("the bounds of the button");
                let center = bounds.y as f32 + bounds.height as f32 / 2.0;
                let middle = caps_middle(&out.items, words);
                assert!(
                    (middle - center).abs() <= 0.5,
                    "{words} at DPR {dpr}: capitals at {middle}, button at {center}"
                );
            }
        }
    }

    /// The control under the mouse gets a gold border; with the focus, only the focus ring.
    #[test]
    fn the_button_under_the_mouse_gets_the_hover_border() {
        const BUTTON: WidgetId = WidgetId(901);
        let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
        let borders = |hover: Option<WidgetId>, focus: Option<WidgetId>| {
            let ctx = SheetCtx {
                layout: &layout,
                painter: &FakePainter,
                placement: DialogPlacement::Popup,
                focus,
                hover,
                continue_prompt: None,
                back_prompt: None,
                second_prompt: None,
                focus_look: None,
                hologram: false,
            };
            let sheet = Sheet::new(WidgetId(900), "Test");
            let out = build(
                &ctx,
                &sheet,
                &[Block::Buttons(vec![Button::secondary(BUTTON, "Cancel")])],
            );
            out.items
                .iter()
                .filter(|item| {
                    matches!(item, DrawItem::Stroke { stroke, .. }
                        if stroke.paint == Paint::Solid(crate::focus_look::HOVER_LINE))
                })
                .count()
        };
        assert_eq!(borders(None, None), 0);
        assert_eq!(borders(Some(BUTTON), None), 1);
        assert_eq!(
            borders(Some(BUTTON), Some(BUTTON)),
            0,
            "the focus ring only"
        );
    }

    /// The user, 2026-12-30: a red button has a red focus ring.
    #[test]
    fn a_danger_button_has_a_red_focus_ring() {
        const BUTTON: WidgetId = WidgetId(901);
        const NEXT: WidgetId = WidgetId(902);
        let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
        let has_ring = |focus: WidgetId, color: Rgba| {
            let ctx = SheetCtx {
                layout: &layout,
                painter: &FakePainter,
                placement: DialogPlacement::Popup,
                focus: Some(focus),
                hover: None,
                continue_prompt: None,
                back_prompt: None,
                second_prompt: None,
                focus_look: None,
                hologram: false,
            };
            let buttons = vec![
                Button::secondary(BUTTON, "Delete").danger(),
                Button::secondary(NEXT, "Cancel"),
            ];
            let out = build(
                &ctx,
                &Sheet::new(WidgetId(900), "Test"),
                &[Block::Buttons(buttons)],
            );
            out.items.iter().any(|item| {
                matches!(item, DrawItem::Stroke { stroke, .. }
                    if stroke.paint == Paint::Solid(color))
            })
        };
        assert!(has_ring(BUTTON, danger::RING));
        assert!(!has_ring(NEXT, danger::RING), "only the danger button");
        assert!(has_ring(NEXT, gold::LIGHT));
    }
}
