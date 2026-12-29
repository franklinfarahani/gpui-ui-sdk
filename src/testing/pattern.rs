use super::{CheckError, Direction, Mounted};
use gpui::{App, FocusHandle, Orientation, Render, Role, Toggled, Window};
use std::collections::HashSet;

/// A supported accessibility pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// A list of selectable options.
    #[doc(alias = "listbox")]
    Listbox,
    /// An open command menu.
    #[doc(alias = "menu")]
    Menu,
    /// A menu bar.
    #[doc(alias = "menubar")]
    Menubar,
    /// A tab list and its panels.
    #[doc(alias = "tabs")]
    Tabs,
    /// A group of mutually exclusive radio buttons.
    #[doc(alias = "radio-group")]
    RadioGroup,
    /// A toolbar with roving focus.
    #[doc(alias = "toolbar")]
    Toolbar,
    /// A tree of expandable and selectable items.
    #[doc(alias = "tree")]
    Tree,
    /// An open dialog.
    #[doc(alias = "dialog")]
    Dialog,
    /// An open alert dialog.
    #[doc(alias = "alertdialog")]
    Alertdialog,
    /// A button that reveals or hides content.
    #[doc(alias = "disclosure")]
    Disclosure,
    /// A group of disclosure buttons and sections.
    #[doc(alias = "accordion")]
    Accordion,
    /// A combobox and its popup.
    #[doc(alias = "combobox")]
    Combobox,
    /// A range input.
    #[doc(alias = "slider")]
    Slider,
    /// A binary switch.
    #[doc(alias = "switch")]
    Switch,
    /// A checkbox, optionally with a mixed state.
    #[doc(alias = "checkbox")]
    Checkbox,
}

/// The accessibility properties contributed by one native widget part.
///
/// Populate this projection from the same properties used to build the
/// AccessKit node. Use [`Mounted::accessibility_tree`] to inspect the rendered tree.
#[derive(Clone, Debug)]
pub struct PatternNode {
    /// Stable identifier within the snapshot.
    pub id: String,
    /// The node's native accessible role.
    pub role: Role,
    /// The accessible name, including resolved labels.
    pub name: String,
    /// The accessible description, including any resolved message.
    pub description: String,
    /// The controlling or containing part, when applicable.
    pub parent: Option<String>,
    /// Identifiers of the nodes controlled by this part.
    pub controls: Vec<String>,
    /// Popup role announced by the controlling part, if explicitly exposed.
    pub popup_role: Option<Role>,
    /// Active descendant for composites that retain DOM-equivalent focus.
    pub active_descendant: Option<String>,
    /// Native focus handle for this part.
    pub focus: Option<FocusHandle>,
    /// Whether this part participates in sequential focus navigation.
    pub tab_stop: bool,
    /// Whether the part is exposed to accessibility and keyboard interaction.
    pub visible: bool,
    /// Whether the part is disabled.
    pub disabled: bool,
    /// Allows focus while preventing keyboard changes to the value.
    pub read_only: bool,
    /// Expanded state exposed to assistive technology.
    pub expanded: Option<bool>,
    /// Selected state exposed to assistive technology.
    pub selected: Option<bool>,
    /// Checked or toggled state exposed to assistive technology.
    pub toggled: Option<Toggled>,
    /// Slider range and current value as (minimum, maximum, value).
    pub range: Option<(f64, f64, f64)>,
    /// Whether this part and its descendants are inert.
    pub inert: bool,
    /// Whether the dialog announces itself as modal.
    pub modal: bool,
}

impl PatternNode {
    /// Creates a visible, enabled node with no optional properties.
    pub fn new(id: impl Into<String>, role: Role) -> Self {
        Self {
            id: id.into(),
            role,
            name: String::new(),
            description: String::new(),
            parent: None,
            controls: Vec::new(),
            popup_role: None,
            active_descendant: None,
            focus: None,
            tab_stop: false,
            visible: true,
            disabled: false,
            read_only: false,
            expanded: None,
            selected: None,
            toggled: None,
            range: None,
            inert: false,
            modal: false,
        }
    }
}

/// The accessibility projection of a widget, including referenced parts.
#[derive(Clone, Debug)]
pub struct PatternSnapshot {
    /// Nodes in keyboard or visual navigation order.
    pub nodes: Vec<PatternNode>,
    /// The primary navigational axis of a composite.
    pub orientation: Orientation,
    /// Reading direction for horizontal arrows.
    pub direction: Direction,
}

impl Default for PatternSnapshot {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            orientation: Orientation::Horizontal,
            direction: Direction::Ltr,
        }
    }
}

impl PatternSnapshot {
    fn node(&self, id: &str) -> Option<&PatternNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    fn visible(&self, node: &PatternNode) -> bool {
        let mut current = node;
        for _ in 0..self.nodes.len() {
            if !current.visible || current.inert {
                return false;
            }
            let Some(parent) = current.parent.as_deref() else {
                return true;
            };
            let Some(parent) = self.node(parent) else {
                return false;
            };
            current = parent;
        }
        false
    }

    fn owner(&self, popup: &PatternNode) -> Option<&PatternNode> {
        self.nodes.iter().find(|part| {
            (self.visible(part)
                || matches!(popup.role, Role::Dialog | Role::AlertDialog)
                    && part.visible
                    && self.inert(part))
                && part.id != popup.id
                && !is_descendant(self, part, &popup.id)
                && part.controls.contains(&popup.id)
        })
    }

    fn inert(&self, node: &PatternNode) -> bool {
        node.inert
            || self
                .nodes
                .iter()
                .any(|part| part.inert && is_descendant(self, node, &part.id))
    }

    fn background_is_inert(&self, dialog: &PatternNode) -> bool {
        // A trigger can be inert while the dialog it controls is open.
        if let Some(trigger) = self.owner(dialog) {
            return self.inert(trigger);
        }

        let mut branch = dialog;
        for _ in 0..self.nodes.len() {
            let mut page = self.nodes.iter().filter(|part| {
                part.id != branch.id
                    && part.parent == branch.parent
                    && part.visible
                    && (part.inert
                        || self.nodes.iter().any(|content| {
                            (content.id == part.id || is_descendant(self, content, &part.id))
                                && content.visible
                                && (!content.name.trim().is_empty() || content.tab_stop)
                        }))
            });
            if let Some(first) = page.next() {
                return self.inert(first) && page.all(|part| self.inert(part));
            }
            let Some(parent) = branch.parent.as_deref().and_then(|id| self.node(id)) else {
                break;
            };
            branch = parent;
        }
        false
    }

    fn physical_focus(&self, window: &Window) -> Option<&PatternNode> {
        self.nodes.iter().find(|node| {
            node.focus
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window))
        })
    }

    fn focused(&self, window: &Window) -> Option<&PatternNode> {
        let node = self.physical_focus(window)?;
        match &node.active_descendant {
            Some(id) => self.node(id),
            None => Some(node),
        }
    }

    fn check_references(&self, problems: &mut Vec<String>) {
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if node.id.is_empty() || !ids.insert(&node.id) {
                problems.push(format!("empty or duplicate node identifier {:?}", node.id));
            }
            for reference in node
                .parent
                .iter()
                .chain(&node.controls)
                .chain(&node.active_descendant)
            {
                if reference == &node.id || self.node(reference).is_none() {
                    problems.push(format!(
                        "{} has an invalid reference to {reference}",
                        node.id
                    ));
                }
            }
            let mut parent = node.parent.as_deref();
            for _ in 0..self.nodes.len() {
                let Some(id) = parent else { break };
                if id == node.id {
                    problems.push(format!("{} has cyclic containment", node.id));
                    break;
                }
                parent = self.node(id).and_then(|node| node.parent.as_deref());
            }
            if !self.visible(node) {
                continue;
            }
            if let Some(id) = &node.active_descendant
                && !self.node(id).is_some_and(|target| {
                    self.visible(target)
                        && !target.disabled
                        && (is_descendant(self, target, &node.id)
                            || node
                                .controls
                                .iter()
                                .any(|popup| is_descendant(self, target, popup)))
                })
            {
                problems.push(format!("{} has an unavailable active descendant", node.id));
            }
        }
    }
}

