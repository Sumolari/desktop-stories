//! The screen stack in the UI (plan sections 6.3 and 7, rules R1 to R4): Options, the world
//! map, the dialogs and the pages (Help, About) open over the HUD, the game pauses while one
//! shows, and the top screen gets the input first.
//!
//! - Keys: Options takes all key events while it is on top; under another screen, a
//!   capture of Options still eats its key (rule R2, `OptionsPage::eats_key`). The map
//!   (`MapScreen::key`), a page (`HelpScreen::key`, `AboutScreen::key`) or a dialog
//!   ([`Dialogs::key`]; Tab, Shift+Tab and Enter move and click the focus) gets each key
//!   down first. A key that the top screen did not use goes through the bindings of the
//!   player in the context of the top screen ([`ScreenStack::ui_action`]): for example the
//!   map key closes the map. A key that a screen used does not go to the game: not its
//!   repeats and not its up.
//! - Gamepad: while Options is open, its capture sees each poll first and eats the control
//!   that it took (rule R2). Then the top screen: Options (directions, A, B, LB, RB), the
//!   map (`MapScreen::pad_down`, `pad_up`), a page (directions) and the dialogs (rule R1:
//!   Continue is gamepad A, Close is gamepad B, [`dialog_answer_for_chord`]). The core does
//!   not get a press that a screen used, nor its release.
//! - Pointer: while a screen is open, presses go to the top screen only.
//! - Actions of `Play::take_ui_actions` go through [`ScreenStack::ui_action`] (rules R3 and
//!   R4). The map opens only when the player has the map item. "Read in People" of the map
//!   closes the map and opens the journal at the talks of that zone.
//! - Requests of the core: "Guardar Mundo" gives [`HostRequest::SaveFile`], "Abrir Mundo"
//!   gives [`HostRequest::OpenFile`], "Salir" gives [`HostRequest::Quit`]. A change of the
//!   synthesizer gives [`HostRequest::RetrySoundFont`].
//! - Pictures: [`HostRequest::UploadPicture`] for a help picture and
//!   [`HostRequest::UploadMiniature`] for a zone picture of the map, the first time that a
//!   screen shows it.
//!
//! [`ScreenStack::ui_action`]: crate::screens::ScreenStack::ui_action

use std::time::Duration;

use da_frontend::{Chord, MapOverview, Play, Request, Synthesizer, UiAction};
use da_input::{Change, Control, Device, Direction8, GamepadButton, KeyCode, Stick};

use super::{GamePicture, HostRequest, Ui};
use crate::a11y::A11yAction;
use crate::dialogs::{
    DialogAnswer, DialogEffect, DialogId, Dialogs, dialog_answer_for_chord, dialog_placement,
};
use crate::hit::FocusDirection;
use crate::hud::{HudOut, HudState};
use crate::input::detect::InputKind;
use crate::input::gamepad::{BUTTON_DOWN, GamepadPoll};
use crate::input::gamepad_ids::gamepad_family;
use crate::input::key_style::KeyStyle;
use crate::input::to_core::PointerSample;
use crate::input::{PointerButton, PointerPhase, WheelUnit};
use crate::layout::Layout;
use crate::map::MapSettings;
use crate::options::PadState;
use crate::screens::about::{AboutScreen, AboutView};
use crate::screens::dialog_view::{self, DialogExtras};
use crate::screens::help::{HelpScreen, HelpView, PageInput, picture_rgba, picture_texture};
use crate::screens::journal_view::{
    JournalInput, JournalScreen, JournalView, journal_prompts, speaker_tile,
};
use crate::screens::map_view::{MapInput, MapScreen, MapView, map_prompts, miniature_picture};
use crate::screens::options_view::{OptionsInput, OptionsPage, OptionsValues, OptionsView};
use crate::screens::sheet::SheetCtx;
use crate::screens::{ScreenContext, ScreenId, ScreenKey};
use crate::{IntRect, Part, PartId, PointF, WidgetId};

/// The scene parts of the dialogs: 200 + the index in the stack (the map, Help, About and
/// Options have their own parts: 270, 260, 261 and 280).
const PART_FIRST: u32 = 200;

/// The widget ids of the controls of Options and of the map (the first id of each range is
/// the screen node).
const OPTIONS_CONTROLS: std::ops::Range<u64> = 7001..8000;
const MAP_CONTROLS: std::ops::Range<u64> = 8001..9000;
const JOURNAL_CONTROLS: std::ops::Range<u64> = 9001..10000;

/// What the screens show, to find a change from frame to frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ScreensView {
    screens: Vec<ScreenId>,
    dialogs: Dialogs,
    can_save: bool,
    /// Grows at each input that a screen with its own view state used.
    pages: u64,
}

/// A screen with its own view state, on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Top {
    Help,
    About,
    Options,
    Map,
    Dialog(DialogId),
    Journal,
}

