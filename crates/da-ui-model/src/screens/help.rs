//! The Help page (answer 19): the topics of the help file of the game (`DESKADV.HLP`) as rich
//! text on parchment, with links between topics, popup notes, pictures, Back, Contents and
//! the previous and next topics. A port of `createHelp` of the deleted
//! `web/ui/screens/dialogs/pages.js` (read it with `git show 43f7f98:<file>`).
//!
//! # State
//!
//! [`crate::dialogs::Dialogs`] keeps the navigation ([`HelpNavigation`]) and the open note.
//! [`HelpScreen`] keeps what only the view needs: the scroll of the page and of the note,
//! the keyboard focus, the text in lines (made again only when the topic or the size
//! changes) and the geometry of the last build for the input.
//!
//! # API (for the dialogs host)
//!
//! - Each frame: [`HelpScreen::build`] with a [`HelpView`] gives a [`PageOut`]: one
//!   [`Part`] ([`PART`]), the hit regions (the sheet regions, then the links), the dialog
//!   node and the focused widget. Give [`HelpScreen::focus`] to nothing else: the screen
//!   puts its own focus in the [`SheetCtx`] that it gives to the sheet.
//! - A key down: [`HelpScreen::key`] first. On [`PageInput::Unused`], give the key to
//!   [`crate::dialogs::Dialogs::key`] (arrows Left and Right, Backspace, Home, Esc, Q); a
//!   [`crate::dialogs::DialogEffect::Scroll`] that it gives goes to [`HelpScreen::scroll`].
//! - A gamepad direction: [`HelpScreen::pad`]. Gamepad A and B go through
//!   [`crate::dialogs::dialog_key`] as for all dialogs; when a widget has the
//!   focus, A is [`HelpScreen::activate_focus`] first.
//! - A click (or a tap) on a hit region: [`HelpScreen::click`] with its id.
//! - A wheel turn: [`HelpScreen::wheel`].
//! - An action of the accessibility layer: [`HelpScreen::a11y_action`].
//!
//! [`PageInput::Press`] gives a [`DialogButton`]: give it to
//! [`crate::dialogs::Dialogs::press`]. [`PageInput::Used`] means that the screen used the
//! input and only needs a new frame.
//!
//! # Pictures
//!
//! A picture of the help file shows as an image of the texture [`picture_texture`] (one
//! texture for each picture, at its size). [`PageOut::pictures`] has the numbers that the
//! page shows; the host makes each one time with [`picture_rgba`] and gives it to the
//! renderer.
//!
//! # Ids
//!
//! Help uses the widget ids 5000 to 5999 ([`ids`]) and the part id [`PART`] (260).

mod rich;
mod scroll;
#[cfg(test)]
mod tests;

use da_formats::help::Help as HelpFile;
use da_input::KeyCode;

pub use rich::{RichBuilder, RichLink, RichStyle, RichText, picture_texture};
pub use scroll::{
    BAR_GRIP, BarPlace, LINE_STEP, PAGE_PART, ScrollBox, dark_bar_colors, paper_bar_colors,
};

use crate::a11y::{A11yAction, A11yLive, A11yNode, A11yRole, ScrollDirection};
use crate::dialogs::{DialogButton, HelpNavigation, HelpPart, PageScroll, help_paragraphs};
use crate::hit::{FocusDirection, HitRegion};
use crate::hud::bubble::{paper_fill, paper_outline, torn_edge};
use crate::hud::draw::{boxed, hit, inset, round_rect};
use crate::input::WheelUnit;
use crate::screens::ScreenKey;
use crate::screens::sheet::{self, Block, Button, Close, Sheet, SheetCtx};
use crate::theme::{ink, panel, rgba, text as text_color};
use crate::ui::HostRequest;
use crate::{
    DrawItem, FontFamily, LineCap, Paint, PartId, PathCmd, PointF, RectF, Rgba, Shape, Stroke,
    TextStyle, WidgetId,
};

/// The scene part of Help.
pub const PART: PartId = PartId(260);

/// The part of the focus ring of a page link, over [`PART`]: a move of the focus between
/// links then draws only this part, not all the page again.
pub const FOCUS_PART: PartId = PartId(262);

/// The widget ids of Help.
pub mod ids {
    use crate::WidgetId;
    pub const DIALOG: WidgetId = WidgetId(5000);
    pub const CLOSE: WidgetId = WidgetId(5001);
    pub const BACK: WidgetId = WidgetId(5002);
    pub const CONTENTS: WidgetId = WidgetId(5003);
    pub const PREVIOUS: WidgetId = WidgetId(5004);
    pub const NEXT: WidgetId = WidgetId(5005);
    /// The parchment: the scroll area of the topic.
    pub const PAPER: WidgetId = WidgetId(5006);
    /// The title of the topic (a live heading).
    pub const TITLE: WidgetId = WidgetId(5007);
    pub const NOTE: WidgetId = WidgetId(5008);
    pub const NOTE_CLOSE: WidgetId = WidgetId(5009);
    pub const NOTE_TITLE: WidgetId = WidgetId(5010);
    /// The links of the page: `LINK_FIRST + index`, at most [`MAX_ITEMS`].
    pub const LINK_FIRST: u64 = 5100;
    /// The paragraphs of the page.
    pub const PARAGRAPH_FIRST: u64 = 5300;
    /// The links of the note.
    pub const NOTE_LINK_FIRST: u64 = 5500;
    /// The paragraphs of the note.
    pub const NOTE_PARAGRAPH_FIRST: u64 = 5700;
    /// The number of ids in each range above.
    pub const MAX_ITEMS: usize = 200;
}