impl Pattern {
    fn role(self) -> &'static [Role] {
        match self {
            Self::Listbox => &[Role::ListBox],
            Self::Menu => &[Role::Menu],
            Self::Menubar => &[Role::MenuBar],
            Self::Tabs => &[Role::TabList],
            Self::RadioGroup => &[Role::RadioGroup],
            Self::Toolbar => &[Role::Toolbar],
            Self::Tree => &[Role::Tree],
            Self::Dialog => &[Role::Dialog],
            Self::Alertdialog => &[Role::AlertDialog],
            Self::Disclosure => &[Role::Button, Role::DisclosureTriangle],
            Self::Accordion => &[Role::Button, Role::DisclosureTriangle],
            Self::Combobox => &[Role::ComboBox, Role::EditableComboBox],
            Self::Slider => &[Role::Slider],
            Self::Switch => &[Role::Switch],
            Self::Checkbox => &[Role::CheckBox],
        }
    }

    fn item_roles(self) -> &'static [Role] {
        match self {
            Self::Listbox => &[Role::ListBoxOption],
            Self::Menu | Self::Menubar => {
                &[Role::MenuItem, Role::MenuItemCheckBox, Role::MenuItemRadio]
            }
            Self::Tabs => &[Role::Tab],
            Self::RadioGroup => &[Role::RadioButton],
            Self::Tree => &[Role::TreeItem],
            _ => &[],
        }
    }

    fn composite(self) -> bool {
        !self.item_roles().is_empty() || self == Self::Toolbar
    }
}

fn is_descendant(snapshot: &PatternSnapshot, node: &PatternNode, id: &str) -> bool {
    let mut parent = node.parent.as_deref();
    for _ in 0..snapshot.nodes.len() {
        let Some(parent_id) = parent else { break };
        if parent_id == id {
            return true;
        }
        parent = snapshot
            .node(parent_id)
            .and_then(|node| node.parent.as_deref());
    }
    false
}

fn focus_part<V: Render>(view: &mut Mounted<V>, node: &PatternNode) -> bool {
    let Some(handle) = &node.focus else {
        return false;
    };
    view.context().update(|window, cx| handle.focus(window, cx));
    super::redraw(view.context());
    true
}

fn validate_node(snapshot: &PatternSnapshot, node: &PatternNode, problems: &mut Vec<String>) {
    let mut require = |condition: bool, rule: &str| {
        if !condition {
            problems.push(format!("{} ({:?}) {rule}", node.id, node.role));
        }
    };
    require(!node.name.trim().is_empty(), "needs an accessible name");
    match node.role {
        Role::CheckBox | Role::MenuItemCheckBox => {
            require(node.toggled.is_some(), "needs a checked state");
        }
        Role::Switch | Role::RadioButton | Role::MenuItemRadio => {
            require(
                matches!(node.toggled, Some(Toggled::True | Toggled::False)),
                "needs a binary checked state",
            );
        }
        Role::Tab | Role::ListBoxOption => {
            require(node.selected.is_some(), "needs a selected state");
        }
        Role::ComboBox | Role::EditableComboBox | Role::DisclosureTriangle => {
            require(node.expanded.is_some(), "needs an expanded state");
        }
        Role::Slider => {
            require(
                node.range.is_some_and(|(min, max, value)| {
                    min.is_finite()
                        && max.is_finite()
                        && value.is_finite()
                        && min <= value
                        && value <= max
                }),
                "needs a finite value within its range",
            );
        }
        _ => {}
    }
    if node.role == Role::Tab {
        require(
            node.controls.iter().any(|id| {
                snapshot.node(id).is_some_and(|panel| {
                    panel.role == Role::TabPanel && node.selected == Some(snapshot.visible(panel))
                })
            }),
            "needs a controlled tab panel whose visibility matches selection",
        );
    }
}

/// Checks names, references, semantic state, and keyboard behavior of a mounted widget.
///
/// The snapshot should describe the widget under test and include any controlled
/// popups or panels. Menu and dialog checks expect the popup to be open. Checking
/// a menu can invoke an item's action. Original focus is restored when possible.
///
/// # Errors
///
/// Returns a [`CheckError`] listing every problem found: broken or cyclic
/// references, wrong tab stops or semantic state, or keys that don't move
/// focus, select, open or close as the pattern requires.
#[doc(alias = "checkPattern")]
pub fn check_pattern<V: Render>(
    view: &mut Mounted<V>,
    pattern: Pattern,
    snapshot: impl Fn(&V, &Window, &App) -> PatternSnapshot,
) -> Result<(), CheckError> {
    let original = view.context().update(|window, cx| window.focused(cx));
    let initial = view.read(&snapshot);
    let mut problems = Vec::new();
    initial.check_references(&mut problems);

    let roots: Vec<_> = initial
        .nodes
        .iter()
        .filter(|node| {
            initial.visible(node)
                && pattern.role().contains(&node.role)
                && (!matches!(pattern, Pattern::Accordion | Pattern::Disclosure)
                    || node.expanded.is_some())
        })
        .collect();
    if roots.is_empty() {
        problems.push(format!(
            "missing visible {pattern:?} role or disclosure state"
        ));
    }
    let multiple_toolbars = pattern == Pattern::Toolbar && roots.len() > 1;
    let accordion_probe = (pattern == Pattern::Accordion)
        .then(|| {
            roots
                .iter()
                .copied()
                .filter(|root| !root.disabled)
                .min_by_key(|root| root.expanded == Some(true))
        })
        .flatten();
    for root in roots {
        if pattern == Pattern::Accordion && accordion_probe.is_none_or(|probe| probe.id != root.id)
        {
            validate_node(&initial, root, &mut problems);
            if root.controls.is_empty() {
                problems.push(format!("{} needs a controlled panel", root.id));
            }
            continue;
        }
        if pattern != Pattern::Accordion
            && pattern != Pattern::Disclosure
            && pattern != Pattern::Menu
            && pattern != Pattern::Toolbar
            && pattern != Pattern::Menubar
        {
            validate_node(&initial, root, &mut problems);
        }

        if multiple_toolbars {
            validate_node(&initial, root, &mut problems);
        }

        if pattern.composite() {
            let owns = |node: &PatternNode| {
                is_descendant(&initial, node, &root.id)
                    && (!matches!(pattern, Pattern::Menu | Pattern::Menubar)
                        || !initial.nodes.iter().any(|popup| {
                            popup.id != root.id
                                && popup.role == Role::Menu
                                && (node.id == popup.id || is_descendant(&initial, node, &popup.id))
                                && is_descendant(&initial, popup, &root.id)
                        }))
            };
            if pattern != Pattern::Toolbar {
                for node in initial.nodes.iter().filter(|node| {
                    initial.visible(node)
                        && owns(node)
                        && node.focus.is_some()
                        && !pattern.item_roles().contains(&node.role)
                }) {
                    problems.push(format!(
                        "{} ({:?}) is not an item of {}",
                        node.id, node.role, root.id
                    ));
                }
            }
            let items: Vec<_> = initial
                .nodes
                .iter()
                .filter(|node| {
                    initial.visible(node)
                        && owns(node)
                        && if pattern == Pattern::Toolbar {
                            node.focus.is_some()
                        } else {
                            pattern.item_roles().contains(&node.role)
                        }
                })
                .collect();
            check_composite(
                view,
                &snapshot,
                &initial,
                root,
                &items,
                pattern,
                &mut problems,
            );
        } else {
            check_control(view, &snapshot, &initial, root, pattern, &mut problems);
        }
    }

    view.context().update(|window, cx| {
        if let Some(handle) = original {
            handle.focus(window, cx);
        } else {
            window.blur(cx);
        }
    });
    super::redraw(view.context());
    CheckError::finish("check_pattern", problems)
}

fn focused_after<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    key: &str,
) -> Option<String> {
    view.keys(key);
    view.read(|view, window, cx| {
        let state = snapshot(view, window, cx);
        state
            .focused(window)
            .filter(|node| state.visible(node) && !node.disabled)
            .map(|node| node.id.clone())
    })
}

