//! The W3C names (`KeyboardEvent.code` and `key`) of the SDL keys.

use da_input::KeyCode;
use da_ui_model::input::{InputEvent, Mods};
use sdl3::keyboard::{Keycode, Mod, Scancode};

const CODES: [(Scancode, KeyCode); 96] = [
    (Scancode::A, KeyCode::KeyA),
    (Scancode::B, KeyCode::KeyB),
    (Scancode::C, KeyCode::KeyC),
    (Scancode::D, KeyCode::KeyD),
    (Scancode::E, KeyCode::KeyE),
    (Scancode::F, KeyCode::KeyF),
    (Scancode::G, KeyCode::KeyG),
    (Scancode::H, KeyCode::KeyH),
    (Scancode::I, KeyCode::KeyI),
    (Scancode::J, KeyCode::KeyJ),
    (Scancode::K, KeyCode::KeyK),
    (Scancode::L, KeyCode::KeyL),
    (Scancode::M, KeyCode::KeyM),
    (Scancode::N, KeyCode::KeyN),
    (Scancode::O, KeyCode::KeyO),
    (Scancode::P, KeyCode::KeyP),
    (Scancode::Q, KeyCode::KeyQ),
    (Scancode::R, KeyCode::KeyR),
    (Scancode::S, KeyCode::KeyS),
    (Scancode::T, KeyCode::KeyT),
    (Scancode::U, KeyCode::KeyU),
    (Scancode::V, KeyCode::KeyV),
    (Scancode::W, KeyCode::KeyW),
    (Scancode::X, KeyCode::KeyX),
    (Scancode::Y, KeyCode::KeyY),
    (Scancode::Z, KeyCode::KeyZ),
    (Scancode::_0, KeyCode::Digit0),
    (Scancode::_1, KeyCode::Digit1),
    (Scancode::_2, KeyCode::Digit2),
    (Scancode::_3, KeyCode::Digit3),
    (Scancode::_4, KeyCode::Digit4),
    (Scancode::_5, KeyCode::Digit5),
    (Scancode::_6, KeyCode::Digit6),
    (Scancode::_7, KeyCode::Digit7),
    (Scancode::_8, KeyCode::Digit8),
    (Scancode::_9, KeyCode::Digit9),
    (Scancode::Up, KeyCode::ArrowUp),
    (Scancode::Down, KeyCode::ArrowDown),
    (Scancode::Left, KeyCode::ArrowLeft),
    (Scancode::Right, KeyCode::ArrowRight),
    (Scancode::Home, KeyCode::Home),
    (Scancode::End, KeyCode::End),
    (Scancode::PageUp, KeyCode::PageUp),
    (Scancode::PageDown, KeyCode::PageDown),
    (Scancode::Insert, KeyCode::Insert),
    (Scancode::Delete, KeyCode::Delete),
    (Scancode::Space, KeyCode::Space),
    (Scancode::Return, KeyCode::Enter),
    (Scancode::Escape, KeyCode::Escape),
    (Scancode::Tab, KeyCode::Tab),
    (Scancode::Backspace, KeyCode::Backspace),
    (Scancode::LShift, KeyCode::ShiftLeft),
    (Scancode::RShift, KeyCode::ShiftRight),
    (Scancode::LCtrl, KeyCode::ControlLeft),
    (Scancode::RCtrl, KeyCode::ControlRight),
    (Scancode::LAlt, KeyCode::AltLeft),
    (Scancode::RAlt, KeyCode::AltRight),
    (Scancode::LGui, KeyCode::MetaLeft),
    (Scancode::RGui, KeyCode::MetaRight),
    (Scancode::Kp0, KeyCode::Numpad0),
    (Scancode::Kp1, KeyCode::Numpad1),
    (Scancode::Kp2, KeyCode::Numpad2),
    (Scancode::Kp3, KeyCode::Numpad3),
    (Scancode::Kp4, KeyCode::Numpad4),
    (Scancode::Kp5, KeyCode::Numpad5),
    (Scancode::Kp6, KeyCode::Numpad6),
    (Scancode::Kp7, KeyCode::Numpad7),
    (Scancode::Kp8, KeyCode::Numpad8),
    (Scancode::Kp9, KeyCode::Numpad9),
    (Scancode::KpEnter, KeyCode::NumpadEnter),
    (Scancode::KpPlus, KeyCode::NumpadAdd),
    (Scancode::KpMinus, KeyCode::NumpadSubtract),
    (Scancode::KpPeriod, KeyCode::NumpadDecimal),
    (Scancode::Minus, KeyCode::Minus),
    (Scancode::Equals, KeyCode::Equal),
    (Scancode::LeftBracket, KeyCode::BracketLeft),
    (Scancode::RightBracket, KeyCode::BracketRight),
    (Scancode::Semicolon, KeyCode::Semicolon),
    (Scancode::Apostrophe, KeyCode::Quote),
    (Scancode::Comma, KeyCode::Comma),
    (Scancode::Period, KeyCode::Period),
    (Scancode::Slash, KeyCode::Slash),
    (Scancode::Backslash, KeyCode::Backslash),
    (Scancode::Grave, KeyCode::Backquote),
    (Scancode::F1, KeyCode::F1),
    (Scancode::F2, KeyCode::F2),
    (Scancode::F3, KeyCode::F3),
    (Scancode::F4, KeyCode::F4),
    (Scancode::F5, KeyCode::F5),
    (Scancode::F6, KeyCode::F6),
    (Scancode::F7, KeyCode::F7),
    (Scancode::F8, KeyCode::F8),
    (Scancode::F9, KeyCode::F9),
    (Scancode::F10, KeyCode::F10),
    (Scancode::F11, KeyCode::F11),
    (Scancode::F12, KeyCode::F12),
];

