//! The choice of the app icon: the pictures of the icons in one group for each kind of game,
//! with a gold ring around the icon in use.

use super::{DialogExtras, title_block, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::dialogs::text;
use crate::focus_look::LIFT_SCALE;
use crate::hud::draw::{Text, hit, round_rect};
use crate::screens::sheet::{
    self, Block, Button, Close, PadKey, Sheet, SheetCtx, SheetOut, count_f32,
};
use crate::theme::{FontRole, gold, text as text_color};
use crate::{DrawItem, Image, IntRect, Paint, RectF, Stroke, TextureId, WidgetId};
use da_app_icon::{AppIcon, IconGroup};

const GRID_SLOT: u32 = 9;
/// The texture of the icon `n` is `TEXTURE_BASE + n`; its version is its sides in device px.
const TEXTURE_BASE: u32 = 0x4943_0000;
/// The radius of the corners of an icon, for a side of 1.
const CORNER: f32 = 0.224;
/// The ring of the icon in use: its width and its distance from the icon, in CSS px.
const RING: f32 = 3.0;
const RING_GAP: f32 = 3.0;

/// The icons that the player can choose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconChoice {
    pub icons: Vec<AppIcon>,
    pub chosen: AppIcon,
    /// The pictures of the first icons only: a few more in each frame, because a slow device
    /// needs some ms to decode each one.
    pub shown: usize,
}

/// The picture of an icon that a sheet shows, with its side in device px. With the focus look
/// of tvOS, its texture also has the icon at the side of its complete lift, on the right: each
/// one shows with no change of its size, so it stays sharp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconPicture {
    pub icon: AppIcon,
    pub side: u32,
    pub lifted: Option<u32>,
}

impl IconPicture {
    #[must_use]
    pub fn texture(self) -> TextureId {
        TextureId::Picture {
            id: TEXTURE_BASE + u32::try_from(self.icon.index()).unwrap_or(0),
            version: u64::from(self.lifted.unwrap_or(0)) << 32 | u64::from(self.side),
        }
    }

    fn source(self, focused: bool) -> IntRect {
        match self.lifted {
            Some(lifted) if focused => IntRect::new(self.side.cast_signed(), 0, lifted, lifted),
            _ => IntRect::new(0, 0, self.side, self.side),
        }
    }
}

/// How the window puts the icons, in CSS px.
#[derive(Clone, Copy)]
struct Form {
    columns: usize,
    side: f32,
    gap: f32,
    /// The names of the groups. Without them and the Close button, the window is low.
    legends: bool,
}

const LEGEND: f32 = 25.0;
const GROUP_GAP: f32 = 16.0;

/// The largest first; the last one always shows.
const FORMS: [Form; 7] = [
    Form::new(8, 76.0, 16.0, true),
    Form::new(8, 60.0, 14.0, true),
    Form::new(4, 68.0, 16.0, true),
    Form::new(4, 56.0, 14.0, true),
    Form::new(8, 60.0, 14.0, false),
    Form::new(8, 48.0, 12.0, false),
    Form::new(6, 36.0, 10.0, false),
];

impl Form {
    const fn new(columns: usize, side: f32, gap: f32, legends: bool) -> Self {
        Self {
            columns,
            side,
            gap,
            legends,
        }
    }

    fn width(self) -> f32 {
        let columns = count_f32(self.columns);
        columns * self.side + (columns - 1.0) * self.gap
    }

    fn legend(self) -> f32 {
        if self.legends { LEGEND } else { 0.0 }
    }

    fn group_height(self, count: usize) -> f32 {
        let rows = count_f32(count.div_ceil(self.columns));
        self.legend() + rows * self.side + (rows - 1.0) * self.gap
    }

    fn height(self, choice: &IconChoice) -> f32 {
        let groups = groups(choice);
        let heights: f32 = groups
            .iter()
            .map(|(_, icons)| self.group_height(icons.len()))
            .sum();
        heights + GROUP_GAP * (count_f32(groups.len()) - 1.0).max(0.0)
    }
}

fn groups(choice: &IconChoice) -> Vec<(IconGroup, Vec<AppIcon>)> {
    let of = |group| {
        let icons = choice.icons.iter().copied();
        icons.filter(|icon| icon.group() == group).collect()
    };
    IconGroup::ALL
        .into_iter()
        .map(|group| (group, of(group)))
        .filter(|(_, icons): &(_, Vec<_>)| !icons.is_empty())
        .collect()
}

fn group_name(group: IconGroup) -> &'static str {
    match group {
        IconGroup::BothGames => da_i18n::text("app-icon-both"),
        IconGroup::Indy => text::game_indy(),
        IconGroup::Yoda => text::game_yoda(),
    }
}

#[must_use]
pub fn icon_id(icon: AppIcon) -> WidgetId {
    WidgetId(widget_id::APP_ICON_FIRST.0 + icon.index() as u64)
}

#[must_use]
pub fn icon_of(id: WidgetId) -> Option<AppIcon> {
    let index = id.0.checked_sub(widget_id::APP_ICON_FIRST.0)?;
    AppIcon::from_index(usize::try_from(index).ok()?)
}

