//! The game screen around the play area: the HUD parts as scene items, hit regions and
//! accessibility nodes (phase 4 of `docs/ui-rework/rust-ui-plan.md`).
//!
//! The parts: title block (game name, sound button and panel, Options button, Paused pill,
//! debug badge), health and weapon, inventory (rows with names, icon tiles, one row) with its
//! prompt line, controls legend or debug frame graph, walk hint, Map and Journal corner buttons, touch controls
//! (walk pad, Attack), speech bubble, the play area (one picture with its fog ring), and the
//! too-small screen. A port of the deleted `web/ui/parts/*.js` and `web/ui/too-small.js` (read
//! them with `git show 43f7f98:web/ui/parts/<file>.js`).
//!
//! # Use
//!
//! Each frame, the UI fills a [`HudState`] from `da_frontend::Play` (a plain snapshot, with no
//! reference to the core) and calls [`build`] with the [`Layout`] and a [`HudPainter`]. The
//! result ([`HudOut`]) has one [`Part`] for each HUD part (stable [`PartId`]s, so
//! [`crate::Scene::damage_since`] finds the changed parts), the [`HitRegion`]s and the
//! [`A11yNode`]s. [`target`] turns the [`WidgetId`] of a hit or an accessibility action into a
//! [`HudTarget`]: the UI then calls the core. When the window has no layout, the UI calls
//! [`build_too_small`].
//!
//! # Textures
//!
//! - The play area is an image of [`TextureId::GameView`]: one pixel for each game pixel of
//!   the play-area canvas with its fog ring ([`crate::fog::BlockGrid`]), made by
//!   `da_ui_rendering::fog::FogRenderer`, at the integer scale of the canvas. When the ring has
//!   walls, they go over it ([`crate::fog::wall_items`]).
//! - Item pictures come from [`TextureId::Tiles`]: an atlas of the 32 × 32 game tiles,
//!   [`TILES_PER_ROW`] tiles in each row ([`tile_source`]). The host makes it from
//!   `Play::item_picture`.
//! - The journal sprite comes from [`TextureId::Art`] at [`ART_JOURNAL`]
//!   (`crates/da-ui-rendering/art/journal.png`, 32 × 32). The map button shows the tile
//!   [`HudState::map_tile`] ("Mapa") from the tiles.
//!
//! # Symbols
//!
//! Key caps, gamepad glyphs, mouse symbols, the tap hand and the walk pad are drawn by
//! `da_ui_rendering::icons`. This crate has no drawing code, so [`build`] asks a
//! [`HudPainter`] for them ([`Symbol`]). `da_ui_rendering::hud::Painter` implements it.

pub(crate) mod bubble;
mod corner;
pub(crate) mod draw;
pub mod frame_graph;
mod health;
pub(crate) mod hologram;
pub(crate) mod inventory;
mod legend;
pub(crate) mod paused;
mod play;
pub mod roller;
pub(crate) mod title;
pub mod title_logo;
pub(crate) mod too_small;
mod touch;

#[cfg(test)]
pub(crate) mod tests;

use crate::a11y::A11yNode;
use crate::hit::HitRegion;
use crate::input::detect::InputKind;
use crate::input::prompts::{LegendItem, PromptSymbol};
use crate::input::symbols::{KeyCap, MouseSymbol, PadGlyph};
use crate::layout::{Layout, Viewport};
use crate::{DrawItem, IntRect, Part, PartId, PointF, RectF, TextMeasure, WidgetId};

pub use da_frontend::ItemKind;
pub use title::TitleArt;

/// The tiles in each row of the [`TextureId::Tiles`] atlas.
///
/// [`TextureId::Tiles`]: crate::TextureId::Tiles
pub const TILES_PER_ROW: u32 = 64;

/// The journal sprite in the [`TextureId::Art`] texture.
///
/// [`TextureId::Art`]: crate::TextureId::Art
pub const ART_JOURNAL: IntRect = IntRect::new(0, 0, 32, 32);