fn check_composite<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    initial: &PatternSnapshot,
    root: &PatternNode,
    items: &[&PatternNode],
    pattern: Pattern,
    problems: &mut Vec<String>,
) {
    for node in items {
        validate_node(initial, node, problems);
    }
    if root.disabled {
        return;
    }
    if pattern == Pattern::Tree {
        for branch in initial
            .nodes
            .iter()
            .filter(|node| node.role == Role::TreeItem && is_descendant(initial, node, &root.id))
        {
            if branch.expanded.is_none()
                && initial.nodes.iter().any(|child| {
                    child.role == Role::TreeItem && is_descendant(initial, child, &branch.id)
                })
            {
                problems.push(format!(
                    "{} has child items but no expanded state",
                    branch.id
                ));
            }
        }
    }
    let enabled: Vec<_> = items
        .iter()
        .copied()
        .filter(|node| !node.disabled)
        .collect();
    let [first, rest @ ..] = enabled.as_slice() else {
        problems.push(format!("{} needs an enabled item", root.id));
        return;
    };
    let owner = initial.owner(root);
    let popup_owner = owner.filter(|node| Pattern::Combobox.role().contains(&node.role));
    let stops = enabled.iter().filter(|node| node.tab_stop).count() + usize::from(root.tab_stop);
    if pattern == Pattern::Menu || pattern == Pattern::Listbox && popup_owner.is_some() {
        if stops > 1 {
            problems.push(format!("{} allows at most one tab stop", root.id));
        }
    } else if stops != 1 {
        problems.push(format!("{} needs exactly one tab stop", root.id));
    }
    if pattern == Pattern::Menu
        && let Some(owner) = owner
        && owner.expanded != Some(true)
    {
        problems.push(format!(
            "{} needs expanded state while its menu is open",
            owner.id
        ));
    }
    if pattern == Pattern::Tabs
        && items
            .iter()
            .filter(|node| node.selected == Some(true))
            .count()
            != 1
    {
        problems.push(format!("{} needs exactly one selected tab", root.id));
    }
    if pattern == Pattern::RadioGroup
        && items
            .iter()
            .filter(|node| node.toggled == Some(Toggled::True))
            .count()
            > 1
    {
        problems.push(format!("{} has multiple checked radios", root.id));
    }

    let horizontal = match initial.direction {
        Direction::Ltr => ("right", "left"),
        Direction::Rtl => ("left", "right"),
    };
    let vertical = ("down", "up");
    let arrows = match (pattern, initial.orientation) {
        (Pattern::RadioGroup | Pattern::Tree | Pattern::Menu, _) | (_, Orientation::Vertical) => {
            vertical
        }
        _ => horizontal,
    };
    let entry = enabled.iter().copied().find(|node| node.tab_stop);
    if pattern == Pattern::RadioGroup
        && let Some(checked) = enabled
            .iter()
            .find(|radio| radio.toggled == Some(Toggled::True))
        && entry.map(|radio| radio.id.as_str()) != Some(checked.id.as_str())
        && !root.tab_stop
    {
        problems.push(format!(
            "{} should take Tab because it is checked",
            checked.id
        ));
    }
    if pattern == Pattern::RadioGroup && items.len() < 2 {
        return;
    }
    if pattern == Pattern::Toolbar
        && items.iter().any(|node| {
            matches!(
                node.role,
                Role::TextInput | Role::MultilineTextInput | Role::EditableComboBox
            )
        })
    {
        return;
    }
    let inside_popup = view.read(|_, window, _| {
        initial
            .focused(window)
            .is_some_and(|node| node.id == root.id || is_descendant(initial, node, &root.id))
    });
    if pattern == Pattern::Menu && !inside_popup {
        problems.push(format!("{} needs focus inside when opened", root.id));
        return;
    }
    if pattern != Pattern::Menu
        && !focus_part(view, popup_owner.or(entry).unwrap_or(root))
        && !focus_part(view, first)
    {
        problems.push(format!(
            "{} needs a focus handle for keyboard testing",
            root.id
        ));
        return;
    }

    let current = view.read(|state, window, app| {
        snapshot(state, window, app)
            .focused(window)
            .and_then(|node| enabled.iter().position(|item| item.id == node.id))
    });
    let wraps = matches!(
        pattern,
        Pattern::Menu | Pattern::Menubar | Pattern::Tabs | Pattern::RadioGroup
    );
    let mut step = |key: &str, target: usize, problems: &mut Vec<String>| {
        let item = enabled[target];
        let before = view.read(|state, window, app| {
            snapshot(state, window, app)
                .focused(window)
                .map(|part| part.id.clone())
        });
        let focus = focused_after(view, snapshot, key);
        match focus.as_deref() {
            None => problems.push(format!("{} lost accessible focus on {key}", root.id)),
            Some(id) if id != item.id => {
                let outcome = if focus == before {
                    format!("focus stayed on {id}")
                } else {
                    format!("focus went to {id}")
                };
                problems.push(format!(
                    "{} did not move to {} on {key}; {outcome}",
                    root.id, item.id
                ));
            }
            _ => {}
        }
        if pattern == Pattern::RadioGroup {
            let after = view.read(snapshot);
            for radio in items {
                let expected = if root.read_only {
                    radio.toggled
                } else if focus.as_deref() == Some(item.id.as_str()) {
                    Some(if radio.id == item.id {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                } else {
                    continue;
                };
                if after.node(&radio.id).and_then(|part| part.toggled) != expected {
                    let state = if expected == Some(Toggled::True) {
                        "checked"
                    } else {
                        "unchecked"
                    };
                    problems.push(if root.read_only {
                        format!(
                            "{} did not stay {state} on {key} in a read-only group",
                            radio.id
                        )
                    } else {
                        format!("{} should be {state} after {key}", radio.id)
                    });
                }
            }
        }
        focus.as_deref() == Some(item.id.as_str())
    };
    let start = match current {
        Some(index) => index,
        None if matches!(pattern, Pattern::Listbox | Pattern::Menu | Pattern::Tree) => {
            if !step(arrows.0, 0, problems) {
                return;
            }
            0
        }
        None => {
            problems.push(format!("{} needs an active item on focus", root.id));
            return;
        }
    };
    // Space checks an initially unchecked radio. Arrow navigation cannot
    // restore the empty selection, so test this before moving focus.
    if pattern == Pattern::RadioGroup
        && enabled[start].toggled == Some(Toggled::False)
        && !step("space", start, problems)
    {
        return;
    }
    let axes = [arrows, horizontal];
    let axis_count = if pattern == Pattern::RadioGroup { 2 } else { 1 };
    if enabled.len() > 1 {
        for &(next, previous) in &axes[..axis_count] {
            let last = enabled.len() - 1;
            let (key, undo, target) = if start < last || wraps {
                (next, previous, (start + 1) % enabled.len())
            } else {
                (previous, next, start - 1)
            };
            if !step(key, target, problems) || !step(undo, start, problems) {
                break;
            }
        }
        let last = rest.len();
        if matches!(
            pattern,
            Pattern::Listbox
                | Pattern::Tabs
                | Pattern::Toolbar
                | Pattern::Tree
                | Pattern::Menu
                | Pattern::Menubar
        ) {
            if step("end", last, problems) && wraps {
                step(arrows.0, 0, problems);
                step(arrows.1, last, problems);
            }
            if step("home", 0, problems) {
                for target in 1..=start {
                    if !step(arrows.0, target, problems) {
                        break;
                    }
                }
            }
        } else if pattern == Pattern::RadioGroup {
            for target in start + 1..=last {
                if !step(arrows.0, target, problems) {
                    return;
                }
            }
            if step(arrows.0, 0, problems) && step(arrows.1, last, problems) {
                for target in (start..last).rev() {
                    if !step(arrows.1, target, problems) {
                        break;
                    }
                }
            }
        }
    }
    if pattern == Pattern::Tabs && enabled.len() > 1 {
        let target = (start + 1) % enabled.len();
        for key in ["enter", "space"] {
            if focused_after(view, snapshot, arrows.0).as_deref()
                != Some(enabled[target].id.as_str())
            {
                break;
            }
            let selected = |state: &PatternSnapshot| {
                state.node(&enabled[target].id).and_then(|tab| tab.selected) == Some(true)
            };
            let mut after = view.read(snapshot);
            if !selected(&after) {
                view.keys(key);
                after = view.read(snapshot);
                if !selected(&after) {
                    problems.push(format!("{} did not activate on {key}", enabled[target].id));
                }
            }
            for tab in enabled.iter().filter_map(|item| after.node(&item.id)) {
                validate_node(&after, tab, problems);
            }
            if focused_after(view, snapshot, arrows.1).as_deref()
                != Some(enabled[start].id.as_str())
            {
                break;
            }
            if enabled[start].selected == Some(true)
                && view
                    .read(snapshot)
                    .node(&enabled[start].id)
                    .and_then(|tab| tab.selected)
                    != Some(true)
            {
                view.keys("enter");
            }
        }
    }
    if matches!(pattern, Pattern::Listbox | Pattern::Menu | Pattern::Tree) {
        check_typeahead(view, snapshot, &enabled, arrows, problems);
    }
    if pattern == Pattern::Listbox && popup_owner.is_none() && !root.read_only {
        check_listbox_selection(view, snapshot, &enabled, arrows, problems);
    }
    if pattern == Pattern::Tree {
        check_tree_branch(view, snapshot, &enabled, horizontal, problems);
    }
    if pattern == Pattern::Menubar {
        let opens = if initial.orientation == Orientation::Vertical {
            horizontal.0
        } else {
            "down"
        };
        check_submenu(view, snapshot, initial, &enabled, arrows, opens, problems);
    }
    if pattern == Pattern::Tabs
        || pattern == Pattern::Listbox
            && (root.read_only || items.iter().any(|item| item.selected == Some(true)))
    {
        let after = view.read(snapshot);
        if items
            .iter()
            .any(|item| after.node(&item.id).and_then(|node| node.selected) != item.selected)
        {
            problems.push(format!("{} did not restore its initial selection", root.id));
        }
    }
    if pattern == Pattern::Menu {
        close_popup(view, snapshot, root, owner, problems);
        if let Some(owner) = owner
            && !view
                .read(snapshot)
                .node(&root.id)
                .is_some_and(|menu| menu.visible)
        {
            view.keys("enter");
            let reopened = view.read(snapshot);
            if !reopened
                .node(&root.id)
                .is_some_and(|menu| reopened.visible(menu))
                || !reopened
                    .node(&owner.id)
                    .is_some_and(|owner| owner.expanded == Some(true))
            {
                problems.push(format!("{} did not reopen its menu on Enter", owner.id));
            } else if let Some(item) = enabled
                .iter()
                .find(|item| item.role == Role::MenuItem && item.controls.is_empty())
            {
                let focused = |view: &mut Mounted<V>| {
                    view.read(|v, w, a| {
                        snapshot(v, w, a)
                            .focused(w)
                            .is_some_and(|part| part.id == item.id)
                    })
                };
                if !focus_part(view, item) {
                    for _ in 0..enabled.len() {
                        if focused(view) {
                            break;
                        }
                        view.keys(arrows.0);
                    }
                }
                if !focused(view) {
                    problems.push(format!(
                        "{} could not receive focus for activation",
                        item.id
                    ));
                    return;
                }
                view.keys("enter");
                let after = view.read(snapshot);
                if after.node(&root.id).is_some_and(|menu| after.visible(menu))
                    || !view.read(|_, window, _| owner_has_focus(&after, window, owner))
                {
                    problems.push(format!(
                        "{} did not close its menu and restore trigger focus on Enter",
                        item.id
                    ));
                } else {
                    view.keys("enter");
                }
            }
        }
    }
}

fn owner_has_focus(state: &PatternSnapshot, window: &Window, owner: &PatternNode) -> bool {
    state
        .physical_focus(window)
        .is_some_and(|part| part.id == owner.id)
}

fn controlled_popup<'a>(
    state: &'a PatternSnapshot,
    owner: &PatternNode,
    role: Role,
) -> Option<&'a PatternNode> {
    state
        .node(&owner.id)?
        .controls
        .iter()
        .filter_map(|id| state.node(id))
        .find(|part| part.role == role)
        .filter(|part| state.visible(part))
}

