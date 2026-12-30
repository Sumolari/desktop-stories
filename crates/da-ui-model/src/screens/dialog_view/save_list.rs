//! The save picker (Save this game, Open a game file).
//!
//! The picker is a list of rows in a slot of the sheet, as the Items list: a thumbnail of the
//! game area, the date, the game and its label. In Save, the first row is "New save".
//! The footer buttons act on the selected row (see [`crate::dialogs::DialogButton::SaveRow`]).

use super::widget_id;
use super::{DialogExtras, ITEMS_TOP_FADE, sheet_bar};
use crate::a11y::{A11yNode, A11yRole};
use da_formats::GameKind;
use da_frontend::WorldSummary;

use crate::dialogs::{DialogPlacement, Dialogs, game_name, text};
use crate::game_icon;
use crate::hud::draw::{Ctx, Text, hit};
use crate::hud::inventory::{GLOW_ROOM, LIST_BAR_ROOM, ListPlan, item_box, list_clip};
use crate::saves::{PICTURE_SIDE, SaveRow, Saves};
use crate::screens::sheet::{
    self, Block, Button, ButtonIcon, GameButton, ListScroll, PadKey, Sheet, SheetCtx, SheetOut,
    Toggle, count_f32,
};
use crate::theme::{FontRole, danger, gold, panel, size, text as text_color};
use crate::{Dash, DrawItem, Image, IntRect, Paint, RectF, Shape, Stroke, TextureId, WidgetId};

/// A row of the picker (CSS px): the thumbnail and three lines of text: the
/// date, the game, and what the save is.
const ROW_HEIGHT: f32 = 88.0;
const ROW_GAP: f32 = 8.0;
const THUMB: f32 = 72.0;
const ROW_PAD: f32 = 8.0;
const THUMB_GAP: f32 = 14.0;
/// The space after the texts of a row.
const ROW_END: f32 = 10.0;
const TITLE_LINE: f32 = 24.0;
/// 2028-08-28 08:48: a date with wide digits.
const WIDE_DATE: i64 = 1_851_065_280_000;
const NOTE_SIZE: f32 = 14.0;
const NOTE_LINE: f32 = 20.0;
const GAME_ICON: f32 = 18.0;
/// The tabs go beside the title only in a panel with this width inside.
const TITLE_ROW_LEAST: f32 = 540.0;
/// The slot key of the list.
const LIST_SLOT: u32 = 3;
/// The slot key of the save in the question before Delete.
const DELETE_SLOT: u32 = 5;
/// The list takes up to this part of the window height.
const LIST_MOST: f32 = 0.62;
/// The width of the picker.
const WIDTH: f32 = 640.0;
/// The width in a sheet of a window up to [`LOW_WINDOW`] high (a phone on its side), as New game.
const LOW_WIDTH: f32 = super::NEW_GAME_WIDE;
const LOW_WINDOW: f32 = 480.0;

/// The id of row `index` of the picker.
#[must_use]
pub fn row_id(index: usize) -> WidgetId {
    WidgetId(widget_id::SAVE_ROW_FIRST.0 + u64::try_from(index).unwrap_or(u64::MAX))
}

/// The row of the picker that `id` is, if any.
#[must_use]
pub fn row_of(id: WidgetId) -> Option<usize> {
    let first = widget_id::SAVE_ROW_FIRST.0;
    let last = first + crate::saves::MAX_SAVES as u64 + 1;
    (first..last)
        .contains(&id.0)
        .then(|| usize::try_from(id.0 - first).ok())
        .flatten()
}

/// How much the picker leaves out, so that it fits in a low window.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Room {
    All,
    /// The tabs beside the title, and no note about the selected save.
    NoNote,
    /// No note under the toggle, too, and one row at least.
    Least,
}

impl Room {
    const fn least_rows(self) -> f32 {
        match self {
            Self::All | Self::NoNote => 1.5,
            Self::Least => 1.0,
        }
    }
}

