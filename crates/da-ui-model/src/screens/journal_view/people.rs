//! The People section of the journal (`renderPeopleBook`, `renderPeoplePage` and the
//! People helpers of `journal.js`): the entries of the people, on pages, newest first, with
//! the mini map of each entry and the face of the person on its corner, "Talk N", and the
//! Newer and Older buttons. The mini map and the face helpers are also for the Hints
//! section.

use std::collections::BTreeMap;

use da_frontend::{MapOverview, Terrain};

use super::chart::{Chart, cell_rect, draw_chart};
use crate::a11y::{A11yNode, A11yRole};
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, focus_ring, hit};
use crate::hud::tile_source;
use crate::journal::{
    ENTRY_GAP, EntryItem, Form, PeopleMetrics, PeopleSizes, PersonEntry, entry_items,
    head_subtitle, page_of_entry, page_people, people_entries, text_runs, wrap_text,
};
use crate::map::{CellView, SIDE, cell_view};
use crate::mention::Mention;
use crate::theme::{FontRole, faded, gold, ink, paper, rgba};
use crate::{
    DrawItem, FontFamily, Image, IntRect, Layer, LinePattern, Paint, PointF, Radii, RectF, Rgba,
    Shape, Stroke, TextLine, TextSpan, TextStyle, TextureId, WidgetId,
};

use super::book::Frame;
use super::holo::Kind;
use super::look::Look;
use super::{JournalView, SectionOut, ids, in_open_wrappers};

/// What [`build`] needs.
pub struct PeopleView<'a> {
    pub journal: &'a JournalView<'a>,
    pub ctx: &'a Ctx<'a>,
    pub frame: &'a Frame,
    /// The first page that shows.
    pub page: usize,
    /// "Read in People": show the first page with talks in this zone.
    pub pending_zone: Option<u16>,
    pub focus: Option<WidgetId>,
    pub terrains: &'a BTreeMap<u16, Option<Terrain>>,
}

/// The result of [`build`].
pub struct PeopleOut {
    pub out: SectionOut,
    /// The first page that shows, after the limits.
    pub page: usize,
    pub page_count: usize,
}

/// The data of the mini maps of one frame: the map without the hero pin and the view of
/// each cell. Make it once with [`MiniMaps::new`].
pub struct MiniMaps {
    map: Option<MapOverview>,
    views: Vec<CellView>,
    has_map: bool,
    look: Look,
}

impl MiniMaps {
    /// The mini map data of `map` (`Play::world_map`); the mini maps show only with
    /// `has_map`.
    #[must_use]
    pub fn new(
        map: Option<&MapOverview>,
        has_map: bool,
        terrains: &BTreeMap<u16, Option<Terrain>>,
        look: &Look,
    ) -> Self {
        let map = map.filter(|_| has_map).map(|map| {
            let mut map = map.clone();
            map.hero.x = SIDE;
            map.hero.y = SIDE;
            map
        });
        let views = map.as_ref().map_or_else(Vec::new, |map| {
            map.cells
                .iter()
                .map(|cell| {
                    let terrain = cell
                        .zone
                        .and_then(|zone| terrains.get(&zone).copied().flatten());
                    cell_view(cell, terrain)
                })
                .collect()
        });
        Self {
            map,
            views,
            has_map,
            look: *look,
        }
    }
}

