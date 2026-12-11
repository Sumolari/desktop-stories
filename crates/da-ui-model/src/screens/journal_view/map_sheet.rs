//! The Map section of the journal (board `JournalSections` M2, "Map sheet, unfolded"): the
//! places with people that Indy talked to, the map key and the world map on a paper sheet
//! with creases, with the selection, the details bubble of the selected place and "Read in
//! People". Book form: the places and the key on the left page (it scrolls), the sheet and
//! the prompts on the right page. Page form: the sheet, the prompts, the places and the key
//! in one page that scrolls. Before the hero has the map, a dashed box "No map yet" takes
//! the place of the sheet. A port of `placeRows`, `mapKeyGrid`, `mapHint`, `noMapYet`,
//! `mapSheet`, `renderMapBook` and `renderMapPage` of the deleted
//! `web/ui/screens/journal/journal.js` and of the `.jr-place`, `.jr-key` and `.jr-sheet`
//! rules of `journal.css` (commit `43f7f98`).
//!
//! The chart is in [`super::chart`], the details bubble in [`super::bubble`], and the
//! input helpers in [`super::map_input`]. The Map section is the only world map of the UI
//! (A57): the Map button and the map key open the journal on it.

use std::time::Duration;

use da_frontend::{BindingTable, Chord, MapOverview, UiAction};
use da_input::{Control, GamepadButton, KeyCode};

use super::bubble::{self, BubbleInput, BubblePerson};
use super::chart::{Chart, draw_chart, draw_sample};
use super::hints::{
    PAGE_FORM_BOTTOM, PAGE_GAP, PageScroll, clip, empty_height, empty_text, head_height, page_head,
    page_metrics, rule,
};
use super::map_input::{MapPrompts, arrow, four_way, pad_direction, place_name as cell_name};
use super::people::face;
use super::{Form, JournalInput, JournalView, SectionBody, SectionOut, SectionView, ids};
use crate::a11y::{A11yAction, A11yNode, A11yRole};
use crate::hud::Symbol;
use crate::hud::draw::{
    CLOSE_ICON, CLOSE_ICON_NAME, Ctx, LINE_HEIGHT_EM, Text, boxed, focus_ring, hit, inset,
    round_rect, shadow,
};
use crate::input::WheelUnit;
use crate::input::detect::InputKind;
use crate::journal::{Place, place_name, places_with_people};
use crate::map::{
    CellView, Direction, Ground, KeyRepeat, SIDE, bubble_info, cell_view, hero_cell, map_key,
    move_focus,
};
use crate::screens::ScreenKey;
use crate::theme::{FontRole, ink, rgba};
use crate::{
    Dash, DrawItem, Layer, LinePattern, Paint, PointF, RectF, Rgba, Rotation, Shape, Stroke,
    WidgetId,
};

/// The ids of the Map sheet.
pub mod sheet_ids {
    use super::ids::MAP_FIRST;
    use crate::WidgetId;
    /// The details bubble and its parts.
    pub const BUBBLE: WidgetId = WidgetId(MAP_FIRST + 5);
    pub const READ: WidgetId = WidgetId(MAP_FIRST + 6);
    pub const BUBBLE_CLOSE: WidgetId = WidgetId(MAP_FIRST + 7);
    pub const BUBBLE_TITLE: WidgetId = WidgetId(MAP_FIRST + 10);
    pub const BUBBLE_TEXT: WidgetId = WidgetId(MAP_FIRST + 11);
    pub const BUBBLE_PEOPLE: WidgetId = WidgetId(MAP_FIRST + 12);
    pub const BUBBLE_HERE: WidgetId = WidgetId(MAP_FIRST + 13);
    pub const PLACES: WidgetId = WidgetId(MAP_FIRST + 20);
    pub const KEY: WidgetId = WidgetId(MAP_FIRST + 21);
    /// The chart: a list of the places.
    pub const CHART: WidgetId = WidgetId(MAP_FIRST + 22);
    pub const PROMPTS: WidgetId = WidgetId(MAP_FIRST + 23);
    pub const NO_MAP: WidgetId = WidgetId(MAP_FIRST + 24);
    pub const PLACES_HEAD: WidgetId = WidgetId(MAP_FIRST + 25);
    pub const MAP_HEAD: WidgetId = WidgetId(MAP_FIRST + 26);
    pub const KEY_HEAD: WidgetId = WidgetId(MAP_FIRST + 27);
    pub const PLACES_EMPTY: WidgetId = WidgetId(MAP_FIRST + 28);
    /// The paper of the sheet (a click out of the cells closes the details).
    pub const SHEET: WidgetId = WidgetId(MAP_FIRST + 29);
    /// The entries of the key: `KEY_ITEM + index`.
    pub const KEY_ITEM: u64 = MAP_FIRST + 30;
    /// The cells: `CELL + index` (100 cells).
    pub const CELL: u64 = MAP_FIRST + 100;
    /// The place rows: `ROW + index` (at most 100).
    pub const ROW: u64 = MAP_FIRST + 200;
}

/// The widget id of the cell `index`.
#[must_use]
pub fn cell_id(index: usize) -> WidgetId {
    WidgetId(sheet_ids::CELL + u64::try_from(index).unwrap_or(0))
}

