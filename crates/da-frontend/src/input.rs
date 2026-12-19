//! The actions of the front ends, their default controls on each device, and the help
//! texts that come from these controls.

use da_engine::Buttons;
use da_input::{Bindings, Control, Direction8, KeyCode};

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
    /// Selects the inventory item at this index, or puts it back
    /// ([`crate::Play::select_item`]).
    DropItem(usize),
    /// Uses the selected item on the hero
    /// ([`crate::Play::use_selected_on_hero`]).
    UseSelectedItem,
    /// Puts the selected item back.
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
    /// An action without a game button (see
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

/// The debug keys: the new UI gives them only in debug mode (see
/// [`crate::ui_bindings`]).
#[must_use]
pub fn debug_bindings() -> Bindings<Action> {
    let mut bindings = Bindings::new();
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
    for info in TOGGLES {
        bindings.bind(Control::Char(info.key), Action::FlipToggle(info.toggle));
    }
    bindings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_debug_keys_give_no_game_control() {
        let bindings = debug_bindings();
        for key in ["w", "g", "1", "m"] {
            let control = Control::Char(key.chars().next().expect("a character"));
            assert!(
                bindings
                    .actions(control)
                    .all(|action| !matches!(action, Action::Button(_) | Action::DropItem(_))),
                "{key}"
            );
        }
        assert!(
            bindings
                .actions(Control::Char('g'))
                .any(|action| action == Action::TestItems)
        );
        assert_eq!(bindings.actions(Control::Key(KeyCode::Space)).count(), 0);
    }
}