/// The source rect of `tile` in the [`TextureId::Tiles`] atlas.
///
/// [`TextureId::Tiles`]: crate::TextureId::Tiles
#[must_use]
pub fn tile_source(tile: u16) -> IntRect {
    let tile = u32::from(tile);
    let side = crate::layout::GAME_TILE;
    #[expect(
        clippy::cast_possible_wrap,
        reason = "64 × 32 and 1024 rows × 32 fit in i32"
    )]
    IntRect::new(
        ((tile % TILES_PER_ROW) * side) as i32,
        ((tile / TILES_PER_ROW) * side) as i32,
        side,
        side,
    )
}

/// One inventory item.
#[derive(Clone, Debug, PartialEq)]
pub struct HudItem {
    /// The tile of the item (`Play::hud().inventory`).
    pub tile: u16,
    /// `Play::item_name`.
    pub name: String,
    /// `ItemKind::of` (the use action: Equip, Take it, Use it).
    pub kind: ItemKind,
}

/// The speech bubble.
#[derive(Clone, Debug, PartialEq)]
pub struct BubbleState {
    /// The text, with its item mentions marked ([`crate::mention::mark`]).
    pub text: String,
    /// The play-area pixel (game px, 0 to 287) where the chevron points.
    pub anchor_x: i32,
    pub anchor_y: i32,
    /// `TextBubble::scroll`: the first line that shows, in lines of the bubble of the
    /// original. The bubble scrolls to the same part of its own lines.
    pub scroll: usize,
    /// `TextBubble::last_scroll`: the largest `scroll`.
    pub last_scroll: usize,
}

/// Which quarters of the walk pad are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag for each quarter of the pad"
)]
pub struct WalkHeld {
    pub up: bool,
    pub right: bool,
    pub down: bool,
    pub left: bool,
}

/// The touch controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TouchState {
    pub walk: WalkHeld,
    /// Where the stick (the center circle) of the walk pad is, in thousandths of the pad
    /// size from its center.
    pub knob: [i16; 2],
    pub attack_held: bool,
    pub attack: AttackMode,
}

/// What the Attack button of the touch controls does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AttackMode {
    #[default]
    Attack,
    /// A text shows: the button reads "Continue".
    Continue,
    /// A found item blinks: the press takes it, also with no weapon (the attack button of
    /// the original takes it, `da_engine::state`). The button reads "Take".
    Take,
    /// The button holds the push button, or will on a press: the hero faces a pushable
    /// object (answer E2). It reads "Push".
    Push,
    /// No weapon, no text and no pushable object: a press does nothing (the engine attacks
    /// only with a weapon, `da_engine::attack::start`), so the button is dimmed.
    Off,
}

impl AttackMode {
    /// The mode of the first true condition of `rules`; [`Self::Off`] when none is true.
    #[must_use]
    pub fn first(rules: &[(bool, Self)]) -> Self {
        rules
            .iter()
            .find(|(condition, _)| *condition)
            .map_or(Self::Off, |&(_, mode)| mode)
    }
}

/// An item that the pointer carries out of the inventory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragState {
    /// The index of the item in [`HudState::items`].
    pub item: usize,
    /// The pointer, in device px.
    pub at: PointF,
    /// The pointer is over the weapon box (a weapon only: "drop to equip").
    pub over_weapon: bool,
}