/// The parts of the picker that need texts of their own.
struct Picker<'a> {
    dialogs: &'a Dialogs,
    extras: &'a DialogExtras,
    saving: bool,
    tabs: Option<[GameButton<'a>; 2]>,
    hidden_note: Option<String>,
    note: Option<String>,
    /// The buttons after Delete fill a row of their own.
    wide_buttons: bool,
}

impl<'a> Picker<'a> {
    fn new(dialogs: &'a Dialogs, extras: &'a DialogExtras, saving: bool) -> Self {
        let saves = dialogs.saves();
        let missing = saves.unusable().filter(|_| !saving);
        let tab = |id, game| GameButton {
            id,
            game,
            name: game_name(game),
            note: "",
            checked: game == saves.shown_game(),
            has_files: missing.is_none_or(|(without, _)| without != game),
        };
        Self {
            dialogs,
            extras,
            saving,
            tabs: saves.has_tabs().then(|| {
                [
                    tab(widget_id::GAME_INDY, GameKind::Indy),
                    tab(widget_id::GAME_YODA, GameKind::Yoda),
                ]
            }),
            hidden_note: missing.map(|(game, count)| {
                let count = count.to_string();
                let args = [
                    ("count", count.as_str().into()),
                    ("game", game_name(game).into()),
                ];
                da_i18n::text_with("saves-hidden-note", &args)
            }),
            note: (!saving).then(|| game_note(dialogs, extras)).flatten(),
            wide_buttons: false,
        }
    }

    fn buttons(&self) -> Vec<Button<'a>> {
        let Self {
            dialogs,
            extras,
            saving,
            ..
        } = *self;
        let selected = dialogs.saves().selected_save(saving);
        let main = if saving {
            let label = if selected.is_some() {
                da_i18n::text("saves-replace")
            } else {
                text::save()
            };
            Button::primary(widget_id::CONTINUE, label).disabled(dialogs.cannot_save())
        } else {
            let opens = selected.is_some_and(|row| row.usable && !row.broken);
            Button::primary(widget_id::CONTINUE, da_i18n::text("saves-open")).disabled(!opens)
        };
        let mut buttons = vec![main];
        if let Some(export) = extras.save_export {
            buttons.push(
                Button::secondary(widget_id::SAVE_EXPORT, export.label)
                    .icon(export.icon)
                    .disabled(selected.is_none()),
            );
        }
        buttons.push(
            Button::secondary(widget_id::SAVE_DELETE, da_i18n::text("saves-delete"))
                .danger()
                .disabled(selected.is_none()),
        );
        let wide = |button: Button<'a>| {
            if self.wide_buttons {
                button.grow()
            } else {
                button
            }
        };
        if extras.file_server {
            let label = da_i18n::text("saves-export");
            buttons.push(wide(Button::secondary(widget_id::SHARE_FILES, label)));
        }
        if !saving && dialogs.file_boxes() {
            let label = da_i18n::text("saves-other-file");
            buttons.push(wide(Button::secondary(widget_id::SAVE_OTHER, label)));
        }
        let cancel = Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back);
        buttons.push(wide(cancel));
        buttons
    }

    /// The blocks with a list slot of `list` CSS px.
    fn blocks(&'a self, room: Room, title_row: bool, list: f32) -> Vec<Block<'a>> {
        let saves = self.dialogs.saves();
        let words = if self.saving {
            text::save_title()
        } else {
            text::open_title()
        };
        let title = Block::Title {
            text: words,
            size: 23.0,
            color: text_color::LIGHT,
        };
        let legend = da_i18n::text("saves-games");
        let mut blocks = match self.tabs {
            None => vec![title],
            Some(games) if room > Room::All && title_row => vec![Block::TitleSwitch {
                text: words,
                size: 23.0,
                legend,
                games,
            }],
            Some(games) => vec![title, Block::GameSwitch { legend, games }],
        };
        if self.saving && self.dialogs.cannot_save() {
            blocks.push(Block::Note(text::cannot_save()));
        }
        if saves.row_count(self.saving) == 0 {
            blocks.push(sheet::text(da_i18n::text("saves-empty")));
        } else {
            blocks.push(Block::Slot {
                key: LIST_SLOT,
                height: list,
            });
        }
        if let Some(note) = &self.hidden_note {
            blocks.push(Block::Toggle(Toggle {
                id: widget_id::SAVE_UNUSABLE,
                label: da_i18n::text("saves-show-hidden"),
                note: if room == Room::Least { "" } else { note },
                on: saves.shows_unusable(),
            }));
        }
        if let Some(note) = self.note.as_deref().filter(|_| room == Room::All) {
            blocks.push(sheet::text(note));
        }
        blocks.push(Block::Buttons(self.buttons()));
        blocks
    }
}

