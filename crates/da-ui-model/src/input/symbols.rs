//! The input symbols of the prompts, as data: key caps (styles B and D), gamepad symbols
//! for each pad family (style A, "Dark keys"), and mouse symbols. `da-ui-rendering`
//! (`icons`) draws them; the path data of the drawings stays there. The data comes from
//! the mockup generators in `docs/ui-rework/mockups`: `keys.js` (`macIcons`), `gamepads.js`
//! (`families`) and `input-prompts.js` (`mouse`).

use da_input::{Control, GamepadButton, Stick};

use super::gamepad_ids::{PadFamily, RemoteKind};
use crate::Rgba;

/// A macOS menu symbol that a style D key cap draws as a line icon, because Josefin Sans
/// has no key symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MacIcon {
    Escape,
    Return,
    Shift,
    Control,
    Option,
    Command,
    Tab,
    Backspace,
}

impl MacIcon {
    const ALL: [(Self, &'static str); 8] = [
        (Self::Escape, "⎋"),
        (Self::Return, "↩"),
        (Self::Shift, "⇧"),
        (Self::Control, "⌃"),
        (Self::Option, "⌥"),
        (Self::Command, "⌘"),
        (Self::Tab, "⇥"),
        (Self::Backspace, "⌫"),
    ];

    /// The icon of the cap text `text`, if it is a macOS symbol.
    #[must_use]
    pub fn of_symbol(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, symbol)| *symbol == text)
            .map(|(icon, _)| *icon)
    }

    /// The symbol character, also the accessible label of the icon.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(icon, _)| *icon == self)
            .map_or("", |(_, symbol)| symbol)
    }
}

/// The face of one key cap.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum KeyCap {
    Icon(MacIcon),
    Text(String),
}

impl KeyCap {
    /// The cap of the text `text` (one cap of `Chord::key_caps`).
    #[must_use]
    pub fn of(text: &str) -> Self {
        MacIcon::of_symbol(text).map_or_else(|| Self::Text(text.to_owned()), Self::Icon)
    }
}

/// The glyph of a face button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceGlyph {
    Text(&'static str),
    /// The generic diamond of 4 dots, with the dot of the button filled.
    Diamond,
}

/// The place of a face button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceSpot {
    South,
    East,
    West,
    North,
}

/// One face button: glyph, glyph color and accessible name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceSymbol {
    pub glyph: FaceGlyph,
    /// `None` for the diamond, which uses the dot colors of the style.
    pub color: Option<Rgba>,
    pub name: &'static str,
}

/// The shape of a View or Menu key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CenterShape {
    /// A round key. "≡" and "⧉" are drawn icons (`roundIcons`), other texts are text.
    Round,
    /// A pill with the text in capitals.
    Pill,
    /// The `DualSense` Create key: three short lines that open upward (`createKey`).
    Create,
}

/// A View (back) or Menu (start) key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CenterKey {
    pub shape: CenterShape,
    pub text: &'static str,
    pub name: &'static str,
}

/// The symbols of one pad family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FamilySymbols {
    /// South, east, west and north, in this order.
    pub face: [FaceSymbol; 4],
    pub left_shoulder: &'static str,
    pub right_shoulder: &'static str,
    pub left_trigger: &'static str,
    pub right_trigger: &'static str,
    pub view: CenterKey,
    pub menu: CenterKey,
}

const fn rgb(hex: u32) -> Rgba {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgba { r, g, b, a: 255 }
}

const LIGHT: Option<Rgba> = Some(rgb(0xF2_E8_D5));

const fn face(glyph: &'static str, color: Option<Rgba>, name: &'static str) -> FaceSymbol {
    FaceSymbol {
        glyph: FaceGlyph::Text(glyph),
        color,
        name,
    }
}

const fn center(shape: CenterShape, text: &'static str, name: &'static str) -> CenterKey {
    CenterKey { shape, text, name }
}

