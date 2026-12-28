//! The text of the game files is in the Windows code page of their language.

use encoding_rs::Encoding;

use crate::language::TextLanguage;

/// Characters for bytes 0x80–0x9F of Windows-1252. The five unused bytes become U+FFFD.
const HIGH_CONTROL_RANGE: [char; 32] = [
    '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
    '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}',
    'ž', 'Ÿ',
];

/// The code page of the texts of a game file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CodePage {
    #[default]
    Windows1252,
    /// Windows-932, Shift JIS.
    Japanese,
}

impl CodePage {
    /// The Windows code page for programs in `language`.
    #[must_use]
    pub const fn of(language: TextLanguage) -> Self {
        match language {
            TextLanguage::Japanese => Self::Japanese,
            _ => Self::Windows1252,
        }
    }

    #[must_use]
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Windows1252 => decode_windows_1252(bytes),
            Self::Japanese => decode_with(encoding_rs::SHIFT_JIS, bytes),
        }
    }

    /// Decodes a fixed-length text field that ends at the first zero byte, if there is one.
    #[must_use]
    pub fn decode_fixed(self, field: &[u8]) -> String {
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        self.decode(&field[..end])
    }
}

fn decode_with(encoding: &'static Encoding, bytes: &[u8]) -> String {
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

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
        let page = CodePage::Windows1252;
        assert_eq!(page.decode_fixed(b"Puzzle1\0e\0\xCD\xCD"), "Puzzle1");
        assert_eq!(page.decode_fixed(b"Full"), "Full");
    }

    #[test]
    fn decodes_japanese() {
        let page = CodePage::of(TextLanguage::Japanese);
        assert_eq!(page.decode_fixed(b"\x83\x89\x83\x43\x83\x67A\0"), "ライトA");
    }
}