/// The state of the screens in the UI.
#[derive(Debug, Default)]
pub(super) struct Modal {
    pub dialogs: Dialogs,
    help: HelpScreen,
    about: AboutScreen,
    pub(super) options: OptionsPage,
    map: MapScreen,
    map_settings: MapSettings,
    journal: JournalScreen,
    /// The zone of "Read in People" of the map, for the journal that opens.
    read_in_people: Option<u16>,
    /// The seed of the decorations of the journal: from the world now.
    world_seed: Option<u32>,
    /// The item tiles that the map and the journal show (for the tile atlas).
    pub(super) screen_tiles: Vec<u16>,
    /// The help pictures and the zone pictures that the host has.
    pictures: Vec<u16>,
    miniatures: Vec<u16>,
    /// The classic window switch of the host (web only), and the SoundFont note.
    classic: Option<bool>,
    sound_font_note: Option<String>,
    /// The synthesizer at the last frame.
    synthesizer: Option<Synthesizer>,
    /// Grows at each input that a screen with its own view state used.
    pages: u64,
    /// The keys whose down a screen used: their repeats and their up do not go to the game.
    keys: Vec<KeyCode>,
    /// The gamepad controls whose press a screen used: their release does not go to the core.
    pads: Vec<(Device, Control)>,
    /// A pointer pressed this control of the top screen.
    press: Option<(u64, WidgetId)>,
    /// The controls of the top dialog in Tab order, and its primary button.
    focus_order: Vec<WidgetId>,
    primary: Option<WidgetId>,
    /// A screen opened or closed: the focus goes to the primary button of the new top.
    focus_first: bool,
}

impl Ui {
    /// The screens that are open, from the bottom to the top.
    #[must_use]
    pub fn screens(&self) -> &[ScreenId] {
        self.stack.screens()
    }

    /// Opens a dialog or a page on top of the stack (the links of Options use it).
    pub fn open_dialog(&mut self, play: &mut Play, dialog: DialogId, time: Duration) {
        super::modern(play);
        self.modal.dialogs.open(play, &mut self.stack, dialog, time);
    }

    /// Opens Options, the journal, or the map when the player has the map item.
    pub(super) fn open_screen(&mut self, play: &mut Play, screen: ScreenId, time: Duration) {
        if screen == ScreenId::Map && !play.has_map() {
            return;
        }
        if !self.stack.is_open(screen) {
            self.stack.open(play, screen, time);
        }
    }

    /// The host read the world file that the player chose after [`HostRequest::OpenFile`]:
    /// the screens close, the game opens the file, and the no-journal note shows if the
    /// file has no journal.
    pub fn open_file(&mut self, play: &mut Play, bytes: &[u8], time: Duration) {
        super::modern(play);
        self.modal
            .dialogs
            .world_file_chosen(play, &mut self.stack, bytes, time);
    }

    /// The requests that the input made since the last frame or the last call. A browser
    /// shows a file box only during a press: the web host calls this after each event, so
    /// that [`HostRequest::OpenFile`] comes in the event of its press. [`Ui::frame`] gives
    /// the others.
    pub fn take_requests(&mut self) -> Vec<HostRequest> {
        std::mem::take(&mut self.requests)
    }

    /// The pixels of the help picture `number` for [`HostRequest::UploadPicture`].
    #[must_use]
    pub fn help_picture(&self, play: &Play, number: u16) -> Option<GamePicture> {
        let (width, height, rgba) = picture_rgba(play.help_file()?, number)?;
        Some(GamePicture {
            texture: picture_texture(number),
            width,
            height,
            rgba,
        })
    }

    /// The pixels of the zone picture of `zone` for [`HostRequest::UploadMiniature`].
    #[must_use]
    pub fn map_miniature(&self, play: &Play, zone: u16) -> Option<GamePicture> {
        miniature_picture(play, zone)
    }

    /// The host shows a switch to its classic window (web only): `Some(on)`. The Debug tab
    /// of Options shows it; a change gives [`HostRequest::Classic`].
    pub fn set_classic_switch(&mut self, classic: Option<bool>) {
        self.modal.classic = classic;
    }

    /// The state of the SoundFont load of the host, for the Debug tab ("" or `None`: no
    /// note).
    pub fn set_sound_font_note(&mut self, note: Option<String>) {
        self.modal.sound_font_note = note.filter(|text| !text.is_empty());
        self.modal.pages += 1;
    }

    /// The renderer lost its textures (a new renderer): the pictures come again.
    pub fn textures_lost(&mut self) {
        self.modal.pictures.clear();
        self.modal.miniatures.clear();
        self.upload = true;
    }

