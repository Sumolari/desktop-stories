//! Text in the game data uses the Windows-1252 code page.

/// Characters for bytes 0x80–0x9F. The five unused bytes become U+FFFD.
const HIGH_CONTROL_RANGE: [char; 32] = [
    '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
    '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}',
    'ž', 'Ÿ',
];

#[must_use]
pub fn decode_windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| match byte {
            0x80..=0x9F => HIGH_CONTROL_RANGE[usize::from(byte - 0x80)],
            // Other bytes have the same value as their Unicode code point.
            _ => char::from(byte),
        })
        .collect()
}

/// Decodes a fixed-length text field that ends at the first zero byte, if there is one.
#[must_use]
pub fn decode_fixed(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    decode_windows_1252(&field[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_spanish_letters() {
        assert_eq!(
            decode_windows_1252(b"Gan\xFAa T\xF3sca \xCDdolo"),
            "Ganúa Tósca Ídolo"
        );
    }

    #[test]
    fn decodes_high_control_range() {
        assert_eq!(decode_windows_1252(b"\x80\x93x\x94\x81"), "€“x”\u{FFFD}");
    }

    #[test]
    fn fixed_field_stops_at_zero_byte() {
        assert_eq!(decode_fixed(b"Puzzle1\0e\0\xCD\xCD"), "Puzzle1");
        assert_eq!(decode_fixed(b"Full"), "Full");
    }
}