/// The cell of a cell id.
#[must_use]
pub fn cell_of(id: WidgetId) -> Option<usize> {
    let index = usize::try_from(id.0.checked_sub(sheet_ids::CELL)?).ok()?;
    (index < SIDE * SIDE).then_some(index)
}

/// The widget id of the place row `index`.
#[must_use]
pub fn row_id(index: usize) -> Option<WidgetId> {
    (index < 100).then(|| WidgetId(sheet_ids::ROW + u64::try_from(index).unwrap_or(0)))
}

fn row_of(id: WidgetId) -> Option<usize> {
    let index = usize::try_from(id.0.checked_sub(sheet_ids::ROW)?).ok()?;
    (index < 100).then_some(index)
}

/// The room that the sheet keeps free at its sides, for its tilt and its shadow.
const SHEET_SLACK: f32 = 12.0;
/// The content width that the page form needs for the map sheet of the JS
/// (`mapSheet(278)`: 10 cells of `floor(278 / 10)` = 27 px, the paper padding at each side and
/// [`SHEET_SLACK`]), in journal px. The page padding gets smaller for it (answer A56).
pub(super) const PAGE_SHEET_ROOM: f32 = 270.0 + 2.0 * 11.0 + SHEET_SLACK;

/// The paper of the sheet (`.jr-sheet-paper`).
const SHEET_PAPER: Rgba = Rgba::rgb(0xE9, 0xD8, 0xAE);
/// The ground of a place swatch with no terrain (`terrain.neutral`).
const NEUTRAL: Rgba = Rgba::rgb(0xA3, 0x9A, 0x86);

/// The sizes of one form, in journal px (`journal.css`, `renderMapBook`, `renderMapPage`).
struct Metrics {
    /// The side of the map in the sheet (`mapSheet(470)` or `mapSheet(278)`).
    sheet: f32,
    /// The padding of the sheet paper.
    pad: f32,
    /// The tilt of the sheet in degrees (`mapSheet(size, rotation)`).
    tilt: f32,
    /// The face size in the place rows.
    face: f32,
    name_size: f32,
    key_size: f32,
}

impl Metrics {
    const fn new(form: Form) -> Self {
        match form {
            Form::Book => Self {
                sheet: 470.0,
                pad: 18.0,
                tilt: 0.8,
                face: 30.0,
                name_size: 17.0,
                key_size: 14.0,
            },
            Form::Page => Self {
                sheet: 278.0,
                pad: 11.0,
                tilt: 0.6,
                face: 26.0,
                name_size: 15.0,
                key_size: 12.0,
            },
        }
    }
}

/// The view state of the Map sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapSheet {
    scroll: PageScroll,
    /// The selected cell.
    focus: Option<usize>,
    details: bool,
    held: Option<(Control, Direction)>,
    repeat: KeyRepeat,
    /// The map of the last build.
    map: Option<MapOverview>,
    /// The places of the last build.
    places: Vec<Place>,
    /// The widget focus of the last build.
    widget_focus: Option<WidgetId>,
    /// The page and the content range (device px) of the sheet and of each place row at
    /// the last build, for "reveal".
    sheet_range: Option<(usize, f32, f32)>,
    rows: Vec<(usize, f32, f32)>,
}

impl MapSheet {
    /// The selected cell.
    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.focus
    }

    /// The details bubble is open.
    #[must_use]
    pub const fn details_open(&self) -> bool {
        self.details
    }

    fn has_map(&self) -> bool {
        self.map.is_some()
    }

    fn has_zone(&self, index: usize) -> bool {
        self.map
            .as_ref()
            .and_then(|map| map.cells.get(index))
            .is_some_and(|cell| cell.zone.is_some())
    }

    /// Indy talked to people in the cell `index`.
    fn has_people(&self, index: Option<usize>) -> bool {
        self.places
            .iter()
            .any(|place| Some(place.cell) == index && !place.people.is_empty())
    }

    /// The people of the selected place for the bubble, each with the last line that the
    /// person said (`personLastLine` of the deleted `journal.js`).
    fn bubble_people(&self, journal: &JournalView<'_>) -> Vec<BubblePerson> {
        let Some(place) = self
            .places
            .iter()
            .find(|place| Some(place.cell) == self.focus)
        else {
            return Vec::new();
        };
        place
            .people
            .iter()
            .map(|person| BubblePerson {
                tile: (journal.face)(person.key),
                name: person.label.name.clone(),
                line: journal
                    .lines
                    .iter()
                    .rev()
                    .find(|line| line.speaker == person.key)
                    .map_or_else(String::new, |line| line.text.clone()),
            })
            .collect()
    }

    /// Page form: scrolls the sheet into view (`revealFocus`).
    fn reveal(&mut self) {
        if let Some((page, top, bottom)) = self.sheet_range {
            self.scroll.show(page, top, bottom);
        }
    }

    fn toggle_details(&mut self) -> JournalInput {
        if !self.has_map() {
            return JournalInput::Unused;
        }
        self.details = !self.details && self.focus.is_some_and(|focus| self.has_zone(focus));
        if self.details {
            self.reveal();
        }
        JournalInput::Used
    }

    fn step(&mut self, direction: Direction) -> JournalInput {
        let (Some(map), Some(focus)) = (&self.map, self.focus) else {
            return JournalInput::Unused;
        };
        let next = move_focus(map, focus, direction);
        if next != focus {
            self.focus = Some(next);
            self.details = false;
            self.reveal();
        }
        JournalInput::Used
    }

    fn read(&self) -> JournalInput {
        let cell = self
            .map
            .as_ref()
            .zip(self.focus)
            .and_then(|(map, focus)| map.cells.get(focus));
        match cell {
            Some(cell) if self.details && self.has_people(self.focus) => cell
                .zone
                .map_or(JournalInput::Unused, |zone| JournalInput::ReadInPeople {
                    zone,
                }),
            _ => JournalInput::Unused,
        }
    }

    fn click_row(&mut self, index: usize) -> JournalInput {
        let Some(place) = self.places.get(index) else {
            return JournalInput::Unused;
        };
        if !self.has_map() {
            return JournalInput::Used;
        }
        self.focus = Some(place.cell);
        self.details = self.has_zone(place.cell);
        self.reveal();
        JournalInput::Used
    }
}