    /// At each frame, after the game ticks: the screens follow the game, then the actions
    /// and the requests of the core.
    pub(super) fn follow_screens(&mut self, play: &mut Play, time: Duration) {
        self.modal.dialogs.follow_game(play, &mut self.stack, time);
        if self.stack.is_open(ScreenId::Map) && play.world_map().is_none() {
            self.stack.close(play, ScreenId::Map, time);
        }
        for action in play.take_ui_actions() {
            if self.stack.top().is_none() && action == UiAction::Map && !play.has_map() {
                continue;
            }
            let context = play.ui_context();
            let capturing = self.capturing();
            self.stack.ui_action(play, time, context, capturing, action);
        }
        for request in play.take_requests() {
            match request {
                Request::SaveWorld { name, bytes } => self.requests.push(HostRequest::SaveFile {
                    name: name.to_owned(),
                    bytes,
                }),
                Request::OpenWorld => self.requests.push(HostRequest::OpenFile),
                Request::Quit => self.requests.push(HostRequest::Quit),
                Request::Minimize => {}
            }
        }
        let synthesizer = play.synthesizer();
        if self
            .modal
            .synthesizer
            .replace(synthesizer)
            .is_some_and(|old| old != synthesizer)
        {
            self.requests.push(HostRequest::RetrySoundFont);
        }
        match self.stack.top() {
            Some(ScreenId::Map) => {
                let input = self.modal.map.tick(time);
                self.map_input(play, input, time);
            }
            Some(ScreenId::Journal) => {
                let input = self.modal.journal.tick(time);
                self.journal_input(play, input, time);
            }
            _ => {}
        }
        let changes = self.stack.take_changes();
        for change in &changes {
            match (change.screen, change.shown) {
                (ScreenId::Dialog(DialogId::Help), true) => self.modal.help.reset(),
                (ScreenId::Dialog(DialogId::About), true) => self.modal.about.reset(),
                (ScreenId::Options, true) => self.modal.options.reset(),
                (ScreenId::Options, false) => self.modal.options.hidden(),
                (ScreenId::Map, true) => self.modal.map.reset(),
                (ScreenId::Journal, true) => {
                    self.modal.journal.reset();
                    if let Some(zone) = self.modal.read_in_people.take() {
                        self.modal.journal.open_at(zone);
                    }
                }
                _ => {}
            }
        }
        if !changes.is_empty() {
            self.modal.focus_first = true;
            self.modal.press = None;
            self.focus = None;
        }
    }

    pub(super) fn capturing(&self) -> bool {
        self.stack.is_open(ScreenId::Options)
            && self.modal.options.context() == ScreenContext::Capture
    }

    /// What the screens show now.
    pub(super) fn screens_view(&self, play: &Play) -> ScreensView {
        ScreensView {
            screens: self.stack.screens().to_vec(),
            dialogs: self.modal.dialogs.clone(),
            can_save: play.can_save_world(),
            pages: self.modal.pages,
        }
    }

    fn top(&self) -> Option<Top> {
        Some(match self.stack.top()? {
            ScreenId::Dialog(DialogId::Help) => Top::Help,
            ScreenId::Dialog(DialogId::About) => Top::About,
            ScreenId::Dialog(dialog) => Top::Dialog(dialog),
            ScreenId::Options => Top::Options,
            ScreenId::Map => Top::Map,
            ScreenId::Journal => Top::Journal,
        })
    }

