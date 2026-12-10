//! The stack of full screens. Only this module tells the core that a screen is open
//! (rule R4), so the game pauses while at least one screen shows, and goes on when the
//! last one closes. The journal uses the journal flag of the core; the other screens use
//! the overlay flag.

use std::time::Duration;

use da_frontend::{UiAction, UiContext};
use da_input::KeyCode;

use super::{KeyRoute, ScreenContext, ScreenCore, ScreenId, ScreenKey, key_route};

/// A screen showed or went away. The screen models read these to start or stop (for
/// example Options stops a capture when it goes away).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenChange {
    pub screen: ScreenId,
    pub shown: bool,
}

/// What [`ScreenStack::ui_action`] did with an action of [`da_frontend::Play::take_ui_actions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionOutcome {
    Opened(ScreenId),
    Closed(ScreenId),
    /// The top screen must do the action (for example the journal turns a page).
    ToTop(ScreenId, UiAction),
    /// The action has no effect in the context of the top screen (rule R3).
    Dropped,
}

#[derive(Debug, Clone, Default)]
pub struct ScreenStack {
    /// The open screens, from the bottom to the top.
    open: Vec<ScreenId>,
    changes: Vec<ScreenChange>,
    /// The keys whose down a screen took: their repeats and their up do not go to the game.
    screen_keys: Vec<KeyCode>,
}

impl ScreenStack {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The top screen, or `None` when no screen is open.
    #[must_use]
    pub fn top(&self) -> Option<ScreenId> {
        self.open.last().copied()
    }

    #[must_use]
    pub fn is_open(&self, screen: ScreenId) -> bool {
        self.open.contains(&screen)
    }

    /// The open screens, from the bottom to the top.
    #[must_use]
    pub fn screens(&self) -> &[ScreenId] {
        &self.open
    }

    /// The changes since the last call, in order.
    pub fn take_changes(&mut self) -> Vec<ScreenChange> {
        std::mem::take(&mut self.changes)
    }

    /// Opens `screen` on top at `time` of the front-end clock. A screen that is open
    /// already moves to the top.
    pub fn open<C: ScreenCore + ?Sized>(&mut self, core: &mut C, screen: ScreenId, time: Duration) {
        self.open.retain(|&other| other != screen);
        self.open.push(screen);
        self.changes.push(ScreenChange {
            screen,
            shown: true,
        });
        self.tell_core(core, time);
    }

    /// Closes `screen`. Returns false when it is not open.
    pub fn close<C: ScreenCore + ?Sized>(
        &mut self,
        core: &mut C,
        screen: ScreenId,
        time: Duration,
    ) -> bool {
        let Some(index) = self.open.iter().position(|&other| other == screen) else {
            return false;
        };
        self.open.remove(index);
        self.changes.push(ScreenChange {
            screen,
            shown: false,
        });
        self.tell_core(core, time);
        true
    }

    /// Closes the top screen and gives it, or `None` when no screen is open.
    pub fn close_top<C: ScreenCore + ?Sized>(
        &mut self,
        core: &mut C,
        time: Duration,
    ) -> Option<ScreenId> {
        let top = self.top()?;
        self.close(core, top, time);
        Some(top)
    }

    /// Closes all screens, from the top: after a new game or an opened file, the old
    /// screens are out of date.
    pub fn close_all<C: ScreenCore + ?Sized>(&mut self, core: &mut C, time: Duration) {
        while self.close_top(core, time).is_some() {}
    }

    /// Opens `screen` when it is closed, else closes it.
    pub fn toggle<C: ScreenCore + ?Sized>(
        &mut self,
        core: &mut C,
        screen: ScreenId,
        time: Duration,
    ) {
        if !self.close(core, screen, time) {
            self.open(core, screen, time);
        }
    }

    fn tell_core<C: ScreenCore + ?Sized>(&self, core: &mut C, time: Duration) {
        core.set_journal_open(self.is_open(ScreenId::Journal));
        let overlay = self.open.iter().any(|&screen| screen != ScreenId::Journal);
        core.set_overlay_open(overlay, time);
    }

    /// The context of the UI now. `core` is [`da_frontend::Play::ui_context`];
    /// `capturing` is true while the Controls tab of Options waits for a control.
    #[must_use]
    pub fn context(&self, core: UiContext, capturing: bool) -> ScreenContext {
        match self.top() {
            Some(ScreenId::Options) if capturing => ScreenContext::Capture,
            Some(top) => top.context(),
            None => match core {
                UiContext::Game => ScreenContext::Game,
                UiContext::Text => ScreenContext::Text,
                UiContext::Journal => ScreenContext::Journal,
            },
        }
    }

    /// Gives a key down to the top screen only: `top_used(top, key)` returns true when the
    /// top screen used it. Esc that the top screen does not use closes the top screen
    /// ([`key_route`]). Call it only for a key down; give the key up to
    /// [`Self::key_up`].
    pub fn key_down<C: ScreenCore + ?Sized>(
        &mut self,
        core: &mut C,
        time: Duration,
        key: &ScreenKey,
        top_used: impl FnOnce(ScreenId, &ScreenKey) -> bool,
    ) -> KeyRoute {
        let Some(top) = self.top() else {
            return KeyRoute::Game;
        };
        let route = key_route(true, top_used(top, key), key.code);
        if route == KeyRoute::CloseTop {
            self.close(core, top, time);
        }
        if route != KeyRoute::Game
            && let Some(code) = key.code
            && !self.screen_keys.contains(&code)
        {
            self.screen_keys.push(code);
        }
        route
    }