/// The mini map of an entry in `rect` (device px, the square box): the map with the cell
/// of the talk in a gold frame and the face on its corner; "No map yet" before the map is
/// found (`miniMap`). `who` is the name of the person. Gives the accessible name.
#[expect(
    clippy::too_many_lines,
    reason = "the map and the no-map box share the badge"
)]
pub(super) fn mini_map(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    data: &MiniMaps,
    cell: Option<usize>,
    face_tile: Option<u16>,
    rect: RectF,
    who: &str,
) -> String {
    let look = &data.look;
    let k = ctx.s;
    let size = rect.width / k;
    let line_color = look.line;
    if look.hologram {
        super::holo_chart::field(items, rect, look.unit * k);
    }
    let shown = data
        .map
        .as_ref()
        .zip(cell)
        .filter(|(map, cell)| data.has_map && *cell < map.cells.len());
    let name = if let Some((map, cell)) = shown {
        if !look.hologram {
            items.extend(boxed(
                rect,
                4.0 * k,
                Paint::Solid(Rgba::rgb(0xE6, 0xD3, 0xA8)),
                Some((1.5 * k, rgba(74, 53, 32, 0.7))),
            ));
        }
        let cell_css = ((size - 4.0) / 10.0).floor().max(2.0);
        let grid_side = cell_css * 10.0 * k;
        let origin = PointF::new(
            (rect.x + (rect.width - grid_side) / 2.0).round(),
            (rect.y + (rect.height - grid_side) / 2.0).round(),
        );
        draw_chart(
            items,
            &Chart {
                map,
                views: &data.views,
                origin,
                cell: cell_css * k,
                focus: None,
                // No marks in the mini map of a person (W27).
                marks: false,
            },
            ctx,
        );
        let here = cell_rect(origin, cell_css * k, cell);
        let here = RectF::new(
            here.x - 2.0 * k,
            here.y - 2.0 * k,
            here.width + 4.0 * k,
            here.height + 4.0 * k,
        );
        if look.hologram {
            super::holo_chart::selection(items, inset(here, 2.0 * k), 2.0 * look.unit * k);
        } else {
            here_ring(items, here, k);
        }
        da_i18n::text_with("journal-talk-map", &[("who", who.into())])
    } else {
        let shape = Shape::RoundRect {
            rect,
            radii: Radii::all(4.0 * k),
        };
        items.push(DrawItem::Fill {
            shape: shape.clone(),
            paint: Paint::Lines(LinePattern {
                angle_deg: 135.0,
                period_px: 8.0 * k,
                line_px: 4.0 * k,
                color: faded(line_color, 0.08),
                background: None,
            }),
        });
        let mut dashed = Stroke::new(1.5 * k, Paint::Solid(faded(line_color, 0.6)));
        dashed.dash = Some(crate::Dash {
            on: 4.5 * k,
            off: 3.0 * k,
            offset: 0.0,
        });
        items.push(DrawItem::Stroke {
            shape: Shape::RoundRect {
                rect: inset(rect, 0.75 * k),
                radii: Radii::all(3.25 * k),
            },
            stroke: dashed,
        });
        let font = if size < 70.0 { 8.5 } else { 10.0 };
        let style = TextStyle {
            family: FontFamily::JosefinSans,
            weight: 700,
            size_px: font * k,
            letter_spacing_em: 0.06,
        };
        let words = da_i18n::text("journal-talk-no-map-stamp");
        let inner = RectF::new(
            rect.x + 4.0 * k,
            rect.y,
            rect.width - 4.0 * k - size * 0.12 * k,
            rect.height - size * 0.15 * k,
        );
        let lines = wrap_text(words, inner.width, &style, &style, ctx.painter);
        let line_h = font * 1.15 * k;
        #[expect(clippy::cast_precision_loss, reason = "a few lines")]
        let total = lines.len() as f32 * line_h;
        let mut y = inner.y + (inner.height - total) / 2.0;
        for line in lines {
            let part = &words[line];
            let width = ctx.width(part, &style);
            items.push(DrawItem::Text(TextLine {
                origin: PointF::new(
                    inner.x + (inner.width - width) / 2.0,
                    y + (line_h - style.size_px * LINE_HEIGHT_EM) / 2.0,
                ),
                spans: vec![TextSpan {
                    text: part.to_owned(),
                    style,
                    color: faded(line_color, 0.75),
                    band: None,
                }],
                max_width: None,
            }));
            y += line_h;
        }
        da_i18n::text_with("journal-talk-no-map", &[("who", who.into())])
    };
    if look.hologram {
        super::holo_chart::badge(items, rect, look.unit * k, |items, inner| {
            face(items, ctx, face_tile, inner, false, look);
        });
        return name;
    }
    let badge = (size * 0.5).round() * k;
    let badge_rect = RectF::new(
        rect.x + rect.width + 0.22 * badge - badge,
        rect.y + rect.height + 0.22 * badge - badge,
        badge,
        badge,
    );
    items.push(DrawItem::Shadow(crate::Shadow {
        cache: crate::CacheKey(0x4A52_0000_1001),
        shape: Shape::RoundRect {
            rect: badge_rect,
            radii: Radii::all(6.0 * k),
        },
        offset: PointF::new(0.0, 2.0 * k),
        blur_px: 4.0 * k,
        spread_px: 0.0,
        color: rgba(42, 29, 16, 0.35),
        inset: false,
    }));
    items.extend(boxed(
        badge_rect,
        6.0 * k,
        Paint::Solid(paper::JOURNAL),
        Some((1.5 * k, ink::INK)),
    ));
    face(
        items,
        ctx,
        face_tile,
        inset(badge_rect, 3.0 * k),
        false,
        look,
    );
    name
}

