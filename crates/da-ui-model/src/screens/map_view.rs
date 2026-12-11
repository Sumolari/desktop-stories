//! The full world map screen (`docs/ui-rework/decisions/world-map.md`; boards `MapStyles`
//! style B, `MapFullDialog`, `JournalSections` "Map bubbles", `InputPrompts`): the terrain chart
//! with its hatching, the marks and the hero pin, the selection with keys and the gamepad,
//! the details bubble of the selected place, the map key and the prompts of the input. A
//! port of `web/ui/screens/map/{screen.js,draw.js,map.css}` (read them with
//! `git show 43f7f98:<file>`). The logic without drawing is in [`crate::map`].
//!
//! # State
//!
//! [`MapScreen`] keeps the selected cell, the open state of the details, the held gamepad
//! direction with its repeat, the terrain of each zone (the core computes it from the zone
//! tiles, so the screen asks one time for each zone) and the geometry of the last build for
//! the pointer.
//!
//! # Wiring API (for `Ui`, a later step)
//!
//! - Open: push [`crate::screens::ScreenId::Map`] (only when `Play::has_map`; the stack
//!   pauses the game) and call [`MapScreen::reset`]. The selection starts on the hero cell.
//! - Each frame, while the map is the top screen: read `Play::world_map` again (debug tools
//!   change it; `None` closes the screen), make the prompts with [`map_prompts`] for the
//!   current input, and call [`MapScreen::build`] with a [`MapView`]. `terrain` is
//!   `Play::zone_terrain`; `item_name` is `Play::item_name`; `miniatures` is
//!   [`crate::map::MapSettings::real_miniatures`] with `Play::debug_mode`. Give
//!   [`MapScreen::tick`] the time of the frame for the repeat of a held gamepad direction.
//! - [`MapOut`]: put `part` in the scene, `hits` in the hit regions, `node` as the only
//!   child of the window node, and `focus` as the AccessKit focus.
//! - Textures: [`MapOut::tiles`] has the item tiles of the bubble (the needed item and the
//!   people): add them to the tiles of the [`crate::TextureId::Tiles`] atlas.
//!   [`MapOut::miniatures`] has the zones of the real zone pictures (debug switch on): for
//!   each zone that the host does not have, send a request in the way of
//!   `HostRequest::UploadPicture` (proposal: a new `HostRequest::UploadMiniature(zone)`);
//!   the host gets the pixels with [`miniature_picture`] and uploads them as the texture
//!   [`miniature_texture`]. Forget the uploaded zones on `Ui::textures_lost`.
//! - A key down: [`MapScreen::key`] with the binding table (`Play::binding_table`). The
//!   walk keys and the arrows select a place (also the repeats of the key); the action key
//!   (E) and Enter open and close the details; the close key (Q) and Esc close the details,
//!   then the map; the item key (F) is "Read in People". On [`MapInput::Unused`] give the
//!   key to the next step (the map key of the core closes the map).
//! - Gamepad: [`MapScreen::pad_down`] and [`MapScreen::pad_up`] for each control that goes
//!   down and up. The D-pad and the left stick select; A (south) opens and closes the
//!   details; B (east) closes the details, then the map; X (west) is "Read in People".
//! - Pointer: [`MapScreen::pointer_move`] for each mouse move (it selects the place under
//!   the pointer while the details are closed); [`MapScreen::click`] with the hit region of
//!   a press and release (a place opens its details; out of the bubble the details close).
//! - Accessibility: [`MapScreen::a11y_action`].
//!
//! [`MapInput::Close`]: close the map screen. [`MapInput::ReadInPeople`]: open the journal
//! on the People section at the talks of that zone. The journal is not ported yet (phase
//! 5d), so `Ui` does nothing with it now.
//!
//! # Ids
//!
//! The map uses the widget ids 8000 to 8999 ([`ids`]) and the part id [`PART`] (270).

pub(crate) mod bubble;
mod chart;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::time::Duration;

use da_frontend::{BindingTable, Chord, KeyStyle, MapOverview, Play, Terrain, UiAction};
use da_input::{Control, ControlKind, Direction8, GamepadButton, GamepadStyle, KeyCode, Stick};

pub use chart::{Chart, MINIATURE_SIDE, cell_rect, draw_chart, draw_sample, miniature_texture};

use crate::a11y::{A11yAction, A11yNode, A11yRole};
use crate::hit::HitRegion;
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, hit, hit_circle};
use crate::hud::{HudPainter, Symbol};
use crate::input::detect::InputKind;
use crate::input::gamepad_ids::PadFamily;
use crate::input::prompts::PromptSymbol;
use crate::input::symbols::{KeyCap, MouseSymbol, gamepad_glyph};
use crate::layout::Layout;
use crate::map::{
    BubbleInfo, CellView, Direction, KeyRepeat, MINIATURE_PIXELS_PER_TILE, SIDE, bubble_info,
    cell_view, fit_cell_size, hero_cell, map_key, move_focus, place_title,
};
use crate::screens::ScreenKey;
use crate::theme::{FontRole, gold, panel, paper, rgba, text};
use crate::ui::GamePicture;
use crate::{
    DrawItem, GradientStop, IntRect, LineCap, Paint, PartId, PathCmd, PointF, RectF, Rgba, Shape,
    Stroke, WidgetId,
};

/// The scene part of the map screen.
pub const PART: PartId = PartId(270);

