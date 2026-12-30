//! The symbol family of a gamepad from its id string. Browsers write the id in different
//! ways: Chromium `DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)`,
//! Firefox `054c-0ce6-DualSense Wireless Controller`, or only a name. SDL and
//! `GCController` give a name. The face-button families agree with
//! `da_input::GamepadStyle::from_name`, which names the buttons in the texts of the core;
//! the symbol family adds the pads that look different (`DualSense`, Steam Deck, Steam
//! Controller). Each pad shows its own native symbols (decisions/input-gamepad.md).

/// The symbol family of a pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadFamily {
    Xbox,
    DualShock,
    DualSense,
    Nintendo,
    SteamDeck,
    SteamController,
    /// The first Steam Controller: two round trackpads and one stick.
    SteamController2015,
    /// The Siri Remote of the 2nd generation and later: a clickpad, Back and Play/Pause.
    SiriRemote,
    /// The Siri Remote of the 1st generation: a touch surface, MENU and Play/Pause.
    SiriRemoteTouch,
    Generic,
}

/// The ids that an Apple TV host gives for the two kinds of Siri Remote. These ids are a
/// convention of this program: the host maps `GCController.productCategory` to them.
pub const SIRI_REMOTE_ID: &str = "Siri Remote (2nd generation)";
pub const SIRI_REMOTE_TOUCH_ID: &str = "Siri Remote (1st generation)";

/// The touch area of a Siri Remote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RemoteKind {
    /// The clickpad of the 2nd generation: edge clicks and swipes.
    Clickpad,
    /// The flat touch surface of the 1st generation: it clicks as one button.
    Touch,
}

impl PadFamily {
    /// The kind of Siri Remote, or `None` for a gamepad.
    #[must_use]
    pub const fn remote(self) -> Option<RemoteKind> {
        match self {
            Self::SiriRemote => Some(RemoteKind::Clickpad),
            Self::SiriRemoteTouch => Some(RemoteKind::Touch),
            _ => None,
        }
    }
}

impl RemoteKind {
    /// The pad family of this kind of Siri Remote.
    #[must_use]
    pub const fn family(self) -> PadFamily {
        match self {
            Self::Clickpad => PadFamily::SiriRemote,
            Self::Touch => PadFamily::SiriRemoteTouch,
        }
    }
}

const SONY: u16 = 0x054c;
const NINTENDO: u16 = 0x057e;
const MICROSOFT: u16 = 0x045e;
const VALVE: u16 = 0x28de;
/// USB product numbers: `DualSense` and `DualSense` Edge; Steam Deck; Steam Controller (2026),
/// wired, Bluetooth and its two receivers, from `usb_ids.h` of SDL; Steam Controller (2015),
/// wired and wireless. Not checked with real pads.
const DUALSENSE_PRODUCTS: [u16; 2] = [0x0ce6, 0x0df2];
const STEAM_DECK_PRODUCTS: [u16; 1] = [0x1205];
const STEAM_CONTROLLER_PRODUCTS: [u16; 4] = [0x1302, 0x1303, 0x1304, 0x1305];
const STEAM_CONTROLLER_2015_PRODUCTS: [u16; 2] = [0x1102, 0x1142];

/// The USB vendor and product numbers of a gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VendorProduct {
    pub vendor: u16,
    pub product: u16,
}

/// The hex number of `digits` (1 to 4 hex digits only).
fn hex(digits: &str) -> Option<u16> {
    let valid = (1..=4).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_hexdigit());
    valid
        .then(|| u16::from_str_radix(digits, 16).ok())
        .flatten()
}

/// The number of the first 4 hex digits of `text`, and the text after them.
fn four_hex(text: &str) -> Option<(u16, &str)> {
    let value = text.get(..4).and_then(hex)?;
    Some((value, &text[4..]))
}

/// The Chromium form: "vendor:" spaces, 4 hex digits, spaces, "product:" spaces, 4 hex
/// digits, anywhere in the id, in any case.
fn chromium(id: &str) -> Option<VendorProduct> {
    let lower = id.to_ascii_lowercase();
    lower.match_indices("vendor:").find_map(|(at, word)| {
        let rest = lower[at + word.len()..].trim_start();
        let (vendor, rest) = four_hex(rest)?;
        let after_space = rest.trim_start();
        if after_space.len() == rest.len() {
            return None;
        }
        let rest = after_space.strip_prefix("product:")?.trim_start();
        let (product, _) = four_hex(rest)?;
        Some(VendorProduct { vendor, product })
    })
}

