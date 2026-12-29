//! The save picker (Save this game, Open a game file) and Share files (decision 76).
//!
//! The picker is a list of rows in a slot of the sheet, as the Items list: a thumbnail of the
//! game area, the date and the label from the game. In Save, the first row is "New save".
//! The footer buttons act on the selected row (see [`crate::dialogs::DialogButton::SaveRow`]).

use super::widget_id;
use super::{DialogExtras, ITEMS_TOP_FADE, checklist_in, sheet_bar};
use crate::a11y::{A11yNode, A11yRole};
use crate::dialogs::{Dialogs, ShareState, text};
use crate::hud::draw::{Ctx, Text, hit};
use crate::hud::inventory::{GLOW_ROOM, LIST_BAR_ROOM, ListPlan, item_box, list_clip};
use crate::saves::{PICTURE_SIDE, SaveRow};
use crate::screens::files;
use crate::screens::sheet::{self, Block, Button, ListScroll, PadKey, Sheet, SheetCtx, SheetOut};
use crate::theme::{FontRole, gold, panel, size, text as text_color};
use crate::{
    Dash, DrawItem, FontFamily, Image, IntRect, Paint, RectF, Shape, Stroke, TextStyle, TextureId,
    WidgetId,
};

/// A row of the picker (CSS px): the thumbnail and two lines of text.
const ROW_HEIGHT: f32 = 84.0;
const ROW_GAP: f32 = 8.0;
const THUMB: f32 = 72.0;
const ROW_PAD: f32 = 6.0;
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
/// The list is at least this high (CSS px), when it has rows.
const LIST_LEAST: f32 = ROW_HEIGHT * 1.5;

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

/// The blocks of the picker, with a list slot of `list` CSS px.
fn picker_blocks<'a>(
    dialogs: &'a Dialogs,
    extras: &'a DialogExtras,
    saving: bool,
    list: f32,
) -> Vec<Block<'a>> {
    let saves = dialogs.saves();
    let selected = saves.selected_save(saving);
    let has_save = selected.is_some_and(|row| !row.broken);
    let title = Block::Title {
        text: if saving {
            text::save_title()
        } else {
            text::open_title()
        },
        size: 23.0,
        color: text_color::LIGHT,
    };
    let mut blocks = vec![title];
    if saving && dialogs.cannot_save() {
        blocks.push(Block::Note(text::cannot_save()));
    }
    if saves.row_count(saving) == 0 {
        blocks.push(sheet::text(da_i18n::text("saves-empty")));
    } else {
        blocks.push(Block::Slot {
            key: LIST_SLOT,
            height: list,
        });
    }
    let main = if saving {
        let label = if selected.is_some() {
            da_i18n::text("saves-replace")
        } else {
            text::save()
        };
        Button::primary(widget_id::CONTINUE, label).disabled(dialogs.cannot_save())
    } else {
        Button::primary(widget_id::CONTINUE, da_i18n::text("saves-open")).disabled(!has_save)
    };
    let delete = da_i18n::text("saves-delete");
    let mut buttons = vec![
        main,
        Button::secondary(widget_id::SAVE_DELETE, delete)
            .danger()
            .disabled(selected.is_none()),
    ];
    if let Some(label) = extras.save_export {
        buttons.push(Button::secondary(widget_id::SAVE_EXPORT, label).disabled(selected.is_none()));
    }
    if extras.file_server {
        buttons.push(Button::secondary(
            widget_id::SHARE_FILES,
            da_i18n::text("saves-export"),
        ));
    }
    if !saving && dialogs.file_boxes() {
        buttons.push(Button::secondary(
            widget_id::SAVE_OTHER,
            da_i18n::text("saves-other-file"),
        ));
    }
    if extras.save_folder {
        buttons.push(Button::secondary(
            widget_id::SAVE_FOLDER,
            da_i18n::text("saves-show-folder"),
        ));
    }
    buttons.push(Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back));
    blocks.push(Block::Buttons(buttons));
    blocks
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
    let count = dialogs.saves().row_count(saving);
    #[expect(clippy::cast_precision_loss, reason = "at most 201 rows")]
    let content = count as f32 * ROW_HEIGHT + count.saturating_sub(1) as f32 * ROW_GAP;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a window height fits in f32"
    )]
    let window = ctx.layout.viewport.height as f32 / ctx.units();
    let mut list = content.min(window * LIST_MOST).max(LIST_LEAST.min(content));
    while list > LIST_LEAST
        && !sheet::fits(ctx, spec, &picker_blocks(dialogs, extras, saving, list))
    {
        list = (list - 20.0).max(LIST_LEAST);
    }
    let blocks = picker_blocks(dialogs, extras, saving, list);
    let mut out = sheet::build(ctx, spec, &blocks);
    rows(ctx, &mut out, dialogs, extras, saving, spec.z + 1);
    out
}