/// The key event of a key of the window; `None` for a key that the game does not know.
pub fn event(
    scancode: Option<Scancode>,
    keycode: Option<Keycode>,
    mods: Mod,
    down: bool,
    repeat: bool,
) -> Option<InputEvent> {
    let scancode = scancode?;
    let code = CODES
        .iter()
        .find(|(known, _)| *known == scancode)
        .map(|&(_, code)| code)?;
    let has = |either: Mod| mods.intersects(either);
    let text = Keycode::from_scancode(scancode, mods, false)
        .or(keycode)
        .and_then(character);
    Some(InputEvent::Key {
        code: code.code().to_owned(),
        key: key(
            code,
            text,
            has(Mod::LSHIFTMOD | Mod::RSHIFTMOD),
            has(Mod::NUMMOD),
        ),
        down,
        repeat,
        mods: Mods {
            shift: has(Mod::LSHIFTMOD | Mod::RSHIFTMOD),
            ctrl: has(Mod::LCTRLMOD | Mod::RCTRLMOD),
            alt: has(Mod::LALTMOD | Mod::RALTMOD),
            meta: has(Mod::LGUIMOD | Mod::RGUIMOD),
        },
    })
}

/// The character of a key that gives text: SDL key codes of such keys are the character.
fn character(keycode: Keycode) -> Option<char> {
    char::from_u32(keycode.to_ll().0).filter(|character| !character.is_control())
}

/// The W3C `key` of the key `code` that gives the character `text`.
fn key(code: KeyCode, text: Option<char>, shift: bool, num_lock: bool) -> String {
    let code = code.with_num_lock(num_lock);
    let name = code.code();
    match name {
        "Space" => " ".to_owned(),
        "NumpadEnter" => "Enter".to_owned(),
        "NumpadAdd" => "+".to_owned(),
        "NumpadSubtract" => "-".to_owned(),
        "NumpadDecimal" => ".".to_owned(),
        _ => {
            if let Some(digit) = name.strip_prefix("Numpad") {
                return digit.to_owned();
            }
            for modifier in ["Shift", "Control", "Alt", "Meta"] {
                if name.starts_with(modifier) {
                    return modifier.to_owned();
                }
            }
            if name.starts_with("Key") || name.starts_with("Digit") || is_symbol(code) {
                return text.map_or_else(
                    || "Unidentified".to_owned(),
                    |text| {
                        if shift {
                            text.to_uppercase().collect()
                        } else {
                            text.to_string()
                        }
                    },
                );
            }
            name.to_owned()
        }
    }
}

const fn is_symbol(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::Minus
            | KeyCode::Equal
            | KeyCode::BracketLeft
            | KeyCode::BracketRight
            | KeyCode::Semicolon
            | KeyCode::Quote
            | KeyCode::Comma
            | KeyCode::Period
            | KeyCode::Slash
            | KeyCode::Backslash
            | KeyCode::Backquote
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_of_the_game_has_one_scancode() {
        for code in KeyCode::ALL {
            let count = CODES.iter().filter(|(_, known)| known == code).count();
            assert_eq!(count, 1, "{code:?}");
        }
    }

    #[test]
    fn a_key_gives_its_text_or_its_name() {
        assert_eq!(key(KeyCode::KeyA, Some('q'), false, true), "q");
        assert_eq!(key(KeyCode::KeyA, Some('q'), true, true), "Q");
        assert_eq!(key(KeyCode::Digit1, Some('!'), true, true), "!");
        assert_eq!(key(KeyCode::Minus, None, false, true), "Unidentified");
        assert_eq!(key(KeyCode::Space, Some(' '), false, true), " ");
        assert_eq!(key(KeyCode::Enter, None, false, true), "Enter");
        assert_eq!(key(KeyCode::F1, None, false, true), "F1");
        assert_eq!(key(KeyCode::ControlRight, None, false, true), "Control");
    }

    #[test]
    fn the_number_pad_follows_num_lock() {
        assert_eq!(key(KeyCode::Numpad7, None, false, true), "7");
        assert_eq!(key(KeyCode::Numpad7, None, false, false), "Home");
        assert_eq!(key(KeyCode::NumpadDecimal, None, false, false), "Delete");
        assert_eq!(key(KeyCode::NumpadEnter, None, false, false), "Enter");
    }
}
