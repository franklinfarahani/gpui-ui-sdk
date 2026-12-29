//! Upstream `components/tree/tree.ts`. Compose a `Tree` with `TreeItem` parts.
//! Native focus and data from the shared tree collection replace DOM traversal.

mod binding;
mod deferred_focus;
mod reorder;
pub use crate::lists::{
    ListHighlightDetails, TreeCheckStrategy, TreeCheckedState, TreeCollection, TreeCollectionNode,
    TreeItemData, TreeRow, create_tree_collection, toggle_tree_checked, tree_checked_states,
    tree_data_nodes, tree_from_paths, visible_tree_rows,
};
pub use binding::TreeAgentBinding;

use crate::{
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance, Scope,
        SlotDefinition, create_change, create_controller,
    },
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{AnyElement, App, SharedString, Task, Toggled, Window, accesskit::Role};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::{Rc, Weak},
    time::Duration,
};
use web_time::Instant;

/// The keyboard selection policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeActivation {
    /// Move focus without changing the selection.
    #[default]
    Manual,
    /// In single-select mode, select the newly focused row.
    Automatic,
}

/// Native provenance reported to a tree action.
#[derive(Clone, Debug)]
pub struct TreeActionDetails {
    /// The input that activated the item.
    pub event: Option<InputEvent>,
    /// The input source.
    pub source: crate::kernel::ChangeSource,
}

type Action =
    Rc<dyn Fn(&SharedString, TreeActionDetails, &mut Window, &mut App) -> Option<Task<()>>>;
type Highlight = Rc<dyn Fn(&SharedString, ListHighlightDetails, &mut Window, &mut App)>;

/// A change that can be announced to assistive technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeAnnouncementType {
    /// A branch opened.
    Expanded,
    /// A branch closed.
    Collapsed,
    /// Loading began.
    Loading,
    /// Loading failed.
    LoadFailed,
}

/// A branch's announcement request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeAnnouncement {
    /// What happened to the branch.
    pub r#type: TreeAnnouncementType,
    /// Branch value.
    pub value: SharedString,
    /// Branch label.
    pub label: SharedString,
}

type Announce = Rc<dyn Fn(&TreeAnnouncement) -> Option<SharedString>>;
type LoadChildren =
    Rc<dyn Fn(&SharedString, &mut Window, &mut App) -> Task<Result<(), SharedString>>>;

#[derive(Debug)]
enum ChildLoad {
    Loading { _task: Task<()> },
    Loaded,
    Failed,
}

/// The selection mode of the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeMode {
    /// Selection is unavailable.
    #[doc(alias = "none")]
    None,
    /// Only one row can be selected.
    #[default]
    #[doc(alias = "single")]
    Single,
    /// Each row can toggle independently.
    #[doc(alias = "multiple")]
    Multiple,
}

/// Selected keys, empty for no selection.
pub type TreeValue = Vec<SharedString>;

/// Why an expansion change was requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeExpandedChangeReason {
    /// An application search revealed a retained panel.
    #[doc(alias = "find-in-page")]
    FindInPage,
    /// The row was pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Its indicator was pressed.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// The keyboard moved through a branch.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The application requested the change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Why a selection change was requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeValueChangeReason {
    /// The row was pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// List navigation selected the row.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The application requested the change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Why a checkbox change was requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeCheckedChangeReason {
    /// The checkbox was pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The application requested the change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides the reason and event for controller writes.
pub type TreeChangeOptions<R> = ChangeOptions<R>;
type Callback<R> =
    Rc<dyn Fn(&[SharedString], &mut ChangeDetails<R, InputEvent>, &mut Window, &mut App)>;
type How<R> = EventDetails<R, InputEvent>;

/// Options for a tree root.
#[derive(Clone)]
pub struct TreeOptions {
    /// Nested tree data.
    pub items: Vec<TreeItemData>,
    /// Builds the data from file paths when items are absent.
    pub paths: Vec<SharedString>,
    /// Whether moving focus selects a row.
    pub activation: TreeActivation,
    /// Mirrors horizontal keyboard navigation for right-to-left reading order.
    pub rtl: bool,
    /// Retains children of collapsed groups.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Retain descendants while hidden for application search.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: bool,
    /// Keeps disabled rows in keyboard navigation.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Handles a row action independently of selection.
    #[doc(alias = "onAction")]
    pub on_action: Option<Action>,
    /// Supplies a branch's children before expansion. The owner publishes its updated data.
    #[doc(alias = "loadChildren")]
    pub load_children: Option<LoadChildren>,
    /// Supplies accessible text for loading outcomes and focused expansion
    /// changes on Apple platforms. Return `None` to suppress the announcement.
    pub announcement: Option<Announce>,
    /// Message announced when an action takes more than one second.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: Option<SharedString>,
    /// Allows virtualized rows to scroll into view before they can take focus.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<Highlight>,
    /// Controlled selected keys.
    pub value: Option<TreeValue>,
    /// Initial selected keys.
    #[doc(alias = "defaultValue")]
    pub default_value: TreeValue,
    /// Selection mode.
    pub mode: TreeMode,
    /// Controlled expanded keys.
    pub expanded: Option<Vec<SharedString>>,
    /// Initial expanded keys.
    #[doc(alias = "defaultExpanded")]
    pub default_expanded: Vec<SharedString>,
    /// Disables activation.
    pub disabled: bool,
    /// Allows browsing and expansion without selection, checking or reordering.
    pub read_only: bool,
    /// Allows the tree's checkboxes.
    pub checkable: bool,
    /// Controlled checked keys.
    pub checked: Option<Vec<SharedString>>,
    /// Initial checked keys.
    #[doc(alias = "defaultChecked")]
    pub default_checked: Vec<SharedString>,
    /// Determines how checking cascades.
    #[doc(alias = "checkStrategy")]
    pub check_strategy: TreeCheckStrategy,
    /// Whether pressing a branch also toggles its expansion.
    #[doc(alias = "expandOnPress")]
    pub expand_on_press: bool,
    /// The row representing the current page.
    pub current: Option<SharedString>,
    /// Receives a cancelable value proposal.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Callback<TreeValueChangeReason>>,
    /// Receives a cancelable expansion proposal.
    #[doc(alias = "onExpandedChange")]
    pub on_expanded_change: Option<Callback<TreeExpandedChangeReason>>,
    /// Receives a cancelable check proposal.
    #[doc(alias = "onCheckedChange")]
    pub on_checked_change: Option<Callback<TreeCheckedChangeReason>>,
    /// Controller attached when this root mounts.
    pub controller: Option<TreeController>,
    /// Subtree reorder model. Keep the same model for the lifetime of the mounted tree.
    ///
    /// Supply rows in depth-first order and publish the model's draft and committed
    /// rows in the application's own layout or tree data.
    pub reorder: Option<Rc<RefCell<crate::drag_and_drop::TreeReorder<SharedString>>>>,
    /// Native form submission name. Defaults to the enclosing field's name.
    pub name: Option<SharedString>,
    /// Identifies an associated native form.
    pub form: Option<SharedString>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            paths: Vec::new(),
            activation: TreeActivation::Manual,
            rtl: false,
            keep_mounted: false,
            hidden_until_found: false,
            focusable_when_disabled: true,
            on_action: None,
            load_children: None,
            announcement: None,
            pending_announcement: None,
            on_highlight: None,
            value: None,
            default_value: Vec::new(),
            mode: TreeMode::Single,
            expanded: None,
            default_expanded: Vec::new(),
            disabled: false,
            read_only: false,
            checkable: false,
            checked: None,
            default_checked: Vec::new(),
            check_strategy: TreeCheckStrategy::Leaf,
            expand_on_press: true,
            current: None,
            on_value_change: None,
            on_expanded_change: None,
            on_checked_change: None,
            controller: None,
            reorder: None,
            name: None,
            form: None,
            debug: false,
        }
    }
}

impl std::fmt::Debug for TreeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeOptions")
            .field("items", &self.items)
            .field("mode", &self.mode)
            .field("value", &self.value)
            .field("expanded", &self.expanded)
            .field("checked", &self.checked)
            .finish_non_exhaustive()
    }
}

/// State of the tree root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeState {
    /// Whether the root is disabled.
    pub disabled: bool,
    /// Selection mode.
    pub mode: TreeMode,
    /// Whether checks are enabled.
    pub checkable: bool,
}

/// Props of a row.
#[derive(Clone, Debug, Default)]
pub struct TreeItemProps {
    /// Row identity.
    pub value: SharedString,
    /// Accessible label and typeahead text.
    pub label: Option<SharedString>,
    /// Marks a row as a branch even if it has no children.
    pub branch: bool,
    /// Stops activation.
    pub disabled: bool,
}

/// Custom row props supplied by the adapter.
pub type TreeItemPartProps = ();

/// State of a tree row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeItemState {
    /// One-based nesting depth.
    pub level: usize,
    /// Whether the row can be expanded.
    pub branch: bool,
    /// Whether descendants are visible.
    pub expanded: bool,
    /// Whether the row is selected.
    pub selected: bool,
    /// Whether the row ignores activation.
    pub disabled: bool,
    /// Whether this is the current row.
    pub current: bool,
    /// Checkbox state.
    pub checked: TreeCheckedState,
    /// Whether the row is awaiting controlled expansion.
    pub pending: bool,
    /// Whether children are loading.
    pub loading: bool,
    /// Whether loading children failed.
    pub failed: bool,
}

/// State of an indicator.
pub type TreeIndicatorState = TreeItemState;
/// State of a checkbox.
pub type TreeCheckboxState = TreeItemState;
/// State of a row label.
pub type TreeLabelState = TreeItemState;

/// Options for a branch's group.
#[derive(Clone, Debug, Default)]
pub struct TreeGroupProps {
    /// Keep a collapsed group's children mounted.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: Option<bool>,
    /// Retain descendants while hidden for application search.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: Option<bool>,
    /// Optional native animation for changes in the group's measured height.
    pub motion: Option<crate::motion::PresenceMotion>,
}

/// Group render state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeGroupState {
    /// Whether the branch is expanded.
    pub expanded: bool,
    /// The group's one-based level.
    pub level: usize,
}

/// Internally tracked tree values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeStore {
    value: TreeValue,
    expanded: Vec<SharedString>,
    checked: Vec<SharedString>,
}

#[derive(Clone, Debug)]
struct TreeRange {
    anchor: SharedString,
    base: Vec<SharedString>,
}

#[derive(Debug)]
struct TreeDataCache {
    options: Rc<TreeOptions>,
    collection: Rc<TreeCollection>,
    disabled: HashSet<SharedString>,
}

#[derive(Debug)]
struct ExpandAll {
    interaction: How<TreeExpandedChangeReason>,
    known: HashSet<SharedString>,
}

/// The tree primitive API.
#[derive(Debug)]
pub struct TreeApi {
    context: PrimitiveContext<Self>,
    value: Change<TreeStore, (), TreeValue>,
    expanded: Change<TreeStore, (), Vec<SharedString>>,
    checked: Change<TreeStore, (), Vec<SharedString>>,
    collection: RefCell<Option<TreeDataCache>>,
    parents: RefCell<HashMap<SharedString, Option<SharedString>>>,
    labels: RefCell<HashMap<SharedString, SharedString>>,
    mounted: RefCell<Weak<PrimitiveInstance<TreeApi>>>,
    window: Cell<Option<gpui::AnyWindowHandle>>,
    drag: RefCell<Option<crate::drag_and_drop::DragBinding>>,
    loads: RefCell<HashMap<SharedString, ChildLoad>>,
    actions: RefCell<HashMap<SharedString, Task<()>>>,
    started: Instant,
    typeahead: RefCell<crate::text::Typeahead>,
    range: RefCell<Option<TreeRange>>,
    pending_focus: RefCell<Option<deferred_focus::PendingFocus>>,
    find_opening: RefCell<HashSet<SharedString>>,
    deep_open: RefCell<Vec<(SharedString, HashSet<SharedString>)>>,
    expand_all: RefCell<Option<ExpandAll>>,
}