/// The rows of the picker in the list slot, clipped and scrolled as the Items list.
#[expect(clippy::too_many_lines, reason = "one pass over the rows")]
fn rows(
    ctx: &SheetCtx<'_>,
    out: &mut SheetOut,
    dialogs: &Dialogs,
    extras: &DialogExtras,
    saving: bool,
    z: i32,
) {
    let Some(slot) = out.slot(LIST_SLOT) else {
        return;
    };
    let saves = dialogs.saves();
    let draw = ctx.draw();
    let count = saves.row_count(saving);
    let row_h = draw.px(ROW_HEIGHT);
    let gap = draw.px(ROW_GAP);
    let width = slot.width - draw.px(LIST_BAR_ROOM);
    #[expect(clippy::cast_precision_loss, reason = "at most 201 rows")]
    let content = count as f32 * row_h + count.saturating_sub(1) as f32 * gap;
    let max_scroll = (content - slot.height).max(0.0);
    let focused = ctx.focus.and_then(row_of).filter(|&row| row < count);
    let shown = focused
        .unwrap_or(saves.selected)
        .min(count.saturating_sub(1));
    #[expect(clippy::cast_precision_loss, reason = "at most 201 rows")]
    let shown_bottom = shown as f32 * (row_h + gap) + row_h;
    #[expect(clippy::cast_precision_loss, reason = "at most 201 rows")]
    let shown_top = shown as f32 * (row_h + gap);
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
    #[expect(clippy::cast_precision_loss, reason = "at most 201 rows")]
    let places: Vec<RectF> = (0..count)
        .map(|index| {
            RectF::new(
                slot.x,
                slot.y + index as f32 * (row_h + gap) - scroll,
                width,
                row_h,
            )
        })
        .collect();
    let room = match (ctx.focus_look, places.first()) {
        (Some(_), Some(&row)) => crate::focus_look::room(row, px),
        _ => draw.px(GLOW_ROOM),
    };
    let clip = list_clip(slot, scroll, max_scroll, false, room);
    out.items.push(DrawItem::PushClip(Shape::Rect(clip)));
    let mut children = Vec::with_capacity(count);
    for (index, &place) in places.iter().enumerate() {
        let id = row_id(index);
        let save_index = if saving {
            index.checked_sub(1)
        } else {
            Some(index)
        };
        let shown = save_index.and_then(|at| saves.shown_row(at));
        let save = shown.map(|(_, row)| row);
        let selected = saves.selected == index;
        let visible = place.y + place.height > slot.y && place.y < slot.y + slot.height;
        let name = row_name(save, saves.new_name().as_str());
        if visible {
            let start = out.items.len();
            item_box(&mut out.items, &draw, place, selected, false);
            let texture = shown.and_then(|(at, _)| saves.texture(at));
            let new_name = saves.new_name();
            row_look(
                &mut out.items,
                &mut out.pictures,
                &draw,
                place,
                save,
                texture,
                &new_name,
            );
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
        out.focus_order.insert(index, id);
        let mut node = A11yNode::new(id, A11yRole::Button)
            .with_name(&name)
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
        // After the title, before the buttons.
        let at = dialog.children.len().min(1);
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
    let blocks = [
        Block::Title {
            text: da_i18n::text("saves-delete-title"),
            size: 23.0,
            color: text_color::LIGHT,
        },
        Block::Slot {
            key: DELETE_SLOT,
            height: ROW_HEIGHT,
        },
        sheet::text(da_i18n::text("saves-delete-body")),
        Block::Buttons(vec![
            Button::primary(widget_id::CONTINUE, da_i18n::text("saves-delete-confirm")).danger(),
            Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back),
        ]),
    ];
    let mut out = sheet::build(ctx, spec, &blocks);
    if let Some(place) = out.slot(DELETE_SLOT) {
        let draw = ctx.draw();
        let index = saves.selected.checked_sub(usize::from(saves.saving()));
        let shown = index.and_then(|at| saves.shown_row(at));
        let save = shown.map(|(_, row)| row);
        let texture = shown.and_then(|(at, _)| saves.texture(at));
        item_box(&mut out.items, &draw, place, false, false);
        let new_name = saves.new_name();
        row_look(
            &mut out.items,
            &mut out.pictures,
            &draw,
            place,
            save,
            texture,
            &new_name,
        );
    }
    out
}

/// The thumbnail and the two lines of a row of the picker in `place`: a save, or "New
/// save" (`save` is `None`).
fn row_look(
    items: &mut Vec<DrawItem>,
    pictures: &mut Vec<u32>,
    draw: &Ctx<'_>,
    place: RectF,
    save: Option<&SaveRow>,
    texture: Option<TextureId>,
    new_name: &str,
) {
    let thumb = RectF::new(
        place.x + draw.px(ROW_PAD),
        place.y + (place.height - draw.px(THUMB)) / 2.0,
        draw.px(THUMB),
        draw.px(THUMB),
    );
    match (save, texture) {
        (Some(_), Some(texture)) => {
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
        (Some(_), None) => placeholder(items, draw, thumb, false),
        (None, _) => placeholder(items, draw, thumb, true),
    }
    let left = thumb.x + thumb.width + draw.px(14.0);
    let text_w = (place.x + place.width - left - draw.px(10.0)).max(1.0);
    let (first, second) = row_lines(save, new_name);
    let mid = place.y + place.height / 2.0;
    let mut title = Text::new(draw, &first, FontRole::UiBold, 17.0, text_color::LIGHT);
    title.max_width = Some(text_w);
    items.push(draw.text(left, mid - draw.px(11.0), title));
    let mut note = Text::new(draw, &second, FontRole::Ui, 14.0, text_color::MUTED);
    note.max_width = Some(text_w);
    items.push(draw.text(left, mid + draw.px(12.0), note));
}

/// The two lines of a row: the date and the label, or "New save" and its file name.
fn row_lines(save: Option<&SaveRow>, new_name: &str) -> (String, String) {
    match save {
        None => (
            da_i18n::text("saves-new").to_owned(),
            da_i18n::text_with("saves-new-file", &[("file", new_name.into())]),
        ),
        Some(row) => {
            let second = if row.broken {
                da_i18n::text("saves-broken").to_owned()
            } else {
                row.label
                    .clone()
                    .unwrap_or_else(|| da_i18n::text("saves-reading").to_owned())
            };
            if row.is_autosave() {
                let args = [("label", second.as_str().into())];
                (
                    row.when.clone(),
                    da_i18n::text_with("saves-autosave", &args),
                )
            } else {
                (row.when.clone(), second)
            }
        }
    }
}

/// The accessible name of a row.
fn row_name(save: Option<&SaveRow>, new_name: &str) -> String {
    let (first, second) = row_lines(save, new_name);
    match save {
        Some(row) => format!("{first}, {second}, {}", row.name),
        None => format!("{first}, {second}"),
    }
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
    let stroke = draw.px(1.0);
    out.items.push(DrawItem::Stroke {
        shape: crate::hud::draw::round_rect(
            crate::hud::draw::inset(code_box, stroke / 2.0),
            draw.px(12.0) - stroke / 2.0,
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