fn close_popup<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    popup: &PatternNode,
    owner: Option<&PatternNode>,
    problems: &mut Vec<String>,
) {
    view.keys("escape");
    let after = view.read(snapshot);
    if after
        .node(&popup.id)
        .is_some_and(|part| after.visible(part))
    {
        problems.push(format!("{} remains open after Escape", popup.id));
    }
    if let Some(owner) = owner {
        if !view.read(|_, window, _| owner_has_focus(&after, window, owner)) {
            problems.push(format!(
                "{} did not restore focus to {} after Escape",
                popup.id, owner.id
            ));
        }
        if after
            .node(&owner.id)
            .is_some_and(|part| part.expanded == Some(true))
        {
            problems.push(format!("{} remains expanded after Escape", owner.id));
        }
    }
}

fn check_typeahead<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    items: &[&PatternNode],
    (next, previous): (&str, &str),
    problems: &mut Vec<String>,
) {
    let active = view.read(|state, window, app| {
        snapshot(state, window, app)
            .focused(window)
            .and_then(|part| items.iter().position(|item| item.id == part.id))
    });
    let Some(start) = active else { return };
    fn initial(node: &PatternNode) -> Option<char> {
        node.name
            .trim_start()
            .chars()
            .next()
            .filter(char::is_ascii_alphanumeric)
            .map(|letter| letter.to_ascii_lowercase())
    }
    let unique = |(index, item): (usize, &&PatternNode)| {
        let letter = initial(item)?;
        (items
            .iter()
            .filter(|other| initial(other) == Some(letter))
            .count()
            == 1)
            .then_some((index, letter))
    };
    let mut unique = items.iter().enumerate().filter_map(unique);
    let Some(first) = unique.next() else { return };
    let (target, letter) = if first.0 != start {
        first
    } else if let Some(other) = unique.next() {
        other
    } else if items.len() > 1 {
        let adjacent = if start + 1 < items.len() {
            next
        } else {
            previous
        };
        view.keys(adjacent);
        first
    } else {
        return;
    };
    if focused_after(view, snapshot, &letter.to_string()).as_deref()
        != Some(items[target].id.as_str())
    {
        problems.push(format!(
            "typing {letter:?} should move focus to {}",
            items[target].id
        ));
        return;
    }
    let (key, range) = if target < start {
        (next, target..start)
    } else {
        (previous, start..target)
    };
    for _ in range {
        view.keys(key);
    }
}

fn check_listbox_selection<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    items: &[&PatternNode],
    (next, previous): (&str, &str),
    problems: &mut Vec<String>,
) {
    let before = view.read(snapshot);
    let Some(start) = view.read(|_, window, _| before.focused(window).cloned()) else {
        return;
    };
    let mut moved = false;
    if start.selected == Some(true) {
        let Some(index) = items.iter().position(|part| part.id == start.id) else {
            return;
        };
        let key = if index + 1 < items.len() {
            next
        } else if index > 0 {
            previous
        } else {
            return;
        };
        view.keys(key);
        moved = true;
    }
    let ready = view.read(|v, w, a| snapshot(v, w, a).focused(w).cloned());
    if let Some(target) = ready.filter(|part| part.id != start.id || !moved)
        && target.selected == Some(false)
    {
        view.keys("space");
        let after = view.read(snapshot);
        if after.node(&target.id).and_then(|part| part.selected) != Some(true) {
            problems.push(format!("{} did not select on Space", target.id));
        } else if let Some(previous_selection) = items.iter().find(|item| {
            before.node(&item.id).and_then(|part| part.selected) == Some(true)
                && after.node(&item.id).and_then(|part| part.selected) == Some(false)
        }) {
            if move_to_item(view, snapshot, items, previous_selection, (next, previous))
                && view
                    .read(snapshot)
                    .node(&previous_selection.id)
                    .and_then(|part| part.selected)
                    == Some(false)
            {
                view.keys("space");
            }
        } else {
            view.keys("space");
        }
    }
    move_to_item(view, snapshot, items, &start, (next, previous));
}

fn move_to_item<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    items: &[&PatternNode],
    target: &PatternNode,
    (next, previous): (&str, &str),
) -> bool {
    let active = |view: &mut Mounted<V>| {
        view.read(|v, w, a| {
            snapshot(v, w, a)
                .focused(w)
                .and_then(|part| items.iter().position(|item| part.id == item.id))
        })
    };
    let Some(target_index) = items.iter().position(|item| item.id == target.id) else {
        return false;
    };
    for _ in 0..items.len() {
        match active(view) {
            Some(index) if index == target_index => return true,
            Some(index) if index < target_index => view.keys(next),
            Some(_) => view.keys(previous),
            None => break,
        }
    }
    focus_part(view, target) && active(view) == Some(target_index)
}

fn check_tree_branch<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    items: &[&PatternNode],
    (open, close): (&str, &str),
    problems: &mut Vec<String>,
) {
    let Some(branch) = items.iter().find(|part| part.expanded.is_some()) else {
        return;
    };
    let prior = view.read(|v, w, a| snapshot(v, w, a).focused(w).cloned());
    let arrows = ("down", "up");
    if !move_to_item(view, snapshot, items, branch, arrows) {
        problems.push(format!(
            "{} could not receive focus for branch navigation",
            branch.id
        ));
        return;
    }
    for (key, expected) in if branch.expanded == Some(true) {
        [(close, false), (open, true)]
    } else {
        [(open, true), (close, false)]
    } {
        let focus = focused_after(view, snapshot, key);
        if focus.as_deref() != Some(branch.id.as_str())
            || view
                .read(snapshot)
                .node(&branch.id)
                .and_then(|part| part.expanded)
                != Some(expected)
        {
            problems.push(format!(
                "{} did not change expansion and retain focus on {key}",
                branch.id
            ));
            break;
        }
        if expected {
            let state = view.read(snapshot);
            if let Some(child) = state.nodes.iter().find(|part| {
                part.role == Role::TreeItem
                    && state.visible(part)
                    && !part.disabled
                    && is_descendant(&state, part, &branch.id)
            }) && (focused_after(view, snapshot, open).as_deref() != Some(child.id.as_str())
                || focused_after(view, snapshot, close).as_deref() != Some(branch.id.as_str()))
            {
                problems.push(format!(
                    "{} did not navigate to its first child and back",
                    branch.id
                ));
                focus_part(view, branch);
            }
        }
    }
    if let Some(prior) = prior {
        move_to_item(view, snapshot, items, &prior, arrows);
    }
}

