//! Native tree view and subtree reordering.

use crate::drag_and_drop::{TreeReorder, TreeReorderRow, TreeReordered, create_tree_reorder};

use crate::agent::{Control, State};
use crate::collections::{CheckStrategy, Tree as TreeModel, TreeDirection, TreeNavigation};
use crate::controls::CheckState;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tree_view")))]
use crate::drag_and_drop::TreeReorderReason;
use crate::forms::{FormControl, FormValue, Violation};
use crate::navigation::{Item, SelectionMode};
use crate::text::Typeahead;
use gpui::{
    AccessibleAction, App, ClickEvent, Context, DragMoveEvent, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, Render, Role, ScrollHandle,
    SharedString, Subscription, Task, Toggled, Window, div, prelude::*, px, rgb,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use web_time::Instant;

/// A labeled node in a native tree.
pub type TreeItem = crate::collections::TreeNode<SharedString, SharedString>;

/// Builds tree items from slash-separated paths in depth-first order.
///
/// # Panics
///
/// Only on a broken internal invariant: each path is listed under one parent.
pub fn tree_items_from_paths(paths: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<TreeItem> {
    let mut items: Vec<TreeItem> = Vec::new();
    let mut indices = HashMap::new();
    let mut children = HashMap::<Option<SharedString>, Vec<usize>>::new();
    for path in paths {
        let path = path.as_ref();
        if path.is_empty() {
            continue;
        }
        let folder = path.ends_with('/');
        let mut segments = path.strip_suffix('/').unwrap_or(path).split('/').peekable();
        let mut prefix = String::new();
        let mut parent = None;
        while let Some(segment) = segments.next() {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(segment);
            let key = SharedString::from(prefix.clone());
            let branch = segments.peek().is_some() || folder;
            if let Some(&index) = indices.get(&key) {
                let item: &mut TreeItem = &mut items[index];
                item.branch |= branch;
            } else {
                let index = items.len();
                indices.insert(key.clone(), index);
                children.entry(parent.clone()).or_default().push(index);
                items.push(TreeItem {
                    key: key.clone(),
                    parent,
                    branch,
                    disabled: false,
                    data: segment.to_owned().into(),
                });
            }
            parent = Some(key);
        }
    }
    for siblings in children.values_mut() {
        siblings.sort_by_key(|&index| !items[index].branch);
    }
    let mut stack: Vec<_> = children
        .remove(&None)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .collect();
    let mut items: Vec<_> = items.into_iter().map(Some).collect();
    let mut result = Vec::with_capacity(items.len());
    while let Some(index) = stack.pop() {
        let item = items[index]
            .take()
            .expect("each path occurs in one sibling list");
        if let Some(nested) = children.remove(&Some(item.key.clone())) {
            stack.extend(nested.into_iter().rev());
        }
        result.push(item);
    }
    result
}

/// Initial values and interaction policy for a tree.
#[derive(Clone, Debug)]
pub struct TreeOptions {
    /// Selection cardinality, or none for an action-only tree.
    pub selection: Option<SelectionMode>,
    /// Select on keyboard focus movement in single-select mode.
    pub automatic_activation: bool,
    /// Allow disabled rows to receive focus.
    pub focusable_when_disabled: bool,
    /// Expand or collapse a branch when pressing its row.
    pub expand_on_press: bool,
    /// Checkbox strategy, or none to hide checkboxes.
    pub check_strategy: Option<CheckStrategy>,
    /// Initially selected keys.
    pub selected: Vec<SharedString>,
    /// Initially checked keys.
    pub checked: Vec<SharedString>,
    /// Initially expanded keys.
    pub expanded: Vec<SharedString>,
    /// Reverse horizontal navigation and indentation.
    pub rtl: bool,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            selection: Some(SelectionMode::Single),
            automatic_activation: false,
            focusable_when_disabled: true,
            expand_on_press: true,
            check_strategy: None,
            selected: Vec::new(),
            checked: Vec::new(),
            expanded: Vec::new(),
            rtl: false,
        }
    }
}

/// Observable tree interactions and state changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeEvent {
    /// Selected keys after a change, or requested keys in a controlled tree.
    Selected(Vec<SharedString>),
    /// Expanded keys after a change, or requested keys in a controlled tree.
    Expanded(Vec<SharedString>),
    /// Checked keys after a check change.
    Checked(Vec<SharedString>),
    /// A row was pressed or activated with Enter.
    Action(SharedString),
    /// The logical highlight moved to a row, which may still be unmounted.
    Highlighted(SharedString),
    /// A reorder was accepted.
    Reordered(TreeReordered<SharedString>),
}

/// How a tree row was activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeActionSource {
    /// A pointer press on the row.
    Pointer,
    /// Enter on the highlighted row.
    Keyboard,
    /// An accessibility click on the row.
    Accessibility,
    /// A press through the agent control.
    Agent,
}

/// Activation details for subscribers that need the input source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeAction {
    /// The activated row.
    pub key: SharedString,
    /// The input that activated it.
    pub source: TreeActionSource,
}

/// A selection made by automatic keyboard activation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeKeyboardSelection {
    /// The key selected by the navigation gesture.
    pub key: SharedString,
    /// The original keystroke, including when focus had to wait for children.
    pub keystroke: Keystroke,
}

/// Keyboard navigation to a logical visible row, even if it is not mounted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeKeyboardHighlight {
    /// The newly highlighted row.
    pub key: SharedString,
    /// Zero-based index in the full list of visible rows.
    pub index: usize,
    /// The navigation input.
    pub keystroke: Keystroke,
}

/// State shared by a row and any separately rendered parts of that row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeItemState {
    /// The row label.
    pub label: SharedString,
    /// One-based depth.
    pub level: usize,
    /// One-based sibling position and sibling count.
    pub position: (usize, usize),
    /// Whether expansion and draft order expose the row.
    pub visible: bool,
    /// Whether this row can have children.
    pub branch: bool,
    /// Whether this branch is open.
    pub expanded: bool,
    /// Whether the row is selected.
    pub selected: bool,
    /// The effective check state when checking is enabled.
    pub checked: Option<CheckState>,
    /// Whether keyboard navigation currently targets the row.
    pub highlighted: bool,
    /// Whether the tree or the row disables interaction.
    pub disabled: bool,
    /// Whether children are loading.
    pub loading: bool,
    /// The child-loading error, if any.
    pub error: Option<SharedString>,
    /// Whether the row belongs to the subtree being moved.
    pub moving: bool,
}

#[derive(Debug)]
struct DeferredChildFocus {
    branch: SharedString,
    keystroke: Keystroke,
}

type ReorderValidator =
    Box<dyn Fn(&[TreeReorderRow<SharedString>], &TreeReordered<SharedString>) -> bool>;

type ChildrenLoader =
    Box<dyn Fn(SharedString) -> Pin<Box<dyn Future<Output = Result<(), SharedString>>>>>;

#[derive(Debug)]
enum ChildrenLoad {
    Loading(Task<()>),
    Failed(SharedString),
    Loaded,
}

struct RowDrag {
    owner: gpui::EntityId,
    label: SharedString,
}

struct DragLabel(SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        div()
            .px_2()
            .rounded_sm()
            .bg(rgb(palette.highlight))
            .child(self.0.clone())
    }
}

/// A scrollable tree backed by the shared collection model.
pub struct Tree {
    label: SharedString,
    model: TreeModel<SharedString, SharedString>,
    options: TreeOptions,
    initial: TreeOptions,
    owner_disabled: bool,
    field_disabled: bool,
    read_only: bool,
    current: Option<SharedString>,
    range: Option<(SharedString, Vec<SharedString>)>,
    search: Typeahead,
    epoch: Instant,
    focus: FocusHandle,
    scroll: ScrollHandle,
    focus_out: Option<Subscription>,
    reorder: Option<TreeReorder<SharedString>>,
    validator: Option<ReorderValidator>,
    drag_origin: Option<(Pixels, usize)>,
    announcement: Option<(u64, String)>,
    pointer_start: Option<Pixels>,
    loader: Option<ChildrenLoader>,
    loads: HashMap<SharedString, ChildrenLoad>,
    deep: HashSet<SharedString>,
    deep_all: bool,
    step_into: Option<DeferredChildFocus>,
    controlled_selection: bool,
    proposed_selection: Option<Vec<SharedString>>,
    controlled_expansion: bool,
    pending_reveal: Option<SharedString>,
    rendered_keys: Option<HashSet<SharedString>>,
    pending_scroll: Option<SharedString>,
    active_row: Option<SharedString>,
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("label", &self.label)
            .field("model", &self.model)
            .field("options", &self.options)
            .field("initial", &self.initial)
            .field("owner_disabled", &self.owner_disabled)
            .field("field_disabled", &self.field_disabled)
            .field("read_only", &self.read_only)
            .field("current", &self.current)
            .field("range", &self.range)
            .field("search", &self.search)
            .field("epoch", &self.epoch)
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .field("focus_out", &self.focus_out)
            .field("reorder", &self.reorder)
            .field("drag_origin", &self.drag_origin)
            .field("announcement", &self.announcement)
            .field("pointer_start", &self.pointer_start)
            .field("loads", &self.loads)
            .field("deep", &self.deep)
            .field("deep_all", &self.deep_all)
            .field("step_into", &self.step_into)
            .field("controlled_selection", &self.controlled_selection)
            .field("proposed_selection", &self.proposed_selection)
            .field("controlled_expansion", &self.controlled_expansion)
            .field("pending_reveal", &self.pending_reveal)
            .field("rendered_keys", &self.rendered_keys)
            .field("pending_scroll", &self.pending_scroll)
            .field("active_row", &self.active_row)
            .finish_non_exhaustive()
    }
}

impl Focusable for Tree {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<TreeEvent> for Tree {}
impl EventEmitter<TreeAction> for Tree {}
impl EventEmitter<TreeKeyboardSelection> for Tree {}
impl EventEmitter<TreeKeyboardHighlight> for Tree {}

impl Tree {
    /// Creates a tree with its initial values and the supplied labels.
    pub fn new(
        label: impl Into<SharedString>,
        mut model: TreeModel<SharedString, SharedString>,
        mut options: TreeOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        for key in &options.expanded {
            model.set_expanded(key, true);
        }
        options.selected.retain(|key| model.node(key).is_some());
        let mut seen = HashSet::new();
        options.selected.retain(|key| seen.insert(key.clone()));
        options.selected.truncate(match options.selection {
            None => 0,
            Some(SelectionMode::Single) => 1,
            Some(SelectionMode::Multiple) => usize::MAX,
        });
        let mut tree = Self {
            label: label.into(),
            model,
            initial: options.clone(),
            options,
            owner_disabled: false,
            field_disabled: false,
            read_only: false,
            current: None,
            range: None,
            search: Typeahead::default(),
            epoch: Instant::now(),
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            focus_out: None,
            reorder: None,
            validator: None,
            drag_origin: None,
            announcement: None,
            pointer_start: None,
            loader: None,
            loads: HashMap::new(),
            deep: HashSet::new(),
            deep_all: false,
            step_into: None,
            controlled_selection: false,
            proposed_selection: None,
            controlled_expansion: false,
            pending_reveal: None,
            rendered_keys: None,
            pending_scroll: None,
            active_row: None,
        };
        tree.options.expanded = tree
            .all_rows()
            .into_iter()
            .filter(|row| tree.model.is_expanded(&row.key))
            .map(|row| row.key)
            .collect();
        tree.initial.expanded.clone_from(&tree.options.expanded);
        tree.repair_focus();
        tree
    }

    /// Returns the committed tree model.
    #[must_use]
    pub fn model(&self) -> &TreeModel<SharedString, SharedString> {
        &self.model
    }

