//! The warm-up of Options and of the dialogs that open from it (`Ui::warm_dialog`), as
//! `Ui::warm_pause` does for the pause menu: before, each took 60 to 200 ms to open on the
//! Apple TV HD. A dialog warms again when what it shows at its opening changed.

use std::sync::Arc;
use std::time::Duration;

use super::modal::{PREPARE_ROUNDS, PrepareNotes, Preparer, SceneKey};
use super::{HostRequest, Ui};
use crate::dialogs::dialog_placement;
use crate::hud::HudPainter;
use crate::input::detect::InputKind;
use crate::layout::{Layout, LayoutKind};
use crate::saves::SaveRow;
use crate::screens::about::{AboutScreen, AboutView};
use crate::screens::dialog_view::{self, save_list};
use crate::screens::options_view;
use crate::screens::sheet::SheetCtx;
use crate::screens::{DialogId, ScreenId};
use crate::{DrawItem, IntRect, Part};
use da_frontend::Play;

/// The dialogs that warm up after the journal, the likely first.
pub(super) const AFTER_JOURNAL: [ScreenId; 4] = [
    ScreenId::Dialog(DialogId::NewGame),
    ScreenId::Dialog(DialogId::OpenGame),
    ScreenId::Dialog(DialogId::SaveGame),
    ScreenId::Dialog(DialogId::About),
];

/// The time that Options rests before the picture under its next dialog is drawn: the GPU
/// takes about 45 ms for it on the Apple TV HD, and nothing moves then.
const REST: Duration = Duration::from_millis(200);

/// The last state of Options (`Modal::pages`), since when it shows, and whether the picture
/// under a dialog over it is drawn (`Ui::warm_under_dialog`).
#[derive(Debug, Default)]
pub(super) struct OptionsRest {
    pages: u64,
    since: Duration,
    drawn: bool,
}

impl OptionsRest {
    /// Options rests and the picture under a dialog is drawn: the dialogs whose content
    /// changed (the pause of the game writes an autosave) can warm up again.
    pub const fn is_over(&self) -> bool {
        self.drawn
    }
}

/// What a frame has of the warm-up of a dialog.
pub(super) enum WarmUp {
    /// Its content or the shapes of its texts are not ready yet.
    Waits,
    Draws(Vec<Part>),
    Done,
}

/// What a dialog shows that can change between two openings.
#[derive(Clone, Debug, PartialEq)]
enum Content {
    Fixed,
    Seed(u64),
    Saves(Arc<Vec<SaveRow>>),
}

#[derive(Debug)]
struct Warmed {
    screen: ScreenId,
    key: SceneKey,
    content: Content,
    /// The next round of its text step; `None` at the end of the warm-up.
    round: Option<usize>,
    /// The items of its kept picture (`Ui::keep_pictures`).
    picture: Vec<DrawItem>,
}

#[derive(Debug, Default)]
pub(super) struct WarmDialogs(Vec<Warmed>);

impl WarmDialogs {
    /// `items` (with no blur) are a dialog as its warm-up drew it.
    pub fn shows(&self, items: &[DrawItem]) -> bool {
        !items.is_empty() && self.0.iter().any(|warmed| warmed.picture == items)
    }

    fn round(&self, screen: ScreenId, key: SceneKey, content: &Content) -> Option<usize> {
        self.0
            .iter()
            .find(|warmed| warmed.screen == screen)
            .filter(|warmed| warmed.key == key && warmed.content == *content)
            .map_or(Some(0), |warmed| warmed.round)
    }

    fn set(&mut self, warmed: Warmed) {
        self.0.retain(|other| other.screen != warmed.screen);
        self.0.push(warmed);
    }
}

