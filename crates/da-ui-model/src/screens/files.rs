//! The screen that asks for the files of the original game (design B of the files screen, as
//! `apple/macOS/FilesView.swift` and `web/app/files-screen.js`): a drop place with the buttons
//! of the file boxes, a checklist of the files that the player gave, and Play.
//!
//! The screen has no game yet, so it is not a screen of [`crate::ui::Ui`]: a host shows it in
//! a small window of its own. Call [`FilesScreen::build`] for the scene (its height is the
//! height of the content), and [`FilesScreen::event`] for each input.

use crate::hud::HudPainter;
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, focus_ring, round_rect};
use crate::hud::too_small::wrap_words;
use crate::input::{InputEvent, PointerButton, PointerPhase};
use crate::layout::{Viewport, compute_layout};
use crate::theme::{FontRole, done, gold, ink, panel, rgba, text as text_color};
use crate::{
    Dash, DrawItem, FontFamily, IntRect, Layer, LineCap, LineJoin, Paint, Part, PartId, PathCmd,
    PointF, RectF, Rgba, Scene, Shape, Stroke,
};

pub const PART: PartId = PartId(270);

/// The width of the screen, in CSS px.
pub const WIDTH: f32 = 640.0;
const SIDE: f32 = 28.0;
const TOP: f32 = 24.0;
const GAP: f32 = 18.0;
const COLUMN_GAP: f32 = 20.0;
const ROW: f32 = 39.0;
const BUTTON: f32 = 48.0;
const BUTTON_TEXT: f32 = 16.0;
const DISABLED_OPACITY: u8 = 115;

/// The files that the player gave until now: the names of the game data, the program and the
/// help, and the counts of the sounds and the music.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub data: Option<String>,
    pub program: Option<String>,
    pub sounds: usize,
    pub music: usize,
    pub help: Option<String>,
}

impl Given {
    /// The game can start: both needed files are there.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.data.is_some() && self.program.is_some()
    }
}

/// A button of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesAction {
    ChooseFolder,
    ChooseFiles,
    /// Quit, or Cancel when the player changes the files ([`FilesScreen::change`]).
    Quit,
    Play,
}

impl FilesAction {
    const ALL: [Self; 4] = [
        Self::ChooseFolder,
        Self::ChooseFiles,
        Self::Quit,
        Self::Play,
    ];
}

/// The state of a row of the checklist.
#[derive(Clone, Copy)]
enum RowState<'a> {
    File(&'a str),
    Count(usize),
    Needed,
    Optional,
}

impl<'a> RowState<'a> {
    fn file(name: Option<&'a String>, missing: Self) -> Self {
        name.map_or(missing, |name| Self::File(name))
    }

    const fn count(files: usize) -> Self {
        match files {
            0 => Self::Optional,
            files => Self::Count(files),
        }
    }

    fn words(self) -> String {
        match self {
            Self::File(name) => name.to_owned(),
            Self::Count(files) => da_i18n::text_with(
                "apple-files-found",
                &[("count", files.to_string().as_str().into())],
            ),
            Self::Needed => da_i18n::text("apple-files-needed").to_owned(),
            Self::Optional => da_i18n::text("apple-files-optional").to_owned(),
        }
    }
}

/// The height of the rows of the checklist, with their dividers, in CSS px.
pub(crate) const CHECKLIST_HEIGHT: f32 = 5.0 * ROW + 4.0;

/// A row of the checklist for the accessibility tree.
pub(crate) struct ChecklistRow {
    pub name: String,
    pub bounds: RectF,
}

/// The checklist of `given` from the top left corner of `area` (CSS px), as wide as `area`:
/// the rows of this screen and of the Game files window.
pub(crate) fn checklist(
    ctx: &Ctx<'_>,
    given: &Given,
    area: RectF,
) -> (Vec<DrawItem>, Vec<ChecklistRow>) {
    let states = [
        (
            "apple-files-data",
            RowState::file(given.data.as_ref(), RowState::Needed),
        ),
        (
            "apple-files-program",
            RowState::file(given.program.as_ref(), RowState::Needed),
        ),
        ("apple-files-sounds", RowState::count(given.sounds)),
        ("apple-files-music", RowState::count(given.music)),
        (
            "apple-files-help",
            RowState::file(given.help.as_ref(), RowState::Optional),
        ),
    ];
    let mut draw = Drawing {
        ctx,
        items: Vec::new(),
    };
    let mut rows = Vec::with_capacity(states.len());
    let mut y = area.y;
    for (index, (name, state)) in states.into_iter().enumerate() {
        if index > 0 {
            draw.divider(area.x, y, area.width);
            y += 1.0;
        }
        let name = da_i18n::text(name);
        let rect = RectF::new(area.x, y, area.width, ROW);
        draw.row(name, state, rect);
        rows.push(ChecklistRow {
            name: format!("{name}: {}", state.words()),
            bounds: draw.device(rect),
        });
        y += ROW;
    }
    (draw.items, rows)
}

