//! The accessibility tree (section 7 of the plan, answer 49).
//!
//! Each screen and HUD part gives [`A11yNode`]s. [`A11yTree`] turns them into an
//! `accesskit::TreeUpdate` with only the new and changed nodes. The host gives the update
//! to the AccessKit adapter of its platform (or to the DOM mirror on the web). Requests from
//! the platform come back as `accesskit::ActionRequest`; [`A11yAction::from_request`] turns
//! them into UI actions. Node ids are [`WidgetId`]s, the same ids as the hit regions.

use std::collections::{HashMap, HashSet};

use accesskit::{
    Action, ActionData, ActionRequest, Live, Node, NodeId, Rect, Role, ScrollUnit, Toggled, TreeId,
    TreeInfo, TreeUpdate,
};

use crate::{IntRect, WidgetId};

/// The roles that the UI uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum A11yRole {
    /// The root: the window or canvas.
    Window,
    Group,
    Button,
    Link,
    /// An on/off switch (Options).
    Switch,
    CheckBox,
    /// One choice of a [`Self::RadioGroup`]: `toggled` says if it is the chosen one.
    Radio,
    /// A set of choices where one is chosen (the button symbols of Options, the world
    /// size of New game).
    RadioGroup,
    Slider,
    TabList,
    Tab,
    TabPanel,
    Dialog,
    AlertDialog,
    List,
    ListItem,
    Heading,
    /// Static text.
    Label,
    Image,
    /// A live area for announcements (the bubble text, Paused).
    Status,
}

impl A11yRole {
    /// The AccessKit role.
    #[must_use]
    pub const fn to_accesskit(self) -> Role {
        match self {
            Self::Window => Role::Window,
            Self::Group => Role::Group,
            Self::Button => Role::Button,
            Self::Link => Role::Link,
            Self::Switch => Role::Switch,
            Self::CheckBox => Role::CheckBox,
            Self::Radio => Role::RadioButton,
            Self::RadioGroup => Role::RadioGroup,
            Self::Slider => Role::Slider,
            Self::TabList => Role::TabList,
            Self::Tab => Role::Tab,
            Self::TabPanel => Role::TabPanel,
            Self::Dialog => Role::Dialog,
            Self::AlertDialog => Role::AlertDialog,
            Self::List => Role::List,
            Self::ListItem => Role::ListItem,
            Self::Heading => Role::Heading,
            Self::Label => Role::Label,
            Self::Image => Role::Image,
            Self::Status => Role::Status,
        }
    }

    /// True for the roles that act on a click.
    #[must_use]
    pub const fn is_clickable(self) -> bool {
        matches!(
            self,
            Self::Button | Self::Link | Self::Switch | Self::CheckBox | Self::Radio | Self::Tab
        )
    }
}

/// The value of a node.
#[derive(Clone, Debug, PartialEq)]
pub enum A11yValue {
    Text(String),
    /// A slider value. `step` is the change of one increment or decrement.
    Number {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
    },
}

/// How a screen reader announces the changes of a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum A11yLive {
    Polite,
    Assertive,
}

/// One node of the UI tree.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent AccessKit flag or action"
)]
pub struct A11yNode {
    pub id: WidgetId,
    pub role: A11yRole,
    pub name: Option<String>,
    pub description: Option<String>,
    pub value: Option<A11yValue>,
    /// In device pixels, from the top left corner of the window or canvas.
    pub bounds: Option<IntRect>,
    pub focusable: bool,
    pub clickable: bool,
    pub disabled: bool,
    /// For tabs and list items.
    pub selected: Option<bool>,
    /// For switches and check boxes.
    pub toggled: Option<bool>,
    /// For dialogs: the parts under the dialog take no input.
    pub modal: bool,
    pub live: Option<A11yLive>,
    /// The node scrolls its content (bubble, inventory, journal page).
    pub scrollable: bool,
    pub children: Vec<A11yNode>,
}