impl Ui {
    /// A step of the warm-up of `screen`, in a frame with no screen or over Options. The first steps have its
    /// texts shaped away from this thread, as `Self::prepare_step` does for the journal.
    pub(super) fn warm_dialog(
        &mut self,
        screen: ScreenId,
        play: &Play,
        layout: &Layout,
        scene: SceneKey,
        time: Duration,
        requests: &mut Vec<HostRequest>,
    ) -> WarmUp {
        // The game cannot save during a speech bubble or a zone change, and these dialogs show
        // that: their warm-up is for the state that lasts.
        let shows_can_save = matches!(
            screen,
            ScreenId::Dialog(DialogId::NewGame | DialogId::SaveGame)
        );
        let over_options = self.screens() == [ScreenId::Options] && screen != ScreenId::Options;
        if !(self.screens().is_empty() || over_options)
            || (shows_can_save && !play.can_save_world())
        {
            return WarmUp::Done;
        }
        let Some(content) = self.content_to_warm(screen, play, time) else {
            return WarmUp::Waits;
        };
        let Some(round) = self.modal.warm_dialogs.round(screen, scene, &content) else {
            return WarmUp::Done;
        };
        if round > 0 && self.painter.preparing() {
            return WarmUp::Waits;
        }
        let mut warmed = Warmed {
            screen,
            key: scene,
            content,
            round: None,
            picture: Vec::new(),
        };
        if round < PREPARE_ROUNDS {
            let notes = PrepareNotes::new();
            let _ = self.build_to_warm(screen, play, layout, scene, time, Some(&notes));
            if notes.sent.get() && notes.all.get() {
                warmed.round = Some(round + 1);
                self.modal.warm_dialogs.set(warmed);
                return WarmUp::Waits;
            }
        }
        let (part, pictures) = self.build_to_warm(screen, play, layout, scene, time, None);
        for id in pictures {
            if self.modal.dialogs.saves_mut().needs_upload_id(id) {
                requests.push(HostRequest::UploadSavePicture(id));
            }
        }
        let mut parts = vec![part];
        self.paint_screen(&mut parts[0], screen, layout);
        crate::focus_look::resolve(&mut parts, self.look_to_warm(layout));
        // A picture has the size of the scene: other screens can be much larger than the
        // one of the TV, and their devices draw the dialogs in time with no picture.
        if screen == ScreenId::Options || layout.kind == LayoutKind::TvRails {
            let items = &parts[0].items;
            warmed.picture = items[super::over_backdrop(items)..].to_vec();
        }
        self.modal.warm_dialogs.set(warmed);
        self.keep_pictures(&mut parts, false);
        WarmUp::Draws(parts)
    }

    /// Over Options with the focus look, the parts that a dialog blurs when it opens, and its
    /// blur: the lifted control of Options goes down then, so the last frame does not show
    /// them, and the renderer draws them before (`GpuRenderer::next_level`).
    pub(super) fn warm_under_dialog(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        time: Duration,
    ) -> Option<Vec<Part>> {
        self.focus_look?;
        let pages = self.modal.pages;
        let rest = &mut self.modal.options_rest;
        if rest.pages != pages || time < rest.since {
            *rest = OptionsRest {
                pages,
                since: time,
                drawn: false,
            };
        }
        if rest.drawn || time.saturating_sub(rest.since) < REST {
            return None;
        }
        rest.drawn = true;
        let (shown, state, ..) = self.previous.as_ref()?;
        let blur = shown
            .parts
            .iter()
            .position(|part| part.id == options_view::PART)?
            .checked_sub(1)?;
        let (back_prompt, second_prompt, _) = self.dialog_inputs(play, input);
        let ctx = SheetCtx {
            layout,
            painter: self.painter.as_ref(),
            placement: dialog_placement(Some(layout.options_popup)),
            focus: None,
            hover: None,
            continue_prompt: None,
            back_prompt,
            second_prompt,
            focus_look: None,
            hologram: self.is_hologram(ScreenId::Options, layout),
        };
        let mut page = self.modal.options.clone();
        let mut options = self.options_out(play, &mut page, &ctx, Some(state)).part;
        self.paint_screen(&mut options, ScreenId::Options, layout);
        let mut parts = shown.parts[..blur].to_vec();
        parts.push(options);
        super::split_backdrops(&mut parts);
        // The blur of a dialog is the blur of Options, at the next place.
        let mut over = shown.parts[blur].clone();
        over.id.0 += 1;
        parts.push(over);
        Some(parts)
    }