const XBOX_FACE: [FaceSymbol; 4] = [
    face("A", Some(rgb(0x6C_C2_4A)), "A"),
    face("B", Some(rgb(0xE8_57_4B)), "B"),
    face("X", Some(rgb(0x4A_9B_E8)), "X"),
    face("Y", Some(rgb(0xF2_C2_30)), "Y"),
];
const PLAYSTATION_FACE: [FaceSymbol; 4] = [
    face("✕", Some(rgb(0x8D_B4_F0)), "Cross"),
    face("○", Some(rgb(0xF0_6A_6A)), "Circle"),
    face("□", Some(rgb(0xE5_9B_C8)), "Square"),
    face("△", Some(rgb(0x4F_D1_B4)), "Triangle"),
];
/// The name of a gamepad control in the current language. The names that are printed on
/// the pads (A, Options, Share, Create, Select, Start) stay as they are.
fn pad_name(name: &'static str) -> &'static str {
    let id = match name {
        "Cross" => "pad-cross",
        "Circle" => "pad-circle",
        "Square" => "pad-square",
        "Triangle" => "pad-triangle",
        "View" => "pad-view",
        "Menu" => "pad-menu",
        "Minus" => "pad-minus",
        "Plus" => "pad-plus",
        "Back" => "pad-back",
        "Bottom button" => "pad-bottom",
        "Right button" => "pad-right",
        "Left button" => "pad-left",
        "Top button" => "pad-top",
        _ => return name,
    };
    da_i18n::text(id)
}

const ROUND_VIEW: CenterKey = center(CenterShape::Round, "⧉", "View");
const ROUND_MENU: CenterKey = center(CenterShape::Round, "≡", "Menu");
const OPTIONS: CenterKey = center(CenterShape::Pill, "Options", "Options");

impl PadFamily {
    /// The symbols of the family (`FAMILY_SYMBOLS` of the JS UI).
    #[must_use]
    pub fn symbols(self) -> FamilySymbols {
        let one_two = |view, menu, face| FamilySymbols {
            face,
            left_shoulder: "L1",
            right_shoulder: "R1",
            left_trigger: "L2",
            right_trigger: "R2",
            view,
            menu,
        };
        match self {
            Self::Xbox => FamilySymbols {
                face: XBOX_FACE,
                left_shoulder: "LB",
                right_shoulder: "RB",
                left_trigger: "LT",
                right_trigger: "RT",
                view: ROUND_VIEW,
                menu: ROUND_MENU,
            },
            Self::DualShock => one_two(
                center(CenterShape::Pill, "Share", "Share"),
                OPTIONS,
                PLAYSTATION_FACE,
            ),
            Self::DualSense => one_two(
                center(CenterShape::Create, "Create", "Create"),
                OPTIONS,
                PLAYSTATION_FACE,
            ),
            Self::Nintendo => FamilySymbols {
                face: [
                    face("B", LIGHT, "B"),
                    face("A", LIGHT, "A"),
                    face("Y", LIGHT, "Y"),
                    face("X", LIGHT, "X"),
                ],
                left_shoulder: "L",
                right_shoulder: "R",
                left_trigger: "ZL",
                right_trigger: "ZR",
                view: center(CenterShape::Round, "−", "Minus"),
                menu: center(CenterShape::Round, "+", "Plus"),
            },
            Self::SteamDeck | Self::SteamController => one_two(
                ROUND_VIEW,
                ROUND_MENU,
                [
                    face("A", LIGHT, "A"),
                    face("B", LIGHT, "B"),
                    face("X", LIGHT, "X"),
                    face("Y", LIGHT, "Y"),
                ],
            ),
            Self::SteamController2015 => FamilySymbols {
                face: XBOX_FACE,
                left_shoulder: "LB",
                right_shoulder: "RB",
                left_trigger: "LT",
                right_trigger: "RT",
                view: center(CenterShape::Round, "◀", "Back"),
                menu: center(CenterShape::Round, "▶", "Start"),
            },
            Self::SiriRemote | Self::SiriRemoteTouch | Self::Generic => {
                let diamond = |name| FaceSymbol {
                    glyph: FaceGlyph::Diamond,
                    color: None,
                    name,
                };
                one_two(
                    center(CenterShape::Pill, "Select", "Select"),
                    center(CenterShape::Pill, "Start", "Start"),
                    [
                        diamond("Bottom button"),
                        diamond("Right button"),
                        diamond("Left button"),
                        diamond("Top button"),
                    ],
                )
            }
        }
    }
}

/// The kind of a shoulder or trigger key, for its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadKeyShape {
    Shoulder,
    Trigger,
}

