//! Share files (decision 76): the address of the file server of the app, its code, and the QR
//! code with both. The TV shows the checklist of the game files beside them; a phone sends the
//! link.

use super::save_list::dashed_box;
use super::{DialogExtras, checklist_in, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::dialogs::{DialogPlacement, Dialogs, ShareState, text};
use crate::hud::draw::{Ctx, Text, boxed, hit};
use crate::screens::files;
use crate::screens::sheet::{
    self, Block, Button, ButtonIcon, Close, PadKey, Run, Sheet, SheetCtx, SheetOut, count_f32,
};
use crate::theme::{FontRole, gold, panel, text as text_color};
use crate::{DrawItem, FontFamily, Paint, RectF, Shape, TextStyle};

/// The slot key of the QR code and the checklist of the game files in Share files: the QR
/// code at the left, as high as the checklist.
const SHARE_SLOT: u32 = 4;
const SHARE_GAP: f32 = 28.0;
/// Under the QR code and the checklist of Share files: the gap, the label line and the
/// fields of the address and the code, in CSS px.
const SHARE_CODE_GAP: f32 = 18.0;
const SHARE_LABEL: f32 = 20.0;
const SHARE_FIELD: f32 = 56.0;

// The window of a phone, in CSS px.
const BOX_SLOT: u32 = 6;
const BOX_HEIGHT: f32 = 130.0;
const BOX_PAD: f32 = 16.0;
const QR_SLOT: u32 = 7;
const QR_SMALL: f32 = 104.0;
const QR_GAP: f32 = 17.0;
const SCAN_SIZE: f32 = 16.0;
const SCAN_LINE: f32 = 22.0;
/// The radius of the white square of a QR code.
const QR_RADIUS: f32 = 6.0;
/// The modules of the quiet zone at each side of a QR code.
const QR_QUIET: usize = 4;
const CODE_SLOT: u32 = 8;
const CODE_HEIGHT: f32 = 34.0;
/// The large QR code is not smaller than this, or the window takes two columns.
const QR_LEAST: f32 = 220.0;
const QR_MOST: f32 = 420.0;

/// How the window of a phone puts its blocks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkForm {
    Column,
    TwoColumns,
    /// Two columns with less space and no first text, for a phone on its side.
    Low,
}

fn title(words: &str) -> Block<'_> {
    Block::Title {
        text: words,
        size: 23.0,
        color: text_color::LIGHT,
    }
}

const fn close(label: &str) -> Close<'_> {
    Close {
        id: widget_id::CLOSE,
        label,
    }
}

/// Share files of a phone or a tablet: "Send the link…" first, then the address with the code,
/// and a small QR code, which a tap makes larger ([`large_code`]).
pub(super) fn link(ctx: &SheetCtx<'_>, dialogs: &Dialogs, spec: &mut Sheet<'_>) -> SheetOut {
    spec.close = Some(close(text::close()));
    let name = da_i18n::text("share-files-title");
    let (url, code) = match dialogs.share() {
        ShareState::Running { url, code } => (url, code),
        ShareState::Starting => {
            let note = sheet::text(da_i18n::text("share-files-starting"));
            return sheet::build(ctx, spec, &[title(name), note]);
        }
        ShareState::Failed(error) => {
            let args = [("error", error.as_str().into())];
            let failed = da_i18n::text_with("share-files-failed", &args);
            return sheet::build(ctx, spec, &[title(name), Block::Note(&failed)]);
        }
    };
    let (padding, gap) = (spec.padding, spec.gap);
    for form in [LinkForm::Column, LinkForm::TwoColumns, LinkForm::Low] {
        spec.width = if form == LinkForm::Column {
            460.0
        } else {
            760.0
        };
        let low = form == LinkForm::Low;
        spec.padding = if low { 20.0 } else { padding };
        spec.gap = if low { 12.0 } else { gap };
        if sheet::fits(ctx, spec, &link_blocks(name, form)) || low {
            let mut out = sheet::build(ctx, spec, &link_blocks(name, form));
            address_box(ctx, &mut out, url, code);
            small_code(ctx, &mut out, spec.z + 1, &link_with_code(url, code));
            return out;
        }
    }
    unreachable!("the last form always shows")
}

fn link_blocks(name: &str, form: LinkForm) -> Vec<Block<'_>> {
    let send = Button::primary(widget_id::CONTINUE, da_i18n::text("share-link-send"));
    let send = Block::Buttons(vec![send.icon(ButtonIcon::Share)]);
    let send_note = sheet::text(da_i18n::text("share-link-send-note"));
    let address = Block::Slot {
        key: BOX_SLOT,
        height: BOX_HEIGHT,
    };
    let code = Block::Slot {
        key: QR_SLOT,
        height: QR_SMALL,
    };
    let keep_open = Block::Text(vec![Run {
        text: da_i18n::text("share-link-note"),
        strong: true,
    }]);
    let mut blocks = vec![title(name)];
    if form != LinkForm::Low {
        blocks.push(sheet::text(da_i18n::text("share-link-body")));
    }
    if form == LinkForm::Column {
        blocks.extend([send, send_note, address, code]);
    } else {
        blocks.push(Block::Columns(vec![send, send_note], vec![address, code]));
    }
    blocks.push(keep_open);
    blocks
}

