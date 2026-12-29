//! The save picker (Save this game, Open a game file) and Share files (decision 76).
//!
//! The picker is a list of rows in a slot of the sheet, as the Items list: a thumbnail of the
//! game area, the date, the game and its label. In Save, the first row is "New save".
//! The footer buttons act on the selected row (see [`crate::dialogs::DialogButton::SaveRow`]).

use super::widget_id;
use super::{DialogExtras, ITEMS_TOP_FADE, checklist_in, sheet_bar};
use crate::a11y::{A11yNode, A11yRole};
use da_formats::GameKind;
use da_frontend::WorldSummary;

use crate::dialogs::{Dialogs, ShareState, game_name, text};
use crate::game_icon;
use crate::hud::draw::{Ctx, Text, hit};
use crate::hud::inventory::{GLOW_ROOM, LIST_BAR_ROOM, ListPlan, item_box, list_clip};
use crate::saves::{PICTURE_SIDE, SaveRow, Saves};
use crate::screens::files;
use crate::screens::sheet::{
    self, Block, Button, ButtonIcon, GameButton, ListScroll, PadKey, Sheet, SheetCtx, SheetOut,
    Toggle, count_f32,
};
use crate::theme::{FontRole, danger, gold, panel, size, text as text_color};
use crate::{
    Dash, DrawItem, FontFamily, Image, IntRect, Paint, RectF, Shape, Stroke, TextStyle, TextureId,
    WidgetId,
};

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
const NOTE_SIZE: f32 = 14.0;
const NOTE_LINE: f32 = 20.0;
const GAME_ICON: f32 = 18.0;
/// The tabs go beside the title only in a panel with this width inside.
const TITLE_ROW_LEAST: f32 = 540.0;
/// The slot key of the list.
const LIST_SLOT: u32 = 3;
/// The slot key of the QR code and the checklist of the game files in Share files: the QR
/// code at the left, as high as the checklist.
const SHARE_SLOT: u32 = 4;
const SHARE_GAP: f32 = 28.0;
/// Under the QR code and the checklist of Share files: the gap, the label line and the
/// fields of the address and the code, in CSS px.
const SHARE_CODE_GAP: f32 = 18.0;
const SHARE_LABEL: f32 = 20.0;
const SHARE_FIELD: f32 = 56.0;
/// The slot key of the save in the question before Delete.
const DELETE_SLOT: u32 = 5;
/// The list takes up to this part of the window height.
const LIST_MOST: f32 = 0.62;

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
    spec.width = 640.0;
    let inner = sheet::panel_width(ctx, spec) - 2.0 * spec.padding;
    let mut picker = Picker::new(dialogs, extras, saving);
    picker.wide_buttons = sheet::buttons_width(ctx, spec, &picker.buttons()) > inner;
    let row = row_height(ctx, inner);
    let count = count_f32(dialogs.saves().row_count(saving));
    let content = count * row + (count - 1.0).max(0.0) * ROW_GAP;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a window height fits in f32"
    )]
    let window = ctx.layout.viewport.height as f32 / ctx.units();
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
    rows(ctx, &mut out, dialogs, extras, saving, (row, spec.z + 1));
    out
}

