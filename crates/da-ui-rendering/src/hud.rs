//! The [`HudPainter`] of `da_ui_model::hud`: text widths from [`Text`] and the input symbols
//! from [`crate::icons`].

use std::ops::Range;
use std::rc::Rc;

use da_ui_model::hud::{HudPainter, Symbol, WalkHeld};
use da_ui_model::{DrawItem, RectF, TextMeasure, TextStyle};

use crate::icons::{Icon, IconText, TapSurface, WalkQuarters};
use crate::text::Text;

/// The text and symbol services of the fonts in the binary.
pub struct Painter {
    text: Rc<Text>,
}

impl Painter {
    #[must_use]
    pub fn new(text: Rc<Text>) -> Self {
        Self { text }
    }
}

fn icon(symbol: &Symbol) -> Icon {
    match symbol {
        Symbol::KeyCap(cap) => Icon::KeyCap(cap.clone()),
        Symbol::Pad { glyph, size } => Icon::Pad {
            glyph: *glyph,
            size: *size,
        },
        Symbol::Mouse(button) => Icon::Mouse(*button),
        // `Ctx` draws the HOLD tag itself; a direct call gets a key cap with the word.
        Symbol::HoldTag => {
            Icon::KeyCap(da_ui_model::input::symbols::KeyCap::Text("HOLD".to_owned()))
        }
        Symbol::Tap { height, dark } => Icon::Tap {
            height: *height,
            surface: if *dark {
                TapSurface::Dark
            } else {
                TapSurface::Paper
            },
        },
        Symbol::WalkPad { size, held, knob } => Icon::WalkPad {
            size: *size,
            held: quarters(*held),
            knob: knob.map(|part| f32::from(part) / 1000.0 * *size),
        },
    }
}

const fn quarters(held: WalkHeld) -> WalkQuarters {
    WalkQuarters {
        up: held.up,
        right: held.right,
        down: held.down,
        left: held.left,
    }
}

impl TextMeasure for Painter {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.text.width(text, style)
    }

    fn widths(&self, text: &str, ranges: &[Range<usize>], style: &TextStyle) -> Vec<f32> {
        self.text.widths(text, ranges, style)
    }

    fn baseline(&self, style: &TextStyle) -> f32 {
        self.text.baseline(style)
    }

    fn cap_height(&self, style: &TextStyle) -> f32 {
        self.text.cap_height(style)
    }

    fn prepare(&self, text: &str, style: &TextStyle) -> bool {
        self.text.prepare(text, style)
    }

    fn preparing(&self) -> bool {
        self.text.preparing()
    }
}

impl HudPainter for Painter {
    fn symbol_size(&self, symbol: &Symbol, scale: f32) -> (f32, f32) {
        icon(symbol).size(scale, &IconText::new(&self.text))
    }

    fn symbol(&self, symbol: &Symbol, rect: RectF, scale: f32) -> Vec<DrawItem> {
        icon(symbol)
            .draw(rect, scale, &IconText::new(&self.text))
            .items
    }
}