/// The widget ids of the map screen.
pub mod ids {
    use crate::WidgetId;
    /// The screen: a modal dialog "World map".
    pub const SCREEN: WidgetId = WidgetId(8000);
    pub const CLOSE: WidgetId = WidgetId(8001);
    pub const TITLE: WidgetId = WidgetId(8002);
    pub const PAUSED: WidgetId = WidgetId(8003);
    /// The list of places.
    pub const CHART: WidgetId = WidgetId(8004);
    pub const BUBBLE: WidgetId = WidgetId(8005);
    pub const READ: WidgetId = WidgetId(8006);
    pub const BUBBLE_CLOSE: WidgetId = WidgetId(8007);
    pub const KEY: WidgetId = WidgetId(8008);
    pub const PROMPTS: WidgetId = WidgetId(8009);
    pub const BUBBLE_TITLE: WidgetId = WidgetId(8010);
    pub const BUBBLE_TEXT: WidgetId = WidgetId(8011);
    pub const BUBBLE_PEOPLE: WidgetId = WidgetId(8012);
    pub const BUBBLE_HERE: WidgetId = WidgetId(8013);
    /// The cells: `CELL_FIRST + index` (100 cells).
    pub const CELL_FIRST: u64 = 8100;
    /// The entries of the map key.
    pub const KEY_ITEM_FIRST: u64 = 8300;
    /// The prompts.
    pub const PROMPT_ITEM_FIRST: u64 = 8400;
}

/// The widget id of the cell `index`.
#[must_use]
pub fn cell_id(index: usize) -> WidgetId {
    WidgetId(ids::CELL_FIRST + u64::try_from(index).unwrap_or(u64::MAX - ids::CELL_FIRST))
}

/// The cell of the widget id `id`, if it is a cell.
#[must_use]
pub fn cell_of(id: WidgetId) -> Option<usize> {
    let index = id.0.checked_sub(ids::CELL_FIRST)?;
    usize::try_from(index)
        .ok()
        .filter(|&index| index < SIDE * SIDE)
}

/// What an input did on the map screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapInput {
    /// The screen did not use the input: give it to the next step.
    Unused,
    /// The screen used the input: draw a new frame.
    Used,
    /// Close the map screen.
    Close,
    /// "Read in People": open the journal on the talks of the people of `zone`.
    ReadInPeople { zone: u16 },
}

/// The prompt symbols of the map for one input, from [`map_prompts`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapPrompts {
    pub input: Option<InputKind>,
    /// "Select a place" (the walk keys, the stick, the left mouse button).
    pub select: Option<PromptSymbol>,
    /// "View details" and "Close details", and "Close" in the bubble.
    pub details: Option<PromptSymbol>,
    /// "Close the map".
    pub close: Option<PromptSymbol>,
    /// The symbol on "Read in People".
    pub read: Option<PromptSymbol>,
}

/// The prompts of the map for `input`, from the bindings of the player (keyboard) or the
/// fixed buttons of the map (gamepad: A, B, X; journal decision "Read in People uses X").
#[must_use]
pub fn map_prompts(
    input: InputKind,
    table: &BindingTable,
    family: PadFamily,
    key_style: KeyStyle,
) -> MapPrompts {
    let caps = |action| {
        let chord = table.prompt_chord(action, ControlKind::Keyboard)?;
        Some(
            chord
                .key_caps(key_style, GamepadStyle::Generic)
                .iter()
                .map(|cap| KeyCap::of(cap))
                .collect::<Vec<_>>(),
        )
    };
    let keys = |action| caps(action).map(|chord| PromptSymbol::Keys(vec![chord]));
    let glyph = |button| gamepad_glyph(Control::Gamepad(button), family).map(PromptSymbol::Pad);
    match input {
        InputKind::Keyboard => {
            let walk: Vec<_> = [
                Direction8::Up,
                Direction8::Left,
                Direction8::Down,
                Direction8::Right,
            ]
            .into_iter()
            .filter_map(|direction| caps(UiAction::Walk(direction)))
            .collect();
            MapPrompts {
                input: Some(input),
                select: (!walk.is_empty()).then_some(PromptSymbol::Keys(walk)),
                details: keys(UiAction::Interact),
                close: keys(UiAction::CloseDialog),
                read: keys(UiAction::UseItem),
            }
        }
        InputKind::Gamepad => {
            let select = table
                .prompt_chord(UiAction::Walk(Direction8::Up), ControlKind::Gamepad)
                .and_then(|chord| gamepad_glyph(chord.control, family))
                .or_else(|| gamepad_glyph(Control::Stick(Stick::Left, Direction8::Up), family))
                .map(PromptSymbol::Pad);
            MapPrompts {
                input: Some(input),
                select,
                details: glyph(GamepadButton::South),
                close: glyph(GamepadButton::East),
                read: glyph(GamepadButton::West),
            }
        }
        InputKind::Mouse => MapPrompts {
            input: Some(input),
            select: Some(PromptSymbol::Mouse(MouseSymbol::Left)),
            ..MapPrompts::default()
        },
        InputKind::Touch => MapPrompts {
            input: Some(input),
            ..MapPrompts::default()
        },
    }
}

/// The real picture of `zone` for the texture [`miniature_texture`].
#[must_use]
pub fn miniature_picture(play: &Play, zone: u16) -> Option<GamePicture> {
    let picture = play.zone_miniature(zone, MINIATURE_PIXELS_PER_TILE)?;
    Some(GamePicture {
        texture: miniature_texture(zone),
        width: u32::try_from(picture.width).ok()?,
        height: u32::try_from(picture.height).ok()?,
        rgba: picture.rgba,
    })
}

