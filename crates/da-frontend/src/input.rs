//! The actions of the front ends, their default controls on each device, and the help
//! texts that come from these controls.

use std::fmt::Write as _;

use da_engine::Buttons;
use da_input::{
    Bindings, Control, ControlKind, Direction8, GamepadButton, GamepadStyle, KeyCode, Stick,
};

use crate::TOGGLES;
use crate::toggles::Toggle;
use crate::ui_bindings::UiAction;

/// What a control or a program can do in [`crate::Play`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Holds buttons of the game. The original game uses the arrows, and Home, Page Up,
    /// End and Page Down for the diagonals, to walk (also the number pad with Num Lock
    /// off); Shift to push and pull; and Space or Insert to attack and to take a found
    /// item. Texts close in a window of their own, with Enter and not with Space; the
    /// engine closes them with the action button.
    Button(Buttons),
    /// Equips the next weapon of the game. It does not check the inventory.
    NextWeapon,
    /// Adds the test items to the inventory.
    TestItems,
    /// Puts the locator ("Mapa") first in the inventory, so that the map opens.
    GiveMap,
    /// Writes the inventory to the log.
    Inventory,
    /// Drops the inventory item at this index on the hero.
    DropItem(usize),
    /// In [`crate::UiMode::Modern`]: uses the selected item on the hero
    /// ([`crate::Play::use_selected_on_hero`]).
    UseSelectedItem,
    /// In [`crate::UiMode::Modern`]: puts the selected item back.
    DeselectItem,
    /// Makes the game faster or slower.
    Faster,
    Slower,
    /// "Pausa" (P in the original): the game pauses, or goes on.
    Pause,
    /// Starts a new game in the next or previous zone.
    NextZone,
    PreviousZone,
    /// Starts a new game in a new generated world ("Nuevo Mundo", Ctrl+N in the original).
    NewWorld,
    /// Starts a new game in a debug world: the goal zone is right of the start zone.
    DebugWorld,
    /// Shows the start-up image.
    StartupImage,
    /// Turns a toggle on or off.
    FlipToggle(Toggle),
    /// Selects the next synthesizer of the music.
    NextSynthesizer,
    /// An action of [`crate::UiMode::Modern`] without a game button (see
    /// [`crate::BindingTable`]).
    Ui(UiAction),
}

/// The walk buttons, in the order of [`Direction8::ALL`].
pub(crate) const WALK: [Buttons; 8] = [
    Buttons::UP,
    Buttons::UP_RIGHT,
    Buttons::RIGHT,
    Buttons::DOWN_RIGHT,
    Buttons::DOWN,
    Buttons::DOWN_LEFT,
    Buttons::LEFT,
    Buttons::UP_LEFT,
];

impl Action {
    /// Whether the action walks, which also leaves the start-up image.
    #[must_use]
    pub fn walks(self) -> bool {
        matches!(self, Self::Button(button) if WALK.contains(&button))
    }

    /// The text for the player.
    #[must_use]
    pub fn description(self) -> String {
        match self {
            Self::Button(button) => button_description(button),
            Self::NextWeapon => "equip the next weapon (no inventory check)".to_owned(),
            Self::TestItems => {
                "give test items (Hierbabuena, Botiquín, Plátanos, Tequila)".to_owned()
            }
            Self::GiveMap => "give the map (the locator) as the first item".to_owned(),
            Self::Inventory => "show the inventory".to_owned(),
            Self::DropItem(index) => format!("drop inventory item {} on the hero", index + 1),
            Self::UseSelectedItem => "use the selected item on the hero".to_owned(),
            Self::DeselectItem => "put the selected item back".to_owned(),
            Self::Faster => "faster game (tick length down to 96 ms)".to_owned(),
            Self::Slower => "slower game (tick length up to 185 ms)".to_owned(),
            Self::NextZone => "next zone".to_owned(),
            Self::PreviousZone => "previous zone".to_owned(),
            Self::Pause => "pause, or go on (\"Pausa\")".to_owned(),
            Self::NewWorld => {
                "new world (\"Nuevo Mundo\": during a game, it asks first)".to_owned()
            }
            Self::DebugWorld => "debug world: the goal zone right of the start".to_owned(),
            Self::StartupImage => "start-up image".to_owned(),
            Self::NextSynthesizer => "next music synthesizer".to_owned(),
            Self::FlipToggle(toggle) => {
                let info = toggle.info();
                let default = if info.default { "on" } else { "off" };
                format!("{} on or off (default {default})", info.name)
            }
            Self::Ui(action) => action.description(),
        }
    }
}