fn check_submenu<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    initial: &PatternSnapshot,
    items: &[&PatternNode],
    arrows: (&str, &str),
    key: &str,
    problems: &mut Vec<String>,
) {
    let Some((opener, menu)) = items.iter().find_map(|opener| {
        let menu = opener
            .controls
            .iter()
            .filter_map(|id| initial.node(id))
            .find(|popup| popup.role == Role::Menu)?;
        Some((opener, menu))
    }) else {
        return;
    };
    if !move_to_item(view, snapshot, items, opener, arrows) {
        problems.push(format!(
            "{} could not receive focus to open its menu",
            opener.id
        ));
        return;
    }
    let focused = focused_after(view, snapshot, key);
    let after = view.read(snapshot);
    if !after
        .node(&menu.id)
        .is_some_and(|popup| after.visible(popup))
        || !after
            .node(&opener.id)
            .is_some_and(|opener| opener.expanded == Some(true))
    {
        problems.push(format!("{} did not open its menu on {key}", opener.id));
    } else {
        if !focused
            .as_deref()
            .and_then(|id| after.node(id))
            .is_some_and(|part| part.id == menu.id || is_descendant(&after, part, &menu.id))
        {
            problems.push(format!("{} opened without moving focus into it", menu.id));
        }
        close_popup(view, snapshot, menu, Some(opener), problems);
    }
}

fn check_control<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    initial: &PatternSnapshot,
    node: &PatternNode,
    pattern: Pattern,
    problems: &mut Vec<String>,
) {
    if matches!(pattern, Pattern::Accordion | Pattern::Disclosure) {
        validate_node(initial, node, problems);
        if pattern == Pattern::Accordion && node.controls.is_empty() {
            problems.push(format!("{} needs a controlled panel", node.id));
        }
    }
    if node.disabled {
        return;
    }
    if matches!(pattern, Pattern::Dialog | Pattern::Alertdialog) {
        if pattern == Pattern::Alertdialog && node.description.trim().is_empty() {
            problems.push(format!("{} needs an accessible alert message", node.id));
        }
        let inside = |state: &PatternSnapshot, part: &PatternNode| {
            part.id == node.id || is_descendant(state, part, &node.id)
        };
        let owner = initial.owner(node);
        let open = |view: &mut Mounted<V>| {
            let state = view.read(snapshot);
            state.node(&node.id).is_some_and(|part| state.visible(part))
        };
        let page_inert = initial.background_is_inert(node);
        if page_inert && !node.modal {
            problems.push(format!(
                "{} makes the background inert but does not announce modality",
                node.id
            ));
        }
        let start = view.read(|_, window, _| {
            initial
                .physical_focus(window)
                .filter(|part| inside(initial, part))
        });
        if let Some(start) = start {
            let stops = initial
                .nodes
                .iter()
                .filter(|part| {
                    initial.visible(part)
                        && !part.disabled
                        && part.tab_stop
                        && inside(initial, part)
                })
                .count();
            for key in ["tab", "shift-tab"] {
                let mut moved = false;
                let mut escaped = false;
                for _ in 0..=stops {
                    view.keys(key);
                    let focused = view.read(|value, window, app| {
                        let state = snapshot(value, window, app);
                        state
                            .physical_focus(window)
                            .filter(|part| {
                                state.visible(part) && !part.disabled && inside(&state, part)
                            })
                            .map(|part| part.id.clone())
                    });
                    if focused.is_none() {
                        if node.modal || page_inert {
                            problems.push(format!("{} lost modal focus on {key}", node.id));
                        }
                        escaped = true;
                        break;
                    }
                    moved |= focused.as_deref() != Some(start.id.as_str());
                }
                if !escaped && !moved && stops > 1 {
                    problems.push(format!("{} kept focus on {} on {key}", node.id, start.id));
                }
                // A nonmodal popover can close when Tab moves focus out. Open it
                // again before testing another direction or sending Escape.
                if !open(view) {
                    if !node.modal
                        && !page_inert
                        && let Some(owner) = owner
                        && focus_part(view, owner)
                    {
                        view.keys("enter");
                    }
                    let reopened = view.read(snapshot);
                    if owner
                        .and_then(|owner| controlled_popup(&reopened, owner, node.role))
                        .is_none_or(|part| part.id != node.id)
                    {
                        problems.push(format!("{} could not reopen after {key}", node.id));
                        return;
                    }
                }
                focus_part(view, start);
            }
        } else {
            problems.push(format!("{} needs to receive focus when opened", node.id));
            return;
        }
        close_popup(view, snapshot, node, owner, problems);
        if let Some(owner) = owner {
            let after = view.read(snapshot);
            if !after.node(&node.id).is_some_and(|part| after.visible(part))
                && view.read(|_, window, _| owner_has_focus(&after, window, owner))
            {
                view.keys("enter");
                let reopened = view.read(snapshot);
                match controlled_popup(&reopened, owner, node.role) {
                    None => {
                        problems.push(format!("{} did not reopen its dialog on Enter", owner.id))
                    }
                    Some(popup)
                        if !view.read(|_, window, _| {
                            reopened.physical_focus(window).is_some_and(|part| {
                                reopened.visible(part)
                                    && (part.id == popup.id
                                        || is_descendant(&reopened, part, &popup.id))
                            })
                        }) =>
                    {
                        problems.push(format!(
                            "{} did not receive focus after reopening",
                            popup.id
                        ))
                    }
                    Some(_) => {}
                }
            }
        }
        return;
    }
    if !focus_part(view, node) {
        problems.push(format!(
            "{} needs a focus handle for keyboard testing",
            node.id
        ));
        return;
    }

    if pattern == Pattern::Combobox {
        check_combobox(view, snapshot, node, problems);
        return;
    }
    if pattern == Pattern::Slider {
        check_slider(view, snapshot, initial, node, problems);
        return;
    }

    let key = "space";
    let focus = focused_after(view, snapshot, key);
    let after = view.read(snapshot);
    if focus.is_none()
        || !view.read(|_, window, _| {
            after
                .physical_focus(window)
                .is_some_and(|focused| focused.id == node.id)
        })
    {
        problems.push(format!("{} lost accessible focus on {key}", node.id));
    }
    let Some(changed) = after.node(&node.id) else {
        problems.push(format!("{} disappeared on {key}", node.id));
        return;
    };
    match pattern {
        Pattern::Switch | Pattern::Checkbox => {
            let expected = match node.toggled {
                Some(Toggled::True) => Toggled::False,
                _ => Toggled::True,
            };
            if node.read_only {
                if changed.toggled != node.toggled {
                    problems.push(format!(
                        "{} changed its checked state on Space despite being read-only",
                        node.id
                    ));
                }
            } else if (pattern == Pattern::Switch && changed.toggled != Some(expected))
                || changed.toggled.is_none()
                || changed.toggled == node.toggled
            {
                problems.push(format!("{} did not toggle on Space", node.id));
            } else {
                let mut toggled = changed.toggled;
                let remaining = if pattern == Pattern::Checkbox { 2 } else { 1 };
                for _ in 0..remaining {
                    if focused_after(view, snapshot, "space").is_none() {
                        problems.push(format!("{} lost accessible focus on space", node.id));
                        return;
                    }
                    toggled = view
                        .read(snapshot)
                        .node(&node.id)
                        .and_then(|part| part.toggled);
                    if toggled.is_none() || toggled == node.toggled {
                        break;
                    }
                }
                // A checkbox may cycle through mixed, or treat mixed as an
                // initial state that the user cannot restore with Space.
                if toggled.is_none()
                    || toggled != node.toggled && node.toggled != Some(Toggled::Mixed)
                {
                    problems.push(format!(
                        "{} did not restore its checked state with repeated Space",
                        node.id
                    ));
                }
            }
        }
        Pattern::Accordion => {
            check_accordion_key(view, snapshot, initial, node, "space", &after, problems);
            focus_part(view, node);
            view.keys("enter");
            let after = view.read(snapshot);
            check_accordion_key(view, snapshot, initial, node, "enter", &after, problems);
        }
        Pattern::Disclosure => {
            let check_expansion = |tested,
                                   snapshot: &PatternSnapshot,
                                   problems: &mut Vec<String>| {
                let expanded = snapshot.node(&node.id).and_then(|part| part.expanded);
                if expanded != node.expanded.map(|initial| !initial) {
                    problems.push(format!("{} did not change expansion on {tested}", node.id));
                    return false;
                }
                for id in &node.controls {
                    if snapshot.node(id).map(|panel| panel.visible) != expanded {
                        problems.push(format!("panel {id} visibility disagrees with {}", node.id));
                    }
                }
                true
            };
            if check_expansion("Space", &after, problems) {
                view.keys("space");
            }
            view.keys("enter");
            if check_expansion("Enter", &view.read(snapshot), problems) {
                view.keys("enter");
            }
        }
        _ => {}
    }
}