/// What [`MapScreen::build`] needs.
pub struct MapView<'a> {
    pub layout: &'a Layout,
    pub painter: &'a dyn HudPainter,
    /// `Play::world_map`.
    pub map: &'a MapOverview,
    pub input: InputKind,
    pub prompts: &'a MapPrompts,
    /// The real zone pictures in place of the terrain colors.
    pub miniatures: bool,
    /// `Play::zone_terrain`. The screen keeps each result.
    pub terrain: &'a dyn Fn(u16) -> Option<Terrain>,
    /// `Play::item_name`.
    pub item_name: &'a dyn Fn(u16) -> String,
}

/// The result of [`MapScreen::build`].
#[derive(Clone, Debug)]
pub struct MapOut {
    pub part: crate::Part,
    pub hits: Vec<HitRegion>,
    pub node: A11yNode,
    /// The AccessKit focus: the selected place.
    pub focus: Option<WidgetId>,
    /// The zones of the real zone pictures that the chart shows, sorted.
    pub miniatures: Vec<u16>,
    /// The item tiles that the bubble shows, sorted.
    pub tiles: Vec<u16>,
}

/// The view state of the map screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapScreen {
    focus: Option<usize>,
    details: bool,
    held: Option<(Control, Direction)>,
    repeat: KeyRepeat,
    terrains: BTreeMap<u16, Option<Terrain>>,
    /// The map of the last build.
    map: Option<MapOverview>,
    /// The top left corner of the cells and the cell side at the last build, in device px.
    origin: PointF,
    cell: f32,
}

/// The CSS sizes of the screen for one window (`map.css`).
#[derive(Clone, Copy)]
struct Metrics {
    small: bool,
    portrait: bool,
    short_landscape: bool,
}

impl Metrics {
    fn gap(self) -> f32 {
        if self.small { 8.0 } else { 12.0 }
    }

    fn body_gap(self) -> f32 {
        if self.small || self.portrait {
            14.0
        } else {
            28.0
        }
    }

    fn title(self) -> f32 {
        if self.small { 18.0 } else { 24.0 }
    }

    fn header_pad(self) -> f32 {
        if self.small { 6.0 } else { 10.0 }
    }

    fn key_font(self) -> f32 {
        if self.small { 12.0 } else { 14.0 }
    }

    fn key_sample(self) -> f32 {
        if self.small { 18.0 } else { 28.0 }
    }
}

/// `clamp(min, value, max)` of CSS.
fn clamp(value: f32, min: f32, max: f32) -> f32 {
    value.max(min).min(max)
}

/// The torn sides of `.map-paper` (`clip-path`), in parts of the width and height.
const PAPER_TORN: [(f32, f32); 16] = [
    (0.0, 0.01),
    (0.24, 0.0),
    (0.51, 0.01),
    (0.77, 0.0),
    (1.0, 0.01),
    (0.99, 0.26),
    (1.0, 0.52),
    (0.99, 0.77),
    (1.0, 0.99),
    (0.76, 1.0),
    (0.49, 0.99),
    (0.23, 1.0),
    (0.0, 0.99),
    (0.01, 0.75),
    (0.0, 0.50),
    (0.01, 0.24),
];

/// The map key and the prompts, under or next to the map.
struct Aside {
    key: Vec<Vec<crate::map::KeyEntry>>,
    prompts: Vec<(Vec<Symbol>, &'static str, String)>,
}

impl MapScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the view state; call it when the map opens. The terrains stay: they do not
    /// change during the program.
    pub fn reset(&mut self) {
        *self = Self {
            terrains: std::mem::take(&mut self.terrains),
            ..Self::default()
        };
    }

    /// The selected cell at the last build.
    #[must_use]
    pub const fn focus(&self) -> Option<usize> {
        self.focus
    }

    /// The details bubble of the selected place shows.
    #[must_use]
    pub const fn details(&self) -> bool {
        self.details
    }

    fn views(&mut self, view: &MapView<'_>) -> Vec<CellView> {
        view.map
            .cells
            .iter()
            .map(|cell| {
                let terrain = cell.zone.and_then(|zone| {
                    *self
                        .terrains
                        .entry(zone)
                        .or_insert_with(|| (view.terrain)(zone))
                });
                cell_view(cell, terrain)
            })
            .collect()
    }

    fn has_zone(&self, index: usize) -> bool {
        self.map
            .as_ref()
            .and_then(|map| map.cells.get(index))
            .is_some_and(|cell| cell.zone.is_some())
    }