/// The address and the code under their labels in one box.
fn address_box(ctx: &SheetCtx<'_>, out: &mut SheetOut, url: &str, code: &str) {
    let Some(slot) = out.slot(BOX_SLOT) else {
        return;
    };
    let draw = &ctx.draw();
    out.items.extend(boxed(
        slot,
        draw.px(12.0),
        Paint::Solid(panel::P1),
        Some((draw.px(1.0), panel::LINE)),
    ));
    let x = slot.x + draw.px(BOX_PAD);
    let width = slot.width - 2.0 * draw.px(BOX_PAD);
    let code = spaced(code);
    let (address_label, code_label) = labels();
    let at = |y: f32| slot.y + draw.px(y);
    for (label, y) in [(address_label, 23.0), (code_label, 74.0)] {
        let mut label = Text::new(draw, label, FontRole::Ui, 14.0, text_color::MUTED);
        label.max_width = Some(width);
        out.items.push(draw.text(x, at(y), label));
    }
    for (words, size, weight, y) in [(url, 17.0, 700, 45.0), (code.as_str(), 26.0, 700, 101.0)] {
        let mut words = mono(draw, words, size, weight);
        words.max_width = Some(width);
        out.items.push(draw.text(x, at(y), words));
    }
    let half = slot.height / 2.0;
    let place = |y: f32| RectF::new(slot.x, slot.y + y, slot.width, half);
    let nodes = [
        label_node(widget_id::SHARE_ADDRESS, address_label, url, place(0.0)),
        label_node(widget_id::SHARE_CODE, code_label, &code, place(half)),
    ];
    if let Some(dialog) = out.node.as_mut() {
        dialog.children.extend(nodes);
    }
}

/// The small QR code, a button, with its text beside it.
fn small_code(ctx: &SheetCtx<'_>, out: &mut SheetOut, z: i32, link: &str) {
    let Some(slot) = out.slot(QR_SLOT) else {
        return;
    };
    let draw = &ctx.draw();
    let side = module_side(link, slot.height).map_or(slot.height, |(_, side)| side);
    let square = RectF::new(slot.x, slot.y + (slot.height - side) / 2.0, side, side);
    let words = da_i18n::text("share-link-scan");
    let id = widget_id::SHARE_QR;
    let start = out.items.len();
    qr(&mut out.items, draw, square, link);
    let (radius, px) = (draw.px(QR_RADIUS), draw.px(1.0));
    if ctx.focus == Some(id) {
        crate::focus_look::mark(&mut out.items, start, square, radius, ctx.focus_look, px);
    } else if ctx.hover == Some(id) {
        let look = crate::focus_look::hover(square, radius, px);
        out.items.extend(look);
    }
    out.hits.push(hit(id, square, z, None));
    out.focus_order.push(id);
    let x = square.x + square.width + draw.px(QR_GAP);
    let text = |words| Text::new(draw, words, FontRole::Ui, SCAN_SIZE, text_color::MUTED);
    let lines = sheet::wrap_words(
        ctx.painter,
        words,
        text(words).style,
        slot.x + slot.width - x,
    );
    let mut y = slot.center().y - draw.px(SCAN_LINE * (count_f32(lines.len()) - 1.0) / 2.0);
    for line in &lines {
        out.items.push(draw.text(x, y, text(line)));
        y += draw.px(SCAN_LINE);
    }
    if let Some(dialog) = out.node.as_mut() {
        let mut node = A11yNode::new(id, A11yRole::Button)
            .with_name(words)
            .with_bounds(square.round_out());
        node.focusable = true;
        dialog.children.push(node);
    }
}