fn check_accordion_key<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    initial: &PatternSnapshot,
    trigger: &PatternNode,
    key: &str,
    after: &PatternSnapshot,
    problems: &mut Vec<String>,
) {
    if after.node(&trigger.id).and_then(|part| part.expanded) != trigger.expanded.map(|open| !open)
    {
        problems.push(format!("{} did not change expansion on {key}", trigger.id));
    }
    for part in initial.nodes.iter().filter(|part| {
        Pattern::Accordion.role().contains(&part.role) && part.expanded.is_some() && !part.disabled
    }) {
        if let Some(header) = after.node(&part.id) {
            for panel in &header.controls {
                if after.node(panel).map(|part| after.visible(part)) != header.expanded {
                    problems.push(format!(
                        "panel {panel} visibility disagrees with {}",
                        header.id
                    ));
                }
            }
        }
    }
    // Restoring open headers first can also close the probe in an exclusive accordion.
    for expanded in [true, false] {
        for part in initial.nodes.iter().filter(|part| {
            Pattern::Accordion.role().contains(&part.role)
                && part.expanded == Some(expanded)
                && !part.disabled
        }) {
            if view
                .read(snapshot)
                .node(&part.id)
                .and_then(|part| part.expanded)
                != part.expanded
                && focus_part(view, part)
            {
                view.keys("enter");
            }
            if view
                .read(snapshot)
                .node(&part.id)
                .and_then(|part| part.expanded)
                != part.expanded
            {
                problems.push(format!("{} did not restore its initial expansion", part.id));
            }
        }
    }
}

fn check_combobox<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    control: &PatternNode,
    problems: &mut Vec<String>,
) {
    if !control.tab_stop {
        problems.push(format!("{} needs a tab stop", control.id));
    }
    let open = control.expanded == Some(true);
    if !open {
        view.keys("down");
    }
    let current = view.read(snapshot);
    let Some(popup) = current
        .node(&control.id)
        .filter(|control| control.expanded == Some(true))
        .and_then(|control| {
            control
                .controls
                .iter()
                .filter_map(|id| current.node(id))
                .find(|part| {
                    current.visible(part)
                        && matches!(
                            part.role,
                            Role::ListBox | Role::Grid | Role::Tree | Role::Dialog
                        )
                })
        })
    else {
        problems.push(format!(
            "{} needs an expanded and visible controlled popup",
            control.id
        ));
        return;
    };
    if current
        .node(&control.id)
        .and_then(|expanded| expanded.popup_role)
        .unwrap_or(Role::ListBox)
        != popup.role
    {
        problems.push(format!(
            "{} controls a {:?} popup and must announce that role",
            control.id, popup.role
        ));
    }
    if popup.role == Role::ListBox {
        let options: Vec<_> = current
            .nodes
            .iter()
            .filter(|option| {
                option.role == Role::ListBoxOption
                    && current.visible(option)
                    && !option.disabled
                    && is_descendant(&current, option, &popup.id)
            })
            .collect();
        if !options.is_empty() {
            let index = |view: &mut Mounted<V>| {
                view.read(|v, w, a| {
                    let state = snapshot(v, w, a);
                    owner_has_focus(&state, w, control)
                        .then(|| {
                            state.focused(w).and_then(|part| {
                                options.iter().position(|option| option.id == part.id)
                            })
                        })
                        .flatten()
                })
            };
            if index(view).is_none() {
                view.keys("down");
            }
            if let Some(start) = index(view) {
                let mut at = start;
                let last = options.len() - 1;
                for key in ["down", "up"] {
                    view.keys(key);
                    let moved = index(view);
                    let valid = match (key, at) {
                        ("down", i) if i == last => moved == Some(0) || moved == Some(last),
                        ("down", i) => moved == Some(i + 1),
                        (_, 0) => moved == Some(0) || moved == Some(last),
                        (_, i) => moved == Some(i - 1),
                    };
                    if let Some(current) = moved {
                        at = current;
                    }
                    if !valid {
                        problems.push(format!(
                            "{} did not retain focus and move its active option on {key}",
                            control.id
                        ));
                    }
                }
            } else {
                problems.push(format!(
                    "{} did not retain focus with an active option",
                    control.id
                ));
            }
        }
    }
    close_popup(view, snapshot, popup, Some(control), problems);
    if open {
        view.keys("down");
        if !view
            .read(snapshot)
            .node(&control.id)
            .is_some_and(|part| part.expanded == Some(true))
        {
            problems.push(format!("{} did not restore its open popup", control.id));
        }
    }
}