/// The swatch color of a place (`painter.palette`).
fn swatch_color(view: Option<&CellView>) -> Rgba {
    match view.and_then(|view| view.ground) {
        Some(Ground::Terrain(terrain)) => {
            let [r, g, b] = terrain.rgb();
            Rgba::rgb(r, g, b)
        }
        Some(Ground::Neutral) | None => NEUTRAL,
    }
}

/// The prompts under the sheet (`mapHint`): symbols and words.
fn hint_items(
    prompts: &super::JournalPrompts,
    input: InputKind,
    details: bool,
) -> Vec<(Vec<Symbol>, &'static str)> {
    match input {
        InputKind::Keyboard | InputKind::Gamepad => {
            let toggle = if details {
                "Close details"
            } else {
                "View details"
            };
            [
                prompts
                    .select
                    .as_ref()
                    .map(|s| (Ctx::prompt_symbols(s), "Select a place")),
                prompts
                    .details
                    .as_ref()
                    .map(|s| (Ctx::prompt_symbols(s), toggle)),
            ]
            .into_iter()
            .flatten()
            .collect()
        }
        InputKind::Mouse => vec![(
            Vec::new(),
            if details {
                "Click the ✕ or outside the note to close it"
            } else {
                "Click a place to see who is there"
            },
        )],
        InputKind::Touch => vec![(
            Vec::new(),
            if details {
                "Tap the ✕ or outside the note to close it"
            } else {
                "Tap a place to see who is there"
            },
        )],
    }
}

/// The height of the prompt row.
fn hint_height(k: f32) -> f32 {
    22.0_f32.max(14.0 * LINE_HEIGHT_EM) * k
}

/// Draws the prompt row from `at` in `width`; the items go to a new line when the row is
/// full (`flex-wrap`). Gives the height.
fn draw_hint(
    out: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    entries: &[(Vec<Symbol>, &'static str)],
    at: PointF,
    width: f32,
) -> f32 {
    let k = ctx.s;
    let row = hint_height(k);
    let mut x = at.x;
    let mut y = at.y;
    for (symbols, words) in entries {
        let text = Text::new(ctx, words, FontRole::Ui, 14.0, ink::TEXT).max(width);
        let symbols_width = if symbols.is_empty() {
            0.0
        } else {
            ctx.symbols_width(symbols, 4.0) + 6.0 * k
        };
        let item = symbols_width + ctx.icon_text_width(&text);
        if x > at.x && x + item > at.x + width {
            x = at.x;
            y += row + 8.0 * k;
        }
        let mid = y + row / 2.0;
        if !symbols.is_empty() {
            ctx.symbols(out, symbols, x, mid, 4.0);
        }
        ctx.icon_text(out, x + symbols_width, mid, text);
        x += item + 16.0 * k;
    }
    y + row - at.y
}

/// The height of the prompt row in `width` (as [`draw_hint`] draws it).
fn hint_rows_height(ctx: &Ctx<'_>, entries: &[(Vec<Symbol>, &'static str)], width: f32) -> f32 {
    let mut scratch = Vec::new();
    draw_hint(&mut scratch, ctx, entries, PointF::new(0.0, 0.0), width)
}

/// The rows of the map key: two columns (`.jr-key`).
fn key_height(k: f32, size: f32) -> f32 {
    let rows = map_key().iter().map(Vec::len).sum::<usize>().div_ceil(2);
    #[expect(clippy::cast_precision_loss, reason = "a few rows")]
    let rows = rows as f32;
    let row = 18.0_f32.max(size * LINE_HEIGHT_EM);
    (rows * row + (rows - 1.0).max(0.0) * 8.0) * k
}

/// Draws the map key from `at` in `width`; gives the nodes of the entries.
fn draw_key(
    out: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    at: PointF,
    width: f32,
    size: f32,
) -> Vec<A11yNode> {
    let k = ctx.s;
    let row = 18.0_f32.max(size * LINE_HEIGHT_EM) * k;
    let column = (width - 14.0 * k) / 2.0;
    let mut nodes = Vec::new();
    for (index, entry) in map_key().iter().flatten().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "a few entries")]
        let (col, line) = ((index % 2) as f32, (index / 2) as f32);
        let x = at.x + col * (column + 14.0 * k);
        let y = at.y + line * (row + 8.0 * k);
        let sample = RectF::new(x, y + (row - 18.0 * k) / 2.0, 18.0 * k, 18.0 * k);
        draw_sample(out, &entry.sample, sample, ctx);
        out.push(ctx.text(
            x + 26.0 * k,
            y + row / 2.0,
            Text::new(ctx, entry.label, FontRole::Ui, size, ink::TEXT).max(column - 26.0 * k),
        ));
        nodes.push(
            A11yNode::new(
                WidgetId(sheet_ids::KEY_ITEM + u64::try_from(index).unwrap_or(0)),
                A11yRole::ListItem,
            )
            .with_name(entry.label)
            .with_bounds(RectF::new(x, y, column, row).round_out()),
        );
    }
    nodes
}

