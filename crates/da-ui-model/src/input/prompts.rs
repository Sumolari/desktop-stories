//! The prompts of the controls legend and the walk hint, for each input. The keyboard and
//! gamepad prompts come from the binding table of the core (`Play::binding_table`: the
//! prompt chord of each action), so they follow the player's own controls. Mouse and touch
//! have fixed prompts (`input-prompts.js` `mouseGame`, `touchGame`).

use std::sync::LazyLock;

use da_frontend::{BindingTable, KeyStyle, UiAction};
use da_input::{ControlKind, Direction8, GamepadStyle};

use super::detect::InputKind;
use super::gamepad_ids::{PadFamily, RemoteKind};
use super::symbols::{KeyCap, MouseSymbol, PadGlyph, RemotePart, gamepad_glyph};

/// The walk actions of the keyboard prompt, in the order of the boards: W A S D.
const WALK_PROMPT_ORDER: [Direction8; 4] = [
    Direction8::Up,
    Direction8::Left,
    Direction8::Down,
    Direction8::Right,
];

/// The actions of the legend after Walk, in the order of the boards, with their text ids.
const GAME_ACTIONS: [(UiAction, &str); 3] = [
    (UiAction::Interact, "prompt-talk-use"),
    (UiAction::Attack, "prompt-attack"),
    (UiAction::Push, "prompt-push"),
];

/// The symbol of a prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptSymbol {
    /// Key chords next to each other; each chord is its caps (for example ⇧ W).
    Keys(Vec<Vec<KeyCap>>),
    Pad(PadGlyph),
    /// Hold this pad button: the glyph and a HOLD tag (push mode of the Siri Remote).
    Hold(PadGlyph),
    Mouse(MouseSymbol),
}

/// One item of the controls legend: a symbol and its plain description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegendItem {
    pub symbol: PromptSymbol,
    pub text: &'static str,
}

fn key_prompt(table: &BindingTable, action: UiAction, key_style: KeyStyle) -> Option<Vec<KeyCap>> {
    let chord = table.prompt_chord(action, ControlKind::Keyboard)?;
    Some(
        chord
            .key_caps(key_style, GamepadStyle::Generic)
            .iter()
            .map(|cap| KeyCap::of(cap))
            .collect(),
    )
}

fn pad_prompt(table: &BindingTable, action: UiAction, family: PadFamily) -> Option<PadGlyph> {
    if let Some(kind) = family.remote() {
        return remote_prompt(action, kind);
    }
    let chord = table.prompt_chord(action, ControlKind::Gamepad)?;
    gamepad_glyph(chord.control, family)
}

/// The part of a Siri Remote for `action` in layout A (`input::remote`): the remote has
/// fixed controls, not the bindings of the player. Map, Journal, Options and the item
/// changes are in the pause menu, so they have no prompt.
const fn remote_prompt(action: UiAction, kind: RemoteKind) -> Option<PadGlyph> {
    let part = match action {
        UiAction::Walk(_) | UiAction::ScrollUp | UiAction::ScrollDown => RemotePart::Directions,
        UiAction::Attack | UiAction::Interact => RemotePart::Press,
        UiAction::UseItem | UiAction::Push => RemotePart::PlayPause,
        UiAction::CloseDialog => RemotePart::Back,
        _ => return None,
    };
    Some(PadGlyph::Remote { kind, part })
}

/// The legend of a Siri Remote (board `TvLayouts`, T1).
fn remote_items(kind: RemoteKind) -> Vec<LegendItem> {
    [
        (RemotePart::Directions, "prompt-walk"),
        (RemotePart::Press, "prompt-attack"),
        (RemotePart::PlayPause, "prompt-push"),
        (RemotePart::Back, "prompt-menu"),
    ]
    .into_iter()
    .map(|(part, text)| {
        let glyph = PadGlyph::Remote { kind, part };
        LegendItem {
            // The item panel tells about a short press of Play/Pause (answer D2).
            symbol: if part == RemotePart::PlayPause {
                PromptSymbol::Hold(glyph)
            } else {
                PromptSymbol::Pad(glyph)
            },
            text: da_i18n::text(text),
        }
    })
    .collect()
}