/// The gamepad symbol of a control, for one pad family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadGlyph {
    Face {
        spot: FaceSpot,
        symbol: FaceSymbol,
    },
    /// A shoulder or trigger key with its text (drawn in capitals).
    Key {
        shape: PadKeyShape,
        text: &'static str,
    },
    Center(CenterKey),
    /// The D-pad (✚ on all pads).
    DPad,
    Stick(Stick),
    /// A part of a Siri Remote (`remote-glyphs.js`).
    Remote {
        kind: RemoteKind,
        part: RemotePart,
    },
}

/// The parts of a Siri Remote that the game uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RemotePart {
    /// The directions: the edges of the clickpad, or a thumb near an edge of the touch
    /// surface.
    Directions,
    /// A press of the clickpad center, or of the whole touch surface.
    Press,
    /// Back (2nd generation) or MENU (1st generation).
    Back,
    PlayPause,
}

impl PadGlyph {
    /// The accessible label.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Face { symbol, .. } => pad_name(symbol.name).to_owned(),
            Self::Key { text, .. } => text.to_uppercase(),
            Self::Center(key) => pad_name(key.name).to_owned(),
            Self::DPad => da_i18n::text("pad-d-pad").to_owned(),
            Self::Stick(Stick::Left) => da_i18n::text("pad-left-stick").to_owned(),
            Self::Stick(Stick::Right) => da_i18n::text("pad-right-stick").to_owned(),
            Self::Remote { kind, part } => da_i18n::text(match (kind, part) {
                (RemoteKind::Clickpad, RemotePart::Directions) => "remote-clickpad-edges",
                (RemoteKind::Touch, RemotePart::Directions) => "remote-thumb-edge",
                (RemoteKind::Clickpad, RemotePart::Press) => "remote-clickpad-press",
                (RemoteKind::Touch, RemotePart::Press) => "remote-touch-press",
                (RemoteKind::Clickpad, RemotePart::Back) => "pad-back",
                (RemoteKind::Touch, RemotePart::Back) => "pad-menu",
                (_, RemotePart::PlayPause) => "remote-play-pause",
            })
            .to_owned(),
        }
    }

    /// The text on the key, in capitals (decisions/input-gamepad.md), or `None` for a
    /// symbol that is a drawing only (diamond, D-pad, Create, the round icons).
    #[must_use]
    pub fn cap_text(self) -> Option<String> {
        match self {
            Self::Face { symbol, .. } => match symbol.glyph {
                FaceGlyph::Text(text) => Some(text.to_owned()),
                FaceGlyph::Diamond => None,
            },
            Self::Key { text, .. } => Some(text.to_uppercase()),
            Self::Center(
                CenterKey {
                    shape: CenterShape::Create,
                    ..
                }
                | CenterKey {
                    shape: CenterShape::Round,
                    text: "≡" | "⧉",
                    ..
                },
            )
            | Self::DPad
            | Self::Remote { .. } => None,
            Self::Center(key) => Some(key.text.to_uppercase()),
            Self::Stick(Stick::Left) => Some("L".to_owned()),
            Self::Stick(Stick::Right) => Some("R".to_owned()),
        }
    }
}