/// The key of the paper slot of the sheet.
const PAPER_SLOT: u32 = 1;

/// What an input did in a page (Help or About).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageInput {
    /// The page did not use the input: give it to the next step.
    Unused,
    /// The page used the input (scroll, focus): draw a new frame.
    Used,
    /// A button or a link: give it to [`crate::dialogs::Dialogs::press`].
    Press(DialogButton),
    /// A request for the host (About: open a link in the browser).
    Request(HostRequest),
}

/// What [`HelpScreen::build`] needs.
pub struct HelpView<'a> {
    /// The frame context. Its `focus` is not used: the screen has its own focus.
    pub sheet: &'a SheetCtx<'a>,
    pub help: Option<&'a HelpFile>,
    pub navigation: &'a HelpNavigation,
    /// The topic of the open popup note ([`crate::dialogs::Dialogs::help_note`]).
    pub note: Option<usize>,
}

/// The result of the build of a page.
#[derive(Clone, Debug)]
pub struct PageOut {
    pub part: crate::Part,
    pub hits: Vec<HitRegion>,
    pub node: A11yNode,
    pub focus: Option<WidgetId>,
    /// Help: the numbers of the pictures that the page shows.
    pub pictures: Vec<u16>,
    /// Help: the focus ring of a page link, in its own part ([`FOCUS_PART`]).
    pub focus_mark: Option<crate::Part>,
    /// Options: a question over it, in its own part.
    pub question: Option<crate::Part>,
}

/// The pixels of the help picture `number` as RGBA rows (width, height, bytes), for the
/// texture [`picture_texture`].
#[must_use]
pub fn picture_rgba(help: &HelpFile, number: u16) -> Option<(u32, u32, Vec<u8>)> {
    let picture = help.pictures.get(&number)?;
    let rgba = picture
        .pixels
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, 255])
        .collect();
    Some((
        u32::try_from(picture.width).ok()?,
        u32::try_from(picture.height).ok()?,
        rgba,
    ))
}

/// The sizes of the page in CSS px, from the CSS of `.help-scroll` and `.help-topic`.
#[derive(Clone, Copy)]
struct Metrics {
    pad_top: f32,
    pad_side: f32,
    pad_bottom: f32,
    font: f32,
}

impl Metrics {
    /// `@media (max-width: 480px)` and `@media (max-height: 500px)`.
    fn new(width: f64, height: f64) -> Self {
        if height <= 500.0 {
            Self {
                pad_top: 16.0,
                pad_side: 24.0,
                pad_bottom: 20.0,
                font: 17.0,
            }
        } else if width <= 480.0 {
            Self {
                pad_top: 18.0,
                pad_side: 20.0,
                pad_bottom: 22.0,
                font: 16.0,
            }
        } else {
            Self {
                pad_top: 26.0,
                pad_side: 34.0,
                pad_bottom: 30.0,
                font: 17.0,
            }
        }
    }
}

/// The text of a topic in lines for one width and scale.
#[derive(Clone, Debug, PartialEq)]
struct Cached {
    topic: Option<usize>,
    width: f32,
    k: f32,
    font: f32,
    text: RichText,
}

/// A link of the last build, in the coordinates of its scroll box.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LinkPlace {
    id: WidgetId,
    button: DialogButton,
    top: f32,
    bottom: f32,
    in_note: bool,
}

/// The view state of Help.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HelpScreen {
    focus: Option<WidgetId>,
    page: ScrollBox,
    note_scroll: ScrollBox,
    /// The topic and the note of the last build.
    shown: Option<(usize, Option<usize>)>,
    page_text: Option<Cached>,
    note_text: Option<Cached>,
    /// Device px for each CSS px at the last build.
    k: f32,
    /// The parchment and the note in device px at the last build.
    paper: RectF,
    note_rect: Option<RectF>,
    /// The top of the text in its scroll box (the top padding).
    page_pad: f32,
    note_pad: f32,
    focus_order: Vec<WidgetId>,
    links: Vec<LinkPlace>,
}