/// The note about the selected save of Open: its game is not in play, or has no files.
fn game_note(dialogs: &Dialogs, extras: &DialogExtras) -> Option<String> {
    let saves = dialogs.saves();
    let save = saves.selected_save(false)?;
    let args = [("game", game_name(save.game).into())];
    if !save.usable {
        return Some(match extras.save_export.map(|export| export.icon) {
            Some(ButtonIcon::Share) => da_i18n::text_with("saves-add-files-share", &args),
            _ => da_i18n::text_with("saves-add-files", &args),
        });
    }
    if save.game != saves.in_play() {
        return Some(da_i18n::text_with("saves-game-changes", &args));
    }
    let both = saves.has_tabs() && saves.unusable().is_none();
    both.then(|| da_i18n::text_with("saves-game-stays", &args))
}

/// The picker: the sheet with the list as high as its rows, at most [`LIST_MOST`] of the
/// window, less when the sheet does not fit then.
pub(super) fn picker(
    ctx: &SheetCtx<'_>,
    dialogs: &Dialogs,
    extras: &DialogExtras,
    spec: &mut Sheet<'_>,
    saving: bool,
) -> SheetOut {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a window height fits in f32"
    )]
    let window = ctx.layout.viewport.height as f32 / ctx.units();
    let low_sheet = ctx.placement == DialogPlacement::Sheet && window <= LOW_WINDOW;
    spec.width = if low_sheet { LOW_WIDTH } else { WIDTH };
    let inner = sheet::panel_width(ctx, spec) - 2.0 * spec.padding;
    let mut picker = Picker::new(dialogs, extras, saving);
    picker.wide_buttons = sheet::buttons_width(ctx, spec, &picker.buttons()) > inner;
    let rows = Rows::new(ctx, inner, has_autosaves(dialogs.saves()));
    let row = rows.height;
    let count = count_f32(dialogs.saves().row_count(saving));
    let content = count * row + (count - 1.0).max(0.0) * ROW_GAP;
    let most = content.min(window * LIST_MOST);
    let title_row = inner >= TITLE_ROW_LEAST;
    let mut fitting = None;
    for room in [Room::All, Room::NoNote, Room::Least] {
        let least = (row * room.least_rows()).min(content);
        let mut list = most.max(least);
        let fits = |list| sheet::fits(ctx, spec, &picker.blocks(room, title_row, list));
        while list > least && !fits(list) {
            list = (list - 20.0).max(least);
        }
        let done = fits(list);
        fitting = Some((room, list));
        if done {
            break;
        }
    }
    let (room, list) = fitting.unwrap_or((Room::All, most));
    let mut out = sheet::build(ctx, spec, &picker.blocks(room, title_row, list));
    self::rows(ctx, &mut out, dialogs, extras, saving, (rows, spec.z + 1));
    out
}

/// The rows of a list: all have the height of the row with the most lines.
#[derive(Clone, Copy)]
struct Rows {
    /// In CSS px.
    height: f32,
    /// "Autosave" and the date do not fit on one line: the date has its own.
    date_apart: bool,
}