    /// Loads empty branches on demand. The owner supplies rows through
    /// [`Self::set_items`]. Cancelling a request drops its future.
    #[must_use]
    pub fn with_load_children<F>(mut self, load: impl Fn(SharedString) -> F + 'static) -> Self
    where
        F: Future<Output = Result<(), SharedString>> + 'static,
    {
        self.loader = Some(Box::new(move |key| Box::pin(load(key))));
        self
    }

    /// Reports whether the branch has a request in progress.
    #[must_use]
    pub fn is_loading(&self, key: &SharedString) -> bool {
        matches!(self.loads.get(key), Some(ChildrenLoad::Loading(_)))
    }

    /// Returns the branch's last load error until a retry starts.
    #[must_use]
    pub fn load_error(&self, key: &SharedString) -> Option<&SharedString> {
        match self.loads.get(key) {
            Some(ChildrenLoad::Failed(error)) => Some(error),
            _ => None,
        }
    }

    /// Limits the mounted rows for a virtualizing owner. Passing None mounts all visible rows.
    /// Navigation and sibling positions still use the full tree.
    pub fn set_rendered_keys(
        &mut self,
        keys: Option<HashSet<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        if self.rendered_keys != keys {
            self.rendered_keys = keys;
            cx.notify();
        }
    }

    fn is_mounted(&self, key: &SharedString) -> bool {
        self.rendered_keys
            .as_ref()
            .is_none_or(|keys| keys.contains(key))
    }

    /// Returns a row's state even when it is collapsed or unmounted.
    #[must_use]
    pub fn item_state(&self, key: &SharedString) -> Option<TreeItemState> {
        let node = self.model.node(key)?;
        let draft = self
            .reorder
            .as_ref()
            .filter(|reorder| reorder.grabbed().is_some());
        let (position, level) =
            if let Some((index, size, depth)) = draft.and_then(|reorder| reorder.position(key)) {
                ((index + 1, size), depth + 1)
            } else {
                (self.model.position(key)?, self.model.level(key)?)
            };
        Some(TreeItemState {
            label: node.data.clone(),
            level,
            position,
            visible: self.shown_rows().iter().any(|row| &row.key == key),
            branch: self.model.is_branch(key),
            expanded: self.model.is_expanded(key),
            selected: self.selected().contains(key),
            checked: self.options.check_strategy.map(|_| self.checked_state(key)),
            highlighted: self.highlighted() == Some(key),
            disabled: self.is_disabled() || node.disabled,
            loading: self.is_loading(key),
            error: self.load_error(key).cloned(),
            moving: draft.is_some_and(|reorder| reorder.moving(key)),
        })
    }

    /// Observes changes to one row. Removed rows report None.
    pub fn observe_item(
        tree: &gpui::Entity<Self>,
        key: SharedString,
        cx: &mut App,
        mut on_change: impl FnMut(Option<TreeItemState>, &mut App) + 'static,
    ) -> Subscription {
        let mut previous = tree.read(cx).item_state(&key);
        cx.observe(tree, move |tree, cx| {
            let next = tree.read(cx).item_state(&key);
            if previous != next {
                previous.clone_from(&next);
                on_change(next, cx);
            }
        })
    }

    /// Replaces owner-supplied rows while preserving state for surviving keys.
    /// Invalid topology leaves the current rows and requests intact.
    ///
    /// # Errors
    ///
    /// Returns [`TreeCycle`](crate::collections::TreeCycle) when an item is its
    /// own ancestor.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the tree's rows are always a valid
    /// depth-first sequence.
    pub fn set_items(
        &mut self,
        items: impl IntoIterator<Item = TreeItem>,
        cx: &mut Context<Self>,
    ) -> Result<(), crate::collections::TreeCycle> {
        let mut model = TreeModel::new(items)?;
        let previous_focus = self.current.clone();
        let mut candidate = self.current.as_ref();
        while let Some(key) = candidate.filter(|key| model.node(key).is_none()) {
            candidate = self.model.parent(key).map(|node| &node.key);
        }
        self.current = candidate.cloned();
        let expanded = self.expanded().to_vec();
        self.options
            .expanded
            .retain(|key| model.set_expanded(key, true));
        self.loads.retain(|key, _| model.is_branch(key));
        self.deep.retain(|key| model.is_branch(key));
        if self
            .pending_reveal
            .as_ref()
            .is_some_and(|key| model.node(key).is_none())
        {
            self.pending_reveal = None;
        }
        let old = std::mem::replace(&mut self.model, model);
        let mut proposed_expansion = false;
        if self.deep_all || !self.deep.is_empty() {
            let mut proposed = self.options.expanded.clone();
            let mut inside = None;
            for row in self.all_rows() {
                if inside.is_some_and(|depth| row.depth <= depth) {
                    inside = None;
                }
                if (self.deep_all || inside.is_some())
                    && (!old.is_branch(&row.key) || old.children(Some(&row.key)).next().is_none())
                    && !self.needs_load(&row.key)
                    && self.model.is_branch(&row.key)
                    && !self.model.is_expanded(&row.key)
                {
                    proposed.push(row.key.clone());
                }
                if inside.is_none() && self.deep.contains(&row.key) {
                    inside = Some(row.depth);
                }
            }
            if self.controlled_expansion {
                proposed_expansion = self.options.expanded != proposed;
                self.request_expansion(proposed, cx);
            } else {
                for key in proposed.iter().skip(self.options.expanded.len()) {
                    self.model.set_expanded(key, true);
                }
                self.options.expanded = proposed;
            }
        }
        if let Some(mut reorder) = self.reorder.take() {
            let rows = self.all_rows();
            reorder.set_rows(rows).expect("valid model");
            if reorder.grabbed().is_none() {
                self.drag_origin = None;
                self.pointer_start = None;
            }
            self.reorder = Some(reorder);
        }
        let selected = self.selected().to_vec();
        self.set_selected(selected, cx);
        let checked = self
            .checked()
            .iter()
            .filter(|key| self.model.node(key).is_some())
            .cloned()
            .collect();
        self.set_checked(checked, cx);
        self.search.reset();
        if !proposed_expansion && self.expanded() != expanded {
            self.emit_expanded(cx);
        }
        self.repair_focus();
        if self.current != previous_focus
            && let Some(key) = self.current.clone()
        {
            self.current = previous_focus;
            self.highlight(key, None, cx);
        }
        cx.notify();
        Ok(())
    }

    fn needs_load(&self, key: &SharedString) -> bool {
        self.loader.is_some()
            && self.model.is_branch(key)
            && self.model.children(Some(key)).next().is_none()
            && !matches!(self.loads.get(key), Some(ChildrenLoad::Loaded))
    }

    fn cancel_load(&mut self, key: &SharedString, cx: &mut Context<Self>) -> bool {
        if self
            .step_into
            .as_ref()
            .is_some_and(|step| &step.branch == key)
        {
            self.step_into = None;
        }
        if self.is_loading(key) {
            self.loads.remove(key);
            cx.notify();
            return true;
        }
        false
    }

    fn start_load(&mut self, key: SharedString, cx: &mut Context<Self>) {
        let request = self.loader.as_ref().expect("loader configured")(key.clone());
        let branch = key.clone();
        let task = cx.spawn(async move |view, cx| {
            let result = request.await;
            let _ = view.update(cx, |this, cx| {
                let Some(ChildrenLoad::Loading(task)) = this.loads.remove(&branch) else {
                    return;
                };
                match result {
                    Ok(()) => {
                        this.loads.insert(branch.clone(), ChildrenLoad::Loaded);
                        this.set_open(&branch, true, cx);
                    }
                    Err(error) => {
                        this.loads
                            .insert(branch.clone(), ChildrenLoad::Failed(error));
                        if this
                            .step_into
                            .as_ref()
                            .is_some_and(|step| step.branch == branch)
                        {
                            this.step_into = None;
                        }
                    }
                }
                cx.notify();
                drop(task);
            });
        });
        self.loads.insert(key, ChildrenLoad::Loading(task));
        cx.notify();
    }

    fn focus_loaded_child(&mut self, cx: &mut Context<Self>) {
        let Some(step) = self.step_into.as_ref() else {
            return;
        };
        let branch = &step.branch;
        if self.is_disabled()
            || self.current.as_ref() != Some(branch)
            || !self.model.is_branch(branch)
        {
            self.step_into = None;
            return;
        }
        if !self.model.is_expanded(branch) || self.is_loading(branch) {
            return;
        }
        let child = self
            .model
            .children(Some(branch))
            .find(|node| self.focusable_row(&node.key))
            .map(|node| node.key.clone());
        if let Some(child) = child {
            let keystroke = step.keystroke.clone();
            self.highlight(child, Some(&keystroke), cx);
        }
    }

    /// Emits selection requests through `TreeEvent::Selected` until the owner
    /// applies a value through `set_selected`.
    #[must_use]
    pub fn with_controlled_selection(mut self) -> Self {
        self.controlled_selection = true;
        self
    }

    /// Emits expansion requests through `TreeEvent::Expanded` until the owner
    /// applies a value through `set_expanded`.
    #[must_use]
    pub fn with_controlled_expansion(mut self) -> Self {
        self.controlled_expansion = true;
        self
    }

    /// Sets the initial current row and opens its ancestors.
    #[must_use]
    pub fn with_current(mut self, key: SharedString) -> Self {
        if self.model.node(&key).is_some() && self.focusable_row(&key) {
            for ancestor in self.ancestors(&key) {
                if self.model.set_expanded(&ancestor, true) {
                    self.sync_open(&ancestor, true);
                }
            }
            self.initial.expanded.clone_from(&self.options.expanded);
            self.current = Some(key);
        }
        self
    }

    /// Returns the selected keys in selection order.
    #[must_use]
    pub fn selected(&self) -> &[SharedString] {
        &self.options.selected
    }

    /// Returns the checked keys in the configured strategy's representation.
    #[must_use]
    pub fn checked(&self) -> &[SharedString] {
        &self.options.checked
    }

    /// Returns the expanded branches, including branches under a closed ancestor.
    #[must_use]
    pub fn expanded(&self) -> &[SharedString] {
        &self.options.expanded
    }

    /// Returns the currently highlighted row.
    #[must_use]
    pub fn highlighted(&self) -> Option<&SharedString> {
        self.current.as_ref()
    }

    /// Returns the derived check state of a node.
    #[must_use]
    pub fn checked_state(&self, key: &SharedString) -> CheckState {
        self.options
            .check_strategy
            .and_then(|strategy| {
                self.model
                    .checked_states(self.checked(), strategy)
                    .get(key)
                    .copied()
            })
            .unwrap_or(CheckState::Unchecked)
    }

    /// Disables user and agent interaction and removes the tree from keyboard navigation.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.owner_disabled = disabled;
        self.sync_disabled(was_disabled, cx);
    }

    fn is_disabled(&self) -> bool {
        self.owner_disabled || self.field_disabled
    }

    fn sync_disabled(&mut self, was_disabled: bool, cx: &mut Context<Self>) {
        let disabled = self.is_disabled();
        if was_disabled == disabled {
            return;
        }
        self.focus = self.focus.clone().tab_stop(!disabled);
        self.search.reset();
        self.range = None;
        if disabled {
            self.pending_scroll = None;
            self.step_into = None;
            self.cancel_reorder(cx);
        }
        cx.notify();
    }

    /// Allows browsing while preventing selection, checks, activation, and reordering.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        self.range = None;
        if read_only {
            self.cancel_reorder(cx);
        }
        cx.notify();
    }

    fn editable(&self) -> bool {
        !self.is_disabled() && !self.read_only
    }

    /// Sets a branch's expansion and repairs focus when its descendants become hidden.
    pub fn set_open(&mut self, key: &SharedString, open: bool, cx: &mut Context<Self>) -> bool {
        if !open {
            self.deep.remove(key);
        }
        if (!open || self.is_loading(key))
            && self.cancel_load(key, cx)
            && (open || !self.model.is_expanded(key))
        {
            return false;
        }
        if open && !self.model.is_expanded(key) && self.needs_load(key) {
            self.start_load(key.clone(), cx);
            return false;
        }
        if self.controlled_expansion {
            if !self.model.is_branch(key) || self.model.is_expanded(key) == open {
                return false;
            }
            let mut next = self.options.expanded.clone();
            if open {
                next.push(key.clone());
            } else {
                next.retain(|branch| branch != key);
            }
            self.request_expansion(next, cx);
            return true;
        }
        if !self.model.set_expanded(key, open) {
            return false;
        }
        self.sync_open(key, open);
        self.expansion_changed(cx);
        true
    }

    /// Replaces the expansion state. In a controlled tree this accepts the owner value.
    pub fn set_expanded(&mut self, keys: Vec<SharedString>, cx: &mut Context<Self>) {
        let mut seen = HashSet::new();
        let next: Vec<_> = keys
            .into_iter()
            .filter(|key| self.model.is_branch(key) && seen.insert(key.clone()))
            .collect();
        self.deep.retain(|key| next.contains(key));
        self.loads
            .retain(|key, load| !matches!(load, ChildrenLoad::Loading(_)) || next.contains(key));
        if self
            .step_into
            .as_ref()
            .is_some_and(|step| !next.contains(&step.branch))
        {
            self.step_into = None;
        }
        cx.notify();
        self.commit_expanded(next, cx);
    }

    fn request_expansion(&mut self, next: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.controlled_expansion {
            if self.options.expanded != next {
                cx.emit(TreeEvent::Expanded(next));
            }
        } else {
            self.commit_expanded(next, cx);
        }
    }

    fn commit_expanded(&mut self, next: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.options.expanded == next {
            return;
        }
        for key in &self.options.expanded {
            self.model.set_expanded(key, false);
        }
        for key in &next {
            self.model.set_expanded(key, true);
        }
        self.options.expanded = next;
        self.expansion_changed(cx);
    }

    /// Opens all known branches in tree order.
    pub fn expand_all(&mut self, cx: &mut Context<Self>) {
        self.deep_all = true;
        let keys = self
            .all_rows()
            .into_iter()
            .filter(|row| {
                self.model.is_branch(&row.key)
                    && (self.model.is_expanded(&row.key) || !self.needs_load(&row.key))
            })
            .map(|row| row.key)
            .collect();
        self.request_expansion(keys, cx);
    }