fn button_description(button: Buttons) -> String {
    if let Some(index) = WALK.iter().position(|&walk| walk == button) {
        let direction = Direction8::ALL[index].name().replace('-', " and ");
        return format!("walk {direction} (hold to keep walking)");
    }
    match button {
        Buttons::ACTION => "close a text".to_owned(),
        Buttons::ATTACK => "attack, take a found item".to_owned(),
        Buttons::PUSH => "hold to push and pull".to_owned(),
        Buttons::MAP => "open and close the world map".to_owned(),
        other => format!("game buttons {other:?}"),
    }
}

/// The controls of the original game, the debug keys, and a gamepad.
#[must_use]
pub fn default_bindings() -> Bindings<Action> {
    let mut bindings = Bindings::new();
    let walk_keys = [
        KeyCode::ArrowUp,
        KeyCode::PageUp,
        KeyCode::ArrowRight,
        KeyCode::PageDown,
        KeyCode::ArrowDown,
        KeyCode::End,
        KeyCode::ArrowLeft,
        KeyCode::Home,
    ];
    let pad_walk = [
        GamepadButton::DPadUp,
        GamepadButton::DPadRight,
        GamepadButton::DPadDown,
        GamepadButton::DPadLeft,
    ];
    for ((key, direction), button) in walk_keys.into_iter().zip(Direction8::ALL).zip(WALK) {
        bindings
            .bind(Control::Key(key), Action::Button(button))
            .bind(
                Control::Stick(Stick::Left, direction),
                Action::Button(button),
            );
    }
    for (pad, button) in pad_walk.into_iter().zip(WALK.into_iter().step_by(2)) {
        bindings.bind(Control::Gamepad(pad), Action::Button(button));
    }
    let buttons = [
        (Control::Key(KeyCode::Space), Buttons::ATTACK),
        (Control::Key(KeyCode::Enter), Buttons::ACTION),
        (Control::Key(KeyCode::NumpadEnter), Buttons::ACTION),
        (Control::Key(KeyCode::ShiftLeft), Buttons::PUSH),
        (Control::Key(KeyCode::ShiftRight), Buttons::PUSH),
        (Control::Key(KeyCode::Insert), Buttons::ATTACK),
        (Control::Key(KeyCode::KeyA), Buttons::ATTACK),
        (Control::Key(KeyCode::KeyM), Buttons::MAP),
        (Control::Key(KeyCode::Escape), Buttons::CANCEL),
        (Control::Gamepad(GamepadButton::South), Buttons::ATTACK),
        (Control::Gamepad(GamepadButton::East), Buttons::ACTION),
        (Control::Gamepad(GamepadButton::West), Buttons::ATTACK),
        (
            Control::Gamepad(GamepadButton::RightTrigger),
            Buttons::ATTACK,
        ),
        (Control::Gamepad(GamepadButton::LeftShoulder), Buttons::PUSH),
        (
            Control::Gamepad(GamepadButton::RightShoulder),
            Buttons::PUSH,
        ),
        (Control::Gamepad(GamepadButton::LeftTrigger), Buttons::PUSH),
    ];
    for (control, button) in buttons {
        bindings.bind(control, Action::Button(button));
    }
    let others = [
        (Control::Char('w'), Action::NextWeapon),
        (Control::Char('g'), Action::TestItems),
        (Control::Char('l'), Action::GiveMap),
        (Control::Char('i'), Action::Inventory),
        (Control::Char('+'), Action::Faster),
        (Control::Char('='), Action::Faster),
        (Control::Key(KeyCode::NumpadAdd), Action::Faster),
        (Control::Char('-'), Action::Slower),
        (Control::Key(KeyCode::NumpadSubtract), Action::Slower),
        (Control::Char('p'), Action::Pause),
        (Control::Char('o'), Action::PreviousZone),
        (Control::Char('n'), Action::NextZone),
        (Control::Char('b'), Action::NewWorld),
        (Control::Char('v'), Action::DebugWorld),
        (Control::Char('h'), Action::StartupImage),
        (Control::Char('y'), Action::NextSynthesizer),
    ];
    for (control, action) in others {
        bindings.bind(control, action);
    }
    for (index, digit) in ('1'..='9').enumerate() {
        bindings.bind(Control::Char(digit), Action::DropItem(index));
    }
    for info in TOGGLES {
        bindings.bind(Control::Char(info.key), Action::FlipToggle(info.toggle));
    }
    bindings
}

