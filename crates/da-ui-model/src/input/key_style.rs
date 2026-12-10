//! The look of the key symbols in prompts (board `KeyStyles`, answer 24): style D, with the
//! symbols of macOS, on Apple systems and in browsers on macOS; style B elsewhere.

pub use da_frontend::KeyStyle;

/// The key style for the platform name `platform`.
///
/// On the web, the host gives `navigator.userAgentData.platform` when the browser has it
/// ("macOS" in Chromium browsers), else `navigator.platform` (Safari and Firefox give
/// `MacIntel`). Safari on an iPad also gives `MacIntel`, so an iPad gets style D. Safari on
/// an iPhone gives "iPhone" and gets style B, as in the JS UI. The Apple app gives
/// "macOS" on all its systems (macOS, iOS and tvOS get style D, plan section 6.5).
#[must_use]
pub fn key_style(platform: &str) -> KeyStyle {
    let mac = platform
        .get(..3)
        .is_some_and(|start| start.eq_ignore_ascii_case("mac"));
    if mac {
        KeyStyle::MacSymbols
    } else {
        KeyStyle::Names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_style_d_on_macos_b_on_other_systems() {
        assert_eq!(key_style("MacIntel"), KeyStyle::MacSymbols);
        assert_eq!(key_style("macOS"), KeyStyle::MacSymbols);
        assert_eq!(key_style("Win32"), KeyStyle::Names);
        assert_eq!(key_style("Linux"), KeyStyle::Names);
        assert_eq!(key_style("iPhone"), KeyStyle::Names);
        assert_eq!(key_style(""), KeyStyle::Names);
    }
}