impl Rows {
    /// The rows of a list of `width` CSS px. `autosaves`: the list has some.
    fn new(ctx: &SheetCtx<'_>, width: f32, autosaves: bool) -> Self {
        let draw = ctx.draw();
        let room = draw.px(width - ROW_PAD - THUMB - THUMB_GAP - ROW_END);
        let label = longest_label();
        let label = Text::new(&draw, &label, FontRole::Ui, NOTE_SIZE, text_color::MUTED);
        let title = autosave_title(&crate::saves::when_text(WIDE_DATE, 0));
        let title = title_text(&draw, &title);
        let date_apart = autosaves && draw.text_width(&title) > room;
        let more = u8::from(date_apart) + u8::from(draw.text_width(&label) > room);
        Self {
            height: ROW_HEIGHT + NOTE_LINE * f32::from(more),
            date_apart,
        }
    }
}

fn has_autosaves(saves: &Saves) -> bool {
    (0..)
        .map_while(|index| saves.shown_row(index))
        .any(|(_, save)| save.is_autosave())
}

fn autosave_title(when: &str) -> String {
    da_i18n::text_with("saves-autosave-when", &[("when", when.into())])
}

fn title_text<'a>(draw: &Ctx<'_>, title: &'a str) -> Text<'a> {
    Text::new(draw, title, FontRole::UiBold, 17.0, text_color::LIGHT)
}

fn longest_label() -> String {
    let labels = (1..=3).map(|size| {
        crate::saves::label(&WorldSummary {
            world_size: Some(size),
            puzzles: 10,
            solved: 10,
        })
    });
    labels.max_by_key(String::len).unwrap_or_default()
}