fn check_slider<V: Render>(
    view: &mut Mounted<V>,
    snapshot: &impl Fn(&V, &Window, &App) -> PatternSnapshot,
    initial: &PatternSnapshot,
    node: &PatternNode,
    problems: &mut Vec<String>,
) {
    let Some((min, max, start)) = node.range else {
        return;
    };
    if !min.is_finite()
        || !max.is_finite()
        || !start.is_finite()
        || start < min
        || start > max
        || min >= max
    {
        return;
    }

    let vertical = initial.orientation == Orientation::Vertical;
    let (increase, decrease) = match (vertical, initial.direction) {
        (true, _) => ("up", "down"),
        (false, Direction::Rtl) => ("left", "right"),
        (false, Direction::Ltr) => ("right", "left"),
    };
    let mut press = |key| {
        view.keys(key);
        view.read(|state, window, app| {
            let current = snapshot(state, window, app);
            current
                .focused(window)
                .filter(|focused| focused.id == node.id)?;
            current
                .node(&node.id)?
                .range
                .map(|(_, _, value)| value)
                .filter(|value| (min..=max).contains(value))
        })
    };

    if node.read_only {
        let key = if start >= max { decrease } else { increase };
        match press(key) {
            Some(next) if next == start => {}
            Some(next) => problems.push(format!(
                "{} changed its value from {start} to {next} on {key} despite being read-only",
                node.id
            )),
            None => problems.push(format!(
                "{} lost accessible slider focus or value on {key}",
                node.id
            )),
        }
        return;
    }

    let mut stalled = Vec::new();
    let mut value = start;
    let pairs = [("up", "down"), (increase, decrease)];
    for (up, down) in &pairs[usize::from(vertical)..] {
        let Some(raised) = press(up) else {
            problems.push(format!(
                "{} lost accessible slider focus or value on {up}",
                node.id
            ));
            return;
        };
        let at_upper_end = raised == value;
        if at_upper_end {
            stalled.push((up, raised));
        }
        let Some(lowered) = press(down) else {
            problems.push(format!(
                "{} lost accessible slider focus or value on {down}",
                node.id
            ));
            return;
        };
        if raised < value {
            problems.push(format!("{} did not increase on {up}", node.id));
        }
        if lowered >= raised {
            problems.push(format!("{} did not decrease on {down}", node.id));
        }
        value = if at_upper_end {
            let restored = press(up);
            if restored != Some(raised) {
                problems.push(format!("{} did not increase on {up}", node.id));
            }
            restored.unwrap_or(lowered)
        } else {
            lowered
        };
    }
    let Some(upper) = press("end") else {
        problems.push(format!(
            "{} lost accessible slider focus or value on end",
            node.id
        ));
        return;
    };
    for (key, observed) in stalled {
        if observed != upper {
            problems.push(format!("{} did not increase on {key}", node.id));
        }
    }
    // The declared maximum can be between steps. End must reach a value
    // from which neither increment key can advance.
    if upper <= min || upper < value || press("up") != Some(upper) || press(increase) != Some(upper)
    {
        problems.push(format!(
            "{} did not reach its upper endpoint on end",
            node.id
        ));
    }
    if press("home") != Some(min) {
        problems.push(format!(
            "{} did not set its value to {min} on home",
            node.id
        ));
        return;
    }
    value = min;
    if upper - start < start - min {
        value = press("end").unwrap_or(value);
    }
    for (up, down) in [("pageup", "pagedown"), (increase, decrease)] {
        let distance = (start - value).abs();
        if distance == 0. {
            break;
        }
        let (key, undo) = if value < start {
            (up, down)
        } else {
            (down, up)
        };
        let Some(next) = press(key) else { break };
        let step = if value < start {
            next - value
        } else {
            value - next
        };
        if step <= 0. || !step.is_finite() {
            value = next;
            continue;
        }

        let count = ((distance / step + 1e-9).floor() as usize).min(10_000);
        if count == 0 {
            value = press(undo).unwrap_or(next);
            continue;
        }
        value = next;
        for _ in 1..count {
            let Some(next) = press(key) else { break };
            if next == value {
                break;
            }
            value = next;
        }
    }
    let tolerance = f64::EPSILON * start.abs().max(1.) * 8.;
    if (value - start).abs() > tolerance {
        problems.push(format!(
            "{} finished at {value} instead of its original value {start}",
            node.id
        ));
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
mod tests {
    use super::*;
    use crate::{
        number::{StepRange, TrackDirection},
        slider::SliderBinding,
        testing::mount,
    };
    use gpui::{
        Context, Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
        StatefulInteractiveElement, TestAppContext, div,
    };

    struct GridCombobox {
        focus: FocusHandle,
        open: bool,
    }

    impl Render for GridCombobox {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("date")
                .role(Role::ComboBox)
                .aria_label("Date")
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    match event.keystroke.key.as_str() {
                        "down" => this.open = true,
                        "escape" => this.open = false,
                        _ => return,
                    }
                    cx.notify();
                }))
                .children(
                    self.open
                        .then(|| div().id("dates").role(Role::Grid).aria_label("Dates")),
                )
        }
    }

    #[gpui::test]
    fn grid_combobox_checks_announced_popup_role(cx: &mut TestAppContext) {
        for role in [Some(Role::Grid), None, Some(Role::Tree)] {
            let mut view = mount(cx, |_, cx| GridCombobox {
                focus: cx.focus_handle().tab_stop(true),
                open: false,
            });
            view.keys("tab");
            let result = check_pattern(&mut view, Pattern::Combobox, |widget, _, _| {
                let mut input = PatternNode::new("date", Role::ComboBox);
                input.name = "Date".into();
                input.focus = Some(widget.focus.clone());
                input.tab_stop = true;
                input.expanded = Some(widget.open);
                input.controls.push("dates".into());
                input.popup_role = if widget.open { role } else { None };
                let mut grid = PatternNode::new("dates", Role::Grid);
                grid.visible = widget.open;
                PatternSnapshot {
                    nodes: vec![input, grid],
                    ..Default::default()
                }
            });
            if role == Some(Role::Grid) {
                result.unwrap();
            } else {
                assert_eq!(
                    result.unwrap_err().problems(),
                    ["date controls a Grid popup and must announce that role"]
                );
            }
            assert!(view.read(|widget, window, _| !widget.open && widget.focus.is_focused(window)));
        }
    }

    #[gpui::test]
    fn slider_checker_accepts_native_ltr_and_rtl(cx: &mut TestAppContext) {
        for (direction, track) in [
            (Direction::Ltr, TrackDirection::LeftToRight),
            (Direction::Rtl, TrackDirection::RightToLeft),
        ] {
            let mut view = mount(cx, |_, cx| {
                SliderBinding::sample("Volume", StepRange::new(0., 10., 1.).unwrap(), 5., cx)
                    .sample_direction(track)
            });
            check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
                let mut thumb = PatternNode::new("slider", Role::Slider);
                thumb.name = "Volume".into();
                thumb.focus = Some(slider.focus_handle(app));
                thumb.range = Some((0., 10., slider.get_value().as_ref()[0]));
                PatternSnapshot {
                    nodes: vec![thumb],
                    direction,
                    ..Default::default()
                }
            })
            .unwrap();
            assert_eq!(view.read(|slider, _, _| slider.get_value().as_ref()[0]), 5.);
        }
    }

    struct TrappedDialog {
        open: bool,
        reopened: bool,
        buttons: [FocusHandle; 2],
        page: FocusHandle,
    }

    impl Render for TrappedDialog {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    div()
                        .id("background")
                        .track_focus(&self.page)
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "enter" {
                                this.open = true;
                                this.reopened = true;
                                this.buttons[0].focus(window, cx);
                                cx.notify();
                            }
                        })),
                )
                .children(self.open.then(|| {
                    div()
                        .id("dialog")
                        .role(Role::Dialog)
                        .aria_label("Settings")
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "tab" => {
                                    let next = usize::from(this.buttons[0].is_focused(window));
                                    this.buttons[next].focus(window, cx);
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                                "escape" => {
                                    this.open = false;
                                    this.page.focus(window, cx);
                                    cx.notify();
                                }
                                _ => {}
                            }
                        }))
                        .children(self.buttons.iter().zip(["one", "two"]).map(|(handle, id)| {
                            div()
                                .id(id)
                                .role(Role::Button)
                                .aria_label(id)
                                .track_focus(handle)
                        }))
                }))
        }
    }

    #[gpui::test]
    fn dialog_checker_distinguishes_focus_trap_from_inert_background(cx: &mut TestAppContext) {
        for (has_trigger, wrapper, page_inert) in [
            (true, false, false),
            (true, false, true),
            (false, false, true),
            (false, true, true),
            (false, true, false),
        ] {
            let mut view = mount(cx, |window, cx| {
                let buttons = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
                buttons[0].focus(window, cx);
                TrappedDialog {
                    open: true,
                    reopened: false,
                    buttons,
                    page: cx.focus_handle().tab_stop(true),
                }
            });
            let result = check_pattern(&mut view, Pattern::Dialog, |fixture, _, _| {
                let mut page = PatternNode::new("background", Role::Button);
                page.focus = Some(fixture.page.clone());
                page.tab_stop = true;
                page.name = "Open settings".into();
                page.inert = page_inert && fixture.open;
                if has_trigger {
                    page.controls.push("dialog".into());
                    page.expanded = Some(fixture.open);
                }
                let mut unrelated = PatternNode::new("closed panel", Role::GenericContainer);
                unrelated.inert = true;
                let mut dialog = PatternNode::new("dialog", Role::Dialog);
                dialog.visible = fixture.open;
                dialog.name = "Settings".into();
                let mut nodes = vec![page, unrelated];
                if wrapper {
                    dialog.parent = Some("layer".into());
                    nodes.push(PatternNode::new("layer", Role::GenericContainer));
                    let mut backdrop = PatternNode::new("backdrop", Role::GenericContainer);
                    backdrop.parent = Some("layer".into());
                    nodes.push(backdrop);
                }
                nodes.push(dialog);
                for (id, focus) in ["one", "two"].into_iter().zip(&fixture.buttons) {
                    let mut button = PatternNode::new(id, Role::Button);
                    button.name = id.into();
                    button.parent = Some("dialog".into());
                    button.tab_stop = true;
                    button.focus = Some(focus.clone());
                    nodes.push(button);
                }
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            });
            if page_inert {
                assert_eq!(
                    result.unwrap_err().problems(),
                    ["dialog makes the background inert but does not announce modality"]
                );
            } else {
                result.unwrap();
            }
            assert_eq!(view.read(|fixture, _, _| fixture.open), has_trigger);
        }
    }

    #[gpui::test]
    fn dialog_checker_requires_enter_to_open_a_controlled_dialog(cx: &mut TestAppContext) {
        for (role, still_controls, new_id) in [
            (Role::GenericContainer, true, false),
            (Role::Dialog, false, false),
            (Role::Dialog, true, true),
        ] {
            let mut view = mount(cx, |window, cx| {
                let buttons = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
                buttons[0].focus(window, cx);
                TrappedDialog {
                    open: true,
                    reopened: false,
                    buttons,
                    page: cx.focus_handle().tab_stop(true),
                }
            });
            let result = check_pattern(&mut view, Pattern::Dialog, |fixture, _, _| {
                let id = if fixture.reopened && new_id {
                    "replacement"
                } else {
                    "dialog"
                };
                let mut trigger = PatternNode::new("trigger", Role::Button);
                trigger.focus = Some(fixture.page.clone());
                if !fixture.reopened || still_controls {
                    trigger.controls.push(id.into());
                }
                let mut dialog =
                    PatternNode::new(id, if fixture.reopened { role } else { Role::Dialog });
                dialog.visible = fixture.open;
                dialog.name = "Settings".into();
                let mut nodes = vec![trigger, dialog];
                for (name, focus) in ["one", "two"].into_iter().zip(&fixture.buttons) {
                    let mut button = PatternNode::new(name, Role::Button);
                    button.parent = Some(id.into());
                    button.tab_stop = true;
                    button.focus = Some(focus.clone());
                    nodes.push(button);
                }
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            });
            if still_controls && role == Role::Dialog {
                result.unwrap();
            } else {
                assert_eq!(
                    result.unwrap_err().problems(),
                    ["trigger did not reopen its dialog on Enter"]
                );
            }
        }
    }

    #[gpui::test]
    fn checkbox_checker_restores_each_state_in_a_three_state_cycle(cx: &mut TestAppContext) {
        struct TriStateCheckbox {
            focus: FocusHandle,
            toggled: Toggled,
            presses: usize,
            blur_on_restore: bool,
        }

        impl Render for TriStateCheckbox {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("include")
                    .role(Role::CheckBox)
                    .aria_label("Include files")
                    .aria_toggled(self.toggled)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "space" {
                            this.toggled = match this.toggled {
                                Toggled::False => Toggled::Mixed,
                                Toggled::Mixed => Toggled::True,
                                Toggled::True => Toggled::False,
                            };
                            this.presses += 1;
                            if this.blur_on_restore && this.presses == 3 {
                                window.blur(cx);
                            }
                            cx.notify();
                        }
                    }))
            }
        }

        for (toggled, blur_on_restore) in [
            (Toggled::False, false),
            (Toggled::Mixed, false),
            (Toggled::True, false),
            (Toggled::False, true),
        ] {
            let mut view = mount(cx, |_, cx| TriStateCheckbox {
                focus: cx.focus_handle().tab_stop(true),
                toggled,
                presses: 0,
                blur_on_restore,
            });
            let result = check_pattern(&mut view, Pattern::Checkbox, |checkbox, _, _| {
                let mut node = PatternNode::new("include", Role::CheckBox);
                node.name = "Include files".into();
                node.focus = Some(checkbox.focus.clone());
                node.toggled = Some(checkbox.toggled);
                PatternSnapshot {
                    nodes: vec![node],
                    ..Default::default()
                }
            });
            if blur_on_restore {
                assert_eq!(
                    result.unwrap_err().problems(),
                    ["include lost accessible focus on space"]
                );
            } else {
                result.unwrap();
            }
            assert_eq!(view.read(|checkbox, _, _| checkbox.toggled), toggled);
            assert_eq!(view.read(|checkbox, _, _| checkbox.presses), 3);
        }
    }

    #[gpui::test]
    fn checkbox_checker_ignores_hidden_form_control(cx: &mut TestAppContext) {
        use crate::{
            agent::{AgentCheckbox, ToggleOptions},
            forms::CheckedState,
        };

        let mut view = mount(cx, |_, cx| {
            AgentCheckbox::new(
                "Cheese",
                ToggleOptions {
                    default_checked: Some(CheckedState::Checked),
                    ..Default::default()
                },
                cx,
            )
        });
        check_pattern(&mut view, Pattern::Checkbox, |checkbox, _, app| {
            let mut group = PatternNode::new("toppings", Role::Group);
            group.name = "Toppings".into();
            let mut button = PatternNode::new("cheese", Role::CheckBox);
            button.name = "Cheese".into();
            button.parent = Some("toppings".into());
            button.focus = Some(checkbox.focus_handle(app));
            button.toggled = Some((checkbox.checked() == CheckedState::Checked).into());
            let mut form_control = PatternNode::new("form control", Role::CheckBox);
            form_control.parent = Some("toppings".into());
            form_control.visible = false;
            form_control.toggled = button.toggled;
            PatternSnapshot {
                nodes: vec![group, button, form_control],
                ..Default::default()
            }
        })
        .unwrap();
        assert_eq!(
            view.read(|checkbox, _, _| checkbox.checked()),
            CheckedState::Checked
        );
    }

    struct CompositeFixture {
        pattern: Pattern,
        hidden: Option<usize>,
        extra_stop: bool,
        handles: [FocusHandle; 3],
        selected: usize,
    }

    impl CompositeFixture {
        fn item_role(&self) -> Role {
            match self.pattern {
                Pattern::Tabs => Role::Tab,
                Pattern::RadioGroup => Role::RadioButton,
                _ => Role::Button,
            }
        }

        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut group = PatternNode::new("group", self.pattern.role()[0]);
            group.name = "Choices".into();
            let mut nodes = vec![group];
            for (index, handle) in self.handles.iter().enumerate() {
                let mut item = PatternNode::new(format!("item-{index}"), self.item_role());
                item.name = format!("Choice {index}");
                item.parent = Some("group".into());
                item.focus = Some(handle.clone());
                item.tab_stop = self.selected == index || self.extra_stop;
                item.visible = self.hidden != Some(index);
                if self.pattern == Pattern::RadioGroup {
                    item.toggled = Some((self.selected == index).into());
                }
                if self.pattern == Pattern::Tabs {
                    item.selected = Some(self.selected == index);
                    let panel_id = format!("panel-{index}");
                    item.controls.push(panel_id.clone());
                    let mut panel = PatternNode::new(panel_id, Role::TabPanel);
                    panel.visible = self.selected == index;
                    nodes.push(panel);
                }
                nodes.push(item);
            }
            PatternSnapshot {
                nodes,
                ..Default::default()
            }
        }
    }

    impl Render for CompositeFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let visible: Vec<_> = (0..self.handles.len())
                .filter(|index| Some(*index) != self.hidden)
                .collect();
            div()
                .id("group")
                .role(self.pattern.role()[0])
                .aria_label("Choices")
                .children(visible.iter().map(|&index| {
                    div()
                        .id(index)
                        .role(self.item_role())
                        .aria_label(format!("Choice {index}"))
                        .track_focus(&self.handles[index])
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let last = visible.len() - 1;
                    let position = visible
                        .iter()
                        .position(|index| *index == this.selected)
                        .unwrap();
                    let next = match event.keystroke.key.as_str() {
                        "left" | "up" => (position + last) % visible.len(),
                        "right" | "down" => (position + 1) % visible.len(),
                        "home" => 0,
                        "end" => last,
                        _ => return,
                    };
                    this.selected = visible[next];
                    this.handles[this.selected].focus(window, cx);
                    cx.notify();
                }))
        }
    }

    #[gpui::test]
    fn composite_checker_skips_hidden_controls_and_rejects_extra_tab_stops(
        cx: &mut TestAppContext,
    ) {
        for (pattern, hidden, selected, extra_stop) in [
            (Pattern::Toolbar, Some(1), 0, false),
            (Pattern::RadioGroup, Some(0), 1, false),
            (Pattern::RadioGroup, Some(1), 0, false),
            (Pattern::Tabs, Some(2), 0, true),
        ] {
            let mut view = mount(cx, |_, cx| CompositeFixture {
                pattern,
                hidden,
                extra_stop,
                handles: std::array::from_fn(|index| {
                    cx.focus_handle().tab_stop(index == selected || extra_stop)
                }),
                selected,
            });
            view.keys("tab");
            assert!(view.read(|group, window, _| group.handles[selected].is_focused(window)));
            let result = check_pattern(&mut view, pattern, CompositeFixture::snapshot);
            if extra_stop {
                assert_eq!(
                    result.unwrap_err().problems(),
                    ["group needs exactly one tab stop"]
                );
            } else {
                result.unwrap();
            }
        }
    }

    struct StallingSlider {
        focus: FocusHandle,
        value: f64,
    }

    impl Render for StallingSlider {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("slider")
                .role(Role::Slider)
                .aria_label("Volume")
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    this.value = match event.keystroke.key.as_str() {
                        "up" if this.value == 3. => 3.,
                        "up" | "right" => (this.value + 3.).min(9.),
                        "down" | "left" => (this.value - 3.).max(0.),
                        "end" => 9.,
                        "home" => 0.,
                        _ => return,
                    };
                    cx.notify();
                }))
        }
    }

    #[gpui::test]
    fn slider_checker_rejects_up_stalling_below_reachable_end(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| StallingSlider {
            focus: cx.focus_handle().tab_stop(true),
            value: 3.,
        });
        let error = check_pattern(&mut view, Pattern::Slider, |slider, _, _| {
            let mut thumb = PatternNode::new("slider", Role::Slider);
            thumb.name = "Volume".into();
            thumb.focus = Some(slider.focus.clone());
            thumb.range = Some((0., 10., slider.value));
            PatternSnapshot {
                nodes: vec![thumb],
                ..Default::default()
            }
        })
        .unwrap_err();
        assert_eq!(error.problems(), ["slider did not increase on up"]);
        assert_eq!(view.read(|slider, _, _| slider.value), 3.);
    }
}