impl HelpScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The widget with the keyboard focus; `None` is the page itself (arrows scroll it).
    #[must_use]
    pub const fn focus(&self) -> Option<WidgetId> {
        self.focus
    }

    /// The scroll offset of the page in device px.
    #[must_use]
    pub const fn page_scroll(&self) -> &ScrollBox {
        &self.page
    }

    #[must_use]
    pub const fn note_scroll(&self) -> &ScrollBox {
        &self.note_scroll
    }

    /// The controls and links in the order of the Tab key, at the last build.
    #[must_use]
    pub fn focus_order(&self) -> &[WidgetId] {
        &self.focus_order
    }

    /// Forgets the view state; call it when Help opens.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The page, its links, the note and the accessibility nodes.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the parts of the page keeps the order of the items clear"
    )]
    pub fn build(&mut self, view: &HelpView<'_>) -> PageOut {
        let layout = view.sheet.layout;
        // The scale of the sheet: larger on a TV, so the text reads from a sofa.
        let k = view.sheet.draw().s;
        self.k = k;
        let nav = view.navigation;
        let topic_index = nav.topic();
        let topics = view.help.map_or(&[][..], |help| help.topics.as_slice());
        let topic = topics.get(topic_index);
        let note = view
            .note
            .and_then(|index| topics.get(index).map(|t| (index, t)));
        self.follow(topic_index, note.map(|(index, _)| index));

        let short = layout.viewport.height <= 500.0;
        let count = topics.len();
        let ctx = SheetCtx {
            layout,
            painter: view.sheet.painter,
            placement: view.sheet.placement,
            focus: self.focus,
            hover: view.sheet.hover,
            continue_prompt: view.sheet.continue_prompt.clone(),
            back_prompt: view.sheet.back_prompt.clone(),
            second_prompt: view.sheet.second_prompt.clone(),
            focus_look: view.sheet.focus_look,
            hologram: view.sheet.hologram,
        };
        let frame = Sheet {
            width: 780.0,
            height: Some(860.0),
            padding: if short { 12.0 } else { 20.0 },
            gap: if short { 10.0 } else { 14.0 },
            close: Some(Close {
                id: ids::CLOSE,
                label: da_i18n::text("help-close"),
            }),
            ..Sheet::new(ids::DIALOG, da_i18n::text("dialog-help"))
        };
        let blocks = [
            Block::Title {
                text: da_i18n::text("dialog-help"),
                size: 23.0,
                color: text_color::LIGHT,
            },
            Block::Buttons(vec![
                Button::secondary(ids::BACK, da_i18n::text("common-back"))
                    .disabled(!nav.can_back()),
                Button::secondary(ids::CONTENTS, da_i18n::text("help-contents"))
                    .disabled(topic_index == 0),
                Button::secondary(ids::PREVIOUS, ARROW_ROOM).disabled(topic_index == 0),
                Button::secondary(ids::NEXT, ARROW_ROOM).disabled(topic_index + 1 >= count),
            ]),
            Block::Fill { key: PAPER_SLOT },
        ];
        let mut out = sheet::build(&ctx, &frame, &blocks);
        let mut dialog = out
            .node
            .take()
            .unwrap_or_else(|| A11yNode::new(ids::DIALOG, A11yRole::Dialog));
        rename(
            &mut dialog,
            ids::PREVIOUS,
            da_i18n::text("help-previous-topic"),
        );
        rename(&mut dialog, ids::NEXT, da_i18n::text("help-next-topic"));
        let mut items = std::mem::take(&mut out.items);
        for (id, left, enabled) in [
            (ids::PREVIOUS, true, topic_index > 0),
            (ids::NEXT, false, topic_index + 1 < count),
        ] {
            if let Some(bounds) = find_node(&dialog, id).and_then(|node| node.bounds) {
                items.push(arrow(bounds, left, enabled, k));
            }
        }
        let mut hits = std::mem::take(&mut out.hits);
        let mut focus_order = std::mem::take(&mut out.focus_order);
        let z = frame.z;
        self.links.clear();

        let paper = out.slot(PAPER_SLOT).unwrap_or_default();
        self.paper = paper;
        sheet::parchment(&mut items, paper, k, ctx.hologram);
        let metrics = Metrics::new(layout.viewport.width, layout.viewport.height);
        let style = paper_style(metrics.font, k);
        let max_width = 62.0 * view.sheet.painter.width("0", &style.text);
        let room = paper.width - 2.0 * metrics.pad_side * k;
        let width = room.min(max_width).max(1.0);
        let left = paper.x + metrics.pad_side * k + (room - width).max(0.0) / 2.0;
        let title = topic.map_or(da_i18n::text("help-no-file"), |topic| topic.title.as_str());
        let paragraphs = topic.map_or_else(no_file_paragraphs, |t| help_paragraphs(Some(t)));
        let key = (Some(topic_index), width, k, metrics.font);
        let cached = match self.page_text.take() {
            Some(cached) if cached.matches(key) => cached,
            _ => Cached::new(key, page_text(view, title, &paragraphs, width, &style)),
        };
        let text = &cached.text;
        self.page_pad = metrics.pad_top * k;
        let content = self.page_pad + text.height + metrics.pad_bottom * k;
        self.page.set_sizes(paper.height, content);
        let origin = PointF::new(left, paper.y + self.page_pad - self.page.offset());
        let paper_clip = round_rect(paper, 6.0 * k);
        items.push(DrawItem::PushClip(paper_clip.clone()));
        let faded = self.page.begin_fade(&mut items, paper, k);
        text.draw(&mut items, origin, paper.y, paper.y + paper.height);
        let mut rings = Vec::new();
        let paper_links = place_links(
            &mut rings,
            &mut hits,
            text,
            &LinkFrame {
                origin,
                view: paper,
                first: ids::LINK_FIRST,
                z: z + 2,
                focus_base: focus_order.len(),
                k,
                focus: self.focus,
            },
        );
        // An open note can cover the link: then the ring stays under the note.
        let focus_mark = if note.is_none() && !rings.is_empty() {
            let mut mark = vec![DrawItem::PushClip(paper_clip)];
            mark.append(&mut rings);
            mark.push(DrawItem::PopClip);
            Some(crate::Part {
                id: FOCUS_PART,
                bounds: window_bounds(layout),
                items: mark,
            })
        } else {
            items.append(&mut rings);
            None
        };
        ScrollBox::end_fade(&mut items, faded);
        items.push(DrawItem::PopClip);
        self.page.bar(
            &mut items,
            RectF::new(
                paper.x + paper.width - 14.0 * k,
                paper.y + 14.0 * k,
                4.0 * k,
                paper.height - 28.0 * k,
            ),
            page_bar_colors(view.sheet.hologram),
        );
        let mut paper_node = A11yNode::new(ids::PAPER, A11yRole::Group)
            .with_name(title)
            .with_bounds(paper.round_out());
        paper_node.scrollable = true;
        paper_node.focusable = true;
        let mut heading = A11yNode::new(ids::TITLE, A11yRole::Heading).with_name(title);
        heading.live = Some(A11yLive::Polite);
        paper_node.children.push(heading);
        paper_node.children.extend(paragraph_nodes(
            &paragraphs,
            &paper_links,
            ids::PARAGRAPH_FIRST,
        ));
        for link in &paper_links {
            focus_order.push(link.id);
            self.links.push(LinkPlace {
                in_note: false,
                ..link.place
            });
        }

        let mut pictures = text.pictures.clone();
        self.page_text = Some(cached);
        self.note_rect = None;
        if let Some((note_index, note_topic)) = note {
            let (note_node, note_links, note_pictures) = self.build_note(
                view,
                (note_index, note_topic),
                &mut items,
                &mut hits,
                z,
                focus_order.len() + 1,
            );
            focus_order.push(ids::NOTE_CLOSE);
            for link in &note_links {
                focus_order.push(link.id);
                self.links.push(LinkPlace {
                    in_note: true,
                    ..link.place
                });
            }
            for number in note_pictures {
                if !pictures.contains(&number) {
                    pictures.push(number);
                }
            }
            paper_node.children.push(note_node);
        }
        dialog.children.push(paper_node);
        if self.focus.is_some_and(|id| !focus_order.contains(&id)) {
            self.focus = None;
        }
        self.focus_order = focus_order;
        PageOut {
            part: crate::Part {
                id: PART,
                bounds: window_bounds(layout),
                items,
            },
            hits,
            node: dialog,
            focus: self.focus,
            pictures,
            focus_mark,
            question: None,
        }
    }

    /// The topic or the note changed: the scroll goes back to the top, and a focus that is
    /// gone goes to the page (or to the close button of a new note).
    fn follow(&mut self, topic: usize, note: Option<usize>) {
        let (old_topic, old_note) = self.shown.unwrap_or((usize::MAX, None));
        if old_topic != topic {
            self.page.scroll_to(0.0);
            if self.focus.is_some_and(is_link) {
                self.focus = None;
            }
        }
        if old_note != note {
            self.note_scroll.scroll_to(0.0);
            if note.is_some() && self.focus.is_some() {
                self.focus = Some(ids::NOTE_CLOSE);
            } else if note.is_none() && self.focus.is_some_and(is_in_note) {
                self.focus = None;
            }
        }
        self.shown = Some((topic, note));
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the note is one box with its own parts"
    )]
    fn build_note(
        &mut self,
        view: &HelpView<'_>,
        (index, topic): (usize, &da_formats::help::Topic),
        items: &mut Vec<DrawItem>,
        hits: &mut Vec<HitRegion>,
        z: i32,
        focus_base: usize,
    ) -> (A11yNode, Vec<PlacedLink>, Vec<u16>) {
        let k = self.k;
        let paper = self.paper;
        let painter = view.sheet.painter;
        let style = paper_style(16.0, k);
        let close_size = 32.0 * k;
        let width = (paper.width - 2.0 * 16.0 * k - 44.0 * k).max(1.0);
        let paragraphs = help_paragraphs(Some(topic));
        let key = (Some(index), width, k, 16.0);
        if self.note_text.as_ref().is_none_or(|c| !c.matches(key)) {
            let mut builder =
                RichBuilder::new(painter, width - close_size, view.help.map(|h| &h.pictures));
            let title_style = RichStyle {
                text: alegreya(800, 18.0, k),
                line: 18.0 * 1.5 * k,
                ..style
            };
            builder.plain(&topic.title, &title_style);
            builder.gap(8.0 * k);
            builder.set_width(width);
            for parts in &paragraphs {
                builder.paragraph(parts, &style);
                builder.gap(10.0 * k);
            }
            self.note_text = Some(Cached::new(key, builder.finish()));
        }
        let text = &self.note_text.as_ref().expect("made above").text;
        self.note_pad = 18.0 * k;
        let content = self.note_pad + text.height + 4.0 * k;
        let height = content.min(paper.height * 0.55);
        let rect = RectF::new(
            paper.x + 16.0 * k,
            paper.y + paper.height - 16.0 * k - height,
            paper.width - 32.0 * k,
            height,
        );
        self.note_rect = Some(rect);
        self.note_scroll.set_sizes(height, content);
        // The torn paper and the edge and shadow of the speech bubble (answer A33).
        let shape = if view.sheet.hologram {
            let glass = Paint::Solid(crate::hologram::DARK);
            items.extend(boxed(rect, 6.0 * k, glass, Some((k, panel::LINE_STRONG))));
            Shape::Rect(rect)
        } else {
            let shape = Shape::Polygon(paper_outline(view.sheet.layout.viewport.skin, rect));
            torn_edge(items, &shape, 0x4E_07E0, k);
            paper_fill(items, &shape, rect, k);
            shape
        };
        hits.push(hit(ids::NOTE, rect, z + 3, None));
        let origin = PointF::new(
            rect.x + 22.0 * k,
            rect.y + self.note_pad - self.note_scroll.offset(),
        );
        items.push(DrawItem::PushClip(shape));
        let faded = self.note_scroll.begin_fade(items, rect, k);
        text.draw(items, origin, rect.y, rect.y + rect.height);
        let links = place_links(
            items,
            hits,
            text,
            &LinkFrame {
                origin,
                view: rect,
                first: ids::NOTE_LINK_FIRST,
                z: z + 4,
                focus_base,
                k,
                focus: self.focus,
            },
        );
        ScrollBox::end_fade(items, faded);
        items.push(DrawItem::PopClip);
        self.note_scroll.bar(
            items,
            RectF::new(
                rect.x + rect.width - 8.0 * k,
                rect.y + 10.0 * k,
                3.0 * k,
                rect.height - 20.0 * k,
            ),
            page_bar_colors(view.sheet.hologram),
        );
        // The close button: float right, margin -6 px -10 px 0 8 px in the padding box.
        let close = RectF::new(
            rect.x + rect.width - 22.0 * k + 10.0 * k - close_size,
            rect.y + self.note_pad - 6.0 * k - self.note_scroll.offset(),
            close_size,
            close_size,
        );
        if close.y + close.height > rect.y {
            items.extend(boxed(
                close,
                close_size / 2.0,
                Paint::Solid(panel::P3),
                Some((k, panel::LINE_STRONG)),
            ));
            items.push(cross(close.center(), 5.0 * k, k));
            hits.push(hit(
                ids::NOTE_CLOSE,
                close,
                z + 4,
                u32::try_from(focus_base - 1).ok(),
            ));
            if self.focus == Some(ids::NOTE_CLOSE) {
                items.push(DrawItem::Stroke {
                    shape: round_rect(inset(close, -3.0 * k), close_size / 2.0 + 3.0 * k),
                    stroke: Stroke::new(2.0 * k, Paint::Solid(crate::theme::gold::GOLD)),
                });
            }
        }
        let mut node = A11yNode::new(ids::NOTE, A11yRole::Group)
            .with_name(topic.title.as_str())
            .with_bounds(rect.round_out());
        node.scrollable = true;
        node.children.push(
            A11yNode::new(ids::NOTE_CLOSE, A11yRole::Button)
                .with_name(da_i18n::text("help-close-note"))
                .with_bounds(close.round_out()),
        );
        node.children.push(
            A11yNode::new(ids::NOTE_TITLE, A11yRole::Heading).with_name(topic.title.as_str()),
        );
        node.children.extend(paragraph_nodes(
            &paragraphs,
            &links,
            ids::NOTE_PARAGRAPH_FIRST,
        ));
        (node, links, text.pictures.clone())
    }

    /// A key down. See the module doc for the order.
    pub fn key(&mut self, key: &ScreenKey) -> PageInput {
        let Some(code) = key.code.filter(|_| key.down) else {
            return PageInput::Unused;
        };
        match code {
            KeyCode::Tab => {
                self.move_focus(key.modifiers.shift);
                PageInput::Used
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyE if self.focus.is_some() => {
                self.activate_focus()
            }
            KeyCode::Space => match self.focus {
                Some(_) => self.activate_focus(),
                None => self.scroll(PageScroll::PageDown),
            },
            KeyCode::ArrowUp => self.scroll(PageScroll::LineUp),
            KeyCode::ArrowDown => self.scroll(PageScroll::LineDown),
            KeyCode::PageUp => self.scroll(PageScroll::PageUp),
            KeyCode::PageDown => self.scroll(PageScroll::PageDown),
            KeyCode::End => {
                self.scroll_box().scroll_to(f32::MAX);
                PageInput::Used
            }
            _ => PageInput::Unused,
        }
    }

    /// Scrolls the note when the focus is in it, else the page.
    pub fn scroll(&mut self, scroll: PageScroll) -> PageInput {
        let k = self.k_or_one();
        self.scroll_box().step(scroll, k);
        PageInput::Used
    }

    /// A gamepad direction: up and down go to the link above or below when it shows (or
    /// one line under the view), else they scroll one line; left and right go to the
    /// previous and the next topic. Up from the top of the page goes to the buttons over it
    /// (the user, 2026-12-22): there left and right go from button to button, and down goes
    /// back to the page.
    pub fn pad(&mut self, direction: FocusDirection) -> PageInput {
        let bar = self.buttons();
        if let Some(at) = self
            .focus
            .and_then(|focus| bar.iter().position(|&id| id == focus))
        {
            match direction {
                FocusDirection::Left => self.focus = Some(bar[at.saturating_sub(1)]),
                FocusDirection::Right => self.focus = Some(bar[(at + 1).min(bar.len() - 1)]),
                // The page is under the buttons: its first link that shows, else the page.
                FocusDirection::Down => {
                    let (top, bottom) = (self.page.offset(), self.page.offset() + self.page.view());
                    let pad = self.page_pad;
                    self.focus = self
                        .links
                        .iter()
                        .find(|link| {
                            !link.in_note && link.bottom + pad > top && link.top + pad < bottom
                        })
                        .map(|link| link.id);
                }
                FocusDirection::Up => {}
            }
            return PageInput::Used;
        }
        // Left and right go to the Previous and Next buttons, and only a press changes
        // the topic (the user, 2026-12-22: a swipe changed the topic).
        let side = match direction {
            FocusDirection::Left => Some((ids::PREVIOUS, bar.first())),
            FocusDirection::Right => Some((ids::NEXT, bar.last())),
            FocusDirection::Up | FocusDirection::Down => None,
        };
        if let Some((button, nearest)) = side {
            if self.note_rect.is_none() {
                self.focus = Some(button)
                    .filter(|id| bar.contains(id))
                    .or(nearest.copied());
            }
            return PageInput::Used;
        }
        let down = direction == FocusDirection::Down;
        let in_note = self.note_rect.is_some();
        let k = self.k_or_one();
        let scroll = if in_note { self.note_scroll } else { self.page };
        let pad = if in_note {
            self.note_pad
        } else {
            self.page_pad
        };
        let reach = LINE_STEP * k;
        let view_top = scroll.offset() - reach;
        let view_bottom = scroll.offset() + scroll.view() + reach;
        let current = self
            .links
            .iter()
            .position(|link| Some(link.id) == self.focus);
        let candidates = self
            .links
            .iter()
            .enumerate()
            .filter(|(_, link)| link.in_note == in_note)
            .filter(|(_, link)| {
                let (top, bottom) = (link.top + pad, link.bottom + pad);
                bottom > view_top && top < view_bottom
            });
        let next = if down {
            candidates
                .filter(|(index, _)| current.is_none_or(|current| *index > current))
                .map(|(_, link)| *link)
                .next()
        } else {
            candidates
                .filter(|(index, _)| current.is_some_and(|current| *index < current))
                .map(|(_, link)| *link)
                .next_back()
        };
        if let Some(link) = next {
            self.focus = Some(link.id);
            self.show_link(link);
        } else if !down && !in_note && current.is_none() && scroll.offset() <= 0.0 {
            self.focus = bar.first().copied();
        } else {
            if !down && current.is_some() {
                self.focus = None;
            }
            self.scroll(if down {
                PageScroll::LineDown
            } else {
                PageScroll::LineUp
            });
        }
        PageInput::Used
    }

    /// The buttons over the page that work now, from left to right.
    fn buttons(&self) -> Vec<WidgetId> {
        [
            ids::BACK,
            ids::CONTENTS,
            ids::PREVIOUS,
            ids::NEXT,
            ids::CLOSE,
        ]
        .into_iter()
        .filter(|id| self.focus_order.contains(id))
        .collect()
    }

    /// The page (or its open note) has links: the pad moves the focus over them.
    #[must_use]
    pub fn has_links(&self) -> bool {
        let in_note = self.note_rect.is_some();
        self.links.iter().any(|link| link.in_note == in_note)
    }

    /// The focus is on a button over the page.
    #[must_use]
    pub fn on_buttons(&self) -> bool {
        self.focus
            .is_some_and(|focus| self.buttons().contains(&focus))
    }

    /// Presses the focused widget (Enter, Space, E, gamepad A).
    pub fn activate_focus(&mut self) -> PageInput {
        self.focus.map_or(PageInput::Unused, |id| self.activate(id))
    }

    /// A click on the hit region `id`. The focus does not move (no focus ring for the mouse).
    #[must_use]
    pub fn click(&self, id: WidgetId) -> PageInput {
        self.activate(id)
    }

    /// A press at `point` (device px) on a scroll bar, the bar of the open note first: the
    /// bar (0 the page, 1 the note) and the grab for [`HelpScreen::bar_drag`].
    pub fn bar_press(&mut self, point: PointF) -> Option<(usize, f32)> {
        let grip = BAR_GRIP * self.k_or_one();
        if self.note_rect.is_some()
            && let Some(grab) = self.note_scroll.bar_press(point, grip)
        {
            return Some((1, grab));
        }
        self.page.bar_press(point, grip).map(|grab| (0, grab))
    }

    /// A drag of the thumb of the bar `bar` of [`HelpScreen::bar_press`]; true if it moved.
    pub fn bar_drag(&mut self, bar: usize, y: f32, grab: f32) -> bool {
        if bar == 1 {
            self.note_scroll.bar_drag(y, grab)
        } else {
            self.page.bar_drag(y, grab)
        }
    }

    /// A wheel turn at `point` (device px): it scrolls the note under the pointer, else the
    /// page.
    pub fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> PageInput {
        let k = self.k_or_one();
        let over_note = self.note_rect.is_some_and(|rect| contains(rect, point));
        let scroll = if over_note {
            &mut self.note_scroll
        } else {
            &mut self.page
        };
        if scroll.wheel(dy, unit, k) {
            PageInput::Used
        } else {
            PageInput::Unused
        }
    }

    /// An action of the accessibility layer.
    pub fn a11y_action(&mut self, action: &A11yAction) -> PageInput {
        let k = self.k_or_one();
        match *action {
            A11yAction::Activate(id) => self.activate(id),
            A11yAction::Focus(id) => {
                if id == ids::PAPER {
                    self.focus = None;
                } else if self.focus_order.contains(&id) {
                    self.focus = Some(id);
                    self.show_focus();
                } else {
                    return PageInput::Unused;
                }
                PageInput::Used
            }
            A11yAction::Scroll {
                id,
                direction,
                page,
            } => {
                let scroll = if id == ids::NOTE {
                    &mut self.note_scroll
                } else if id == ids::PAPER {
                    &mut self.page
                } else {
                    return PageInput::Unused;
                };
                let step = match (direction, page) {
                    (ScrollDirection::Up, false) => PageScroll::LineUp,
                    (ScrollDirection::Down, false) => PageScroll::LineDown,
                    (ScrollDirection::Up, true) => PageScroll::PageUp,
                    (ScrollDirection::Down, true) => PageScroll::PageDown,
                    (ScrollDirection::Left | ScrollDirection::Right, _) => {
                        return PageInput::Unused;
                    }
                };
                scroll.step(step, k);
                PageInput::Used
            }
            A11yAction::ScrollIntoView(id) => match self.links.iter().find(|l| l.id == id) {
                Some(&link) => {
                    self.show_link(link);
                    PageInput::Used
                }
                None => PageInput::Unused,
            },
            A11yAction::Increment(_) | A11yAction::Decrement(_) | A11yAction::SetValue { .. } => {
                PageInput::Unused
            }
        }
    }

    fn activate(&self, id: WidgetId) -> PageInput {
        let button = match id {
            ids::CLOSE => DialogButton::Close,
            ids::BACK => DialogButton::HelpBack,
            ids::CONTENTS => DialogButton::HelpContents,
            ids::PREVIOUS => DialogButton::HelpPrevious,
            ids::NEXT => DialogButton::HelpNext,
            ids::NOTE_CLOSE => DialogButton::CloseHelpNote,
            _ => match self.links.iter().find(|link| link.id == id) {
                Some(link) => link.button,
                None => return PageInput::Unused,
            },
        };
        let enabled = self.focus_order.is_empty() || self.focus_order.contains(&id);
        if enabled {
            PageInput::Press(button)
        } else {
            PageInput::Used
        }
    }

    fn move_focus(&mut self, backward: bool) {
        let order = &self.focus_order;
        if order.is_empty() {
            return;
        }
        let position = self
            .focus
            .and_then(|id| order.iter().position(|&o| o == id));
        let index = match (position, backward) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
        };
        self.focus = Some(order[index]);
        self.show_focus();
    }

    fn show_focus(&mut self) {
        if let Some(link) = self.links.iter().find(|l| Some(l.id) == self.focus) {
            let link = *link;
            self.show_link(link);
        }
    }

    fn show_link(&mut self, link: LinkPlace) {
        let (scroll, pad) = if link.in_note {
            (&mut self.note_scroll, self.note_pad)
        } else {
            (&mut self.page, self.page_pad)
        };
        scroll.show(link.top + pad, link.bottom + pad);
    }

    /// The scroll box of the focus: the note when the focus is in it.
    fn scroll_box(&mut self) -> &mut ScrollBox {
        if self.note_rect.is_some() && self.focus.is_some_and(is_in_note) {
            &mut self.note_scroll
        } else {
            &mut self.page
        }
    }

    fn k_or_one(&self) -> f32 {
        if self.k > 0.0 { self.k } else { 1.0 }
    }
}