/// The rows of the picker in the list slot, clipped and scrolled as the Items list, but as wide
/// as the buttons: the scroll bar is in the padding of the dialog. `row`: the
/// height of a row in CSS px, and the z of its hits.
#[expect(clippy::too_many_lines, reason = "one pass over the rows")]
fn rows(
    ctx: &SheetCtx<'_>,
    out: &mut SheetOut,
    dialogs: &Dialogs,
    extras: &DialogExtras,
    saving: bool,
    (rows, z): (Rows, i32),
) {
    let Some(slot) = out.slot(LIST_SLOT) else {
        return;
    };
    let saves = dialogs.saves();
    let draw = ctx.draw();
    let count = saves.row_count(saving);
    let row_h = draw.px(rows.height);
    let gap = draw.px(ROW_GAP);
    let width = slot.width;
    let content = count_f32(count) * row_h + count_f32(count.saturating_sub(1)) * gap;
    let max_scroll = (content - slot.height).max(0.0);
    let focused = ctx.focus.and_then(row_of).filter(|&row| row < count);
    let shown = focused
        .unwrap_or(saves.selected)
        .min(count.saturating_sub(1));
    let shown_top = count_f32(shown) * (row_h + gap);
    let shown_bottom = shown_top + row_h;
    let scroll = extras.items_scroll.map_or_else(
        || {
            (shown_bottom - slot.height)
                .max(0.0)
                .min(shown_top)
                .clamp(0.0, max_scroll)
        },
        |css| draw.px(css).clamp(0.0, max_scroll),
    );
    let px = draw.px(1.0);
    out.list = Some(ListScroll {
        view: slot,
        offset: scroll / px,
        max: max_scroll / px,
        px,
        bar: None,
    });
    let places: Vec<RectF> = (0..count)
        .map(|index| {
            let y = slot.y + count_f32(index) * (row_h + gap) - scroll;
            RectF::new(slot.x, y, width, row_h)
        })
        .collect();
    let room = match (ctx.focus_look, places.first()) {
        (Some(_), Some(&row)) => crate::focus_look::room(row, px),
        _ => draw.px(GLOW_ROOM),
    };
    let clip = list_clip(slot, scroll, max_scroll, false, room);
    out.items.push(DrawItem::PushClip(Shape::Rect(clip)));
    let mut children = Vec::with_capacity(count);
    // The tabs are before the list, the toggle and the buttons after it.
    let is_tab = |id: WidgetId| matches!(id, widget_id::GAME_INDY | widget_id::GAME_YODA);
    let first = out.focus_order.iter().filter(|&&id| is_tab(id)).count();
    let new_name = saves.new_name();
    for (index, &place) in places.iter().enumerate() {
        let id = row_id(index);
        let look = RowLook::at(
            saves,
            index.checked_sub(usize::from(saving)),
            &new_name,
            rows,
        );
        let selected = saves.selected == index;
        let visible = place.y + place.height > slot.y && place.y < slot.y + slot.height;
        if visible {
            let start = out.items.len();
            look.draw(ctx, &mut out.items, &mut out.pictures, place, selected);
            if focused == Some(index) {
                let radius = draw.px(size::RADIUS_ROW);
                crate::focus_look::mark(&mut out.items, start, place, radius, ctx.focus_look, px);
            } else if ctx.hover == Some(id) {
                let radius = draw.px(size::RADIUS_ROW);
                out.items
                    .extend(crate::focus_look::hover(place, radius, px));
            }
            let top = place.y.max(slot.y);
            let bottom = (place.y + place.height).min(slot.y + slot.height);
            let area = RectF::new(place.x, top, place.width, bottom - top);
            out.hits.push(hit(id, area, z, u32::try_from(index).ok()));
        }
        out.focus_order.insert(first + index, id);
        let mut node = A11yNode::new(id, A11yRole::Button)
            .with_name(look.name())
            .with_bounds(place.round_out());
        node.focusable = true;
        node.toggled = Some(selected);
        children.push(node);
    }
    out.items.push(DrawItem::PopClip);
    let plan = ListPlan {
        view: RectF {
            width: slot.width + draw.px(LIST_BAR_ROOM),
            ..slot
        },
        items: places,
        scroll,
        max_scroll,
        content,
        row: false,
    };
    sheet_bar(out, &draw, &plan);
    if scroll > 0.0 {
        out.items.push(sheet::edge_fade(
            RectF::new(slot.x, slot.y, width, draw.px(ITEMS_TOP_FADE)),
            true,
        ));
    }
    if count > 0 {
        out.primary = Some(row_id(saves.selected.min(count - 1)));
    }
    if let Some(dialog) = out.node.as_mut() {
        // After the title and the tabs, before the toggle and the buttons.
        let is_group = |node: &&A11yNode| node.role == A11yRole::RadioGroup;
        let tabs = dialog.children.iter().filter(is_group).count();
        let at = dialog.children.len().min(1 + tabs);
        dialog.children.splice(at..at, children);
    }
}

/// The question before Delete: the selected save as its row of the picker, and that the
/// delete cannot be undone.
pub(super) fn delete_question(
    ctx: &SheetCtx<'_>,
    dialogs: &Dialogs,
    spec: &mut Sheet<'_>,
) -> SheetOut {
    spec.width = 520.0;
    spec.warning = true;
    let saves = dialogs.saves();
    let inner = sheet::panel_width(ctx, spec) - 2.0 * spec.padding;
    let index = saves.selected.checked_sub(usize::from(saves.saving()));
    let selected = index.and_then(|index| saves.shown_row(index));
    let is_autosave = selected.is_some_and(|(_, save)| save.is_autosave());
    let rows = Rows::new(ctx, inner, is_autosave);
    let blocks = [
        Block::Title {
            text: da_i18n::text("saves-delete-title"),
            size: 23.0,
            color: text_color::LIGHT,
        },
        Block::Slot {
            key: DELETE_SLOT,
            height: rows.height,
        },
        sheet::text(da_i18n::text("saves-delete-body")),
        Block::Buttons(vec![
            Button::primary(widget_id::CONTINUE, da_i18n::text("saves-delete-confirm")).danger(),
            Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back),
        ]),
    ];
    let mut out = sheet::build(ctx, spec, &blocks);
    if let Some(place) = out.slot(DELETE_SLOT) {
        let look = RowLook::at(saves, index, "", rows);
        look.draw(ctx, &mut out.items, &mut out.pictures, place, false);
    }
    out
}