/// The native tree primitive.
pub type TreePrimitive = TreeApi;

fn check_selection_mode(
    previous: Option<&TreeOptions>,
    options: &TreeOptions,
    warn: impl FnOnce(&str),
) {
    let conflicting = |options: &TreeOptions| options.checkable && options.mode != TreeMode::None;
    if conflicting(options) && !previous.is_some_and(conflicting) {
        warn(
            "Tree items can be checked and selected at the same time. Set TreeMode::None if the checkboxes should be the only selection.",
        );
    }
}

impl Primitive for TreeApi {
    const NAME: &'static str = "tree";
    type Options = TreeOptions;
    type State = TreeStore;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), !o.default_value.is_empty());
        visit(
            "expanded",
            o.expanded.is_some(),
            !o.default_expanded.is_empty(),
        );
        visit(
            "checked",
            o.checked.is_some(),
            !o.default_checked.is_empty(),
        );
    }

    fn state(options: &Self::Options) -> TreeStore {
        let mut expanded = options
            .expanded
            .clone()
            .unwrap_or_else(|| options.default_expanded.clone());
        if options.expanded.is_none()
            && let Some(current) = &options.current
        {
            let data = Self::data(options);
            if let Ok(tree) =
                create_tree_collection(tree_data_nodes(&data).into_iter().map(|(node, _)| node))
            {
                for ancestor in tree.ancestors(current) {
                    if !expanded.contains(&ancestor) {
                        expanded.push(ancestor);
                    }
                }
            }
        }
        TreeStore {
            value: options
                .value
                .clone()
                .unwrap_or_else(|| options.default_value.clone()),
            expanded,
            checked: options
                .checked
                .clone()
                .unwrap_or_else(|| options.default_checked.clone()),
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        check_selection_mode(None, &context.options(), |message| {
            crate::kernel::warn(message, Some(("Tree", Some(context.id()))));
        });
        let api = Self {
            context: context.clone(),
            value: create_change(
                context.store().clone(),
                (),
                |s| &s.value,
                |s, v| s.value = v,
            ),
            expanded: create_change(
                context.store().clone(),
                (),
                |s| &s.expanded,
                |s, v| s.expanded = v,
            ),
            collection: RefCell::default(),
            parents: RefCell::default(),
            labels: RefCell::default(),
            mounted: RefCell::default(),
            window: Cell::default(),
            drag: RefCell::default(),
            loads: RefCell::default(),
            actions: RefCell::default(),
            started: Instant::now(),
            typeahead: RefCell::default(),
            range: RefCell::default(),
            pending_focus: RefCell::default(),
            find_opening: RefCell::default(),
            deep_open: RefCell::default(),
            expand_all: RefCell::default(),
            checked: create_change(
                context.store().clone(),
                (),
                |s| &s.checked,
                |s, v| s.checked = v,
            ),
        };
        api.sync(&context.options(), context);
        api
    }

    fn sync(&self, previous: &Self::Options, context: &PrimitiveContext<Self>) {
        let options = context.options();
        check_selection_mode(Some(previous), &options, |message| {
            crate::kernel::warn(message, Some(("Tree", Some(context.id()))));
        });
        self.value.sync(options.value.clone());
        let before = self.expanded.get();
        let proposal_source = self.expanded.sync(options.expanded.clone());
        if proposal_source.is_none() && before != self.expanded.get() {
            self.find_opening.borrow_mut().clear();
        }
        self.checked.sync(options.checked.clone());
        if options.disabled || options.read_only {
            self.cancel_reorder();
        }
    }

    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
}

impl TreeApi {
    /// Opens a branch and preserves other expanded branches.
    pub fn expand(
        &self,
        key: SharedString,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.is_branch(&key) {
            return false;
        }
        self.set_branch(key, true, how, window, cx)
    }

    /// Closes a branch.
    pub fn collapse(
        &self,
        key: SharedString,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_branch(key, false, how, window, cx)
    }

    /// Switches a branch's expansion state.
    pub fn toggle(
        &self,
        key: SharedString,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_expanded(&key) {
            self.collapse(key, how, window, cx)
        } else {
            self.expand(key, how, window, cx)
        }
    }

    /// Opens every branch.
    #[doc(alias = "expandAll")]
    pub fn expand_all(
        &self,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let branches = self.branches();
        self.expand_all.replace(Some(ExpandAll {
            interaction: how.clone(),
            known: branches.iter().cloned().collect(),
        }));
        let mut next = self.get_expanded();
        for branch in branches {
            if !next.contains(&branch) {
                next.push(branch);
            }
        }
        self.set_expanded(next, how, window, cx)
    }

    /// Closes every branch.
    #[doc(alias = "collapseAll")]
    pub fn collapse_all(
        &self,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.expand_all.take();
        self.deep_open.borrow_mut().clear();
        self.set_expanded(Vec::new(), how, window, cx)
    }

    /// Opens a row's ancestors and focuses it once mounted.
    pub fn reveal(&self, key: &SharedString, window: &mut Window, cx: &mut App) {
        self.pending_focus.take();
        if self.context.options().disabled || !self.collection().has(key) {
            return;
        }
        let origin = window.focused(cx);
        let current = self.get_expanded();
        let mut expanded = current.clone();
        for ancestor in self.ancestors(key) {
            if !expanded.contains(&ancestor) {
                expanded.push(ancestor);
            }
        }
        if expanded != current
            && !self.set_expanded(
                expanded,
                interaction(
                    ChangeOptions::default(),
                    TreeExpandedChangeReason::Imperative,
                ),
                window,
                cx,
            )
        {
            return;
        }
        self.focus_or_defer(key, origin, window, cx);
    }

    fn is_branch(&self, key: &SharedString) -> bool {
        self.collection().is_branch(key)
    }
    fn ancestors(&self, key: &SharedString) -> Vec<SharedString> {
        self.collection().ancestors(key)
    }
    fn branches(&self) -> Vec<SharedString> {
        let tree = self.collection();
        let can_load = self.context.options().load_children.is_some();
        let loads = self.loads.borrow();
        tree.keys()
            .into_iter()
            .filter(|key| {
                tree.is_branch(key)
                    && (!can_load
                        || !tree.children(Some(key)).is_empty()
                        || matches!(loads.get(key), Some(ChildLoad::Loaded)))
            })
            .collect()
    }