impl Cached {
    fn new(key: (Option<usize>, f32, f32, f32), text: RichText) -> Self {
        Self {
            topic: key.0,
            width: key.1,
            k: key.2,
            font: key.3,
            text,
        }
    }

    fn matches(&self, key: (Option<usize>, f32, f32, f32)) -> bool {
        self.topic == key.0
            && self.width.to_bits() == key.1.to_bits()
            && self.k.to_bits() == key.2.to_bits()
            && self.font.to_bits() == key.3.to_bits()
    }
}

/// The whole window in device px: the layer of a sheet covers it.
pub(crate) fn window_bounds(layout: &crate::layout::Layout) -> crate::IntRect {
    let viewport = &layout.viewport;
    crate::layout::Rect {
        x: 0.0,
        y: 0.0,
        w: viewport.width,
        h: viewport.height,
    }
    .to_device(viewport.dpr)
}

fn is_link(id: WidgetId) -> bool {
    let first = ids::LINK_FIRST;
    (first..first + ids::MAX_ITEMS as u64).contains(&id.0) || is_in_note(id)
}

fn is_in_note(id: WidgetId) -> bool {
    let first = ids::NOTE_LINK_FIRST;
    id == ids::NOTE_CLOSE || (first..first + ids::MAX_ITEMS as u64).contains(&id.0)
}