/// What a row of the picker shows: a save, or "New save" (`save` is `None`).
struct RowLook<'a> {
    save: Option<&'a SaveRow>,
    texture: Option<TextureId>,
    title: String,
    /// The date of an autosave whose title has no room for it.
    date: Option<String>,
    detail: String,
}

impl<'a> RowLook<'a> {
    /// The save at place `index` of the list; "New save" for `None`.
    fn at(saves: &'a Saves, index: Option<usize>, new_name: &str, rows: Rows) -> Self {
        let shown = index.and_then(|at| saves.shown_row(at));
        let Some((at, save)) = shown else {
            return Self {
                save: None,
                texture: None,
                title: da_i18n::text("saves-new").to_owned(),
                date: None,
                detail: da_i18n::text_with("saves-new-file", &[("file", new_name.into())]),
            };
        };
        let (title, date) = if !save.is_autosave() {
            (save.when.clone(), None)
        } else if rows.date_apart {
            let title = da_i18n::text("saves-autosave").to_owned();
            (title, Some(save.when.clone()))
        } else {
            (autosave_title(&save.when), None)
        };
        Self {
            save: Some(save),
            texture: saves.texture(at),
            title,
            date,
            detail: detail(save),
        }
    }

    /// The accessible name.
    fn name(&self) -> String {
        let Self { detail, .. } = self;
        let title = self.date.as_ref().map_or_else(
            || self.title.clone(),
            |date| format!("{}, {date}", self.title),
        );
        match self.save {
            Some(save) => {
                let game = game_name(save.game);
                format!("{title}, {game}, {detail}, {}", save.name)
            }
            None => format!("{title}, {detail}"),
        }
    }

    fn draw(
        &self,
        ctx: &SheetCtx<'_>,
        items: &mut Vec<DrawItem>,
        pictures: &mut Vec<u32>,
        place: RectF,
        selected: bool,
    ) {
        let draw = &ctx.draw();
        let usable = self.save.is_none_or(|save| save.usable);
        if usable || selected {
            item_box(items, draw, place, selected, false);
        } else {
            dashed_box(items, draw, place, size::RADIUS_ROW);
        }
        let side = draw.px(THUMB);
        let thumb = RectF::new(
            place.x + draw.px(ROW_PAD),
            place.y + (place.height - side) / 2.0,
            side,
            side,
        );
        self.picture(items, pictures, draw, thumb);
        let left = thumb.x + side + draw.px(THUMB_GAP);
        let width = (place.x + place.width - left - draw.px(ROW_END)).max(1.0);
        let color = if usable {
            text_color::MUTED
        } else {
            danger::TEXT
        };
        let detail = Text::new(draw, &self.detail, FontRole::Ui, NOTE_SIZE, color);
        let details = sheet::wrap_words(ctx.painter, &self.detail, detail.style, width);
        let game_line = if self.save.is_some() { NOTE_LINE } else { 0.0 };
        let date_line = if self.date.is_some() { NOTE_LINE } else { 0.0 };
        let height = TITLE_LINE + date_line + game_line + NOTE_LINE * count_f32(details.len());
        let mut y = place.center().y - draw.px(height / 2.0);
        let mut title = title_text(draw, &self.title);
        title.max_width = Some(width);
        items.push(draw.text(left, y + draw.px(TITLE_LINE / 2.0), title));
        y += draw.px(TITLE_LINE);
        if let Some(date) = &self.date {
            let mut date = Text::new(draw, date, FontRole::Ui, NOTE_SIZE, text_color::LIGHT);
            date.max_width = Some(width);
            items.push(draw.text(left, y + draw.px(NOTE_LINE / 2.0), date));
            y += draw.px(NOTE_LINE);
        }
        if let Some(save) = self.save {
            let mid = y + draw.px(NOTE_LINE / 2.0);
            let side = draw.px(GAME_ICON);
            let icon = RectF::new(left, mid - side / 2.0, side, side);
            items.extend(game_icon::items(save.game, save.usable, icon));
            let shift = draw.px(GAME_ICON + 7.0);
            let name = game_name(save.game);
            let mut name = Text::new(draw, name, FontRole::Ui, NOTE_SIZE, text_color::MUTED);
            name.max_width = Some((width - shift).max(1.0));
            items.push(draw.text(left + shift, mid, name));
            y += draw.px(NOTE_LINE);
        }
        for words in details {
            let mut line = Text::new(draw, &words, FontRole::Ui, NOTE_SIZE, color);
            line.max_width = Some(width);
            items.push(draw.text(left, y + draw.px(NOTE_LINE / 2.0), line));
            y += draw.px(NOTE_LINE);
        }
    }

