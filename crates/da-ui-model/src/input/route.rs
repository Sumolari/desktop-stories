//! Where a press on the play area goes, after the parts of the UI above the play area did
//! not take it (plan section 6.3, step 5).

use da_frontend::UiContext;

use super::{PointerButton, PointerKind};

/// Where a press on the play area goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PressRoute {
    /// `Play::use_selected_at`: the selected item is used at the point.
    UseItem,
    /// `Play::deselect_item`: the selected item goes back (answer 37).
    Deselect,
    /// A finger or pen press in the game that can be a tap: `Play::walk_to` at once.
    Tap,
    /// `Play::pointer`: the mouse rules of the original (hold walk, attack, a click
    /// continues a text).
    Core,
}

/// The facts that decide the route of a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub button: PointerButton,
    pub kind: PointerKind,
    /// An item is selected.
    pub selected: bool,
    /// A text bubble shows.
    pub text: bool,
    /// `Play::ui_context`.
    pub context: UiContext,
}

/// The route of `press`.
#[must_use]
pub fn press_route(press: Press) -> PressRoute {
    // During a text the press continues the text, also with a selected item.
    let in_text = press.text || press.context == UiContext::Text;
    let secondary = press.button == PointerButton::Secondary;
    if press.selected && !in_text {
        return if secondary {
            PressRoute::Deselect
        } else {
            PressRoute::UseItem
        };
    }
    if press.kind.taps()
        && press.button == PointerButton::Primary
        && !in_text
        && press.context == UiContext::Game
    {
        return PressRoute::Tap;
    }
    PressRoute::Core
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOUCH: Press = Press {
        button: PointerButton::Primary,
        kind: PointerKind::Touch,
        selected: false,
        text: false,
        context: UiContext::Game,
    };

    #[test]
    fn a_press_goes_to_the_item_the_tap_walk_or_the_core() {
        let mouse = Press {
            kind: PointerKind::Mouse,
            ..TOUCH
        };
        let right = Press {
            button: PointerButton::Secondary,
            ..mouse
        };
        let selected = |press: Press| Press {
            selected: true,
            ..press
        };
        assert_eq!(press_route(TOUCH), PressRoute::Tap);
        assert_eq!(
            press_route(mouse),
            PressRoute::Core,
            "a mouse click keeps the hold walk"
        );
        // Answer 62. The JS UI gave the core for a pen.
        let pen = Press {
            kind: PointerKind::Pen,
            ..TOUCH
        };
        assert_eq!(press_route(pen), PressRoute::Tap, "a pen taps as a finger");
        assert_eq!(press_route(right), PressRoute::Core);
        assert_eq!(press_route(selected(TOUCH)), PressRoute::UseItem);
        assert_eq!(press_route(selected(mouse)), PressRoute::UseItem);
        assert_eq!(press_route(selected(right)), PressRoute::Deselect);
        let text = Press {
            text: true,
            ..TOUCH
        };
        assert_eq!(
            press_route(text),
            PressRoute::Core,
            "a tap continues a text"
        );
        let text_context = Press {
            context: UiContext::Text,
            ..TOUCH
        };
        assert_eq!(press_route(text_context), PressRoute::Core);
        assert_eq!(
            press_route(selected(text)),
            PressRoute::Core,
            "the text first"
        );
        assert_eq!(
            press_route(selected(Press {
                context: UiContext::Text,
                ..mouse
            })),
            PressRoute::Core
        );
        let journal = Press {
            context: UiContext::Journal,
            ..TOUCH
        };
        assert_eq!(press_route(journal), PressRoute::Core);
    }
}