fn contains(rect: RectF, point: PointF) -> bool {
    point.x >= rect.x
        && point.y >= rect.y
        && point.x < rect.x + rect.width
        && point.y < rect.y + rect.height
}

/// The text of the page when the help file is missing (`render` of `pages.js`).
fn no_file_paragraphs() -> Vec<Vec<HelpPart>> {
    vec![vec![HelpPart::Text(
        da_i18n::text("help-no-file-body").to_owned(),
    )]]
}

const fn alegreya(weight: u16, css: f32, k: f32) -> TextStyle {
    TextStyle {
        family: FontFamily::Alegreya,
        weight,
        size_px: css * k,
        letter_spacing_em: 0.0,
    }
}

/// The colors of a scroll bar on a page of Help.
fn page_bar_colors(hologram: bool) -> (Rgba, Rgba) {
    if hologram {
        dark_bar_colors()
    } else {
        paper_bar_colors()
    }
}

/// The paragraph style on parchment: Alegreya, line height 1.55 (`.help-topic`), links in
/// rust, bold and underlined (`.help-link`).
fn paper_style(font: f32, k: f32) -> RichStyle {
    RichStyle {
        text: alegreya(400, font, k),
        link: alegreya(700, font, k),
        color: ink::INK,
        link_color: ink::RUST,
        line: font * 1.55 * k,
        k,
        picture_scale: picture_scale(k),
    }
}