fn keyboard_items(table: &BindingTable, key_style: KeyStyle) -> Vec<LegendItem> {
    let mut items = Vec::new();
    let walk: Vec<_> = WALK_PROMPT_ORDER
        .iter()
        .filter_map(|&direction| key_prompt(table, UiAction::Walk(direction), key_style))
        .collect();
    if !walk.is_empty() {
        items.push(LegendItem {
            symbol: PromptSymbol::Keys(walk),
            text: da_i18n::text("prompt-walk"),
        });
    }
    for (action, text) in GAME_ACTIONS {
        if let Some(caps) = key_prompt(table, action, key_style) {
            items.push(LegendItem {
                symbol: PromptSymbol::Keys(vec![caps]),
                text: da_i18n::text(text),
            });
        }
    }
    items
}

fn gamepad_items(table: &BindingTable, family: PadFamily) -> Vec<LegendItem> {
    let walk = pad_prompt(table, UiAction::Walk(Direction8::Up), family).map(|glyph| LegendItem {
        symbol: PromptSymbol::Pad(glyph),
        text: da_i18n::text("prompt-walk"),
    });
    let actions = GAME_ACTIONS.iter().filter_map(|&(action, text)| {
        pad_prompt(table, action, family).map(|glyph| LegendItem {
            symbol: PromptSymbol::Pad(glyph),
            text: da_i18n::text(text),
        })
    });
    walk.into_iter().chain(actions).collect()
}

/// The items of the controls legend for `input`. `family` gives the gamepad symbols and
/// `key_style` the key caps. The mouse legend is short: only the two buttons of the game
/// (hold the left button to walk, the right button attacks); the player clicks the items,
/// the corner buttons and Options, which show text labels and no keys. Touch (also a pen)
/// has no legend: the touch controls and the walk hint show instead.
#[must_use]
pub fn legend_items(
    input: InputKind,
    table: &BindingTable,
    family: PadFamily,
    key_style: KeyStyle,
) -> Vec<LegendItem> {
    match input {
        InputKind::Keyboard => keyboard_items(table, key_style),
        InputKind::Gamepad => family
            .remote()
            .map_or_else(|| gamepad_items(table, family), remote_items),
        InputKind::Mouse => vec![
            LegendItem {
                symbol: PromptSymbol::Mouse(MouseSymbol::Left),
                text: da_i18n::text("prompt-hold-walk"),
            },
            LegendItem {
                symbol: PromptSymbol::Mouse(MouseSymbol::Right),
                text: da_i18n::text("prompt-attack"),
            },
        ],
        InputKind::Touch => Vec::new(),
    }
}

/// The prompt of `action` for the keyboard or the gamepad; mouse and touch show none.
#[must_use]
pub fn action_prompt(
    table: &BindingTable,
    action: UiAction,
    input: InputKind,
    family: PadFamily,
    key_style: KeyStyle,
) -> Option<PromptSymbol> {
    match input {
        InputKind::Keyboard => {
            key_prompt(table, action, key_style).map(|caps| PromptSymbol::Keys(vec![caps]))
        }
        InputKind::Gamepad => pad_prompt(table, action, family).map(PromptSymbol::Pad),
        InputKind::Mouse | InputKind::Touch => None,
    }
}

/// [`action_prompt`] for a dialog or a menu, whose controls are always the original ones
/// ([`crate::dialogs::dialog_key`]).
#[must_use]
pub fn menu_prompt(
    action: UiAction,
    input: InputKind,
    family: PadFamily,
    key_style: KeyStyle,
) -> Option<PromptSymbol> {
    static ORIGINAL: LazyLock<BindingTable> = LazyLock::new(BindingTable::default);
    action_prompt(&ORIGINAL, action, input, family, key_style)
}

/// One part of the walk hint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintPart {
    Text(&'static str),
    /// The tap hand, in the place of the word "tap" (decisions/input-mouse-touch.md).
    Tap,
}

