//! Draws the scenes of the Desktop Adventures UI.
//!
//! `da-ui-model` makes a [`da_ui_model::Scene`]; this crate draws it. The main back end is
//! `wgpu`; the fallback back end is `tiny-skia` on the CPU (golden tests, and devices with no
//! usable GPU adapter). The fonts are in the binary (`include_bytes!`), so the crate reads no
//! files and opens no windows.
//!
//! Phase 0 of `docs/ui-rework/rust-ui-plan.md`: only the pieces that test the stack.

pub mod gpu;
pub mod path;
pub mod text;

pub use text::{ShapedLine, Text};