/// Everything the HUD shows in one frame. The UI fills it from `da_frontend::Play`.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent states of the game, each with its own place on the screen"
)]
pub struct HudState {
    /// The frame number of the play-area picture ([`TextureId::GameView`]).
    ///
    /// [`TextureId::GameView`]: crate::TextureId::GameView
    pub game_frame: u64,
    /// The walls of the play area, or `None` when the ring has no wall.
    pub game_walls: Option<crate::fog::GameWalls>,
    /// `Play::hud().health_level` (1 to 3) and `health_points` (0 to 100).
    pub health_level: i16,
    pub health_points: i16,
    /// The roll of the health percent after a change ([`roller`]), else `None`.
    pub health_roll: Option<roller::HealthRoll>,
    pub weapon: Option<HudItem>,
    /// The charge of the weapon (what is left, and a full charge), for the weapons of
    /// *Yoda Stories* that use it up.
    pub weapon_charge: Option<(u16, u16)>,
    pub items: Vec<HudItem>,
    /// The index of the selected item in `items`.
    pub selected: Option<usize>,
    /// The scroll of the inventory list in CSS px (down, or right for the one-row mode).
    pub inventory_scroll: f32,
    /// The input that the prompts show (the last used device).
    pub input: InputKind,
    /// The controls legend for `input` ([`crate::input::prompts::legend_items`]).
    pub legend: Vec<LegendItem>,
    /// The prompts of the item actions for keyboard and gamepad: previous, next, use.
    pub item_prompts: ItemPrompts,
    /// The badges of the corner buttons (keyboard, gamepad); `None` shows no badge.
    pub map_prompt: Option<PromptSymbol>,
    pub journal_prompt: Option<PromptSymbol>,
    /// The prompt of "Continue" in the bubble.
    pub continue_prompt: Option<PromptSymbol>,
    /// The tile of the item that opens the world map, on the map button.
    pub map_tile: u16,
    /// The player has the map item: the map button is not dimmed.
    pub map_available: bool,
    /// `Play::muted`.
    pub muted: bool,
    pub paused: bool,
    /// A save was just written: the banner "Game saved" shows, in this step of its
    /// animation.
    pub saved: Option<paused::SavedLook>,
    /// Push mode of the Siri Remote is on (a held Play/Pause): the selected-item panel says so.
    pub push_mode: bool,
    /// The part of the hold of Play/Pause for push mode (`RemoteInput::push_hold`), in
    /// steps of 5 %: the HOLD tag of the legend fills with it.
    pub push_hold: Option<u8>,
    pub bubble: Option<BubbleState>,
    pub touch: TouchState,
    /// Debug mode: the badge shows this zone number.
    pub debug_zone: Option<u16>,

    /// The picture of the game name in the title block; `None` shows the name as text.
    pub title_art: Option<TitleArt>,
    /// Debug mode with [`da_frontend::Toggle::FrameStats`]: the frame graph shows in place of
    /// the controls legend (or of the walk hint), and the game place in place of the item
    /// hint.
    pub frame_graph: Option<frame_graph::FrameGraph>,
    /// The element under the pointer and the element with the keyboard focus.
    pub hover: Option<WidgetId>,
    pub focus: Option<WidgetId>,
    pub drag: Option<DragState>,
    /// The item whose name shows in a tooltip (icon tiles, after a tap or a drag; the UI
    /// hides it after 1.5 s).
    pub tooltip: Option<usize>,
}

/// The prompts of the item actions for keyboard and gamepad.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemPrompts {
    pub previous: Option<PromptSymbol>,
    pub next: Option<PromptSymbol>,
    pub use_item: Option<PromptSymbol>,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            game_frame: 0,
            game_walls: None,
            health_level: 1,
            health_points: 0,
            health_roll: None,
            weapon: None,
            weapon_charge: None,
            items: Vec::new(),
            selected: None,
            inventory_scroll: 0.0,
            input: InputKind::Keyboard,
            legend: Vec::new(),
            item_prompts: ItemPrompts::default(),
            map_prompt: None,
            journal_prompt: None,
            continue_prompt: None,
            map_tile: 0,
            map_available: false,
            muted: false,
            paused: false,
            saved: None,
            push_mode: false,
            push_hold: None,
            bubble: None,
            touch: TouchState::default(),
            debug_zone: None,

            title_art: None,
            frame_graph: None,
            hover: None,
            focus: None,
            drag: None,
            tooltip: None,
        }
    }
}

/// One input symbol that `da_ui_rendering::icons` draws. Sizes are in CSS px.
#[derive(Clone, Debug, PartialEq)]
pub enum Symbol {
    KeyCap(KeyCap),
    /// `size`: the side of the round face buttons (26 in the JS UI).
    Pad {
        glyph: PadGlyph,
        size: f32,
    },
    Mouse(MouseSymbol),
    /// The HOLD tag after a pad glyph: an outlined cap with "HOLD" (answer D2). The HUD
    /// draws it, not the renderer.
    HoldTag,
    /// The tap hand, `height` high. `dark`: on a dark panel (gold surface), else on paper.
    Tap {
        height: f32,
        dark: bool,
    },
    /// The walk pad of `size`, with the held quarters lit and its stick moved by `knob`
    /// thousandths of `size`.
    WalkPad {
        size: f32,
        held: WalkHeld,
        knob: [i16; 2],
    },
}