    /// Native tree slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(TreePart::slot())
            .slot(TreeItemPart::slot())
            .slot(TreeGroupPart::slot())
            .slot(TreeIndicatorPart::slot())
            .slot(TreeLabelPart::slot())
            .slot(TreeCheckboxPart::slot())
    }

    /// Identity of this tree.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    fn data(options: &TreeOptions) -> std::borrow::Cow<'_, [TreeItemData]> {
        if options.items.is_empty() && !options.paths.is_empty() {
            std::borrow::Cow::Owned(crate::lists::tree_from_paths(
                options.paths.iter().map(AsRef::as_ref),
            ))
        } else {
            std::borrow::Cow::Borrowed(&options.items)
        }
    }

    fn collection(&self) -> Rc<TreeCollection> {
        let options = self.context.options();
        if options.items.is_empty() && options.paths.is_empty() {
            let parents = self.parents.borrow();
            let rows = self.context.parts().all("item");
            let nodes = rows.into_iter().filter_map(|row| {
                let props = row.props::<TreeItemProps>()?;
                let parent = parents.get(row.key()).cloned().flatten();
                Some(TreeCollectionNode {
                    key: row.key().clone(),
                    parent,
                    branch: props.branch,
                })
            });
            return Rc::new(create_tree_collection(nodes).unwrap_or_else(|_| {
                create_tree_collection([]).expect("empty topology is acyclic")
            }));
        }
        if let Some(cache) = self.collection.borrow().as_ref()
            && Rc::ptr_eq(&cache.options, &options)
        {
            return cache.collection.clone();
        }
        let data = Self::data(&options);
        let nodes = tree_data_nodes(&data);
        let disabled = nodes
            .iter()
            .filter(|(_, item)| item.disabled)
            .map(|(node, _)| node.key.clone())
            .collect();
        let collection = create_tree_collection(nodes.into_iter().map(|(node, _)| node))
            .unwrap_or_else(|_| create_tree_collection([]).expect("empty topology is acyclic"));
        let collection = Rc::new(collection);
        self.collection.replace(Some(TreeDataCache {
            options,
            collection: collection.clone(),
            disabled,
        }));
        collection
    }

    /// Visible keys in keyboard navigation order.
    #[must_use]
    pub fn roving(&self) -> Rc<[SharedString]> {
        let rows = self.collection().visible(&self.get_expanded());
        if self.context.options().focusable_when_disabled {
            rows
        } else {
            rows.iter()
                .filter(|key| self.selectable(key))
                .cloned()
                .collect()
        }
    }

    /// This primitive's option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        let mut schema = crate::kernel::PropSchema::default();
        for key in [
            "items",
            "paths",
            "value",
            "defaultValue",
            "expanded",
            "defaultExpanded",
            "checked",
            "defaultChecked",
            "controller",
        ] {
            schema = schema.with(key, Value);
        }
        for key in [
            "disabled",
            "checkable",
            "expandOnPress",
            "keepMounted",
            "hiddenUntilFound",
            "focusableWhenDisabled",
            "debug",
        ] {
            schema = schema.with(key, Boolean);
        }
        for key in ["mode", "checkStrategy", "activation", "current"] {
            schema = schema.with(key, String);
        }
        for key in [
            "onValueChange",
            "onExpandedChange",
            "onCheckedChange",
            "onAction",
            "onHighlight",
            "loadChildren",
            "announcement",
        ] {
            schema = schema.with(key, Callback);
        }
        schema
    }

    /// Gets the check state of a row.
    #[must_use]
    #[doc(alias = "checkedState")]
    pub fn checked_state(&self, value: &SharedString) -> TreeCheckedState {
        tree_checked_states(
            &self.collection(),
            &self.checked.get(),
            self.context.options().check_strategy,
        )(value)
    }

    /// Checks whether a branch is expanded.
    #[must_use]
    #[doc(alias = "isExpanded")]
    pub fn is_expanded(&self, value: &SharedString) -> bool {
        self.expanded.get().contains(value)
    }

    /// Focuses a mounted row or the first visible mounted row.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        let parts = self.context.parts();
        let options = self.context.options();
        let visible = self.roving();
        let row = match value {
            Some(value) => parts
                .get("item", value)
                .filter(|row| visible.contains(row.key())),
            None => options
                .current
                .iter()
                .chain(self.get_value().iter())
                .find(|key| visible.contains(key))
                .and_then(|key| parts.get("item", key))
                .or_else(|| visible.iter().find_map(|key| parts.get("item", key))),
        };
        if let Some(row) = row {
            self.cancel_keyboard_reorder_away_from(row.key());
            row.focus().focus(window, cx);
        }
    }

    fn selectable(&self, key: &SharedString) -> bool {
        !self.context.options().disabled
            && !self
                .collection
                .borrow()
                .as_ref()
                .is_some_and(|cache| cache.disabled.contains(key))
            && !self
                .context
                .props::<TreeItemProps>("item", key)
                .is_some_and(|props| props.disabled)
    }

    fn extend_selection(
        &self,
        rows: &[SharedString],
        from: &SharedString,
        target: &SharedString,
        how: How<TreeValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let range = {
            let mut tracking = self.range.borrow_mut();
            if tracking
                .as_ref()
                .is_some_and(|range| !rows.contains(&range.anchor))
            {
                tracking.take();
            }
            tracking
                .get_or_insert_with(|| TreeRange {
                    anchor: from.clone(),
                    base: self.get_value(),
                })
                .clone()
        };
        let next =
            crate::selection::range_selection(rows, &range.anchor, target, &range.base, |key| {
                self.selectable(key)
            });
        self.set_value(next, how, window, cx);
    }

    fn row_state(&self, props: &TreeItemProps) -> TreeItemState {
        let collection = self.collection();
        let options = self.context.options();
        let checked = tree_checked_states(&collection, &self.checked.get(), options.check_strategy);
        let disabled = self
            .collection
            .borrow()
            .as_ref()
            .is_some_and(|cache| cache.disabled.contains(&props.value));
        TreeItemState {
            level: collection.level(&props.value).max(1),
            branch: props.branch || collection.is_branch(&props.value),
            expanded: self.is_expanded(&props.value),
            selected: self.value.get().contains(&props.value),
            disabled: options.disabled || props.disabled || disabled,
            current: options.current.as_ref() == Some(&props.value),
            checked: if options.checkable {
                checked(&props.value)
            } else {
                TreeCheckedState::Unchecked
            },
            pending: self.actions.borrow().contains_key(&props.value),
            loading: matches!(
                self.loads.borrow().get(&props.value),
                Some(ChildLoad::Loading { .. })
            ),
            failed: matches!(
                self.loads.borrow().get(&props.value),
                Some(ChildLoad::Failed)
            ),
        }
    }

    fn arrow(
        &self,
        key: &SharedString,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let modifiers = event.keystroke.modifiers;
        let options = self.context.options();
        let command = modifiers.control || modifiers.platform;
        let stroke = event.keystroke.key.as_str();
        if command && (stroke != "a" || options.mode != TreeMode::Multiple) {
            return;
        }
        let tree = self.collection();
        let rows = self.roving();
        let index = rows.iter().position(|row| row == key);
        let how = EventDetails {
            reason: TreeExpandedChangeReason::ListNavigation,
            event: Some(InputEvent::Key(event.clone())),
            source: crate::kernel::ChangeSource::Keyboard,
        };
        if command && stroke == "a" {
            let current = self.get_value();
            let selectable: Vec<_> = rows
                .iter()
                .filter(|key| self.selectable(key))
                .cloned()
                .collect();
            let all = selectable.iter().all(|key| current.contains(key));
            let mut next = current;
            if all {
                next.retain(|key| !selectable.contains(key));
            } else {
                let added: Vec<_> = selectable
                    .into_iter()
                    .filter(|key| !next.contains(key))
                    .collect();
                next.extend(added);
            }
            self.set_value(
                next,
                EventDetails {
                    reason: TreeValueChangeReason::ListNavigation,
                    event: Some(InputEvent::Key(event.clone())),
                    source: crate::kernel::ChangeSource::Keyboard,
                },
                window,
                cx,
            );
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        let stroke = match (options.rtl, event.keystroke.key.as_str()) {
            (true, "left") => "right",
            (true, "right") => "left",
            (_, key) => key,
        };
        if options.disabled {
            self.pending_focus.take();
            return;
        }
        if modifiers.alt {
            if matches!(stroke, "left" | "right") && tree.is_branch(key) && self.selectable(key) {
                self.set_branch_deep(key, stroke == "right", how, window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        if crate::printable_key(&event.keystroke) == Some('*') {
            let parent = tree.parent(key);
            let mut expanded = self.get_expanded();
            for sibling in tree.children(parent) {
                if tree.is_branch(&sibling)
                    && self.selectable(&sibling)
                    && !expanded.contains(&sibling)
                {
                    expanded.push(sibling);
                }
            }
            self.set_expanded(expanded, how, window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if matches!(stroke, "down" | "up" | "home" | "end" | "left" | "right") {
            self.pending_focus.take();
        }
        let target = match stroke {
            "down" => index.and_then(|index| rows.get(index + 1)).cloned(),
            "up" => index
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| rows.get(index))
                .cloned(),
            "home" => rows.first().cloned(),
            "end" => rows.last().cloned(),
            "right" if tree.is_branch(key) => {
                let loading = matches!(
                    self.loads.borrow().get(key),
                    Some(ChildLoad::Loading { .. })
                );
                if self.is_expanded(key) || loading {
                    let next = tree
                        .children(Some(key))
                        .into_iter()
                        .find(|child| options.focusable_when_disabled || self.selectable(child));
                    if next.is_none() || loading {
                        self.wait_for_child(key, event, window, cx);
                        None
                    } else {
                        next
                    }
                } else {
                    self.set_branch(key.clone(), true, how, window, cx);
                    None
                }
            }
            "left" if self.is_expanded(key) => {
                self.set_branch(key.clone(), false, how, window, cx);
                None
            }
            "left" => std::iter::successors(tree.parent(key), |key| tree.parent(key))
                .find(|parent| rows.contains(parent))
                .cloned(),
            "space"
                if options.checkable && !self.typeahead.borrow().active(self.started.elapsed()) =>
            {
                let props = self.context.props::<TreeItemProps>("item", key);
                if props
                    .as_ref()
                    .is_some_and(|props| !self.row_state(props).disabled)
                    && !event.is_held
                {
                    let next = toggle_tree_checked(
                        &tree,
                        &self.checked.get(),
                        key,
                        options.check_strategy,
                        Some(&|key| self.selectable(key)),
                    );
                    self.set_checked(
                        next,
                        EventDetails {
                            reason: TreeCheckedChangeReason::ItemPress,
                            event: Some(InputEvent::Key(event.clone())),
                            source: crate::kernel::ChangeSource::Keyboard,
                        },
                        window,
                        cx,
                    );
                }
                None
            }
            _ if crate::text::is_typeahead_key(event) => {
                let Some(character) = crate::printable_key(&event.keystroke) else {
                    return;
                };
                let data = Self::data(&options);
                let labels: HashMap<_, _> = tree_data_nodes(&data)
                    .into_iter()
                    .map(|(node, data)| (node.key, &data.label))
                    .collect();
                let labels: Vec<_> = rows
                    .iter()
                    .map(|key| {
                        labels
                            .get(key)
                            .map(|label| (*label).clone())
                            .or_else(|| {
                                self.context
                                    .props::<TreeItemProps>("item", key)
                                    .and_then(|props| props.label.clone())
                            })
                            .or_else(|| {
                                self.labels
                                    .borrow()
                                    .get(key)
                                    .map(|text| crate::text::visible_label(text).into())
                            })
                            .unwrap_or_else(|| key.clone())
                    })
                    .collect();
                let Some(found) = self.typeahead.borrow_mut().search(
                    &labels,
                    index,
                    character,
                    self.started.elapsed(),
                ) else {
                    return;
                };
                rows.get(found).cloned()
            }
            _ => return,
        };
        window.prevent_default();
        cx.stop_propagation();
        if let Some(target) = target {
            self.navigate_to(key, target, event.clone(), window, cx);
        }
    }

    fn announce(&self, key: &SharedString, kind: TreeAnnouncementType, cx: &mut App) {
        let options = self.context.options();
        let label = if let Some(part) = self.context.element("label", Some(key)) {
            let text = self
                .labels
                .borrow()
                .get(key)
                .map_or_else(String::new, |text| crate::text::visible_label(text));
            if text.is_empty() {
                part.explicit_label.borrow().clone().unwrap_or_default()
            } else {
                text.into()
            }
        } else {
            self.context
                .props::<TreeItemProps>("item", key)
                .and_then(|props| props.label.clone())
                .or_else(|| {
                    tree_data_nodes(&Self::data(&options))
                        .into_iter()
                        .find(|(node, _)| &node.key == key)
                        .map(|(_, data)| data.label.clone())
                })
                .unwrap_or_else(|| key.clone())
        };
        let message = if let Some(announce) = &options.announcement {
            announce(&TreeAnnouncement {
                r#type: kind,
                value: key.clone(),
                label: label.clone(),
            })
        } else {
            match kind {
                TreeAnnouncementType::Loading => Some("Loading".into()),
                TreeAnnouncementType::LoadFailed => Some(format!("Couldn't load {label}.").into()),
                TreeAnnouncementType::Expanded => Some("Expanded".into()),
                TreeAnnouncementType::Collapsed => Some("Collapsed".into()),
            }
        };
        if let Some(message) = message {
            crate::platform::announce(
                message,
                crate::platform::AnnounceOptions {
                    window: self.window.get(),
                    ..Default::default()
                },
                cx,
            );
        }
    }

    fn set_branch_deep(
        &self,
        key: &SharedString,
        open: bool,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = self.context.options();
        let tree = self.collection();
        let descendants = tree.descendants(key);
        if !open {
            self.deep_open
                .borrow_mut()
                .retain(|(branch, _)| branch != key && !descendants.contains(branch));
            for branch in std::iter::once(key).chain(descendants.iter()) {
                self.cancel_child_step(branch);
                if matches!(
                    self.loads.borrow().get(branch),
                    Some(ChildLoad::Loading { .. })
                ) {
                    self.loads.borrow_mut().remove(branch);
                }
            }
            let mut expanded = self.get_expanded();
            expanded.retain(|branch| branch != key && !descendants.contains(branch));
            self.set_expanded(expanded, how, window, cx);
            self.context.notify(cx);
            return;
        }
        let changed = if descendants.is_empty() && !self.is_expanded(key) {
            self.set_branch(key.clone(), true, how, window, cx)
        } else {
            let current = self.get_expanded();
            let mut expanded = current.clone();
            for branch in std::iter::once(key).chain(descendants.iter()) {
                if tree.is_branch(branch)
                    && self.selectable(branch)
                    && !expanded.contains(branch)
                    && (options.load_children.is_none() || !tree.children(Some(branch)).is_empty())
                {
                    expanded.push(branch.clone());
                }
            }
            current == expanded || self.set_expanded(expanded, how, window, cx)
        };
        if changed && options.expanded.is_none() {
            let mut pending = self.deep_open.borrow_mut();
            pending.retain(|(root, _)| root != key);
            let known = descendants
                .into_iter()
                .filter(|branch| tree.is_branch(branch) && !tree.children(Some(branch)).is_empty())
                .collect();
            pending.push((key.clone(), known));
        }
    }

    fn reconcile_deep_expansion(&self, window: &mut Window, cx: &mut App) {
        if self.context.options().expanded.is_some() {
            self.deep_open.borrow_mut().clear();
        }
        let tree = self.collection();
        let current = self.get_expanded();
        let mut expanded = current.clone();
        {
            let mut pending = self.deep_open.borrow_mut();
            pending.retain(|(root, _)| tree.is_branch(root));
            for (root, known) in pending.iter_mut() {
                if !current.contains(root) {
                    continue;
                }
                let mut branches = HashSet::new();
                for branch in tree.descendants(root) {
                    if tree.is_branch(&branch) && !tree.children(Some(&branch)).is_empty() {
                        if !known.contains(&branch)
                            && self.selectable(&branch)
                            && !expanded.contains(&branch)
                        {
                            expanded.push(branch.clone());
                        }
                        branches.insert(branch);
                    }
                }
                *known = branches;
            }
        }
        let interaction = self.expand_all.borrow_mut().as_mut().map(|all| {
            let branches = self.branches();
            for key in &branches {
                if !all.known.contains(key) && !expanded.contains(key) {
                    expanded.push(key.clone());
                }
            }
            all.known = branches.into_iter().collect();
            all.interaction.clone()
        });
        if current != expanded {
            self.set_expanded(
                expanded,
                interaction.unwrap_or_else(|| {
                    self::interaction(
                        ChangeOptions::default(),
                        TreeExpandedChangeReason::Imperative,
                    )
                }),
                window,
                cx,
            );
        }
    }

    fn start_load(
        &self,
        key: SharedString,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        let Some(loader) = &options.load_children else {
            return false;
        };
        let weak = self.mounted.borrow().clone();
        if weak.strong_count() == 0 {
            return false;
        }
        let request = loader(&key, window, cx);
        let branch = key.clone();
        let task = window.spawn(cx, async move |cx| {
            let result = request.await;
            let Some(tree) = weak.upgrade() else {
                return;
            };
            let _ = cx.update(|window, cx| {
                let mut loads = tree.loads.borrow_mut();
                let previous = loads.insert(
                    branch.clone(),
                    if result.is_ok() {
                        ChildLoad::Loaded
                    } else {
                        ChildLoad::Failed
                    },
                );
                drop(loads);
                if result.is_ok() {
                    let mut expanded = tree.get_expanded();
                    expanded.push(branch);
                    tree.set_expanded(expanded, how, window, cx);
                } else {
                    tree.cancel_child_step(&branch);
                    tree.announce(&branch, TreeAnnouncementType::LoadFailed, cx);
                }
                tree.context.notify(cx);
                drop(previous);
            });
        });
        self.loads
            .borrow_mut()
            .insert(key.clone(), ChildLoad::Loading { _task: task });
        self.announce(&key, TreeAnnouncementType::Loading, cx);
        self.context.notify(cx);
        true
    }

    fn pending_action(&self, key: SharedString, task: Task<()>, window: &mut Window, cx: &mut App) {
        let weak = self.mounted.borrow().clone();
        let notify = weak.clone();
        let pending_key = key.clone();
        let timer = cx.background_executor().timer(Duration::from_secs(1));
        let timer = window.spawn(cx, async move |cx| {
            timer.await;
            let Some(tree) = notify.upgrade() else {
                return;
            };
            let _ = cx.update(|window, cx| {
                if tree.actions.borrow().contains_key(&pending_key) {
                    let text = tree
                        .context
                        .options()
                        .pending_announcement
                        .clone()
                        .unwrap_or_else(|| "Loading".into());
                    crate::platform::announce(
                        text,
                        crate::platform::AnnounceOptions {
                            window: Some(window.window_handle()),
                            ..Default::default()
                        },
                        cx,
                    );
                }
            });
        });
        let completed_key = key.clone();
        let pending = window.spawn(cx, async move |cx| {
            task.await;
            drop(timer);
            if let Some(tree) = weak.upgrade() {
                let _ = cx.update(|_, cx| {
                    let completed = tree.actions.borrow_mut().remove(&completed_key);
                    tree.context.notify(cx);
                    drop(completed);
                });
            }
        });
        self.actions.borrow_mut().insert(key, pending);
        self.context.notify(cx);
    }

    fn set_branch(
        &self,
        key: SharedString,
        expanded: bool,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.context.options().disabled {
            return false;
        }
        if !expanded {
            self.deep_open
                .borrow_mut()
                .retain(|(branch, _)| branch != &key);
            self.cancel_child_step(&key);
        }
        if matches!(
            self.loads.borrow().get(&key),
            Some(ChildLoad::Loading { .. })
        ) {
            self.loads.borrow_mut().remove(&key);
            self.cancel_child_step(&key);
            self.context.notify(cx);
            return true;
        }
        if expanded
            && self.collection().children(Some(&key)).is_empty()
            && !matches!(self.loads.borrow().get(&key), Some(ChildLoad::Loaded))
            && self.start_load(key.clone(), how.clone(), window, cx)
        {
            return true;
        }
        let mut value = self.expanded.get();
        if expanded && !value.contains(&key) {
            value.push(key.clone());
        } else if !expanded {
            value.retain(|entry| *entry != key);
        }
        let accepted = self.set_expanded(value, how, window, cx);
        if accepted
            && crate::platform::is_apple(cx)
            && self
                .context
                .element("item", Some(&key))
                .is_some_and(|item| item.focus().is_focused(window))
        {
            self.announce(
                &key,
                if expanded {
                    TreeAnnouncementType::Expanded
                } else {
                    TreeAnnouncementType::Collapsed
                },
                cx,
            );
        }
        accepted
    }

    fn activate(
        &self,
        props: &TreeItemProps,
        press: crate::kernel::Press<'_>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.pending_focus.take();
        let state = self.row_state(props);
        if state.disabled || !self.roving().contains(&props.value) {
            return;
        }
        let options = self.context.options();
        if press.event.is_some_and(|event| {
            matches!(event, gpui::ClickEvent::Keyboard(click)
                if options.reorder.is_some()
                    || (options.checkable && click.button == gpui::KeyboardButton::Space))
        }) {
            return;
        }
        let event = press.event.cloned().map(InputEvent::Click);
        let key = props.value.clone();
        let previous = self.get_value();
        if options.mode == TreeMode::Multiple
            && press.event.is_some_and(|event| event.modifiers().shift)
        {
            let from = previous.last().unwrap_or(&key);
            self.extend_selection(
                &self.roving(),
                from,
                &key,
                EventDetails {
                    reason: TreeValueChangeReason::ItemPress,
                    event,
                    source: press.source,
                },
                window,
                cx,
            );
            return;
        }
        self.range.take();
        match options.mode {
            TreeMode::None => {}
            TreeMode::Single => {
                self.set_value(
                    vec![key.clone()],
                    EventDetails {
                        reason: TreeValueChangeReason::ItemPress,
                        event: event.clone(),
                        source: press.source,
                    },
                    window,
                    cx,
                );
            }
            TreeMode::Multiple => {
                let mut next = self.value.get();
                if state.selected {
                    next.retain(|selected| selected != &key);
                } else {
                    next.push(key.clone());
                }
                self.set_value(
                    next,
                    EventDetails {
                        reason: TreeValueChangeReason::ItemPress,
                        event: event.clone(),
                        source: press.source,
                    },
                    window,
                    cx,
                );
            }
        }
        if state.branch && options.expand_on_press {
            self.set_branch(
                key.clone(),
                !state.expanded,
                EventDetails {
                    reason: TreeExpandedChangeReason::ItemPress,
                    event: event.clone(),
                    source: press.source,
                },
                window,
                cx,
            );
        }
        if !options.read_only
            && let Some(action) = &options.on_action
            && !state.pending
            && let Some(task) = action(
                &key,
                TreeActionDetails {
                    event,
                    source: press.source,
                },
                window,
                cx,
            )
        {
            self.pending_action(key, task, window, cx);
        }
    }

    /// Returns the current selection.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.value.get()
    }

    /// Proposes a new selection.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Vec<SharedString>,
        how: How<TreeValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if options.disabled || options.read_only {
            return false;
        }
        let accepted = self.value.request(value, how, |value, details| {
            if let Some(callback) = &options.on_value_change {
                callback(value, details, window, cx);
            }
        });
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }

    /// Returns the current expansion.
    #[must_use]
    #[doc(alias = "getExpanded")]
    pub fn get_expanded(&self) -> Vec<SharedString> {
        self.expanded.get()
    }

    /// Proposes a new expansion.
    #[doc(alias = "setExpanded")]
    pub fn set_expanded(
        &self,
        mut value: Vec<SharedString>,
        how: How<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if options.disabled {
            return false;
        }
        let mut seen = HashSet::new();
        value.retain(|key| seen.insert(key.clone()));
        let opening = if how.reason == TreeExpandedChangeReason::FindInPage {
            let previous = self.expanded.get();
            value
                .iter()
                .filter(|key| !previous.contains(key))
                .cloned()
                .collect()
        } else {
            HashSet::new()
        };
        let accepted = self.expanded.request_with_effect(
            value,
            how,
            |value, details| {
                if let Some(callback) = &options.on_expanded_change {
                    callback(value, details, window, cx);
                }
            },
            || {
                self.find_opening.replace(opening);
            },
        );
        if accepted {
            self.repair_collapsed_focus(window, cx);
            self.context.notify(cx);
        }
        accepted
    }

    /// Returns the current check.
    #[must_use]
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> Vec<SharedString> {
        self.checked.get()
    }

    /// Proposes a new check.
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        value: Vec<SharedString>,
        how: How<TreeCheckedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if options.disabled || options.read_only {
            return false;
        }
        let accepted = self.checked.request(value, how, |value, details| {
            if let Some(callback) = &options.on_checked_change {
                callback(value, details, window, cx);
            }
        });
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }
}

type Part<Props> = PartContext<TreeApi, Props>;

/// Implementation of the tree root.
#[derive(Debug)]
pub struct TreePart;
impl PartSpec for TreePart {
    type Primitive = TreeApi;
    type Props = ();
    type State = TreeState;

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let drag = mount.context().instance.drag.borrow().clone();
        if let Some(drag) = drag {
            mount
                .style(|element| drag.keyboard(element))
                .build(window, cx)
        } else {
            mount.build(window, cx)
        }
    }

    fn slot() -> SlotDefinition<TreeApi, (), TreeState> {
        SlotDefinition::new("root", |_, part: &Part<()>| {
            let options = part.instance.context.options();
            TreeState {
                disabled: options.disabled,
                mode: options.mode,
                checkable: options.checkable,
            }
        })
        .role(Role::Tree)
        .attrs(|_, part| Attrs {
            disabled: part.instance.context.options().disabled,
            ..Default::default()
        })
        // TreeItemPart handles keydown on the focused item.
        .keys(&[])
    }
}
impl RootPart for TreePart {
    fn extra(instance: &Rc<PrimitiveInstance<TreeApi>>) -> Option<AnyElement> {
        use gpui::IntoElement as _;

        Some(
            instance
                .drag
                .borrow()
                .as_ref()?
                .listener()
                .into_any_element(),
        )
    }