impl A11yNode {
    /// A node with the defaults of its role: clickable roles and sliders take focus,
    /// dialogs are modal, a status is a polite live area.
    #[must_use]
    pub fn new(id: WidgetId, role: A11yRole) -> Self {
        let clickable = role.is_clickable();
        Self {
            id,
            role,
            name: None,
            description: None,
            value: None,
            bounds: None,
            focusable: clickable || role == A11yRole::Slider,
            clickable,
            disabled: false,
            selected: None,
            toggled: None,
            modal: matches!(role, A11yRole::Dialog | A11yRole::AlertDialog),
            live: (role == A11yRole::Status).then_some(A11yLive::Polite),
            scrollable: false,
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    #[must_use]
    pub fn with_value(mut self, value: A11yValue) -> Self {
        self.value = Some(value);
        self
    }

    #[must_use]
    pub const fn with_bounds(mut self, bounds: IntRect) -> Self {
        self.bounds = Some(bounds);
        self
    }

    #[must_use]
    pub fn with_child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    #[must_use]
    pub fn with_children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(children);
        self
    }

    /// The AccessKit node, with the ids of the children.
    #[must_use]
    pub fn to_accesskit(&self) -> Node {
        let mut node = Node::new(self.role.to_accesskit());
        if let Some(name) = &self.name {
            node.set_label(name.as_str());
        }
        if let Some(description) = &self.description {
            node.set_description(description.as_str());
        }
        match &self.value {
            Some(A11yValue::Text(text)) => node.set_value(text.as_str()),
            Some(A11yValue::Number {
                value,
                min,
                max,
                step,
            }) => {
                node.set_numeric_value(*value);
                node.set_min_numeric_value(*min);
                node.set_max_numeric_value(*max);
                node.set_numeric_value_step(*step);
            }
            None => {}
        }
        if let Some(bounds) = self.bounds {
            node.set_bounds(to_rect(bounds));
        }
        if self.disabled {
            node.set_disabled();
        } else {
            self.add_actions(&mut node);
        }
        if let Some(selected) = self.selected {
            node.set_selected(selected);
        }
        if let Some(toggled) = self.toggled {
            node.set_toggled(if toggled {
                Toggled::True
            } else {
                Toggled::False
            });
        }
        if self.modal {
            node.set_modal();
        }
        if let Some(live) = self.live {
            node.set_live(match live {
                A11yLive::Polite => Live::Polite,
                A11yLive::Assertive => Live::Assertive,
            });
        }
        node.set_children(
            self.children
                .iter()
                .map(|child| node_id(child.id))
                .collect::<Vec<_>>(),
        );
        node
    }

    fn add_actions(&self, node: &mut Node) {
        if self.focusable {
            node.add_action(Action::Focus);
        }
        if self.clickable {
            node.add_action(Action::Click);
        }
        if let Some(A11yValue::Number { .. }) = self.value {
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
        }
        if self.scrollable {
            node.add_action(Action::ScrollUp);
            node.add_action(Action::ScrollDown);
        }
    }
}

const fn node_id(id: WidgetId) -> NodeId {
    NodeId(id.0)
}

fn to_rect(rect: IntRect) -> Rect {
    let (left, top, right, bottom) = rect.edges();
    #[expect(
        clippy::cast_precision_loss,
        reason = "the edges come from i32 and u32 values, which f64 holds exactly"
    )]
    let rect = Rect::new(left as f64, top as f64, right as f64, bottom as f64);
    rect
}

/// A UI tree that AccessKit cannot take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum A11yError {
    /// Two nodes have the same id.
    DuplicateId(WidgetId),
    /// The focus names a node that is not in the tree.
    UnknownFocus(WidgetId),
}

/// The tree that the platform has, so that each update sends only the changes.
#[derive(Clone, Debug, Default)]
pub struct A11yTree {
    sent: HashMap<NodeId, Node>,
    root: Option<NodeId>,
    focus: Option<NodeId>,
    /// The tree and the focus of the last update: the same again sends nothing, with no
    /// work on the nodes.
    last: Option<(A11yNode, Option<WidgetId>)>,
}

impl A11yTree {
    /// The name of the toolkit in the tree information.
    pub const TOOLKIT: &str = "da-ui-model";

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An update with all nodes and the tree information: the first update, and the answer
    /// to `ActivationHandler::request_initial_tree`. `focus: None` puts the focus on the root.
    ///
    /// # Errors
    ///
    /// Two nodes with the same id, or a focus that is not in the tree.
    pub fn full_update(
        &mut self,
        root: &A11yNode,
        focus: Option<WidgetId>,
    ) -> Result<TreeUpdate, A11yError> {
        let (nodes, focus_id) = flatten(root, focus)?;
        self.last = Some((root.clone(), focus));
        let focus = focus_id;
        self.sent = nodes.iter().cloned().collect();
        self.root = Some(node_id(root.id));
        self.focus = Some(focus);
        Ok(TreeUpdate {
            nodes,
            tree: Some(TreeInfo {
                root: node_id(root.id),
                toolkit_name: Some(Self::TOOLKIT.to_owned()),
                toolkit_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            }),
            tree_id: TreeId::ROOT,
            focus,
        })
    }