/// The text and symbol services of the renderer.
pub trait HudPainter: TextMeasure {
    /// The size of `symbol` in device px, for `scale` device px per CSS px.
    fn symbol_size(&self, symbol: &Symbol, scale: f32) -> (f32, f32);
    /// The items of `symbol` centered in `rect` (device px).
    fn symbol(&self, symbol: &Symbol, rect: RectF, scale: f32) -> Vec<DrawItem>;
}

/// The ids of the HUD parts, for [`Part::id`]. The HUD uses 100 to 199.
pub mod part_id {
    use crate::PartId;
    pub const BACKGROUND: PartId = PartId(100);
    pub const PLAY: PartId = PartId(101);
    pub const TITLE: PartId = PartId(102);
    pub const HEALTH: PartId = PartId(103);
    pub const INVENTORY: PartId = PartId(104);
    pub const ITEM_PROMPT: PartId = PartId(105);
    pub const LEGEND: PartId = PartId(106);
    pub const WALK_HINT: PartId = PartId(107);
    pub const MAP_BUTTON: PartId = PartId(108);
    pub const JOURNAL_BUTTON: PartId = PartId(109);
    pub const TOUCH: PartId = PartId(110);
    pub const BUBBLE: PartId = PartId(111);
    pub const TOOLTIP: PartId = PartId(113);
    pub const DRAG: PartId = PartId(114);
    pub const TOO_SMALL: PartId = PartId(115);
    pub const PAUSED_BLUR: PartId = PartId(116);
    pub const PAUSED_BADGE: PartId = PartId(117);
    pub const FRAME_GRAPH: PartId = PartId(118);
    pub const SAVED: PartId = PartId(119);
    /// The blur behind the speech of the hologram: a part of its own, so that the GPU keeps it.
    pub const BUBBLE_BLUR: PartId = PartId(120);
}

/// The ids of the HUD elements, for hit regions and accessibility nodes. The HUD uses 1000
/// to 1999; item `i` is [`widget_id::ITEM_FIRST`] + `i`.
pub mod widget_id {
    use crate::WidgetId;
    pub const VIEW: WidgetId = WidgetId(1000);
    pub const TITLE: WidgetId = WidgetId(1001);
    pub const SOUND: WidgetId = WidgetId(1002);
    pub const OPTIONS: WidgetId = WidgetId(1004);
    pub const PAUSED: WidgetId = WidgetId(1005);
    pub const DEBUG_BADGE: WidgetId = WidgetId(1006);
    pub const HEALTH: WidgetId = WidgetId(1007);
    pub const WEAPON: WidgetId = WidgetId(1008);
    pub const INVENTORY: WidgetId = WidgetId(1009);
    pub const ITEM_PROMPT: WidgetId = WidgetId(1010);
    pub const LEGEND: WidgetId = WidgetId(1011);
    pub const WALK_HINT: WidgetId = WidgetId(1012);
    pub const MAP_BUTTON: WidgetId = WidgetId(1013);
    pub const JOURNAL_BUTTON: WidgetId = WidgetId(1014);
    pub const WALK_PAD: WidgetId = WidgetId(1015);
    pub const ATTACK: WidgetId = WidgetId(1016);
    pub const BUBBLE: WidgetId = WidgetId(1017);
    pub const BUBBLE_TEXT: WidgetId = WidgetId(1018);
    pub const BUBBLE_CONTINUE: WidgetId = WidgetId(1019);
    pub const TOO_SMALL: WidgetId = WidgetId(1021);
    pub const CONTINUE_SMALLER: WidgetId = WidgetId(1022);
    pub const TITLE_BLOCK: WidgetId = WidgetId(1023);
    pub const HEALTH_RING: WidgetId = WidgetId(1024);
    pub const FRAME_GRAPH: WidgetId = WidgetId(1027);
    /// The banner "Game saved".
    pub const SAVED: WidgetId = WidgetId(1028);
    /// Legend item `i` is `LEGEND_ITEM_FIRST + i` (at most 16).
    pub const LEGEND_ITEM_FIRST: WidgetId = WidgetId(1050);
    pub const ITEM_LIST: WidgetId = WidgetId(1026);
    /// Item `i` is `ITEM_FIRST + i` (at most 800).
    pub const ITEM_FIRST: WidgetId = WidgetId(1200);
    pub const ITEM_END: WidgetId = WidgetId(2000);
}