    /// A key went up. True when a screen took its down: the game does not get the up.
    pub fn key_up(&mut self, code: KeyCode) -> bool {
        let before = self.screen_keys.len();
        self.screen_keys.retain(|&other| other != code);
        self.screen_keys.len() != before
    }

    /// Does an action of [`da_frontend::Play::take_ui_actions`] in the context of the top
    /// screen (rules R3 and R4): the core gives the actions of its own context, which
    /// stays `Game` while Options or the map shows.
    ///
    /// - Game: Journal, Map and Options open their screen.
    /// - Journal: Journal and Close close it; scroll, page and section actions go to it.
    /// - Map: Map closes it. Options: Options closes it.
    /// - Text, Dialog and Capture: no action. The dialogs take gamepad Continue and Close
    ///   themselves (rule R1, [`crate::dialogs::dialog_answer_for_chord`]).
    pub fn ui_action<C: ScreenCore + ?Sized>(
        &mut self,
        core: &mut C,
        time: Duration,
        core_context: UiContext,
        capturing: bool,
        action: UiAction,
    ) -> ActionOutcome {
        let opens = |screen| {
            match action {
                UiAction::Journal => Some(ScreenId::Journal),
                UiAction::Map => Some(ScreenId::Map),
                UiAction::Options => Some(ScreenId::Options),
                _ => None,
            }
            .filter(|&wanted| wanted == screen)
        };
        match self.context(core_context, capturing) {
            ScreenContext::Game => {
                let screen = match action {
                    UiAction::Journal => ScreenId::Journal,
                    UiAction::Map => ScreenId::Map,
                    UiAction::Options => ScreenId::Options,
                    _ => return ActionOutcome::Dropped,
                };
                self.open(core, screen, time);
                ActionOutcome::Opened(screen)
            }
            ScreenContext::Journal => match action {
                UiAction::Journal | UiAction::CloseDialog => {
                    self.close(core, ScreenId::Journal, time);
                    ActionOutcome::Closed(ScreenId::Journal)
                }
                UiAction::ScrollUp
                | UiAction::ScrollDown
                | UiAction::JournalPreviousSection
                | UiAction::JournalNextSection
                | UiAction::JournalPreviousPage
                | UiAction::JournalNextPage => ActionOutcome::ToTop(ScreenId::Journal, action),
                _ => ActionOutcome::Dropped,
            },
            ScreenContext::Map | ScreenContext::Options => {
                let Some(screen) = self.top().and_then(opens) else {
                    return ActionOutcome::Dropped;
                };
                self.close(core, screen, time);
                ActionOutcome::Closed(screen)
            }
            ScreenContext::Text | ScreenContext::Dialog | ScreenContext::Capture => {
                ActionOutcome::Dropped
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use da_frontend::{UiAction, UiContext};
    use da_input::KeyCode;

    use super::{ActionOutcome, ScreenChange, ScreenStack};
    use crate::dialogs::DialogId;
    use crate::screens::{KeyRoute, ScreenContext, ScreenCore, ScreenId, ScreenKey};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Call {
        Journal(bool),
        Overlay(bool),
    }

    #[derive(Default)]
    struct FakeCore {
        calls: Vec<Call>,
    }

    impl ScreenCore for FakeCore {
        fn set_journal_open(&mut self, open: bool) {
            self.calls.push(Call::Journal(open));
        }

        fn set_overlay_open(&mut self, open: bool, _time: Duration) {
            self.calls.push(Call::Overlay(open));
        }
    }

    const T: Duration = Duration::ZERO;
    const HELP: ScreenId = ScreenId::Dialog(DialogId::Help);

    fn shown(screen: ScreenId, shown: bool) -> ScreenChange {
        ScreenChange { screen, shown }
    }

    #[test]
    fn the_game_pauses_while_a_screen_is_open_and_goes_on_after_the_last_one_closes() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        stack.open(&mut core, ScreenId::Journal, T);
        assert_eq!(
            core.calls.split_off(0),
            [Call::Journal(true), Call::Overlay(false)]
        );
        stack.open(&mut core, ScreenId::Options, T);
        assert_eq!(
            core.calls.split_off(0),
            [Call::Journal(true), Call::Overlay(true)]
        );
        assert_eq!(stack.top(), Some(ScreenId::Options));
        stack.close_top(&mut core, T);
        assert_eq!(
            core.calls.split_off(0),
            [Call::Journal(true), Call::Overlay(false)]
        );
        stack.close_top(&mut core, T);
        assert_eq!(
            core.calls.split_off(0),
            [Call::Journal(false), Call::Overlay(false)]
        );
        assert_eq!(stack.top(), None);
        assert_eq!(
            stack.take_changes(),
            [
                shown(ScreenId::Journal, true),
                shown(ScreenId::Options, true),
                shown(ScreenId::Options, false),
                shown(ScreenId::Journal, false),
            ]
        );
    }

    #[test]
    fn keys_go_to_the_top_screen_only_and_toggle_opens_then_closes() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let m = ScreenKey::down(KeyCode::KeyM);
        let map_uses_m = |top: ScreenId, key: &ScreenKey| top == ScreenId::Map && key == &m;
        assert_eq!(stack.key_down(&mut core, T, &m, map_uses_m), KeyRoute::Game);
        stack.toggle(&mut core, ScreenId::Map, T);
        stack.open(&mut core, HELP, T);
        assert_eq!(stack.key_down(&mut core, T, &m, map_uses_m), KeyRoute::Game);
        stack.open(&mut core, ScreenId::Map, T);
        assert_eq!(stack.top(), Some(ScreenId::Map));
        assert_eq!(
            stack.key_down(&mut core, T, &m, map_uses_m),
            KeyRoute::Screen
        );
        assert!(
            stack.key_up(KeyCode::KeyM),
            "the up of a used key stays out of the game"
        );
        assert!(!stack.key_up(KeyCode::KeyM));
        stack.toggle(&mut core, ScreenId::Map, T);
        assert_eq!(stack.top(), Some(HELP));
    }

    #[test]
    fn esc_that_the_top_screen_does_not_use_closes_it_and_its_up_stays_out_of_the_game() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let escape = ScreenKey::down(KeyCode::Escape);
        assert_eq!(
            stack.key_down(&mut core, T, &escape, |_, _| false),
            KeyRoute::Game,
            "no screen: the core deselects the item or opens Options"
        );
        stack.open(&mut core, ScreenId::Journal, T);
        stack.open(&mut core, ScreenId::Map, T);
        assert_eq!(
            stack.key_down(&mut core, T, &escape, |_, _| false),
            KeyRoute::CloseTop
        );
        assert_eq!(stack.screens(), [ScreenId::Journal]);
        assert!(stack.key_up(KeyCode::Escape));
    }