/// The QR code of Share files as large as the window lets it, with the code under it, or at its
/// side in a low window.
pub(super) fn large_code(ctx: &SheetCtx<'_>, dialogs: &Dialogs, spec: &mut Sheet<'_>) -> SheetOut {
    // In the middle of the window also on a phone.
    let ctx = &SheetCtx {
        placement: DialogPlacement::Popup,
        continue_prompt: ctx.continue_prompt.clone(),
        back_prompt: ctx.back_prompt.clone(),
        second_prompt: ctx.second_prompt.clone(),
        ..*ctx
    };
    spec.close = Some(close(text::close()));
    let name = da_i18n::text("share-code-title");
    let ShareState::Running { url, code } = dialogs.share() else {
        let note = sheet::text(da_i18n::text("share-files-starting"));
        return sheet::build(ctx, spec, &[title(name), note]);
    };
    let blocks = |side: f32, columns: bool| {
        let square = Block::Slot {
            key: QR_SLOT,
            height: side,
        };
        let note = sheet::text(da_i18n::text("share-code-note"));
        let digits = Block::Slot {
            key: CODE_SLOT,
            height: CODE_HEIGHT,
        };
        if columns {
            vec![
                title(name),
                Block::Columns(vec![square], vec![note, digits]),
            ]
        } else {
            vec![title(name), square, note, digits]
        }
    };
    let mut columns = false;
    let mut side = largest(ctx, spec, |side| blocks(side, false));
    if side < QR_LEAST {
        columns = true;
        spec.padding = 20.0;
        spec.gap = 12.0;
        side = largest(ctx, spec, |side| blocks(side, true));
        spec.width = 2.0 * (side + spec.padding) + sheet::COLUMN_GAP;
    } else {
        spec.width = side + 2.0 * spec.padding;
    }
    let mut out = sheet::build(ctx, spec, &blocks(side, columns));
    let draw = &ctx.draw();
    if let Some(slot) = out.slot(QR_SLOT) {
        qr(&mut out.items, draw, slot, &link_with_code(url, code));
    }
    if let Some(slot) = out.slot(CODE_SLOT) {
        let (_, label) = labels();
        let code = spaced(code);
        let words = Text::new(draw, label, FontRole::Ui, 14.0, text_color::MUTED);
        out.items.push(draw.text(slot.x, slot.center().y, words));
        let digits = mono(draw, &code, 28.0, 700);
        let x = slot.x + slot.width - draw.text_width(&digits);
        out.items.push(draw.text(x, slot.center().y, digits));
        if let Some(dialog) = out.node.as_mut() {
            let node = label_node(widget_id::SHARE_CODE, label, &code, slot);
            dialog.children.push(node);
        }
    }
    out
}

/// The side of the largest square with which the sheet fits.
fn largest<'a>(
    ctx: &SheetCtx<'_>,
    spec: &mut Sheet<'_>,
    blocks: impl Fn(f32) -> Vec<Block<'a>>,
) -> f32 {
    let mut side = QR_MOST;
    loop {
        spec.width = side + 2.0 * spec.padding;
        let wide = sheet::panel_width(ctx, spec) >= spec.width;
        if side <= QR_SMALL || wide && sheet::fits(ctx, spec, &blocks(side)) {
            return side;
        }
        side -= 4.0;
    }
}

/// The labels of the address and of the code.
fn labels() -> (&'static str, &'static str) {
    (
        da_i18n::text("share-files-address"),
        da_i18n::text("share-files-code"),
    )
}

/// The code in two groups of digits, which are easier to read.
fn spaced(code: &str) -> String {
    match code.split_at_checked(code.len() / 2) {
        Some((first, last)) => format!("{first} {last}"),
        None => code.to_owned(),
    }
}

fn label_node(id: crate::WidgetId, label: &str, value: &str, place: RectF) -> A11yNode {
    A11yNode::new(id, A11yRole::Label)
        .with_name(format!("{label}: {value}"))
        .with_bounds(place.round_out())
}

/// Share files of the TV: the address and the code, with the QR code that has both, while the server
/// runs (else a note that it starts, or why it cannot), and the checklist of the game files.
/// Restart starts the game again with the files there now.
pub(super) fn on_tv(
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
            qr(&mut out.items, &draw, square, &link_with_code(url, code));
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
pub fn link_with_code(url: &str, code: &str) -> String {
    format!("{url}/?code={code}")
}

/// The side of a module of the QR code of `link`, in whole px so that it is sharp, and the side of
/// its white square, which is `room` at most.
fn module_side(link: &str, room: f32) -> Option<(f32, f32)> {
    let modules = crate::qr::modules(link)?.size + 2 * QR_QUIET;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a QR code has at most 177 modules"
    )]
    let modules = modules as f32;
    let module = (room / modules).floor().max(1.0);
    Some((module, module * modules))
}

/// The QR code of `link`, centered in `slot` on a white square with its quiet zone.
fn qr(items: &mut Vec<DrawItem>, draw: &Ctx<'_>, slot: RectF, link: &str) {
    let Some(code) = crate::qr::modules(link) else {
        return;
    };
    let quiet = QR_QUIET;
    let Some((module, full)) = module_side(link, slot.height.min(slot.width)) else {
        return;
    };
    let x0 = (slot.x + (slot.width - full) / 2.0).round();
    let y0 = (slot.y + (slot.height - full) / 2.0).round();
    items.extend(crate::hud::draw::boxed(
        RectF::new(x0, y0, full, full),
        draw.px(QR_RADIUS),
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