    /// An update with only the new and changed nodes, or `None` if nothing changed. A
    /// removed node is not in the update; its old parent is, with a new child list. A new
    /// root gives a full update.
    ///
    /// # Errors
    ///
    /// Two nodes with the same id, or a focus that is not in the tree.
    pub fn update(
        &mut self,
        root: &A11yNode,
        focus: Option<WidgetId>,
    ) -> Result<Option<TreeUpdate>, A11yError> {
        if self.root != Some(node_id(root.id)) {
            return self.full_update(root, focus).map(Some);
        }
        if self
            .last
            .as_ref()
            .is_some_and(|(last, last_focus)| last == root && *last_focus == focus)
        {
            return Ok(None);
        }
        let (nodes, focus_id) = flatten(root, focus)?;
        self.last = Some((root.clone(), focus));
        let focus = focus_id;
        let changed: Vec<(NodeId, Node)> = nodes
            .iter()
            .filter(|(id, node)| self.sent.get(id) != Some(node))
            .cloned()
            .collect();
        if changed.is_empty() && self.focus == Some(focus) {
            return Ok(None);
        }
        self.sent = nodes.into_iter().collect();
        self.focus = Some(focus);
        Ok(Some(TreeUpdate {
            nodes: changed,
            tree: None,
            tree_id: TreeId::ROOT,
            focus,
        }))
    }
}

/// All nodes in depth-first order, and the focus id.
fn flatten(
    root: &A11yNode,
    focus: Option<WidgetId>,
) -> Result<(Vec<(NodeId, Node)>, NodeId), A11yError> {
    let mut nodes = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if !seen.insert(node.id) {
            return Err(A11yError::DuplicateId(node.id));
        }
        nodes.push((node_id(node.id), node.to_accesskit()));
        stack.extend(node.children.iter().rev());
    }
    let focus = focus.unwrap_or(root.id);
    if !seen.contains(&focus) {
        return Err(A11yError::UnknownFocus(focus));
    }
    Ok((nodes, node_id(focus)))
}

/// A scroll direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

/// A UI action that the platform accessibility layer asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum A11yAction {
    /// A click: press a button, choose a tab, flip a switch.
    Activate(WidgetId),
    Focus(WidgetId),
    Increment(WidgetId),
    Decrement(WidgetId),
    SetValue {
        id: WidgetId,
        value: f64,
    },
    /// Scroll one item (a line), or one page with `page`.
    Scroll {
        id: WidgetId,
        direction: ScrollDirection,
        page: bool,
    },
    /// Scroll the containers of the node until the node shows.
    ScrollIntoView(WidgetId),
}

