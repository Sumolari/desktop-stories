//! The look of the dialogs: New game, Save this game, Open a game file, the no-journal note,
//! Story complete, Game over and the dialogs of the core. Each one is a [`sheet`] with the
//! texts of [`crate::dialogs::text`]. Port of the builders of the deleted
//! `web/ui/screens/dialogs/dialogs.js` (read it with
//! `git show 43f7f98:web/ui/screens/dialogs/dialogs.js`).
//!
//! Only the top dialog takes input: [`build`] gives the hit regions and the accessibility
//! node, and [`button`] turns the id of a hit or an accessibility action into a
//! [`DialogButton`] for [`crate::dialogs::Dialogs::press`]. Help and About are not here
//! (their own screen code draws them).

use super::sheet::{self, Block, Button, Choice, Close, Link, Run, Sheet, SheetCtx, SheetOut};
use crate::WidgetId;
use crate::dialogs::{DialogButton, DialogId, Dialogs, WORLD_SIZES, text};
use crate::hud::Symbol;
use crate::input::symbols::KeyCap;
use crate::theme::{ink, text as text_color};

/// The ids of the dialog controls and nodes. The dialogs use 3000 to 3199. The ids are the
/// same in all dialogs, because only the top dialog has hit regions and nodes.
pub mod widget_id {
    use crate::WidgetId;
    /// Continue: the primary button of each dialog.
    pub const CONTINUE: WidgetId = WidgetId(3000);
    /// Close: Cancel and ✕.
    pub const CLOSE: WidgetId = WidgetId(3001);
    /// The secondary button "New game" of Story complete and Game over.
    pub const NEW_GAME: WidgetId = WidgetId(3002);
    /// The secondary button "Replay story" of Story complete.
    pub const REPLAY_STORY: WidgetId = WidgetId(3003);
    pub const SAVE_LINK: WidgetId = WidgetId(3004);
    pub const OPEN_LINK: WidgetId = WidgetId(3005);
    /// World size `n` (1 to 3) is `WORLD_SIZE_FIRST + n`.
    pub const WORLD_SIZE_FIRST: WidgetId = WidgetId(3010);
    /// The dialog node of the dialog with the index `n` in [`super::DIALOG_ORDER`] is
    /// `DIALOG_FIRST + n`.
    pub const DIALOG_FIRST: WidgetId = WidgetId(3100);
}

/// The dialogs, for their node ids.
pub const DIALOG_ORDER: [DialogId; 9] = [
    DialogId::NewGame,
    DialogId::SaveGame,
    DialogId::OpenGame,
    DialogId::Help,
    DialogId::About,
    DialogId::StoryComplete,
    DialogId::GameOver,
    DialogId::NoJournal,
    DialogId::GameMessage,
];

/// The id of the node of `dialog`.
#[must_use]
pub fn dialog_widget(dialog: DialogId) -> WidgetId {
    let index = DIALOG_ORDER
        .iter()
        .position(|&other| other == dialog)
        .unwrap_or(0);
    WidgetId(widget_id::DIALOG_FIRST.0 + u64::try_from(index).unwrap_or(0))
}

/// The button of the control `id` of the top dialog.
#[must_use]
pub fn button(id: WidgetId) -> Option<DialogButton> {
    use widget_id as w;
    Some(match id {
        w::CONTINUE => DialogButton::Continue,
        w::CLOSE => DialogButton::Close,
        w::NEW_GAME => DialogButton::NewGame,
        w::REPLAY_STORY => DialogButton::ReplayStory,
        w::SAVE_LINK => DialogButton::SaveLink,
        w::OPEN_LINK => DialogButton::OpenLink,
        WidgetId(n) if (w::WORLD_SIZE_FIRST.0 + 1..=w::WORLD_SIZE_FIRST.0 + 3).contains(&n) => {
            DialogButton::WorldSize(u16::try_from(n - w::WORLD_SIZE_FIRST.0).ok()?)
        }
        _ => return None,
    })
}

/// What the dialogs show beyond the state of [`Dialogs`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogExtras {
    /// The game can save now (`Play::can_save_world`): the Save link of New game is on.
    pub can_save: bool,
    /// The menu keys of the links show (keyboard and mouse input).
    pub menu_keys: bool,
    /// The caps of the Ctrl key in the key style of the platform ("Ctrl" or "⌃").
    pub ctrl: &'static str,
    /// The ✕ of the dialogs with a Continue button shows (mouse and touch input). With the
    /// keyboard and the gamepad, the Continue prompt is enough (answer A55).
    pub close_button: bool,
}