/// The gamepad symbol of `control` for a pad of `family`, or `None` for a control that is
/// not of a gamepad.
#[must_use]
pub fn gamepad_glyph(control: Control, family: PadFamily) -> Option<PadGlyph> {
    let symbols = family.symbols();
    let face = |spot, index: usize| PadGlyph::Face {
        spot,
        symbol: symbols.face[index],
    };
    let key = |shape, text| PadGlyph::Key { shape, text };
    let button = match control {
        Control::Stick(stick, _) => {
            return match family.remote() {
                // The host gives the thumb position on the touch area as the left stick.
                Some(kind) => (stick == Stick::Left).then_some(PadGlyph::Remote {
                    kind,
                    part: RemotePart::Directions,
                }),
                None => Some(PadGlyph::Stick(stick)),
            };
        }
        Control::Gamepad(button) => button,
        Control::Key(_) | Control::Char(_) => return None,
    };
    if let Some(kind) = family.remote() {
        return remote_glyph(button, kind);
    }
    Some(match button {
        GamepadButton::South => face(FaceSpot::South, 0),
        GamepadButton::East => face(FaceSpot::East, 1),
        GamepadButton::West => face(FaceSpot::West, 2),
        GamepadButton::North => face(FaceSpot::North, 3),
        GamepadButton::DPadUp
        | GamepadButton::DPadDown
        | GamepadButton::DPadLeft
        | GamepadButton::DPadRight
        | GamepadButton::DPadUpLeft
        | GamepadButton::DPadUpRight
        | GamepadButton::DPadDownLeft
        | GamepadButton::DPadDownRight => PadGlyph::DPad,
        GamepadButton::LeftShoulder => key(PadKeyShape::Shoulder, symbols.left_shoulder),
        GamepadButton::RightShoulder => key(PadKeyShape::Shoulder, symbols.right_shoulder),
        GamepadButton::LeftTrigger => key(PadKeyShape::Trigger, symbols.left_trigger),
        GamepadButton::RightTrigger => key(PadKeyShape::Trigger, symbols.right_trigger),
        GamepadButton::Back => PadGlyph::Center(symbols.view),
        GamepadButton::Start => PadGlyph::Center(symbols.menu),
        GamepadButton::LeftStick => PadGlyph::Stick(Stick::Left),
        GamepadButton::RightStick => PadGlyph::Stick(Stick::Right),
        GamepadButton::Guide => key(PadKeyShape::Shoulder, "guide"),
    })
}

/// The part of a Siri Remote at the button slot `button`. The host gives the press as
/// South, Play/Pause as West, Back or MENU as Start and the directions as the D-pad (the
/// extended mapping of `GCMicroGamepad`); the remote has no other buttons.
fn remote_glyph(button: GamepadButton, kind: RemoteKind) -> Option<PadGlyph> {
    let part = match button {
        GamepadButton::South => RemotePart::Press,
        GamepadButton::West => RemotePart::PlayPause,
        GamepadButton::Start => RemotePart::Back,
        GamepadButton::DPadUp
        | GamepadButton::DPadDown
        | GamepadButton::DPadLeft
        | GamepadButton::DPadRight
        | GamepadButton::DPadUpLeft
        | GamepadButton::DPadUpRight
        | GamepadButton::DPadDownLeft
        | GamepadButton::DPadDownRight => RemotePart::Directions,
        _ => return None,
    };
    Some(PadGlyph::Remote { kind, part })
}

/// A mouse symbol of the prompts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseSymbol {
    Left,
    Right,
    Wheel,
}