    fn prepare(options: &mut TreeOptions, scope: &Scope) {
        let field = crate::field::Around::find(scope, options.form.as_ref(), None).props();
        options.disabled |= field.disabled;
        if options.name.is_none() {
            options.name = field.name;
        }
    }

    fn rendered(
        instance: &Rc<PrimitiveInstance<TreeApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        instance.mounted.replace(Rc::downgrade(instance));
        instance.window.set(Some(window.window_handle()));
        let options = instance.context.options();
        crate::field::Around::find(scope, options.form.as_ref(), None).join(instance.clone());
        instance.repair_collapsed_focus(window, cx);
        if instance.pending_focus.borrow().is_some()
            || !instance.deep_open.borrow().is_empty()
            || instance.expand_all.borrow().is_some()
        {
            let weak = Rc::downgrade(instance);
            window.defer(cx, move |window, cx| {
                if let Some(tree) = weak.upgrade() {
                    tree.reconcile_deep_expansion(window, cx);
                    tree.finish_pending_focus(window, cx);
                }
            });
        }
    }
}

/// An unstyled tree root.
pub type Tree = Root<TreePart>;

impl Tree {
    /// Creates a root with custom options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: TreeOptions) -> Self {
        Self::make(options)
    }

    /// Creates an empty tree root.
    #[track_caller]
    #[must_use]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    pub fn new() -> Self {
        Self::make(TreeOptions::default())
    }
}