    /// The content that `screen` opens with, or `None` while a step of this frame makes it.
    fn content_to_warm(
        &mut self,
        screen: ScreenId,
        play: &Play,
        time: Duration,
    ) -> Option<Content> {
        let dialogs = &mut self.modal.dialogs;
        match screen {
            ScreenId::Dialog(DialogId::NewGame) => {
                dialogs.prepare_seed(play, time).map(Content::Seed)
            }
            ScreenId::Dialog(DialogId::OpenGame | DialogId::SaveGame) => {
                let saves = dialogs.saves();
                let ready = saves.next_missing().is_none();
                ready.then(|| Content::Saves(saves.shared_rows()))
            }
            ScreenId::Dialog(DialogId::About) if dialogs.notices().is_empty() => {
                dialogs.show(play, DialogId::About, time);
                None
            }
            _ => Some(Content::Fixed),
        }
    }

    /// `screen` as it opens, and the ids of its save thumbnails. With `notes`, the build only
    /// prepares its texts.
    fn build_to_warm(
        &mut self,
        screen: ScreenId,
        play: &Play,
        layout: &Layout,
        scene: SceneKey,
        time: Duration,
        notes: Option<&PrepareNotes>,
    ) -> (Part, Vec<u32>) {
        let mut about = std::mem::take(&mut self.modal.about);
        about.reset();
        let built = self.build_with(screen, play, layout, scene, time, notes, &mut about);
        self.modal.about = about;
        built
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the state of a build, for one caller"
    )]
    fn build_with(
        &self,
        screen: ScreenId,
        play: &Play,
        layout: &Layout,
        ((width, height), input): SceneKey,
        time: Duration,
        notes: Option<&PrepareNotes>,
        about: &mut AboutScreen,
    ) -> (Part, Vec<u32>) {
        let preparer = notes.map(|notes| Preparer {
            painter: self.painter.as_ref(),
            notes,
        });
        let painter: &dyn HudPainter = match &preparer {
            Some(preparer) => preparer,
            None => self.painter.as_ref(),
        };
        let (back_prompt, second_prompt, extras) = self.dialog_inputs(play, input);
        let mut ctx = SheetCtx {
            layout,
            painter,
            placement: dialog_placement(Some(layout.options_popup)),
            focus: None,
            hover: None,
            continue_prompt: None,
            back_prompt,
            second_prompt,
            focus_look: self.look_to_warm(layout),
            hologram: self.is_hologram(screen, layout),
        };
        let dialog = match screen {
            ScreenId::Dialog(DialogId::About) => {
                let notices = self.modal.dialogs.notices();
                let view = AboutView {
                    sheet: &ctx,
                    notices,
                };
                return (about.build(&view).part, Vec::new());
            }
            ScreenId::Dialog(dialog) => dialog,
            ScreenId::Options | ScreenId::Journal => {
                let mut page = self.modal.options.clone();
                page.reset();
                let state = self.previous.as_ref().map(|(_, state, ..)| state);
                return (
                    self.options_out(play, &mut page, &ctx, state).part,
                    Vec::new(),
                );
            }
        };
        let mut dialogs = self.modal.dialogs.clone();
        dialogs.show(play, dialog, time);
        let mut sheet = dialog_view::build(&ctx, &dialogs, dialog, &extras).unwrap_or_default();
        if matches!(input, InputKind::Keyboard | InputKind::Gamepad) && sheet.primary.is_some() {
            ctx.focus = sheet.primary;
            if let Some(row) = ctx.focus.and_then(save_list::row_of) {
                let saving = dialogs.saves().saving();
                dialogs.saves_mut().select(row, saving);
            }
            sheet = dialog_view::build(&ctx, &dialogs, dialog, &extras).unwrap_or_default();
        }
        let part = Part {
            id: super::modal::PAUSE_PART,
            bounds: IntRect::new(0, 0, width, height),
            items: sheet.items,
        };
        (part, sheet.pictures)
    }
}
