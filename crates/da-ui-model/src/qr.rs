//! QR codes for Share files: the address of the file server with its code, so that a
//! phone opens the page with no typing.

use qrcodegen::{QrCode, QrCodeEcc};

/// The modules of a QR code, `size × size`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrModules {
    pub size: usize,
    dark: Vec<bool>,
}

impl QrModules {
    /// Whether the module at column `x` and row `y` is dark.
    #[must_use]
    pub fn dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.dark[y * self.size + x]
    }
}

/// The QR code of `text` (medium error correction), or `None` when it is too long.
#[must_use]
pub fn modules(text: &str) -> Option<QrModules> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let modules = code.size();
    let size = usize::try_from(modules).ok()?;
    let dark = (0..modules)
        .flat_map(|y| (0..modules).map(move |x| (x, y)))
        .map(|(x, y)| code.get_module(x, y))
        .collect();
    Some(QrModules { size, dark })
}

#[cfg(test)]
mod tests {
    use super::modules;

    #[test]
    fn an_address_gives_a_square_code_with_its_finder_corners() {
        let code = modules("http://192.168.1.20:8080/?code=123456").expect("a code");
        assert!(code.size >= 21);
        // The finder patterns: dark corners at the top left, top right and bottom left.
        assert!(code.dark(0, 0) && code.dark(code.size - 1, 0) && code.dark(0, code.size - 1));
        assert!(!code.dark(code.size - 1, code.size - 1) || code.size > 21);
        assert!(!code.dark(code.size, 0));
    }
}