    fn picture(
        &self,
        items: &mut Vec<DrawItem>,
        pictures: &mut Vec<u32>,
        draw: &Ctx<'_>,
        thumb: RectF,
    ) {
        let Some(texture) = self.texture else {
            placeholder(items, draw, thumb, self.save.is_none());
            return;
        };
        if let TextureId::Picture { id, .. } = texture {
            pictures.push(id);
        }
        items.push(DrawItem::Image(Image {
            texture,
            source: IntRect::new(0, 0, PICTURE_SIDE, PICTURE_SIDE),
            dest: thumb.round_out(),
            rotation_deg: 0.0,
            opacity: u8::MAX,
        }));
    }
}

/// The third line of a save.
fn detail(save: &SaveRow) -> String {
    if !save.usable {
        return da_i18n::text("saves-files-missing").to_owned();
    }
    match &save.summary {
        _ if save.broken => da_i18n::text("saves-broken").to_owned(),
        Some(summary) => crate::saves::label(summary),
        None => da_i18n::text("saves-reading").to_owned(),
    }
}

/// The dashed border of a row that cannot open, or of a field to read.
pub(super) fn dashed_box(items: &mut Vec<DrawItem>, draw: &Ctx<'_>, place: RectF, radius: f32) {
    let stroke = draw.px(1.0);
    items.push(DrawItem::Stroke {
        shape: crate::hud::draw::round_rect(
            crate::hud::draw::inset(place, stroke / 2.0),
            draw.px(radius) - stroke / 2.0,
        ),
        stroke: Stroke {
            dash: Some(Dash {
                on: draw.px(4.0),
                off: draw.px(3.0),
                offset: 0.0,
            }),
            ..Stroke::new(stroke, Paint::Solid(panel::LINE_DASHED))
        },
    });
}

/// The box of a thumbnail that the UI has not made yet, or the "+" of "New save".
fn placeholder(items: &mut Vec<DrawItem>, draw: &Ctx<'_>, thumb: RectF, plus: bool) {
    items.extend(crate::hud::draw::boxed(
        thumb,
        draw.px(8.0),
        Paint::Solid(panel::P0),
        Some((draw.px(1.0), panel::LINE)),
    ));
    if plus {
        let (cx, cy) = (thumb.x + thumb.width / 2.0, thumb.y + thumb.height / 2.0);
        let (long, thick) = (draw.px(28.0), draw.px(4.0));
        for rect in [
            RectF::new(cx - long / 2.0, cy - thick / 2.0, long, thick),
            RectF::new(cx - thick / 2.0, cy - long / 2.0, thick, long),
        ] {
            items.push(DrawItem::Fill {
                shape: Shape::Rect(rect),
                paint: Paint::Solid(gold::GOLD),
            });
        }
    }
}