/// The height of a row in a list of `width` CSS px: a third line that is too long takes two lines,
/// and then all rows are higher.
fn row_height(ctx: &SheetCtx<'_>, width: f32) -> f32 {
    let draw = ctx.draw();
    let longest = da_i18n::text_with(
        "saves-autosave",
        &[("label", longest_label().as_str().into())],
    );
    let line = Text::new(&draw, &longest, FontRole::Ui, NOTE_SIZE, text_color::MUTED);
    let room = width - LIST_BAR_ROOM - ROW_PAD - THUMB - THUMB_GAP - ROW_END;
    if draw.text_width(&line) > draw.px(room) {
        ROW_HEIGHT + NOTE_LINE
    } else {
        ROW_HEIGHT
    }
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

/// The rows of the picker in the list slot, clipped and scrolled as the Items list. `row`: the
/// height of a row in CSS px, and the z of its hits.
#[expect(clippy::too_many_lines, reason = "one pass over the rows")]
fn rows(
    ctx: &SheetCtx<'_>,
    out: &mut SheetOut,
    dialogs: &Dialogs,
    extras: &DialogExtras,
    saving: bool,
    (row_height, z): (f32, i32),
) {
    let Some(slot) = out.slot(LIST_SLOT) else {
        return;
    };
    let saves = dialogs.saves();
    let draw = ctx.draw();
    let count = saves.row_count(saving);
    let row_h = draw.px(row_height);
    let gap = draw.px(ROW_GAP);
    let width = slot.width - draw.px(LIST_BAR_ROOM);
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
        let look = RowLook::at(saves, index.checked_sub(usize::from(saving)), &new_name);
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
        view: slot,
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
    let saves = dialogs.saves();
    let inner = sheet::panel_width(ctx, spec) - 2.0 * spec.padding;
    let blocks = [
        Block::Title {
            text: da_i18n::text("saves-delete-title"),
            size: 23.0,
            color: text_color::LIGHT,
        },
        Block::Slot {
            key: DELETE_SLOT,
            height: row_height(ctx, inner),
        },
        sheet::text(da_i18n::text("saves-delete-body")),
        Block::Buttons(vec![
            Button::primary(widget_id::CONTINUE, da_i18n::text("saves-delete-confirm")).danger(),
            Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back),
        ]),
    ];
    let mut out = sheet::build(ctx, spec, &blocks);
    if let Some(place) = out.slot(DELETE_SLOT) {
        let index = saves.selected.checked_sub(usize::from(saves.saving()));
        let look = RowLook::at(saves, index, "");
        look.draw(ctx, &mut out.items, &mut out.pictures, place, false);
    }
    out
}

/// What a row of the picker shows: a save, or "New save" (`save` is `None`).
struct RowLook<'a> {
    save: Option<&'a SaveRow>,
    texture: Option<TextureId>,
    title: String,
    detail: String,
}

impl<'a> RowLook<'a> {
    /// The save at place `index` of the list; "New save" for `None`.
    fn at(saves: &'a Saves, index: Option<usize>, new_name: &str) -> Self {
        let shown = index.and_then(|at| saves.shown_row(at));
        let Some((at, save)) = shown else {
            return Self {
                save: None,
                texture: None,
                title: da_i18n::text("saves-new").to_owned(),
                detail: da_i18n::text_with("saves-new-file", &[("file", new_name.into())]),
            };
        };
        Self {
            save: Some(save),
            texture: saves.texture(at),
            title: save.when.clone(),
            detail: detail(save),
        }
    }