/// The sheet of `dialog`, or `None` for Help and About.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each dialog, as dialogs.js"
)]
pub fn build(
    ctx: &SheetCtx<'_>,
    dialogs: &Dialogs,
    dialog: DialogId,
    extras: &DialogExtras,
) -> Option<SheetOut> {
    let mut spec = Sheet::new(dialog_widget(dialog), dialog.label());
    let title = |words| Block::Title {
        text: words,
        size: 23.0,
        color: text_color::LIGHT,
    };
    let close = Close {
        id: widget_id::CLOSE,
        label: "Close",
    };
    let cancel = Button::secondary(widget_id::CLOSE, text::CANCEL);
    let save_body: Vec<&str> = text::SAVE_BODY.splitn(2, "{file}").collect();
    let file = Dialogs::world_file_name();
    let score = dialogs.score().map(|score| score.to_string());
    let message = dialogs.message_paragraphs();
    let blocks = match dialog {
        DialogId::NewGame => vec![
            title(text::NEW_GAME_TITLE),
            sheet::text(text::NEW_GAME_BODY),
            Block::Choices {
                legend: text::WORLD_SIZE,
                choices: WORLD_SIZES
                    .iter()
                    .map(|size| Choice {
                        id: WidgetId(widget_id::WORLD_SIZE_FIRST.0 + u64::from(size.size)),
                        name: size.name,
                        note: size.note,
                        checked: size.size == dialogs.world_size(),
                    })
                    .collect(),
            },
            Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::START_NEW_GAME),
                cancel,
            ]),
            Block::Links(vec![
                Link {
                    id: widget_id::SAVE_LINK,
                    label: text::SAVE_LINK,
                    keys: menu_keys(extras, "G"),
                    disabled: !extras.can_save,
                },
                Link {
                    id: widget_id::OPEN_LINK,
                    label: text::OPEN_LINK,
                    keys: menu_keys(extras, "A"),
                    disabled: false,
                },
            ]),
        ],
        DialogId::SaveGame => {
            let mut runs = vec![Run {
                text: save_body.first().copied().unwrap_or_default(),
                strong: false,
            }];
            if let Some(rest) = save_body.get(1) {
                runs.push(Run {
                    text: file,
                    strong: true,
                });
                runs.push(Run {
                    text: rest,
                    strong: false,
                });
            }
            let mut blocks = vec![title(text::SAVE_TITLE), Block::Text(runs)];
            if dialogs.cannot_save() {
                blocks.push(Block::Note(text::CANNOT_SAVE));
            }
            blocks.push(Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::SAVE).disabled(dialogs.cannot_save()),
                cancel,
            ]));
            blocks
        }
        DialogId::OpenGame => vec![
            title(text::OPEN_TITLE),
            sheet::text(text::OPEN_BODY),
            Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::CHOOSE_FILE),
                cancel,
            ]),
        ],
        DialogId::NoJournal => {
            if extras.close_button {
                spec.close = Some(close);
            }
            vec![
                title(text::NO_JOURNAL_TITLE),
                sheet::text(text::NO_JOURNAL_BODY),
                Block::Buttons(vec![Button::primary(widget_id::CONTINUE, text::CONTINUE)]),
            ]
        }
        DialogId::StoryComplete => {
            spec.gold_border = true;
            spec.centered = true;
            spec.gap = 18.0;
            let mut blocks = vec![
                Block::Kicker(text::STORY_COMPLETE_KICKER),
                Block::Title {
                    text: text::STORY_COMPLETE_TITLE,
                    size: 28.0,
                    color: text_color::LIGHT,
                },
            ];
            if let Some(score) = &score {
                blocks.push(Block::Score {
                    value: score,
                    note: text::SCORE_NOTE,
                });
            }
            blocks.push(Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::NEW_GAME),
                Button::secondary(widget_id::REPLAY_STORY, text::REPLAY_STORY).grow(),
            ]));
            blocks
        }
        DialogId::GameOver => vec![
            Block::Title {
                text: text::GAME_OVER_TITLE,
                size: 22.0,
                color: ink::NO_ENTRY,
            },
            sheet::text(text::GAME_OVER_BODY),
            Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::REPLAY_STORY),
                Button::secondary(widget_id::NEW_GAME, text::NEW_GAME).grow(),
            ]),
        ],
        DialogId::GameMessage => {
            spec.width = 460.0;
            if extras.close_button {
                spec.close = Some(close);
            }
            vec![
                Block::Lines {
                    lines: &message,
                    gap: 2.0,
                },
                Block::Buttons(vec![Button::primary(widget_id::CONTINUE, text::CONTINUE)]),
            ]
        }
        DialogId::Help | DialogId::About => return None,
    };
    Some(sheet::build(ctx, &spec, &blocks))
}

/// Ctrl and `letter` as key caps, when the menu keys show.
fn menu_keys(extras: &DialogExtras, letter: &str) -> Vec<Symbol> {
    if !extras.menu_keys {
        return Vec::new();
    }
    vec![
        Symbol::KeyCap(KeyCap::of(extras.ctrl)),
        Symbol::KeyCap(KeyCap::of(letter)),
    ]
}

#[cfg(test)]
mod tests {
    use super::{DIALOG_ORDER, button, dialog_widget, widget_id};
    use crate::dialogs::DialogButton;

    #[test]
    fn control_ids_give_their_buttons() {
        assert_eq!(button(widget_id::CONTINUE), Some(DialogButton::Continue));
        assert_eq!(button(widget_id::CLOSE), Some(DialogButton::Close));
        assert_eq!(
            button(crate::WidgetId(widget_id::WORLD_SIZE_FIRST.0 + 3)),
            Some(DialogButton::WorldSize(3))
        );
        assert_eq!(button(widget_id::WORLD_SIZE_FIRST), None);
        assert_eq!(button(widget_id::DIALOG_FIRST), None);
    }

    #[test]
    fn each_dialog_has_its_own_node_id() {
        let mut ids: Vec<_> = DIALOG_ORDER.iter().map(|&d| dialog_widget(d)).collect();
        ids.dedup();
        assert_eq!(ids.len(), DIALOG_ORDER.len());
    }
}