/// The walk hint of the touch layouts: "Or [tap] a tile to walk to it".
#[must_use]
pub fn walk_hint_parts() -> [HintPart; 3] {
    [
        HintPart::Text(da_i18n::text("prompt-or")),
        HintPart::Tap,
        HintPart::Text(da_i18n::text("prompt-tile-walk")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_frontend::Chord;
    use da_input::Control;

    /// The bindings of the JS test.
    fn table() -> BindingTable {
        let mut table = BindingTable::default();
        let chords = |symbols: &[&str]| -> Vec<Chord> {
            symbols
                .iter()
                .map(|symbol| Chord::new(Control::from_symbol(symbol).unwrap()))
                .collect()
        };
        let walk = UiAction::Walk;
        table.set(
            walk(Direction8::Up),
            &chords(&["key/KeyW", "stick/left/up"]),
        );
        table.set(walk(Direction8::Down), &chords(&["key/KeyS"]));
        table.set(walk(Direction8::Left), &chords(&["key/KeyA"]));
        table.set(walk(Direction8::Right), &chords(&["key/KeyD"]));
        table.set(UiAction::Interact, &chords(&["key/KeyE", "gamepad/south"]));
        table.set(UiAction::Attack, &chords(&["key/Space", "gamepad/west"]));
        table.set(UiAction::Push, &chords(&["key/ShiftLeft", "gamepad/east"]));
        table
    }

    fn texts(items: &[LegendItem]) -> Vec<&str> {
        items.iter().map(|item| item.text).collect()
    }

    #[test]
    fn the_legend_has_walk_talk_attack_and_push_for_keyboard_and_gamepad() {
        let table = table();
        let names = KeyStyle::Names;
        let generic = PadFamily::Generic;
        let all = ["Walk", "Talk, use", "Attack", "Push"];
        let keyboard = legend_items(InputKind::Keyboard, &table, generic, names);
        assert_eq!(texts(&keyboard), all);
        let pad = legend_items(InputKind::Gamepad, &table, PadFamily::Xbox, names);
        assert_eq!(texts(&pad), all);
        let mouse = legend_items(InputKind::Mouse, &BindingTable::default(), generic, names);
        assert_eq!(texts(&mouse), ["Hold: walk toward the pointer", "Attack"]);
        assert_eq!(legend_items(InputKind::Touch, &table, generic, names), []);
        let text = |text: &str| vec![KeyCap::Text(text.to_owned())];
        assert_eq!(
            keyboard[0].symbol,
            PromptSymbol::Keys(vec![text("W"), text("A"), text("S"), text("D")]),
            "W A S D order"
        );
    }

    #[test]
    fn a_siri_remote_has_its_own_legend_and_no_map_or_journal_prompt() {
        let table = table();
        let names = KeyStyle::Names;
        let items = legend_items(InputKind::Gamepad, &table, PadFamily::SiriRemote, names);
        assert_eq!(texts(&items), ["Walk", "Attack", "Push", "Menu"]);
        let prompt = |action| {
            action_prompt(
                &table,
                action,
                InputKind::Gamepad,
                PadFamily::SiriRemoteTouch,
                names,
            )
        };
        assert_eq!(
            prompt(UiAction::UseItem),
            Some(PromptSymbol::Pad(PadGlyph::Remote {
                kind: RemoteKind::Touch,
                part: RemotePart::PlayPause
            }))
        );
        assert_eq!(prompt(UiAction::Map), None);
        assert_eq!(prompt(UiAction::Journal), None);
    }

    #[test]
    fn gamepad_prompts_use_the_symbols_of_the_pad() {
        let table = table();
        let items = legend_items(
            InputKind::Gamepad,
            &table,
            PadFamily::Nintendo,
            KeyStyle::Names,
        );
        let PromptSymbol::Pad(talk) = items[1].symbol else {
            panic!("a pad symbol");
        };
        assert_eq!(
            talk.cap_text().as_deref(),
            Some("B"),
            "south is B on Nintendo"
        );
        let PromptSymbol::Pad(walk) = items[0].symbol else {
            panic!("a pad symbol");
        };
        assert_eq!(walk.label(), "Left stick");
    }
}