/// The box "No map yet" of `side` device px (`noMapYet`).
fn draw_no_map(out: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF) {
    let k = ctx.s;
    out.push(DrawItem::Fill {
        shape: round_rect(rect, 6.0 * k),
        paint: Paint::Lines(LinePattern {
            angle_deg: 135.0,
            period_px: 10.0 * k,
            line_px: 5.0 * k,
            color: rgba(74, 53, 32, 0.08),
            background: None,
        }),
    });
    let mut stroke = Stroke::new(2.0 * k, Paint::Solid(rgba(74, 53, 32, 0.55)));
    stroke.dash = Some(Dash {
        on: 6.0 * k,
        off: 4.0 * k,
        offset: 0.0,
    });
    out.push(DrawItem::Stroke {
        shape: round_rect(inset(rect, k), 5.0 * k),
        stroke,
    });
    let color = rgba(74, 53, 32, 0.8);
    let mut mark = Text::new(ctx, "?", FontRole::Paper, 48.0, rgba(74, 53, 32, 0.45));
    mark.style.weight = 700;
    let mut title = Text::new(ctx, "No map yet", FontRole::UiBold, 16.0, color);
    title.style.weight = 700;
    let sub = Text::new(
        ctx,
        "Find the map: the world shows here.",
        FontRole::Ui,
        14.0,
        color,
    )
    .max(rect.width - 32.0 * k);
    let heights = [
        48.0 * k,
        16.0 * LINE_HEIGHT_EM * k,
        14.0 * LINE_HEIGHT_EM * k,
    ];
    let total = heights.iter().sum::<f32>() + 12.0 * k;
    let mut y = rect.y + (rect.height - total) / 2.0;
    for (text, height) in [mark, title, sub].into_iter().zip(heights) {
        let width = ctx.text_width(&text).min(rect.width - 32.0 * k);
        out.push(ctx.text(rect.x + (rect.width - width) / 2.0, y + height / 2.0, text));
        y += height + 6.0 * k;
    }
}

/// One part of a page of the Map section, top to bottom.
enum Part {
    PlacesHead,
    Places,
    KeyHead,
    Key,
    MapHead,
    Sheet,
    Hint,
}

/// The places part: the place rows (book form with rules).
struct PlaceRows<'a> {
    places: &'a [Place],
    compact: bool,
    /// The height of the empty text.
    empty: f32,
}

impl PlaceRows<'_> {
    fn row_height(k: f32, metrics: &Metrics) -> f32 {
        let content = metrics
            .face
            .max(18.0)
            .max(metrics.name_size * LINE_HEIGHT_EM);
        (content + 16.0).max(44.0) * k
    }

    fn height(&self, k: f32, metrics: &Metrics) -> f32 {
        if self.places.is_empty() {
            return self.empty;
        }
        let count = self.places.len();
        #[expect(clippy::cast_precision_loss, reason = "at most 100 rows")]
        let rows = count as f32 * Self::row_height(k, metrics);
        let between = if self.compact {
            2.0 * k
        } else {
            2.0 * k + k + 2.0 * k
        };
        #[expect(clippy::cast_precision_loss, reason = "at most 100 rows")]
        let gaps = (count - 1) as f32 * between;
        rows + gaps
    }
}