impl A11yAction {
    /// The UI action for a platform request (`InputEvent::A11yAction` of the input model).
    /// `None` for a request to another tree and for actions that the UI does not support.
    #[must_use]
    pub fn from_request(request: &ActionRequest) -> Option<Self> {
        if request.target_tree != TreeId::ROOT {
            return None;
        }
        let id = WidgetId(request.target_node.0);
        let scroll = |direction| {
            let page = matches!(request.data, Some(ActionData::ScrollUnit(ScrollUnit::Page)));
            Some(Self::Scroll {
                id,
                direction,
                page,
            })
        };
        match request.action {
            Action::Click => Some(Self::Activate(id)),
            Action::Focus => Some(Self::Focus(id)),
            Action::Increment => Some(Self::Increment(id)),
            Action::Decrement => Some(Self::Decrement(id)),
            Action::SetValue => match &request.data {
                Some(ActionData::NumericValue(value)) => Some(Self::SetValue { id, value: *value }),
                Some(ActionData::Value(text)) => text
                    .trim()
                    .parse()
                    .ok()
                    .map(|value| Self::SetValue { id, value }),
                _ => None,
            },
            Action::ScrollUp => scroll(ScrollDirection::Up),
            Action::ScrollDown => scroll(ScrollDirection::Down),
            Action::ScrollLeft => scroll(ScrollDirection::Left),
            Action::ScrollRight => scroll(ScrollDirection::Right),
            Action::ScrollIntoView => Some(Self::ScrollIntoView(id)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use accesskit::{
        Action, ActionData, ActionRequest, Live, NodeId, Rect, Role, ScrollUnit, Toggled, TreeId,
        Uuid,
    };

    use super::{A11yAction, A11yError, A11yNode, A11yRole, A11yTree, A11yValue, ScrollDirection};
    use crate::{IntRect, WidgetId};

    fn options(volume: f64, with_reset: bool) -> A11yNode {
        let tabs = A11yNode::new(WidgetId(2), A11yRole::TabList).with_children([
            A11yNode {
                selected: Some(true),
                ..A11yNode::new(WidgetId(3), A11yRole::Tab).with_name("Sound")
            },
            A11yNode {
                selected: Some(false),
                ..A11yNode::new(WidgetId(4), A11yRole::Tab).with_name("Game")
            },
        ]);
        let slider = A11yNode::new(WidgetId(5), A11yRole::Slider)
            .with_name("Music")
            .with_value(A11yValue::Number {
                value: volume,
                min: 0.0,
                max: 100.0,
                step: 10.0,
            })
            .with_bounds(IntRect::new(10, 20, 200, 30));
        let mut dialog = A11yNode::new(WidgetId(1), A11yRole::Dialog)
            .with_name("Options")
            .with_child(tabs)
            .with_child(slider);
        if with_reset {
            dialog =
                dialog.with_child(A11yNode::new(WidgetId(6), A11yRole::Button).with_name("Reset"));
        }
        A11yNode::new(WidgetId::ROOT, A11yRole::Window)
            .with_name("Desktop Adventures")
            .with_bounds(IntRect::new(0, 0, 800, 600))
            .with_child(dialog)
    }

    #[test]
    fn a_full_update_has_every_node_with_role_name_value_and_bounds() {
        let mut tree = A11yTree::new();
        let update = tree
            .full_update(&options(50.0, true), Some(WidgetId(5)))
            .expect("valid tree");
        let ids: Vec<u64> = update.nodes.iter().map(|(id, _)| id.0).collect();
        assert_eq!(ids, [0, 1, 2, 3, 4, 5, 6]);
        let info = update.tree.expect("tree information on the first update");
        assert_eq!(info.root, NodeId(0));
        assert_eq!(info.toolkit_name.as_deref(), Some(A11yTree::TOOLKIT));
        assert_eq!(update.tree_id, TreeId::ROOT);
        assert_eq!(update.focus, NodeId(5));
        let node = |id: u64| &update.nodes[usize::try_from(id).expect("small")].1;
        assert_eq!(node(0).role(), Role::Window);
        assert_eq!(node(0).children(), [NodeId(1)]);
        assert_eq!(node(1).role(), Role::Dialog);
        assert!(node(1).is_modal());
        assert_eq!(node(1).children(), [NodeId(2), NodeId(5), NodeId(6)]);
        assert_eq!(node(2).role(), Role::TabList);
        assert_eq!(node(3).role(), Role::Tab);
        assert_eq!(node(3).is_selected(), Some(true));
        assert!(node(3).supports_action(Action::Click));
        let slider = node(5);
        assert_eq!(slider.role(), Role::Slider);
        assert_eq!(slider.label(), Some("Music"));
        assert_eq!(slider.numeric_value(), Some(50.0));
        assert_eq!(slider.max_numeric_value(), Some(100.0));
        assert_eq!(slider.numeric_value_step(), Some(10.0));
        assert_eq!(slider.bounds(), Some(Rect::new(10.0, 20.0, 210.0, 50.0)));
        for action in [
            Action::Focus,
            Action::Increment,
            Action::Decrement,
            Action::SetValue,
        ] {
            assert!(slider.supports_action(action), "{action:?}");
        }
        assert!(!slider.supports_action(Action::Click));
    }

    #[test]
    fn other_roles_map_to_accesskit() {
        let status = A11yNode::new(WidgetId(1), A11yRole::Status).to_accesskit();
        assert_eq!(status.role(), Role::Status);
        assert_eq!(status.live(), Some(Live::Polite));
        let switch = A11yNode {
            toggled: Some(true),
            ..A11yNode::new(WidgetId(2), A11yRole::Switch)
        }
        .to_accesskit();
        assert_eq!(switch.toggled(), Some(Toggled::True));
        let disabled = A11yNode {
            disabled: true,
            ..A11yNode::new(WidgetId(3), A11yRole::Button)
        }
        .to_accesskit();
        assert!(disabled.is_disabled());
        assert!(!disabled.supports_action(Action::Click));
        for (role, expected) in [
            (A11yRole::List, Role::List),
            (A11yRole::ListItem, Role::ListItem),
            (A11yRole::Label, Role::Label),
            (A11yRole::Image, Role::Image),
            (A11yRole::TabPanel, Role::TabPanel),
        ] {
            let node = A11yNode::new(WidgetId(4), role).to_accesskit();
            assert_eq!(node.role(), expected);
            assert!(!node.supports_action(Action::Focus));
        }
    }

    #[test]
    fn an_update_sends_only_changes() {
        let mut tree = A11yTree::new();
        tree.full_update(&options(50.0, true), None)
            .expect("valid tree");
        assert_eq!(tree.update(&options(50.0, true), None), Ok(None));

        let update = tree
            .update(&options(60.0, true), None)
            .expect("valid tree")
            .expect("the slider changed");
        assert!(update.tree.is_none());
        assert_eq!(update.nodes.len(), 1);
        assert_eq!(update.nodes[0].0, NodeId(5));
        assert_eq!(update.nodes[0].1.numeric_value(), Some(60.0));

        let update = tree
            .update(&options(60.0, true), Some(WidgetId(3)))
            .expect("valid tree")
            .expect("the focus changed");
        assert_eq!(update.nodes.len(), 0);
        assert_eq!(update.focus, NodeId(3));

        let update = tree
            .update(&options(60.0, false), Some(WidgetId(3)))
            .expect("valid tree")
            .expect("a button is gone");
        let ids: Vec<NodeId> = update.nodes.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [NodeId(1)], "only the parent, never the removed child");
        assert_eq!(update.nodes[0].1.children(), [NodeId(2), NodeId(5)]);
    }

    #[test]
    fn bad_trees_are_errors() {
        let twice = A11yNode::new(WidgetId::ROOT, A11yRole::Window)
            .with_child(A11yNode::new(WidgetId(1), A11yRole::Button))
            .with_child(A11yNode::new(WidgetId(1), A11yRole::Button));
        let mut tree = A11yTree::new();
        assert_eq!(
            tree.full_update(&twice, None),
            Err(A11yError::DuplicateId(WidgetId(1)))
        );
        assert_eq!(
            tree.update(&options(0.0, true), Some(WidgetId(99))),
            Err(A11yError::UnknownFocus(WidgetId(99)))
        );
    }

    fn request(action: Action, data: Option<ActionData>) -> ActionRequest {
        ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(7),
            data,
        }
    }

    #[test]
    fn platform_requests_become_ui_actions() {
        let id = WidgetId(7);
        assert_eq!(
            A11yAction::from_request(&request(Action::Click, None)),
            Some(A11yAction::Activate(id))
        );
        assert_eq!(
            A11yAction::from_request(&request(Action::Focus, None)),
            Some(A11yAction::Focus(id))
        );
        assert_eq!(
            A11yAction::from_request(&request(Action::Increment, None)),
            Some(A11yAction::Increment(id))
        );
        assert_eq!(
            A11yAction::from_request(&request(
                Action::SetValue,
                Some(ActionData::NumericValue(30.0))
            )),
            Some(A11yAction::SetValue { id, value: 30.0 })
        );
        assert_eq!(
            A11yAction::from_request(&request(
                Action::SetValue,
                Some(ActionData::Value(" 40 ".into()))
            )),
            Some(A11yAction::SetValue { id, value: 40.0 })
        );
        assert_eq!(
            A11yAction::from_request(&request(
                Action::ScrollDown,
                Some(ActionData::ScrollUnit(ScrollUnit::Page))
            )),
            Some(A11yAction::Scroll {
                id,
                direction: ScrollDirection::Down,
                page: true
            })
        );
        assert_eq!(
            A11yAction::from_request(&request(Action::ScrollUp, None)),
            Some(A11yAction::Scroll {
                id,
                direction: ScrollDirection::Up,
                page: false
            })
        );
        assert_eq!(
            A11yAction::from_request(&request(Action::ShowTooltip, None)),
            None
        );
        assert_eq!(
            A11yAction::from_request(&request(Action::SetValue, None)),
            None
        );
        let other_tree = ActionRequest {
            target_tree: TreeId(Uuid::from_u128(1)),
            ..request(Action::Click, None)
        };
        assert_eq!(A11yAction::from_request(&other_tree), None);
    }
}