/// One line for each action with controls of `kind`: the labels of the controls, then
/// the description of the action. Lines of [`Action::DropItem`] become one line.
#[must_use]
pub fn help_lines(
    bindings: &Bindings<Action>,
    kind: ControlKind,
    style: GamepadStyle,
) -> Vec<(Vec<String>, String)> {
    let mut lines = Vec::new();
    let mut drop_items = false;
    for line in bindings.help(kind, style) {
        if let Action::DropItem(_) = line.action {
            if !drop_items {
                drop_items = true;
                lines.push((
                    vec!["1 to 9".to_owned()],
                    "drop that inventory item on the hero".to_owned(),
                ));
            }
            continue;
        }
        lines.push((line.labels, line.action.description()));
    }
    lines
}

/// The shortcut keys of menu commands of the original that [`crate::Play::key`] knows. They
/// are not bindings: as in the original, they do not change.
pub const MENU_KEYS: [(&str, &str); 13] = [
    ("Ctrl+S", "sound on or off"),
    ("Ctrl+M", "music on or off"),
    ("Ctrl+N", "new world, after a question"),
    ("Ctrl+R", "replay the story: a new world with the same goal"),
    ("Ctrl+A", "open a world file, after a question"),
    ("Ctrl+G", "save the world to a file"),
    ("Ctrl+E", "hide: minimize the window"),
    ("Ctrl+D", "difficulty of the fights"),
    ("Ctrl+V", "game speed"),
    ("Ctrl+O", "size of the next world"),
    ("Ctrl+L", "quit, after a question"),
    ("Ctrl+F8", "state information"),
    ("Ctrl+C", "about the game"),
];

/// The help of the keyboard and the mouse, as one text.
#[must_use]
pub fn key_help(bindings: &Bindings<Action>) -> String {
    let mut text = String::from(
        "left mouse button = walk towards the cursor, right mouse button = attack, with Num \
         Lock off the number pad walks and 0 attacks",
    );
    for (key, description) in MENU_KEYS {
        let _ = write!(text, ", {key} = {description}");
    }
    for (labels, description) in help_lines(bindings, ControlKind::Keyboard, GamepadStyle::Generic)
    {
        let _ = write!(text, ", {} = {description}", labels.join(" or "));
    }
    text
}

/// The help of a gamepad of `style`, as one text.
#[must_use]
pub fn gamepad_help(bindings: &Bindings<Action>, style: GamepadStyle) -> String {
    help_lines(bindings, ControlKind::Gamepad, style)
        .into_iter()
        .map(|(labels, description)| format!("{} = {description}", labels.join(" or ")))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_comes_from_the_bindings() {
        let bindings = default_bindings();
        let keys = key_help(&bindings);
        assert!(
            keys.contains(", ↑ = walk up (hold to keep walking)"),
            "{keys}"
        );
        assert!(keys.contains(", Home = walk up and left"), "{keys}");
        assert!(
            keys.contains(", Space or Insert or A = attack, take a found item,"),
            "{keys}"
        );
        assert!(
            keys.contains(", Enter or Num Enter = close a text"),
            "{keys}"
        );
        assert!(
            keys.contains(", 1 to 9 = drop that inventory item"),
            "{keys}"
        );
        assert!(keys.contains(", M = smooth-movement on or off"), "{keys}");
        let pad = gamepad_help(&bindings, GamepadStyle::PlayStation);
        assert!(
            pad.starts_with("Left stick ↑ or D-pad ↑ = walk up"),
            "{pad}"
        );
        assert!(
            pad.contains("✕ or □ or R2 = attack, take a found item"),
            "{pad}"
        );
    }

    #[test]
    fn every_walk_direction_has_a_key_and_a_stick_direction() {
        let bindings = default_bindings();
        for button in WALK {
            let controls: Vec<_> = bindings.controls(Action::Button(button)).collect();
            assert!(
                controls
                    .iter()
                    .any(|control| matches!(control, Control::Key(_)))
            );
            assert!(
                controls
                    .iter()
                    .any(|control| matches!(control, Control::Stick(..)))
            );
        }
    }
}