    /// The screen, its hit regions and its accessibility nodes.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the parts of the screen keeps their order clear"
    )]
    pub fn build(&mut self, view: &MapView<'_>) -> MapOut {
        let layout = view.layout;
        let viewport = &layout.viewport;
        let ctx = Ctx {
            layout,
            dpr: viewport.dpr,
            #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
            s: viewport.dpr as f32,
            painter: view.painter,
        };
        let k = ctx.s;
        #[expect(clippy::cast_possible_truncation, reason = "window sizes fit in f32")]
        let (width, height) = (viewport.width as f32, viewport.height as f32);
        let metrics = Metrics {
            small: height <= 500.0 || width <= 500.0,
            portrait: width <= height,
            short_landscape: height <= 500.0 && width > height,
        };
        #[expect(clippy::cast_possible_truncation, reason = "insets fit in f32")]
        let safe = |inset: f64, min: f32| (inset as f32).max(min);
        let inner = RectF::new(
            safe(viewport.safe_area.left, 16.0),
            safe(viewport.safe_area.top, 12.0),
            width - safe(viewport.safe_area.left, 16.0) - safe(viewport.safe_area.right, 16.0),
            height - safe(viewport.safe_area.top, 12.0) - safe(viewport.safe_area.bottom, 12.0),
        );
        let dev = |rect: RectF| RectF::new(rect.x * k, rect.y * k, rect.width * k, rect.height * k);

        self.map = Some(view.map.clone());
        let cells = view.map.cells.len();
        let focus = self
            .focus
            .filter(|&focus| focus < cells)
            .unwrap_or_else(|| hero_cell(view.map).min(cells.saturating_sub(1)));
        self.focus = Some(focus);
        if !self.has_zone(focus) {
            self.details = false;
        }
        let views = self.views(view);

        let mut items = vec![DrawItem::Fill {
            shape: Shape::Rect(RectF::new(0.0, 0.0, width * k, height * k)),
            paint: Paint::Solid(panel::P0),
        }];
        let mut hits = vec![hit(
            ids::SCREEN,
            RectF::new(0.0, 0.0, width * k, height * k),
            0,
            None,
        )];

        // The header: title, "Paused" and the close button.
        let header = RectF::new(inner.x, inner.y, inner.width, 44.0);
        let close = RectF::new(header.x + header.width - 44.0, header.y, 44.0, 44.0);
        let close_d = dev(close);
        items.extend(boxed(
            close_d,
            22.0 * k,
            Paint::Solid(panel::P3),
            Some((k, panel::LINE_STRONG)),
        ));
        cross(
            &mut items,
            close_d.center(),
            6.5 * k,
            3.2 * 18.0 / 24.0 * k,
            text::LIGHT,
        );
        hits.push(hit_circle(ids::CLOSE, close_d, 2, Some(0)));
        let mid = header.y + header.height / 2.0;
        let paused_text = Text::new(&ctx, "Paused", FontRole::UiBold, 12.0, panel::P0);
        let pill_w = ctx.text_width(&paused_text) / k + 20.0;
        let pill_h = 12.0 * LINE_HEIGHT_EM + 8.0;
        let pill = RectF::new(close.x - 14.0 - pill_w, mid - pill_h / 2.0, pill_w, pill_h);
        items.extend(boxed(
            dev(pill),
            pill_h / 2.0 * k,
            Paint::Solid(gold::PALE),
            None,
        ));
        items.push(ctx.text((pill.x + 10.0) * k, mid * k, paused_text));
        let title = Text::new(
            &ctx,
            "World map",
            FontRole::Title,
            metrics.title(),
            text::LIGHT,
        )
        .max((pill.x - 14.0 - header.x) * k);
        items.push(ctx.text(header.x * k, mid * k, title));
        let line_y = header.y + header.height + metrics.header_pad();
        items.push(DrawItem::Fill {
            shape: Shape::Rect(dev(RectF::new(inner.x, line_y, inner.width, 1.0))),
            paint: Paint::Solid(panel::P3),
        });

        // The body: the map stage and the aside.
        let body_top = line_y + 1.0 + metrics.gap();
        let body = RectF::new(
            inner.x,
            body_top,
            inner.width,
            (inner.y + inner.height - body_top).max(0.0),
        );
        let aside = Aside {
            key: map_key(),
            prompts: legend(view.prompts, view.input, self.details),
        };
        let (stage, aside_rect) = if metrics.portrait {
            let stage_h = body.width.min(body.height * 0.62);
            let top = body.y + stage_h + metrics.body_gap();
            (
                RectF::new(body.x, body.y, body.width, stage_h),
                RectF::new(
                    body.x,
                    top,
                    body.width,
                    (body.y + body.height - top).max(0.0),
                ),
            )
        } else {
            let aside_w = if metrics.short_landscape {
                clamp(width * 0.34, 220.0, 320.0)
            } else {
                clamp(width * 0.30, 240.0, 440.0)
            };
            let stage_w = (body.width - aside_w - metrics.body_gap()).max(0.0);
            (
                RectF::new(body.x, body.y, stage_w, body.height),
                RectF::new(
                    body.x + stage_w + metrics.body_gap(),
                    body.y,
                    aside_w,
                    body.height,
                ),
            )
        };

        // The paper and the chart.
        let room = stage.width.min(stage.height);
        let pad = clamp((room * 0.045).round(), 8.0, 36.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "window sizes are small and not negative here"
        )]
        let cell_css = fit_cell_size(
            (stage.width - 2.0 * pad).max(0.0) as u32,
            (stage.height - 2.0 * pad).max(0.0) as u32,
            u32::try_from(SIDE).unwrap_or(10),
            12,
        );
        #[expect(clippy::cast_precision_loss, reason = "a small cell size")]
        let cell_css = cell_css as f32;
        #[expect(clippy::cast_precision_loss, reason = "the map has 10 cells on a side")]
        let map_css = SIDE as f32 * cell_css;
        let paper_rect = RectF::new(
            stage.x + (stage.width - map_css - 2.0 * pad) / 2.0,
            stage.y + (stage.height - map_css - 2.0 * pad) / 2.0,
            map_css + 2.0 * pad,
            map_css + 2.0 * pad,
        );
        let paper_d = dev(paper_rect);
        map_paper(&mut items, paper_d, k);
        self.origin = PointF::new((paper_rect.x + pad) * k, (paper_rect.y + pad) * k);
        self.cell = cell_css * k;
        let show_ring = view.input != InputKind::Touch || self.details;
        let chart = Chart {
            map: view.map,
            views: &views,
            origin: self.origin,
            cell: self.cell,
            focus: show_ring.then_some(focus),
            miniatures: view.miniatures,
        };
        items.push(DrawItem::PushClip(Shape::Rect(paper_d)));
        draw_chart(&mut items, &chart, &ctx);
        items.push(DrawItem::PopClip);

        // The places: hit regions and accessibility nodes.
        let hero = hero_cell(view.map);
        let mut places = Vec::new();
        for (index, (cell, cell_view)) in view.map.cells.iter().zip(&views).enumerate() {
            if cell.zone.is_none() {
                continue;
            }
            let rect = chart.cell_rect(index);
            hits.push(hit(cell_id(index), rect, 1, None));
            let mut node = A11yNode::new(cell_id(index), A11yRole::ListItem)
                .with_name(place_name(*cell_view, index, index == hero))
                .with_bounds(rect.round_out());
            node.focusable = true;
            node.clickable = true;
            node.selected = Some(index == focus);
            places.push(node);
        }
        let mut chart_node = A11yNode::new(ids::CHART, A11yRole::List)
            .with_name("World map: each square is a zone")
            .with_bounds(paper_d.round_out())
            .with_children(places);
        chart_node.focusable = false;

        // The map key and the prompts.
        let (key_node, prompts_node) = draw_aside(&mut items, &ctx, &aside, aside_rect, metrics);

        let miniatures = if view.miniatures {
            let mut zones: Vec<u16> = view.map.cells.iter().filter_map(|cell| cell.zone).collect();
            zones.sort_unstable();
            zones.dedup();
            zones
        } else {
            Vec::new()
        };

        // The details bubble.
        let mut tiles = Vec::new();
        let mut bubble_node = None;
        let terrain = views.get(focus).and_then(|v| match v.ground {
            Some(crate::map::Ground::Terrain(terrain)) => Some(terrain),
            _ => None,
        });
        if self.details
            && let Some(info) = info(view.map, focus, terrain)
        {
            let name = info.needed_item.map(|tile| (view.item_name)(tile));
            let out = bubble::build(
                &ctx,
                &bubble::BubbleInput {
                    info: &info,
                    item_name: name.as_deref(),
                    input: view.input,
                    prompts: view.prompts,
                    anchor: chart.cell_rect(focus),
                    bounds: dev(inner),
                    room_css: inner.width,
                },
            );
            items.extend(out.items);
            hits.extend(out.hits);
            bubble_node = Some(out.node);
            tiles.extend(info.needed_item);
            tiles.extend(info.people.iter().copied());
            tiles.sort_unstable();
            tiles.dedup();
        }

        let mut close_node = A11yNode::new(ids::CLOSE, A11yRole::Button)
            .with_name("Close the map and resume")
            .with_bounds(close_d.round_out());
        close_node.focusable = true;
        close_node.clickable = true;
        let mut screen = A11yNode::new(ids::SCREEN, A11yRole::Dialog)
            .with_name("World map")
            .with_bounds(IntRect::new(0, 0, 0, 0))
            .with_children([
                A11yNode::new(ids::TITLE, A11yRole::Heading).with_name("World map"),
                A11yNode::new(ids::PAUSED, A11yRole::Label).with_name("Paused"),
                close_node,
                chart_node,
            ]);
        screen.bounds = Some(RectF::new(0.0, 0.0, width * k, height * k).round_out());
        screen.modal = true;
        screen.children.extend(bubble_node);
        screen.children.push(key_node);
        screen.children.push(prompts_node);
        MapOut {
            part: crate::Part {
                id: PART,
                bounds: RectF::new(0.0, 0.0, width * k, height * k).round_out(),
                items,
            },
            hits,
            node: screen,
            focus: Some(cell_id(focus)),
            miniatures,
            tiles,
        }
    }

    // Changes of the selection.

    fn toggle_details(&mut self) -> MapInput {
        let on = !self.details && self.focus.is_some_and(|focus| self.has_zone(focus));
        self.details = on;
        MapInput::Used
    }

    fn back(&mut self) -> MapInput {
        if self.details {
            self.details = false;
            MapInput::Used
        } else {
            MapInput::Close
        }
    }

    fn step(&mut self, direction: Direction) -> MapInput {
        let (Some(map), Some(focus)) = (&self.map, self.focus) else {
            return MapInput::Unused;
        };
        self.focus = Some(move_focus(map, focus, direction));
        self.details = false;
        MapInput::Used
    }

    fn read(&self) -> MapInput {
        let cell = self
            .map
            .as_ref()
            .zip(self.focus)
            .and_then(|(map, focus)| map.cells.get(focus));
        match cell {
            Some(cell) if self.details && cell.visited && !cell.people.is_empty() => cell
                .zone
                .map_or(MapInput::Unused, |zone| MapInput::ReadInPeople { zone }),
            _ => MapInput::Unused,
        }
    }

    // Input.

    /// A key down. See the module doc.
    pub fn key(&mut self, key: &ScreenKey, table: &BindingTable) -> MapInput {
        let Some(code) = key.code.filter(|_| key.down) else {
            return MapInput::Unused;
        };
        let actions: Vec<UiAction> = table
            .actions(Chord {
                modifiers: key.modifiers,
                control: Control::Key(code),
            })
            .collect();
        let walk = actions.iter().find_map(|action| match action {
            UiAction::Walk(direction) => four_way(*direction),
            _ => None,
        });
        if let Some(direction) = arrow(code).or(walk) {
            return self.step(direction);
        }
        if key.repeat {
            return MapInput::Unused;
        }
        if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter)
            || actions.contains(&UiAction::Interact)
        {
            return self.toggle_details();
        }
        if code == KeyCode::Escape || actions.contains(&UiAction::CloseDialog) {
            return self.back();
        }
        if actions.contains(&UiAction::UseItem) {
            return self.read();
        }
        MapInput::Unused
    }

    /// A gamepad control went down at `now`.
    pub fn pad_down(&mut self, control: Control, now: Duration) -> MapInput {
        if let Some(direction) = pad_direction(control) {
            self.held = Some((control, direction));
            return if self.repeat.step(Some(direction), now) {
                self.step(direction)
            } else {
                MapInput::Used
            };
        }
        match control {
            Control::Gamepad(GamepadButton::South) => self.toggle_details(),
            Control::Gamepad(GamepadButton::East) => self.back(),
            Control::Gamepad(GamepadButton::West) => self.read(),
            _ => MapInput::Unused,
        }
    }

    /// A gamepad control went up at `now`.
    pub fn pad_up(&mut self, control: Control, now: Duration) -> MapInput {
        match self.held {
            Some((held, _)) if held == control => {
                self.held = None;
                self.repeat.step(None, now);
                MapInput::Used
            }
            _ if pad_direction(control).is_some() => MapInput::Used,
            _ => MapInput::Unused,
        }
    }

    /// The time of a frame: a held gamepad direction repeats
    /// ([`KeyRepeat`]: after 380 ms, then each 130 ms).
    pub fn tick(&mut self, now: Duration) -> MapInput {
        let Some((_, direction)) = self.held else {
            return MapInput::Unused;
        };
        if self.repeat.step(Some(direction), now) {
            self.step(direction)
        } else {
            MapInput::Unused
        }
    }

    /// The cell under `point` (device px) at the last build.
    fn cell_at(&self, point: PointF) -> Option<usize> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the cell side in device px is small and positive"
        )]
        let cell = self.cell.round().max(1.0) as u32;
        crate::map::cell_at(point.x - self.origin.x, point.y - self.origin.y, cell, SIDE)
    }

    /// A mouse move to `point` (device px): while the details are closed, the place under
    /// the pointer is selected.
    pub fn pointer_move(&mut self, point: PointF) -> MapInput {
        if self.details {
            return MapInput::Unused;
        }
        match self.cell_at(point) {
            Some(index) if Some(index) != self.focus && self.has_zone(index) => {
                self.focus = Some(index);
                MapInput::Used
            }
            _ => MapInput::Unused,
        }
    }

    /// A click (or a tap) on the hit region `id`.
    pub fn click(&mut self, id: WidgetId) -> MapInput {
        if let Some(index) = cell_of(id) {
            if !self.has_zone(index) || (self.focus == Some(index) && self.details) {
                self.details = false;
            } else {
                self.focus = Some(index);
                self.details = true;
            }
            return MapInput::Used;
        }
        match id {
            ids::CLOSE => MapInput::Close,
            ids::READ => self.read(),
            ids::BUBBLE_CLOSE => {
                self.details = false;
                MapInput::Used
            }
            ids::BUBBLE => MapInput::Used,
            ids::SCREEN if self.details => {
                self.details = false;
                MapInput::Used
            }
            _ => MapInput::Unused,
        }
    }

    /// An action of the accessibility layer.
    pub fn a11y_action(&mut self, action: &A11yAction) -> MapInput {
        match *action {
            A11yAction::Activate(id) => self.click(id),
            A11yAction::Focus(id) => match cell_of(id) {
                Some(index) if self.has_zone(index) => {
                    if self.focus != Some(index) {
                        self.focus = Some(index);
                        self.details = false;
                    }
                    MapInput::Used
                }
                _ => MapInput::Unused,
            },
            A11yAction::Scroll { .. }
            | A11yAction::ScrollIntoView(_)
            | A11yAction::Increment(_)
            | A11yAction::Decrement(_)
            | A11yAction::SetValue { .. } => MapInput::Unused,
        }
    }
}