#[derive(Debug, Default)]
pub struct FilesScreen {
    pub given: Given,
    pub error: Option<String>,
    /// The game runs with other files, and the player gives a new set: Cancel goes back.
    pub change: bool,
    /// The player holds files over the window.
    pub dragging: bool,
    focus: Option<FilesAction>,
    pressed: Option<FilesAction>,
    buttons: Vec<(FilesAction, RectF)>,
    /// The pressed buttons of the gamepads, as one set ([`pad_buttons`]).
    pad: [bool; 7],
}

/// Confirm, then up, down, left and right of the direction pad, then Start and Back, in the
/// W3C order of the buttons.
const PAD_BUTTONS: [usize; 7] = [0, 12, 13, 14, 15, 9, 1];

impl FilesScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The button at a point in device px of the last scene, if it can be pressed.
    #[must_use]
    pub fn button_at(&self, x: f32, y: f32) -> Option<FilesAction> {
        self.buttons
            .iter()
            .find(|(_, rect)| rect.contains(PointF::new(x, y)))
            .map(|&(action, _)| action)
            .filter(|&action| self.enabled(action))
    }

    fn enabled(&self, action: FilesAction) -> bool {
        action != FilesAction::Play || self.given.ready()
    }

    /// The next step of the player: Enter does it when no button has the focus.
    const fn next_step(&self) -> FilesAction {
        if self.given.ready() {
            FilesAction::Play
        } else {
            FilesAction::ChooseFolder
        }
    }

    /// The button that the input pressed.
    pub fn event(&mut self, event: &InputEvent) -> Option<FilesAction> {
        match event {
            InputEvent::Pointer {
                phase,
                x,
                y,
                button,
                ..
            } => self.pointer(*phase, *button, *x, *y),
            InputEvent::Key {
                code,
                down: true,
                repeat,
                mods,
                ..
            } => match code.as_str() {
                "Tab" => {
                    self.move_focus(!mods.shift);
                    None
                }
                "ArrowDown" | "ArrowRight" => {
                    self.move_focus(true);
                    None
                }
                "ArrowUp" | "ArrowLeft" => {
                    self.move_focus(false);
                    None
                }
                "Escape" if self.change => Some(FilesAction::Quit),
                "Enter" | "NumpadEnter" | "Space" if !repeat => Some(self.confirm()),
                _ => None,
            },
            InputEvent::Gamepad { buttons, .. } => self.gamepad(buttons),
            _ => None,
        }
    }

    fn pointer(
        &mut self,
        phase: PointerPhase,
        button: PointerButton,
        x: f32,
        y: f32,
    ) -> Option<FilesAction> {
        match phase {
            PointerPhase::Down if button == PointerButton::Primary => {
                self.pressed = self.button_at(x, y);
                self.focus = None;
                None
            }
            PointerPhase::Up if button == PointerButton::Primary => {
                let pressed = self.pressed.take()?;
                (self.button_at(x, y) == Some(pressed)).then_some(pressed)
            }
            PointerPhase::Cancel => {
                self.pressed = None;
                None
            }
            _ => None,
        }
    }

    fn gamepad(&mut self, buttons: &[f32]) -> Option<FilesAction> {
        let now = PAD_BUTTONS.map(|place| buttons.get(place).is_some_and(|value| *value > 0.5));
        let before = std::mem::replace(&mut self.pad, now);
        let pressed = |place: usize| now[place] && !before[place];
        if pressed(0) || pressed(5) {
            return Some(self.confirm());
        }
        if pressed(6) && self.change {
            return Some(FilesAction::Quit);
        }
        if pressed(1) || pressed(3) {
            self.move_focus(false);
        } else if pressed(2) || pressed(4) {
            self.move_focus(true);
        }
        None
    }

    fn confirm(&self) -> FilesAction {
        self.focus
            .filter(|&action| self.enabled(action))
            .unwrap_or_else(|| self.next_step())
    }

    fn move_focus(&mut self, forward: bool) {
        let mut order: Vec<_> = FilesAction::ALL
            .into_iter()
            .filter(|&action| self.enabled(action))
            .collect();
        if !forward {
            order.reverse();
        }
        let place = self
            .focus
            .and_then(|focus| order.iter().position(|&action| action == focus));
        self.focus = Some(match place {
            Some(place) => order[(place + 1) % order.len()],
            None if forward => self.next_step(),
            None => order[0],
        });
    }

    /// The scene, [`WIDTH`] CSS px wide, for `dpr` device px in each CSS px.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the size of a small window"
    )]
    pub fn build(&mut self, dpr: f64, painter: &dyn HudPainter) -> Scene {
        // The context needs a layout, but this screen uses none of its regions.
        let layout = compute_layout(Viewport::new(f64::from(WIDTH), f64::from(WIDTH), dpr));
        let mut ctx = Ctx::new(&layout, painter);
        ctx.s = dpr as f32;
        self.buttons.clear();
        let mut draw = Drawing {
            ctx: &ctx,
            items: Vec::new(),
        };
        let inner = WIDTH - 2.0 * SIDE;

        let (title, intro) = if self.change {
            ("apple-files-change-title", "apple-files-change-intro")
        } else {
            ("apple-files-title", "apple-files-intro-computer")
        };
        let mut y = TOP;
        let title = draw.words(da_i18n::text(title), FontRole::Title, 22.0, gold::LIGHT);
        draw.line(title, SIDE, y);
        y += 22.0 * LINE_HEIGHT_EM + 6.0;
        y = draw.paragraph(
            da_i18n::text(intro),
            16.0,
            text_color::MUTED,
            RectF::new(SIDE, y, inner, 0.0),
            false,
        ) + GAP;

        let column = (inner - COLUMN_GAP) / 2.0;
        let body = y;
        let list_end = self.list(&mut draw, SIDE + column + COLUMN_GAP, body, column);
        let place = RectF::new(SIDE, body, column, list_end - body);
        self.drop_place(&mut draw, place);
        y = list_end + GAP;

        let row_end = self.bottom_row(&mut draw, y, inner);
        let height = (draw.ctx.px(row_end + TOP)).ceil() as u32;
        let width = draw.ctx.px(WIDTH).round() as u32;
        let bounds = IntRect::new(0, 0, width, height);
        let mut items = vec![DrawItem::FillRect {
            rect: bounds,
            color: panel::P0,
        }];
        items.append(&mut draw.items);
        Scene {
            parts: vec![Part {
                id: PART,
                bounds,
                items,
            }],
            ..Scene::new(width, height)
        }
    }

    /// The checklist. Gives its end.
    fn list(&self, draw: &mut Drawing<'_>, x: f32, top: f32, width: f32) -> f32 {
        let (mut rows, _) = checklist(draw.ctx, &self.given, RectF::new(x, top, width, 0.0));
        draw.items.append(&mut rows);
        draw.paragraph(
            da_i18n::text("apple-files-optional-note"),
            14.0,
            text_color::MUTED,
            RectF::new(x, top + CHECKLIST_HEIGHT + 10.0, width, 0.0),
            false,
        )
    }

    fn drop_place(&mut self, draw: &mut Drawing<'_>, rect: RectF) {
        let (fill, edge_color) = if self.dragging {
            (
                rgba(gold::GOLD.r, gold::GOLD.g, gold::GOLD.b, 0.1),
                gold::GOLD,
            )
        } else {
            (panel::P1, panel::LINE_DASHED)
        };
        let device = draw.device(rect);
        let edge = draw.ctx.px(1.0);
        draw.items.push(DrawItem::Fill {
            shape: round_rect(device, draw.ctx.px(14.0)),
            paint: Paint::Solid(fill),
        });
        draw.items.push(DrawItem::Stroke {
            shape: round_rect(crate::hud::draw::inset(device, edge), draw.ctx.px(13.0)),
            stroke: Stroke {
                dash: Some(Dash {
                    on: draw.ctx.px(8.0),
                    off: draw.ctx.px(6.0),
                    offset: 0.0,
                }),
                ..Stroke::new(draw.ctx.px(2.0), Paint::Solid(edge_color))
            },
        });

        let inner = RectF::new(rect.x + 14.0, 0.0, rect.width - 28.0, 0.0);
        let parts = [
            (da_i18n::text("web-files-drop"), 17.0, text_color::LIGHT),
            (
                da_i18n::text("web-files-drop-hint-window"),
                15.0,
                text_color::MUTED,
            ),
        ];
        let icon = 40.0;
        let words: f32 = parts
            .iter()
            .map(|&(words, size, _)| draw.paragraph_height(words, size, inner.width) + 8.0)
            .sum();
        let link = 15.0 * LINE_HEIGHT_EM;
        let height = icon + 8.0 + words + 4.0 + BUTTON + 10.0 + link;
        let mut y = rect.y + ((rect.height - height) / 2.0).max(8.0);
        let middle = rect.x + rect.width / 2.0;
        draw.folder(middle - 24.0, y);
        y += icon + 8.0;
        for (words, size, color) in parts {
            y = draw.paragraph(words, size, color, RectF { y, ..inner }, true) + 8.0;
        }
        y += 4.0;
        let label = da_i18n::text("web-files-choose-folder");
        let width = draw.button_width(label, true).min(inner.width);
        self.button(
            draw,
            FilesAction::ChooseFolder,
            label,
            RectF::new(middle - width / 2.0, y, width, BUTTON),
        );
        y += BUTTON + 10.0;

        let words = draw.words(
            da_i18n::text("web-files-choose-files"),
            FontRole::Ui,
            15.0,
            gold::GOLD,
        );
        let width = draw.ctx.text_width(&words) / draw.ctx.s;
        let area = RectF::new(middle - width / 2.0, y, width, link);
        draw.line(words, area.x, area.y);
        let underline = draw.device(RectF::new(area.x, area.y + link - 2.0, width, 1.0));
        draw.items.push(DrawItem::Fill {
            shape: Shape::Rect(underline),
            paint: Paint::Solid(gold::GOLD),
        });
        self.add_button(draw, FilesAction::ChooseFiles, area, 4.0);
    }

    /// The error, Quit and Play. Gives the end of the row.
    fn bottom_row(&mut self, draw: &mut Drawing<'_>, y: f32, width: f32) -> f32 {
        let play = da_i18n::text("apple-files-play");
        let quit = da_i18n::text(if self.change {
            "apple-files-cancel"
        } else {
            "apple-files-quit"
        });
        let play_w = draw.button_width(play, true);
        let quit_w = draw.button_width(quit, false);
        let room = width - play_w - quit_w - 2.0 * 10.0;
        let text_h = self
            .error
            .as_ref()
            .map_or(0.0, |error| draw.paragraph_height(error, 14.0, room));
        let height = BUTTON.max(text_h);
        if let Some(error) = &self.error {
            let top = y + (height - text_h) / 2.0;
            let area = RectF::new(SIDE, top, room, 0.0);
            draw.paragraph(error, 14.0, ink::NO_ENTRY, area, false);
        }
        let top = y + (height - BUTTON) / 2.0;
        let play_x = SIDE + width - play_w;
        self.button(
            draw,
            FilesAction::Quit,
            quit,
            RectF::new(play_x - 10.0 - quit_w, top, quit_w, BUTTON),
        );
        self.button(
            draw,
            FilesAction::Play,
            play,
            RectF::new(play_x, top, play_w, BUTTON),
        );
        y + height
    }

    fn button(&mut self, draw: &mut Drawing<'_>, action: FilesAction, label: &str, rect: RectF) {
        let disabled = !self.enabled(action);
        if disabled {
            draw.items.push(DrawItem::PushLayer(Layer {
                opacity: DISABLED_OPACITY,
                filter: None,
                cache: None,
                transform: None,
                fade: None,
            }));
        }
        draw.button(label, action != FilesAction::Quit, rect);
        if disabled {
            draw.items.push(DrawItem::PopLayer);
        }
        self.add_button(draw, action, rect, 12.0);
    }

    fn add_button(
        &mut self,
        draw: &mut Drawing<'_>,
        action: FilesAction,
        rect: RectF,
        radius: f32,
    ) {
        let rect = draw.device(rect);
        if self.focus == Some(action) {
            // A light ring: the main buttons are gold.
            let mut ring = focus_ring(draw.ctx, rect, draw.ctx.px(radius));
            if let DrawItem::Stroke { stroke, .. } = &mut ring {
                stroke.paint = Paint::Solid(text_color::LIGHT);
            }
            draw.items.push(ring);
        }
        self.buttons.push((action, rect));
    }
}