    /// Adds the open screens to `out`. Only the top one gets hit regions and an
    /// accessibility node, and it is the only child of the root then (a modal screen).
    #[expect(clippy::too_many_lines, reason = "one arm for each kind of screen")]
    pub(super) fn build_screens(
        &mut self,
        out: &mut HudOut,
        play: &Play,
        layout: &Layout,
        state: &HudState,
    ) {
        let screens = self.stack.screens().to_vec();
        self.modal.focus_order.clear();
        self.modal.primary = None;
        self.modal.screen_tiles.clear();
        let Some(top_index) = screens.len().checked_sub(1) else {
            return;
        };
        let input = state.input;
        let table = play.binding_table();
        let pad_id = self.tracker.gamepad_id();
        let family = gamepad_family(pad_id);
        let connected = (!pad_id.is_empty()).then_some(family);
        let key_style = self.platform.key_style();
        let back_prompt = (input == InputKind::Gamepad)
            .then(|| {
                crate::input::prompts::action_prompt(
                    table,
                    UiAction::CloseDialog,
                    input,
                    family,
                    key_style,
                )
            })
            .flatten();
        let extras = DialogExtras {
            can_save: play.can_save_world(),
            menu_keys: matches!(input, InputKind::Keyboard | InputKind::Mouse),
            ctrl: match key_style {
                KeyStyle::MacSymbols => "⌃",
                KeyStyle::Names => "Ctrl",
            },
        };
        let (width, height) = super::device_size(&layout.viewport);
        let window = IntRect::new(0, 0, width, height);
        let mut nodes = Vec::new();
        let mut own_focus = None;
        for (index, &screen) in screens.iter().enumerate() {
            let top = index == top_index;
            let ctx = SheetCtx {
                layout,
                painter: self.painter.as_ref(),
                placement: dialog_placement(Some(layout.options_popup)),
                focus: if top { self.focus } else { None },
                continue_prompt: state.continue_prompt.clone(),
                back_prompt: back_prompt.clone(),
            };
            let page = match screen {
                ScreenId::Journal => {
                    let map = play.world_map();
                    if let Some(map) = &map {
                        let seed = world_seed(map);
                        if self.modal.world_seed != Some(seed) {
                            self.modal.world_seed = Some(seed);
                            self.modal.journal.set_seed(seed);
                        }
                    }
                    let prompts = journal_prompts(input, table, family, key_style);
                    let requests = play.journal_requests();
                    let terrain = |zone| play.zone_terrain(zone);
                    let item_name = |tile| play.item_name(tile).to_owned();
                    let built = self.modal.journal.build(&JournalView {
                        layout,
                        painter: self.painter.as_ref(),
                        input,
                        prompts: &prompts,
                        lines: play.journal(),
                        requests: &requests,
                        map: map.as_ref(),
                        has_map: play.has_map(),
                        miniatures: self.modal.map_settings.real_miniatures(play.debug_mode()),
                        terrain: &terrain,
                        item_name: &item_name,
                        face: &speaker_tile,
                    });
                    self.upload_miniatures(&built.miniatures);
                    self.modal.screen_tiles.extend(&built.tiles);
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Map => {
                    let Some(map) = play.world_map() else {
                        continue;
                    };
                    let prompts = map_prompts(input, table, family, key_style);
                    let terrain = |zone| play.zone_terrain(zone);
                    let item_name = |tile| play.item_name(tile).to_owned();
                    let built = self.modal.map.build(&MapView {
                        layout,
                        painter: self.painter.as_ref(),
                        map: &map,
                        input,
                        prompts: &prompts,
                        miniatures: self.modal.map_settings.real_miniatures(play.debug_mode()),
                        terrain: &terrain,
                        item_name: &item_name,
                    });
                    self.upload_miniatures(&built.miniatures);
                    self.modal.screen_tiles.extend(&built.tiles);
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Options => {
                    let values = OptionsValues::read(play);
                    let built = self.modal.options.build(&OptionsView {
                        sheet: &ctx,
                        values: &values,
                        table,
                        key_style,
                        connected,
                        classic: self.modal.classic,
                        sound_font_note: self.modal.sound_font_note.as_deref(),
                    });
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Dialog(DialogId::Help) => {
                    let built = self.modal.help.build(&HelpView {
                        sheet: &ctx,
                        help: play.help_file(),
                        navigation: self.modal.dialogs.help(),
                        note: self.modal.dialogs.help_note(),
                    });
                    self.upload_pictures(&built.pictures);
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Dialog(DialogId::About) => {
                    let built = self.modal.about.build(&AboutView {
                        sheet: &ctx,
                        notices: self.modal.dialogs.notices(),
                    });
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Dialog(dialog) => {
                    let Some(sheet) =
                        dialog_view::build(&ctx, &self.modal.dialogs, dialog, &extras)
                    else {
                        continue;
                    };
                    out.parts.push(Part {
                        id: PartId(PART_FIRST + u32::try_from(index).unwrap_or(0)),
                        bounds: window,
                        items: sheet.items,
                    });
                    if top {
                        out.hits.extend(sheet.hits);
                        nodes.extend(sheet.node);
                        self.modal.focus_order = sheet.focus_order;
                        self.modal.primary = sheet.primary;
                    }
                    continue;
                }
            };
            let (part, hits, node, focus) = page;
            out.parts.push(part);
            if top {
                out.hits.extend(hits);
                nodes = vec![node];
                own_focus = Some(focus);
                self.modal.focus_order = match screen {
                    ScreenId::Dialog(DialogId::Help) => self.modal.help.focus_order().to_vec(),
                    ScreenId::Dialog(DialogId::About) => self.modal.about.focus_order().to_vec(),
                    _ => Vec::new(),
                };
            }
        }
        out.a11y = nodes;
        let focus_first = std::mem::take(&mut self.modal.focus_first);
        if let Some(focus) = own_focus {
            // These screens keep their own focus.
            self.focus = focus;
        } else if focus_first && matches!(input, InputKind::Keyboard | InputKind::Gamepad) {
            self.focus = self.modal.primary;
        }
    }

    fn upload_miniatures(&mut self, zones: &[u16]) {
        for &zone in zones {
            if !self.modal.miniatures.contains(&zone) {
                self.modal.miniatures.push(zone);
                self.requests.push(HostRequest::UploadMiniature(zone));
            }
        }
    }

    fn upload_pictures(&mut self, pictures: &[u16]) {
        for &number in pictures {
            if !self.modal.pictures.contains(&number) {
                self.modal.pictures.push(number);
                self.requests.push(HostRequest::UploadPicture(number));
            }
        }
    }

    /// A key event (down, repeat or up) while a screen is open. True when a screen used
    /// it: the game does not get it, nor its repeats and its up.
    pub(super) fn screen_key(&mut self, play: &mut Play, key: ScreenKey, time: Duration) -> bool {
        let Some(top) = self.top() else {
            return false;
        };
        if top != Top::Options
            && self.stack.is_open(ScreenId::Options)
            && self.modal.options.eats_key(play, &key)
        {
            return true;
        }
        if top == Top::Options {
            let input = self.modal.options.key(play, &key);
            self.options_input(play, input, time);
            self.remember_key(key);
            return true;
        }
        let Some(code) = key.code else {
            return false;
        };
        if !key.down {
            let before = self.modal.keys.len();
            self.modal.keys.retain(|&other| other != code);
            return self.modal.keys.len() != before;
        }
        if key.repeat && self.modal.keys.contains(&code) {
            return true;
        }
        let used = match top {
            Top::Map => {
                let input = self.modal.map.key(&key, play.binding_table());
                self.map_input(play, input, time)
            }
            Top::Help | Top::About | Top::Dialog(_) => self.top_dialog_key(play, key, time),
            Top::Journal => {
                let input = self.modal.journal.key(&key, play.binding_table());
                self.journal_input(play, input, time)
            }
            Top::Options => false,
        };
        let chord = Chord {
            modifiers: key.modifiers,
            control: Control::Key(code),
        };
        let used = used || (!key.repeat && self.screen_action(play, chord, time));
        if used {
            self.remember_key(key);
        }
        used
    }

    fn remember_key(&mut self, key: ScreenKey) {
        let Some(code) = key.code else {
            return;
        };
        if key.down {
            if !self.modal.keys.contains(&code) {
                self.modal.keys.push(code);
            }
        } else {
            self.modal.keys.retain(|&other| other != code);
        }
    }

    /// The actions of the player for `chord`, in the context of the top screen (section
    /// 6.3): for example the map key closes the map. True when one had an effect.
    fn screen_action(&mut self, play: &mut Play, chord: Chord, time: Duration) -> bool {
        let actions: Vec<UiAction> = play.binding_table().actions(chord).collect();
        let mut used = false;
        for action in actions {
            let context = play.ui_context();
            let capturing = self.capturing();
            let outcome = self.stack.ui_action(play, time, context, capturing, action);
            used |= outcome != crate::screens::ActionOutcome::Dropped;
        }
        used
    }

    fn top_dialog_key(&mut self, play: &mut Play, key: ScreenKey, time: Duration) -> bool {
        let Some(ScreenId::Dialog(dialog)) = self.stack.top() else {
            return false;
        };
        let top = self.top();
        match top {
            Some(Top::Help) => {
                let input = self.modal.help.key(&key);
                if self.page_input(play, input, time) {
                    return true;
                }
            }
            Some(Top::About) => {
                let input = self.modal.about.key(&key);
                if self.page_input(play, input, time) {
                    return true;
                }
            }
            _ => {
                let focused = self.focus.filter(|id| self.modal.focus_order.contains(id));
                match key.code {
                    Some(KeyCode::Tab) => {
                        self.move_focus(focused, key.modifiers.shift);
                        return true;
                    }
                    Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                        if let Some(id) = focused {
                            self.press_screen(play, id, time);
                            return true;
                        }
                    }
                    _ => {}
                }
            }
        }
        let result = self
            .modal
            .dialogs
            .key(play, &mut self.stack, dialog, &key, time);
        self.dialog_effect(result.effect, top);
        result.used
    }

    /// Does what a page asks. False for [`PageInput::Unused`].
    fn page_input(&mut self, play: &mut Play, input: PageInput, time: Duration) -> bool {
        match input {
            PageInput::Unused => return false,
            PageInput::Used => {}
            PageInput::Press(button) => {
                let top = self.top();
                let effect = self
                    .modal
                    .dialogs
                    .press(play, &mut self.stack, button, time);
                self.dialog_effect(effect, top);
            }
            PageInput::Request(request) => self.requests.push(request),
        }
        self.modal.pages += 1;
        true
    }

    /// Does what Options asks. False for [`OptionsInput::Unused`].
    fn options_input(&mut self, play: &mut Play, input: OptionsInput, time: Duration) -> bool {
        match input {
            OptionsInput::Unused => return false,
            OptionsInput::Used => {}
            OptionsInput::Close => {
                self.stack.close(play, ScreenId::Options, time);
            }
            OptionsInput::Open(dialog) => {
                self.modal.dialogs.open(play, &mut self.stack, dialog, time);
            }
            OptionsInput::DebugTool { name, close } => {
                play.debug_action(&name, time);
                if close {
                    self.stack.close(play, ScreenId::Options, time);
                }
            }
            OptionsInput::Classic(on) => {
                self.requests.push(HostRequest::Classic(on));
                self.stack.close(play, ScreenId::Options, time);
            }
        }
        self.modal.pages += 1;
        true
    }

    /// Does what the map asks. False for [`MapInput::Unused`].
    fn map_input(&mut self, play: &mut Play, input: MapInput, time: Duration) -> bool {
        match input {
            MapInput::Unused => return false,
            MapInput::Close => {
                self.stack.close(play, ScreenId::Map, time);
            }
            MapInput::ReadInPeople { zone } => {
                self.stack.close(play, ScreenId::Map, time);
                self.modal.read_in_people = Some(zone);
                self.stack.open(play, ScreenId::Journal, time);
            }
            MapInput::Used => {}
        }
        self.modal.pages += 1;
        true
    }

    /// Does what the journal asks. False for [`JournalInput::Unused`].
    fn journal_input(&mut self, play: &mut Play, input: JournalInput, time: Duration) -> bool {
        match input {
            JournalInput::Unused => return false,
            JournalInput::Close => {
                self.stack.close(play, ScreenId::Journal, time);
            }
            JournalInput::ReadInPeople { zone } => self.modal.journal.open_at(zone),
            JournalInput::Used => {}
        }
        self.modal.pages += 1;
        true
    }

    /// Tab and Shift+Tab: the next or previous control of the top dialog, round.
    fn move_focus(&mut self, focused: Option<WidgetId>, backward: bool) {
        let order = &self.modal.focus_order;
        if order.is_empty() {
            return;
        }
        let len = order.len();
        let next = match focused.and_then(|id| order.iter().position(|&other| other == id)) {
            Some(index) if backward => (index + len - 1) % len,
            Some(index) => (index + 1) % len,
            None if backward => len - 1,
            None => 0,
        };
        self.focus = Some(order[next]);
    }

    /// A click on the control `id` of the top screen (pointer on a dialog or a page, Enter,
    /// the accessibility layer). False when `id` is no control of it.
    pub(super) fn press_screen(&mut self, play: &mut Play, id: WidgetId, time: Duration) -> bool {
        match self.top() {
            Some(Top::Help) => {
                let input = self.modal.help.click(id);
                self.page_input(play, input, time)
            }
            Some(Top::About) => {
                let input = self.modal.about.click(id);
                self.page_input(play, input, time)
            }
            Some(Top::Dialog(_)) => {
                let Some(button) = dialog_view::button(id) else {
                    return false;
                };
                let effect = self
                    .modal
                    .dialogs
                    .press(play, &mut self.stack, button, time);
                self.dialog_effect(effect, None);
                true
            }
            Some(Top::Options | Top::Map | Top::Journal) | None => false,
        }
    }

    /// An action of the accessibility layer while a screen with its own state is on top.
    /// True when the screen used it.
    pub(super) fn page_a11y(
        &mut self,
        play: &mut Play,
        action: &A11yAction,
        time: Duration,
    ) -> bool {
        match self.top() {
            Some(Top::Help) => {
                let input = self.modal.help.a11y_action(action);
                self.page_input(play, input, time)
            }
            Some(Top::About) => {
                let input = self.modal.about.a11y_action(action);
                self.page_input(play, input, time)
            }
            Some(Top::Options) => {
                let input = self.modal.options.a11y_action(play, action);
                self.options_input(play, input, time)
            }
            Some(Top::Map) => {
                let input = self.modal.map.a11y_action(action);
                self.map_input(play, input, time)
            }
            Some(Top::Journal) => {
                let input = self.modal.journal.a11y_action(action);
                self.journal_input(play, input, time)
            }
            Some(Top::Dialog(_)) | None => false,
        }
    }

    /// A wheel turn while a screen is open. True when a screen is open (the HUD then does
    /// not get the wheel).
    pub(super) fn screen_wheel(
        &mut self,
        play: &mut Play,
        point: PointF,
        dy: f32,
        unit: WheelUnit,
        time: Duration,
    ) -> bool {
        match self.top() {
            Some(Top::Help) => {
                let input = self.modal.help.wheel(point, dy, unit);
                self.page_input(play, input, time);
            }
            Some(Top::About) => {
                let input = self.modal.about.wheel(point, dy, unit);
                self.page_input(play, input, time);
            }
            Some(Top::Options) => {
                let input = self.modal.options.wheel(point, dy, unit);
                self.options_input(play, input, time);
            }
            Some(Top::Journal) => {
                let input = self.modal.journal.wheel(point, dy, unit);
                self.journal_input(play, input, time);
            }
            Some(Top::Map | Top::Dialog(_)) => {}
            None => return false,
        }
        true
    }

    fn dialog_effect(&mut self, effect: Option<DialogEffect>, top: Option<Top>) {
        match effect {
            Some(DialogEffect::ChooseWorldFile) => self.requests.push(HostRequest::OpenFile),
            Some(DialogEffect::Scroll(scroll)) => {
                match top {
                    Some(Top::Help) => {
                        self.modal.help.scroll(scroll);
                    }
                    Some(Top::About) => {
                        self.modal.about.step(scroll);
                    }
                    _ => {}
                }
                self.modal.pages += 1;
            }
            None => {}
        }
    }

    /// The gamepad poll while a screen is open: the capture of Options first (rule R2),
    /// then the top screen. Gives the rest of the poll for the core.
    pub(super) fn screen_pad(
        &mut self,
        play: &mut Play,
        mut poll: GamepadPoll,
        buttons: &[f32],
        axes: &[f32],
        time: Duration,
    ) -> GamepadPoll {
        if self.stack.is_open(ScreenId::Options) {
            let state = PadState {
                buttons: buttons.iter().map(|&value| value >= BUTTON_DOWN).collect(),
                axes: axes.to_vec(),
            };
            let eaten: Vec<Control> = self
                .modal
                .options
                .gamepad(play, poll.index, &state)
                .into_iter()
                .filter_map(|control| control.chord().map(|chord| chord.control))
                .collect();
            poll.events.retain(|event| !eaten.contains(&event.control));
            if self.modal.options.capturing_gamepad() {
                return poll;
            }
        }
        let mut rest = Vec::with_capacity(poll.events.len());
        for event in std::mem::take(&mut poll.events) {
            let held = (event.device, event.control);
            match event.change {
                Change::Down => {
                    if self.screen_pad_down(play, event.control, time) {
                        self.modal.pads.push(held);
                        continue;
                    }
                }
                Change::Up => {
                    match self.top() {
                        Some(Top::Map) => {
                            let input = self.modal.map.pad_up(event.control, time);
                            self.map_input(play, input, time);
                        }
                        Some(Top::Journal) => {
                            let input = self.modal.journal.pad_up(event.control, time);
                            self.journal_input(play, input, time);
                        }
                        _ => {}
                    }
                    if let Some(index) = self.modal.pads.iter().position(|&pad| pad == held) {
                        self.modal.pads.remove(index);
                        continue;
                    }
                }
            }
            rest.push(event);
        }
        poll.events = rest;
        poll
    }

    /// One gamepad press while a screen is open. True when the screen used it.
    fn screen_pad_down(&mut self, play: &mut Play, control: Control, time: Duration) -> bool {
        let Some(top) = self.top() else {
            return false;
        };
        let answer = dialog_answer_for_chord(play.binding_table(), Chord::new(control));
        match top {
            Top::Options => {
                let input = if let Some(direction) = pad_direction(control) {
                    self.modal.options.pad(play, direction)
                } else if let Some(forward) = shoulder(control) {
                    self.modal.options.next_tab(play, forward)
                } else if answer == Some(DialogAnswer::Ok) {
                    self.modal.options.activate_focus(play)
                } else if answer == Some(DialogAnswer::Close) {
                    OptionsInput::Close
                } else {
                    OptionsInput::Unused
                };
                self.options_input(play, input, time)
                    || self.screen_action(play, Chord::new(control), time)
            }
            Top::Map => {
                let input = self.modal.map.pad_down(control, time);
                self.map_input(play, input, time)
                    || self.screen_action(play, Chord::new(control), time)
            }
            Top::Help | Top::About => {
                if let Some(direction) = pad_direction(control) {
                    let input = if top == Top::Help {
                        self.modal.help.pad(direction)
                    } else {
                        self.modal.about.pad(direction)
                    };
                    if self.page_input(play, input, time) {
                        return true;
                    }
                }
                if answer == Some(DialogAnswer::Ok)
                    && top == Top::Help
                    && self.modal.help.focus().is_some()
                {
                    let input = self.modal.help.activate_focus();
                    if self.page_input(play, input, time) {
                        return true;
                    }
                }
                self.answer_top_dialog(play, answer, time)
            }
            Top::Dialog(_) => self.answer_top_dialog(play, answer, time),
            Top::Journal => {
                let input = self
                    .modal
                    .journal
                    .pad_down(control, play.binding_table(), time);
                self.journal_input(play, input, time)
                    || self.screen_action(play, Chord::new(control), time)
            }
        }
    }

    /// Continue or Close in the top dialog (rule R1).
    fn answer_top_dialog(
        &mut self,
        play: &mut Play,
        answer: Option<DialogAnswer>,
        time: Duration,
    ) -> bool {
        let (Some(answer), Some(ScreenId::Dialog(dialog))) = (answer, self.stack.top()) else {
            return false;
        };
        let top = self.top();
        let result = self
            .modal
            .dialogs
            .answer(play, &mut self.stack, dialog, answer, time);
        self.dialog_effect(result.effect, top);
        result.used
    }

    /// A pointer event while a screen is open. Options acts on the press (and drags its
    /// sliders); the map selects under a moving pointer; elsewhere a press and a release
    /// on the same control click it. Presses out of the controls do nothing (a stray tap
    /// does not cancel a question).
    pub(super) fn screen_pointer(
        &mut self,
        play: &mut Play,
        sample: PointerSample,
        time: Duration,
    ) {
        let point = PointF {
            x: sample.x,
            y: sample.y,
        };
        let under = self
            .hits
            .hit_test(point)
            .filter(|&id| self.is_screen_control(id));
        let pressed = self
            .modal
            .press
            .filter(|&(pointer, _)| pointer == sample.id)
            .map(|(_, id)| id);
        let top = self.top();
        match sample.phase {
            PointerPhase::Down if sample.button == PointerButton::Primary => {
                self.modal.press = under.map(|id| (sample.id, id));
                if let (Some(Top::Options), Some(id)) = (top, under) {
                    let input = self.modal.options.click(play, id, point);
                    self.options_input(play, input, time);
                }
            }
            PointerPhase::Move => match (top, pressed) {
                (Some(Top::Options), Some(id)) => {
                    let input = self.modal.options.drag(play, id, point);
                    self.options_input(play, input, time);
                }
                (Some(Top::Map), _) => {
                    let input = self.modal.map.pointer_move(point);
                    self.map_input(play, input, time);
                }
                (Some(Top::Journal), _) => {
                    let input = self.modal.journal.pointer_move(point);
                    self.journal_input(play, input, time);
                }
                _ => {}
            },
            PointerPhase::Up => {
                if let Some(id) = pressed {
                    self.modal.press = None;
                    if under == Some(id) {
                        match top {
                            Some(Top::Map) => {
                                let input = self.modal.map.click(id);
                                self.map_input(play, input, time);
                            }
                            Some(Top::Journal) => {
                                let input = self.modal.journal.click(id);
                                self.journal_input(play, input, time);
                            }
                            Some(Top::Options) => {}
                            _ => {
                                self.press_screen(play, id, time);
                            }
                        }
                    }
                }
            }
            PointerPhase::Cancel => self.modal.press = None,
            PointerPhase::Down | PointerPhase::Leave => {}
        }
    }

    fn is_screen_control(&self, id: WidgetId) -> bool {
        match self.top() {
            Some(Top::Options) => OPTIONS_CONTROLS.contains(&id.0),
            Some(Top::Map) => MAP_CONTROLS.contains(&id.0),
            Some(Top::Help | Top::About) => self.modal.focus_order.contains(&id),
            Some(Top::Dialog(_)) => dialog_view::button(id).is_some(),
            Some(Top::Journal) => JOURNAL_CONTROLS.contains(&id.0),
            None => false,
        }
    }

    /// The element under the pointer is a control of a screen.
    pub(super) fn hovers_screen_control(&self) -> bool {
        self.hover
            .current()
            .is_some_and(|id| self.is_screen_control(id))
    }
}

/// The focus direction of a D-pad button or a left stick direction.
const fn pad_direction(control: Control) -> Option<FocusDirection> {
    Some(match control {
        Control::Gamepad(GamepadButton::DPadUp) | Control::Stick(Stick::Left, Direction8::Up) => {
            FocusDirection::Up
        }
        Control::Gamepad(GamepadButton::DPadDown)
        | Control::Stick(Stick::Left, Direction8::Down) => FocusDirection::Down,
        Control::Gamepad(GamepadButton::DPadLeft)
        | Control::Stick(Stick::Left, Direction8::Left) => FocusDirection::Left,
        Control::Gamepad(GamepadButton::DPadRight)
        | Control::Stick(Stick::Left, Direction8::Right) => FocusDirection::Right,
        _ => return None,
    })
}

/// LB (`false`) and RB (`true`): the previous and the next tab.
const fn shoulder(control: Control) -> Option<bool> {
    match control {
        Control::Gamepad(GamepadButton::LeftShoulder) => Some(false),
        Control::Gamepad(GamepadButton::RightShoulder) => Some(true),
        _ => None,
    }
}

impl Ui {
    /// A key went up. True when a screen used its down (also when the screen closed
    /// since).
    pub(super) fn release_screen_key(&mut self, code: KeyCode) -> bool {
        let before = self.modal.keys.len();
        self.modal.keys.retain(|&other| other != code);
        self.modal.keys.len() != before
    }
}

/// A seed for the decorations of the journal, from the cells of the world (FNV-1a): the
/// same for one world, other for a new world. `Play` does not give the seed of the world.
fn world_seed(map: &MapOverview) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for cell in &map.cells {
        for byte in cell.zone.unwrap_or(u16::MAX).to_le_bytes() {
            hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
    }
    hash
}