/// The bubble of the cell `index`.
fn info(map: &MapOverview, index: usize, terrain: Option<Terrain>) -> Option<BubbleInfo> {
    let cell = map.cells.get(index)?;
    bubble_info(cell, terrain, index == hero_cell(map))
}

/// The accessible name of a place: its state, its row and column, and the hero.
pub(crate) fn place_name(view: CellView, index: usize, hero: bool) -> String {
    let mut name = format!(
        "{}, row {}, column {}",
        place_title(&view),
        index / SIDE + 1,
        index % SIDE + 1
    );
    if view.seal {
        name.push_str(", needs an item");
    }
    if hero {
        name.push_str(", you are here");
    }
    name
}

pub(crate) const fn four_way(direction: Direction8) -> Option<Direction> {
    match direction {
        Direction8::Up => Some(Direction::Up),
        Direction8::Down => Some(Direction::Down),
        Direction8::Left => Some(Direction::Left),
        Direction8::Right => Some(Direction::Right),
        _ => None,
    }
}

pub(crate) const fn arrow(code: KeyCode) -> Option<Direction> {
    match code {
        KeyCode::ArrowUp => Some(Direction::Up),
        KeyCode::ArrowDown => Some(Direction::Down),
        KeyCode::ArrowLeft => Some(Direction::Left),
        KeyCode::ArrowRight => Some(Direction::Right),
        _ => None,
    }
}