/// What a HUD element does, for the UI to call the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudTarget {
    /// The clear view: walk, use the selected item there.
    View,
    /// Mute or unmute.
    Sound,
    Options,
    /// Select the item `index`, or put it back if it is the selected one.
    Item(usize),
    /// The weapon box (drop target for a weapon).
    Weapon,
    MapButton,
    JournalButton,
    WalkPad,
    Attack,
    /// The bubble text: continue (a click on the bubble continues).
    BubbleContinue,
    /// The "Paused" label of the title: a click ends the pause.
    Paused,
    /// The too-small screen: "Continue with smaller tiles".
    ContinueSmaller,
}

/// The [`HudTarget`] of `id`, or `None` if the id is not an active HUD element.
#[must_use]
pub fn target(id: WidgetId) -> Option<HudTarget> {
    use widget_id as w;
    Some(match id {
        w::VIEW => HudTarget::View,
        w::SOUND => HudTarget::Sound,
        w::OPTIONS => HudTarget::Options,
        w::PAUSED => HudTarget::Paused,
        w::WEAPON => HudTarget::Weapon,
        w::MAP_BUTTON => HudTarget::MapButton,
        w::JOURNAL_BUTTON => HudTarget::JournalButton,
        w::WALK_PAD => HudTarget::WalkPad,
        w::ATTACK => HudTarget::Attack,
        w::BUBBLE | w::BUBBLE_TEXT | w::BUBBLE_CONTINUE => HudTarget::BubbleContinue,
        w::CONTINUE_SMALLER => HudTarget::ContinueSmaller,
        WidgetId(n) if (w::ITEM_FIRST.0..w::ITEM_END.0).contains(&n) => {
            HudTarget::Item(usize::try_from(n - w::ITEM_FIRST.0).ok()?)
        }
        _ => return None,
    })
}

/// The scene parts, hit regions and accessibility nodes of the HUD for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudOut {
    /// From back to front. Put them in [`crate::Scene::parts`].
    pub parts: Vec<Part>,
    /// Add them to the [`crate::hit::HitMap`] of the frame.
    pub hits: Vec<HitRegion>,
    /// The children of the root node of the game screen.
    pub a11y: Vec<A11yNode>,
    /// The number of lines of the bubble text (0 with no bubble). The UI uses it for the
    /// scroll keys: the largest scroll is `bubble_lines - 7`.
    pub bubble_lines: usize,
    /// The device px that the bubble text moves for one scroll line of the core
    /// (`BubbleState::scroll`); `None` when the bubble does not scroll.
    pub bubble_step: Option<f32>,
}

impl HudOut {
    fn push_part(&mut self, id: PartId, bounds: IntRect, items: Vec<DrawItem>) {
        if items.is_empty() {
            return;
        }
        self.parts.push(Part { id, bounds, items });
    }
}

/// The HUD of the game screen. `layout` must be supported ([`Layout::is_supported`]); else
/// the result is empty (use [`build_too_small`]).
#[must_use]
pub fn build(state: &HudState, layout: &Layout, painter: &dyn HudPainter) -> HudOut {
    build_kept(state, layout, painter, &mut HudCache::default())
}

/// The fields of [`HudState`] that the inventory reads.
type InventoryKey = (
    (Vec<HudItem>, Option<usize>, Option<HudItem>, ItemPrompts),
    (InputKind, f32, Option<DragState>, bool),
    (Option<WidgetId>, Option<WidgetId>, Option<usize>),
    (
        Option<roller::HealthRoll>,
        (i16, i16),
        Option<(u16, u16)>,
        Option<String>,
    ),
);

/// A part of the HUD with the state, the layout and the language that it comes from.
type Kept<K> = Option<(K, Layout, da_i18n::Language, HudOut)>;

