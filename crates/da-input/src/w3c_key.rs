//! Keys named as the W3C UI Events give them: the place of the key (`code`, for example
//! `KeyA`) and the text that it types (`key`, for example `q` on a French keyboard). A
//! browser gives these names directly; a native shell can give the same names.

use crate::KeyCode;

/// The key place and the typed character of a key event with these W3C names.
///
/// The game buttons use the place of the key on the keyboard (`code`), as the original
/// game; the other keys use the character on the key (`key`), so that `+` works on every
/// keyboard layout. With Num Lock off, the number pad keys give the arrows, Home, Page
/// Up, End, Page Down and Insert as `key`, and act as these keys, as for the original
/// game.
#[must_use]
pub fn w3c_key(code: &str, key: &str) -> (Option<KeyCode>, Option<char>) {
    let num_pad_navigation = (code.starts_with("Numpad") && code != "NumpadEnter")
        .then(|| KeyCode::from_code(key))
        .flatten();
    let place = num_pad_navigation.or_else(|| KeyCode::from_code(code));
    let mut characters = key.chars();
    let character = match (characters.next(), characters.next()) {
        (Some(character), None) => Some(character),
        _ => None,
    };
    (place, character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_use_their_place_or_their_character() {
        assert_eq!(w3c_key("KeyA", "q"), (Some(KeyCode::KeyA), Some('q')));
        assert_eq!(w3c_key("Numpad7", "Home"), (Some(KeyCode::Home), None));
        assert_eq!(w3c_key("Numpad0", "Insert"), (Some(KeyCode::Insert), None));
        assert_eq!(
            w3c_key("Numpad8", "8"),
            (Some(KeyCode::Numpad8), Some('8')),
            "Num Lock on"
        );
        assert_eq!(w3c_key("Space", " "), (Some(KeyCode::Space), Some(' ')));
        assert_eq!(w3c_key("Fn", "Unidentified"), (None, None));
    }
}