impl SectionBody for MapSheet {
    fn reset(&mut self) {
        *self = Self::default();
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the parts of the pages keeps their order clear"
    )]
    fn build(&mut self, view: &SectionView<'_>) -> SectionOut {
        let ctx = view.ctx;
        let k = ctx.s;
        let journal = view.journal;
        let metrics = Metrics::new(view.form);
        let gap = PAGE_GAP * k;
        let mut out = SectionOut {
            pages: vec![Vec::new(); view.pages.len()],
            caption: "Map".to_owned(),
            ..SectionOut::default()
        };
        if view.pages.is_empty() {
            return out;
        }
        let map = journal.map.filter(|_| journal.has_map);
        self.map = map.cloned();
        self.places = places_with_people(journal.lines);
        self.places.truncate(100);
        let views = map.map_or_else(Vec::new, |map| cell_views(map, view));
        let paper = page_metrics(view.form, view.pages[0].width, k);
        if let Some(map) = map {
            let cells = map.cells.len();
            let focus = self
                .focus
                .filter(|&focus| focus < cells)
                .unwrap_or_else(|| hero_cell(map).min(cells.saturating_sub(1)));
            self.focus = Some(focus);
            if !self.has_zone(focus) {
                self.details = false;
            }
        } else {
            self.focus = None;
            self.details = false;
        }
        let keyed = matches!(journal.input, InputKind::Keyboard | InputKind::Gamepad);
        if view.focus != self.widget_focus
            && let Some(row) = view.focus.and_then(row_of)
            && let Some(&(page, top, bottom)) = self.rows.get(row)
        {
            self.scroll.show(page, top, bottom);
        }
        self.widget_focus = view.focus;

        // The page of each part.
        let (places_page, sheet_page) = match view.form {
            Form::Book => (0, 1.min(view.pages.len() - 1)),
            Form::Page => (0, 0),
        };
        let sheet_rect_page = view.pages[sheet_page];
        let rows = PlaceRows {
            places: &self.places,
            compact: view.form == Form::Page,
            empty: empty_height(&paper),
        };
        let hint = hint_items(journal.prompts, journal.input, self.details);
        let hint_h = if map.is_some() {
            hint_rows_height(ctx, &hint, sheet_rect_page.width)
        } else {
            0.0
        };

        // The sheet size: the map side of the form, made smaller to fit the page.
        let pad = metrics.pad * k;
        let room_w = sheet_rect_page.width - 2.0 * pad - SHEET_SLACK * k;
        let room_h = match view.form {
            Form::Book => {
                sheet_rect_page.height - head_height(k, false) - 2.0 * gap - hint_h - 2.0 * pad
            }
            Form::Page => f32::INFINITY,
        };
        #[expect(clippy::cast_precision_loss, reason = "the map has 10 cells on a side")]
        let side_cells = SIDE as f32;
        let cell = ((metrics.sheet * k).min(room_w).min(room_h) / side_cells / k)
            .floor()
            .max(8.0)
            * k;
        let map_side = cell * side_cells;
        let sheet_side = map_side + 2.0 * pad;

        let mut layout: Vec<Vec<(Part, f32)>> = (0..view.pages.len()).map(|_| Vec::new()).collect();
        let has_map = map.is_some();
        match view.form {
            Form::Book => {
                layout[places_page].push((Part::PlacesHead, head_height(k, true)));
                layout[places_page].push((Part::Places, rows.height(k, &metrics)));
                if has_map {
                    layout[places_page].push((Part::KeyHead, head_height(k, false)));
                    layout[places_page].push((Part::Key, key_height(k, metrics.key_size)));
                }
                layout[sheet_page].push((Part::MapHead, head_height(k, false)));
                layout[sheet_page].push((Part::Sheet, if has_map { sheet_side } else { map_side }));
                if has_map {
                    layout[sheet_page].push((Part::Hint, hint_h));
                }
            }
            Form::Page => {
                let page = &mut layout[0];
                page.push((Part::Sheet, if has_map { sheet_side } else { map_side }));
                if has_map {
                    page.push((Part::Hint, hint_h));
                }
                page.push((Part::PlacesHead, head_height(k, false)));
                page.push((Part::Places, rows.height(k, &metrics)));
                if has_map {
                    page.push((Part::KeyHead, head_height(k, false)));
                    page.push((Part::Key, key_height(k, metrics.key_size)));
                }
            }
        }

        let mut focus_order = 0_u32;
        let mut bubble_out = None;
        self.rows.clear();
        self.sheet_range = None;
        for (page, (parts, &rect)) in layout.iter().zip(view.pages).enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a few parts")]
            let gaps = parts.len().saturating_sub(1) as f32 * gap;
            let natural = parts.iter().map(|(_, h)| h).sum::<f32>() + gaps;
            let bottom = match view.form {
                Form::Book => 0.0,
                Form::Page => PAGE_FORM_BOTTOM * k,
            };
            let content = natural + bottom;
            let offset = self.scroll.fit(page, rect, content, k);
            // Book form: the key and the prompts go to the bottom of the page (margin-top
            // auto) when the page has room.
            let free = (rect.height - natural).max(0.0);
            let mut items = vec![DrawItem::PushClip(Shape::Rect(rect))];
            let mut nodes = Vec::new();
            let mut y = 0.0;
            for (part, height) in parts {
                if view.form == Form::Book && matches!(part, Part::KeyHead | Part::Hint) {
                    y += free;
                }
                let at = PointF::new(rect.x, rect.y + y - offset);
                match part {
                    Part::PlacesHead => {
                        let count = self.places.len();
                        let sub = match (view.form, count) {
                            (Form::Page, _) => None,
                            (Form::Book, 1) => Some("1 place with people".to_owned()),
                            (Form::Book, _) => Some(format!("{count} places with people")),
                        };
                        page_head(&mut items, ctx, at, "Places", sub.as_deref());
                        nodes.push(
                            A11yNode::new(sheet_ids::PLACES_HEAD, A11yRole::Heading).with_name(
                                sub.map_or_else(|| "Places".to_owned(), |s| format!("Places, {s}")),
                            ),
                        );
                    }
                    Part::Places => {
                        let mut children = Vec::new();
                        if self.places.is_empty() {
                            let words = "No places with people yet.";
                            empty_text(&mut items, ctx, &paper, at, rect.width, words);
                            nodes.push(
                                A11yNode::new(sheet_ids::PLACES_EMPTY, A11yRole::Label)
                                    .with_name(words),
                            );
                        }
                        let row_h = PlaceRows::row_height(k, &metrics);
                        let mut row_y = 0.0;
                        for (index, place) in self.places.iter().enumerate() {
                            if index > 0 {
                                row_y += 2.0 * k;
                                if !rows.compact {
                                    rule(&mut items, k, at.x, at.y + row_y, rect.width);
                                    row_y += k + 2.0 * k;
                                }
                            }
                            let row = RectF::new(at.x, at.y + row_y, rect.width, row_h);
                            self.rows.push((page, y + row_y, y + row_y + row_h));
                            let cell = map.and_then(|map| map.cells.get(place.cell));
                            let cell_view = views.get(place.cell);
                            let terrain = cell_view.and_then(|v| match v.ground {
                                Some(Ground::Terrain(terrain)) => Some(terrain),
                                _ => None,
                            });
                            let name = place_name(cell, terrain);
                            let id = row_id(index);
                            let focused = id.is_some() && view.focus == id;
                            if focused && has_map {
                                items.extend(boxed(
                                    row,
                                    8.0 * k,
                                    Paint::Solid(rgba(217, 164, 65, 0.16)),
                                    None,
                                ));
                            }
                            let mid = row.y + row_h / 2.0;
                            let swatch =
                                RectF::new(row.x + 10.0 * k, mid - 9.0 * k, 18.0 * k, 18.0 * k);
                            items.extend(boxed(
                                swatch,
                                0.0,
                                Paint::Solid(swatch_color(cell_view)),
                                Some((k, rgba(42, 29, 16, 0.4))),
                            ));
                            let face_side = metrics.face * k;
                            #[expect(clippy::cast_precision_loss, reason = "a few faces")]
                            let faces_w =
                                place.people.len() as f32 * (face_side + 4.0 * k) - 4.0 * k;
                            let mut fx = row.x + row.width - 10.0 * k - faces_w.max(0.0);
                            for person in &place.people {
                                let tile = (journal.face)(person.key);
                                out.tiles.extend(tile);
                                face(
                                    &mut items,
                                    ctx,
                                    tile,
                                    RectF::new(fx, mid - face_side / 2.0, face_side, face_side),
                                    true,
                                );
                                fx += face_side + 4.0 * k;
                            }
                            let name_x = swatch.x + swatch.width + 12.0 * k;
                            items.push(
                                ctx.text(
                                    name_x,
                                    mid,
                                    Text::new(
                                        ctx,
                                        name,
                                        FontRole::Item,
                                        metrics.name_size,
                                        ink::RUST,
                                    )
                                    .max(
                                        (row.x + row.width
                                            - 10.0 * k
                                            - faces_w
                                            - 12.0 * k
                                            - name_x)
                                            .max(k),
                                    ),
                                ),
                            );
                            if let Some(id) = id {
                                if let Some(visible) = clip(row, rect) {
                                    out.hits.push(hit(id, visible, 2, Some(focus_order)));
                                }
                                focus_order += 1;
                                if focused {
                                    out.focus = Some(id);
                                    items.push(focus_ring(ctx, row, 8.0 * k));
                                }
                                let people: Vec<&str> =
                                    place.people.iter().map(|p| p.label.name.as_str()).collect();
                                let mut node = A11yNode::new(id, A11yRole::Button)
                                    .with_name(format!("{name}: {}", people.join(", ")))
                                    .with_bounds(row.round_out());
                                node.disabled = !has_map;
                                children.push(node);
                            }
                            row_y += row_h;
                        }
                        let mut list = A11yNode::new(sheet_ids::PLACES, A11yRole::List)
                            .with_name("Places with people")
                            .with_bounds(RectF::new(at.x, at.y, rect.width, *height).round_out())
                            .with_children(children);
                        list.scrollable = self.scroll.scrolls(page);
                        nodes.push(list);
                    }
                    Part::KeyHead => {
                        page_head(&mut items, ctx, at, "Key", None);
                        nodes.push(
                            A11yNode::new(sheet_ids::KEY_HEAD, A11yRole::Heading).with_name("Key"),
                        );
                    }
                    Part::Key => {
                        let entries = draw_key(&mut items, ctx, at, rect.width, metrics.key_size);
                        nodes.push(
                            A11yNode::new(sheet_ids::KEY, A11yRole::List)
                                .with_name("Map key")
                                .with_children(entries),
                        );
                    }
                    Part::MapHead => {
                        page_head(&mut items, ctx, at, "Map", None);
                        nodes.push(
                            A11yNode::new(sheet_ids::MAP_HEAD, A11yRole::Heading).with_name("Map"),
                        );
                    }
                    Part::Sheet => {
                        self.sheet_range = Some((page, y, y + height));
                        let Some(map) = map else {
                            let side = map_side;
                            let boxed_rect =
                                RectF::new(at.x + (rect.width - side) / 2.0, at.y, side, side);
                            draw_no_map(&mut items, ctx, boxed_rect);
                            nodes.push(
                                A11yNode::new(sheet_ids::NO_MAP, A11yRole::Label)
                                    .with_name("No map yet. Find the map: the world shows here.")
                                    .with_bounds(boxed_rect.round_out()),
                            );
                            y += height + gap;
                            continue;
                        };
                        let paper_rect = RectF::new(
                            (at.x + (rect.width - sheet_side) / 2.0).round(),
                            at.y.round(),
                            sheet_side,
                            sheet_side,
                        );
                        items.push(DrawItem::PushLayer(Layer {
                            opacity: 255,
                            filter: None,
                            cache: None,
                            rotation: Some(Rotation {
                                center: PointF::new(
                                    paper_rect.x + sheet_side / 2.0,
                                    paper_rect.y + sheet_side / 2.0,
                                ),
                                degrees: metrics.tilt,
                            }),
                        }));
                        items.push(shadow(
                            0x4A53_4854_0000_0000 ^ u64::from(sheet_side.to_bits()),
                            Shape::Rect(paper_rect),
                            4.0 * k,
                            5.0 * k,
                            rgba(42, 29, 16, 0.35),
                        ));
                        items.push(DrawItem::Fill {
                            shape: Shape::Rect(paper_rect),
                            paint: Paint::Solid(SHEET_PAPER),
                        });
                        let origin = PointF::new(paper_rect.x + pad, paper_rect.y + pad);
                        let ring = self.focus.filter(|_| keyed || self.details);
                        let chart = Chart {
                            map,
                            views: &views,
                            origin,
                            cell,
                            focus: ring,
                            miniatures: journal.miniatures,
                        };
                        draw_chart(&mut items, &chart, ctx);
                        creases(&mut items, paper_rect);
                        items.push(DrawItem::PopLayer);
                        if let Some(visible) = clip(paper_rect, rect) {
                            out.hits.push(hit(sheet_ids::SHEET, visible, 2, None));
                        }
                        let hero = hero_cell(map);
                        let mut cells = Vec::new();
                        for (index, cell_view) in views.iter().enumerate() {
                            if !cell_view.zone {
                                continue;
                            }
                            let cell_rect = chart.cell_rect(index);
                            if let Some(visible) = clip(cell_rect, rect) {
                                out.hits.push(hit(cell_id(index), visible, 3, None));
                            }
                            let mut node = A11yNode::new(cell_id(index), A11yRole::ListItem)
                                .with_name(cell_name(*cell_view, index, index == hero))
                                .with_bounds(cell_rect.round_out());
                            node.focusable = true;
                            node.clickable = true;
                            node.selected = Some(self.focus == Some(index));
                            cells.push(node);
                        }
                        if let Some(focus) = self.focus
                            && keyed
                        {
                            out.focus = out.focus.or(Some(cell_id(focus)));
                        }
                        nodes.push(
                            A11yNode::new(sheet_ids::CHART, A11yRole::List)
                                .with_name("World map: each square is a zone")
                                .with_bounds(paper_rect.round_out())
                                .with_children(cells),
                        );
                        if self.details
                            && let Some(focus) = self.focus
                            && let Some(cell) = map.cells.get(focus)
                        {
                            let terrain = views.get(focus).and_then(|v| match v.ground {
                                Some(Ground::Terrain(terrain)) => Some(terrain),
                                _ => None,
                            });
                            if let Some(info) = bubble_info(cell, terrain, focus == hero) {
                                bubble_out = Some((page, info, chart.cell_rect(focus)));
                            }
                        }
                    }
                    Part::Hint => {
                        draw_hint(&mut items, ctx, &hint, at, rect.width);
                        let words: Vec<String> = hint
                            .iter()
                            .map(|(_, words)| words.replace(CLOSE_ICON, CLOSE_ICON_NAME))
                            .collect();
                        nodes.push(
                            A11yNode::new(sheet_ids::PROMPTS, A11yRole::Label)
                                .with_name(words.join(". "))
                                .with_bounds(
                                    RectF::new(at.x, at.y, rect.width, *height).round_out(),
                                ),
                        );
                    }
                }
                y += height + gap;
            }
            items.push(DrawItem::PopClip);
            out.items.extend(items);
            if let Some(slot) = out.pages.get_mut(page) {
                slot.extend(nodes);
            }
        }
        self.scroll.keep_pages(view.pages.len().min(2));

        // The details bubble, over the page of the sheet.
        if let Some((page, info, anchor)) = bubble_out {
            let name = info.needed_item.map(|tile| (journal.item_name)(tile));
            let prompts = MapPrompts {
                select: journal.prompts.select.clone(),
                details: journal.prompts.details.clone(),
                read: journal.prompts.read.clone(),
            };
            let people = self.bubble_people(journal);
            let bounds = view.pages[page];
            let built = bubble::build(
                ctx,
                &BubbleInput {
                    info: &info,
                    item_name: name.as_deref(),
                    people: &people,
                    input: journal.input,
                    prompts: &prompts,
                    anchor,
                    bounds,
                    room_css: bounds.width / k,
                },
            );
            out.items.extend(built.items);
            // Tab order (A46): the places, then the buttons of the bubble.
            out.hits.extend(built.hits.into_iter().map(|mut region| {
                region.focus = region.focus.map(|order| order + focus_order);
                region
            }));
            if let Some(slot) = out.pages.get_mut(page) {
                slot.push(built.node);
            }
            out.tiles.extend(info.needed_item);
            out.tiles
                .extend(people.iter().filter_map(|person| person.tile));
        }
        out.scrolls = view.form == Form::Page && self.scroll.scrolls(0);
        if journal.miniatures
            && let Some(map) = map
        {
            let mut zones: Vec<u16> = map.cells.iter().filter_map(|cell| cell.zone).collect();
            zones.sort_unstable();
            zones.dedup();
            out.miniatures = zones;
        }
        out.tiles.sort_unstable();
        out.tiles.dedup();
        out
    }

    fn key(&mut self, key: &ScreenKey, table: &BindingTable) -> JournalInput {
        let Some(code) = key.code.filter(|_| key.down) else {
            return JournalInput::Unused;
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
            return JournalInput::Unused;
        }
        if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
            && let Some(row) = self.widget_focus.and_then(row_of)
        {
            return self.click_row(row);
        }
        if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter)
            || actions.contains(&UiAction::Interact)
        {
            return self.toggle_details();
        }
        if actions.contains(&UiAction::UseItem) {
            return self.read();
        }
        JournalInput::Unused
    }

    fn back(&mut self) -> JournalInput {
        if self.details {
            self.details = false;
            JournalInput::Used
        } else {
            JournalInput::Unused
        }
    }

    fn scroll(&mut self, delta: f32) -> JournalInput {
        self.scroll.action(delta)
    }

    fn pad_down(&mut self, control: Control, now: Duration) -> JournalInput {
        if let Some(direction) = pad_direction(control) {
            if !self.has_map() {
                return JournalInput::Unused;
            }
            self.held = Some((control, direction));
            return if self.repeat.step(Some(direction), now) {
                self.step(direction)
            } else {
                JournalInput::Used
            };
        }
        match control {
            Control::Gamepad(GamepadButton::South) => self.toggle_details(),
            Control::Gamepad(GamepadButton::East) => self.back(),
            Control::Gamepad(GamepadButton::West) => self.read(),
            _ => JournalInput::Unused,
        }
    }

    fn pad_up(&mut self, control: Control, now: Duration) -> JournalInput {
        match self.held {
            Some((held, _)) if held == control => {
                self.held = None;
                self.repeat.step(None, now);
                JournalInput::Used
            }
            _ => JournalInput::Unused,
        }
    }

    fn tick(&mut self, now: Duration) -> JournalInput {
        let Some((_, direction)) = self.held else {
            return JournalInput::Unused;
        };
        if self.repeat.step(Some(direction), now) {
            self.step(direction)
        } else {
            JournalInput::Unused
        }
    }

    fn click(&mut self, id: WidgetId) -> JournalInput {
        if let Some(index) = cell_of(id) {
            if !self.has_zone(index) || (self.focus == Some(index) && self.details) {
                self.details = false;
            } else {
                self.focus = Some(index);
                self.details = true;
            }
            return JournalInput::Used;
        }
        if let Some(row) = row_of(id) {
            return self.click_row(row);
        }
        match id {
            sheet_ids::READ => self.read(),
            sheet_ids::BUBBLE_CLOSE => {
                self.details = false;
                JournalInput::Used
            }
            sheet_ids::BUBBLE => JournalInput::Used,
            sheet_ids::SHEET | ids::SCREEN if self.details => {
                self.details = false;
                JournalInput::Used
            }
            _ => JournalInput::Unused,
        }
    }

    fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> JournalInput {
        self.scroll.wheel(point, dy, unit)
    }

    fn a11y_action(&mut self, action: &A11yAction) -> JournalInput {
        match *action {
            A11yAction::Activate(id) => self.click(id),
            A11yAction::Focus(id) => match cell_of(id) {
                Some(index) if self.has_zone(index) => {
                    if self.focus != Some(index) {
                        self.focus = Some(index);
                        self.details = false;
                    }
                    JournalInput::Used
                }
                _ => JournalInput::Unused,
            },
            A11yAction::Scroll {
                id,
                direction,
                page,
            } if id == sheet_ids::PLACES => self.scroll.a11y(0, direction, page),
            A11yAction::ScrollIntoView(id) => match row_of(id).and_then(|row| self.rows.get(row)) {
                Some(&(page, top, bottom)) => {
                    self.scroll.show(page, top, bottom);
                    JournalInput::Used
                }
                None => JournalInput::Unused,
            },
            A11yAction::Scroll { .. }
            | A11yAction::Increment(_)
            | A11yAction::Decrement(_)
            | A11yAction::SetValue { .. } => JournalInput::Unused,
        }
    }
}