/// The gold frame `here` of the place of the talk in the mini map.
fn here_ring(items: &mut Vec<DrawItem>, here: RectF, k: f32) {
    items.push(DrawItem::Shadow(crate::Shadow {
        cache: crate::CacheKey(0x4A52_0000_1000),
        shape: Shape::RoundRect {
            rect: here,
            radii: Radii::all(2.0 * k),
        },
        offset: PointF::new(0.0, 0.0),
        blur_px: 6.0 * k,
        spread_px: 2.0 * k,
        color: rgba(217, 164, 65, 0.7),
        inset: false,
    }));
    items.push(DrawItem::Stroke {
        shape: Shape::RoundRect {
            rect: inset(here, -0.5 * k),
            radii: Radii::all(2.5 * k),
        },
        stroke: Stroke::new(k, Paint::Solid(ink::INK)),
    });
    items.push(DrawItem::Stroke {
        shape: Shape::RoundRect {
            rect: inset(here, k),
            radii: Radii::all(k),
        },
        stroke: Stroke::new(2.0 * k, Paint::Solid(gold::GOLD)),
    });
}

/// The face of a person in `rect` (device px): the item tile at a whole scale when it can
/// be, or "?" (`face`). `framed`: with the ink border and the paper of the place lists and
/// the bubbles.
pub(super) fn face(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    tile: Option<u16>,
    rect: RectF,
    framed: bool,
    look: &Look,
) {
    let k = ctx.s;
    let rect = if framed {
        items.extend(boxed(
            rect,
            5.0 * k,
            Paint::Solid(paper::JOURNAL),
            Some((1.5 * k, ink::INK)),
        ));
        inset(rect, 3.5 * k)
    } else {
        rect
    };
    if let Some(tile) = tile {
        items.push(tile_picture(ctx, tile, rect.center(), rect.width / k));
    } else {
        let style = TextStyle {
            family: FontFamily::Alegreya,
            weight: 700,
            size_px: rect.width * 0.6,
            letter_spacing_em: 0.0,
        };
        let width = ctx.width("?", &style);
        let center = rect.center();
        items.push(DrawItem::Text(TextLine {
            origin: PointF::new(
                center.x - width / 2.0,
                center.y - style.size_px * LINE_HEIGHT_EM / 2.0,
            ),
            spans: vec![TextSpan {
                text: "?".to_owned(),
                style,
                color: faded(look.line, 0.7),
                band: None,
            }],
            max_width: None,
        }));
    }
}

/// The styles of a journal text whose words in capitals are bold on the gold band.
#[derive(Clone, Copy, Debug)]
pub(super) struct RichLines {
    pub line: TextStyle,
    pub caps: TextStyle,
    pub line_height: f32,
    pub look: Look,
}

impl RichLines {
    pub(super) fn of(metrics: &PeopleMetrics, look: &Look) -> Self {
        Self {
            line: metrics.line,
            caps: metrics.line_caps,
            line_height: metrics.line_height,
            look: *look,
        }
    }

    /// The count of lines of `text` in `width`.
    pub(super) fn count(&self, text: &str, width: f32, measure: &dyn crate::TextMeasure) -> usize {
        wrap_text(text, width, &self.line, &self.caps, measure).len()
    }
}

/// One paragraph of a journal text from `top` (device px): the lines of `text` in
/// `width`, with the words in capitals in bold on the gold band (`richText`). Gives the
/// height of the lines.
pub(super) fn rich_text(
    items: &mut Vec<DrawItem>,
    text: &str,
    left: f32,
    top: f32,
    width: f32,
    metrics: &RichLines,
    measure: &dyn crate::TextMeasure,
) -> f32 {
    rich_rows(
        items,
        text,
        (left, top),
        width,
        metrics,
        measure,
        0..usize::MAX,
    )
    .0
}