    /// The accessible name.
    fn name(&self) -> String {
        let Self { title, detail, .. } = self;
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
        let height = TITLE_LINE + game_line + NOTE_LINE * count_f32(details.len());
        let mut y = place.center().y - draw.px(height / 2.0);
        let mut title = Text::new(draw, &self.title, FontRole::UiBold, 17.0, text_color::LIGHT);
        title.max_width = Some(width);
        items.push(draw.text(left, y + draw.px(TITLE_LINE / 2.0), title));
        y += draw.px(TITLE_LINE);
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
    let label = match &save.summary {
        _ if save.broken => da_i18n::text("saves-broken").to_owned(),
        Some(summary) => crate::saves::label(summary),
        None => da_i18n::text("saves-reading").to_owned(),
    };
    if save.is_autosave() {
        da_i18n::text_with("saves-autosave", &[("label", label.as_str().into())])
    } else {
        label
    }
}

/// The dashed border of a row that cannot open, or of a field to read.
fn dashed_box(items: &mut Vec<DrawItem>, draw: &Ctx<'_>, place: RectF, radius: f32) {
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

/// Share files: the address and the code, with the QR code that has both, while the server
/// runs (else a note that it starts, or why it cannot), and the checklist of the game files.
/// Restart starts the game again with the files there now.
pub(super) fn share_files(
    ctx: &SheetCtx<'_>,
    dialogs: &Dialogs,
    extras: &DialogExtras,
    spec: &mut Sheet<'_>,
) -> SheetOut {
    // Wide, so that the long texts take few lines: the sheet must fit a TV in 1080p.
    spec.width = 900.0;
    let title = Block::Title {
        text: da_i18n::text("share-files-title"),
        size: 23.0,
        color: text_color::LIGHT,
    };
    let buttons = Block::Buttons(vec![
        Button::primary(widget_id::CONTINUE, da_i18n::text("share-files-restart"))
            .disabled(!extras.files.ready()),
        Button::secondary(widget_id::CLOSE, text::close()).pad(PadKey::Back),
    ]);
    let checklist = Block::Slot {
        key: SHARE_SLOT,
        height: files::CHECKLIST_HEIGHT,
    };
    let failed;
    let blocks = match dialogs.share() {
        ShareState::Starting => vec![
            title,
            sheet::text(da_i18n::text("share-files-starting")),
            checklist,
            buttons,
        ],
        ShareState::Failed(error) => {
            failed = da_i18n::text_with("share-files-failed", &[("error", error.as_str().into())]);
            vec![title, Block::Note(&failed), checklist, buttons]
        }
        ShareState::Running { .. } => vec![
            title,
            sheet::text(da_i18n::text("share-files-body")),
            Block::Slot {
                key: SHARE_SLOT,
                height: files::CHECKLIST_HEIGHT + SHARE_CODE_GAP + SHARE_LABEL + SHARE_FIELD,
            },
            sheet::text(da_i18n::text("share-files-note")),
            buttons,
        ],
    };
    let mut out = sheet::build(ctx, spec, &blocks);
    if let Some(slot) = out.slot(SHARE_SLOT) {
        let mut list = slot;
        if let ShareState::Running { url, code } = dialogs.share() {
            let draw = ctx.draw();
            let side = draw.px(files::CHECKLIST_HEIGHT);
            let square = RectF::new(slot.x, slot.y, side, side);
            qr(&mut out.items, &draw, square, &share_link(url, code));
            let shift = side + draw.px(SHARE_GAP);
            list = RectF::new(slot.x + shift, slot.y, slot.width - shift, side);
            let fields = RectF::new(
                slot.x,
                slot.y + side + draw.px(SHARE_CODE_GAP),
                slot.width,
                draw.px(SHARE_LABEL + SHARE_FIELD),
            );
            address_and_code(&mut out, &draw, fields, url, code);
        }
        checklist_in(ctx, &mut out, &extras.files, list);
    }
    out
}

/// The address of the page and the code of Share files side by side in `rect`, each under
/// its label: the address in a box, the code in a dashed field with a slot for each digit,
/// as the world seed.
fn address_and_code(out: &mut SheetOut, draw: &Ctx<'_>, rect: RectF, url: &str, code: &str) {
    let gap = draw.px(16.0);
    let label_h = draw.px(SHARE_LABEL);
    let field_h = draw.px(SHARE_FIELD);
    let half = (rect.width - gap) / 2.0;
    let address_label = da_i18n::text("share-files-address");
    let code_label = da_i18n::text("share-files-code");
    let address = RectF::new(rect.x, rect.y + label_h, half, field_h);
    let code_box = RectF::new(rect.x + half + gap, rect.y + label_h, half, field_h);
    for (words, x) in [(address_label, address.x), (code_label, code_box.x)] {
        let label = Text::new(draw, words, FontRole::Ui, 14.0, text_color::MUTED);
        out.items
            .push(draw.text(x, rect.y + label_h / 2.0 - draw.px(2.0), label));
    }
    out.items.extend(crate::hud::draw::boxed(
        address,
        draw.px(12.0),
        Paint::Solid(panel::P0),
        Some((draw.px(1.0), panel::LINE)),
    ));
    let pad = draw.px(16.0);
    let mut link = mono(draw, url, 17.0, 500);
    link.max_width = Some((address.width - 2.0 * pad).max(1.0));
    out.items
        .push(draw.text(address.x + pad, address.center().y, link));
    dashed_box(&mut out.items, draw, code_box, 12.0);
    // Each digit in the middle of its own slot; the slots share the width of the field.
    #[expect(clippy::cast_precision_loss, reason = "a code of a few digits")]
    let slot = (code_box.width - 2.0 * pad) / code.chars().count().max(1) as f32;
    for (index, (at, digit)) in code.char_indices().enumerate() {
        let digit = mono(draw, &code[at..at + digit.len_utf8()], 30.0, 700);
        let width = draw.text_width(&digit);
        #[expect(clippy::cast_precision_loss, reason = "a code of a few digits")]
        let x = code_box.x + pad + slot * index as f32 + (slot - width) / 2.0;
        out.items.push(draw.text(x, code_box.center().y, digit));
    }
    if let Some(dialog) = out.node.as_mut() {
        let at = dialog.children.len().min(2);
        let nodes = [
            (
                widget_id::SHARE_ADDRESS,
                format!("{address_label}: {url}"),
                address,
            ),
            (
                widget_id::SHARE_CODE,
                format!("{code_label}: {code}"),
                code_box,
            ),
        ]
        .map(|(id, name, place)| {
            A11yNode::new(id, A11yRole::Label)
                .with_name(&name)
                .with_bounds(place.round_out())
        });
        dialog.children.splice(at..at, nodes);
    }
}

/// Gold monospaced text, as the digits of the world seed.
fn mono<'a>(draw: &Ctx<'_>, words: &'a str, size: f32, weight: u16) -> Text<'a> {
    let base = Text::new(draw, words, FontRole::Ui, size, gold::LIGHT);
    Text {
        style: TextStyle {
            family: FontFamily::Mono,
            weight,
            ..base.style
        },
        ..base
    }
}

/// The address in the QR code: the page with the code, so that a phone needs no typing.
#[must_use]
pub fn share_link(url: &str, code: &str) -> String {
    format!("{url}/?code={code}")
}

/// The QR code of `link`, centered in `slot` on a white square with its quiet zone.
fn qr(items: &mut Vec<DrawItem>, draw: &Ctx<'_>, slot: RectF, link: &str) {
    let Some(code) = crate::qr::modules(link) else {
        return;
    };
    let side = slot.height.min(slot.width);
    let quiet = 4;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a QR code has at most 177 modules"
    )]
    let module = (side / (code.size + 2 * quiet) as f32).floor().max(1.0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a QR code has at most 177 modules"
    )]
    let full = module * (code.size + 2 * quiet) as f32;
    let x0 = (slot.x + (slot.width - full) / 2.0).round();
    let y0 = (slot.y + (slot.height - full) / 2.0).round();
    items.extend(crate::hud::draw::boxed(
        RectF::new(x0, y0, full, full),
        draw.px(6.0),
        Paint::Solid(crate::Rgba::rgb(255, 255, 255)),
        None,
    ));
    for y in 0..code.size {
        for x in 0..code.size {
            if code.dark(x, y) {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a QR code has at most 177 modules"
                )]
                let rect = RectF::new(
                    x0 + module * (x + quiet) as f32,
                    y0 + module * (y + quiet) as f32,
                    module,
                    module,
                );
                items.push(DrawItem::Fill {
                    shape: Shape::Rect(rect),
                    paint: Paint::Solid(crate::Rgba::rgb(0, 0, 0)),
                });
            }
        }
    }
}