    /// Closes every branch.
    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.deep_all = false;
        self.deep.clear();
        if self.controlled_expansion {
            self.request_expansion(Vec::new(), cx);
        } else {
            self.set_expanded(Vec::new(), cx);
        }
    }

    /// Sets selection by key. In a controlled tree this accepts the owner value.
    pub fn set_selected(&mut self, keys: Vec<SharedString>, cx: &mut Context<Self>) {
        let mut seen = HashSet::new();
        let limit = match self.options.selection {
            None => 0,
            Some(SelectionMode::Single) => 1,
            Some(SelectionMode::Multiple) => usize::MAX,
        };
        let next = keys
            .into_iter()
            .filter(|key| self.model.node(key).is_some() && seen.insert(key.clone()))
            .take(limit)
            .collect();
        let same_keys = |keys: &[SharedString]| {
            keys.len() == seen.len() && keys.iter().all(|k| seen.contains(k))
        };
        let accepted = self
            .proposed_selection
            .take()
            .is_some_and(|keys| same_keys(&keys));
        if !accepted && !same_keys(&self.options.selected) {
            self.range = None;
        }
        self.commit_selection(next, cx);
    }

    /// Sets the checked value.
    pub fn set_checked(&mut self, keys: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.options.checked != keys {
            self.options.checked = keys;
            cx.emit(TreeEvent::Checked(self.options.checked.clone()));
            cx.notify();
        }
    }

    /// Opens a node's ancestors and scrolls to the node.
    pub fn reveal(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.node(key).is_none() {
            return;
        }
        let mut expanded = self.options.expanded.clone();
        expanded.extend(
            self.ancestors(key)
                .into_iter()
                .filter(|key| !self.model.is_expanded(key)),
        );
        if self.controlled_expansion && expanded != self.options.expanded {
            self.pending_reveal = Some(key.clone());
            self.request_expansion(expanded, cx);
            return;
        }
        self.pending_reveal = None;
        self.request_expansion(expanded, cx);
        if !self.is_disabled() && self.focusable_row(key) {
            self.focus.focus(window, cx);
            self.highlight(key.clone(), None, cx);
        }
    }

    fn ancestors(&self, key: &SharedString) -> Vec<SharedString> {
        let mut ancestors = Vec::new();
        let mut parent = self.model.parent(key);
        while let Some(node) = parent {
            ancestors.push(node.key.clone());
            parent = self.model.parent(&node.key);
        }
        ancestors.reverse();
        ancestors
    }

    /// Enables keyboard and pointer reordering with an optional zero-based maximum depth.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the tree's rows are always a valid
    /// depth-first sequence.
    #[must_use]
    pub fn with_reorder(mut self, max_depth: Option<usize>) -> Self {
        self.reorder = Some(create_tree_reorder(self.all_rows(), max_depth).expect("valid model"));
        self
    }

    /// Installs a validator that can reject a proposed reorder before it commits.
    #[must_use]
    pub fn with_reorder_validator(
        mut self,
        validator: impl Fn(&[TreeReorderRow<SharedString>], &TreeReordered<SharedString>) -> bool
        + 'static,
    ) -> Self {
        self.validator = Some(Box::new(validator));
        self
    }

    /// Moves an enabled subtree before a row, or to the end when no target is supplied.
    pub fn move_before(
        &mut self,
        key: &SharedString,
        before: Option<&SharedString>,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editable() || self.disabled(key) {
            return false;
        }
        let Some(reorder) = &mut self.reorder else {
            return false;
        };
        let validator = self.validator.as_ref();
        let change = reorder.move_before(key, before, depth, |rows, change| {
            validator.is_none_or(|validate| validate(rows, change))
        });
        if let Some(change) = change {
            self.apply_reorder(change, cx);
            true
        } else {
            false
        }
    }

    fn all_rows(&self) -> Vec<TreeReorderRow<SharedString>> {
        let mut pending: Vec<_> = self.model.children(None).collect();
        pending.reverse();
        let mut rows = Vec::new();
        while let Some(node) = pending.pop() {
            rows.push(TreeReorderRow {
                key: node.key.clone(),
                depth: self.model.level(&node.key).unwrap_or(1) - 1,
            });
            let start = pending.len();
            pending.extend(self.model.children(Some(&node.key)));
            pending[start..].reverse();
        }
        rows
    }

    fn shown_rows(&self) -> Vec<TreeReorderRow<SharedString>> {
        let Some(reorder) = self
            .reorder
            .as_ref()
            .filter(|reorder| reorder.grabbed().is_some())
        else {
            return self
                .model
                .visible()
                .into_iter()
                .map(|node| TreeReorderRow {
                    key: node.key.clone(),
                    depth: self.model.level(&node.key).unwrap_or(1) - 1,
                })
                .collect();
        };
        let originally_visible: HashSet<_> = self
            .model
            .visible()
            .into_iter()
            .map(|node| &node.key)
            .collect();
        let mut closed = None;
        let mut shown = Vec::new();
        for row in reorder.rows() {
            if closed.is_some_and(|depth| row.depth > depth)
                && !(reorder.moving(&row.key) && originally_visible.contains(&row.key))
            {
                continue;
            }
            if closed.is_none_or(|depth| row.depth <= depth) {
                closed = (!self.model.is_expanded(&row.key)).then_some(row.depth);
            }
            shown.push(row.clone());
        }
        shown
    }

    fn apply_reorder(&mut self, change: TreeReordered<SharedString>, cx: &mut Context<Self>) {
        let rows = self.reorder.as_ref().expect("enabled reorder").rows();
        let mut parents: Vec<SharedString> = Vec::new();
        let nodes: Vec<_> = rows
            .iter()
            .map(|row| {
                parents.truncate(row.depth);
                let mut node = self
                    .model
                    .node(&row.key)
                    .expect("reorder preserves keys")
                    .clone();
                node.parent = parents.last().cloned();
                parents.push(row.key.clone());
                node
            })
            .collect();
        self.model = TreeModel::new(nodes).expect("reorder preserves valid topology");
        let previous = self.options.expanded.clone();
        self.options
            .expanded
            .retain(|key| self.model.is_branch(key));
        for key in &self.options.expanded {
            self.model.set_expanded(key, true);
        }
        if self.controlled_expansion {
            let mut expanded = self.options.expanded.clone();
            expanded.extend(
                self.ancestors(&change.key)
                    .into_iter()
                    .filter(|key| !self.model.is_expanded(key)),
            );
            if expanded != self.options.expanded {
                self.repair_focus();
                self.pending_reveal = Some(change.key.clone());
                self.request_expansion(expanded, cx);
            } else {
                self.highlight(change.key.clone(), None, cx);
            }
            self.range = None;
            cx.emit(TreeEvent::Reordered(change));
            cx.notify();
            return;
        }
        let mut parent = change.parent.clone();
        while let Some(branch) = parent {
            parent = self.model.parent(&branch).map(|node| node.key.clone());
            if self.model.set_expanded(&branch, true) {
                self.sync_open(&branch, true);
            }
        }
        if previous != self.options.expanded {
            self.emit_expanded(cx);
        }
        self.range = None;
        self.highlight(change.key.clone(), None, cx);
        cx.emit(TreeEvent::Reordered(change));
        cx.notify();
    }

    fn disabled(&self, key: &SharedString) -> bool {
        self.model.node(key).is_none_or(|node| node.disabled)
    }

    fn focusable_row(&self, key: &SharedString) -> bool {
        self.options.focusable_when_disabled || !self.disabled(key)
    }

    fn repair_focus(&mut self) {
        let visible = self.model.visible();
        let mut target = self.current.as_ref();
        while let Some(key) = target {
            if self.focusable_row(key) && visible.iter().any(|node| &node.key == key) {
                self.current = Some(key.clone());
                return;
            }
            target = self.model.parent(key).map(|node| &node.key);
        }
        self.current = self
            .options
            .selected
            .iter()
            .find(|key| self.focusable_row(key) && visible.iter().any(|node| &node.key == *key))
            .cloned()
            .or_else(|| {
                visible
                    .iter()
                    .find(|node| self.focusable_row(&node.key))
                    .map(|node| node.key.clone())
            });
    }

    fn sync_open(&mut self, key: &SharedString, open: bool) {
        if open {
            self.options.expanded.push(key.clone());
        } else {
            self.options.expanded.retain(|other| other != key);
        }
    }

    fn emit_expanded(&self, cx: &mut Context<Self>) {
        cx.emit(TreeEvent::Expanded(self.options.expanded.clone()));
        cx.notify();
    }

    fn expansion_changed(&mut self, cx: &mut Context<Self>) {
        let previous = self.current.clone();
        self.repair_focus();
        if !self.controlled_expansion {
            self.emit_expanded(cx);
        } else {
            cx.notify();
        }
        if self.current != previous
            && let Some(key) = self.current.clone()
        {
            self.current = previous;
            self.highlight(key, None, cx);
        }
    }

    fn set_open_deep(&mut self, key: &SharedString, open: bool, cx: &mut Context<Self>) {
        let rows = self.all_rows();
        let Some(start) = rows.iter().position(|row| &row.key == key) else {
            return;
        };
        if open && !self.controlled_expansion {
            self.deep.insert(key.clone());
        }
        let depth = rows[start].depth;
        if open && !self.model.is_expanded(key) && self.needs_load(key) {
            self.set_open(key, true, cx);
            return;
        }
        let mut next = self.options.expanded.clone();
        for row in std::iter::once(&rows[start])
            .chain(rows[start + 1..].iter().take_while(|row| row.depth > depth))
        {
            if open {
                if self.model.is_branch(&row.key)
                    && !self.needs_load(&row.key)
                    && !next.contains(&row.key)
                {
                    next.push(row.key.clone());
                }
            } else {
                self.deep.remove(&row.key);
                self.cancel_load(&row.key, cx);
                next.retain(|key| key != &row.key);
            }
        }
        self.request_expansion(next, cx);
    }

    fn highlight(
        &mut self,
        key: SharedString,
        keystroke: Option<&Keystroke>,
        cx: &mut Context<Self>,
    ) {
        let moved = self.current.as_ref() != Some(&key);
        if moved {
            self.step_into = None;
            if self
                .pending_reveal
                .as_ref()
                .is_some_and(|target| target != &key)
            {
                self.pending_reveal = None;
            }
            if self
                .reorder
                .as_ref()
                .and_then(TreeReorder::grabbed)
                .is_some_and(|grabbed| grabbed != &key)
            {
                self.cancel_reorder(cx);
            }
            self.current = Some(key.clone());
            cx.emit(TreeEvent::Highlighted(key.clone()));
        }
        self.pending_scroll = Some(key.clone());
        cx.notify();
        if moved
            && let Some(keystroke) = keystroke
            && let Some(index) = self.shown_rows().iter().position(|row| row.key == key)
        {
            cx.emit(TreeKeyboardHighlight {
                key: key.clone(),
                index,
                keystroke: keystroke.clone(),
            });
        }
        if let Some(keystroke) = keystroke
            && moved
            && self.editable()
            && self.options.automatic_activation
            && !(keystroke.modifiers.shift
                && matches!(keystroke.key.as_str(), "up" | "down" | "home" | "end"))
            && self.options.selection == Some(SelectionMode::Single)
            && !self.disabled(&key)
            && self.selected() != std::slice::from_ref(&key)
        {
            self.change_selection(vec![key.clone()], cx);
            cx.emit(TreeKeyboardSelection {
                key,
                keystroke: keystroke.clone(),
            });
        }
    }

    fn change_selection(&mut self, next: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.controlled_selection {
            if self.options.selected != next {
                self.proposed_selection = Some(next.clone());
                cx.emit(TreeEvent::Selected(next));
            }
        } else {
            self.commit_selection(next, cx);
        }
    }

    fn commit_selection(&mut self, next: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.options.selected != next {
            if next.is_empty() {
                self.range = None;
            }
            self.options.selected = next;
            if !self.controlled_selection {
                cx.emit(TreeEvent::Selected(self.selected().to_vec()));
            }
            cx.notify();
        }
    }

    fn select(
        &mut self,
        key: &SharedString,
        from: &SharedString,
        extend: bool,
        toggle: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() {
            return;
        }
        let Some(mode) = self.options.selection else {
            return;
        };
        if extend && mode == SelectionMode::Multiple {
            let keys: Vec<_> = self
                .model
                .visible()
                .iter()
                .map(|node| node.key.clone())
                .collect();
            let (anchor, mut next) = self
                .range
                .clone()
                .filter(|(anchor, _)| keys.contains(anchor))
                .unwrap_or_else(|| (from.clone(), self.selected().to_vec()));
            let Some(to) = keys.iter().position(|other| other == key) else {
                return;
            };
            let start = keys
                .iter()
                .position(|other| other == &anchor)
                .or_else(|| keys.iter().position(|other| other == from))
                .unwrap_or(to);
            self.range = Some((keys[start].clone(), next.clone()));
            for key in &keys[start.min(to)..=start.max(to)] {
                if !self.disabled(key) && !next.contains(key) {
                    next.push(key.clone());
                }
            }
            self.change_selection(next, cx);
        } else if !self.disabled(key) {
            let mut next = self.selected().to_vec();
            if toggle && next.contains(key) {
                next.retain(|other| other != key);
            } else if mode == SelectionMode::Single {
                next = vec![key.clone()];
            } else if !next.contains(key) {
                next.push(key.clone());
            }
            self.range = Some((key.clone(), next.clone()));
            self.change_selection(next, cx);
        }
    }

    fn press(
        &mut self,
        key: &SharedString,
        modifiers: Modifiers,
        source: TreeActionSource,
        cx: &mut Context<Self>,
    ) {
        if self.is_disabled() {
            return;
        }
        let from = self.current.clone().unwrap_or_else(|| key.clone());
        if self.focusable_row(key) {
            self.highlight(key.clone(), None, cx);
        }
        if self.disabled(key) {
            return;
        }
        self.search.reset();
        self.select(
            key,
            &from,
            modifiers.shift,
            self.options.selection == Some(SelectionMode::Multiple)
                || modifiers.control
                || modifiers.platform,
            cx,
        );
        if self.options.expand_on_press {
            self.set_open(key, !self.model.is_expanded(key), cx);
        }
        if self.editable() {
            cx.emit(TreeEvent::Action(key.clone()));
            cx.emit(TreeAction {
                key: key.clone(),
                source,
            });
        }
    }

    fn toggle_checked(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        if self.editable()
            && let Some(strategy) = self.options.check_strategy
        {
            self.set_checked(self.model.toggle_checked(self.checked(), key, strategy), cx);
        }
    }

    fn announce_reorder(&mut self, phase: &str) {
        let Some(reorder) = self.reorder.as_ref() else {
            return;
        };
        let Some(key) = reorder.grabbed().or(self.current.as_ref()) else {
            return;
        };
        let Some(node) = self.model.node(key) else {
            return;
        };
        let Some((order, size, depth)) = reorder.position(key) else {
            return;
        };
        let version = self
            .announcement
            .as_ref()
            .map_or(1, |(v, _)| v.wrapping_add(1));
        self.announcement = Some((
            version,
            format!(
                "{phase} {}, position {} of {size}, level {}.",
                node.data,
                order + 1,
                depth + 1
            ),
        ));
    }

    fn finish_reorder(&mut self, cx: &mut Context<Self>) {
        self.drag_origin = None;
        let validator = self.validator.as_ref();
        if let Some(change) = self.reorder.as_mut().and_then(|reorder| {
            reorder
                .drop_move(|rows, change| validator.is_none_or(|validate| validate(rows, change)))
        }) {
            self.apply_reorder(change, cx);
            self.announce_reorder("Dropped");
        } else {
            self.announce_reorder("Cancelled move of");
        }
        cx.notify();
    }

    fn cancel_reorder(&mut self, cx: &mut Context<Self>) {
        self.drag_origin = None;
        self.pointer_start = None;
        if self.reorder.as_mut().is_some_and(TreeReorder::cancel) {
            self.announce_reorder("Cancelled move of");
            cx.notify();
        }
    }

    fn reorder_key(
        &mut self,
        key: &str,
        current: &SharedString,
        modified: bool,
        held: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editable() {
            return false;
        }
        let shown = self.shown_rows().into_iter().map(|row| row.key).collect();
        let disabled = self.disabled(current);
        let Some(reorder) = &mut self.reorder else {
            return false;
        };
        if reorder.grabbed().is_none() {
            if modified || held || disabled || !matches!(key, "space" | "enter") {
                return false;
            }
            if reorder.grab(current, false) {
                self.announce_reorder("Picked up");
                cx.notify();
                return true;
            }
            return false;
        }
        match key {
            "tab" | "escape" => self.cancel_reorder(cx),
            "space" | "enter" if !held && self.drag_origin.is_none() => self.finish_reorder(cx),
            _ if !modified
                && self.drag_origin.is_none()
                && reorder.keyboard_step(key, &shown, self.options.rtl) =>
            {
                self.announce_reorder("Moved");
                self.pending_scroll = Some(current.clone());
                cx.notify();
            }
            _ => {}
        }
        key != "tab"
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_disabled() {
            return;
        }
        let Some(current) = self.current.clone() else {
            return;
        };
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        let modified = modifiers.control || modifiers.platform;
        let key = stroke.key.as_str();
        if !self.reorder_key(key, &current, modified || modifiers.alt, event.is_held, cx) {
            let printable = crate::printable_key(stroke);
            match key {
                "up" | "down" | "home" | "end" if !modifiers.alt => {
                    self.search.reset();
                    let keys: Vec<_> = self
                        .model
                        .visible()
                        .iter()
                        .filter(|node| self.focusable_row(&node.key))
                        .map(|node| node.key.clone())
                        .collect();
                    let index = keys.iter().position(|key| key == &current).unwrap_or(0);
                    let to = match key {
                        "up" => index.saturating_sub(1),
                        "down" => index + 1,
                        "home" => 0,
                        _ => keys.len().saturating_sub(1),
                    };
                    if let Some(target) = keys.get(to) {
                        if modifiers.shift && (!matches!(key, "home" | "end") || modified) {
                            self.select(target, &current, true, false, cx);
                        }
                        self.highlight(target.clone(), Some(stroke), cx);
                    }
                }
                "left" | "right" if !modified => {
                    self.search.reset();
                    let inward = (key == "right") != self.options.rtl;
                    if modifiers.alt && !self.disabled(&current) && self.model.is_branch(&current) {
                        self.set_open_deep(&current, inward, cx);
                    } else if inward && !self.disabled(&current) && self.is_loading(&current) {
                        self.step_into = Some(DeferredChildFocus {
                            branch: current,
                            keystroke: stroke.clone(),
                        });
                    } else if !self.disabled(&current)
                        && self.model.is_branch(&current)
                        && self.model.is_expanded(&current) != inward
                    {
                        self.set_open(&current, inward, cx);
                    } else {
                        let direction = if inward {
                            TreeDirection::Right
                        } else {
                            TreeDirection::Left
                        };
                        match self.model.navigate(
                            &current,
                            direction,
                            self.options.focusable_when_disabled,
                        ) {
                            TreeNavigation::Expanded | TreeNavigation::Collapsed => {
                                unreachable!("expansion handled above")
                            }
                            TreeNavigation::Focus(target) => {
                                self.highlight(target, Some(stroke), cx)
                            }
                            TreeNavigation::Unchanged
                                if inward
                                    && self.model.is_expanded(&current)
                                    && self.model.children(Some(&current)).next().is_none() =>
                            {
                                self.step_into = Some(DeferredChildFocus {
                                    branch: current,
                                    keystroke: stroke.clone(),
                                });
                            }
                            TreeNavigation::Unchanged => {}
                        }
                    }
                }
                _ if printable == Some('*') && !modified && !modifiers.alt => {
                    let parent = self.model.parent(&current).map(|node| &node.key);
                    let keys: Vec<_> = self
                        .model
                        .children(parent)
                        .filter(|node| !node.disabled)
                        .map(|node| node.key.clone())
                        .collect();
                    let mut next = self.options.expanded.clone();
                    for key in keys {
                        if self.model.is_branch(&key)
                            && !self.needs_load(&key)
                            && !next.contains(&key)
                        {
                            next.push(key);
                        }
                    }
                    self.request_expansion(next, cx);
                }
                "a" if modified
                    && !modifiers.shift
                    && !modifiers.alt
                    && self.editable()
                    && self.options.selection == Some(SelectionMode::Multiple) =>
                {
                    if !event.is_held {
                        let enabled: HashSet<_> = self
                            .model
                            .visible()
                            .into_iter()
                            .filter(|node| !node.disabled)
                            .map(|node| &node.key)
                            .collect();
                        let mut next = self.selected().to_vec();
                        if enabled.iter().all(|key| next.contains(key)) {
                            next.retain(|key| !enabled.contains(key));
                        } else {
                            next.extend(
                                self.model
                                    .visible()
                                    .into_iter()
                                    .filter(|node| {
                                        !node.disabled && !self.selected().contains(&node.key)
                                    })
                                    .map(|node| node.key.clone()),
                            );
                        }
                        self.change_selection(next, cx);
                    }
                }
                "enter" if !modified && !modifiers.alt => {
                    if !event.is_held {
                        self.press(&current, modifiers, TreeActionSource::Keyboard, cx);
                    }
                }
                "space" if !self.search.active(self.epoch.elapsed()) || modified => {
                    if !event.is_held {
                        if self.options.check_strategy.is_some() {
                            self.toggle_checked(&current, cx);
                        } else {
                            self.select(&current, &current, modifiers.shift, true, cx);
                        }
                    }
                }
                _ if !modified && !modifiers.alt => {
                    let Some(ch) = printable else { return };
                    let nodes: Vec<_> = self
                        .model
                        .visible()
                        .into_iter()
                        .filter(|node| self.focusable_row(&node.key))
                        .collect();
                    let from = nodes.iter().position(|node| node.key == current);
                    let items: Vec<_> = nodes
                        .iter()
                        .map(|node| Item::new(node.data.to_string()))
                        .collect();
                    if let Some(index) = self.search.search(&items, from, ch, self.epoch.elapsed())
                    {
                        self.highlight(nodes[index].key.clone(), Some(stroke), cx);
                    } else {
                        return;
                    }
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    fn drag_move(
        &mut self,
        event: &DragMoveEvent<RowDrag>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let payload = event.drag(cx);
        if !self.editable()
            || payload.owner != cx.entity_id()
            || !event.bounds.contains(&event.event.position)
        {
            return;
        }
        let Some((x, depth)) = self.drag_origin else {
            return;
        };
        let relative = event.event.position.x - x;
        let direction = if self.options.rtl { -1.0 } else { 1.0 };
        let shift = (f32::from(relative) * direction / 24.0).round() as isize;
        let desired = depth.saturating_add_signed(shift);
        let shown = self.shown_rows();
        let rendered_keys = self.rendered_keys.as_ref();
        let Some(reorder) = &mut self.reorder else {
            return;
        };
        let before = shown
            .iter()
            .filter(|row| rendered_keys.is_none_or(|keys| keys.contains(&row.key)))
            .enumerate()
            .find(|(index, row)| {
                !reorder.moving(&row.key)
                    && self.scroll.bounds_for_item(*index).is_some_and(|bounds| {
                        event.event.position.y < bounds.center().y + self.scroll.offset().y
                    })
            })
            .map(|(_, row)| &row.key);
        let visible = shown.iter().map(|row| row.key.clone()).collect();
        if reorder.place_visible(before, desired, &visible) {
            self.announce_reorder("Moved");
            cx.notify();
        }
    }
}

impl FormControl for Tree {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.field_disabled = disabled;
        self.sync_disabled(was_disabled, cx);
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_disabled() {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.is_disabled() {
            return Vec::new();
        }
        self.selected()
            .iter()
            .filter(|key| !self.disabled(key))
            .cloned()
            .map(FormValue::Text)
            .collect()
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.cancel_reorder(cx);
        self.search.reset();
        self.set_selected(self.initial.selected.clone(), cx);
        self.set_checked(self.initial.checked.clone(), cx);
        self.set_expanded(self.initial.expanded.clone(), cx);
    }
}

impl Tree {
    fn agent_key(&self, value: &Value) -> Result<SharedString, String> {
        let text = value.as_str().ok_or("Expected a tree node key or label")?;
        let key = SharedString::from(text.to_owned());
        if self.model.node(&key).is_some() {
            return if self.disabled(&key) {
                Err("Tree node is unavailable".into())
            } else {
                Ok(key)
            };
        }
        let label = crate::fold(text);
        let mut matches = self.all_rows().into_iter().filter(|row| {
            self.model
                .node(&row.key)
                .is_some_and(|node| !node.disabled && crate::fold(&node.data) == label)
        });
        let row = matches
            .next()
            .filter(|_| matches.next().is_none())
            .ok_or("Expected an enabled tree node with a unique key or label")?;
        Ok(row.key)
    }

    fn agent_keys(&self, value: &Value) -> Result<Vec<SharedString>, String> {
        if value.is_null() {
            return Ok(Vec::new());
        }
        value
            .as_array()
            .map_or(std::slice::from_ref(value), Vec::as_slice)
            .iter()
            .map(|value| self.agent_key(value))
            .collect()
    }
}

impl Control for Tree {
    fn name(&self) -> (&str, &str) {
        ("tree", &self.label)
    }

    fn inspect(&self) -> State {
        let multiple = self.options.selection == Some(SelectionMode::Multiple);
        let value = if multiple {
            json!(
                self.selected()
                    .iter()
                    .map(SharedString::as_ref)
                    .collect::<Vec<_>>()
            )
        } else {
            json!(self.selected().first().map(SharedString::as_ref))
        };
        let mut state = State::writable(value);
        state.actions.clear();
        let choices: Vec<_> = self
            .all_rows()
            .iter()
            .filter_map(|row| self.model.node(&row.key))
            .map(|node| (Value::from(node.key.as_ref()), node.data.to_string()))
            .collect();
        state.items = choices.iter().map(|(_, name)| name.clone()).collect();
        state.choice_labels = Some(choices);
        state.properties.insert("multiple".into(), multiple.into());
        state
            .properties
            .insert("disabled".into(), self.is_disabled().into());
        state
            .properties
            .insert("readOnly".into(), self.read_only.into());
        state.properties.insert(
            "expanded".into(),
            self.expanded()
                .iter()
                .map(|key| Value::from(key.as_ref()))
                .collect::<Vec<_>>()
                .into(),
        );
        if self.options.check_strategy.is_some() {
            state.properties.insert(
                "checked".into(),
                self.checked()
                    .iter()
                    .map(|key| Value::from(key.as_ref()))
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        if !self.is_disabled() {
            state.actions.extend(["expand", "collapse"]);
        }
        if self.editable() {
            if self.options.selection.is_some() {
                state.actions.push("setValue");
            }
            if self.options.check_strategy.is_some() {
                state.actions.push("setChecked");
            }
            state.actions.push("press");
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.is_disabled() || (self.read_only && !matches!(action, "expand" | "collapse")) {
            return Err("Tree is unavailable for this action".into());
        }
        match (action, args) {
            ("setValue", [value]) if self.options.selection.is_some() => {
                let mut keys = self.agent_keys(value)?;
                if self.options.selection == Some(SelectionMode::Single) && keys.len() > 1 {
                    return Err("Only one tree node can be selected".into());
                }
                let mut seen = HashSet::new();
                keys.retain(|key| seen.insert(key.clone()));
                self.range = None;
                self.change_selection(keys, cx);
            }
            ("setChecked", [value]) if self.options.check_strategy.is_some() => {
                let mut seen = HashSet::new();
                let mut keys = self.agent_keys(value)?;
                keys.retain(|key| seen.insert(key.clone()));
                self.set_checked(keys, cx);
            }
            ("expand" | "collapse", [value]) => {
                let key = self.agent_key(value)?;
                if !self.model.is_branch(&key) {
                    return Err("Expected a tree branch".into());
                }
                self.set_open(&key, action == "expand", cx);
            }
            ("press", [value]) => {
                let key = self.agent_key(value)?;
                if !self.model.visible().iter().any(|node| node.key == key) {
                    return Err("Tree node is hidden".into());
                }
                self.press(&key, Modifiers::default(), TreeActionSource::Agent, cx);
            }
            _ => return Err("Invalid tree action".into()),
        }
        Ok(())
    }
}

impl Render for Tree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.focus_out.is_none() {
            self.focus_out = Some(cx.on_focus_out(&self.focus, window, |this, _, _, cx| {
                this.step_into = None;
                this.pending_reveal = None;
                this.pending_scroll = None;
                this.cancel_reorder(cx)
            }));
        }
        if let Some(key) = self.pending_reveal.clone() {
            if self.is_disabled() || self.model.node(&key).is_none() {
                self.pending_reveal = None;
            } else if self.model.visible().iter().any(|node| node.key == key) {
                let tree = cx.entity();
                window.defer(cx, move |window, cx| {
                    tree.update(cx, |this, cx| {
                        if this.pending_reveal.as_ref() == Some(&key)
                            && this.model.visible().iter().any(|node| node.key == key)
                        {
                            this.reveal(&key, window, cx);
                        }
                    });
                });
            }
        }
        if self.drag_origin.is_some() && !cx.has_active_drag() {
            self.cancel_reorder(cx);
        }
        let focused = self.focus.is_focused(window);
        if focused {
            self.focus_loaded_child(cx);
        } else {
            self.step_into = None;
        }
        let rows = self.shown_rows();
        let is_rendered =
            |key: &SharedString| self.is_mounted(key) && rows.iter().any(|row| &row.key == key);
        if !focused || self.is_disabled() {
            self.active_row = None;
        } else if let Some(key) = self.current.as_ref().filter(|key| is_rendered(key)) {
            self.active_row = Some(key.clone());
        } else if self
            .active_row
            .as_ref()
            .is_some_and(|key| !is_rendered(key))
        {
            self.active_row = None;
        }
        if let Some(key) = self.pending_scroll.as_ref() {
            if self.current.as_ref() != Some(key) || !rows.iter().any(|row| &row.key == key) {
                self.pending_scroll = None;
            } else if let Some(index) = rows
                .iter()
                .filter(|row| self.is_mounted(&row.key))
                .position(|row| &row.key == key)
            {
                self.scroll.scroll_to_item(index);
                self.pending_scroll = None;
            }
        }
        let checked = self
            .options
            .check_strategy
            .map(|strategy| self.model.checked_states(self.checked(), strategy));
        let weak = cx.entity().downgrade();
        let announcement = self.announcement.clone();
        div()
            .id("tree")
            .a11y_synthetic_children(move |builder| {
                if let Some((version, message)) = announcement {
                    let mut node = gpui::accesskit::Node::new(Role::Status);
                    node.set_live(gpui::accesskit::Live::Polite);
                    node.set_live_atomic();
                    node.set_label(message);
                    builder.push_child(builder.synthetic_node_id(("tree-reorder", version)), node);
                }
            })
            .when(!self.is_disabled(), |tree| tree.track_focus(&self.focus))
            .role(Role::Tree)
            .aria_label(self.label.clone())
            .when(self.is_disabled(), |tree| {
                tree.aria_description("Unavailable")
            })
            .when(!self.is_disabled() && self.read_only, |tree| {
                tree.aria_description("Read only")
            })
            .w_full()
            .max_h(px(300.).min(window.viewport_size().height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .text_sm()
            .on_key_down(cx.listener(Self::key_down))
            .when(self.editable() && self.reorder.is_some(), |tree| {
                tree.on_drag_move(cx.listener(Self::drag_move))
                    .on_drop(cx.listener(|this, drag: &RowDrag, _, cx| {
                        if drag.owner == cx.entity_id() {
                            this.finish_reorder(cx);
                        }
                    }))
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .filter(|(_, row)| self.is_mounted(&row.key))
                    .map(|(index, row)| {
                        let key = row.key;
                        let node = self.model.node(&key).expect("visible node");
                        let label = node.data.clone();
                        let disabled = self.is_disabled() || node.disabled;
                        let expanded = self.model.is_expanded(&key);
                        let branch = self.model.is_branch(&key);
                        let loading = self.is_loading(&key);
                        let error = self.load_error(&key).cloned();
                        let selected = self.selected().contains(&key);
                        let active = self.active_row.as_ref() == Some(&key);
                        let moving = self
                            .reorder
                            .as_ref()
                            .is_some_and(|reorder| reorder.moving(&key));
                        let check = checked
                            .as_ref()
                            .and_then(|states| states.get(&key))
                            .copied();
                        let indicator = match (branch, expanded, self.options.rtl) {
                            (false, _, _) => " ",
                            (true, true, _) => "▾",
                            (true, false, false) => "▸",
                            (true, false, true) => "◂",
                        };
                        let act_key = key.clone();
                        let focus_key = key.clone();
                        let a11y_entity = weak.clone();
                        let a11y_key = key.clone();
                        let entity = weak.clone();
                        let (order, size) = self
                            .reorder
                            .as_ref()
                            .filter(|r| r.grabbed().is_some())
                            .and_then(|r| r.position(&key))
                            .map(|(order, size, _)| (order + 1, size))
                            .or_else(|| self.model.position(&key))
                            .expect("known row has a sibling position");
                        div()
                            .id(SharedString::from(format!("tree-row-{key}")))
                            .debug_selector(move || format!("tree-row-{index}"))
                            .role(Role::TreeItem)
                            .aria_label(label.clone())
                            .aria_level(row.depth + 1)
                            .aria_position_in_set(order)
                            .aria_size_of_set(size)
                            .when(self.options.selection.is_some(), |row| {
                                row.aria_selected(selected)
                            })
                            .when(branch, |row| row.aria_expanded(expanded))
                            .when(loading, |row| row.aria_description("Loading children"))
                            .when_some(error.clone(), |row, error| {
                                row.aria_description(format!(
                                    "Could not load children: {error}. Expand to retry."
                                ))
                            })
                            .when(branch && !disabled, |row| {
                                let action = if expanded {
                                    AccessibleAction::Collapse
                                } else {
                                    AccessibleAction::Expand
                                };
                                let entity = weak.clone();
                                let key = key.clone();
                                row.on_a11y_action(action, move |_, _, app| {
                                    entity
                                        .update(app, |this, cx| this.set_open(&key, !expanded, cx))
                                        .ok();
                                })
                            })
                            .when_some(check, |row, state| {
                                row.aria_toggled(accessible_check(state))
                            })
                            .when(active, |row| {
                                row.aria_active_descendant()
                                    .border_color(rgb(palette.accent))
                            })
                            .flex()
                            .when(self.options.rtl, |row| row.flex_row_reverse())
                            .items_center()
                            .h(px(28.))
                            .flex_shrink_0()
                            .border_1()
                            .when(!active, |row| row.border_color(gpui::transparent_black()))
                            .when(self.options.rtl, |element| {
                                element.pr(px(8. + row.depth as f32 * 24.))
                            })
                            .when(!self.options.rtl, |element| {
                                element.pl(px(8. + row.depth as f32 * 24.))
                            })
                            .when(selected, |row| row.bg(rgb(palette.highlight)))
                            .when(moving, |row| row.bg(rgb(palette.selection)))
                            .when(disabled, |row| {
                                row.opacity(0.45).aria_description("Unavailable")
                            })
                            .when(!self.is_disabled() && self.focusable_row(&key), |row| {
                                row.on_click(cx.listener(
                                    move |this, event: &ClickEvent, window, cx| {
                                        this.focus.focus(window, cx);
                                        this.press(
                                            &act_key,
                                            event.modifiers(),
                                            TreeActionSource::Pointer,
                                            cx,
                                        );
                                    },
                                ))
                                .on_a11y_action(
                                    AccessibleAction::Focus,
                                    move |_, window, cx| {
                                        entity
                                            .update(cx, |this, cx| {
                                                this.focus.focus(window, cx);
                                                this.highlight(focus_key.clone(), None, cx);
                                            })
                                            .ok();
                                    },
                                )
                            })
                            .when(!disabled, |row| {
                                row.on_a11y_action(
                                    AccessibleAction::Click,
                                    move |_, window, app| {
                                        a11y_entity
                                            .update(app, |this, cx| {
                                                this.focus.focus(window, cx);
                                                this.press(
                                                    &a11y_key,
                                                    Modifiers::default(),
                                                    TreeActionSource::Accessibility,
                                                    cx,
                                                );
                                            })
                                            .ok();
                                    },
                                )
                            })
                            .when(
                                !disabled && self.editable() && self.reorder.is_some(),
                                |element| {
                                    let entity = weak.clone();
                                    let drag_key = key.clone();
                                    element
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                |this, event: &gpui::MouseDownEvent, _, _| {
                                                    this.pointer_start = Some(event.position.x);
                                                },
                                            ),
                                        )
                                        .on_drag(
                                            RowDrag {
                                                owner: cx.entity_id(),
                                                label: label.clone(),
                                            },
                                            move |drag, _, window, app| {
                                                entity
                                                    .update(app, |this, cx| {
                                                        let depth = this
                                                            .model
                                                            .level(&drag_key)
                                                            .unwrap_or(1)
                                                            - 1;
                                                        if this.editable()
                                                            && let Some(reorder) = &mut this.reorder
                                                            && reorder.grab(&drag_key, true)
                                                        {
                                                            this.announce_reorder("Picked up");
                                                            this.drag_origin = Some((
                                                                this.pointer_start
                                                                    .take()
                                                                    .unwrap_or(
                                                                        window.mouse_position().x,
                                                                    ),
                                                                depth,
                                                            ));
                                                            this.focus.focus(window, cx);
                                                            this.highlight(
                                                                drag_key.clone(),
                                                                None,
                                                                cx,
                                                            );
                                                            cx.notify();
                                                        }
                                                    })
                                                    .ok();
                                                app.new(|_| DragLabel(drag.label.clone()))
                                            },
                                        )
                                },
                            )
                            .child(
                                div()
                                    .id("indicator")
                                    .debug_selector(move || format!("tree-indicator-{index}"))
                                    .w(px(20.))
                                    .child(indicator)
                                    .when(branch && !disabled, |part| {
                                        let key = key.clone();
                                        part.on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(
                                            cx.listener(
                                                move |this, event: &ClickEvent, window, cx| {
                                                    cx.stop_propagation();
                                                    this.focus.focus(window, cx);
                                                    this.highlight(key.clone(), None, cx);
                                                    let open = !this.model.is_expanded(&key);
                                                    if event.modifiers().alt {
                                                        this.set_open_deep(&key, open, cx);
                                                    } else {
                                                        this.set_open(&key, open, cx);
                                                    }
                                                },
                                            ),
                                        )
                                    }),
                            )
                            .when_some(check, |row, state| {
                                let check_key = key.clone();
                                let a11y_key = key.clone();
                                let entity = weak.clone();
                                row.child(
                                    div()
                                        .id("checkbox")
                                        .debug_selector(move || format!("tree-check-{index}"))
                                        .role(Role::CheckBox)
                                        .aria_label(format!("Check {label}"))
                                        .aria_toggled(accessible_check(state))
                                        .w(px(24.))
                                        .child(match state {
                                            CheckState::Checked => "☑",
                                            CheckState::Mixed => "⊟",
                                            CheckState::Unchecked => "☐",
                                        })
                                        .when(!disabled && self.editable(), |part| {
                                            part.on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                this.focus.focus(window, cx);
                                                this.highlight(check_key.clone(), None, cx);
                                                this.toggle_checked(&check_key, cx);
                                            }))
                                            .on_a11y_action(
                                                AccessibleAction::Click,
                                                move |_, _, app| {
                                                    entity
                                                        .update(app, |this, cx| {
                                                            this.toggle_checked(&a11y_key, cx)
                                                        })
                                                        .ok();
                                                },
                                            )
                                        }),
                                )
                            })
                            .child(div().truncate().child(label))
                            .when(loading, |row| row.child(div().ml_2().child("Loading…")))
                            .when_some(error, |row, error| {
                                row.child(
                                    div()
                                        .ml_2()
                                        .truncate()
                                        .child(format!("{error}. Expand to retry.")),
                                )
                            })
                    }),
            )
    }
}

fn accessible_check(state: CheckState) -> Toggled {
    match state {
        CheckState::Checked => Toggled::True,
        CheckState::Unchecked => Toggled::False,
        CheckState::Mixed => Toggled::Mixed,
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tree_view")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualContext};

    fn model() -> TreeModel<SharedString, SharedString> {
        TreeModel::new(
            [
                ("root", None),
                ("alpha", Some("root")),
                ("beta", Some("root")),
                ("other", None),
            ]
            .map(|(key, parent)| TreeItem {
                key: key.into(),
                parent: parent.map(SharedString::from),
                branch: false,
                disabled: false,
                data: key.into(),
            }),
        )
        .unwrap()
    }

    fn files_model() -> TreeModel<SharedString, SharedString> {
        TreeModel::new(tree_items_from_paths([
            "src/index.ts",
            "src/lib/util.ts",
            "src/lib/math.ts",
            "docs/intro.md",
            "README.md",
        ]))
        .unwrap()
    }

    #[gpui::test]
    fn tree_virtual_navigation_reports_index_and_focuses_on_mount(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut tree = Tree::new("Files", files_model(), TreeOptions::default(), cx);
            tree.set_rendered_keys(Some(["src".into()].into()), cx);
            tree
        });
        let highlights = Rc::new(RefCell::new(Vec::new()));
        let recorded = highlights.clone();
        let _subscription = cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &TreeKeyboardHighlight, _| {
                recorded.borrow_mut().push(event.clone());
            })
        });
        cx.simulate_accessibility_activation();
        cx.focus(&view);
        cx.update(|window, app| window.draw(app).clear(app));
        cx.simulate_keystrokes("shift-down");
        {
            let event = &highlights.borrow()[0];
            assert_eq!(event.index, 1);
            assert!(event.keystroke.modifiers.shift);
        }
        highlights.borrow_mut().clear();
        cx.simulate_keystrokes("end");
        {
            let highlights = highlights.borrow();
            assert_eq!(highlights.len(), 1);
            assert_eq!(highlights[0].key, "README.md");
            assert_eq!(highlights[0].index, 2);
            assert_eq!(highlights[0].keystroke.key, "end");
        }
        let a11y = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, app| {
                window.draw(app).clear(app);
                serde_json::from_str::<Value>(&window.debug_a11y_tree_json().unwrap()).unwrap()
            })
        };
        let before = a11y(cx);
        let active = before["active_descendant_focus"].as_str().unwrap();
        assert_eq!(before["nodes"][active]["aria"]["label"], "src");
        assert!(
            !before["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["label"] == "README.md")
        );

        view.update(cx, |tree, cx| {
            tree.set_rendered_keys(Some(["src".into(), "README.md".into()].into()), cx);
        });
        let after = a11y(cx);
        let active = after["active_descendant_focus"].as_str().unwrap();
        assert_eq!(after["nodes"][active]["aria"]["label"], "README.md");
        assert_eq!(after["nodes"][active]["aria"]["position_in_set"], 3);
        view.read_with(cx, |tree, _| assert!(tree.pending_scroll.is_none()));
        assert_eq!(highlights.borrow().len(), 1);
    }

    #[gpui::test]
    fn tree_item_observers_receive_expansion_selection_check_and_collapse(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let view = cx.new(|cx| {
            Tree::new(
                "Files",
                files_model(),
                TreeOptions {
                    selection: Some(SelectionMode::Multiple),
                    check_strategy: Some(CheckStrategy::Leaf),
                    ..Default::default()
                },
                cx,
            )
        });
        let watchers: Vec<_> = ["src", "src/lib", "src/lib/util.ts", "README.md"]
            .into_iter()
            .flat_map(|key| {
                ["item", "label", "indicator", "checkbox", "group"].map(|part| {
                    let changes = Rc::new(RefCell::new(Vec::new()));
                    let observed = changes.clone();
                    let subscription = cx.update(|app| {
                        Tree::observe_item(&view, key.into(), app, move |state, _| {
                            observed.borrow_mut().push(state)
                        })
                    });
                    (SharedString::from(key), part, changes, subscription)
                })
            })
            .collect();
        for step in 0..4 {
            let before = cx.read(|app| {
                watchers
                    .iter()
                    .map(|(key, _, _, _)| view.read(app).item_state(key))
                    .collect::<Vec<_>>()
            });
            view.update(cx, |tree, cx| match step {
                0 => {
                    assert!(tree.set_open(&"src".into(), true, cx));
                }
                1 => tree.set_selected(vec!["src/lib".into()], cx),
                2 => tree.set_checked(vec!["src/lib/util.ts".into()], cx),
                _ => {
                    assert!(tree.set_open(&"src".into(), false, cx));
                }
            });
            cx.read(|app| {
                for ((key, part, changes, _), old) in watchers.iter().zip(before) {
                    let next = view.read(app).item_state(key);
                    let got = changes.take();
                    if next == old {
                        assert!(got.is_empty(), "{part} {key} step {step}");
                    } else {
                        assert_eq!(got, [next], "{part} {key} step {step}");
                    }
                }
                let tree = view.read(app);
                match step {
                    0 => assert!(tree.item_state(&"src/lib".into()).unwrap().visible),
                    1 => assert!(tree.item_state(&"src/lib".into()).unwrap().selected),
                    2 => assert_eq!(
                        tree.item_state(&"src/lib/util.ts".into()).unwrap().checked,
                        Some(CheckState::Checked)
                    ),
                    _ => assert!(!tree.item_state(&"src/lib".into()).unwrap().visible),
                }
            });
        }
    }

    #[test]
    fn tree_collection_unknown_key_has_no_node_children_or_position() {
        let model = files_model();
        let unknown = "nope".into();
        assert!(model.node(&unknown).is_none());
        assert_eq!(model.children(Some(&unknown)).count(), 0);
        assert_eq!(model.position(&unknown), None);
        assert_eq!(model.level(&unknown), None);
    }

    fn remote_items(child: bool) -> Vec<TreeItem> {
        [("remote", None), ("other", None), ("child", Some("remote"))]
            .into_iter()
            .take(if child { 3 } else { 2 })
            .map(|(key, parent)| TreeItem {
                key: key.into(),
                parent: parent.map(SharedString::from),
                branch: key == "remote",
                disabled: false,
                data: key.into(),
            })
            .collect()
    }

    #[test]
    fn tree_paths_order_folders_first_and_preserve_full_keys_and_labels() {
        let items = tree_items_from_paths([
            "README.md",
            "src/index.ts",
            "src/lib/util.ts",
            "docs/",
            "src/app.ts",
        ]);
        let rows: Vec<_> = items
            .iter()
            .map(|item| {
                (
                    item.key.as_ref(),
                    item.parent.as_deref(),
                    item.data.as_ref(),
                    item.branch,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("src", None, "src", true),
                ("src/lib", Some("src"), "lib", true),
                ("src/lib/util.ts", Some("src/lib"), "util.ts", false),
                ("src/index.ts", Some("src"), "index.ts", false),
                ("src/app.ts", Some("src"), "app.ts", false),
                ("docs", None, "docs", true),
                ("README.md", None, "README.md", false),
            ]
        );
    }

    #[test]
    fn tree_paths_deduplicate_files() {
        let items = tree_items_from_paths(["a.ts", "a.ts"]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].key, "a.ts");
        assert_eq!(items[0].data, "a.ts");
        assert!(!items[0].branch);
    }

    #[test]
    fn tree_collection_keeps_empty_folders_and_reports_visible_row_geometry() {
        let mut model = TreeModel::new(tree_items_from_paths(["a/a1", "b/", "c"])).unwrap();
        assert!(model.is_branch(&"b".into()));
        assert!(!model.is_branch(&"c".into()));
        assert!(model.node(&"unknown".into()).is_none());
        assert!(model.children(Some(&"unknown".into())).next().is_none());
        assert_eq!(model.position(&"unknown".into()), None);
        assert_eq!(model.level(&"unknown".into()), None);
        assert!(model.set_expanded(&"a".into(), true));
        let visible = model.visible();
        let rows: Vec<_> = visible
            .iter()
            .enumerate()
            .map(|(index, node)| {
                (
                    node.key.as_ref(),
                    node.parent.as_deref(),
                    model.level(&node.key).unwrap(),
                    index,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("a", None, 1, 0),
                ("a/a1", Some("a"), 2, 1),
                ("b", None, 1, 2),
                ("c", None, 1, 3)
            ]
        );
    }

    #[gpui::test]
    fn tree_view_field_disable_preserves_owner_state(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use crate::forms::{Field, FormControl, FormValue};

        let options = TreeOptions {
            selection: Some(SelectionMode::Single),
            selected: vec!["root".into()],
            ..TreeOptions::default()
        };
        let mut mounted_control = None;
        let (field, cx) = cx.add_window_view(|_, cx| {
            let control = cx.new(|cx| Tree::new("Fruit", model(), options, cx));
            mounted_control = Some(control.clone());
            Field::new("fruit", "Fruit", control, cx)
        });
        let control = mounted_control.unwrap();
        cx.focus(&control);
        field.update(cx, |field, cx| field.set_disabled(true, cx));
        cx.simulate_keystrokes("down enter");
        control.update(cx, |control, cx| {
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
            assert!(control.inspect().actions.is_empty());
            assert!(control.apply("setValue", &["other".into()], cx).is_err());
            control.set_disabled(true, cx);
        });
        field.update(cx, |field, cx| field.set_disabled(false, cx));
        control.read_with(cx, |control, _| assert!(control.form_values().is_empty()));

        field.update(cx, |field, cx| field.set_disabled(true, cx));
        control.update(cx, |control, cx| {
            control.set_disabled(false, cx);
            assert!(control.form_values().is_empty());
        });
        field.update(cx, |field, cx| field.set_disabled(false, cx));
        control.update(cx, |control, cx| {
            assert_eq!(control.form_values(), vec![FormValue::Text("root".into())]);
            assert!(control.apply("setValue", &["other".into()], cx).is_ok());
        });
    }

    #[gpui::test]
    fn tree_native_accessibility_reports_hierarchy_and_active_row(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut items = tree_items_from_paths(["src/lib/", "src/a", "docs/", "README"]);
            items.swap(1, 2);
            Tree::new(
                "Files",
                TreeModel::new(items).unwrap(),
                TreeOptions {
                    selection: None,
                    ..Default::default()
                },
                cx,
            )
            .with_current("src/lib".into())
        });
        cx.simulate_accessibility_activation();
        cx.focus(&view);
        cx.update(|window, app| window.draw(app).clear(app));
        let debug = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: Value = serde_json::from_str(&debug).unwrap();
        let active = tree["active_descendant_focus"].as_str().unwrap();
        let lib = &tree["nodes"][active]["aria"];
        assert_eq!(lib["label"], "lib", "{debug}");
        assert_eq!(lib["role"], "TreeItem");
        assert_eq!(lib["level"], 2);
        assert_eq!(lib["position_in_set"], 2);
        assert_eq!(lib["size_of_set"], 2);
        assert_eq!(lib["expanded"], false);
        assert!(lib.get("selected").is_none());
        let readme = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["label"] == "README")
            .unwrap();
        assert_eq!(readme["aria"]["position_in_set"], 3);
        assert!(readme["aria"].get("expanded").is_none());
    }

    #[gpui::test]
    fn tree_value_reports_single_or_multiple_pointer_selection(cx: &mut TestAppContext) {
        for mode in [SelectionMode::Single, SelectionMode::Multiple] {
            let (view, cx) = cx.add_window_view(|_, cx| {
                Tree::new(
                    "Files",
                    model(),
                    TreeOptions {
                        selection: Some(mode),
                        ..Default::default()
                    },
                    cx,
                )
            });
            let root = cx.debug_bounds("tree-row-0").unwrap().center();
            let other = cx.debug_bounds("tree-row-1").unwrap().center();
            cx.simulate_accessibility_activation();
            if mode == SelectionMode::Multiple {
                // Click the leaf first so opening the branch won't change its row coordinate.
                cx.simulate_click(other, Modifiers::default());
                cx.simulate_click(root, Modifiers::default());
            } else {
                cx.simulate_click(other, Modifiers::default());
            }
            cx.update(|window, app| window.draw(app).clear(app));
            view.read_with(cx, |tree, _| {
                assert_eq!(
                    tree.inspect().value,
                    if mode == SelectionMode::Single {
                        json!("other")
                    } else {
                        json!(["other", "root"])
                    }
                );
            });
            let debug = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
            let tree: Value = serde_json::from_str(&debug).unwrap();
            let other = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["label"] == "other")
                .unwrap();
            assert_eq!(other["aria"]["selected"], true);
        }
    }

    #[gpui::test]
    fn tree_checked_strategies_report_and_toggle_branches(cx: &mut TestAppContext) {
        cx.update(|app| {
            for (strategy, value) in [
                (CheckStrategy::Leaf, vec!["alpha", "beta"]),
                (CheckStrategy::Branch, vec!["root", "alpha", "beta"]),
                (CheckStrategy::Trunk, vec!["root"]),
                (CheckStrategy::Independent, vec!["root"]),
            ] {
                let view = app.new(|cx| {
                    Tree::new(
                        "Files",
                        model(),
                        TreeOptions {
                            check_strategy: Some(strategy),
                            selection: None,
                            ..Default::default()
                        },
                        cx,
                    )
                });
                view.update(app, |tree, cx| {
                    tree.toggle_checked(&"root".into(), cx);
                    assert_eq!(tree.checked(), value);
                    assert_eq!(tree.checked_state(&"root".into()), CheckState::Checked);
                    if strategy == CheckStrategy::Independent {
                        tree.toggle_checked(&"alpha".into(), cx);
                        assert_eq!(tree.checked(), &["root", "alpha"]);
                        assert_eq!(tree.checked_state(&"beta".into()), CheckState::Unchecked);
                        tree.toggle_checked(&"alpha".into(), cx);
                    } else {
                        assert_eq!(tree.checked_state(&"beta".into()), CheckState::Checked);
                    }
                    tree.toggle_checked(&"root".into(), cx);
                    assert!(tree.checked().is_empty());
                    if strategy != CheckStrategy::Independent {
                        tree.set_checked(vec!["root".into()], cx);
                        assert_eq!(tree.checked_state(&"alpha".into()), CheckState::Checked);
                        assert_eq!(tree.checked_state(&"beta".into()), CheckState::Checked);
                        tree.set_checked(vec!["alpha".into(), "other".into()], cx);
                        assert_eq!(tree.checked_state(&"root".into()), CheckState::Mixed);
                        tree.toggle_checked(&"root".into(), cx);
                        assert!(tree.checked().contains(&"other".into()));
                        assert_eq!(tree.checked_state(&"root".into()), CheckState::Checked);
                    }
                });
            }
            let view = app.new(|cx| {
                Tree::new(
                    "Files",
                    TreeModel::new(remote_items(false)).unwrap(),
                    TreeOptions {
                        check_strategy: Some(CheckStrategy::Leaf),
                        checked: vec!["remote".into()],
                        ..Default::default()
                    },
                    cx,
                )
            });
            assert_eq!(
                view.read(app).checked_state(&"remote".into()),
                CheckState::Checked
            );
        });
    }

    #[gpui::test]
    fn deep_expansion_follows_new_branches_until_collapse(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                TreeModel::new(remote_items(false)).unwrap(),
                Default::default(),
                cx,
            )
            .with_load_children(|_| async { Ok(()) })
        });
        cx.focus(&view);
        cx.simulate_keystrokes("alt-right");
        cx.run_until_parked();
        view.update(cx, |tree, cx| {
            let mut rows = remote_items(true);
            rows.push(TreeItem {
                key: "nested".into(),
                parent: Some("child".into()),
                branch: false,
                disabled: false,
                data: "Nested".into(),
            });
            tree.set_items(rows.clone(), cx).unwrap();
            assert!(tree.model.is_expanded(&"child".into()));
            assert_eq!(tree.model.visible().len(), 4);
            tree.set_open_deep(&"remote".into(), false, cx);
            tree.set_items(remote_items(false), cx).unwrap();
            tree.set_items(rows, cx).unwrap();
            assert!(!tree.model.is_expanded(&"child".into()));
        });
    }

    #[gpui::test]
    fn lazy_tree_expands_before_owner_rows_and_then_follows_keyboard_step(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc, time::Duration};
        let delay = Duration::from_millis(100);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let executor = cx.background_executor().clone();
            Tree::new(
                "Files",
                TreeModel::new(remote_items(false)).unwrap(),
                TreeOptions {
                    automatic_activation: true,
                    ..Default::default()
                },
                cx,
            )
            .with_load_children(move |key| {
                assert_eq!(key, "remote");
                let timer = executor.timer(delay);
                async move {
                    timer.await;
                    Ok(())
                }
            })
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let events = events.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                events.borrow_mut().push(event.clone());
            })
            .detach();
        });
        let selection_keys = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let selection_keys = selection_keys.clone();
            app.subscribe(&view, move |_, event: &TreeKeyboardSelection, _| {
                selection_keys.borrow_mut().push(event.clone());
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("right right");
        cx.run_until_parked();
        view.read_with(cx, |tree, _| {
            assert!(tree.is_loading(&"remote".into()));
            assert!(tree.expanded().is_empty());
            assert!(tree.selected().is_empty());
        });
        assert!(events.borrow().is_empty());

        cx.executor().advance_clock(delay);
        cx.run_until_parked();
        view.read_with(cx, |tree, _| {
            assert!(!tree.is_loading(&"remote".into()));
            assert_eq!(tree.expanded(), &["remote"]);
            assert!(tree.selected().is_empty());
        });
        assert_eq!(
            *events.borrow(),
            [TreeEvent::Expanded(vec!["remote".into()])]
        );
        view.update(cx, |tree, cx| {
            tree.set_items(remote_items(true), cx).unwrap()
        });
        cx.update(|window, app| window.draw(app).clear(app));
        assert_eq!(
            *events.borrow(),
            [
                TreeEvent::Expanded(vec!["remote".into()]),
                TreeEvent::Highlighted("child".into()),
                TreeEvent::Selected(vec!["child".into()]),
            ]
        );
        let selection_keys = selection_keys.borrow();
        assert_eq!(selection_keys.len(), 1);
        assert_eq!(selection_keys[0].key, "child");
        assert_eq!(selection_keys[0].keystroke.key, "right");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted().map(SharedString::as_ref), Some("child"));
            assert_eq!(tree.selected(), &["child"]);
        });
    }

    #[gpui::test]
    fn controlled_tree_reveal_waits_for_owner_expansion(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                TreeModel::new(remote_items(true)).unwrap(),
                TreeOptions::default(),
                cx,
            )
            .with_controlled_expansion()
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let requests = requests.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                if let TreeEvent::Expanded(keys) = event {
                    requests.borrow_mut().push(keys.clone());
                }
            })
            .detach();
        });
        cx.update(|window, app| {
            view.update(app, |tree, cx| tree.reveal(&"child".into(), window, cx))
        });
        cx.run_until_parked();
        assert_eq!(*requests.borrow(), [vec![SharedString::from("remote")]]);
        cx.update(|window, app| {
            let tree = view.read(app);
            assert!(tree.expanded().is_empty());
            assert_eq!(tree.highlighted(), Some(&"remote".into()));
            assert!(!tree.focus.is_focused(window));
        });
        view.update(cx, |tree, cx| tree.set_expanded(vec!["remote".into()], cx));
        cx.update(|window, app| window.draw(app).clear(app));
        cx.run_until_parked();
        cx.update(|window, app| {
            let tree = view.read(app);
            assert_eq!(tree.expanded(), &["remote"]);
            assert_eq!(tree.highlighted(), Some(&"child".into()));
            assert!(tree.focus.is_focused(window));
        });
        assert_eq!(requests.borrow().len(), 1);
    }

    #[gpui::test]
    fn deferred_tree_step_requests_controlled_selection_when_child_renders(
        cx: &mut TestAppContext,
    ) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                TreeModel::new(remote_items(false)).unwrap(),
                TreeOptions {
                    automatic_activation: true,
                    ..Default::default()
                },
                cx,
            )
            .with_controlled_selection()
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let requests = requests.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                if let TreeEvent::Selected(keys) = event {
                    requests.borrow_mut().push(keys.clone());
                }
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("right right");
        assert!(requests.borrow().is_empty());
        view.update(cx, |tree, cx| {
            tree.set_items(remote_items(true), cx).unwrap()
        });
        cx.update(|window, app| window.draw(app).clear(app));
        assert_eq!(*requests.borrow(), [vec![SharedString::from("child")]]);
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted(), Some(&"child".into()));
            assert!(tree.selected().is_empty());
        });
        view.update(cx, |tree, cx| tree.set_selected(vec!["child".into()], cx));
        view.read_with(cx, |tree, _| assert_eq!(tree.selected(), &["child"]));
        assert_eq!(requests.borrow().len(), 1);
    }

    #[gpui::test]
    fn lazy_tree_drops_pending_step_on_row_move_blur_and_collapse(cx: &mut TestAppContext) {
        use std::time::Duration;
        let delay = Duration::from_millis(100);
        for intervention in ["move", "blur", "collapse"] {
            let (view, cx) = cx.add_window_view(|_, cx| {
                let executor = cx.background_executor().clone();
                Tree::new(
                    "Files",
                    TreeModel::new(remote_items(false)).unwrap(),
                    TreeOptions {
                        automatic_activation: true,
                        ..Default::default()
                    },
                    cx,
                )
                .with_load_children(move |_| {
                    let timer = executor.timer(delay);
                    async move {
                        timer.await;
                        Ok(())
                    }
                })
            });
            cx.focus(&view);
            cx.simulate_keystrokes("right right");
            match intervention {
                "move" => cx.simulate_keystrokes("down"),
                "blur" => cx.update(|window, app| window.blur(app)),
                _ => view.update(cx, |tree, cx| {
                    tree.set_open(&"remote".into(), false, cx);
                    tree.set_open(&"remote".into(), true, cx);
                }),
            };
            let before = view.read_with(cx, |tree, _| tree.selected().to_vec());
            cx.run_until_parked();
            cx.executor().advance_clock(delay);
            cx.run_until_parked();
            view.update(cx, |tree, cx| {
                tree.set_items(remote_items(true), cx).unwrap()
            });
            cx.update(|window, app| window.draw(app).clear(app));
            view.read_with(cx, |tree, _| {
                assert_eq!(tree.expanded(), &["remote"], "{intervention}");
                assert_eq!(tree.selected(), before, "{intervention}");
                assert_ne!(tree.highlighted().map(SharedString::as_ref), Some("child"));
            });
        }
    }

    #[gpui::test]
    fn lazy_tree_retries_failure_and_cancels_duplicate_expand(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc, time::Duration};
        let attempts = Rc::new(Cell::new(0));
        let delay = Duration::from_millis(100);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let executor = cx.background_executor().clone();
            let attempts = attempts.clone();
            Tree::new(
                "Files",
                TreeModel::new(remote_items(false)).unwrap(),
                TreeOptions::default(),
                cx,
            )
            .with_load_children(move |_| {
                let attempt = attempts.get() + 1;
                attempts.set(attempt);
                let timer = executor.timer(delay);
                async move {
                    timer.await;
                    if attempt == 1 {
                        Err("Offline".into())
                    } else {
                        Ok(())
                    }
                }
            })
        });
        let key = SharedString::from("remote");
        view.update(cx, |tree, cx| {
            tree.set_open(&key, true, cx);
        });
        cx.run_until_parked();
        cx.executor().advance_clock(delay);
        cx.run_until_parked();
        view.read_with(cx, |tree, _| {
            assert_eq!(
                tree.load_error(&key).map(SharedString::as_ref),
                Some("Offline")
            );
            assert!(tree.expanded().is_empty());
        });
        view.update(cx, |tree, cx| {
            tree.set_open(&key, true, cx);
            assert!(tree.is_loading(&key));
            assert!(tree.load_error(&key).is_none());
            tree.set_open(&key, true, cx);
            assert!(!tree.is_loading(&key));
        });
        cx.run_until_parked();
        cx.executor().advance_clock(delay);
        cx.run_until_parked();
        view.read_with(cx, |tree, _| assert!(tree.expanded().is_empty()));
        assert_eq!(attempts.get(), 2);
        view.update(cx, |tree, cx| {
            tree.set_open(&key, true, cx);
        });
        cx.run_until_parked();
        cx.executor().advance_clock(delay);
        cx.run_until_parked();
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.expanded(), std::slice::from_ref(&key));
            assert!(tree.load_error(&key).is_none());
        });
        assert_eq!(attempts.get(), 3);
    }

    #[gpui::test]
    fn tree_press_reports_input_source_once_after_selection_and_expansion(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let (view, cx) =
            cx.add_window_view(|_, cx| Tree::new("Files", model(), TreeOptions::default(), cx));
        let states = Rc::new(RefCell::new(Vec::new()));
        let actions = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let recorded = states.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                recorded.borrow_mut().push(event.clone());
            })
            .detach();
            let recorded = actions.clone();
            app.subscribe(&view, move |_, event: &TreeAction, _| {
                recorded.borrow_mut().push(event.clone());
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            *states.borrow(),
            [
                TreeEvent::Selected(vec!["root".into()]),
                TreeEvent::Expanded(vec!["root".into()]),
                TreeEvent::Action("root".into()),
            ]
        );
        let child = cx.debug_bounds("tree-row-1").unwrap().center();
        cx.simulate_click(child, Modifiers::default());
        view.update(cx, |tree, cx| {
            tree.apply("press", &["alpha".into()], cx).unwrap()
        });
        assert_eq!(
            *actions.borrow(),
            [
                TreeAction {
                    key: "root".into(),
                    source: TreeActionSource::Keyboard
                },
                TreeAction {
                    key: "alpha".into(),
                    source: TreeActionSource::Pointer
                },
                TreeAction {
                    key: "alpha".into(),
                    source: TreeActionSource::Agent
                },
            ]
        );
        assert_eq!(
            &states.borrow()[3..],
            [
                TreeEvent::Highlighted("alpha".into()),
                TreeEvent::Selected(vec!["alpha".into()]),
                TreeEvent::Action("alpha".into()),
                TreeEvent::Action("alpha".into()),
            ]
        );
    }

    #[gpui::test]
    fn tree_alt_click_expands_and_collapses_nested_branches(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut nodes = model().visible().into_iter().cloned().collect::<Vec<_>>();
            nodes.extend(model().children(Some(&"root".into())).cloned());
            nodes
                .iter_mut()
                .find(|node| node.key == "other")
                .unwrap()
                .branch = true;
            nodes.push(TreeItem {
                key: "leaf".into(),
                parent: Some("alpha".into()),
                branch: false,
                disabled: false,
                data: "Leaf".into(),
            });
            Tree::new(
                "Files",
                TreeModel::new(nodes).unwrap(),
                TreeOptions::default(),
                cx,
            )
        });
        let indicator = cx.debug_bounds("tree-indicator-0").unwrap().center();
        let alt = Modifiers {
            alt: true,
            ..Default::default()
        };
        cx.simulate_click(indicator, alt);
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.expanded(), &["root", "alpha"])
        });
        cx.simulate_keystrokes("right right");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted(), Some(&"leaf".into()))
        });
        cx.simulate_keystrokes("left alt-left");
        view.read_with(cx, |tree, _| assert_eq!(tree.expanded(), &["root"]));
        cx.simulate_keystrokes("left left *");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.expanded(), &["root", "other"])
        });
        cx.simulate_keystrokes("alt-right");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.expanded(), &["root", "other", "alpha"])
        });
        cx.simulate_click(indicator, alt);
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.expanded(), &["other"]);
            assert!(tree.selected().is_empty());
        });
    }

    #[gpui::test]
    fn tree_controller_expands_collapses_and_reveals_in_ancestor_order(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let nodes = [
                ("root", None),
                ("nested", Some("root")),
                ("leaf", Some("nested")),
            ]
            .map(|(key, parent)| TreeItem {
                key: key.into(),
                parent: parent.map(SharedString::from),
                branch: false,
                disabled: false,
                data: key.into(),
            });
            Tree::new(
                "Files",
                TreeModel::new(nodes).unwrap(),
                TreeOptions {
                    selected: vec!["leaf".into()],
                    ..Default::default()
                },
                cx,
            )
        });
        cx.update(|window, app| {
            view.update(app, |tree, cx| {
                assert_eq!(tree.highlighted(), Some(&"root".into()));
                tree.expand_all(cx);
                assert_eq!(tree.expanded(), &["root", "nested"]);
                tree.collapse_all(cx);
                assert!(tree.expanded().is_empty());
                tree.reveal(&"leaf".into(), window, cx);
                assert_eq!(tree.expanded(), &["root", "nested"]);
                assert_eq!(tree.highlighted(), Some(&"leaf".into()));
                assert!(tree.focus.is_focused(window));
                tree.set_open(&"root".into(), false, cx);
                assert!(!tree.model().is_expanded(&"root".into()));
                assert_eq!(tree.highlighted(), Some(&"root".into()));
            })
        });
    }

    #[gpui::test]
    fn tree_space_emits_one_check_change_and_preserves_disabled_leaves(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            let nodes = [
                ("root", None, false),
                ("disabled", Some("root"), true),
                ("enabled", Some("root"), false),
            ]
            .map(|(key, parent, disabled)| TreeItem {
                key: key.into(),
                parent: parent.map(SharedString::from),
                branch: false,
                disabled,
                data: key.into(),
            });
            Tree::new(
                "Files",
                TreeModel::new(nodes).unwrap(),
                TreeOptions {
                    check_strategy: Some(CheckStrategy::Leaf),
                    selection: None,
                    ..Default::default()
                },
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let recorded = events.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                recorded.borrow_mut().push(event.clone());
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("space");
        assert_eq!(
            *events.borrow(),
            [TreeEvent::Checked(vec!["enabled".into()])]
        );
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.checked_state(&"root".into()), CheckState::Mixed);
            assert_eq!(tree.checked_state(&"enabled".into()), CheckState::Checked);
            assert_eq!(
                tree.checked_state(&"disabled".into()),
                CheckState::Unchecked
            );
            assert!(tree.selected().is_empty());
        });
        cx.simulate_keystrokes("right right space");
        assert_eq!(
            events
                .borrow()
                .iter()
                .filter(|event| matches!(event, TreeEvent::Checked(_)))
                .count(),
            1
        );
        cx.simulate_keystrokes("left space");
        assert_eq!(events.borrow().last(), Some(&TreeEvent::Checked(vec![])));
    }

    #[gpui::test]
    fn controlled_tree_echo_keeps_range_anchor_and_deep_expansion(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    selection: Some(SelectionMode::Multiple),
                    expanded: vec!["root".into()],
                    ..Default::default()
                },
                cx,
            )
            .with_controlled_selection()
            .with_controlled_expansion()
        });
        cx.update(|_, app| {
            app.subscribe(&view, |view, event: &TreeEvent, cx| {
                view.update(cx, |tree, cx| match event {
                    TreeEvent::Selected(keys) => {
                        let mut sorted = keys.clone();
                        sorted.sort();
                        tree.set_selected(sorted, cx);
                    }
                    TreeEvent::Expanded(keys) => tree.set_expanded(keys.clone(), cx),
                    _ => {}
                })
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("shift-down shift-down shift-up");
        view.update(cx, |v, cx| {
            assert_eq!(v.selected(), &["alpha", "root"]);
            v.expand_all(cx);
        });
        view.update(cx, |v, cx| {
            v.set_items(remote_items(true), cx).unwrap();
        });
        view.read_with(cx, |v, _| assert!(v.model.is_expanded(&"remote".into())));
    }

    #[gpui::test]
    fn tree_keyboard_range_and_select_all_use_visible_rows(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    selection: Some(SelectionMode::Multiple),
                    expanded: vec!["root".into()],
                    ..Default::default()
                },
                cx,
            )
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let recorded = changes.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                if let TreeEvent::Selected(keys) = event {
                    recorded.borrow_mut().push(keys.clone());
                }
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("shift-down shift-down shift-up ctrl-a ctrl-a");
        assert_eq!(
            *changes.borrow(),
            [
                vec!["root", "alpha"],
                vec!["root", "alpha", "beta"],
                vec!["root", "alpha"],
                vec!["root", "alpha", "beta", "other"],
                vec![],
            ]
        );
    }

    #[gpui::test]
    fn tree_collapse_recovers_focus_and_emits_the_new_highlight(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    expanded: vec!["root".into()],
                    selected: vec!["alpha".into()],
                    ..Default::default()
                },
                cx,
            )
        });
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted(), Some(&"alpha".into()))
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let recorded = events.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                recorded.borrow_mut().push(event.clone());
            })
            .detach();
        });
        view.update(cx, |tree, cx| {
            assert!(tree.set_open(&"root".into(), false, cx))
        });
        assert_eq!(
            *events.borrow(),
            [
                TreeEvent::Expanded(vec![]),
                TreeEvent::Highlighted("root".into())
            ]
        );
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted(), Some(&"root".into()));
            assert_eq!(tree.selected(), &["alpha"]);
        });
    }

    #[gpui::test]
    fn arrows_expand_and_space_checks_without_selecting(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    check_strategy: Some(CheckStrategy::Leaf),
                    ..TreeOptions::default()
                },
                cx,
            )
        });
        cx.focus(&view);
        cx.simulate_keystrokes("right right space");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted(), Some(&"alpha".into()));
            assert_eq!(tree.checked(), &["alpha"]);
            assert_eq!(tree.checked_state(&"root".into()), CheckState::Mixed);
            assert!(tree.selected().is_empty());
        });
        cx.simulate_keystrokes("enter left left");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.selected(), &["alpha"]);
            assert_eq!(tree.highlighted(), Some(&"root".into()));
            assert!(tree.expanded().is_empty());
        });
    }

    #[gpui::test]
    fn keyboard_reorder_cancels_and_commits_nesting(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new("Files", model(), TreeOptions::default(), cx).with_reorder(Some(2))
        });
        cx.focus(&view);
        cx.simulate_keystrokes("end space right escape");
        view.read_with(cx, |tree, _| {
            assert!(tree.model().parent(&"other".into()).is_none())
        });
        cx.simulate_keystrokes("space right space");
        view.read_with(cx, |tree, _| {
            let parent = tree.model().parent(&"other".into()).unwrap();
            assert_eq!(parent.key, "root");
            assert_eq!(tree.highlighted(), Some(&"other".into()));
        });
    }
    #[gpui::test]
    fn checkbox_click_does_not_press_the_row(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    check_strategy: Some(CheckStrategy::Leaf),
                    ..TreeOptions::default()
                },
                cx,
            )
        });
        let checkbox = cx.debug_bounds("tree-check-0").unwrap().center();
        cx.simulate_click(checkbox, Modifiers::default());
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.checked(), &["alpha", "beta"]);
            assert!(tree.selected().is_empty());
            assert!(tree.expanded().is_empty());
        });
        let row = cx.debug_bounds("tree-row-0").unwrap().center();
        cx.simulate_click(row, Modifiers::default());
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.selected(), &["root"]);
            assert_eq!(tree.expanded(), &["root"]);
        });
    }

    #[gpui::test]
    fn tree_reorder_moves_the_subtree_in_the_draft_and_emits_once_on_drop(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            let nodes = [
                ("inbox", None),
                ("projects", None),
                ("site", Some("projects")),
                ("copy", Some("site")),
                ("app", Some("projects")),
                ("archive", None),
            ]
            .map(|(key, parent)| TreeItem {
                key: key.into(),
                parent: parent.map(SharedString::from),
                branch: false,
                disabled: false,
                data: key.into(),
            });
            Tree::new(
                "Projects",
                TreeModel::new(nodes).unwrap(),
                TreeOptions {
                    expanded: vec!["projects".into(), "site".into()],
                    ..Default::default()
                },
                cx,
            )
            .with_reorder(None)
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let recorded = changes.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                if let TreeEvent::Reordered(change) = event {
                    recorded.borrow_mut().push(change.clone());
                }
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down down space down");
        assert!(changes.borrow().is_empty());
        view.read_with(cx, |tree, _| {
            assert_eq!(
                tree.shown_rows()
                    .into_iter()
                    .map(|row| (row.key, row.depth))
                    .collect::<Vec<_>>(),
                [
                    ("inbox".into(), 0),
                    ("projects".into(), 0),
                    ("app".into(), 1),
                    ("site".into(), 1),
                    ("copy".into(), 2),
                    ("archive".into(), 0),
                ]
            );
            assert_eq!(tree.model().position(&"site".into()), Some((1, 2)));
        });
        cx.simulate_keystrokes("space");
        assert_eq!(
            *changes.borrow(),
            [TreeReordered {
                key: "site".into(),
                parent: Some("projects".into()),
                index: 1,
                reason: TreeReorderReason::MoveKey,
            }]
        );
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.model().position(&"site".into()), Some((2, 2)));
            assert!(tree.reorder.as_ref().unwrap().grabbed().is_none());
        });
    }

    #[gpui::test]
    fn tree_reorder_consumes_modified_and_printable_keys_while_grabbed(cx: &mut TestAppContext) {
        struct Parent(
            gpui::Entity<Tree>,
            std::rc::Rc<std::cell::RefCell<Vec<String>>>,
        );
        impl Render for Parent {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let heard = self.1.clone();
                div().child(self.0.clone()).on_key_down(move |event, _, _| {
                    heard.borrow_mut().push(event.keystroke.key.clone());
                })
            }
        }

        let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (owner, cx) = cx.add_window_view(|_, cx| {
            let tree = cx.new(|cx| {
                Tree::new("Files", model(), TreeOptions::default(), cx).with_reorder(None)
            });
            Parent(tree, heard.clone())
        });
        let view = owner.read_with(cx, |owner, _| owner.0.clone());
        cx.focus(&view);
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(*heard.borrow(), ["z"]);
        heard.borrow_mut().clear();
        cx.simulate_keystrokes("space ctrl-z x escape");
        assert!(heard.borrow().is_empty());
        view.read_with(cx, |tree, _| {
            assert!(tree.reorder.as_ref().unwrap().grabbed().is_none())
        });
    }

    #[gpui::test]
    fn tree_committed_drop_stays_visible_until_owner_applies_saved_rows(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc};

        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    expanded: vec!["root".into()],
                    ..Default::default()
                },
                cx,
            )
            .with_reorder(None)
        });
        let delay = std::time::Duration::from_millis(50);
        let saved = Rc::new(Cell::new(false));
        let owner = saved.clone();
        let drops = Rc::new(Cell::new(0));
        let observed = drops.clone();
        let _subscription = cx.update(|_, app| {
            app.subscribe(&view, move |view, event: &TreeEvent, app| {
                let TreeEvent::Reordered(_) = event else {
                    return;
                };
                observed.set(observed.get() + 1);
                let rows = view
                    .read(app)
                    .model()
                    .visible()
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>();
                let timer = app.background_executor().timer(delay);
                let owner = owner.clone();
                view.update(app, |_, cx| {
                    cx.spawn(async move |tree, cx| {
                        timer.await;
                        tree.update(cx, |tree, cx| tree.set_items(rows, cx).unwrap())
                            .unwrap();
                        owner.set(true);
                    })
                    .detach();
                });
            })
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down space down space");
        let assert_dropped_order = |tree: &Tree| {
            let shown = tree.shown_rows();
            assert_eq!(
                shown
                    .iter()
                    .map(|row| (row.key.as_ref(), row.depth))
                    .collect::<Vec<_>>(),
                [("root", 0), ("beta", 1), ("alpha", 1), ("other", 0)]
            );
            assert!(tree.reorder.as_ref().unwrap().grabbed().is_none());
        };
        cx.run_until_parked();
        assert_eq!(drops.get(), 1);
        assert!(!saved.get());
        view.read_with(cx, |tree, _| assert_dropped_order(tree));
        cx.executor().advance_clock(delay);
        cx.run_until_parked();
        assert!(saved.get());
        assert_eq!(drops.get(), 1);
        view.read_with(cx, |tree, _| assert_dropped_order(tree));
    }

    #[gpui::test]
    fn tree_focus_leaving_grabbed_row_restores_the_original_outline(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    expanded: vec!["root".into()],
                    ..Default::default()
                },
                cx,
            )
            .with_reorder(None)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("down space down");
        cx.update(|window, app| {
            view.update(app, |tree, cx| {
                assert_eq!(tree.shown_rows()[2].key, "alpha");
                tree.reveal(&"other".into(), window, cx);
                assert_eq!(tree.highlighted(), Some(&"other".into()));
                assert!(tree.reorder.as_ref().unwrap().grabbed().is_none());
                assert_eq!(tree.shown_rows()[1].key, "alpha");
            })
        });
    }

    #[gpui::test]
    fn tree_escape_during_pointer_drag_restores_rows_and_ignores_drop(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new("Files", model(), TreeOptions::default(), cx).with_reorder(None)
        });
        let start = cx.debug_bounds("tree-row-1").unwrap().center();
        let end = gpui::point(start.x + px(30.), start.y);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            gpui::point(start.x + px(8.), start.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |tree, _| assert_eq!(tree.shown_rows()[1].depth, 1));
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |tree, _| {
            assert!(tree.reorder.as_ref().unwrap().grabbed().is_none());
            assert_eq!(tree.shown_rows()[1].depth, 0);
            assert!(tree.model().parent(&"other".into()).is_none());
        });
    }

    #[gpui::test]
    fn tree_automatic_activation_tracks_vertical_horizontal_and_typeahead_focus(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    automatic_activation: true,
                    expanded: vec!["root".into()],
                    ..Default::default()
                },
                cx,
            )
        });
        cx.focus(&view);
        for (keys, expected) in [
            ("down", "alpha"),
            ("left", "root"),
            ("right", "alpha"),
            ("O", "other"),
        ] {
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |tree, _| {
                assert_eq!(tree.highlighted(), Some(&expected.into()));
                assert_eq!(tree.selected(), &[expected]);
            });
        }
    }

    #[gpui::test]
    fn tree_navigation_skips_collapsed_children_and_reverses_horizontal_arrows_in_rtl(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                model(),
                TreeOptions {
                    rtl: true,
                    selection: None,
                    ..Default::default()
                },
                cx,
            )
        });
        cx.focus(&view);
        for (keys, expected) in [
            ("down", "other"),
            ("up", "root"),
            ("end", "other"),
            ("home", "root"),
            ("a", "root"),
            ("left down", "alpha"),
            ("right space enter", "root"),
        ] {
            cx.simulate_keystrokes(keys);
            view.read_with(cx, |tree, _| {
                assert_eq!(tree.highlighted(), Some(&expected.into()));
                assert!(tree.selected().is_empty());
            });
        }
    }

    #[gpui::test]
    fn tree_initial_current_row_opens_ancestors_and_is_the_keyboard_stop(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Files",
                TreeModel::new(remote_items(true)).unwrap(),
                TreeOptions {
                    selection: None,
                    ..Default::default()
                },
                cx,
            )
            .with_current("child".into())
        });
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.expanded(), &["remote"]);
            assert_eq!(tree.highlighted(), Some(&"child".into()));
        });
        cx.focus(&view);
        cx.simulate_keystrokes("up");
        view.read_with(cx, |tree, _| {
            assert_eq!(tree.highlighted(), Some(&"remote".into()));
            assert!(tree.selected().is_empty());
        });
    }

    #[gpui::test]
    fn pointer_tree_reorder_uses_row_middles_and_indent_steps(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (view, cx) = cx.add_window_view(|_, cx| {
            let items = [
                ("inbox", None),
                ("projects", None),
                ("projects/site", Some("projects")),
                ("projects/site/copy", Some("projects/site")),
                ("projects/app", Some("projects")),
                ("archive", None),
            ]
            .map(|(key, parent)| TreeItem {
                key: key.into(),
                parent: parent.map(SharedString::from),
                branch: false,
                disabled: false,
                data: key.into(),
            });
            Tree::new(
                "Notes",
                TreeModel::new(items).unwrap(),
                TreeOptions {
                    expanded: vec!["projects".into(), "projects/site".into()],
                    ..Default::default()
                },
                cx,
            )
            .with_reorder(None)
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let changes = changes.clone();
            app.subscribe(&view, move |_, event: &TreeEvent, _| {
                if let TreeEvent::Reordered(change) = event {
                    changes.borrow_mut().push(change.clone());
                }
            })
            .detach();
        });
        let start = cx.debug_bounds("tree-row-5").unwrap().center();
        let copy_middle = cx.debug_bounds("tree-row-3").unwrap().center().y;
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            gpui::point(start.x + px(8.), start.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        let y = copy_middle + px(4.);
        let two_indents = gpui::point(start.x + px(48.), y);
        cx.simulate_mouse_move(two_indents, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |tree, _| {
            let shown = tree.shown_rows();
            let archive = shown.iter().position(|row| row.key == "archive").unwrap();
            assert_eq!(shown[archive - 1].key, "projects/site/copy");
            assert_eq!(shown[archive].depth, 2);
            assert_eq!(shown[archive + 1].key, "projects/app");
        });
        let one_indent = gpui::point(start.x + px(24.), y);
        cx.simulate_mouse_move(one_indent, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |tree, _| {
            let shown = tree.shown_rows();
            let archive = shown.iter().position(|row| row.key == "archive").unwrap();
            assert_eq!(shown[archive - 1].key, "projects/site/copy");
            assert_eq!(shown[archive].depth, 1);
            assert_eq!(shown[archive + 1].key, "projects/app");
        });
        cx.simulate_mouse_up(one_indent, MouseButton::Left, Modifiers::default());
        assert_eq!(
            *changes.borrow(),
            [TreeReordered {
                key: "archive".into(),
                parent: Some("projects".into()),
                index: 1,
                reason: TreeReorderReason::Drag,
            }]
        );
    }

    #[gpui::test]
    fn pointer_drag_indents_and_commits(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new("Files", model(), TreeOptions::default(), cx).with_reorder(None)
        });
        let start = cx.debug_bounds("tree-row-1").unwrap().center();
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        let threshold = gpui::point(start.x + px(8.), start.y);
        cx.simulate_mouse_move(threshold, MouseButton::Left, Modifiers::default());
        let end = gpui::point(start.x + px(30.), start.y);
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |tree, _| {
            assert_eq!(
                tree.model()
                    .parent(&"other".into())
                    .map(|parent| parent.key.clone()),
                Some("root".into())
            );
            assert!(tree.selected().is_empty());
        });
    }

    #[gpui::test]
    fn tree_form_reset_and_agent_actions_follow_current_policy(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Tree::new(
                "Tree",
                model(),
                TreeOptions {
                    selected: vec!["root".into()],
                    check_strategy: Some(CheckStrategy::Independent),
                    ..Default::default()
                },
                cx,
            )
        });
        view.update(cx, |view, cx| {
            view.apply("expand", &["root".into()], cx).unwrap();
            view.apply("setValue", &[serde_json::Value::Null], cx)
                .unwrap();
            view.apply("setChecked", &["root".into()], cx).unwrap();
            view.set_read_only(true, cx);
            assert!(
                view.apply("setChecked", &[serde_json::Value::Null], cx)
                    .is_err()
            );
            assert!(view.apply("press", &["root".into()], cx).is_err());
            view.set_disabled(true, cx);
            assert!(view.apply("collapse", &["root".into()], cx).is_err());
            assert!(view.inspect().actions.is_empty());
            view.reset(cx);
            assert!(view.form_values().is_empty());
            view.set_disabled(false, cx);
            assert_eq!(view.form_values(), [FormValue::Text("root".into())]);
            assert!(view.expanded().is_empty());
            assert!(view.checked().is_empty());
            view.set_read_only(false, cx);
            view.apply("setValue", &[serde_json::Value::Null], cx)
                .unwrap();
        });
    }
}