/// The items of one frame. All sizes of its functions are in CSS px.
struct Drawing<'a> {
    ctx: &'a Ctx<'a>,
    items: Vec<DrawItem>,
}

impl Drawing<'_> {
    fn device(&self, rect: RectF) -> RectF {
        let px = |css| self.ctx.px(css);
        RectF::new(px(rect.x), px(rect.y), px(rect.width), px(rect.height))
    }

    fn words<'w>(&self, words: &'w str, role: FontRole, size: f32, color: Rgba) -> Text<'w> {
        Text::new(self.ctx, words, role, size, color)
    }

    /// One line with the top left corner of its box at (`x`, `y`).
    fn line(&mut self, text: Text<'_>, x: f32, y: f32) {
        let middle = self.ctx.px(y) + text.style.size_px * LINE_HEIGHT_EM / 2.0;
        let item = self.ctx.text(self.ctx.px(x), middle, text);
        self.items.push(item);
    }

    fn lines(&self, words: &str, size: f32, width: f32) -> Vec<String> {
        let style = self.ctx.style(FontRole::Ui, size);
        wrap_words(self.ctx.painter, words, &style, self.ctx.px(width))
    }

    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    fn paragraph_height(&self, words: &str, size: f32, width: f32) -> f32 {
        self.lines(words, size, width).len() as f32 * size * LINE_HEIGHT_EM
    }

    /// The lines of `words` in the width of `area`, from its top. Gives their end.
    fn paragraph(
        &mut self,
        words: &str,
        size: f32,
        color: Rgba,
        area: RectF,
        centered: bool,
    ) -> f32 {
        let mut y = area.y;
        for line in self.lines(words, size, area.width) {
            let text = self
                .words(&line, FontRole::Ui, size, color)
                .max(self.ctx.px(area.width));
            let x = if centered {
                area.x + (area.width - self.ctx.text_width(&text) / self.ctx.s) / 2.0
            } else {
                area.x
            };
            self.line(text, x, y);
            y += size * LINE_HEIGHT_EM;
        }
        y
    }

    fn divider(&mut self, x: f32, y: f32, width: f32) {
        let mut rect = self.device(RectF::new(x, y, width, 1.0));
        rect.y = rect.y.round();
        rect.height = rect.height.round().max(1.0);
        self.items.push(DrawItem::FillRect {
            rect: rect.round_out(),
            color: panel::LINE,
        });
    }

    /// A row of the checklist: a mark, the name, and the state at the right.
    fn row(&mut self, name: &str, state: RowState<'_>, rect: RectF) {
        let needed = matches!(state, RowState::Needed);
        let found = matches!(state, RowState::File(_) | RowState::Count(_));
        let mark = if found {
            done::LINE
        } else if needed {
            gold::LIGHT
        } else {
            panel::LINE_DASHED
        };
        let middle = rect.y + rect.height / 2.0;
        self.mark(found, mark, rect.x + 4.0, middle - 9.0);
        let end = rect.x + rect.width - 4.0;
        let words = state.words();
        let start = match state {
            RowState::Needed => self.badge(&words, end, middle),
            RowState::File(_) => {
                let mut value = self.words(&words, FontRole::Ui, 13.0, done::TEXT);
                value.style.family = FontFamily::Mono;
                self.value(value, end, middle)
            }
            RowState::Count(_) | RowState::Optional => {
                let value = self.words(&words, FontRole::Ui, 15.0, text_color::MUTED);
                self.value(value, end, middle)
            }
        };
        let x = rect.x + 4.0 + 18.0 + 10.0;
        let mut text = self
            .words(name, FontRole::Ui, 16.0, text_color::LIGHT)
            .max(self.ctx.px(start - 10.0 - x));
        if needed {
            text.style.weight = 600;
        }
        self.line(text, x, middle - 16.0 * LINE_HEIGHT_EM / 2.0);
    }

    /// A text that ends at `end`. Gives its start.
    fn value(&mut self, text: Text<'_>, end: f32, middle: f32) -> f32 {
        let start = end - self.ctx.text_width(&text) / self.ctx.s;
        let item = self.ctx.text(self.ctx.px(start), self.ctx.px(middle), text);
        self.items.push(item);
        start
    }

    /// NEEDED: dark capitals on light gold. Gives its start.
    fn badge(&mut self, words: &str, end: f32, middle: f32) -> f32 {
        let mut text = self.words(words, FontRole::Button, 11.0, panel::P0);
        text.style.weight = 700;
        let width = self.ctx.text_width(&text) / self.ctx.s + 2.0 * 7.0;
        let rect = self.device(RectF::new(end - width, middle - 9.0, width, 18.0));
        self.items.push(DrawItem::Fill {
            shape: round_rect(rect, self.ctx.px(4.0)),
            paint: Paint::Solid(gold::LIGHT),
        });
        let start = self.ctx.px(end - width + 7.0);
        let item = self.ctx.text(start, self.ctx.px(middle), text);
        self.items.push(item);
        end - width
    }

    /// A circle of 18 px with a check mark, or of dashes.
    fn mark(&mut self, found: bool, color: Rgba, x: f32, y: f32) {
        let stroke = Stroke {
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..Stroke::new(self.ctx.px(1.5), Paint::Solid(color))
        };
        let circle = self.device(RectF::new(x + 1.0, y + 1.0, 16.0, 16.0));
        self.items.push(DrawItem::Stroke {
            shape: Shape::Ellipse(circle),
            stroke: Stroke {
                // The circle has a length of 16 π: 12 dashes of 4.19.
                dash: (!found).then(|| Dash {
                    on: self.ctx.px(1.6),
                    off: self.ctx.px(2.59),
                    offset: 0.0,
                }),
                ..stroke.clone()
            },
        });
        if found {
            let shape = self.path(x, y, &[&[(5.5, 9.3), (8.0, 11.8), (12.5, 6.5)]]);
            self.items.push(DrawItem::Stroke { shape, stroke });
        }
    }

    /// A folder with a plus, 48 × 40 px.
    fn folder(&mut self, x: f32, y: f32) {
        let shape = self.path(
            x,
            y,
            &[
                &[
                    (4.0, 35.0),
                    (4.0, 6.0),
                    (17.0, 6.0),
                    (21.5, 11.0),
                    (44.0, 11.0),
                    (44.0, 35.0),
                    (4.0, 35.0),
                    (4.0, 33.0),
                ],
                &[(24.0, 17.0), (24.0, 29.0)],
                &[(18.0, 23.0), (30.0, 23.0)],
            ],
        );
        self.items.push(DrawItem::Stroke {
            shape,
            stroke: Stroke {
                cap: LineCap::Round,
                join: LineJoin::Round,
                ..Stroke::new(self.ctx.px(2.2), Paint::Solid(gold::GOLD))
            },
        });
    }

    /// Open lines through points from (`x`, `y`).
    fn path(&self, x: f32, y: f32, lines: &[&[(f32, f32)]]) -> Shape {
        let point = |&(dx, dy): &(f32, f32)| PointF::new(self.ctx.px(x + dx), self.ctx.px(y + dy));
        Shape::Path(
            lines
                .iter()
                .flat_map(|line| {
                    line.iter().enumerate().map(|(index, at)| {
                        if index == 0 {
                            PathCmd::MoveTo(point(at))
                        } else {
                            PathCmd::LineTo(point(at))
                        }
                    })
                })
                .collect(),
        )
    }

    fn button_text<'w>(&self, label: &'w str, primary: bool) -> Text<'w> {
        let color = if primary {
            panel::P0
        } else {
            text_color::LIGHT
        };
        let mut text = self.words(label, FontRole::Button, BUTTON_TEXT, color);
        if primary {
            text.style.weight = 700;
        }
        text
    }

    fn button_width(&self, label: &str, primary: bool) -> f32 {
        self.ctx.text_width(&self.button_text(label, primary)) / self.ctx.s + 44.0
    }

    fn button(&mut self, label: &str, primary: bool, rect: RectF) {
        let device = self.device(rect);
        let (fill, border) = if primary {
            (gold::GOLD, None)
        } else {
            (panel::P0, Some((self.ctx.px(1.0), panel::LINE_STRONG)))
        };
        self.items
            .extend(boxed(device, self.ctx.px(12.0), Paint::Solid(fill), border));
        let text = self.button_text(label, primary).max(device.width);
        let x = device.x + ((device.width - self.ctx.text_width(&text)) / 2.0).max(0.0);
        let item = self.ctx.text(x, device.center().y, text);
        self.items.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::tests::FakePainter;
    use crate::input::{Mods, PointerButtons, PointerKind};

    fn ready() -> Given {
        Given {
            data: Some("desktop.daw".to_owned()),
            program: Some("deskadv.exe".to_owned()),
            ..Given::default()
        }
    }

    fn key(code: &str, shift: bool) -> InputEvent {
        InputEvent::Key {
            code: code.to_owned(),
            key: code.to_owned(),
            down: true,
            repeat: false,
            mods: Mods {
                shift,
                ..Mods::default()
            },
        }
    }

    fn click(screen: &mut FilesScreen, action: FilesAction) -> Option<FilesAction> {
        let (_, rect) = *screen
            .buttons
            .iter()
            .find(|(known, _)| *known == action)
            .expect("the button");
        let at = rect.center();
        let mut event = |phase| {
            screen.event(&InputEvent::Pointer {
                id: 1,
                kind: PointerKind::Mouse,
                phase,
                x: at.x,
                y: at.y,
                button: PointerButton::Primary,
                buttons: PointerButtons::default(),
            })
        };
        assert_eq!(event(PointerPhase::Down), None);
        event(PointerPhase::Up)
    }

    #[test]
    fn the_buttons_are_in_the_scene_and_play_waits_for_the_files() {
        for dpr in [1.0, 1.25, 2.0] {
            let mut screen = FilesScreen::new();
            let scene = screen.build(dpr, &FakePainter);
            scene.check().expect("a correct scene");
            for (action, rect) in &screen.buttons {
                let inside = rect.round_out().intersection(&scene.rect());
                assert_eq!(inside, Some(rect.round_out()), "{action:?} at {dpr}");
            }
            assert_eq!(
                click(&mut screen, FilesAction::ChooseFiles),
                Some(FilesAction::ChooseFiles)
            );
            assert_eq!(click(&mut screen, FilesAction::Play), None);
            screen.given = ready();
            assert_eq!(
                click(&mut screen, FilesAction::Play),
                Some(FilesAction::Play)
            );
        }
    }

    #[test]
    fn a_long_error_makes_the_screen_higher() {
        let mut screen = FilesScreen::new();
        let height = screen.build(1.0, &FakePainter).height;
        screen.error = Some("the file cannot be read ".repeat(12));
        assert!(screen.build(1.0, &FakePainter).height > height);
    }

    #[test]
    fn enter_does_the_next_step_and_tab_moves() {
        let mut screen = FilesScreen::new();
        let enter = key("Enter", false);
        assert_eq!(screen.event(&enter), Some(FilesAction::ChooseFolder));
        screen.event(&key("Tab", true));
        assert_eq!(
            screen.event(&enter),
            Some(FilesAction::Quit),
            "Play is not ready"
        );
        screen.event(&key("Tab", false));
        assert_eq!(screen.event(&enter), Some(FilesAction::ChooseFolder));
        let mut screen = FilesScreen::new();
        screen.given = ready();
        assert_eq!(screen.event(&enter), Some(FilesAction::Play));
    }

    #[test]
    fn a_gamepad_presses_once() {
        let pad = |pressed: &[usize]| InputEvent::Gamepad {
            index: 0,
            id: String::new(),
            buttons: (0..17)
                .map(|place| f32::from(u8::from(pressed.contains(&place))))
                .collect(),
            axes: Vec::new(),
        };
        let mut screen = FilesScreen::new();
        assert_eq!(screen.event(&pad(&[0])), Some(FilesAction::ChooseFolder));
        assert_eq!(screen.event(&pad(&[0])), None, "held");
        screen.event(&pad(&[13]));
        screen.event(&pad(&[]));
        screen.event(&pad(&[13]));
        assert_eq!(screen.event(&pad(&[0])), Some(FilesAction::ChooseFiles));
    }
}