/// Implementation of a tree row.
#[derive(Debug)]
pub struct TreeItemPart;
impl PartSpec for TreeItemPart {
    type Primitive = TreeApi;
    type Props = TreeItemProps;
    type State = TreeItemState;

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        use gpui::StatefulInteractiveElement as _;

        let part = mount.context();
        let level = part.instance.collection().level(&part.props.value).max(1);
        mount.style(|item| item.aria_level(level)).build(window, cx)
    }

    fn provide(part: &Part<TreeItemProps>) -> Scope {
        part.around.clone().with(part.props.clone())
    }

    fn bind(part: &Part<TreeItemProps>, _: SharedString, _: &mut Window, _: &mut App) {
        let parent = part
            .around
            .find::<TreeItemProps>()
            .map(|props| props.value.clone());
        part.instance
            .parents
            .borrow_mut()
            .insert(part.props.value.clone(), parent);
    }

    fn slot() -> SlotDefinition<TreeApi, TreeItemProps, TreeItemState> {
        SlotDefinition::new("item", |_, part: &Part<TreeItemProps>| {
            part.instance.row_state(&part.props)
        })
        .key(|props| props.value.clone())
        .role(Role::TreeItem)
        .focusable(|_, part| {
            let selected = part.instance.get_value();
            let tree = part.instance.collection();
            let rows = tree.visible(&part.instance.get_expanded());
            let options = part.instance.context.options();
            let focusable = |key: &&SharedString| {
                options.focusable_when_disabled || part.instance.selectable(key)
            };
            let stop = options
                .current
                .iter()
                .chain(selected.iter())
                .find(|key| rows.contains(key) && focusable(key))
                .or_else(|| rows.iter().find(focusable));
            if !rows.contains(&part.props.value)
                || (part.instance.row_state(&part.props).disabled
                    && !options.focusable_when_disabled)
            {
                Focusable::No
            } else if stop == Some(&part.props.value) {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|_, part| {
            let row = part.instance.row_state(&part.props);
            let position = part.instance.collection().position(&part.props.value);
            Attrs {
                label: part.props.label.clone().or_else(|| {
                    part.instance
                        .labels
                        .borrow()
                        .get(&part.props.value)
                        .cloned()
                }),
                disabled: row.disabled,
                toggled: part
                    .instance
                    .context
                    .options()
                    .checkable
                    .then_some(match row.checked {
                        TreeCheckedState::Checked => Toggled::True,
                        TreeCheckedState::Unchecked => Toggled::False,
                        TreeCheckedState::Indeterminate => Toggled::Mixed,
                    }),
                selected: (part.instance.context.options().mode != TreeMode::None)
                    .then_some(row.selected),
                current: row.current.then_some(gpui::accesskit::AriaCurrent::Page),
                expanded: row.branch.then_some(row.expanded),
                position_in_set: (position.index > 0).then_some(position.index),
                size_of_set: (position.size > 0).then_some(position.size),
                ..Attrs::default()
            }
        })
        .bind_native(reorder::bind_row)
        .on_mouse_down(reorder::start_drag)
        .press(|part, press, window, cx| part.instance.activate(&part.props, press, window, cx))
        .on_key_down(|part, event, window, cx| {
            if reorder::keydown(part, event, window, cx)
                == crate::drag_and_drop::MoveKeyResult::Unhandled
            {
                part.instance.arrow(&part.props.value, event, window, cx);
            }
        })
    }
}

/// Pressable tree row.
pub type TreeItem = PartElement<TreeItemPart>;

fn parent<Props>(part: &Part<Props>) -> Rc<TreeItemProps> {
    part.around.find::<TreeItemProps>().unwrap_or_default()
}

/// The group slot implementation.
#[derive(Debug)]
pub struct TreeGroupPart;
impl PartSpec for TreeGroupPart {
    type Primitive = TreeApi;
    type Props = TreeGroupProps;
    type State = TreeGroupState;

    fn key(_: &Self::Props, around: &Scope) -> SharedString {
        around
            .find::<TreeItemProps>()
            .map_or_else(SharedString::default, |row| row.value.clone())
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        use crate::motion::{PanelOpening, PanelOptions, PresencePhase, bind_panel};
        use gpui::IntoElement as _;

        let part = mount.context();
        let parent = parent(part);
        let open = part.instance.is_expanded(&parent.value);
        let opening = if open
            && part
                .instance
                .find_opening
                .borrow_mut()
                .remove(&parent.value)
        {
            PanelOpening::Instant
        } else {
            PanelOpening::Animate
        };
        let keep = part
            .props
            .keep_mounted
            .unwrap_or(part.instance.context.options().keep_mounted)
            || part
                .props
                .hidden_until_found
                .unwrap_or(part.instance.context.options().hidden_until_found);
        let Some(motion) = part.props.motion else {
            return if keep && !open {
                mount.hidden()
            } else {
                mount.build(window, cx)
            };
        };
        let state = format!("tree-group-motion-{:p}", Rc::as_ptr(&part.handle));
        let panel = window
            .use_keyed_state(state.clone(), cx, |_, cx| {
                bind_panel(
                    open,
                    PanelOptions {
                        motion,
                        ..Default::default()
                    },
                    cx,
                )
            })
            .read(cx)
            .clone();
        if panel.read(cx).is_open(cx) != open {
            if !open
                && let Some(row) = part.instance.context.element("item", Some(&parent.value))
                && row.focus().contains_focused(window, cx)
            {
                row.focus().focus(window, cx);
            }
            panel.update(cx, |panel, cx| {
                panel.set_open(open, opening, window, cx);
            });
        }
        if panel.read(cx).phase(cx) == PresencePhase::Hidden {
            return if keep {
                mount.hidden()
            } else {
                gpui::Empty.into_any_element()
            };
        }
        let group = mount.build(window, cx);
        panel
            .read(cx)
            .element(state, group, cx)
            .unwrap_or_else(|| gpui::Empty.into_any_element())
    }

    fn slot() -> SlotDefinition<TreeApi, TreeGroupProps, TreeGroupState> {
        SlotDefinition::new("group", |_, part: &Part<TreeGroupProps>| {
            let parent = part.instance.row_state(&parent(part));
            TreeGroupState {
                expanded: parent.expanded,
                level: parent.level + 1,
            }
        })
        .attrs(|_, part| Attrs {
            role: part.props.motion.is_none().then_some(Role::Group),
            hidden: !part.instance.is_expanded(&parent(part).value),
            ..Default::default()
        })
        .present(|_, part| {
            part.props.motion.is_some() || part.instance.is_expanded(&parent(part).value)
        })
    }
}
/// A branch's child rows.
pub type TreeGroup = PartElement<TreeGroupPart>;

/// Implementation of the label part.
#[derive(Debug)]
pub struct TreeLabelPart;
impl PartSpec for TreeLabelPart {
    type Primitive = TreeApi;
    type Props = ();
    type State = TreeLabelState;

    fn key(_: &Self::Props, around: &Scope) -> SharedString {
        around
            .find::<TreeItemProps>()
            .map_or_else(SharedString::default, |row| row.value.clone())
    }

    fn bind(part: &Part<()>, text: SharedString, _: &mut Window, cx: &mut App) {
        let key = part.handle.key();
        if key.is_empty() {
            return;
        }
        let mut labels = part.instance.labels.borrow_mut();
        let changed = if text.is_empty() {
            labels.remove(key).is_some()
        } else if labels.get(key) != Some(&text) {
            labels.insert(key.clone(), text);
            true
        } else {
            false
        };
        drop(labels);
        if changed {
            part.instance.context.notify(cx);
        }
    }

    fn slot() -> SlotDefinition<TreeApi, (), TreeLabelState> {
        SlotDefinition::new("label", |_, part: &Part<()>| {
            part.instance.row_state(&parent(part))
        })
        .bind_rendered_text()
    }
}

/// The row's label slot.
pub type TreeLabel = PartElement<TreeLabelPart>;

/// Implementation of the indicator part.
#[derive(Debug)]
pub struct TreeIndicatorPart;
impl PartSpec for TreeIndicatorPart {
    type Primitive = TreeApi;
    type Props = ();
    type State = TreeIndicatorState;

    fn slot() -> SlotDefinition<TreeApi, (), TreeIndicatorState> {
        SlotDefinition::new("indicator", |_, part: &Part<()>| {
            part.instance.row_state(&parent(part))
        })
        .attrs(|_, _| Attrs {
            hidden: true,
            ..Default::default()
        })
        .present(|_, part| part.instance.row_state(&parent(part)).branch)
        .press(|part, press, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            let props = parent(part);
            let state = part.instance.row_state(&props);
            if !state.disabled && part.instance.roving().contains(&props.value) {
                part.instance.focus(Some(&props.value), window, cx);
                let how = EventDetails {
                    reason: TreeExpandedChangeReason::TriggerPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                };
                if press.event.is_some_and(|event| event.modifiers().alt) {
                    part.instance
                        .set_branch_deep(&props.value, !state.expanded, how, window, cx);
                } else {
                    part.instance
                        .set_branch(props.value.clone(), !state.expanded, how, window, cx);
                }
            }
        })
    }
}

/// The row's indicator slot.
pub type TreeIndicator = PartElement<TreeIndicatorPart>;

/// Implementation of the checkbox part.
#[derive(Debug)]
pub struct TreeCheckboxPart;
impl PartSpec for TreeCheckboxPart {
    type Primitive = TreeApi;
    type Props = ();
    type State = TreeCheckboxState;

    fn slot() -> SlotDefinition<TreeApi, (), TreeCheckboxState> {
        SlotDefinition::new("checkbox", |_, part: &Part<()>| {
            part.instance.row_state(&parent(part))
        })
        .present(|_, part| part.instance.context.options().checkable)
        // The tree item exposes the checked state and owns roving focus.
        .attrs(|_, _| Attrs {
            hidden: true,
            ..Attrs::default()
        })
        .press(|part, press, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            let props = parent(part);
            if part.instance.row_state(&props).disabled
                || !part.instance.roving().contains(&props.value)
            {
                return;
            }
            let value = toggle_tree_checked(
                &part.instance.collection(),
                &part.instance.get_checked(),
                &props.value,
                part.instance.context.options().check_strategy,
                Some(&|key| part.instance.selectable(key)),
            );
            part.instance.set_checked(
                value,
                EventDetails {
                    reason: TreeCheckedChangeReason::ItemPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                window,
                cx,
            );
        })
    }
}

/// The row's checkbox slot.
pub type TreeCheckbox = PartElement<TreeCheckboxPart>;

/// A controller for a mounted tree.
#[derive(Clone, Debug, Default)]
pub struct TreeController(Controller<TreeApi>);

/// Creates an external tree controller.
#[must_use]
#[doc(alias = "createTreeController")]
pub fn create_tree_controller() -> TreeController {
    TreeController(create_controller())
}

fn interaction<R>(options: TreeChangeOptions<R>, reason: R) -> How<R> {
    let source = ChangeOptions {
        reason: None::<ChangeReason>,
        event: options.event.clone(),
    }
    .resolve(ChangeReason::Imperative)
    .source;
    EventDetails {
        reason: options.reason.unwrap_or(reason),
        event: options.event,
        source,
    }
}

impl TreeController {
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
    pub(crate) fn item_focus(&self, key: &str) -> Option<gpui::FocusHandle> {
        self.0
            .instance()?
            .context
            .parts()
            .get("item", key)
            .map(|part| part.focus().clone())
    }