/// Device px for each picture pixel: whole numbers, so pictures stay sharp
/// (`image-rendering: pixelated`).
fn picture_scale(k: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a device pixel ratio is small and positive"
    )]
    let scale = k.round().max(1.0) as u32;
    scale
}

/// The title (`.help-title`: Alegreya 800, 26 px, line height 1.2, 14 px under it) and the
/// paragraphs (10 px under each one; a paragraph of one picture has 6 px over it and 12 px
/// under it). Vertical margins collapse as in CSS.
fn page_text(
    view: &HelpView<'_>,
    title: &str,
    paragraphs: &[Vec<HelpPart>],
    width: f32,
    style: &RichStyle,
) -> RichText {
    let k = style.k;
    let pictures = view.help.map(|help| &help.pictures);
    let mut builder = RichBuilder::new(view.sheet.painter, width, pictures);
    let title_style = RichStyle {
        text: alegreya(800, 26.0, k),
        line: 26.0 * 1.2 * k,
        ..*style
    };
    builder.plain(title, &title_style);
    let mut margin: f32 = 14.0;
    for parts in paragraphs {
        let picture_only = matches!(parts.as_slice(), [HelpPart::Picture(_)]);
        let (top, bottom) = if picture_only {
            (6.0, 12.0)
        } else {
            (0.0, 10.0)
        };
        builder.gap(margin.max(top) * k);
        builder.paragraph(parts, style);
        margin = bottom;
    }
    builder.gap(margin * k);
    builder.finish()
}