/// The Firefox form: 1 to 4 hex digits, "-", 1 to 4 hex digits, "-" at the start.
fn firefox(id: &str) -> Option<VendorProduct> {
    let mut parts = id.splitn(3, '-');
    let vendor = hex(parts.next()?)?;
    let product = hex(parts.next()?)?;
    parts.next()?;
    Some(VendorProduct { vendor, product })
}

/// The USB vendor and product numbers in a gamepad id, if it has them.
#[must_use]
pub fn vendor_product(id: &str) -> Option<VendorProduct> {
    chromium(id).or_else(|| firefox(id))
}

/// The symbol family of the gamepad with the id `id`.
#[must_use]
pub fn gamepad_family(id: &str) -> PadFamily {
    let name = id.to_lowercase();
    let usb = vendor_product(id);
    let is = |vendor: u16, products: &[u16]| {
        usb.is_some_and(|usb| usb.vendor == vendor && products.contains(&usb.product))
    };
    let vendor_is = |vendor: u16| usb.is_some_and(|usb| usb.vendor == vendor);
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["siri remote"]) {
        if has(&["1st generation"]) {
            PadFamily::SiriRemoteTouch
        } else {
            PadFamily::SiriRemote
        }
    } else if is(VALVE, &STEAM_DECK_PRODUCTS) || has(&["steam deck"]) {
        PadFamily::SteamDeck
    } else if is(VALVE, &STEAM_CONTROLLER_2015_PRODUCTS) {
        PadFamily::SteamController2015
    } else if is(VALVE, &STEAM_CONTROLLER_PRODUCTS) || has(&["steam controller"]) {
        PadFamily::SteamController
    } else if is(SONY, &DUALSENSE_PRODUCTS) || has(&["dualsense", "ps5"]) {
        PadFamily::DualSense
    } else if vendor_is(SONY) || has(&["playstation", "dualshock", "ps3", "ps4"]) {
        PadFamily::DualShock
    } else if vendor_is(NINTENDO) || has(&["nintendo", "switch", "joy-con"]) {
        PadFamily::Nintendo
    } else if vendor_is(MICROSOFT) || has(&["xbox", "xinput"]) {
        PadFamily::Xbox
    } else {
        PadFamily::Generic
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamepad_ids_of_chromium_and_firefox_give_vendor_and_product() {
        let usb = |vendor, product| Some(VendorProduct { vendor, product });
        assert_eq!(
            vendor_product(
                "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)"
            ),
            usb(0x054c, 0x0ce6)
        );
        assert_eq!(
            vendor_product("54c-5c4-Wireless Controller"),
            usb(0x054c, 0x05c4)
        );
        assert_eq!(
            vendor_product("Xbox 360 Controller (XInput STANDARD GAMEPAD)"),
            None
        );
    }

    #[test]
    fn gamepad_ids_map_to_symbol_sets() {
        let cases = [
            (
                "Xbox 360 Controller (XInput STANDARD GAMEPAD)",
                PadFamily::Xbox,
            ),
            (
                "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)",
                PadFamily::Xbox,
            ),
            (
                "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)",
                PadFamily::DualSense,
            ),
            (
                "054c-0df2-DualSense Edge Wireless Controller",
                PadFamily::DualSense,
            ),
            (
                "Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 09cc)",
                PadFamily::DualShock,
            ),
            (
                "Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)",
                PadFamily::Nintendo,
            ),
            ("Joy-Con L+R", PadFamily::Nintendo),
            (
                "Steam Deck (STANDARD GAMEPAD Vendor: 28de Product: 1205)",
                PadFamily::SteamDeck,
            ),
            ("28de-1142-Steam Controller", PadFamily::SteamController2015),
            ("28de-1302-Steam Controller", PadFamily::SteamController),
            ("Steam Controller", PadFamily::SteamController),
            (
                "USB Gamepad (STANDARD GAMEPAD Vendor: 0079 Product: 0011)",
                PadFamily::Generic,
            ),
            ("", PadFamily::Generic),
            (SIRI_REMOTE_ID, PadFamily::SiriRemote),
            (SIRI_REMOTE_TOUCH_ID, PadFamily::SiriRemoteTouch),
        ];
        for (id, family) in cases {
            assert_eq!(gamepad_family(id), family, "{id}");
        }
    }
}