    /// Expands ancestors and focuses the row.
    pub fn reveal(&self, key: &SharedString, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.reveal(key, window, cx);
        }
    }

    /// Opens the branch.
    pub fn expand(
        &self,
        key: SharedString,
        options: TreeChangeOptions<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.expand(
                key,
                interaction(options, TreeExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Closes the branch.
    pub fn collapse(
        &self,
        key: SharedString,
        options: TreeChangeOptions<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.collapse(
                key,
                interaction(options, TreeExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Changes the branch's expansion.
    pub fn toggle(
        &self,
        key: SharedString,
        options: TreeChangeOptions<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.toggle(
                key,
                interaction(options, TreeExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Opens all branches.
    #[doc(alias = "expandAll")]
    pub fn expand_all(
        &self,
        options: TreeChangeOptions<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.expand_all(
                interaction(options, TreeExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Closes all branches.
    #[doc(alias = "collapseAll")]
    pub fn collapse_all(
        &self,
        options: TreeChangeOptions<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.collapse_all(
                interaction(options, TreeExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Focuses a visible row.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        if let Some(tree) = self.0.instance() {
            tree.focus(value, window, cx);
        }
    }

    /// Whether the branch is open.
    #[must_use]
    #[doc(alias = "isExpanded")]
    pub fn is_expanded(&self, key: &SharedString) -> bool {
        self.0.instance().is_some_and(|tree| tree.is_expanded(key))
    }

    /// Gets the check state of a row.
    #[must_use]
    #[doc(alias = "checkedState")]
    pub fn checked_state(&self, key: &SharedString) -> TreeCheckedState {
        self.0
            .instance()
            .map_or(TreeCheckedState::Unchecked, |tree| tree.checked_state(key))
    }

    /// Reads the tree's value keys.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map_or_else(Vec::new, |api| api.get_value())
    }

    /// Proposes replacement value keys.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Vec<SharedString>,
        options: TreeChangeOptions<TreeValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.set_value(
                value,
                interaction(options, TreeValueChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Reads the tree's expanded keys.
    #[must_use]
    #[doc(alias = "getExpanded")]
    pub fn get_expanded(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map_or_else(Vec::new, |api| api.get_expanded())
    }

    /// Proposes replacement expanded keys.
    #[doc(alias = "setExpanded")]
    pub fn set_expanded(
        &self,
        value: Vec<SharedString>,
        options: TreeChangeOptions<TreeExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.set_expanded(
                value,
                interaction(options, TreeExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Reads the tree's checked keys.
    #[must_use]
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map_or_else(Vec::new, |api| api.get_checked())
    }

    /// Proposes replacement checked keys.
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        value: Vec<SharedString>,
        options: TreeChangeOptions<TreeCheckedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.set_checked(
                value,
                interaction(options, TreeCheckedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tree")))]
mod tests {
    use super::*;
    use gpui::{ParentElement, TestAppContext};

    struct Example(TreeOptions);

    impl gpui::Render for Example {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Tree::with_options(self.0.clone()).child(
                TreeItem::with_props(TreeItemProps {
                    value: "root".into(),
                    branch: true,
                    ..Default::default()
                })
                .child(TreeLabel::with_props(()).child("Root"))
                .child(TreeIndicator::with_props(()).child(">"))
                .child(
                    TreeGroup::with_props(TreeGroupProps::default()).child(
                        TreeItem::with_props(TreeItemProps {
                            value: "child".into(),
                            ..Default::default()
                        })
                        .child(TreeLabel::with_props(()).child("Child")),
                    ),
                ),
            )
        }
    }

    mod parity {
        include!("tree/parity.rs");
    }

    #[test]
    fn tree_warns_when_checking_and_selection_are_both_enabled() {
        let mut warnings = Vec::new();
        let standard = TreeOptions::default();
        let both = TreeOptions {
            checkable: true,
            ..standard.clone()
        };
        let checks_only = TreeOptions {
            mode: TreeMode::None,
            ..both.clone()
        };

        check_selection_mode(None, &standard, |message| warnings.push(message.to_owned()));
        check_selection_mode(None, &both, |message| warnings.push(message.to_owned()));
        check_selection_mode(Some(&both), &both, |message| {
            warnings.push(message.to_owned())
        });
        check_selection_mode(Some(&both), &checks_only, |message| {
            warnings.push(message.to_owned())
        });
        check_selection_mode(Some(&checks_only), &both, |message| {
            warnings.push(message.to_owned())
        });
        assert_eq!(warnings.len(), 2);
        assert!(
            warnings
                .iter()
                .all(|message| message.contains("checked and selected"))
        );
    }

    #[gpui::test]
    fn keyboard_opens_branch_then_moves_to_child(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example(TreeOptions {
                controller: Some(controller.clone()),
                items: vec![TreeItemData {
                    value: "root".into(),
                    children: Some(vec![TreeItemData {
                        value: "child".into(),
                        ..Default::default()
                    }]),
                    ..Default::default()
                }],
                ..Default::default()
            })
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            assert!(
                nodes
                    .values()
                    .any(|node| node["aria"]["role"] == "TreeItem")
            );
            assert!(!nodes.values().any(|node| node["aria"]["role"] == "Button"));
        });
        cx.update(|window, cx| controller.focus(Some("root"), window, cx));
        cx.simulate_keystrokes("right");
        assert_eq!(controller.get_expanded(), vec![SharedString::from("root")]);
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        crate::testing::settle(cx);
        crate::testing::settle(cx);
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(controller.get_value(), vec![SharedString::from("child")]);
        cx.simulate_keystrokes("left left");
        assert!(controller.get_expanded().is_empty());
    }

    #[gpui::test]
    fn a_native_tree_load_retries_after_failure_and_cancels_when_expanded_again(
        cx: &mut TestAppContext,
    ) {
        use std::cell::Cell;
        let controller = create_tree_controller();
        let attempts = Rc::new(Cell::new(0));
        let announcements = Rc::new(RefCell::new(Vec::new()));
        let observed = announcements.clone();
        let timeout = Duration::from_millis(10);
        let loader = {
            let attempts = attempts.clone();
            Rc::new(move |_: &SharedString, window: &mut Window, cx: &mut App| {
                let attempt = attempts.get() + 1;
                attempts.set(attempt);
                let timer = cx.background_executor().timer(timeout);
                window.spawn(cx, async move |_| {
                    timer.await;
                    if attempt == 1 {
                        Err("unavailable".into())
                    } else {
                        Ok(())
                    }
                })
            })
        };
        let (_, cx) = cx.add_window_view(|_, _| {
            Example(TreeOptions {
                controller: Some(controller.clone()),
                items: vec![TreeItemData {
                    value: "root".into(),
                    children: Some(Vec::new()),
                    ..Default::default()
                }],
                load_children: Some(loader),
                announcement: Some(Rc::new(move |change| {
                    observed.borrow_mut().push(change.clone());
                    None
                })),
                ..Default::default()
            })
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            crate::platform::set_platform(cx, crate::platform::ShortcutPlatform::Apple);
            controller.focus(Some("root"), window, cx);
            assert!(controller.expand("root".into(), TreeChangeOptions::default(), window, cx));
        });
        cx.run_until_parked();
        cx.executor().advance_clock(timeout);
        cx.run_until_parked();
        assert!(!controller.is_expanded(&"root".into()));
        cx.update(|window, cx| {
            assert!(controller.expand("root".into(), TreeChangeOptions::default(), window, cx));
            assert!(controller.expand("root".into(), TreeChangeOptions::default(), window, cx));
        });
        cx.run_until_parked();
        cx.executor().advance_clock(timeout);
        cx.run_until_parked();
        assert!(!controller.is_expanded(&"root".into()));
        cx.update(|window, cx| {
            assert!(controller.expand("root".into(), TreeChangeOptions::default(), window, cx));
        });
        cx.run_until_parked();
        cx.executor().advance_clock(timeout);
        cx.run_until_parked();
        assert!(controller.is_expanded(&"root".into()));
        assert_eq!(attempts.get(), 3);
        assert_eq!(
            *announcements.borrow(),
            [
                TreeAnnouncementType::Loading,
                TreeAnnouncementType::LoadFailed,
                TreeAnnouncementType::Loading,
                TreeAnnouncementType::Loading,
            ]
            .map(|r#type| TreeAnnouncement {
                r#type,
                value: "root".into(),
                label: "Root".into(),
            })
        );
    }

    struct DataTree(TreeOptions);

    fn row(item: &TreeItemData) -> gpui::AnyElement {
        use gpui::IntoElement as _;
        let mut row = TreeItem::with_props(TreeItemProps {
            value: item.value.clone(),
            label: Some(item.label.clone()),
            branch: item.children.is_some(),
            disabled: item.disabled,
        })
        .child(TreeLabel::with_props(()).child(item.label.clone()));
        if let Some(children) = &item.children {
            row = row.child(
                TreeGroup::with_props(TreeGroupProps::default())
                    .children(children.iter().map(self::row)),
            );
        }
        row.into_any_element()
    }

    impl gpui::Render for DataTree {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Tree::with_options(self.0.clone())
                .id("test-data-tree")
                .aria_label("Files")
                .children(self.0.items.iter().map(row))
        }
    }

    struct FormTree {
        form: crate::form::FormController,
        tree: TreeOptions,
        submissions: Rc<RefCell<Vec<Vec<SharedString>>>>,
    }

    impl gpui::Render for FormTree {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let submitted = self.submissions.clone();
            crate::form::Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.borrow_mut().push(
                        data.get_all("files")
                            .into_iter()
                            .filter_map(crate::forms::FormValue::as_text)
                            .cloned()
                            .collect(),
                    );
                })
                .child(
                    crate::field::Field::new().name("files").child(
                        Tree::with_options(self.tree.clone())
                            .aria_label("Files")
                            .children(self.tree.items.iter().map(row)),
                    ),
                )
        }
    }

    #[gpui::test]
    fn native_tree_agent_submits_selected_keys_and_resets_to_defaults(cx: &mut TestAppContext) {
        use crate::agent::Control as _;
        use gpui::AppContext as _;
        use serde_json::{Value as Json, json};

        let controller = create_tree_controller();
        let form = crate::form::FormController::new();
        let submissions = Rc::new(RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(|_, _| FormTree {
            form: form.clone(),
            tree: TreeOptions {
                controller: Some(controller.clone()),
                mode: TreeMode::Multiple,
                checkable: true,
                default_value: vec!["index".into()],
                items: vec![
                    TreeItemData {
                        value: "src".into(),
                        label: "Source".into(),
                        children: Some(vec![TreeItemData {
                            value: "index".into(),
                            label: "Index".into(),
                            ..Default::default()
                        }]),
                        ..Default::default()
                    },
                    TreeItemData {
                        value: "readme".into(),
                        label: "Readme".into(),
                        disabled: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            submissions: submissions.clone(),
        });
        crate::testing::settle(cx);
        let binding =
            cx.update(|_, app| app.new(|_| TreeAgentBinding::new("Files", controller.clone())));
        binding.update(cx, |binding, cx| {
            assert!(binding.apply("press", &[json!("Index")], cx).is_err());
            assert!(binding.apply("setValue", &[json!("Readme")], cx).is_err());
            binding.apply("expand", &[json!("Source")], cx).unwrap();
            binding
                .apply("setValue", &[json!(["Index", "src"])], cx)
                .unwrap();
            binding
                .apply("setChecked", &[json!(["Index"])], cx)
                .unwrap();
            assert_eq!(binding.inspect().value, json!(["index", "src"]));
        });
        host.update(cx, |host, cx| {
            host.tree.read_only = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        binding.update(cx, |binding, cx| {
            assert!(binding.apply("press", &[json!("Index")], cx).is_err());
            assert!(binding.apply("setChecked", &[Json::Null], cx).is_err());
        });
        cx.update(|window, cx| form.submit(window, cx));
        host.update(cx, |host, cx| {
            host.tree.disabled = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        binding.update(cx, |binding, cx| {
            assert!(binding.apply("collapse", &[json!("Source")], cx).is_err());
            assert!(binding.inspect().actions.is_empty());
        });
        cx.update(|window, cx| {
            form.reset(window, cx);
            form.submit(window, cx);
        });
        host.update(cx, |host, cx| {
            host.tree.disabled = false;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| form.submit(window, cx));
        assert_eq!(
            *submissions.borrow(),
            [
                vec![SharedString::from("index"), SharedString::from("src")],
                Vec::new(),
                vec![SharedString::from("index")]
            ]
        );
        assert!(controller.get_expanded().is_empty());
        assert!(controller.get_checked().is_empty());
    }

    #[gpui::test]
    fn tree_agent_resolves_set_names_and_rejects_invalid_keys_atomically(cx: &mut TestAppContext) {
        use crate::agent::Control as _;
        use gpui::AppContext as _;
        use serde_json::json;

        let controller = create_tree_controller();
        let (_, cx) = cx.add_window_view(|_, _| FormTree {
            form: crate::form::FormController::new(),
            tree: TreeOptions {
                controller: Some(controller.clone()),
                checkable: true,
                default_checked: vec!["gone".into()],
                items: vec![TreeItemData {
                    value: "src".into(),
                    label: "Source".into(),
                    children: Some(vec![
                        TreeItemData {
                            value: "locked".into(),
                            label: "Locked".into(),
                            disabled: true,
                            ..Default::default()
                        },
                        TreeItemData {
                            value: "readme".into(),
                            label: "Readme".into(),
                            ..Default::default()
                        },
                    ]),
                    ..Default::default()
                }],
                ..Default::default()
            },
            submissions: Rc::new(RefCell::new(Vec::new())),
        });
        crate::testing::settle(cx);
        let binding =
            cx.update(|_, app| app.new(|_| TreeAgentBinding::new("Files", controller.clone())));
        let agent = cx.new(|_| crate::agent::Agent::new(10));
        agent.update(cx, |agent, cx| {
            let target = agent.track(&binding, crate::agent::Access::Secret, cx);
            for action in ["setChecked", "setValue"] {
                let errors = ["gone", "never"].map(|value| {
                    let arg = if action == "setChecked" {
                        json!([value])
                    } else {
                        json!(value)
                    };
                    let step = crate::page::AgentStep {
                        r#ref: target.clone(),
                        action: action.into(),
                        args: vec![arg],
                    };
                    agent.act(&[step], cx).unwrap_err().message
                });
                assert_eq!(errors[0], errors[1]);
                assert!(!errors[0].contains("gone"));
            }
            assert_eq!(controller.get_checked(), [SharedString::from("gone")]);
        });
        let public = cx.new(|_| crate::agent::Agent::new(10));
        public.update(cx, |agent, cx| {
            let target = agent.track(&binding, crate::agent::Access::Interactive, cx);
            agent
                .confirm_item(&target, json!("src"), Some("Allow Source?".into()), cx)
                .unwrap();
            let set = |action: &str, arg| crate::page::AgentStep {
                r#ref: target.clone(),
                action: action.into(),
                args: vec![arg],
            };
            for action in ["setChecked", "setExpanded"] {
                for arg in [json!("Source"), json!(["gone", "Source"])] {
                    let denied = agent.act(&[set(action, arg)], cx).unwrap_err();
                    assert!(
                        denied.message.contains("Needs a person"),
                        "{}",
                        denied.message
                    );
                }
            }
            assert!(
                agent
                    .act(&[set("setChecked", json!(["locked"]))], cx)
                    .is_err()
            );
            assert_eq!(controller.get_checked(), [SharedString::from("gone")]);
            assert!(controller.get_expanded().is_empty());
        });
        binding.update(cx, |binding, cx| {
            for source in [json!("Source"), json!(["Source"])] {
                binding
                    .apply("setExpanded", std::slice::from_ref(&source), cx)
                    .unwrap();
                assert_eq!(controller.get_expanded(), [SharedString::from("src")]);
                binding.apply("setChecked", &[source], cx).unwrap();
                assert_eq!(controller.get_checked(), [SharedString::from("src")]);
            }
            binding.apply("setExpanded", &[json!([])], cx).unwrap();
            for value in [json!(["nope"]), json!(["Source", "Readme"])] {
                assert!(binding.apply("setExpanded", &[value], cx).is_err());
                assert!(controller.get_expanded().is_empty());
            }
            assert!(binding.apply("expand", &[json!("Readme")], cx).is_err());
            assert!(binding.apply("setChecked", &[json!(["nope"])], cx).is_err());
            assert_eq!(controller.get_checked(), [SharedString::from("src")]);
        });
        cx.update(|window, cx| {
            controller.set_checked(vec!["gone".into()], Default::default(), window, cx);
        });
        binding.update(cx, |binding, cx| {
            binding
                .apply("setChecked", &[json!(["gone", "Readme"])], cx)
                .unwrap();
            assert_eq!(
                controller.get_checked(),
                [SharedString::from("gone"), SharedString::from("readme")]
            );
        });
    }

    #[gpui::test]
    fn native_tree_reorder_moves_a_subtree_and_can_cancel(cx: &mut TestAppContext) {
        use crate::drag_and_drop::{TreeReorderRow, create_tree_reorder};

        let rows = [("source", 0), ("index", 1), ("docs", 0)].map(|(key, depth)| TreeReorderRow {
            key: SharedString::from(key),
            depth,
        });
        let model = Rc::new(RefCell::new(
            create_tree_reorder(rows.to_vec(), Default::default()).unwrap(),
        ));
        let controller = create_tree_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                reorder: Some(model.clone()),
                default_expanded: vec!["source".into()],
                items: vec![
                    TreeItemData {
                        value: "source".into(),
                        label: "Source".into(),
                        children: Some(vec![TreeItemData {
                            value: "index".into(),
                            label: "Index".into(),
                            ..Default::default()
                        }]),
                        ..Default::default()
                    },
                    TreeItemData {
                        value: "docs".into(),
                        label: "Docs".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("source"), window, cx));
        cx.simulate_keystrokes("space down escape");
        assert_eq!(model.borrow_mut().rows(), rows);
        cx.simulate_keystrokes("space down space");
        let mut moved = model.borrow_mut();
        assert_eq!(
            moved.rows(),
            [rows[2].clone(), rows[0].clone(), rows[1].clone()]
        );
        assert!(moved.grabbed().is_none());
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn native_tree_pointer_drag_uses_mounted_row_bounds(cx: &mut TestAppContext) {
        use crate::drag_and_drop::{TreeReorderRow, create_tree_reorder};
        use gpui::{Modifiers, MouseButton, point, px};

        let items = ["source", "docs", "tests"];
        let rows = items.map(|key| TreeReorderRow {
            key: SharedString::from(key),
            depth: 0,
        });
        let model = Rc::new(RefCell::new(
            create_tree_reorder(rows.to_vec(), Default::default()).unwrap(),
        ));
        let (_, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                reorder: Some(model.clone()),
                items: items
                    .map(|key| TreeItemData {
                        value: key.into(),
                        label: key.into(),
                        ..Default::default()
                    })
                    .into(),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        let from = cx.debug_bounds("tree-item-source").unwrap().center();
        let last = cx.debug_bounds("tree-item-tests").unwrap();
        let to = point(from.x, last.bottom() - px(1.));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        crate::testing::settle(cx);
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        assert_eq!(model.borrow().grabbed().map(AsRef::as_ref), Some("source"));
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        assert_eq!(
            model.borrow_mut().rows(),
            [rows[1].clone(), rows[2].clone(), rows[0].clone()]
        );
        assert!(model.borrow().grabbed().is_none());
    }

    fn lazy_items(child: bool) -> Vec<TreeItemData> {
        let mut children = Vec::new();
        if child {
            children.push(TreeItemData {
                value: "child".into(),
                label: "Child".into(),
                ..Default::default()
            });
        }
        vec![
            TreeItemData {
                value: "remote".into(),
                label: "Remote".into(),
                children: Some(children),
                ..Default::default()
            },
            TreeItemData {
                value: "sibling".into(),
                label: "Sibling".into(),
                ..Default::default()
            },
        ]
    }

    #[gpui::test]
    fn native_tree_reparent_keeps_the_pending_load_with_the_branch(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let started = Rc::new(Cell::new(0));
        let loads = started.clone();
        let delay = Duration::from_millis(100);
        let (host, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                items: lazy_items(false),
                load_children: Some(Rc::new(move |key, window, cx| {
                    assert_eq!(key.as_ref(), "remote");
                    loads.set(loads.get() + 1);
                    let timer = cx.background_executor().timer(delay);
                    window.spawn(cx, async move |_| {
                        timer.await;
                        Ok(())
                    })
                })),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(controller.expand("remote".into(), TreeChangeOptions::default(), window, cx));
        });
        assert!(controller.get_expanded().is_empty());
        host.update(cx, |host, cx| {
            let mut branch = host.0.items.remove(0);
            branch.children = Some(vec![TreeItemData {
                value: "child".into(),
                label: "Child".into(),
                ..Default::default()
            }]);
            host.0.items[0].children = Some(vec![branch]);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert!(controller.get_expanded().is_empty());
        cx.executor().advance_clock(delay);
        crate::testing::settle(cx);
        assert_eq!(controller.get_expanded(), [SharedString::from("remote")]);
        let api = controller.0.instance().unwrap();
        assert_eq!(api.roving().as_ref(), [SharedString::from("sibling")]);

        cx.update(|window, cx| {
            assert!(controller.expand("sibling".into(), TreeChangeOptions::default(), window, cx));
        });
        crate::testing::settle(cx);
        assert_eq!(
            api.roving().as_ref(),
            ["sibling", "remote", "child"].map(SharedString::from),
        );
        assert_eq!(started.get(), 1);
    }

    #[gpui::test]
    fn native_controlled_tree_reveal_waits_for_owner_expansion(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (host, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                expanded: Some(Vec::new()),
                on_expanded_change: Some(Rc::new(move |keys, _, _, _| {
                    recorded.borrow_mut().push(keys.to_vec())
                })),
                items: lazy_items(true),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.reveal(&"child".into(), window, cx));
        crate::testing::settle(cx);
        assert!(controller.get_expanded().is_empty());
        cx.update(|window, cx| assert!(window.focused(cx).is_none()));
        host.update(cx, |host, cx| {
            host.0.expanded = Some(vec!["remote".into()]);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(*requests.borrow(), [vec![SharedString::from("remote")]]);
        cx.update(|window, _| {
            let tree = controller.0.instance().unwrap();
            assert!(
                tree.context
                    .element("item", Some("child"))
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn native_lazy_tree_follows_keyboard_step_when_owner_mounts_child(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let selection = Rc::new(RefCell::new(Vec::new()));
        let recorded = selection.clone();
        let delay = Duration::from_millis(120);
        let (host, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                activation: TreeActivation::Automatic,
                items: lazy_items(false),
                load_children: Some(Rc::new(move |key, window, cx| {
                    assert_eq!(key.as_ref(), "remote");
                    let timer = cx.background_executor().timer(delay);
                    window.spawn(cx, async move |_| {
                        timer.await;
                        Ok(())
                    })
                })),
                on_value_change: Some(Rc::new(move |keys, details, _, _| {
                    recorded
                        .borrow_mut()
                        .push((keys.to_vec(), details.interaction.event.clone()));
                })),
                value: Some(Vec::new()),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("remote"), window, cx));
        cx.simulate_keystrokes("right right");
        assert!(controller.get_expanded().is_empty());
        assert!(selection.borrow().is_empty());
        cx.executor().advance_clock(delay);
        crate::testing::settle(cx);
        assert_eq!(controller.get_expanded(), [SharedString::from("remote")]);
        assert!(selection.borrow().is_empty());
        host.update(cx, |host, cx| {
            host.0.items = lazy_items(true);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert!(controller.get_value().is_empty());
        cx.update(|window, _| {
            let tree = controller.0.instance().unwrap();
            assert!(
                tree.context
                    .element("item", Some("child"))
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        let selection = selection.borrow();
        assert_eq!(selection.len(), 1);
        assert_eq!(selection[0].0, [SharedString::from("child")]);
        let Some(InputEvent::Key(event)) = &selection[0].1 else {
            panic!("deferred activation should preserve its original event");
        };
        assert_eq!(event.keystroke.key, "right");
    }

    #[gpui::test]
    fn native_lazy_tree_cancels_pending_focus_on_move_blur_and_collapse(cx: &mut TestAppContext) {
        let delay = Duration::from_millis(120);
        for action in ["move", "blur", "collapse"] {
            let controller = create_tree_controller();
            let (host, cx) = cx.add_window_view(|_, _| {
                DataTree(TreeOptions {
                    controller: Some(controller.clone()),
                    activation: TreeActivation::Automatic,
                    items: lazy_items(false),
                    load_children: Some(Rc::new(move |_, window, cx| {
                        let timer = cx.background_executor().timer(delay);
                        window.spawn(cx, async move |_| {
                            timer.await;
                            Ok(())
                        })
                    })),
                    ..Default::default()
                })
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| controller.focus(Some("remote"), window, cx));
            cx.simulate_keystrokes("right right");
            match action {
                "move" => cx.simulate_keystrokes("down"),
                "blur" => cx.update(|window, app| window.blur(app)),
                _ => cx.update(|window, app| {
                    controller.collapse("remote".into(), Default::default(), window, app);
                    controller.expand("remote".into(), Default::default(), window, app);
                }),
            }
            let before = controller.get_value();
            cx.executor().advance_clock(delay);
            crate::testing::settle(cx);
            host.update(cx, |host, cx| {
                host.0.items = lazy_items(true);
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(
                controller.get_expanded(),
                [SharedString::from("remote")],
                "{action}"
            );
            assert_eq!(controller.get_value(), before, "{action}");
            cx.update(|window, _| {
                let tree = controller.0.instance().unwrap();
                assert!(
                    tree.context
                        .element("item", Some("child"))
                        .is_none_or(|part| !part.focus().is_focused(window)),
                    "{action}"
                );
            });
        }
    }

    #[cfg(debug_assertions)]
    struct AnimatedTree(TreeOptions);

    #[cfg(debug_assertions)]
    impl gpui::Render for AnimatedTree {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{Styled as _, px};

            let item = |key: &'static str, branch| {
                TreeItem::with_props(TreeItemProps {
                    value: key.into(),
                    branch,
                    ..Default::default()
                })
                .child(gpui::div().h(px(28.)).child(key))
            };
            Tree::with_options(self.0.clone())
                .id("animated-tree")
                .child(
                    item("remote", true).child(
                        TreeGroup::with_props(TreeGroupProps {
                            motion: Some(crate::motion::PresenceMotion {
                                duration: Duration::from_millis(200),
                                ..Default::default()
                            }),
                            ..Default::default()
                        })
                        .child(item("child", false)),
                    ),
                )
                .child(item("sibling", false))
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn native_tree_search_reveal_opens_controlled_group_without_animation(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let requested = Rc::new(Cell::new(0));
        let calls = requested.clone();
        let (host, cx) = cx.add_window_view(|_, _| {
            AnimatedTree(TreeOptions {
                controller: Some(controller.clone()),
                items: lazy_items(true),
                hidden_until_found: true,
                expanded: Some(Vec::new()),
                on_expanded_change: Some(Rc::new(move |value, details, _, _| {
                    assert_eq!(value, ["remote"]);
                    assert_eq!(details.reason, TreeExpandedChangeReason::FindInPage);
                    if calls.replace(calls.get() + 1) == 0 {
                        details.cancel();
                    }
                })),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        let closed = cx.debug_bounds("tree-item-sibling").unwrap().top();
        for accepted in [false, true] {
            cx.update(|window, cx| {
                assert_eq!(
                    controller.expand(
                        "remote".into(),
                        TreeChangeOptions {
                            reason: Some(TreeExpandedChangeReason::FindInPage),
                            event: None,
                        },
                        window,
                        cx,
                    ),
                    accepted
                );
            });
            crate::testing::settle(cx);
            assert_eq!(cx.debug_bounds("tree-item-sibling").unwrap().top(), closed);
        }
        assert_eq!(requested.get(), 2);
        host.update(cx, |host, cx| {
            host.0.expanded = Some(vec!["remote".into()]);
            cx.notify();
        });
        crate::testing::settle(cx);
        let opened = cx.debug_bounds("tree-item-sibling").unwrap().top();
        assert!(opened > closed);
        cx.executor().advance_clock(Duration::from_millis(200));
        crate::testing::settle(cx);
        assert_eq!(cx.debug_bounds("tree-item-sibling").unwrap().top(), opened);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn nested_search_expansion_keeps_the_winning_opening_motion(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let search = controller.clone();
        let (_, cx) = cx.add_window_view(|_, _| {
            AnimatedTree(TreeOptions {
                controller: Some(controller.clone()),
                items: lazy_items(true),
                hidden_until_found: true,
                on_expanded_change: Some(Rc::new(move |_, details, window, cx| {
                    if details.reason == TreeExpandedChangeReason::Imperative {
                        assert!(search.expand(
                            "remote".into(),
                            TreeChangeOptions {
                                reason: Some(TreeExpandedChangeReason::FindInPage),
                                event: None,
                            },
                            window,
                            cx,
                        ));
                    }
                })),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        let closed = cx.debug_bounds("tree-item-sibling").unwrap().top();
        cx.update(|window, cx| {
            assert!(controller.set_expanded(
                vec!["sibling".into()],
                Default::default(),
                window,
                cx
            ));
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_expanded(), ["remote"]);
        let opened = cx.debug_bounds("tree-item-sibling").unwrap().top();
        assert!(opened > closed);
        cx.executor().advance_clock(Duration::from_millis(200));
        crate::testing::settle(cx);
        assert_eq!(cx.debug_bounds("tree-item-sibling").unwrap().top(), opened);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn native_tree_group_animates_height_and_restores_focus_on_collapse(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            AnimatedTree(TreeOptions {
                controller: Some(controller.clone()),
                items: lazy_items(true),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        let closed = cx.debug_bounds("tree-item-sibling").unwrap().top();
        cx.update(|window, cx| controller.focus(Some("remote"), window, cx));
        cx.simulate_keystrokes("right");
        crate::testing::settle(cx);
        let opening = cx.debug_bounds("tree-item-sibling").unwrap().top();
        cx.executor().advance_clock(Duration::from_millis(200));
        crate::testing::settle(cx);
        let open = cx.debug_bounds("tree-item-sibling").unwrap().top();
        assert!(closed <= opening && opening < open);
        cx.simulate_keystrokes("right");
        cx.update(|window, cx| {
            controller.collapse("remote".into(), Default::default(), window, cx);
        });
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree = controller.0.instance().unwrap();
            assert!(
                tree.context
                    .element("item", Some("remote"))
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        let closing = cx.debug_bounds("tree-item-sibling").unwrap().top();
        assert!(closed < closing && closing <= open);
        cx.executor().advance_clock(Duration::from_millis(200));
        crate::testing::settle(cx);
        assert_eq!(cx.debug_bounds("tree-item-sibling").unwrap().top(), closed);
    }

    #[gpui::test]
    fn native_tree_deep_expansion_follows_new_branches_until_collapse(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let (host, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                items: lazy_items(true),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("remote"), window, cx));
        cx.simulate_keystrokes("alt-right");
        assert_eq!(controller.get_expanded(), [SharedString::from("remote")]);
        host.update(cx, |host, cx| {
            host.0.items[0].children.as_mut().unwrap()[0].children = Some(vec![TreeItemData {
                value: "leaf".into(),
                label: "Leaf".into(),
                ..Default::default()
            }]);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(
            controller.get_expanded(),
            [SharedString::from("remote"), SharedString::from("child")]
        );
        cx.simulate_keystrokes("right left");
        crate::testing::settle(cx);
        assert_eq!(controller.get_expanded(), [SharedString::from("remote")]);
        cx.simulate_keystrokes("left alt-left");
        crate::testing::settle(cx);
        assert!(controller.get_expanded().is_empty());
    }

    #[gpui::test]
    fn native_tree_keyboard_ranges_and_select_all_use_visible_rows(cx: &mut TestAppContext) {
        let controller = create_tree_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorded = changes.clone();
        let item = |value: &'static str| TreeItemData {
            value: value.into(),
            label: value.into(),
            ..Default::default()
        };
        let (_, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                mode: TreeMode::Multiple,
                default_expanded: vec!["root".into()],
                items: vec![
                    TreeItemData {
                        children: Some(vec![item("alpha"), item("beta")]),
                        ..item("root")
                    },
                    item("other"),
                ],
                on_value_change: Some(Rc::new(move |value, _, _, _| {
                    recorded.borrow_mut().push(value.to_vec())
                })),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(None, window, cx));
        cx.simulate_keystrokes("shift-down shift-down shift-up ctrl-a ctrl-a");
        let expected = [
            vec!["root", "alpha"],
            vec!["root", "alpha", "beta"],
            vec!["root", "alpha"],
            vec!["root", "alpha", "beta", "other"],
            vec![],
        ]
        .map(|keys| keys.into_iter().map(SharedString::from).collect::<Vec<_>>());
        assert_eq!(&*changes.borrow(), &expected);
    }
    #[gpui::test]
    fn disabled_tree_items_follow_the_focus_policy_at_entry_and_during_navigation(
        cx: &mut TestAppContext,
    ) {
        let controller = create_tree_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            DataTree(TreeOptions {
                controller: Some(controller.clone()),
                items: ["Archive", "Beta", "Closed", "Delta", "End"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, key)| TreeItemData {
                        value: key.into(),
                        label: key.into(),
                        disabled: i % 2 == 0,
                        ..Default::default()
                    })
                    .collect(),
                focusable_when_disabled: false,
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(None, window, cx));
        let check = |cx: &mut gpui::VisualTestContext, key: &str| {
            cx.update(|w, _| {
                let api = controller.0.instance().unwrap();
                assert!(
                    api.context
                        .parts()
                        .get("item", key)
                        .unwrap()
                        .focus()
                        .is_focused(w),
                    "{key}"
                );
            })
        };
        check(cx, "Beta");
        for (key, target) in [
            ("down", "Delta"),
            ("up", "Beta"),
            ("end", "Delta"),
            ("home", "Beta"),
            ("c", "Beta"),
        ] {
            cx.simulate_keystrokes(key);
            check(cx, target);
        }
        view.update(cx, |v, cx| {
            v.0.focusable_when_disabled = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("down");
        check(cx, "Closed");
    }
}