/// The folds of the sheet (`.jr-creases`): a dark and a light line across the middle, in
/// both directions.
fn creases(items: &mut Vec<DrawItem>, rect: RectF) {
    let w = rect.width * 0.005;
    let h = rect.height * 0.005;
    let mid_x = rect.x + rect.width / 2.0;
    let mid_y = rect.y + rect.height / 2.0;
    for (shape, color) in [
        (
            RectF::new(mid_x, rect.y, w, rect.height),
            rgba(60, 36, 14, 0.16),
        ),
        (
            RectF::new(mid_x + w, rect.y, w, rect.height),
            rgba(255, 250, 230, 0.22),
        ),
        (
            RectF::new(rect.x, mid_y - h, rect.width, h),
            rgba(60, 36, 14, 0.13),
        ),
        (
            RectF::new(rect.x, mid_y - 2.0 * h, rect.width, h),
            rgba(255, 250, 230, 0.2),
        ),
    ] {
        items.push(DrawItem::Fill {
            shape: Shape::Rect(shape),
            paint: Paint::Solid(color),
        });
    }
}

/// The focus is on a place row or a cell of the Map sheet.
#[must_use]
pub fn is_sheet_id(id: WidgetId) -> bool {
    (ids::MAP_FIRST..=ids::MAP_FIRST + 299).contains(&id.0)
}

/// What each cell of `map` shows, with the cached terrains.
fn cell_views(map: &MapOverview, view: &SectionView<'_>) -> Vec<CellView> {
    map.cells
        .iter()
        .map(|cell| {
            let terrain = cell
                .zone
                .and_then(|zone| view.terrains.get(&zone).copied().flatten());
            cell_view(cell, terrain)
        })
        .collect()
}