impl MouseSymbol {
    /// The accessible label.
    #[must_use]
    pub fn label(self) -> &'static str {
        da_i18n::text(match self {
            Self::Left => "mouse-left",
            Self::Right => "mouse-right",
            Self::Wheel => "mouse-wheel",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(symbol: &str, family: PadFamily) -> Option<PadGlyph> {
        gamepad_glyph(Control::from_symbol(symbol).unwrap(), family)
    }

    fn text(symbol: &str, family: PadFamily) -> Option<String> {
        glyph(symbol, family).unwrap().cap_text()
    }

    #[test]
    fn key_caps_macos_symbols_are_line_icons_names_are_text() {
        assert_eq!(KeyCap::of("⇧"), KeyCap::Icon(MacIcon::Shift));
        assert_eq!(MacIcon::Shift.symbol(), "⇧");
        assert_eq!(KeyCap::of("Shift"), KeyCap::Text("Shift".to_owned()));
        assert_eq!(KeyCap::of("<"), KeyCap::Text("<".to_owned()));
    }

    #[test]
    fn gamepad_glyphs_follow_the_family_nintendo_puts_b_at_the_bottom() {
        assert_eq!(text("gamepad/south", PadFamily::Xbox).as_deref(), Some("A"));
        assert_eq!(
            text("gamepad/south", PadFamily::Nintendo).as_deref(),
            Some("B")
        );
        assert_eq!(
            text("gamepad/south", PadFamily::DualSense).as_deref(),
            Some("✕")
        );
        let generic = glyph("gamepad/south", PadFamily::Generic).unwrap();
        assert_eq!(generic.label(), "Bottom button");
        assert_eq!(generic.cap_text(), None, "the diamond is a drawing");
        let create = glyph("gamepad/back", PadFamily::DualSense).unwrap();
        assert_eq!(
            (create.label().as_str(), create.cap_text()),
            ("Create", None)
        );
        assert_eq!(
            text("gamepad/back", PadFamily::DualShock).as_deref(),
            Some("SHARE")
        );
        assert_eq!(
            text("gamepad/right-trigger", PadFamily::Nintendo).as_deref(),
            Some("ZR")
        );
        assert_eq!(
            glyph("stick/left/up", PadFamily::Xbox).unwrap().label(),
            "Left stick"
        );
        assert_eq!(glyph("key/KeyW", PadFamily::Xbox), None);
    }

    #[test]
    fn siri_remotes_show_their_own_parts_and_no_gamepad_keys() {
        let clickpad = |part| {
            Some(PadGlyph::Remote {
                kind: RemoteKind::Clickpad,
                part,
            })
        };
        assert_eq!(
            glyph("gamepad/south", PadFamily::SiriRemote),
            clickpad(RemotePart::Press)
        );
        assert_eq!(
            glyph("gamepad/west", PadFamily::SiriRemote),
            clickpad(RemotePart::PlayPause)
        );
        assert_eq!(
            glyph("gamepad/dpad-up", PadFamily::SiriRemote),
            clickpad(RemotePart::Directions)
        );
        assert_eq!(
            glyph("stick/left/up", PadFamily::SiriRemote),
            clickpad(RemotePart::Directions)
        );
        assert_eq!(glyph("gamepad/north", PadFamily::SiriRemote), None);
        assert_eq!(glyph("stick/right/up", PadFamily::SiriRemoteTouch), None);
        let menu = glyph("gamepad/start", PadFamily::SiriRemoteTouch).unwrap();
        assert_eq!((menu.label().as_str(), menu.cap_text()), ("Menu", None));
        let back = glyph("gamepad/start", PadFamily::SiriRemote).unwrap();
        assert_eq!(back.label(), "Back");
    }

    #[test]
    fn round_menu_and_view_keys_are_icons_and_the_d_pad_is_one_symbol() {
        let menu = glyph("gamepad/start", PadFamily::Xbox).unwrap();
        assert_eq!((menu.label().as_str(), menu.cap_text()), ("Menu", None));
        assert_eq!(
            text("gamepad/start", PadFamily::Nintendo).as_deref(),
            Some("+")
        );
        assert_eq!(
            glyph("gamepad/dpad-left", PadFamily::DualShock),
            Some(PadGlyph::DPad)
        );
        assert_eq!(
            text("gamepad/left-shoulder", PadFamily::SteamDeck).as_deref(),
            Some("L1")
        );
    }
}