/// A link of the last build with its focus id.
#[derive(Clone, Copy, Debug)]
struct PlacedLink {
    id: WidgetId,
    place: LinkPlace,
    /// The first part of the link that shows; `None` when it is out of the view.
    bounds: Option<crate::IntRect>,
}

/// Where the links of a text go.
struct LinkFrame {
    origin: PointF,
    view: RectF,
    first: u64,
    z: i32,
    focus_base: usize,
    k: f32,
    focus: Option<WidgetId>,
}

/// The hit regions and focus rings of the links of `text`, clipped to the view.
fn place_links(
    items: &mut Vec<DrawItem>,
    hits: &mut Vec<HitRegion>,
    text: &RichText,
    frame: &LinkFrame,
) -> Vec<PlacedLink> {
    let k = frame.k;
    let mut placed = Vec::new();
    for (index, link) in text.links.iter().enumerate().take(ids::MAX_ITEMS) {
        let id = WidgetId(frame.first + index as u64);
        let focus = u32::try_from(frame.focus_base + index).ok();
        let mut bounds = None;
        for rect in &link.rects {
            let rect = RectF::new(
                frame.origin.x + rect.x,
                frame.origin.y + rect.y,
                rect.width,
                rect.height,
            );
            let Some(seen) = intersect(rect, frame.view) else {
                continue;
            };
            bounds.get_or_insert(seen.round_out());
            hits.push(hit(id, seen, frame.z, focus));
            if frame.focus == Some(id) {
                items.push(DrawItem::Stroke {
                    shape: round_rect(inset(rect, -2.0 * k), 2.0 * k),
                    stroke: Stroke::new(2.0 * k, Paint::Solid(ink::RUST)),
                });
            }
        }
        let (top, bottom) = link.span();
        placed.push(PlacedLink {
            id,
            place: LinkPlace {
                id,
                button: link.button,
                top,
                bottom,
                in_note: false,
            },
            bounds,
        });
    }
    placed
}