/// [`rich_text`] for the lines `rows` of the paragraph only. Gives the height of the lines
/// and the bytes of `text` that they show.
fn rich_rows(
    items: &mut Vec<DrawItem>,
    text: &str,
    (left, top): (f32, f32),
    width: f32,
    metrics: &RichLines,
    measure: &dyn crate::TextMeasure,
    rows: std::ops::Range<usize>,
) -> (f32, std::ops::Range<usize>) {
    let runs = text_runs(text);
    let all = wrap_text(text, width, &metrics.line, &metrics.caps, measure);
    let lines = &all[rows.start.min(all.len())..rows.end.min(all.len())];
    let shown = match (lines.first(), lines.last()) {
        (Some(first), Some(last)) => first.start..last.end,
        _ => 0..0,
    };
    let mut y = top;
    let offset = (metrics.line_height - metrics.line.size_px * LINE_HEIGHT_EM) / 2.0;
    let look = &metrics.look;
    for line in lines {
        let text_y = y + offset;
        let mut x = left;
        let mut spans: Vec<TextSpan> = Vec::new();
        let flush = |items: &mut Vec<DrawItem>, spans: &mut Vec<TextSpan>, x: &mut f32| {
            if spans.is_empty() {
                return;
            }
            let width: f32 = spans
                .iter()
                .map(|span| measure.width(&span.text, &span.style))
                .sum();
            items.push(DrawItem::Text(TextLine {
                origin: PointF::new(*x, text_y),
                spans: std::mem::take(spans),
                max_width: None,
            }));
            *x += width;
        };
        for run in &runs {
            let start = run.bytes.start.max(line.start);
            let end = run.bytes.end.min(line.end);
            if start >= end {
                continue;
            }
            if let Some(mention) = &run.mention {
                flush(items, &mut spans, &mut x);
                let ink = look.mention;
                let width = mention.draw(items, x, text_y, (&metrics.line, ink), measure);
                if look.hologram {
                    // The line under the name also goes under the picture.
                    let em = metrics.line.size_px;
                    let picture =
                        width - measure.width(&mention.name, &Mention::name_style(&metrics.line));
                    items.push(DrawItem::Fill {
                        shape: Shape::Rect(RectF::new(
                            x,
                            text_y + ink.band.top_em * em,
                            picture,
                            (ink.band.bottom_em - ink.band.top_em) * em,
                        )),
                        paint: Paint::Solid(ink.band.color),
                    });
                }
                x += width;
                continue;
            }
            spans.push(TextSpan {
                text: text[start..end].to_owned(),
                style: if run.caps { metrics.caps } else { metrics.line },
                color: if run.caps {
                    look.mention.letters
                } else {
                    look.body
                },
                band: run.caps.then_some(look.band),
            });
        }
        flush(items, &mut spans, &mut x);
        y += metrics.line_height;
    }
    #[expect(clippy::cast_precision_loss, reason = "a text has few lines")]
    let height = lines.len() as f32 * metrics.line_height;
    (height, shown)
}

fn inset(rect: RectF, by: f32) -> RectF {
    RectF::new(
        rect.x + by,
        rect.y + by,
        (rect.width - 2.0 * by).max(0.0),
        (rect.height - 2.0 * by).max(0.0),
    )
}

/// The People metrics of `sizes` for a content `width` journal px wide, in device px for
/// `k` device px for each journal px.
#[must_use]
pub fn device_metrics(sizes: &PeopleSizes, width: f32, k: f32) -> PeopleMetrics {
    let metrics = PeopleMetrics::new(sizes, width);
    let style = |style: TextStyle| TextStyle {
        size_px: style.size_px * k,
        ..style
    };
    PeopleMetrics {
        body_width: metrics.body_width * k,
        name: style(metrics.name),
        name_line_height: metrics.name_line_height * k,
        subtitle: style(metrics.subtitle),
        subtitle_line_height: metrics.subtitle_line_height * k,
        head_gap: metrics.head_gap * k,
        head_padding_bottom: metrics.head_padding_bottom * k,
        talk: style(metrics.talk),
        talk_line_height: metrics.talk_line_height * k,
        talk_padding_top: metrics.talk_padding_top * k,
        line: style(metrics.line),
        line_caps: style(metrics.line_caps),
        line_height: metrics.line_height * k,
        line_padding_bottom: metrics.line_padding_bottom * k,
        mini_map_height: metrics.mini_map_height * k,
    }
}

/// Gives widget ids to the nodes of one page.
struct NodeIds {
    next: u64,
    last: u64,
}

impl NodeIds {
    fn new(slot: usize) -> Self {
        let base = ids::ENTRY_FIRST + 200 * u64::try_from(slot).unwrap_or(0);
        Self {
            next: base,
            last: base + 199,
        }
    }

    fn take(&mut self) -> WidgetId {
        let id = WidgetId(self.next.min(self.last));
        self.next += 1;
        id
    }
}

/// The caption under the pages: "Page 2 of 5", or "Pages 2–3 of 5" for a book.
fn page_caption(page: usize, shown_last: usize, count: usize) -> String {
    if shown_last > page + 1 {
        da_i18n::text_with(
            "journal-pages-of",
            &[
                ("first", (page + 1).into()),
                ("last", shown_last.into()),
                ("count", count.into()),
            ],
        )
    } else {
        da_i18n::text_with(
            "journal-page-of",
            &[("page", (page + 1).into()), ("count", count.into())],
        )
    }
}

