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
use super::chart::{Chart, draw_chart, draw_sample, focus_mark};
use super::hints::{PAGE_GAP, PageScroll, clip, head_height, page_head};
use super::holo::Kind;
use super::look::Look;
use super::map_input::{MapPrompts, arrow, four_way, pad_direction, place_name as cell_name};
use super::{
    Form, JournalInput, JournalView, SectionBody, SectionOut, SectionView, ids, in_open_wrappers,
};
use crate::a11y::{A11yAction, A11yNode, A11yRole};
use crate::hud::Symbol;
use crate::hud::draw::{
    CLOSE_ICON, Ctx, LINE_HEIGHT_EM, Text, close_icon_name, hit, inset, round_rect, shadow,
};
use crate::input::WheelUnit;
use crate::input::detect::InputKind;
use crate::journal::{Place, places_with_people, wrap_text};
use crate::map::{
    CellView, Direction, Ground, KeyRepeat, SIDE, bubble_info, cell_view, hero_cell, map_key,
    move_focus,
};
use crate::screens::ScreenKey;
use crate::theme::{FontRole, faded, rgba};
use crate::{
    Dash, DrawItem, Layer, LayerTransform, LinePattern, Paint, PointF, RectF, Rgba, Shape, Stroke,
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
    pub const KEY: WidgetId = WidgetId(MAP_FIRST + 21);
    /// The chart: a list of the places.
    pub const CHART: WidgetId = WidgetId(MAP_FIRST + 22);
    pub const PROMPTS: WidgetId = WidgetId(MAP_FIRST + 23);
    pub const NO_MAP: WidgetId = WidgetId(MAP_FIRST + 24);
    pub const MAP_HEAD: WidgetId = WidgetId(MAP_FIRST + 26);
    pub const KEY_HEAD: WidgetId = WidgetId(MAP_FIRST + 27);
    /// The paper of the sheet (a click out of the cells closes the details).
    pub const SHEET: WidgetId = WidgetId(MAP_FIRST + 29);
    /// The entries of the key: `KEY_ITEM + index`.
    pub const KEY_ITEM: u64 = MAP_FIRST + 30;
    /// The cells: `CELL + index` (100 cells).
    pub const CELL: u64 = MAP_FIRST + 100;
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

/// The room that the sheet keeps free at its sides, for its tilt and its shadow.
const SHEET_SLACK: f32 = 12.0;
/// The content width that the page form needs for the map sheet of the JS
/// (`mapSheet(278)`: 10 cells of `floor(278 / 10)` = 27 px, the paper padding at each side and
/// [`SHEET_SLACK`]), in journal px. The page padding gets smaller for it (answer A56).
pub(super) const PAGE_SHEET_ROOM: f32 = 270.0 + 2.0 * 11.0 + SHEET_SLACK;

/// The paper of the sheet (`.jr-sheet-paper`).
const SHEET_PAPER: Rgba = Rgba::rgb(0xE9, 0xD8, 0xAE);

/// The sizes of one form, in journal px (`journal.css`, `renderMapBook`, `renderMapPage`).
#[derive(Clone, Copy)]
struct Metrics {
    /// The side of the map in the sheet (`mapSheet(470)` or `mapSheet(278)`).
    sheet: f32,
    /// The padding of the sheet paper.
    pad: f32,
    /// The tilt of the sheet in degrees (`mapSheet(size, rotation)`).
    tilt: f32,
    /// The size of the key labels: the People text size in the book form (the user,
    /// 2026-12-26), a bit smaller in the page form so that two columns fit a phone.
    key_size: f32,
    /// The side of the samples of the key, and the space between its rows.
    key_sample: f32,
    key_gap: f32,
    /// The room at the sides of the sheet.
    slack: f32,
}

impl Metrics {
    fn new(form: Form, look: &Look, kind: Option<Kind>) -> Self {
        if let Some(kind) = kind {
            return Self::hologram(kind, look.unit);
        }
        match form {
            Form::Book => Self {
                sheet: 470.0,
                pad: 18.0,
                tilt: 0.8,
                key_size: 19.0,
                key_sample: 18.0,
                key_gap: 8.0,
                slack: SHEET_SLACK,
            },
            Form::Page => Self {
                sheet: 278.0,
                pad: 11.0,
                tilt: 0.6,
                key_size: 15.0,
                key_sample: 18.0,
                key_gap: 8.0,
                slack: SHEET_SLACK,
            },
        }
    }

    /// The map of the data holocron has no paper: the grid is on the window of light.
    fn hologram(kind: Kind, unit: f32) -> Self {
        let (sheet, key_size) = match kind {
            Kind::Wide => (505.0, 16.5 * unit),
            Kind::Tv => (288.0, 15.0 * unit),
            // As high as the window.
            Kind::Short => (f32::INFINITY, 13.5),
            Kind::Tall => (290.0, 15.0),
        };
        Self {
            sheet,
            pad: 0.0,
            tilt: 0.0,
            key_size,
            key_sample: 22.0 * unit,
            key_gap: 11.0 * unit,
            slack: 0.0,
        }
    }

    /// The height of a row of the key.
    fn key_row(&self) -> f32 {
        self.key_sample.max(self.key_size * LINE_HEIGHT_EM)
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
    /// The page and the content range (device px) of the sheet at the last build, for
    /// "reveal".
    sheet_range: Option<(usize, f32, f32)>,
    /// [`JournalView::teleports`] of the last build.
    teleports: Vec<usize>,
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
                    .map_or_else(String::new, |line| crate::mention::plain(&line.text)),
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

    /// The details of a teleport target show during a teleport choice: the button of the
    /// bubble is "Teleport here" in place of "Read in People".
    fn teleport_target(&self) -> Option<usize> {
        self.focus
            .filter(|focus| self.details && self.teleports.contains(focus))
    }

    fn read(&self) -> JournalInput {
        if let Some(cell) = self.teleport_target() {
            return JournalInput::Teleport { cell };
        }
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
}

/// The prompts under the sheet (`mapHint`): symbols and words.
fn hint_items(
    prompts: &super::JournalPrompts,
    input: InputKind,
    details: bool,
) -> Vec<(Vec<Symbol>, &'static str)> {
    match input {
        InputKind::Keyboard | InputKind::Gamepad => {
            let toggle = da_i18n::text(if details {
                "map-close-details"
            } else {
                "map-view-details"
            });
            [
                prompts
                    .select
                    .as_ref()
                    .map(|s| (Ctx::prompt_symbols(s), da_i18n::text("map-select-place"))),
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
            da_i18n::text(if details {
                "map-click-close"
            } else {
                "map-click-place"
            }),
        )],
        InputKind::Touch => vec![(
            Vec::new(),
            da_i18n::text(if details {
                "map-tap-close"
            } else {
                "map-tap-place"
            }),
        )],
    }
}

/// The height of the prompt row.
fn hint_height(k: f32) -> f32 {
    22.0_f32.max(14.0 * LINE_HEIGHT_EM) * k
}

/// The width of one prompt: its symbols and its words.
fn hint_width(ctx: &Ctx<'_>, symbols: &[Symbol], words: &str, look: &Look) -> f32 {
    let symbols_width = if symbols.is_empty() {
        0.0
    } else {
        ctx.symbols_width(symbols, 4.0) + 6.0 * ctx.s
    };
    symbols_width + ctx.icon_text_width(&hint_text(ctx, words, look))
}

fn hint_text<'a>(ctx: &Ctx<'_>, words: &'a str, look: &Look) -> Text<'a> {
    let color = if look.hologram { look.body } else { look.note };
    Text::new(ctx, words, FontRole::Ui, 14.0, color)
}

/// Draws the prompts in the middle or at the end of `row`, on one line.
fn draw_hint_row(
    out: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    entries: &[(Vec<Symbol>, &'static str)],
    row: RectF,
    look: &Look,
    at_end: bool,
) {
    let ctx = &Ctx {
        s: ctx.s * look.unit,
        ..*ctx
    };
    let widths = entries
        .iter()
        .map(|(symbols, words)| hint_width(ctx, symbols, words, look));
    #[expect(clippy::cast_precision_loss, reason = "a few prompts")]
    let gaps = entries.len().saturating_sub(1) as f32 * 16.0 * ctx.s;
    let width = widths.sum::<f32>() + gaps;
    let height = hint_height(ctx.s);
    let at = PointF::new(
        row.x + ((row.width - width) * if at_end { 1.0 } else { 0.5 }).max(0.0),
        row.y + (row.height - height) / 2.0,
    );
    // A px of room: the sum of the widths can be a little above the width of the line.
    draw_hint(out, ctx, entries, at, width + ctx.s, look);
}

/// Draws the prompt row from `at` in `width`; the items go to a new line when the row is
/// full (`flex-wrap`). Gives the height.
fn draw_hint(
    out: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    entries: &[(Vec<Symbol>, &'static str)],
    at: PointF,
    width: f32,
    look: &Look,
) -> f32 {
    let k = ctx.s;
    let row = hint_height(k);
    let mut x = at.x;
    let mut y = at.y;
    for (symbols, words) in entries {
        let text = hint_text(ctx, words, look).max(width);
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
fn hint_rows_height(
    ctx: &Ctx<'_>,
    entries: &[(Vec<Symbol>, &'static str)],
    width: f32,
    look: &Look,
) -> f32 {
    let mut scratch = Vec::new();
    let at = PointF::new(0.0, 0.0);
    draw_hint(&mut scratch, ctx, entries, at, width, look)
}

/// The layout of the map key (`.jr-key`), in device px.
struct KeyGrid {
    columns: usize,
    /// The width of a column.
    column: f32,
    /// The place of the words in a column.
    text_x: f32,
    /// All words get smaller for a long one.
    fit: f32,
}

fn key_label<'w>(ctx: &Ctx<'_>, words: &'w str, (metrics, look): (&Metrics, &Look)) -> Text<'w> {
    let color = if look.hologram { look.body } else { look.note };
    Text::new(ctx, words, FontRole::Ui, metrics.key_size, color)
}

/// The least room for the entries of the key below a map that does not scroll, in journal px.
const LEAST_KEY_ROOM: f32 = 80.0;

/// The smallest size of the words of the key in two columns.
const LEAST_FIT: f32 = 0.84;

/// Two columns, or one where the longest words do not fit in two.
fn key_grid(ctx: &Ctx<'_>, width: f32, sizes: (&Metrics, &Look)) -> KeyGrid {
    let (metrics, look) = sizes;
    let k = ctx.s;
    let text_x = (metrics.key_sample + 8.0 * look.unit) * k;
    let widest = map_key()
        .into_iter()
        .flatten()
        .map(|entry| ctx.text_width(&key_label(ctx, entry.label, sizes)))
        .fold(1.0, f32::max);
    let column = (width - 14.0 * k) / 2.0;
    let fit = (column - text_x) / widest;
    if fit >= LEAST_FIT {
        let fit = fit.min(1.0);
        KeyGrid {
            columns: 2,
            column,
            text_x,
            fit,
        }
    } else {
        KeyGrid {
            columns: 1,
            column: width,
            text_x,
            fit: 1.0,
        }
    }
}

fn key_height(ctx: &Ctx<'_>, width: f32, sizes: (&Metrics, &Look)) -> f32 {
    let (metrics, k) = (sizes.0, ctx.s);
    let columns = key_grid(ctx, width, sizes).columns;
    let rows = map_key()
        .iter()
        .map(Vec::len)
        .sum::<usize>()
        .div_ceil(columns);
    #[expect(clippy::cast_precision_loss, reason = "a few rows")]
    let rows = rows as f32;
    (rows * metrics.key_row() + (rows - 1.0).max(0.0) * metrics.key_gap) * k
}

/// Draws the map key from `at` in `width`; gives the nodes of the entries.
fn draw_key(
    out: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    at: PointF,
    width: f32,
    (metrics, look): (&Metrics, &Look),
) -> Vec<A11yNode> {
    let k = ctx.s;
    let row = metrics.key_row() * k;
    let side = metrics.key_sample * k;
    let KeyGrid {
        columns,
        column,
        text_x,
        fit,
    } = key_grid(ctx, width, (metrics, look));
    let mut nodes = Vec::new();
    for (index, entry) in map_key().iter().flatten().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "a few entries")]
        let (col, line) = ((index % columns) as f32, (index / columns) as f32);
        let x = at.x + col * (column + 14.0 * k);
        let y = at.y + line * (row + metrics.key_gap * k);
        let sample = RectF::new(x, y + (row - side) / 2.0, side, side);
        draw_sample(out, &entry.sample, sample, ctx);
        let mut words = key_label(ctx, entry.label, (metrics, look)).max(column - text_x);
        words.style.size_px *= fit;
        out.push(ctx.text(x + text_x, y + row / 2.0, words));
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
fn draw_no_map(out: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF, look: &Look) {
    let k = ctx.s;
    out.push(DrawItem::Fill {
        shape: round_rect(rect, 6.0 * k),
        paint: Paint::Lines(LinePattern {
            angle_deg: 135.0,
            period_px: 10.0 * k,
            line_px: 5.0 * k,
            color: faded(look.line, 0.08),
            background: None,
        }),
    });
    let mut stroke = Stroke::new(2.0 * k, Paint::Solid(faded(look.line, 0.55)));
    stroke.dash = Some(Dash {
        on: 6.0 * k,
        off: 4.0 * k,
        offset: 0.0,
    });
    out.push(DrawItem::Stroke {
        shape: round_rect(inset(rect, k), 5.0 * k),
        stroke,
    });
    let color = faded(look.line, 0.8);
    let mut mark = Text::new(ctx, "?", FontRole::Paper, 48.0, faded(look.line, 0.45));
    mark.style.weight = 700;
    let mut title = Text::new(
        ctx,
        da_i18n::text("map-no-map"),
        FontRole::UiBold,
        16.0,
        color,
    );
    title.style.weight = 700;
    let room = rect.width - 32.0 * k;
    title.style.size_px *= (room / ctx.text_width(&title).max(1.0)).min(1.0);
    let words = da_i18n::text("map-find-map");
    let style = Text::new(ctx, words, FontRole::Ui, 14.0, color).style;
    let sub: Vec<Text<'_>> = wrap_text(words, room, &style, &style, ctx.painter)
        .into_iter()
        .map(|line| Text::new(ctx, &words[line], FontRole::Ui, 14.0, color).max(room))
        .collect();
    let gap = 6.0 * k;
    let sub_line = 14.0 * LINE_HEIGHT_EM * k;
    let heads = [(mark, 48.0 * k), (title, 16.0 * LINE_HEIGHT_EM * k)];
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let sub_height = sub.len() as f32 * sub_line;
    let total = heads.iter().map(|(_, height)| height + gap).sum::<f32>() + sub_height;
    let mut y = rect.y + (rect.height - total) / 2.0;
    let mut line = |text: Text<'_>, height: f32, gap: f32| {
        let width = ctx.text_width(&text).min(room);
        out.push(ctx.text(rect.x + (rect.width - width) / 2.0, y + height / 2.0, text));
        y += height + gap;
    };
    for (text, height) in heads {
        line(text, height, gap);
    }
    for text in sub {
        line(text, sub_line, 0.0);
    }
}

/// One part of a page of the Map section, top to bottom.
enum Part {
    KeyHead,
    Key,
    MapHead,
    Sheet,
    Hint,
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
        let look = view.look;
        let kind = view.hologram;
        let metrics = Metrics::new(view.content_form, look, kind);
        let gap = PAGE_GAP * k;
        let mut out = SectionOut {
            pages: vec![Vec::new(); view.pages.len()],
            caption: da_i18n::text("journal-map").to_owned(),
            ..SectionOut::default()
        };
        if view.pages.is_empty() {
            return out;
        }
        let map = journal.map.filter(|_| journal.has_map);
        self.map = map.cloned();
        self.places = places_with_people(journal.lines);
        self.teleports = journal.teleports.to_vec();
        self.places.truncate(100);
        let views = map.map_or_else(Vec::new, |map| cell_views(map, view));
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
        self.widget_focus = view.focus;

        // The page of each part.
        let (places_page, sheet_page) = match view.form {
            Form::Book => (0, 1.min(view.pages.len() - 1)),
            Form::Page => (0, 0),
        };
        let sheet_rect_page = view.pages[sheet_page];
        let hint = hint_items(journal.prompts, journal.input, self.details);
        let other_hint = hint_items(journal.prompts, journal.input, !self.details);
        // The row has room for both texts of the details prompt, and the decorations keep
        // clear of both: the open or close of the details moves no other part.
        // The data holocron has the prompts under its two columns (`SectionView::prompt_row`).
        let hint_in_page = !(look.hologram && view.form == Form::Book);
        let hint_h = if map.is_some() && hint_in_page {
            let height = |entries| hint_rows_height(ctx, entries, sheet_rect_page.width, look);
            height(&hint).max(height(&other_hint))
        } else {
            0.0
        };

        // The sheet size: the map side of the form, made smaller to fit the page.
        let pad = metrics.pad * k;
        let room_w = sheet_rect_page.width - 2.0 * pad - metrics.slack * k;
        // A phone on its side has no room for the head of the map.
        let map_head = kind != Some(Kind::Short);
        let head_h = head_height(k, false, look);
        let room_h = match view.form {
            Form::Book if !map_head => sheet_rect_page.height,
            Form::Book if !hint_in_page => sheet_rect_page.height - head_h - gap,
            Form::Book => sheet_rect_page.height - head_h - 2.0 * gap - hint_h - 2.0 * pad,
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
                if has_map {
                    layout[places_page].push((Part::KeyHead, head_h));
                    layout[places_page].push((
                        Part::Key,
                        key_height(ctx, view.pages[places_page].width, (&metrics, look)),
                    ));
                }
                if map_head {
                    layout[sheet_page].push((Part::MapHead, head_h));
                }
                layout[sheet_page].push((Part::Sheet, if has_map { sheet_side } else { map_side }));
                if has_map && hint_in_page {
                    layout[sheet_page].push((Part::Hint, hint_h));
                }
            }
            Form::Page => {
                let page = &mut layout[0];
                page.push((Part::Sheet, if has_map { sheet_side } else { map_side }));
                if has_map {
                    page.push((Part::Hint, hint_h));
                    page.push((Part::KeyHead, head_h));
                    page.push((
                        Part::Key,
                        key_height(ctx, view.pages[0].width, (&metrics, look)),
                    ));
                    if look.hologram {
                        // The prompt goes under the key.
                        page[1..].rotate_left(1);
                    }
                }
            }
        }

        let focus_order = 0_u32;
        let mut bubble_out = None;
        self.sheet_range = None;
        let mut blocks = Vec::new();
        for (page, (parts, &rect)) in layout.iter().zip(view.pages).enumerate() {
            // Page form: the map stays in its place and only the entries of the key scroll.
            let key = parts
                .iter()
                .position(|(part, _)| view.form == Form::Page && matches!(part, Part::Key));
            let still = key.map_or(0.0, |key| {
                parts[..key].iter().map(|(_, h)| h + gap).sum::<f32>()
            });
            match key.filter(|_| rect.height - still >= LEAST_KEY_ROOM * k) {
                Some(key) => {
                    let (top, scrolled) = parts.split_at(key);
                    let height = rect.height - still;
                    blocks.push((
                        page,
                        RectF {
                            height: still,
                            ..rect
                        },
                        top,
                        false,
                    ));
                    let below = RectF::new(rect.x, rect.y + still, rect.width, height);
                    blocks.push((page, below, scrolled, true));
                }
                None => blocks.push((page, rect, parts.as_slice(), true)),
            }
        }
        for (page, rect, parts, scrolls) in blocks {
            #[expect(clippy::cast_precision_loss, reason = "a few parts")]
            let gaps = parts.len().saturating_sub(1) as f32 * gap;
            let natural = parts.iter().map(|(_, h)| h).sum::<f32>() + gaps;
            let bottom = match view.form {
                Form::Book => 0.0,
                Form::Page => look.page_bottom * k,
            };
            let content = natural + bottom;
            let offset = if scrolls {
                self.scroll.fit(page, rect, content, k)
            } else {
                0.0
            };
            // Book form: the prompts go to the bottom of the page (margin-top auto) when the
            // page has room.
            let free = (rect.height - natural).max(0.0);
            let fade = scrolls
                .then(|| self.scroll.fade_layer(page, rect))
                .flatten();
            // The glow and the frame of a cell at the edge of the map of light.
            let over = if look.hologram { 10.0 * k } else { 0.0 };
            let mut items = vec![DrawItem::PushClip(Shape::Rect(inset(rect, -over)))];
            items.extend(fade.map(DrawItem::PushLayer));
            let mut nodes = Vec::new();
            let mut y = 0.0;
            for (part, height) in parts {
                if view.form == Form::Book && matches!(part, Part::Hint) {
                    y += free;
                }
                let at = PointF::new(rect.x, rect.y + y - offset);
                match part {
                    Part::KeyHead => {
                        page_head(&mut items, ctx, at, da_i18n::text("map-key"), None, look);
                        nodes.push(
                            A11yNode::new(sheet_ids::KEY_HEAD, A11yRole::Heading)
                                .with_name(da_i18n::text("map-key")),
                        );
                    }
                    Part::Key => {
                        let sizes = (&metrics, look);
                        let entries = draw_key(&mut items, ctx, at, rect.width, sizes);
                        nodes.push(
                            A11yNode::new(sheet_ids::KEY, A11yRole::List)
                                .with_name(da_i18n::text("map-key-list"))
                                .with_children(entries),
                        );
                    }
                    Part::MapHead => {
                        page_head(
                            &mut items,
                            ctx,
                            at,
                            da_i18n::text("journal-map"),
                            None,
                            look,
                        );
                        nodes.push(
                            A11yNode::new(sheet_ids::MAP_HEAD, A11yRole::Heading)
                                .with_name(da_i18n::text("journal-map")),
                        );
                    }
                    Part::Sheet => {
                        self.sheet_range = scrolls.then_some((page, y, y + height));
                        // The wide data holocron has the map under the start of its head.
                        let part = if kind == Some(Kind::Wide) { 0.0 } else { 0.5 };
                        let left = |side: f32| at.x + (rect.width - side) * part;
                        let Some(map) = map else {
                            let side = map_side;
                            let boxed_rect = RectF::new(left(side), at.y, side, side);
                            draw_no_map(&mut items, ctx, boxed_rect, look);
                            nodes.push(
                                A11yNode::new(sheet_ids::NO_MAP, A11yRole::Label)
                                    .with_name(da_i18n::text("map-no-map-full"))
                                    .with_bounds(boxed_rect.round_out()),
                            );
                            y += height + gap;
                            continue;
                        };
                        let paper_rect = RectF::new(
                            left(sheet_side).round(),
                            at.y.round(),
                            sheet_side,
                            sheet_side,
                        );
                        if !look.hologram {
                            paper(&mut items, paper_rect, metrics.tilt, k);
                        }
                        let origin = PointF::new(paper_rect.x + pad, paper_rect.y + pad);
                        let ring = self
                            .focus
                            .filter(|_| (keyed || self.details) && !view.tabs_focused);
                        // The details bubble goes over the ring: then the ring stays in the
                        // picture.
                        let mark = ring.filter(|_| !self.details);
                        let chart = Chart {
                            map,
                            views: &views,
                            origin,
                            cell,
                            focus: ring.filter(|_| mark.is_none()),
                            marks: true,
                        };
                        draw_chart(&mut items, &chart, ctx);
                        if !look.hologram {
                            creases(&mut items, paper_rect);
                        }
                        if let Some(focus) = mark {
                            out.focus_mark = in_open_wrappers(&items, |mark| {
                                focus_mark(mark, &chart, focus, ctx, |over| {
                                    creases(over, paper_rect);
                                });
                            });
                        }
                        if !look.hologram {
                            items.push(DrawItem::PopLayer);
                        }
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
                                .with_name(da_i18n::text("map-chart"))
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
                        draw_hint(&mut items, ctx, &hint, at, rect.width, look);
                        draw_hint(&mut out.keep_clear, ctx, &other_hint, at, rect.width, look);
                        let row = RectF::new(at.x, at.y, rect.width, *height);
                        nodes.push(hint_node(&hint, row));
                    }
                }
                y += height + gap;
            }
            if fade.is_some() {
                items.push(DrawItem::PopLayer);
            }
            items.push(DrawItem::PopClip);
            out.items.extend(items);
            if let Some(slot) = out.pages.get_mut(page) {
                slot.extend(nodes);
            }
        }
        if let Some(row) = view.prompt_row.filter(|_| has_map) {
            draw_hint_row(
                &mut out.items,
                ctx,
                &hint,
                row,
                look,
                kind == Some(Kind::Tv),
            );
            if let Some(slot) = out.pages.last_mut() {
                slot.push(hint_node(&hint, row));
            }
        }
        self.scroll.keep_pages(view.pages.len().min(2));

        // The details bubble, over the page of the sheet and its decorations.
        if let Some((page, info, anchor)) = bubble_out {
            let name = info.needed_item.map(|tile| (journal.item_name)(tile));
            let prompts = MapPrompts {
                select: journal.prompts.select.clone(),
                details: journal.prompts.details.clone(),
                read: journal.prompts.read.clone(),
            };
            let people = self.bubble_people(journal);
            let bounds = view.pages[page];
            let spread = (view.form == Form::Book && page == 1).then(|| {
                let left = view.pages[0];
                RectF::new(
                    left.x,
                    left.y.min(bounds.y),
                    bounds.x + bounds.width - left.x,
                    (left.y + left.height).max(bounds.y + bounds.height) - left.y.min(bounds.y),
                )
            });
            // The card of light has the same size on each form of the data holocron.
            let (unit, text_size) = if look.hologram {
                (look.unit, bubble::HOLOGRAM_TEXT)
            } else {
                (1.0, look.sizes.text)
            };
            let built = bubble::build(
                &Ctx {
                    s: k * unit,
                    ..*ctx
                },
                &BubbleInput {
                    info: &info,
                    item_name: name.as_deref(),
                    people: &people,
                    teleport: self.teleport_target().is_some(),
                    input: journal.input,
                    prompts: &prompts,
                    anchor,
                    bounds,
                    spread,
                    room_css: bounds.width / (k * unit),
                    text_size,
                    look,
                },
            );
            out.over.extend(built.items);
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

    /// Without the map the page has no places.
    fn takes_focus(&self) -> bool {
        self.has_map()
    }

    fn leaves_at(&self, direction: Direction) -> bool {
        match (&self.map, self.focus) {
            (Some(map), Some(focus)) => move_focus(map, focus, direction) == focus,
            _ => true,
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
            A11yAction::Scroll { .. }
            | A11yAction::ScrollIntoView(_)
            | A11yAction::Increment(_)
            | A11yAction::Decrement(_)
            | A11yAction::SetValue { .. } => JournalInput::Unused,
        }
    }
}

/// The accessibility node of the prompts `hint` in `row`.
fn hint_node(hint: &[(Vec<Symbol>, &'static str)], row: RectF) -> A11yNode {
    let words: Vec<String> = hint
        .iter()
        .map(|(_, words)| words.replace(CLOSE_ICON, close_icon_name()))
        .collect();
    A11yNode::new(sheet_ids::PROMPTS, A11yRole::Label)
        .with_name(words.join(". "))
        .with_bounds(row.round_out())
}

/// The turned sheet of paper at `rect` with its shadow. The layer of the sheet stays open.
fn paper(items: &mut Vec<DrawItem>, rect: RectF, tilt: f32, k: f32) {
    items.push(DrawItem::PushLayer(Layer {
        opacity: 255,
        filter: None,
        cache: None,
        transform: Some(LayerTransform {
            center: rect.center(),
            degrees: tilt,
            ..LayerTransform::NONE
        }),
        fade: None,
    }));
    items.push(shadow(
        0x4A53_4854_0000_0000 ^ u64::from(rect.width.to_bits()),
        Shape::Rect(rect),
        4.0 * k,
        5.0 * k,
        rgba(42, 29, 16, 0.35),
    ));
    items.push(DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint: Paint::Solid(SHEET_PAPER),
    });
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