/// Parts of the HUD from the frames before, with the state that they come from (see
/// [`build_kept`]): their builds measure much text.
#[derive(Debug, Default)]
pub struct HudCache {
    legend: Kept<(Vec<LegendItem>, InputKind, Option<u8>)>,
    health: Kept<InventoryKey>,
    inventory: Kept<InventoryKey>,
}

/// Puts into `out` the output of `build`: the kept output when `key` and `layout` are
/// the same as when it was kept. With debug assertions, it builds again and checks that the
/// kept output is the same: a key that misses a field fails the tests.
fn kept<K: PartialEq>(
    slot: &mut Kept<K>,
    key: K,
    layout: &Layout,
    out: &mut HudOut,
    build: impl Fn(&mut HudOut),
) {
    let language = da_i18n::current();
    let fresh = |slot: &mut Kept<K>, key: K| {
        let mut piece = HudOut::default();
        build(&mut piece);
        *slot = Some((key, layout.clone(), language, piece));
    };
    match slot {
        Some((old_key, old_layout, old_language, piece))
            if *old_key == key && old_layout == layout && *old_language == language =>
        {
            if cfg!(debug_assertions) {
                let mut check = HudOut::default();
                build(&mut check);
                assert_eq!(
                    check, *piece,
                    "a kept HUD part is not the same as a new build"
                );
            }
        }
        _ => fresh(slot, key),
    }
    if let Some((.., piece)) = slot {
        out.parts.extend(piece.parts.iter().cloned());
        out.hits.extend(piece.hits.iter().copied());
        out.a11y.extend(piece.a11y.iter().cloned());
    }
}

/// As [`build`], with the health, the inventory and the legend from `cache` when their
/// state did not change.
#[must_use]
pub fn build_kept(
    state: &HudState,
    layout: &Layout,
    painter: &dyn HudPainter,
    cache: &mut HudCache,
) -> HudOut {
    let mut out = HudOut::default();
    if !layout.is_supported() {
        return out;
    }
    let ctx = draw::Ctx::new(layout, painter);
    play::build(&mut out, state, &ctx);
    paused::build_blur(&mut out, state, &ctx);
    title::build(&mut out, state, &ctx);
    let mut inventory_key = (
        (
            state.items.clone(),
            state.selected,
            state.weapon.clone(),
            state.item_prompts.clone(),
        ),
        (
            state.input,
            state.inventory_scroll,
            state.drag,
            state.push_mode,
        ),
        (state.hover, state.focus, state.tooltip),
        (
            state.health_roll,
            (state.health_level, state.health_points),
            state.weapon_charge,
            state
                .frame_graph
                .as_ref()
                .and_then(frame_graph::FrameGraph::place_text),
        ),
    );
    // The health part reads only fields of this key. The inventory reads the health only in
    // the status line of the compact portrait layout: the health roll changes each frame
    // while it turns, so out of that layout the inventory key has no health.
    kept(
        &mut cache.health,
        inventory_key.clone(),
        layout,
        &mut out,
        |piece| health::build(piece, state, &ctx),
    );
    inventory_key.3.2 = None;
    if layout.kind != crate::layout::LayoutKind::CompactPortrait {
        inventory_key.3.0 = None;
        inventory_key.3.1 = (0, 0);
    }
    kept(
        &mut cache.inventory,
        inventory_key,
        layout,
        &mut out,
        |piece| {
            inventory::build(piece, state, &ctx);
        },
    );
    if state.frame_graph.is_some() {
        frame_graph::build(&mut out, state, &ctx);
    } else {
        let legend_key = (state.legend.clone(), state.input, state.push_hold);
        kept(&mut cache.legend, legend_key, layout, &mut out, |piece| {
            legend::build(piece, state, &ctx);
        });
    }
    corner::build(&mut out, state, &ctx);
    touch::build(&mut out, state, &ctx);
    bubble::build(&mut out, state, &ctx);
    paused::build_badge(&mut out, state, &ctx);
    paused::build_saved(&mut out, state, &ctx);
    inventory::build_drag(&mut out, state, &ctx);
    out
}

/// The "Make the window larger" screen for a window with no layout, with the button
/// "Continue with smaller tiles".
#[must_use]
pub fn build_too_small(viewport: &Viewport, painter: &dyn HudPainter) -> HudOut {
    too_small::build(viewport, painter)
}