fn intersect(a: RectF, b: RectF) -> Option<RectF> {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    (right > left && bottom > top).then(|| RectF::new(left, top, right - left, bottom - top))
}

/// One label node for each paragraph, with the link nodes of the paragraph as children.
fn paragraph_nodes(
    paragraphs: &[Vec<HelpPart>],
    links: &[PlacedLink],
    first: u64,
) -> Vec<A11yNode> {
    let mut links = links.iter();
    paragraphs
        .iter()
        .take(ids::MAX_ITEMS)
        .enumerate()
        .map(|(index, parts)| {
            let mut words = String::new();
            let mut children = Vec::new();
            for part in parts {
                match part {
                    HelpPart::Text(text) => words.push_str(text),
                    HelpPart::LineBreak => words.push(' '),
                    HelpPart::Picture(_) => {}
                    HelpPart::Link { text, topic, .. } => {
                        words.push_str(text);
                        if topic.is_some()
                            && let Some(link) = links.next()
                        {
                            let mut node = A11yNode::new(link.id, A11yRole::Link)
                                .with_name(text.split_whitespace().collect::<Vec<_>>().join(" "));
                            node.bounds = link.bounds;
                            children.push(node);
                        }
                    }
                }
            }
            let name = words.split_whitespace().collect::<Vec<_>>().join(" ");
            A11yNode::new(WidgetId(first + index as u64), A11yRole::Label)
                .with_name(name)
                .with_children(children)
        })
        .collect()
}

/// Gives the node `id` (in the tree of `node`) the name `name`.
fn rename(node: &mut A11yNode, id: WidgetId, name: &str) -> bool {
    if node.id == id {
        node.name = Some(name.to_owned());
        return true;
    }
    node.children
        .iter_mut()
        .any(|child| rename(child, id, name))
}

/// ✕ as two lines of `half` device px from the center.
fn cross(center: PointF, half: f32, k: f32) -> DrawItem {
    DrawItem::Stroke {
        shape: Shape::Path(vec![
            PathCmd::MoveTo(PointF::new(center.x - half, center.y - half)),
            PathCmd::LineTo(PointF::new(center.x + half, center.y + half)),
            PathCmd::MoveTo(PointF::new(center.x + half, center.y - half)),
            PathCmd::LineTo(PointF::new(center.x - half, center.y + half)),
        ]),
        stroke: Stroke {
            cap: LineCap::Round,
            ..Stroke::new(1.8 * k, Paint::Solid(text_color::LIGHT))
        },
    }
}

/// The label of the previous and next buttons: room for the arrow that [`arrow`] draws (the
/// fonts of the UI have no ◀ and ▶).
const ARROW_ROOM: &str = "   ";

fn find_node(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_node(child, id))
}

/// ◀ (or ▶) in the middle of `bounds`, 10 × 10 CSS px; dim when the button is off.
#[expect(clippy::cast_precision_loss, reason = "screen coordinates fit in f32")]
fn arrow(bounds: crate::IntRect, left: bool, enabled: bool, k: f32) -> DrawItem {
    let center = PointF::new(
        bounds.x as f32 + bounds.width as f32 / 2.0,
        bounds.y as f32 + bounds.height as f32 / 2.0,
    );
    let half = 5.0 * k;
    let (tip, back) = if left {
        (center.x - half, center.x + half * 0.8)
    } else {
        (center.x + half, center.x - half * 0.8)
    };
    let color = if enabled {
        text_color::LIGHT
    } else {
        rgba(0xF2, 0xE8, 0xD5, 0.45)
    };
    DrawItem::Fill {
        shape: Shape::Polygon(vec![
            PointF::new(tip, center.y),
            PointF::new(back, center.y - half),
            PointF::new(back, center.y + half),
        ]),
        paint: Paint::Solid(color),
    }
}