    #[test]
    fn the_context_comes_from_the_top_screen_then_from_the_core() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        assert_eq!(stack.context(UiContext::Game, false), ScreenContext::Game);
        assert_eq!(stack.context(UiContext::Text, false), ScreenContext::Text);
        stack.open(&mut core, ScreenId::Options, T);
        assert_eq!(
            stack.context(UiContext::Game, false),
            ScreenContext::Options
        );
        assert_eq!(stack.context(UiContext::Game, true), ScreenContext::Capture);
        stack.open(&mut core, ScreenId::Dialog(DialogId::GameMessage), T);
        assert_eq!(stack.context(UiContext::Text, true), ScreenContext::Dialog);
    }

    fn act(
        stack: &mut ScreenStack,
        core: &mut FakeCore,
        context: UiContext,
        action: UiAction,
    ) -> ActionOutcome {
        stack.ui_action(core, T, context, false, action)
    }

    #[test]
    fn ui_actions_act_only_in_the_context_of_the_top_screen() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let game = UiContext::Game;
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Map),
            ActionOutcome::Opened(ScreenId::Map)
        );
        // The core context stays Game while the map shows.
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Journal),
            ActionOutcome::Dropped
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Options),
            ActionOutcome::Dropped
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Map),
            ActionOutcome::Closed(ScreenId::Map)
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Options),
            ActionOutcome::Opened(ScreenId::Options)
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Journal),
            ActionOutcome::Dropped
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Options),
            ActionOutcome::Closed(ScreenId::Options)
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Journal),
            ActionOutcome::Opened(ScreenId::Journal)
        );
        let journal = UiContext::Journal;
        assert_eq!(
            act(&mut stack, &mut core, journal, UiAction::JournalNextPage),
            ActionOutcome::ToTop(ScreenId::Journal, UiAction::JournalNextPage)
        );
        assert_eq!(
            act(&mut stack, &mut core, journal, UiAction::CloseDialog),
            ActionOutcome::Closed(ScreenId::Journal)
        );
        stack.open(&mut core, HELP, T);
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Options),
            ActionOutcome::Dropped
        );
        assert_eq!(
            act(&mut stack, &mut core, game, UiAction::Map),
            ActionOutcome::Dropped
        );
    }

    #[test]
    fn no_action_runs_while_a_capture_waits() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        stack.open(&mut core, ScreenId::Options, T);
        let outcome = stack.ui_action(&mut core, T, UiContext::Game, true, UiAction::Options);
        assert_eq!(outcome, ActionOutcome::Dropped);
        assert_eq!(stack.top(), Some(ScreenId::Options));
    }

    #[test]
    fn close_all_closes_from_the_top() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        stack.open(&mut core, ScreenId::Journal, T);
        stack.open(&mut core, HELP, T);
        stack.take_changes();
        stack.close_all(&mut core, T);
        assert_eq!(
            stack.take_changes(),
            [shown(HELP, false), shown(ScreenId::Journal, false)]
        );
        assert_eq!(core.calls.last(), Some(&Call::Overlay(false)));
    }
}