/// The People section.
#[must_use]
pub fn build(view: &PeopleView<'_>) -> PeopleOut {
    let journal = view.journal;
    let frame = view.frame;
    let ctx = view.ctx;
    let k = frame.k;
    let look = Look::of(frame);
    let entries = people_entries(journal.lines);
    let mut out = SectionOut::default();
    let page_count_shown = if frame.form == Form::Book { 2 } else { 1 };
    out.pages = vec![Vec::new(); page_count_shown];
    if entries.is_empty() {
        let content = frame.content(false)[0];
        empty(&mut out, ctx, frame.rect(content), &look);
        da_i18n::text("journal-people").clone_into(&mut out.caption);
        return PeopleOut {
            out,
            page: 0,
            page_count: 0,
        };
    }
    let contents = frame.content(true);
    let metrics = device_metrics(&look.sizes, contents[0].width, k);
    let pages = page_people(&entries, &metrics, ctx.painter, contents[0].height * k);
    let last = pages.len().saturating_sub(1);
    let mut page = view.page;
    if let Some(zone) = view.pending_zone
        && let Some(entry) = entries.iter().find(|entry| entry.zone == zone)
        && let Some(found) = page_of_entry(&pages, &entries, entry.key)
    {
        page = found;
    }
    let page = match frame.form {
        Form::Book => (page - page % 2).min(last - last % 2),
        Form::Page => page.min(last),
    };
    let minis = MiniMaps::new(journal.map, journal.has_map, view.terrains, &look);
    for slot in 0..page_count_shown {
        let Some(parts) = pages.get(page + slot) else {
            continue;
        };
        let content = frame.rect(contents[slot]);
        let mut ids = NodeIds::new(slot);
        let mut y = content.y;
        for (at, part) in parts.iter().enumerate() {
            if at > 0 {
                let rule = RectF::new(content.x, y + 14.0 * k, content.width, k);
                out.items.push(DrawItem::Fill {
                    shape: Shape::Rect(rule),
                    paint: Paint::Solid(look.rule),
                });
                y += ENTRY_GAP * k;
            }
            let entry = &entries[part.block];
            let all = entry_items(entry, &metrics, ctx.painter);
            let shown = &all[part.from..part.to.min(all.len())];
            let continues = part.to < all.len();
            let (height, node, tiles) = draw_entry(
                &mut out.items,
                ctx,
                &minis,
                journal,
                &metrics,
                entry,
                shown,
                (part.continued, continues),
                PointF::new(content.x, y),
                &mut ids,
                &look,
            );
            out.tiles.extend(tiles);
            out.pages[slot].push(node);
            y += height;
        }
    }
    footers(&mut out, view, &look, page, pages.len());
    let shown_last = (page + page_count_shown).min(pages.len());
    out.caption = page_caption(page, shown_last, pages.len());
    PeopleOut {
        out,
        page,
        page_count: pages.len(),
    }
}

/// "No talks yet" (`emptyPeople`).
fn empty(out: &mut SectionOut, ctx: &Ctx<'_>, content: RectF, look: &Look) {
    let ctx = &Ctx {
        s: ctx.s * look.unit,
        ..*ctx
    };
    let k = ctx.s;
    let mut title_style = ctx.style(FontRole::UiBold, 15.0);
    title_style.letter_spacing_em = crate::theme::tracking::LABEL;
    let title = Text {
        words: da_i18n::text("journal-people"),
        role: FontRole::UiBold,
        style: title_style,
        color: look.head,
        max_width: None,
    };
    let mut y = content.y;
    out.items.push(ctx.text(content.x, y + 9.0 * k, title));
    y += 18.0 * k + 2.0 * k;
    let sub = Text::new(
        ctx,
        da_i18n::text("journal-no-talks"),
        FontRole::Ui,
        14.0,
        look.note,
    );
    out.items.push(ctx.text(content.x, y + 8.5 * k, sub));
    y += 17.0 * k + 14.0 * k;
    let words = da_i18n::text("journal-no-talks-note");
    let style = ctx.style(FontRole::Paper, 17.1);
    let line_h = 17.1 * 1.45 * k;
    for line in wrap_text(words, content.width, &style, &style, ctx.painter) {
        out.items.push(DrawItem::Text(TextLine {
            origin: PointF::new(
                content.x,
                y + (line_h - style.size_px * LINE_HEIGHT_EM) / 2.0,
            ),
            spans: vec![TextSpan {
                text: words[line].to_owned(),
                style,
                color: look.note,
                band: None,
            }],
            max_width: None,
        }));
        y += line_h;
    }
    out.pages[0] = vec![
        A11yNode::new(WidgetId(ids::ENTRY_FIRST), A11yRole::Heading)
            .with_name(da_i18n::text("journal-people")),
        A11yNode::new(WidgetId(ids::ENTRY_FIRST + 1), A11yRole::Label)
            .with_name(da_i18n::text("journal-no-talks")),
        A11yNode::new(WidgetId(ids::ENTRY_FIRST + 2), A11yRole::Label).with_name(words),
    ];
}

/// One line of text in a line box of `line_height` from `top` (device px).
fn line(
    text: String,
    style: TextStyle,
    color: Rgba,
    left: f32,
    top: f32,
    line_height: f32,
    max: f32,
) -> DrawItem {
    DrawItem::Text(TextLine {
        origin: PointF::new(
            left,
            top + (line_height - style.size_px * LINE_HEIGHT_EM) / 2.0,
        ),
        spans: vec![TextSpan {
            text,
            style,
            color,
            band: None,
        }],
        max_width: Some(max),
    })
}

