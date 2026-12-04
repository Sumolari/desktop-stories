//! The actions of the controls.

use crate::{Control, ControlKind, GamepadStyle};

/// A control and one action that it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding<A> {
    pub control: Control,
    pub action: A,
}

/// The actions of the controls of all devices. One control can give more than one
/// action, and many controls can give the same action. The front end chooses the
/// action type `A`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bindings<A> {
    list: Vec<Binding<A>>,
}

impl<A> Default for Bindings<A> {
    fn default() -> Self {
        Self { list: Vec::new() }
    }
}

/// The controls of one action, for a help text or a user interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpLine<A> {
    pub action: A,
    /// The text of each control, in the order of the bindings.
    pub labels: Vec<String>,
    /// The symbol name of each control (see [`Control::symbol`]).
    pub symbols: Vec<String>,
}

impl<A: Copy + PartialEq> Bindings<A> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `action` to `control`.
    pub fn bind(&mut self, control: Control, action: A) -> &mut Self {
        let binding = Binding { control, action };
        if !self.list.contains(&binding) {
            self.list.push(binding);
        }
        self
    }

    /// Removes all actions of `control`.
    pub fn unbind(&mut self, control: Control) -> &mut Self {
        self.list.retain(|binding| binding.control != control);
        self
    }

    #[must_use]
    pub fn list(&self) -> &[Binding<A>] {
        &self.list
    }

    pub fn actions(&self, control: Control) -> impl Iterator<Item = A> + '_ {
        self.list
            .iter()
            .filter(move |binding| binding.control == control)
            .map(|binding| binding.action)
    }

    #[must_use]
    pub fn is_bound(&self, control: Control) -> bool {
        self.actions(control).next().is_some()
    }

    pub fn controls(&self, action: A) -> impl Iterator<Item = Control> + '_ {
        self.list
            .iter()
            .filter(move |binding| binding.action == action)
            .map(|binding| binding.control)
    }

    /// The controls of `kind` for each action, in the order of the first binding of
    /// each action, with the labels for gamepads of `style`.
    #[must_use]
    pub fn help(&self, kind: ControlKind, style: GamepadStyle) -> Vec<HelpLine<A>> {
        let mut lines: Vec<HelpLine<A>> = Vec::new();
        for binding in self
            .list
            .iter()
            .filter(|binding| binding.control.kind() == kind)
        {
            if !lines.iter().any(|line| line.action == binding.action) {
                lines.push(HelpLine {
                    action: binding.action,
                    labels: Vec::new(),
                    symbols: Vec::new(),
                });
            }
            if let Some(line) = lines.iter_mut().find(|line| line.action == binding.action) {
                line.labels.push(binding.control.label(style));
                line.symbols.push(binding.control.symbol());
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GamepadButton, KeyCode};

    #[test]
    fn help_groups_the_controls_of_each_action() {
        let mut bindings = Bindings::new();
        bindings
            .bind(Control::Key(KeyCode::Space), "attack")
            .bind(Control::Key(KeyCode::Enter), "close")
            .bind(Control::Gamepad(GamepadButton::South), "attack")
            .bind(Control::Key(KeyCode::Insert), "attack")
            .bind(Control::Key(KeyCode::Insert), "attack");
        let help = bindings.help(ControlKind::Keyboard, GamepadStyle::Xbox);
        assert_eq!(help.len(), 2);
        assert_eq!(help[0].action, "attack");
        assert_eq!(help[0].labels, ["Space", "Insert"]);
        assert_eq!(help[0].symbols, ["key/Space", "key/Insert"]);
        let help = bindings.help(ControlKind::Gamepad, GamepadStyle::Xbox);
        assert_eq!(help[0].labels, ["A"]);

        bindings.unbind(Control::Key(KeyCode::Space));
        assert_eq!(
            bindings.controls("attack").collect::<Vec<_>>(),
            [
                Control::Gamepad(GamepadButton::South),
                Control::Key(KeyCode::Insert)
            ]
        );
    }
}