pub(super) fn dialog(ctx: &SheetCtx<'_>, extras: &DialogExtras, spec: &mut Sheet<'_>) -> SheetOut {
    let choice = &extras.icon_choice;
    let padding = spec.padding;
    for (index, form) in FORMS.into_iter().enumerate() {
        let last = index + 1 == FORMS.len();
        spec.padding = if form.legends { padding } else { 18.0 };
        spec.gap = if form.legends { 18.0 } else { 10.0 };
        spec.width = form.width() + 2.0 * spec.padding;
        let button = form.legends && !extras.close_button;
        spec.close = (!button).then(|| Close {
            id: widget_id::CLOSE,
            label: text::close(),
        });
        let mut blocks = vec![
            title_block(da_i18n::text("app-icon-title")),
            Block::Slot {
                key: GRID_SLOT,
                height: form.height(choice),
            },
        ];
        if button {
            blocks.push(Block::Buttons(vec![
                Button::secondary(widget_id::CLOSE, text::close()).pad(PadKey::Back),
            ]));
        }
        let wide = sheet::panel_width(ctx, spec) - 2.0 * spec.padding + 0.5 >= form.width();
        if last || (wide && sheet::fits(ctx, spec, &blocks)) {
            let mut out = sheet::build(ctx, spec, &blocks);
            grid(ctx, &mut out, choice, form, spec.z + 1);
            return out;
        }
    }
    unreachable!("the last form always shows")
}

fn grid(ctx: &SheetCtx<'_>, out: &mut SheetOut, choice: &IconChoice, form: Form, z: i32) {
    let Some(slot) = out.slot(GRID_SLOT) else {
        return;
    };
    let draw = &ctx.draw();
    // The columns fill the width of the window.
    let step_x = (slot.width - draw.px(form.side)) / (count_f32(form.columns) - 1.0);
    let mut top = slot.y;
    let mut nodes = Vec::new();
    let mut ids = Vec::new();
    for (group, icons) in groups(choice) {
        let name = group_name(group);
        if form.legends {
            let legend = Text::new(draw, name, FontRole::Label, 13.0, text_color::MUTED);
            let line = draw.text(slot.x, top + draw.px(9.0), legend);
            out.items.push(line);
        }
        let mut radios = Vec::new();
        for (at, &icon) in icons.iter().enumerate() {
            let x = slot.x + count_f32(at % form.columns) * step_x;
            let row = count_f32(at / form.columns) * (form.side + form.gap);
            let y = top + draw.px(form.legend() + row);
            let rect = RectF::new(x.round(), y.round(), draw.px(form.side), draw.px(form.side));
            let words = [("group", name.into()), ("number", (at + 1).into())];
            let mut node = A11yNode::new(icon_id(icon), A11yRole::Radio)
                .with_name(da_i18n::text_with("app-icon-name", &words))
                .with_bounds(rect.round_out());
            node.focusable = true;
            node.toggled = Some(icon == choice.chosen);
            radios.push(node);
            ids.push(icon_id(icon));
            let shown = choice.icons.iter().take(choice.shown).any(|&i| i == icon);
            icon_control(ctx, out, icon, rect, (icon == choice.chosen, shown), z);
        }
        let height = draw.px(form.group_height(icons.len()));
        let bounds = RectF::new(slot.x, top, slot.width, height).round_out();
        let mut node = A11yNode::new(
            WidgetId(widget_id::APP_ICON_GROUP_FIRST.0 + nodes.len() as u64),
            A11yRole::RadioGroup,
        )
        .with_name(name)
        .with_bounds(bounds);
        node.children = radios;
        nodes.push(node);
        top += height + draw.px(GROUP_GAP);
    }
    out.focus_order.splice(0..0, ids);
    out.primary = Some(icon_id(choice.chosen));
    if let Some(dialog) = out.node.as_mut() {
        let at = dialog.children.len().min(1);
        dialog.children.splice(at..at, nodes);
    }
}

/// `state`: the icon is in use, and its picture shows.
fn icon_control(
    ctx: &SheetCtx<'_>,
    out: &mut SheetOut,
    icon: AppIcon,
    rect: RectF,
    state: (bool, bool),
    z: i32,
) {
    let draw = &ctx.draw();
    let (chosen, shown) = state;
    let id = icon_id(icon);
    let start = out.items.len();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a place in the window"
    )]
    let (x, y, side, lifted) = (
        rect.x as i32,
        rect.y as i32,
        rect.width.round() as u32,
        (rect.width * LIFT_SCALE).ceil() as u32,
    );
    let radius = rect.width * CORNER;
    if shown {
        let picture = IconPicture {
            icon,
            side,
            lifted: ctx.focus_look.map(|_| lifted),
        };
        out.icons.push(picture);
        out.items.push(DrawItem::Image(Image {
            texture: picture.texture(),
            source: picture.source(ctx.focus == Some(id)),
            dest: IntRect::new(x, y, side, side),
            rotation_deg: 0.0,
            opacity: u8::MAX,
        }));
    }
    if chosen {
        let by = draw.px(RING_GAP + RING / 2.0);
        out.items.push(DrawItem::Stroke {
            shape: round_rect(outset(rect, by), radius + by),
            stroke: Stroke::new(draw.px(RING), Paint::Solid(gold::GOLD)),
        });
    }
    let px = draw.px(1.0);
    if ctx.focus == Some(id) {
        crate::focus_look::mark(&mut out.items, start, rect, radius, ctx.focus_look, px);
    } else if ctx.hover == Some(id) {
        out.items.extend(crate::focus_look::hover(rect, radius, px));
    }
    out.hits.push(hit(id, rect, z, None));
    out.icon_places.push((id, rect));
}

fn outset(rect: RectF, by: f32) -> RectF {
    RectF::new(
        rect.x - by,
        rect.y - by,
        rect.width + 2.0 * by,
        rect.height + 2.0 * by,
    )
}
