//! The input helpers of the Map section: the prompts of each input, the selection
//! directions of the keys and the gamepad, and the accessible name of a place.
//! They came from the deleted world map screen (A57: the Map
//! section of the journal is the only world map).

use da_frontend::{BindingTable, KeyStyle, UiAction};
use da_input::{Control, ControlKind, Direction8, GamepadButton, GamepadStyle, KeyCode, Stick};

use crate::input::detect::InputKind;
use crate::input::gamepad_ids::PadFamily;
use crate::input::prompts::PromptSymbol;
use crate::input::symbols::{KeyCap, MouseSymbol, gamepad_glyph};
use crate::map::{CellView, Direction, SIDE, place_title};

/// The prompt symbols of the Map section for one input, from [`map_prompts`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapPrompts {
    /// "Select a place" (the walk keys, the stick, the left mouse button).
    pub select: Option<PromptSymbol>,
    /// "View details" and "Close details", and "Close" in the bubble.
    pub details: Option<PromptSymbol>,
    /// The symbol on "Read in People".
    pub read: Option<PromptSymbol>,
}

/// The prompts of the Map section for `input`, from the bindings of the player (keyboard)
/// or the fixed buttons of the map (gamepad: A, X; journal decision "Read in People uses
/// X").
#[must_use]
pub fn map_prompts(
    input: InputKind,
    table: &BindingTable,
    family: PadFamily,
    key_style: KeyStyle,
) -> MapPrompts {
    let caps = |action| {
        let chord = table.prompt_chord(action, ControlKind::Keyboard)?;
        Some(
            chord
                .key_caps(key_style, GamepadStyle::Generic)
                .iter()
                .map(|cap| KeyCap::of(cap))
                .collect::<Vec<_>>(),
        )
    };
    let keys = |action| caps(action).map(|chord| PromptSymbol::Keys(vec![chord]));
    let glyph = |button| gamepad_glyph(Control::Gamepad(button), family).map(PromptSymbol::Pad);
    match input {
        InputKind::Keyboard => {
            let walk: Vec<_> = [
                Direction8::Up,
                Direction8::Left,
                Direction8::Down,
                Direction8::Right,
            ]
            .into_iter()
            .filter_map(|direction| caps(UiAction::Walk(direction)))
            .collect();
            MapPrompts {
                select: (!walk.is_empty()).then_some(PromptSymbol::Keys(walk)),
                details: keys(UiAction::Interact),
                read: keys(UiAction::UseItem),
            }
        }
        InputKind::Gamepad => {
            let select = table
                .prompt_chord(UiAction::Walk(Direction8::Up), ControlKind::Gamepad)
                .and_then(|chord| gamepad_glyph(chord.control, family))
                .or_else(|| gamepad_glyph(Control::Stick(Stick::Left, Direction8::Up), family))
                .map(PromptSymbol::Pad);
            MapPrompts {
                select,
                details: glyph(GamepadButton::South),
                read: glyph(GamepadButton::West),
            }
        }
        InputKind::Mouse => MapPrompts {
            select: Some(PromptSymbol::Mouse(MouseSymbol::Left)),
            ..MapPrompts::default()
        },
        InputKind::Touch => MapPrompts::default(),
    }
}

/// The accessible name of a place: its state, its row and column, and the hero.
pub(crate) fn place_name(view: CellView, index: usize, hero: bool) -> String {
    type NameKey = (da_i18n::Language, &'static str, bool, usize, bool);
    thread_local! {
        /// Each build of the Map section names all the places: Fluent made about 10 % of
        /// the journal builds on the Apple TV HD.
        static NAMES: std::cell::RefCell<std::collections::HashMap<NameKey, String>> =
            std::cell::RefCell::default();
    }
    let key = (
        da_i18n::current(),
        place_title(&view),
        view.seal,
        index,
        hero,
    );
    NAMES.with_borrow_mut(|names| {
        names
            .entry(key)
            .or_insert_with(|| new_place_name(view, index, hero))
            .clone()
    })
}

fn new_place_name(view: CellView, index: usize, hero: bool) -> String {
    let mut name = da_i18n::text_with(
        "map-place",
        &[
            ("place", place_title(&view).into()),
            ("row", (index / SIDE + 1).into()),
            ("column", (index % SIDE + 1).into()),
        ],
    );
    if view.seal {
        name = da_i18n::text_with("map-place-needs-item", &[("place", name.as_str().into())]);
    }
    if hero {
        name = da_i18n::text_with("map-place-here", &[("place", name.as_str().into())]);
    }
    name
}

pub(crate) const fn four_way(direction: Direction8) -> Option<Direction> {
    match direction {
        Direction8::Up => Some(Direction::Up),
        Direction8::Down => Some(Direction::Down),
        Direction8::Left => Some(Direction::Left),
        Direction8::Right => Some(Direction::Right),
        _ => None,
    }
}

pub(crate) const fn arrow(code: KeyCode) -> Option<Direction> {
    match code {
        KeyCode::ArrowUp => Some(Direction::Up),
        KeyCode::ArrowDown => Some(Direction::Down),
        KeyCode::ArrowLeft => Some(Direction::Left),
        KeyCode::ArrowRight => Some(Direction::Right),
        _ => None,
    }
}

/// The selection direction of a D-pad button or a left stick direction.
pub(crate) const fn pad_direction(control: Control) -> Option<Direction> {
    match control {
        Control::Gamepad(GamepadButton::DPadUp) => Some(Direction::Up),
        Control::Gamepad(GamepadButton::DPadDown) => Some(Direction::Down),
        Control::Gamepad(GamepadButton::DPadLeft) => Some(Direction::Left),
        Control::Gamepad(GamepadButton::DPadRight) => Some(Direction::Right),
        Control::Stick(Stick::Left, direction) => four_way(direction),
        _ => None,
    }
}
