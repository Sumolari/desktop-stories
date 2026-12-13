//! Input devices for the front ends, without a platform and without the game.
//!
//! The parts, from the device to the game:
//! - A platform adapter (a window, a browser page, a touch screen, a remote, a test, an
//!   agent) changes its raw events into [`ControlEvent`]s: a [`Control`] of a
//!   [`Device`] goes down or up. Analog sticks go through a [`StickReader`], and
//!   gamepads that the platform only lets you poll go through a [`GamepadPoller`].
//!   [`DPadDiagonals`] makes two neighbor D-pad arrows one diagonal control.
//! - [`Bindings`] give the actions of each control. The front end chooses the action
//!   type, so this crate does not know the game.
//! - A [`Mixer`] keeps the controls that each device holds. An action is active while
//!   at least one control of any device holds it, so two devices (or two keys) with the
//!   same action do not release it for each other. The mixer gives each change of an
//!   action as a [`Transition`]. A program (an agent, a script) can also hold actions
//!   directly, as a device without controls.
//! - Pointers (a mouse, a touch) give [`PointerEvent`]s at a place of the picture; they
//!   do not go through the bindings.
//!
//! [`Control::label`] and [`Control::symbol`] give the text and a stable symbol name of
//! each control, so that a user interface can show the right keys, buttons or icons
//! for each device, and [`Bindings::help`] gives the controls of each action.

mod binding;
mod control;
mod device;
mod dpad;
mod gamepad;
mod mixer;
mod pointer;
mod stick;
mod w3c_key;

pub use binding::{Binding, Bindings, HelpLine};
pub use control::{Control, ControlKind, Direction8, GamepadButton, GamepadStyle, KeyCode, Stick};
pub use device::{Device, DeviceKind};
pub use dpad::DPadDiagonals;
pub use gamepad::{GamepadPoller, STANDARD_AXES, STANDARD_BUTTONS};
pub use mixer::{Change, ControlEvent, Mixer, Transition};
pub use pointer::{PointerAction, PointerEvent};
pub use stick::{Axis, DEFAULT_DEAD_ZONE, StickReader};
pub use w3c_key::w3c_key;