/// One part of an entry at `at` (device px): the mini map, the head, the items and, when
/// the entry goes on to the next page, the "continues" line. `(after_break, goes_on)`: the
/// part does not start, or does not end, the entry. Gives the height, the accessibility
/// node and the tiles.
#[expect(clippy::too_many_arguments, reason = "the parts of one entry")]
fn draw_entry(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    minis: &MiniMaps,
    journal: &JournalView<'_>,
    metrics: &PeopleMetrics,
    entry: &PersonEntry,
    shown: &[EntryItem<'_>],
    (after_break, goes_on): (bool, bool),
    at: PointF,
    ids: &mut NodeIds,
    look: &Look,
) -> (f32, A11yNode, Vec<u16>) {
    let k = ctx.s;
    let (form_mini, gap) = (look.sizes.mini_map, look.sizes.map_gap);
    let mini = RectF::new(at.x, at.y + 4.0 * k, form_mini * k, form_mini * k);
    let tile = (journal.face)(entry.key);
    let name = entry.label.name.to_uppercase();
    let map_name = mini_map(
        items,
        ctx,
        minis,
        entry.map_cell,
        tile,
        mini,
        &entry.label.name,
    );
    let left = at.x + (form_mini + gap) * k;
    let width = metrics.body_width;
    let mut y = at.y;
    items.push(line(
        name.clone(),
        metrics.name,
        look.head,
        left,
        y,
        metrics.name_line_height,
        width,
    ));
    y += metrics.name_line_height;
    let subtitle = head_subtitle(after_break);
    if let Some(subtitle) = subtitle {
        y += metrics.head_gap;
        items.push(line(
            subtitle.to_owned(),
            metrics.subtitle,
            look.note,
            left,
            y,
            metrics.subtitle_line_height,
            width,
        ));
        y += metrics.subtitle_line_height;
    }
    y += metrics.head_padding_bottom;
    let group_name = match subtitle {
        Some(subtitle) => format!("{}, {subtitle}", entry.label.name),
        None => entry.label.name.clone(),
    };
    let mut group = A11yNode::new(ids.take(), A11yRole::Group).with_name(group_name);
    group
        .children
        .push(A11yNode::new(ids.take(), A11yRole::Image).with_name(map_name));
    let mut index = 0;
    while index < shown.len() {
        match shown[index] {
            EntryItem::TalkLabel(label) => {
                index += 1;
                y += metrics.talk_padding_top;
                items.push(line(
                    label.to_uppercase(),
                    metrics.talk,
                    look.label,
                    left,
                    y,
                    metrics.talk_line_height,
                    width,
                ));
                y += metrics.talk_line_height;
                group
                    .children
                    .push(A11yNode::new(ids.take(), A11yRole::Heading).with_name(label));
            }
            EntryItem::Row { .. } => {
                let (count, height, label, ends) = paragraph(
                    items,
                    ctx,
                    (metrics, look),
                    &shown[index..],
                    (left, y),
                    width,
                );
                index += count;
                y += height;
                group
                    .children
                    .push(A11yNode::new(ids.take(), A11yRole::Label).with_name(label));
                if !ends {
                    continue;
                }
                y += metrics.line_padding_bottom;
            }
        }
        y += k;
    }
    if goes_on {
        y += continues_line(items, (metrics, look), left, y, width);
    }
    let height = (y - at.y).max(metrics.mini_map_height);
    group.bounds = Some(RectF::new(at.x, at.y, left - at.x + width, height).round_out());
    (height, group, tile.into_iter().collect())
}

/// "continues…" under a part that goes on to the next page. Gives its height
/// ([`crate::journal::tail_height`]).
fn continues_line(
    items: &mut Vec<DrawItem>,
    (metrics, look): (&PeopleMetrics, &Look),
    left: f32,
    top: f32,
    width: f32,
) -> f32 {
    items.push(line(
        da_i18n::text("journal-continues").to_owned(),
        metrics.subtitle,
        look.note,
        left,
        top + metrics.head_gap,
        metrics.subtitle_line_height,
        width,
    ));
    crate::journal::tail_height(metrics)
}

/// The rows of one paragraph at the start of `rest`, which starts with a row, at `at`
/// (device px). Gives the count of rows, their height, their plain text and if they end
/// the paragraph.
fn paragraph(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    (metrics, look): (&PeopleMetrics, &Look),
    rest: &[EntryItem<'_>],
    at: (f32, f32),
    width: f32,
) -> (usize, f32, String, bool) {
    let Some(&EntryItem::Row { text, row, rows }) = rest.first() else {
        return (1, 0.0, String::new(), true);
    };
    let count = rest
        .iter()
        .zip(row..)
        .take_while(|(item, want)| {
            matches!(item, EntryItem::Row { text: other, row, .. }
                if std::ptr::eq(*other, text) && row == want)
        })
        .count();
    let (height, bytes) = rich_rows(
        items,
        text,
        at,
        width,
        &RichLines::of(metrics, look),
        ctx.painter,
        row..row + count,
    );
    (
        count,
        height,
        crate::mention::plain(&text[bytes]),
        row + count >= rows,
    )
}

/// A page number in the footer (`.jr-foot`).
fn number_text<'a>(ctx: &Ctx<'_>, words: &'a str, look: &Look) -> Text<'a> {
    Text::new(ctx, words, FontRole::Ui, 14.0 * look.unit, look.number)
}

/// The footers of the People pages: Newer, the page numbers and Older.
#[expect(clippy::too_many_lines, reason = "the two forms of the footers")]
fn footers(out: &mut SectionOut, view: &PeopleView<'_>, colors: &Look, page: usize, count: usize) {
    let frame = view.frame;
    let ctx = view.ctx;
    let k = frame.k;
    let prompts = view.journal.prompts;
    let rows = frame.footers();
    let last = count.saturating_sub(1);
    let radius = if colors.hologram {
        crate::hologram::RADIUS * colors.unit
    } else {
        8.0
    };
    let sides = if colors.hologram {
        14.0 * colors.unit
    } else {
        10.0
    };
    let height = frame.footer_height();
    // On a phone the names get a little smaller when they do not fit beside the page number.
    let fit = if matches!(frame.form, Form::Page) {
        let label_w = |id| {
            let mut style = ctx.style(FontRole::Button, 14.0 * colors.unit);
            style.weight = 700;
            let text = Text {
                words: da_i18n::text(id),
                role: FontRole::Button,
                style,
                color: colors.button.label,
                max_width: None,
            };
            ctx.text_width(&text) / k
        };
        let keys_w = |prompt: &Option<_>| {
            prompt.as_ref().map_or(0.0, |prompt| {
                ctx.symbols_width(&Ctx::prompt_symbols(prompt), 4.0) / k + 8.0
            })
        };
        let number = format!("{} / {}", page + 1, count);
        let number = ctx.text_width(&number_text(ctx, &number, colors)) / k + 2.0 * 10.0;
        let room =
            rows[0].width - number - 4.0 * sides - keys_w(&prompts.newer) - keys_w(&prompts.older);
        let labels = label_w("journal-newer") + label_w("journal-older");
        (room / labels).min(1.0)
    } else {
        1.0
    };
    let button = |out: &mut SectionOut,
                  id: WidgetId,
                  label: &str,
                  enabled: bool,
                  newer: bool,
                  x: f32,
                  from_right: bool,
                  mid: f32|
     -> f32 {
        let prompt = if newer {
            &prompts.newer
        } else {
            &prompts.older
        };
        let symbols: Vec<crate::hud::Symbol> =
            prompt.as_ref().map_or_else(Vec::new, Ctx::prompt_symbols);
        let mut style = ctx.style(FontRole::Button, 14.0 * colors.unit * fit);
        style.weight = 700;
        let button = if enabled {
            colors.button
        } else {
            colors.button_off
        };
        let text = Text {
            words: label,
            role: FontRole::Button,
            style,
            color: button.label,
            max_width: None,
        };
        let label_w = ctx.text_width(&text) / k;
        let symbols_w = ctx.symbols_width(&symbols, 4.0) / k;
        let gap = if symbols.is_empty() { 0.0 } else { 8.0 };
        let width = if colors.hologram {
            2.0 * sides + label_w + gap + symbols_w
        } else {
            10.0 + label_w + gap + symbols_w + 8.0
        };
        let left = if from_right { x - width } else { x };
        let rect = RectF::new(left, mid - height / 2.0, width, height);
        let device = frame.rect(rect);
        let focused = view.focus == Some(id);
        let look = view.journal.focus_look.filter(|_| focused);
        let middle = device.y + device.height / 2.0;
        let draw_symbols = |items: &mut Vec<DrawItem>, x: f32| {
            if !enabled {
                items.push(DrawItem::PushLayer(Layer {
                    opacity: 115,
                    filter: None,
                    cache: None,
                    transform: None,
                    fade: None,
                }));
            }
            let end = ctx.symbols(items, &symbols, x, middle, 4.0);
            if !enabled {
                items.push(DrawItem::PopLayer);
            }
            end
        };
        let draw = |items: &mut Vec<DrawItem>, focused: bool| {
            items.extend(boxed(
                device,
                radius * k,
                // A lifted button covers the page under it.
                Paint::Solid(if focused && look.is_some() {
                    colors.page
                } else {
                    button.fill
                }),
                Some((k, if focused { colors.head } else { button.border })),
            ));
            let mut cursor = device.x + sides * k;
            // On a computer the data holocron has the key first in both buttons.
            if newer || frame.hologram == Some(Kind::Wide) {
                cursor = draw_symbols(items, cursor) + gap * k;
                items.push(ctx.text(cursor, middle, text));
            } else {
                items.push(ctx.text(cursor, middle, text));
                cursor += (label_w + gap) * k;
                draw_symbols(items, cursor);
            }
        };
        // The page shows the button with no focus; the focused button is the focus mark
        // over it, so that a move of the focus does not draw the page again.
        draw(&mut out.items, false);
        if focused {
            let mut button = Vec::new();
            draw(&mut button, true);
            if look.is_some() {
                crate::focus_look::mark(&mut button, 0, device, radius * k, look, k);
                // The lift moves with the thumb: the button of the page under it must not
                // show at its edge (the user, 2026-12-22).
                button.insert(
                    0,
                    DrawItem::Fill {
                        shape: crate::hud::draw::round_rect(inset(device, -k), (radius + 1.0) * k),
                        paint: Paint::Solid(colors.page),
                    },
                );
            } else {
                button.push(focus_ring(ctx, device, radius * k));
            }
            out.focus_mark = in_open_wrappers(&out.items, |mark| mark.extend(button));
        }
        if enabled {
            out.hits
                .push(hit(id, device, 2, Some(if newer { 10 } else { 11 })));
        }
        let mut node = A11yNode::new(id, A11yRole::Button).with_name(label);
        node.disabled = !enabled;
        node.focusable = enabled;
        node.clickable = enabled;
        node.bounds = Some(device.round_out());
        let slot = if newer { 0 } else { out.pages.len() - 1 };
        out.pages[slot].push(node);
        width
    };
    match frame.form {
        Form::Book => {
            let (left, right) = (rows[0], rows[1]);
            let mid = left.y + left.height / 2.0;
            let width = button(
                out,
                ids::NEWER,
                da_i18n::text("journal-newer"),
                page > 0,
                true,
                left.x,
                false,
                mid,
            );
            // The data holocron has the name of the section in the middle and no numbers.
            if !colors.hologram {
                let words = (page + 1).to_string();
                let at = frame.pt(left.x + width + 12.0, mid);
                out.items
                    .push(ctx.text(at.x, at.y, number_text(ctx, &words, colors)));
            }
            let right_end = right.x + right.width;
            let width = button(
                out,
                ids::OLDER,
                da_i18n::text("journal-older"),
                page + 1 < last,
                false,
                right_end,
                true,
                mid,
            );
            if page < last && !colors.hologram {
                let words = (page + 2).to_string();
                let text = number_text(ctx, &words, colors);
                let text_w = ctx.text_width(&text);
                let at = frame.pt(right_end - width - 12.0, mid);
                out.items.push(ctx.text(at.x - text_w, at.y, text));
            }
        }
        Form::Page => {
            let row = rows[0];
            let mid = row.y + row.height / 2.0;
            let newer_w = button(
                out,
                ids::NEWER,
                da_i18n::text("journal-newer"),
                page > 0,
                true,
                row.x,
                false,
                mid,
            );
            let older_w = button(
                out,
                ids::OLDER,
                da_i18n::text("journal-older"),
                page < last,
                false,
                row.x + row.width,
                true,
                mid,
            );
            let words = format!("{} / {}", page + 1, count);
            let text = number_text(ctx, &words, colors);
            let text_w = ctx.text_width(&text);
            // The middle of the space between the buttons.
            let at = frame.pt(row.x + (row.width + newer_w - older_w) / 2.0, mid);
            out.items.push(ctx.text(at.x - text_w / 2.0, at.y, text));
        }
    }
}

/// An item tile of `css` journal px centered on `center`, at a whole scale of the 32 px
/// tile when one is within 25 % (as the HUD item pictures).
fn tile_picture(ctx: &Ctx<'_>, tile: u16, center: PointF, css: f32) -> DrawItem {
    let device = ctx.px(css);
    let multiple = (device / 32.0).round().max(1.0) * 32.0;
    let side = if (multiple - device).abs() <= device * 0.25 {
        multiple
    } else {
        device.round().max(1.0)
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a picture side is small and positive"
    )]
    let side_px = side as u32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "screen coordinates fit in i32"
    )]
    let dest = IntRect::new(
        (center.x - side / 2.0).round() as i32,
        (center.y - side / 2.0).round() as i32,
        side_px,
        side_px,
    );
    DrawItem::Image(Image {
        texture: TextureId::Tiles,
        source: tile_source(tile),
        dest,
        rotation_deg: 0.0,
        opacity: 255,
    })
}