/// The selection direction of a D-pad button or a left stick direction.
pub(crate) const fn pad_direction(control: Control) -> Option<Direction> {
    match control {
        Control::Gamepad(GamepadButton::DPadUp) => Some(Direction::Up),
        Control::Gamepad(GamepadButton::DPadDown) => Some(Direction::Down),
        Control::Gamepad(GamepadButton::DPadLeft) => Some(Direction::Left),
        Control::Gamepad(GamepadButton::DPadRight) => Some(Direction::Right),
        Control::Stick(Stick::Left, direction) => four_way(direction),
        _ => None,
    }
}

/// The prompts of the screen: symbols, text and accessible text.
fn legend(
    prompts: &MapPrompts,
    input: InputKind,
    details: bool,
) -> Vec<(Vec<Symbol>, &'static str, String)> {
    let entry = |symbol: &PromptSymbol, words: &'static str| {
        (
            Ctx::prompt_symbols(symbol),
            words,
            format!("{}: {words}", symbol_label(symbol)),
        )
    };
    let details_text = if details {
        "Close details"
    } else {
        "View details"
    };
    match input {
        InputKind::Keyboard | InputKind::Gamepad => [
            prompts.select.as_ref().map(|s| entry(s, "Select a place")),
            prompts.details.as_ref().map(|s| entry(s, details_text)),
            prompts
                .close
                .as_ref()
                .filter(|_| !details)
                .map(|s| entry(s, "Close the map")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        InputKind::Mouse => vec![entry(
            &PromptSymbol::Mouse(MouseSymbol::Left),
            "Click a place to see what you know about it",
        )],
        InputKind::Touch => {
            let words = "Tap a place to see what you know about it";
            vec![(
                vec![Symbol::Tap {
                    height: 18.0,
                    dark: true,
                }],
                words,
                words.to_owned(),
            )]
        }
    }
}

/// The accessible text of a prompt symbol: "W A S D", "A", "Left mouse button".
fn symbol_label(symbol: &PromptSymbol) -> String {
    match symbol {
        PromptSymbol::Keys(chords) => chords
            .iter()
            .map(|chord| {
                chord
                    .iter()
                    .map(|cap| match cap {
                        KeyCap::Text(words) => words.clone(),
                        KeyCap::Icon(icon) => icon.symbol().to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(", "),
        PromptSymbol::Pad(glyph) => glyph.label(),
        PromptSymbol::Mouse(button) => button.label().to_owned(),
    }
}

/// ✕ as two lines of `half` device px from `center`.
fn cross(items: &mut Vec<DrawItem>, center: PointF, half: f32, width: f32, color: Rgba) {
    items.push(DrawItem::Stroke {
        shape: Shape::Path(vec![
            PathCmd::MoveTo(PointF::new(center.x - half, center.y - half)),
            PathCmd::LineTo(PointF::new(center.x + half, center.y + half)),
            PathCmd::MoveTo(PointF::new(center.x + half, center.y - half)),
            PathCmd::LineTo(PointF::new(center.x - half, center.y + half)),
        ]),
        stroke: Stroke {
            cap: LineCap::Round,
            ..Stroke::new(width, Paint::Solid(color))
        },
    });
}

/// `.map-paper`: the map paper with torn sides, two brown spots and an inner shadow.
fn map_paper(items: &mut Vec<DrawItem>, rect: RectF, k: f32) {
    let torn = Shape::Polygon(
        PAPER_TORN
            .iter()
            .map(|&(x, y)| PointF::new(rect.x + x * rect.width, rect.y + y * rect.height))
            .collect(),
    );
    items.push(DrawItem::Fill {
        shape: torn.clone(),
        paint: Paint::Solid(paper::MAP),
    });
    items.push(DrawItem::PushClip(torn.clone()));
    for ((cx, cy), color) in [
        ((0.18, 0.20), rgba(140, 98, 48, 0.22)),
        ((0.85, 0.85), rgba(120, 80, 36, 0.28)),
    ] {
        let center = PointF::new(rect.x + cx * rect.width, rect.y + cy * rect.height);
        let far_x = cx.max(1.0 - cx) * rect.width;
        let far_y = cy.max(1.0 - cy) * rect.height;
        items.push(DrawItem::Fill {
            shape: Shape::Rect(rect),
            paint: Paint::Radial {
                center,
                radius: 0.45 * far_x.hypot(far_y),
                stops: vec![
                    GradientStop { offset: 0.0, color },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba { a: 0, ..color },
                    },
                ],
            },
        });
    }
    items.push(DrawItem::PopClip);
    items.push(DrawItem::Shadow(crate::Shadow {
        cache: crate::CacheKey(0x4D41_5400_0000_0000 ^ u64::from(rect.width.to_bits())),
        shape: torn,
        offset: PointF::new(0.0, 0.0),
        blur_px: 40.0 * k,
        spread_px: 0.0,
        color: rgba(92, 60, 26, 0.5),
        inset: true,
    }));
}

/// The map key box and the prompts box in `rect` (CSS px); gives their nodes.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the key and the prompts, top to bottom"
)]
fn draw_aside(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    aside: &Aside,
    rect: RectF,
    metrics: Metrics,
) -> (A11yNode, A11yNode) {
    let k = ctx.s;
    let (pad_y, pad_x, inner_gap, row_gap, column_gap, item_gap) = if metrics.small {
        (10.0, 12.0, 6.0, 6.0, 10.0, 6.0)
    } else {
        (14.0, 16.0, 10.0, 10.0, 14.0, 8.0)
    };
    let font = metrics.key_font();
    let sample = metrics.key_sample();
    let row_h = sample.max(font * 1.2);
    let title_h = 12.0 * LINE_HEIGHT_EM;
    #[expect(clippy::cast_precision_loss, reason = "seven rows")]
    let rows = aside.key.len() as f32;
    let key_h = 2.0 * pad_y + title_h + inner_gap + rows * row_h + (rows - 1.0) * row_gap;

    // The prompts in lines, centered.
    let prompt_font = font;
    let prompt_gap_x = 18.0;
    let prompt_gap_y = 8.0;
    let prompt_inner = (rect.width - 2.0 * pad_x) * k;
    let entries: Vec<(f32, f32)> = aside
        .prompts
        .iter()
        .map(|(symbols, words, _)| {
            let words = Text::new(ctx, words, FontRole::Ui, prompt_font, text::MUTED);
            let w = ctx.symbols_width(symbols, 3.0) + 6.0 * k + ctx.text_width(&words);
            let h = symbols
                .iter()
                .map(|symbol| ctx.symbol_size(symbol).1)
                .fold(prompt_font * 1.5 * k, f32::max);
            (w.min(prompt_inner), h)
        })
        .collect();
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut used = 0.0;
    for (index, &(w, _)) in entries.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if used + prompt_gap_x * k + w <= prompt_inner => {
                line.push(index);
                used += prompt_gap_x * k + w;
            }
            _ => {
                lines.push(vec![index]);
                used = w;
            }
        }
    }
    let line_h: Vec<f32> = lines
        .iter()
        .map(|line| line.iter().map(|&i| entries[i].1).fold(0.0, f32::max))
        .collect();
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let prompts_h =
        (line_h.iter().sum::<f32>() + prompt_gap_y * k * lines.len().saturating_sub(1) as f32) / k
            + 2.0 * pad_y;
    let has_prompts = !entries.is_empty();
    let total = key_h + if has_prompts { 16.0 + prompts_h } else { 0.0 };
    let top = if metrics.portrait {
        rect.y
    } else {
        rect.y + ((rect.height - total) / 2.0).max(0.0)
    };
    items.push(DrawItem::PushClip(Shape::Rect(RectF::new(
        rect.x * k,
        rect.y * k,
        rect.width * k,
        rect.height * k,
    ))));

    // The map key.
    let key_rect = RectF::new(rect.x * k, top * k, rect.width * k, key_h * k);
    items.extend(boxed(
        key_rect,
        14.0 * k,
        Paint::Solid(panel::P2),
        Some((k, panel::LINE)),
    ));
    let left = (rect.x + pad_x) * k;
    let mut y = (top + pad_y) * k;
    let key_title = Text::new(ctx, "Key", FontRole::Label, 12.0, text::MUTED);
    items.push(ctx.text(left, y + title_h * k / 2.0, key_title));
    y += (title_h + inner_gap) * k;
    let column_w = ((rect.width - 2.0 * pad_x - column_gap) / 2.0) * k;
    let mut key_children = Vec::new();
    for row in &aside.key {
        for (column, entry) in row.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "two columns")]
            let x = left + column as f32 * (column_w + column_gap * k);
            let mid = y + row_h * k / 2.0;
            let sample_rect = RectF::new(x, mid - sample * k / 2.0, sample * k, sample * k);
            draw_sample(items, &entry.sample, sample_rect, ctx);
            let label = Text::new(ctx, entry.label, FontRole::Ui, font, text::LIGHT)
                .max(column_w - (sample + item_gap) * k);
            items.push(ctx.text(x + (sample + item_gap) * k, mid, label));
            let id = WidgetId(
                ids::KEY_ITEM_FIRST + u64::try_from(key_children.len()).unwrap_or_default(),
            );
            key_children.push(
                A11yNode::new(id, A11yRole::ListItem)
                    .with_name(entry.label)
                    .with_bounds(RectF::new(x, y, column_w, row_h * k).round_out()),
            );
        }
        y += (row_h + row_gap) * k;
    }
    let key_node = A11yNode::new(ids::KEY, A11yRole::List)
        .with_name("Key")
        .with_bounds(key_rect.round_out())
        .with_children(key_children);

    // The prompts.
    let prompts_rect = RectF::new(
        rect.x * k,
        (top + key_h + 16.0) * k,
        rect.width * k,
        prompts_h * k,
    );
    let mut prompt_children = Vec::new();
    if has_prompts {
        items.extend(boxed(
            prompts_rect,
            14.0 * k,
            Paint::Solid(Rgba { a: 0, ..panel::P0 }),
            Some((k, panel::LINE)),
        ));
        let mut y = prompts_rect.y + pad_y * k;
        for (line, height) in lines.iter().zip(&line_h) {
            #[expect(clippy::cast_precision_loss, reason = "a few prompts")]
            let width: f32 = line.iter().map(|&i| entries[i].0).sum::<f32>()
                + prompt_gap_x * k * line.len().saturating_sub(1) as f32;
            let mut x = prompts_rect.x + (prompts_rect.width - width) / 2.0;
            let mid = y + height / 2.0;
            for &index in line {
                let (symbols, words, label) = &aside.prompts[index];
                let after = ctx.symbols(items, symbols, x, mid, 3.0) + 6.0 * k;
                let words = Text::new(ctx, words, FontRole::Ui, prompt_font, text::MUTED)
                    .max((x + entries[index].0 - after).max(0.0));
                items.push(ctx.text(after, mid, words));
                let id = WidgetId(
                    ids::PROMPT_ITEM_FIRST
                        + u64::try_from(prompt_children.len()).unwrap_or_default(),
                );
                prompt_children
                    .push(A11yNode::new(id, A11yRole::ListItem).with_name(label.clone()));
                x += entries[index].0 + prompt_gap_x * k;
            }
            y += height + prompt_gap_y * k;
        }
    }
    items.push(DrawItem::PopClip);
    let prompts_node = A11yNode::new(ids::PROMPTS, A11yRole::List)
        .with_name("Controls")
        .with_bounds(prompts_rect.round_out())
        .with_children(prompt_children);
    (key_node, prompts_node)
}
