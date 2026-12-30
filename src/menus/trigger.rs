//! Suggestions attached to the caret of an external editor.

use super::{PanelInput, step};
use crate::text::{Token, TokenPatch};
use crate::trigger_menu::{
    OnTriggerMenuHighlight, OnTriggerMenuOpenChange, OnTriggerMenuQueryChange,
    TriggerMenuChangeOptions, TriggerMenuController, TriggerMenuData, TriggerMenuDataEntry,
    TriggerMenuItemState, TriggerMenuOpenChangeReason, TriggerMenuOptions, TriggerMenuParts,
    TriggerMenuQueryChangeDetails, TriggerMenuQueryChangeReason,
};
use crate::{
    lists::AsyncOptionsStatus,
    token_input::{TokenChanged, TokenEdit, TokenInput},
};
use gpui::{
    AccessibleAction, Animation, AnimationExt, App, Bounds, Context, Entity, EventEmitter,
    FocusHandle, Focusable, KeyDownEvent, Keystroke, MouseButton, Pixels, Role, ScrollHandle,
    SharedString, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    future::Future,
    ops::Range,
    pin::Pin,
    rc::Rc,
    time::Duration,
};

/// Where a suggestion trigger is allowed to begin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerBoundary {
    /// At the start of the editor.
    #[doc(alias = "start")]
    Start,
    /// At the start of any line.
    #[doc(alias = "line")]
    Line,
    /// After whitespace, an opening delimiter, or an inline token.
    #[default]
    #[doc(alias = "word")]
    Word,
    /// At any character boundary.
    #[doc(alias = "anywhere")]
    Anywhere,
}

/// What choosing a suggestion asks the editor to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerAfter {
    /// Insert and let the user keep composing.
    #[default]
    #[doc(alias = "compose")]
    Compose,
    /// Keep offering the same trigger's suggestions after insertion.
    #[doc(alias = "continue")]
    Continue,
    /// Insert and request submission, except when chosen with Tab.
    #[doc(alias = "submit")]
    Submit,
}

/// An editor suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerSuggestion {
    /// Value reported on selection.
    pub value: SharedString,
    /// Label shown in the popup.
    pub label: SharedString,
    /// Exact replacement text, or the trigger, label and a space by default.
    pub insert: Option<SharedString>,
    /// Whether this suggestion can be chosen.
    pub disabled: bool,
    /// Behavior after selection.
    pub after: TriggerAfter,
    /// Additional words used to find this suggestion.
    pub keywords: Vec<SharedString>,
    /// Arguments requested in order when an item represents a command.
    pub arguments: Vec<TriggerArgument>,
}

impl TriggerSuggestion {
    /// Creates an enabled suggestion with default text insertion.
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            insert: None,
            disabled: false,
            after: TriggerAfter::Compose,
            keywords: Vec::new(),
            arguments: Vec::new(),
        }
    }
}

/// Suggestions displayed under a common heading.
#[derive(Clone, Debug)]
pub struct TriggerSuggestionGroup {
    /// Identifies this entry as a group in typed data.
    pub r#type: crate::lists::GroupType,
    /// The heading displayed above the group's visible suggestions.
    pub label: SharedString,
    /// Suggestions in this group.
    pub items: Vec<TriggerSuggestion>,
}

/// Defines a trigger and the suggestions available for it.
#[derive(Clone)]
pub struct TriggerDefinition {
    /// Text opening the suggestions, such as `@` or `[[`.
    pub r#char: SharedString,
    /// Boundary required before the marker.
    pub boundary: TriggerBoundary,
    /// Maximum query length in UTF-16 code units.
    #[doc(alias = "maxLength")]
    pub max_length: usize,
    /// Whether a match can span multiple words.
    pub spaces: crate::trigger_menu::TriggerSpaces,
    /// Optional stateless query character predicate.
    pub pattern: Option<fn(char) -> bool>,
    /// Token type used when choosing a suggestion.
    pub r#type: SharedString,
    /// How data narrows as the query changes.
    pub filter: crate::lists::ListFilter,
    /// Optional insertion supplied by this rule.
    pub insert: Option<Rc<crate::trigger_menu::TriggerInsert>>,
    /// Maximum number of visible suggestions.
    #[doc(alias = "maxVisible")]
    pub max_visible: Option<usize>,
    /// Suggestions filtered by label.
    pub items: Vec<TriggerSuggestion>,
}

impl TriggerDefinition {
    /// Creates a trigger from a reusable matching rule and static suggestions.
    #[must_use]
    pub fn from_rule(
        rule: &crate::trigger_menu::TriggerRule,
        items: Vec<TriggerSuggestion>,
    ) -> Self {
        Self {
            r#char: rule.r#char.clone(),
            boundary: rule.boundary,
            max_length: rule.max_length,
            spaces: rule.spaces,
            pattern: rule.pattern,
            r#type: "mention".into(),
            filter: crate::lists::ListFilter::Contains,
            insert: None,
            max_visible: None,
            items,
        }
    }

    /// Creates a word-boundary trigger accepting a single query word.
    pub fn new(marker: impl Into<SharedString>, items: Vec<TriggerSuggestion>) -> Self {
        Self {
            r#char: marker.into(),
            boundary: TriggerBoundary::Word,
            max_length: 50,
            spaces: crate::trigger_menu::TriggerSpaces::Disallow,
            pattern: None,
            r#type: "mention".into(),
            filter: crate::lists::ListFilter::Contains,
            insert: None,
            max_visible: None,
            items,
        }
    }
}

impl std::fmt::Debug for TriggerDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerDefinition")
            .field("char", &self.r#char)
            .field("boundary", &self.boundary)
            .field("spaces", &self.spaces)
            .field("max_length", &self.max_length)
            .field("max_visible", &self.max_visible)
            .field("type", &self.r#type)
            .field("filter", &self.filter)
            .field("items", &self.items)
            .finish_non_exhaustive()
    }
}

/// The editor range matched by a trigger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerMatch {
    /// Trigger text.
    pub trigger: SharedString,
    /// UTF-8 byte offset where the trigger starts.
    pub start: usize,
    /// UTF-8 byte offset immediately after the query.
    pub end: usize,
    /// Text after the trigger and before the caret.
    pub query: String,
}

impl TriggerMatch {
    /// The UTF-8 byte range of the trigger and query.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }
}

/// An editor edit requested when a suggestion is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerSelected {
    /// Value of the suggestion.
    pub value: SharedString,
    /// Match the editor should replace.
    pub matched: TriggerMatch,
    /// Text to insert.
    pub replacement: String,
    /// Behavior after the edit.
    pub after: TriggerAfter,
}

// All overlapping token actions share the first deadline. The last
// completion or cancellation releases this task.
struct PendingStatus {
    visible: std::cell::Cell<bool>,
    _timer: Task<()>,
}

type PendingToken = Pin<Box<dyn Future<Output = Result<TokenPatch, String>>>>;
type SelectHandler = Rc<dyn Fn(&mut TriggerMenuSelectDetails)>;

/// A selection before the default editor insertion.
pub struct TriggerMenuSelectDetails {
    /// The edit that would be applied by default.
    pub selection: TriggerSelected,
    /// Accepted command arguments.
    pub arguments: BTreeMap<String, String>,
    /// The marker that opened the menu.
    pub trigger: SharedString,
    /// The selected item.
    pub item: TriggerSuggestion,
    /// The editor range that will be replaced.
    pub r#match: TriggerMatch,
    /// The initiating input event.
    pub event: Option<crate::kernel::InputEvent>,
    /// How the item was selected.
    pub source: crate::kernel::ChangeSource,
    prevented: bool,
    replacement: Option<crate::text::EditorContent>,
    pending: Option<PendingToken>,
}

impl std::fmt::Debug for TriggerMenuSelectDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenuSelectDetails")
            .field("selection", &self.selection)
            .field("arguments", &self.arguments)
            .field("prevented", &self.prevented)
            .finish_non_exhaustive()
    }
}

impl TriggerMenuSelectDetails {
    /// Leaves the matched text in place when the menu closes.
    #[doc(alias = "preventDefault")]
    pub fn prevent_default(&mut self) {
        self.prevented = true;
    }

    /// Whether the default insertion has been prevented or replaced.
    #[must_use]
    #[doc(alias = "defaultPrevented")]
    pub fn default_prevented(&self) -> bool {
        self.prevented || self.replacement.is_some()
    }

    /// Replaces the active match with caller-provided text or a token.
    pub fn insert(&mut self, content: impl Into<crate::text::EditorContent>) {
        self.replacement = Some(content.into());
    }

    /// Resolves a token's metadata after the token is inserted.
    #[doc(alias = "waitUntil")]
    pub fn wait_until(
        &mut self,
        resolve: impl Future<Output = Result<TokenPatch, String>> + 'static,
    ) {
        self.pending = Some(Box::pin(resolve));
    }
}

/// One ordered argument of a `TriggerMenu` command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerArgument {
    /// Name used in the completed command's argument map.
    pub name: SharedString,
    /// Optional caret hint. Defaults to the name in angle brackets.
    pub hint: Option<SharedString>,
    /// Whether the command requires a nonempty value.
    pub required: bool,
    /// Suggestions, or none for a free-text argument.
    pub items: Option<Vec<TriggerSuggestion>>,
    /// Whether unmatched typed text can supply the value.
    #[doc(alias = "allowCustomValue")]
    pub allow_custom_value: bool,
}

impl TriggerArgument {
    /// Creates an optional free-text argument.
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            hint: None,
            required: false,
            items: None,
            allow_custom_value: true,
        }
    }
}

/// An intermediate editor edit that enters or advances a command argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerArgumentEdit {
    /// UTF-8 byte range to replace.
    pub range: Range<usize>,
    /// Text to insert, with the caret left after it.
    pub replacement: String,
}

/// A completed `TriggerMenu` command with its accepted argument values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerCommandSelected {
    /// The final whole-command editor edit, also emitted as a `TriggerSelected` event.
    pub selection: TriggerSelected,
    /// Nonempty argument values, keyed by argument name.
    pub arguments: BTreeMap<String, String>,
}

#[derive(Debug)]
struct ArgumentFrame {
    prefix: String,
    value: Option<String>,
}

#[derive(Debug)]
struct Command {
    rule: usize,
    matched: TriggerMatch,
    item: TriggerSuggestion,
    arguments: Vec<TriggerArgument>,
    frames: Vec<ArgumentFrame>,
}

impl Command {
    fn argument(&self) -> &TriggerArgument {
        &self.arguments[self.frames.len() - 1]
    }

    fn start(&self) -> usize {
        self.matched.start + self.frames.last().unwrap().prefix.len()
    }
}

/// Reports a new query or an end to suggestions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerQueryChanged(pub Option<TriggerMatch>);

/// Reports a request to open or close a controlled menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerOpenRequested(pub bool);

/// The highlighted suggestion's value and position in the filtered list.
#[derive(Clone, Debug)]
pub struct TriggerHighlightChanged {
    /// The suggestion's value.
    pub value: SharedString,
    /// Zero-based position among the visible suggestions, including disabled rows.
    pub index: usize,
    /// The arrow keystroke, when keyboard movement caused the highlight.
    pub keystroke: Option<Keystroke>,
}

mod agent;
mod matching;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod modality_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod parity_tests;
use matching::{Dismissed, accepts, default_pattern, find, snapshot_edit};

type TriggerLoader = crate::trigger_menu::TriggerItemsLoader;

#[derive(Debug)]
struct TriggerExit {
    anchor: Bounds<Pixels>,
    items: Rc<[TriggerSuggestion]>,
    visible: Vec<usize>,
    groups: Vec<(Range<usize>, SharedString)>,
    separators: Vec<usize>,
    highlighted: Option<usize>,
    virtualized: bool,
    empty: bool,
}

/// Caret-anchored suggestions for an external GPUI editor.
///
/// Forward editor updates through [`Self::update_editor`] and key events through
/// [`Self::handle_key`]. Apply [`TriggerSelected`] edits in the editor. Mount the view
/// alongside the editor to render suggestions without transferring focus.
pub struct TriggerMenu {
    label: SharedString,
    parts: Option<TriggerMenuParts>,
    content: Option<crate::trigger_menu::TriggerMenuContent>,
    list: Option<crate::trigger_menu::TriggerMenuList>,
    item_select:
        HashMap<(SharedString, SharedString), Rc<crate::trigger_menu::OnTriggerMenuSelect>>,
    dismissible: bool,
    on_dismiss_attempt: Option<Rc<dyn Fn(crate::kernel::DismissAttemptDetails)>>,
    on_open_change: Option<Rc<OnTriggerMenuOpenChange>>,
    on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    on_query_change: Option<Rc<OnTriggerMenuQueryChange>>,
    on_highlight: Option<Rc<OnTriggerMenuHighlight>>,
    rejected_open: bool,
    pending_announcement: SharedString,
    pending_status: std::rc::Weak<PendingStatus>,
    status_request: Option<StatusRequest>,
    status_message: SharedString,
    status_task: Option<Task<()>>,
    shortcut: SharedString,
    command_arguments: HashMap<(SharedString, SharedString), Vec<TriggerArgument>>,
    command: Option<Command>,
    rules: Vec<TriggerDefinition>,
    loaders: HashMap<SharedString, TriggerLoader>,
    load_task: Option<Task<()>>,
    groups: HashMap<SharedString, Vec<(Range<usize>, SharedString)>>,
    separators: HashMap<SharedString, Vec<usize>>,
    empty_part: Option<bool>,
    unindexed: HashSet<SharedString>,
    unfiltered: HashSet<SharedString>,
    controlled_open: Option<bool>,
    requested_open: bool,
    pending_owner_close: Option<TriggerMenuChangeOptions>,
    panel_input: PanelInput,
    close_waiters: Vec<
        futures_channel::oneshot::Sender<
            crate::popups::PopupResult<
                (),
                crate::popups::PopupResultReason<TriggerMenuOpenChangeReason>,
            >,
        >,
    >,
    abort_tasks: Vec<Task<()>>,
    session: u64,
    exit_duration: Duration,
    pending_exit: Option<TriggerExit>,
    exit: Option<TriggerExit>,
    exit_task: Option<Task<()>>,
    load_status: AsyncOptionsStatus,
    load_level: Option<(usize, usize)>,
    load_error: Option<SharedString>,
    external_status: Option<AsyncOptionsStatus>,
    token_editor: Option<WeakEntity<TokenInput>>,
    editor_subscription: Option<Subscription>,
    editor_attachment: u64,
    external_editor: Option<Rc<dyn crate::text::TextEditorAdapter>>,
    external_window: Option<gpui::AnyWindowHandle>,
    token_kinds: HashMap<SharedString, SharedString>,
    on_select: Option<SelectHandler>,
    matched: Option<(usize, TriggerMatch)>,
    dismissed: Option<Dismissed>,
    patterns: HashMap<SharedString, fn(char) -> bool>,
    continuation: Option<(usize, usize)>,
    anchor: Bounds<Pixels>,
    position: Rc<crate::menu::MenuPosition>,
    editor_text: String,
    editor_caret: Option<usize>,
    visible: Vec<usize>,
    active: Option<usize>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    row_geometry: super::Geometry,
    virtual_rows: Option<(Pixels, gpui::UniformListScrollHandle)>,
    wrap: bool,
    auto_highlight: bool,
    announce_highlight: bool,
}

impl std::fmt::Debug for TriggerMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerMenu")
            .field("label", &self.label)
            .field("command_arguments", &self.command_arguments)
            .field("command", &self.command)
            .field("rules", &self.rules)
            .field("load_task", &self.load_task)
            .field("groups", &self.groups)
            .field("empty_part", &self.empty_part)
            .field("unindexed", &self.unindexed)
            .field("unfiltered", &self.unfiltered)
            .field("controlled_open", &self.controlled_open)
            .field("requested_open", &self.requested_open)
            .field("exit_duration", &self.exit_duration)
            .field("exit", &self.exit)
            .field("exit_task", &self.exit_task)
            .field("load_status", &self.load_status)
            .field("external_status", &self.external_status)
            .field("token_editor", &self.token_editor)
            .field("editor_subscription", &self.editor_subscription)
            .field("token_kinds", &self.token_kinds)
            .field("matched", &self.matched)
            .field("dismissed", &self.dismissed)
            .field("patterns", &self.patterns)
            .field("continuation", &self.continuation)
            .field("anchor", &self.anchor)
            .field("editor_text", &self.editor_text)
            .field("editor_caret", &self.editor_caret)
            .field("visible", &self.visible)
            .field("active", &self.active)
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .field("wrap", &self.wrap)
            .field("auto_highlight", &self.auto_highlight)
            .field("announce_highlight", &self.announce_highlight)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<TriggerHighlightChanged> for TriggerMenu {}
impl EventEmitter<TriggerArgumentEdit> for TriggerMenu {}
impl EventEmitter<TriggerCommandSelected> for TriggerMenu {}
impl EventEmitter<TriggerSelected> for TriggerMenu {}
impl EventEmitter<TriggerQueryChanged> for TriggerMenu {}
impl EventEmitter<TriggerOpenRequested> for TriggerMenu {}

impl Focusable for TriggerMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditorUpdate {
    UserInput,
    Programmatic,
    Selection,
}

impl TriggerMenu {
    /// Creates a trigger menu using the editor's focus handle.
    pub fn new(
        label: impl Into<SharedString>,
        rules: Vec<TriggerDefinition>,
        focus: FocusHandle,
    ) -> Self {
        Self {
            label: label.into(),
            parts: None,
            content: None,
            list: None,
            item_select: HashMap::new(),
            dismissible: true,
            on_dismiss_attempt: None,
            on_open_change: None,
            on_open_change_complete: None,
            on_query_change: None,
            on_highlight: None,
            rejected_open: false,
            pending_announcement: "Loading".into(),
            pending_status: std::rc::Weak::new(),
            status_request: None,
            status_message: SharedString::default(),
            status_task: None,
            shortcut: "ctrl+space".into(),
            command_arguments: HashMap::new(),
            command: None,
            rules,
            loaders: HashMap::new(),
            load_task: None,
            groups: HashMap::new(),
            separators: HashMap::new(),
            empty_part: None,
            unindexed: HashSet::new(),
            unfiltered: HashSet::new(),
            controlled_open: None,
            requested_open: false,
            pending_owner_close: None,
            panel_input: PanelInput::default(),
            close_waiters: Vec::new(),
            abort_tasks: Vec::new(),
            session: 0,
            exit_duration: Duration::ZERO,
            pending_exit: None,
            exit: None,
            exit_task: None,
            load_status: AsyncOptionsStatus::Idle,
            load_level: None,
            load_error: None,
            external_status: None,
            token_editor: None,
            editor_subscription: None,
            editor_attachment: 0,
            external_editor: None,
            external_window: None,
            token_kinds: HashMap::new(),
            on_select: None,
            matched: None,
            dismissed: None,
            patterns: HashMap::new(),
            continuation: None,
            anchor: Bounds::default(),
            position: Rc::default(),
            editor_text: String::new(),
            editor_caret: None,
            visible: Vec::new(),
            active: None,
            focus,
            scroll: ScrollHandle::new(),
            row_geometry: Default::default(),
            virtual_rows: None,
            wrap: true,
            auto_highlight: true,
            announce_highlight: false,
        }
    }

    /// Creates a native suggestion menu using app-owned elements.
    pub fn from_options(
        label: impl Into<SharedString>,
        focus: FocusHandle,
        options: TriggerMenuOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if options.debug && options.triggers.iter().any(|rule| rule.r#char.is_empty()) {
            eprintln!("TriggerMenu: a trigger with empty marker text cannot match");
        }
        let mut menu = Self::new(label, options.triggers, focus).parts(TriggerMenuParts::default());
        menu.pending_announcement = options.pending_announcement;
        menu.controlled_open = options.open;
        menu.dismissible = options.dismissible;
        menu.on_dismiss_attempt = options.on_dismiss_attempt;
        menu.on_open_change = options.on_open_change;
        menu.on_open_change_complete = options.on_open_change_complete;
        menu.on_query_change = options.on_query_change;
        menu.on_highlight = options.on_highlight;
        menu.on_select = options.on_select;
        menu.external_status = options.status;
        menu.auto_highlight = options.auto_highlight;
        menu.wrap = options.r#loop;
        menu.shortcut = options.shortcut;
        menu.empty_part = Some(true);
        if let Some(controller) = options.controller {
            menu = menu.controller(controller, cx);
        }
        if let Some(editor) = options.editor {
            menu.follow_editor(editor, window, cx);
        }
        menu
    }

    /// Sets the app element, native position and lifetime of the content.
    #[must_use]
    pub fn content(mut self, content: crate::trigger_menu::TriggerMenuContent) -> Self {
        self.content = Some(content);
        self
    }

    /// Replaces the app's suggestion-list element.
    #[must_use]
    pub fn list(mut self, list: crate::trigger_menu::TriggerMenuList) -> Self {
        self.list = Some(list);
        self
    }

    /// Supplies app-defined rows for a marker, ordered by their explicit indexes.
    #[must_use]
    pub fn items(
        mut self,
        marker: &str,
        items: impl IntoIterator<Item = crate::trigger_menu::TriggerMenuItem>,
    ) -> Self {
        let Some(id) = self
            .rules
            .iter()
            .position(|rule| rule.r#char.as_ref() == marker)
        else {
            return self;
        };
        let mut items = items.into_iter().map(|item| item.0).collect::<Vec<_>>();
        items.sort_by_key(|item| item.index.unwrap_or(usize::MAX));
        self.clear_row_bindings(id);
        let rule = &mut self.rules[id];
        rule.items = items
            .into_iter()
            .map(|props| {
                let mut item = TriggerSuggestion::new(props.value, props.label);
                item.disabled = props.disabled;
                item.keywords = props.keywords;
                if let Some(callback) = props.on_select {
                    self.item_select
                        .insert((rule.r#char.clone(), item.value.clone()), callback);
                }
                item
            })
            .collect();
        self
    }

    /// Supplies unstyled app elements for the menu's slots.
    #[must_use]
    pub fn parts(mut self, parts: TriggerMenuParts) -> Self {
        self.parts = Some(parts);
        self
    }

    /// Connects a controller to this menu's entity.
    #[must_use]
    pub fn controller(self, controller: TriggerMenuController, cx: &mut Context<Self>) -> Self {
        controller.0.replace(Some(cx.weak_entity()));
        self
    }

    /// Supplies a rule's query predicate.
    #[must_use]
    pub fn with_rule_pattern(mut self, rule: &crate::trigger_menu::TriggerRule) -> Self {
        if let Some(pattern) = rule.pattern {
            self.patterns.insert(rule.r#char.clone(), pattern);
        }
        self
    }

    /// Sets a marker's data entries, including optional groups and separators.
    #[must_use]
    pub fn with_data(mut self, marker: &str, data: TriggerMenuData) -> Self {
        if let Some(id) = self
            .rules
            .iter()
            .position(|rule| rule.r#char.as_ref() == marker)
        {
            self.replace_data(id, data);
        }
        self
    }

    fn clear_row_bindings(&mut self, id: usize) {
        let marker = &self.rules[id].r#char;
        self.item_select.retain(|(trigger, _), _| trigger != marker);
        self.unindexed.remove(marker);
        self.groups.remove(marker);
        self.separators.remove(marker);
        if self
            .matched
            .as_ref()
            .is_some_and(|(current, _)| *current == id)
        {
            self.row_geometry.borrow_mut().clear();
        }
    }

    fn replace_data(&mut self, id: usize, data: TriggerMenuData) {
        self.clear_row_bindings(id);
        let rule = &mut self.rules[id];
        let marker = &rule.r#char;
        let mut items = Vec::with_capacity(data.len());
        let mut groups = Vec::new();
        let mut separators = Vec::new();
        for entry in data {
            match entry {
                TriggerMenuDataEntry::Item(item) => items.push(item),
                TriggerMenuDataEntry::Text(text) => {
                    items.push(TriggerSuggestion::new(text.clone(), text))
                }
                TriggerMenuDataEntry::Group(group) => {
                    let start = items.len();
                    items.extend(group.items);
                    if items.len() != start {
                        groups.push((start..items.len(), group.label));
                    }
                }
                TriggerMenuDataEntry::Separator if !items.is_empty() => {
                    separators.push(items.len())
                }
                TriggerMenuDataEntry::Separator => {}
            }
        }
        rule.items = items;
        // A trailing separator has no following visible option.
        separators.retain(|&boundary| boundary < rule.items.len());
        if !groups.is_empty() || !separators.is_empty() {
            self.groups.insert(marker.clone(), groups);
            self.separators.insert(marker.clone(), separators);
        }
    }

    /// Retains the filtered rows for this long after the menu closes.
    #[must_use]
    pub fn with_exit_duration(mut self, duration: Duration) -> Self {
        self.exit_duration = duration;
        self
    }

    fn exit_snapshot(&self) -> Option<TriggerExit> {
        (self.is_open()
            && (!self.exit_duration.is_zero() || self.controlled_open == Some(true))
            && self.pending_exit.is_none())
        .then(|| TriggerExit {
            anchor: self.anchor,
            items: self
                .visible
                .iter()
                .map(|&index| self.suggestions()[index].clone())
                .collect(),
            visible: self.visible.clone(),
            groups: self.suggestion_groups().unwrap_or_default().to_vec(),
            separators: self.suggestion_separators().to_vec(),
            highlighted: self
                .active
                .and_then(|active| self.visible.iter().position(|&item| item == active)),
            virtualized: self.can_virtualize(),
            empty: self.visible.is_empty() && *self.loading() == AsyncOptionsStatus::Idle,
        })
    }

    fn update_exit(&mut self, snapshot: Option<TriggerExit>, cx: &mut Context<Self>) {
        if self.pending_owner_close.is_some() {
            if let Some(snapshot) = snapshot {
                self.pending_exit.get_or_insert(snapshot);
            }
        } else if self.is_open() {
            self.exit.take();
            self.exit_task.take();
        } else if !self.exit_duration.is_zero()
            && let Some(snapshot) = snapshot
        {
            self.exit = Some(snapshot);
            let timer = cx.background_executor().timer(self.exit_duration);
            self.exit_task = Some(cx.spawn(async move |menu, cx| {
                timer.await;
                _ = menu.update(cx, |menu, cx| {
                    menu.exit.take();
                    cx.notify();
                });
            }));
        }
    }

    /// Keeps all static suggestions visible while a marker's query changes.
    #[must_use]
    pub fn without_filter(mut self, marker: impl Into<SharedString>) -> Self {
        self.unfiltered.insert(marker.into());
        self
    }

    /// Lets the caller approve requests to open and close.
    #[must_use]
    pub fn with_controlled_open(mut self, open: bool) -> Self {
        self.controlled_open = Some(open);
        self
    }

    /// Applies the caller's open state after a controlled request.
    pub fn set_controlled_open(&mut self, open: bool, cx: &mut Context<Self>) {
        let previous = self.matched().cloned();
        let exit = if open {
            None
        } else {
            self.pending_exit.take().or_else(|| self.exit_snapshot())
        };
        self.controlled_open = Some(open);
        if !open {
            let close = self.pending_owner_close.take().unwrap_or_default();
            self.finish_session(&close);
            self.active = None;
            self.announce_highlight = false;
        } else if self.auto_highlight && self.active.is_none() {
            let first = self.enabled().next();
            self.active = first;
        }
        self.rejected_open = false;
        self.update_exit(exit, cx);
        let current = self.matched().cloned();
        if previous != current {
            cx.emit(TriggerQueryChanged(current));
        }
        cx.notify();
    }

    fn sync_open_request(&mut self, preapproved: bool, cx: &mut Context<Self>) {
        self.sync_open_request_with(
            preapproved,
            TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::InputChange),
                event: None,
            },
            cx,
        );
    }

    fn sync_open_request_with(
        &mut self,
        preapproved: bool,
        options: TriggerMenuChangeOptions,
        cx: &mut Context<Self>,
    ) {
        let open = self.wants_open();
        if open != self.requested_open {
            if open {
                self.pending_owner_close = None;
                self.pending_exit = None;
                self.panel_input = PanelInput {
                    pointer: options
                        .event
                        .as_ref()
                        .is_some_and(|event| crate::kernel::pointer_modality(event.source(), None)),
                    ..Default::default()
                };
            } else if self.controlled_open == Some(true) {
                self.pending_owner_close = Some(options.clone());
            } else {
                self.finish_session(&options);
            }
            self.requested_open = open;
            self.rejected_open = open && !preapproved && self.refuses_open_change(true, options);
            if self.rejected_open {
                return;
            }
            if self.controlled_open.is_some() {
                cx.emit(TriggerOpenRequested(open));
            } else if let Some(complete) = &self.on_open_change_complete {
                complete(open);
            }
        }
    }

    /// Sets the stateless per-character predicate for a trigger's query.
    #[must_use]
    pub fn with_query_pattern(
        mut self,
        marker: impl Into<SharedString>,
        pattern: fn(char) -> bool,
    ) -> Self {
        self.patterns.insert(marker.into(), pattern);
        self
    }

    pub(crate) fn editor_focus(&self, cx: &App) -> FocusHandle {
        self.external_editor
            .as_ref()
            .and_then(|editor| editor.element(cx))
            .unwrap_or_else(|| self.focus.clone())
    }

    /// Follows a native text editor adapter until another editor is attached.
    /// Cancelling the close of an open menu keeps the current editor attached.
    pub fn follow_editor(
        &mut self,
        editor: Rc<dyn crate::text::TextEditorAdapter>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let replacing = self.token_editor.is_some()
            || self
                .external_editor
                .as_ref()
                .is_some_and(|old| !Rc::ptr_eq(old, &editor));
        if replacing && !self.try_reset_editor_match(cx) {
            return;
        }
        self.editor_attachment = self.editor_attachment.wrapping_add(1);
        let attachment = self.editor_attachment;
        self.editor_subscription.take();
        self.token_editor = None;
        self.external_window = Some(window.window_handle());
        self.external_editor = Some(editor.clone());
        let handle = window.window_handle();
        let menu = cx.weak_entity();
        self.editor_subscription = editor.subscribe(
            Box::new(move |change, cx| {
                let menu = menu.clone();
                cx.defer(move |cx| {
                    _ = handle.update(cx, |_, window, cx| {
                        _ = menu.update(cx, |menu, cx| {
                            // A callback may already be queued when its editor is detached.
                            if menu.editor_attachment == attachment
                                && let Some(editor) = &menu.external_editor
                                && !editor.composing(cx)
                            {
                                let update = match change {
                                    crate::text::EditorChange::Selection => EditorUpdate::Selection,
                                    crate::text::EditorChange::Input { user: true, .. }
                                    | crate::text::EditorChange::CompositionEnd => {
                                        EditorUpdate::UserInput
                                    }
                                    _ => EditorUpdate::Programmatic,
                                };
                                menu.sync_external_editor(window, update, cx);
                            }
                        });
                    });
                });
            }),
            cx,
        );
        self.sync_external_editor(window, EditorUpdate::Programmatic, cx);
    }

    fn sync_external_editor(
        &mut self,
        window: &Window,
        update: EditorUpdate,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &self.external_editor else {
            return;
        };
        let Some((selection, (text, 0))) =
            editor
                .selection(window, cx)
                .zip(editor.text_before(usize::MAX, window, cx))
        else {
            self.editor_caret = None;
            self.end_caret_match(self.exit_snapshot(), cx);
            return;
        };
        let bounds = editor
            .rect_at(selection.end, cx)
            .map_or(self.anchor, |rect| {
                Bounds::new(
                    gpui::point(rect.x, rect.y),
                    gpui::size(rect.width, rect.height),
                )
            });
        self.sync_editor(&text, selection.start..selection.end, bounds, update, cx);
    }

    // A missing selection or a caret leaving the trigger ends the match.
    // Unlike Escape, it does not suppress later typing in the same range.
    fn end_caret_match(&mut self, exit: Option<TriggerExit>, cx: &mut Context<Self>) {
        if self.matched.is_none() {
            return;
        }
        let options = TriggerMenuChangeOptions {
            reason: Some(TriggerMenuOpenChangeReason::CaretMove),
            event: None,
        };
        let open = self.is_open();
        let had_match = self.matched().is_some();
        if open
            && self.pending_owner_close.is_none()
            && self.refuses_open_change(false, options.clone())
        {
            return;
        }
        self.matched = None;
        self.command = None;
        self.continuation = None;
        self.cancel_load();
        self.refresh_with_options(options, cx);
        self.update_exit(exit, cx);
        if had_match {
            cx.emit(TriggerQueryChanged(None));
        }
        cx.notify();
    }

    /// Applies token selections directly to this editor. Continue forwarding editor snapshots and keys.
    #[must_use]
    pub fn with_token_editor(mut self, editor: &Entity<TokenInput>) -> Self {
        self.token_editor = Some(editor.downgrade());
        self
    }

    fn try_reset_editor_match(&mut self, cx: &mut Context<Self>) -> bool {
        // A closed menu or an already approved close has no proposal to veto.
        let needs_close = self.is_open() && self.pending_owner_close.is_none();
        let dismissed = self.dismiss_with_options(Default::default(), cx);
        if needs_close && !dismissed {
            return false;
        }
        self.cancel_load();
        self.command = None;
        self.continuation = None;
        self.matched = None;
        self.dismissed = None;
        self.editor_caret = None;
        self.editor_text.clear();
        self.refresh(cx);
        true
    }

    /// Follows a token editor's edits until detached. Forward caret-only moves and keys separately.
    /// Cancelling the close of an open menu prevents replacement or detachment.
    pub fn follow_token_editor(
        &mut self,
        editor: Option<&Entity<TokenInput>>,
        cx: &mut Context<Self>,
    ) {
        if !self.try_reset_editor_match(cx) {
            return;
        }
        self.editor_subscription.take();
        self.external_editor = None;
        self.external_window = None;
        self.token_editor = editor.map(Entity::downgrade);
        if let Some(editor) = editor {
            self.sync_token_editor(editor, false, cx);
            self.editor_subscription = Some(cx.subscribe(
                editor,
                |menu, editor, event: &TokenChanged, cx| {
                    let user_edit = !matches!(
                        event.reason,
                        TokenEdit::Imperative | TokenEdit::Completion | TokenEdit::Reset
                    );
                    let completing =
                        event.reason == TokenEdit::Completion && menu.continuation.is_some();
                    menu.sync_token_editor(&editor, user_edit || completing, cx);
                },
            ));
        }
        cx.notify();
    }

    fn sync_token_editor(
        &mut self,
        editor: &Entity<TokenInput>,
        user_edit: bool,
        cx: &mut Context<Self>,
    ) {
        let editor = editor.read(cx);
        let text = editor.offset_text();
        let selection = editor.selection();
        let byte_at = |scalar| {
            text.char_indices()
                .nth(scalar)
                .map_or(text.len(), |(byte, _)| byte)
        };
        self.sync_editor(
            &text,
            byte_at(selection.start)..byte_at(selection.end),
            editor.caret_bounds().unwrap_or(self.anchor),
            if user_edit {
                EditorUpdate::UserInput
            } else {
                EditorUpdate::Programmatic
            },
            cx,
        );
    }

    /// Overrides the token kind for a marker. The default kind is "mention".
    #[must_use]
    pub fn with_token_kind(
        mut self,
        marker: impl Into<SharedString>,
        kind: impl Into<SharedString>,
    ) -> Self {
        self.token_kinds.insert(marker.into(), kind.into());
        self
    }

    /// Handles a selection before its default insertion, with optional asynchronous token resolution.
    #[must_use]
    #[doc(alias = "onSelect")]
    pub fn on_select(mut self, handler: impl Fn(&mut TriggerMenuSelectDetails) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// Updates an externally managed status, including when the query has no rows.
    /// Pass `None` to use the current loader's status.
    pub fn set_status(
        &mut self,
        status: impl Into<Option<AsyncOptionsStatus>>,
        cx: &mut Context<Self>,
    ) {
        let previous = self.matched().cloned();
        let exit = self.exit_snapshot();
        self.external_status = status.into();
        self.sync_open_request(false, cx);
        self.update_exit(exit, cx);
        let current = self.matched().cloned();
        if previous != current {
            cx.emit(TriggerQueryChanged(current));
        }
        cx.notify();
    }

    /// Loads results for the given trigger marker after 150 ms of debounce.
    /// A superseding query or dismissal drops the outstanding loader future.
    #[must_use]
    pub fn with_loader<F>(
        mut self,
        marker: impl Into<SharedString>,
        load: impl Fn(String) -> F + 'static,
    ) -> Self
    where
        F: Future<Output = Result<TriggerMenuData, SharedString>> + 'static,
    {
        self.loaders
            .insert(marker.into(), Rc::new(move |query| Box::pin(load(query))));
        self
    }

    /// Returns the current trigger's loader status.
    #[must_use]
    pub fn loading(&self) -> &AsyncOptionsStatus {
        self.external_status.as_ref().unwrap_or(&self.load_status)
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        let previous_level = self.load_level;
        self.cancel_load();
        let Some((id, expected)) = self.candidate().cloned() else {
            return;
        };
        let Some(loader) = self
            .loaders
            .get(&expected.trigger)
            .filter(|_| self.command.is_none())
            .cloned()
        else {
            return;
        };
        let level = (id, expected.start);
        if previous_level != Some(level) {
            self.replace_data(id, Vec::new());
        }
        self.load_level = Some(level);
        self.load_status = AsyncOptionsStatus::Loading;
        let debounce = cx.background_executor().timer(Duration::from_millis(150));
        self.load_task = Some(cx.spawn(async move |view, cx| {
            debounce.await;
            let result = loader(expected.query.clone()).await;
            _ = view.update(cx, |this, cx| {
                this.load_task.take();
                let previous = this.matched().cloned();
                this.load_status = match result {
                    Ok(items) => {
                        this.replace_data(id, items);
                        AsyncOptionsStatus::Idle
                    }
                    Err(error) => {
                        this.load_error = Some(error);
                        AsyncOptionsStatus::Error
                    }
                };
                this.refresh(cx);
                if previous.is_some() && !this.is_open() {
                    cx.emit(TriggerQueryChanged(None));
                }
                cx.notify();
            });
        }));
    }

    fn cancel_load(&mut self) {
        self.load_task.take();
        self.load_status = AsyncOptionsStatus::Idle;
        self.load_level = None;
        self.load_error = None;
    }

    /// Sets whether arrow movement wraps and the first enabled match starts highlighted.
    #[must_use]
    pub fn with_keyboard_options(mut self, wrap: bool, auto_highlight: bool) -> Self {
        self.wrap = wrap;
        self.auto_highlight = auto_highlight;
        self
    }

    /// Uses a native uniform list for ungrouped suggestions. Rows share one height.
    #[must_use]
    pub fn with_virtualized_rows(mut self, row_height: Pixels) -> Self {
        self.virtual_rows = Some((row_height.max(px(1.)), gpui::UniformListScrollHandle::new()));
        self
    }

    /// Assigns ordered arguments to the suggestion with this marker and value.
    ///
    /// Apply [`TriggerArgumentEdit`] immediately in the editor, then forward the updated
    /// caret snapshot. Apply the final edit from [`TriggerSelected`].
    #[must_use]
    pub fn with_command_arguments(
        mut self,
        marker: impl Into<SharedString>,
        value: impl Into<SharedString>,
        arguments: Vec<TriggerArgument>,
    ) -> Self {
        self.command_arguments
            .insert((marker.into(), value.into()), arguments);
        self
    }

    /// Returns the active argument, including when there are no suggestions.
    pub fn argument(&self) -> Option<&TriggerArgument> {
        self.candidate()?;
        self.command.as_ref().map(Command::argument)
    }

    fn accepts_free_text(&self) -> bool {
        self.argument()
            .is_some_and(|argument| argument.items.is_none())
    }

    /// Replaces the current argument's suggestions if the query snapshot still matches.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a current argument always belongs
    /// to an active command.
    pub fn set_argument_items(
        &mut self,
        name: &str,
        expected: &TriggerMatch,
        items: Vec<TriggerSuggestion>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.matched() != Some(expected)
            || self.argument().is_none_or(|arg| arg.name.as_ref() != name)
        {
            return false;
        }
        let command = self.command.as_mut().unwrap();
        let index = command.frames.len() - 1;
        command.arguments[index].items = Some(items);
        self.refresh(cx);
        cx.notify();
        true
    }

    fn suggestions(&self) -> &[TriggerSuggestion] {
        if let Some(command) = &self.command {
            return command.argument().items.as_deref().unwrap_or_default();
        }
        self.matched
            .as_ref()
            .map_or(&[], |(id, _)| self.rules[*id].items.as_slice())
    }

    fn argument_match(&mut self, text: &str, caret: usize) -> Option<(usize, TriggerMatch)> {
        let command = self.command.as_mut()?;
        let typed = text.get(command.matched.start..caret)?;
        while !typed.starts_with(&command.frames.last()?.prefix) {
            command.frames.pop();
        }
        let start = command.start();
        let query = text.get(start..caret)?;
        (!query.contains(['\n', '\r'])).then(|| {
            (
                command.rule,
                TriggerMatch {
                    trigger: command.matched.trigger.clone(),
                    start,
                    end: caret,
                    query: query.to_owned(),
                },
            )
        })
    }

    /// Returns the match currently offering suggestions.
    #[must_use]
    pub fn matched(&self) -> Option<&TriggerMatch> {
        self.candidate()
            .filter(|_| {
                self.argument().is_some() || (self.is_open() && self.pending_owner_close.is_none())
            })
            .map(|(_, matched)| matched)
    }

    fn candidate(&self) -> Option<&(usize, TriggerMatch)> {
        self.matched
            .as_ref()
            .filter(|(id, matched)| !self.is_dismissed(*id, matched))
    }

    fn is_dismissed(&self, id: usize, matched: &TriggerMatch) -> bool {
        self.dismissed
            .as_ref()
            .is_some_and(|dismissed| dismissed.rule == id && dismissed.range.start == matched.start)
    }

    /// Whether the suggestion popup is open. Free-text argument input remains active without it.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.controlled_open != Some(false)
            && !self.rejected_open
            && (self.wants_open() || self.pending_owner_close.is_some())
    }

    fn wants_open(&self) -> bool {
        self.candidate().is_some_and(|(id, matched)| {
            !self.accepts_free_text()
                && (!self.visible.is_empty()
                    || *self.loading() != AsyncOptionsStatus::Idle
                    || self.empty_part.unwrap_or_else(|| {
                        self.rules[*id].items.is_empty()
                            && !self.loaders.contains_key(&matched.trigger)
                    }))
        })
    }

    /// Updates the editor snapshot. Selection and caret offsets are UTF-8 bytes.
    /// The caret rectangle uses window coordinates.
    pub fn update_editor(
        &mut self,
        text: &str,
        selection: Range<usize>,
        caret: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.sync_editor(text, selection, caret, EditorUpdate::UserInput, cx);
    }

    /// Synchronizes a programmatic editor update without opening suggestions.
    pub fn sync_editor_without_opening(
        &mut self,
        text: &str,
        selection: Range<usize>,
        caret: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.sync_editor(text, selection, caret, EditorUpdate::Programmatic, cx);
    }

    fn sync_editor(
        &mut self,
        text: &str,
        selection: Range<usize>,
        caret: Bounds<Pixels>,
        update: EditorUpdate,
        cx: &mut Context<Self>,
    ) {
        let user_edit = update == EditorUpdate::UserInput;
        let exit = self.exit_snapshot();
        self.editor_caret = selection.is_empty().then_some(selection.end);
        let text_changed = self.editor_text != text;
        let previous = self.matched().cloned();
        if text_changed {
            if let Some(dismissed) = self.dismissed.take() {
                let (range, inserted) = snapshot_edit(&self.editor_text, text);
                self.dismissed = dismissed.map_edit(range, inserted);
            }
            text.clone_into(&mut self.editor_text);
        }
        let anchor_changed = self.anchor != caret;
        self.anchor = caret;
        let argument = selection
            .is_empty()
            .then(|| self.argument_match(text, selection.end))
            .flatten();
        if argument.is_none() {
            self.command = None;
        }
        let result = if argument.is_some() {
            argument
        } else if selection.is_empty() {
            find(text, selection.end, 0, &self.rules, &self.patterns).or_else(|| {
                let (id, start) = self.continuation?;
                let query = text.get(start..selection.end)?;
                accepts(
                    query,
                    &self.rules[id],
                    self.patterns
                        .get(&self.rules[id].r#char)
                        .copied()
                        .unwrap_or(default_pattern),
                )
                .then(|| {
                    (
                        id,
                        TriggerMatch {
                            trigger: self.rules[id].r#char.clone(),
                            start,
                            end: selection.end,
                            query: query.to_string(),
                        },
                    )
                })
            })
        } else {
            None
        };
        let result = result.filter(|(id, matched)| {
            (user_edit && text_changed)
                || self.matched.as_ref().is_some_and(|(old_id, old)| {
                    id == old_id
                        && matched.start == old.start
                        && (previous.is_some()
                            || self.controlled_open == Some(false)
                            || self.is_dismissed(*id, matched))
                })
        });
        if !text_changed
            && result
                .as_ref()
                .is_none_or(|(id, matched)| !self.is_dismissed(*id, matched))
        {
            self.dismissed = None;
        }
        // External adapters return only the prefix before the caret, so a
        // selection move can change that string without editing the document.
        if result.is_none()
            && previous.is_some()
            && (!text_changed || update == EditorUpdate::Selection)
        {
            self.end_caret_match(exit, cx);
            return;
        }
        if result.is_none() {
            self.continuation = None;
        }
        if self.matched != result {
            let previous_query = self
                .candidate()
                .map_or("", |(_, matched)| matched.query.as_str());
            let changed_query = result.as_ref().is_some_and(|(id, matched)| {
                !self.is_dismissed(*id, matched) && matched.query != previous_query
            });
            self.matched = result;
            if changed_query {
                let reason = if user_edit {
                    TriggerMenuQueryChangeReason::InputChange
                } else {
                    TriggerMenuQueryChangeReason::Imperative
                };
                self.report_query(reason, None);
            }
            self.start_load(cx);
            self.refresh(cx);
        }
        self.update_exit(exit, cx);
        let current = self.matched().cloned();
        if previous != current {
            cx.emit(TriggerQueryChanged(current));
        }
        if previous != self.matched().cloned() || anchor_changed {
            cx.notify();
        }
    }

    fn report_query(
        &self,
        reason: TriggerMenuQueryChangeReason,
        event: Option<crate::kernel::InputEvent>,
    ) {
        let (Some(callback), Some((_, matched))) = (&self.on_query_change, self.candidate()) else {
            return;
        };
        let kernel_reason = match reason {
            TriggerMenuQueryChangeReason::InputChange => crate::kernel::ChangeReason::InputChange,
            TriggerMenuQueryChangeReason::Imperative => crate::kernel::ChangeReason::Imperative,
            TriggerMenuQueryChangeReason::ItemPress => crate::kernel::ChangeReason::ItemPress,
        };
        crate::kernel::dispatch(
            &matched.query,
            crate::kernel::EventDetails {
                source: kernel_reason.source(
                    event.as_ref().map(crate::kernel::InputEvent::source),
                    Default::default(),
                ),
                reason,
                event,
            },
            |query, change| {
                callback(
                    query,
                    TriggerMenuQueryChangeDetails {
                        trigger: &matched.trigger,
                        argument: self
                            .command
                            .as_ref()
                            .map(|command| command.argument().name.as_ref()),
                        change,
                    },
                )
            },
        );
    }

    /// Updates the mounted rows and empty-state presence together after a view update.
    ///
    /// An empty-state part keeps any matching trigger open even when no rows match.
    pub fn set_parts(
        &mut self,
        marker: &str,
        items: Vec<TriggerSuggestion>,
        empty_part: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(rule) = self
            .rules
            .iter()
            .position(|rule| rule.r#char.as_ref() == marker)
        else {
            return false;
        };
        let previous = self.matched().cloned();
        let exit = self.exit_snapshot();
        self.empty_part = Some(empty_part);
        self.clear_row_bindings(rule);
        self.rules[rule].items = items;
        self.unindexed.insert(self.rules[rule].r#char.clone());
        self.refresh(cx);
        self.update_exit(exit, cx);
        let current = self.matched().cloned();
        if previous != current {
            cx.emit(TriggerQueryChanged(current));
        }
        cx.notify();
        true
    }

    /// Replaces a trigger's available items, for instance when a loader completes.
    /// Pass the query that produced the results to discard stale responses.
    pub fn set_items(
        &mut self,
        expected: &TriggerMatch,
        items: TriggerMenuData,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_open() {
            return false;
        }
        let Some((id, _)) = self
            .matched
            .as_ref()
            .filter(|(_, matched)| matched == expected)
        else {
            return false;
        };
        if self.command.is_some() {
            return false;
        }
        let id = *id;
        let exit = self.exit_snapshot();
        self.replace_data(id, items);
        self.refresh(cx);
        self.update_exit(exit, cx);
        if !self.is_open() {
            cx.emit(TriggerQueryChanged(None));
        }
        cx.notify();
        true
    }

    /// Dismisses suggestions until the caret leaves the match or Ctrl+Space reopens it.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.dismiss_with_options(TriggerMenuChangeOptions::default(), cx);
    }

    /// Requests dismissal while preserving the gesture and reason.
    pub fn dismiss_with_options(
        &mut self,
        options: TriggerMenuChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        let dismissal_reason = match options.reason {
            Some(TriggerMenuOpenChangeReason::EscapeKey) => {
                Some(crate::kernel::DismissAttemptReason::EscapeKey)
            }
            Some(TriggerMenuOpenChangeReason::OutsidePress) => {
                Some(crate::kernel::DismissAttemptReason::OutsidePress)
            }
            _ => None,
        };
        let open = self.is_open() && self.pending_owner_close.is_none();
        let closed_escape = options.reason == Some(TriggerMenuOpenChangeReason::EscapeKey);
        if self.candidate().is_none()
            || (!open
                && self.argument().is_none()
                && (!closed_escape || self.pending_owner_close.is_some()))
        {
            return false;
        }
        if !self.dismissible
            && matches!(
                options.reason,
                Some(
                    TriggerMenuOpenChangeReason::FocusOut | TriggerMenuOpenChangeReason::WindowBlur
                )
            )
        {
            return false;
        }
        if !self.dismissible
            && (open || !closed_escape)
            && let Some(reason) = dismissal_reason
        {
            if let Some(callback) = &self.on_dismiss_attempt {
                callback(crate::kernel::DismissAttemptDetails {
                    reason,
                    event: options.event,
                });
            }
            return false;
        }
        if open && self.refuses_open_change(false, options.clone()) {
            return false;
        }

        if let Some((id, matched)) = &self.matched {
            let exit = self.exit_snapshot();
            self.dismissed = Some(Dismissed {
                rule: *id,
                range: matched.range(),
                marker_len: (matched.range().len() - matched.query.len())
                    .max(usize::from(self.command.is_some())),
            });
            self.cancel_load();
            self.sync_open_request_with(true, options, cx);
            self.update_exit(exit, cx);
            cx.emit(TriggerQueryChanged(None));
            cx.notify();
            return true;
        }
        false
    }

    fn refuses_open_change(&self, open: bool, options: TriggerMenuChangeOptions) -> bool {
        let reason = options
            .reason
            .unwrap_or(TriggerMenuOpenChangeReason::Imperative);
        let trigger = self
            .matched
            .as_ref()
            .map(|(_, matched)| matched.trigger.as_ref());
        self.on_open_change.as_ref().is_some_and(|callback| {
            let source = options.event.as_ref().map_or(
                crate::kernel::ChangeSource::Programmatic,
                crate::kernel::InputEvent::source,
            );
            crate::kernel::dispatch(
                &open,
                crate::kernel::EventDetails {
                    reason,
                    event: options.event,
                    source,
                },
                |open, details| callback(*open, trigger, details),
            )
        })
    }

    fn finish_session(&mut self, options: &TriggerMenuChangeOptions) {
        self.panel_input = PanelInput::default();
        self.position = Rc::default();
        self.session = self.session.wrapping_add(1);
        self.abort_tasks.clear();
        for waiter in self.close_waiters.drain(..) {
            _ = waiter.send(options.result());
        }
    }

    pub(crate) fn open_for_result(
        &mut self,
        mut options: crate::trigger_menu::TriggerMenuOpenOptions,
        send: futures_channel::oneshot::Sender<
            crate::popups::PopupResult<
                (),
                crate::popups::PopupResultReason<TriggerMenuOpenChangeReason>,
            >,
        >,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = TriggerMenuChangeOptions {
            reason: options.reason,
            event: options.event,
        };
        let marker = options
            .trigger
            .or_else(|| self.rules.first().map(|rule| rule.r#char.clone()));
        if options
            .signal
            .as_mut()
            .is_some_and(|signal| matches!(signal.try_recv(), Ok(Some(()))))
            || !marker.is_some_and(|marker| {
                !marker.is_empty() && self.open_at_caret(marker, change.clone(), window, cx)
            })
        {
            _ = send.send(change.result());
            return;
        }
        self.close_waiters.retain(|waiter| !waiter.is_canceled());
        self.close_waiters.push(send);
        if let Some(signal) = options.signal {
            let session = self.session;
            self.abort_tasks.push(cx.spawn(async move |menu, cx| {
                if signal.await.is_ok() {
                    _ = menu.update(cx, |menu, cx| {
                        if menu.session == session {
                            menu.dismiss(cx);
                        }
                    });
                }
            }));
        }
    }

    fn open_at_caret(
        &mut self,
        marker: SharedString,
        change: TriggerMenuChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let token = self.token_editor.as_ref().and_then(WeakEntity::upgrade);
        let editor = self.external_editor.clone();
        if let Some(token) = &token {
            token.read(cx).focus_handle(cx).focus(window, cx);
            self.sync_token_editor(token, false, cx);
        } else if let Some(editor) = &editor {
            if let Some(handle) = editor.element(cx) {
                handle.focus(window, cx);
            }
            if editor.selection(window, cx).is_none() {
                return false;
            }
            self.sync_external_editor(window, EditorUpdate::Programmatic, cx);
        } else {
            return false;
        }
        let Some(at) = self.editor_caret else {
            return false;
        };
        let current = find(&self.editor_text, at, 0, &self.rules, &self.patterns);
        if current.as_ref().is_none_or(|(_, m)| m.trigger != marker) {
            if let Some(token) = &token {
                let offset = self.editor_text[..at].chars().count();
                let text = crate::inputs::TokenSegment::Text(marker.to_string());
                if !token.update(cx, |token, cx| {
                    token.replace_range(offset..offset, vec![text], cx)
                }) {
                    return false;
                }
                self.sync_token_editor(token, false, cx);
            } else if let Some(editor) = editor {
                editor.replace(
                    (at..at).into(),
                    marker.to_string().into(),
                    Default::default(),
                    window,
                    cx,
                );
                self.sync_external_editor(window, EditorUpdate::Programmatic, cx);
            }
        }
        if self.is_open() {
            return true;
        }
        self.matched = None;
        self.reopen_with_options(change, cx)
    }

    /// Explicitly requests suggestions at the current caret, including after a selection move.
    pub fn reopen(&mut self, cx: &mut Context<Self>) -> bool {
        self.reopen_with_options(TriggerMenuChangeOptions::default(), cx)
    }

    pub(crate) fn reopen_with_options(
        &mut self,
        options: TriggerMenuChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_open() && self.pending_owner_close.is_none() {
            return false;
        }
        let needs_query = self.candidate().is_none();
        if self.matched.is_none() {
            self.matched = self
                .editor_caret
                .and_then(|caret| find(&self.editor_text, caret, 0, &self.rules, &self.patterns));
        }
        if self.matched.is_none() {
            return false;
        }
        self.dismissed = None;
        if needs_query
            && self
                .candidate()
                .is_some_and(|(_, matched)| !matched.query.is_empty())
        {
            self.report_query(
                TriggerMenuQueryChangeReason::Imperative,
                options.event.clone(),
            );
        }
        self.rejected_open = false;
        self.requested_open = false;
        self.start_load(cx);
        self.refresh_with_options(options, cx);
        if !self.is_open() {
            return self.requested_open && !self.rejected_open;
        }
        self.update_exit(None, cx);
        cx.emit(TriggerQueryChanged(self.matched().cloned()));
        cx.notify();
        true
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.refresh_with_options(
            TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::InputChange),
                event: None,
            },
            cx,
        );
    }

    fn refresh_with_options(&mut self, options: TriggerMenuChangeOptions, cx: &mut Context<Self>) {
        self.visible.clear();
        if let Some((id, matched)) = &self.matched {
            let rule = &self.rules[*id];
            let remote = self.command.is_none() && self.loaders.contains_key(&matched.trigger);
            let unfiltered = remote || self.unfiltered.contains(&rule.r#char);
            let scorer = rule.filter.scorer(&matched.query);
            let mut ranked = self
                .suggestions()
                .iter()
                .enumerate()
                .filter_map(|(index, item)| {
                    let score = if unfiltered {
                        1.
                    } else {
                        scorer(&crate::lists::ListItem {
                            value: item.value.clone().into(),
                            label: item.label.clone(),
                            keywords: item.keywords.clone(),
                            disabled: item.disabled,
                        })
                    };
                    (score > 0.).then_some((index, score))
                })
                .collect::<Vec<_>>();
            if !unfiltered && matches!(rule.filter, crate::lists::ListFilter::Rank(_)) {
                let groups = self.groups.get(&rule.r#char);
                let group_start = |index: usize| {
                    groups
                        .and_then(|groups| {
                            groups.iter().find_map(|(range, _)| {
                                range.contains(&index).then_some(range.start)
                            })
                        })
                        .unwrap_or(index)
                };
                if groups.is_some_and(|groups| !groups.is_empty()) {
                    ranked.sort_by(|a, b| {
                        group_start(a.0)
                            .cmp(&group_start(b.0))
                            .then_with(|| b.1.total_cmp(&a.1))
                    });
                } else {
                    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
                }
            }
            self.visible = ranked
                .into_iter()
                .take(rule.max_visible.unwrap_or(usize::MAX))
                .map(|(index, _)| index)
                .collect();
        }
        self.active = if self.auto_highlight {
            self.enabled().next()
        } else {
            None
        };
        self.announce_highlight = false;
        if let Some((_, scroll)) = &self.virtual_rows
            && !self.visible.is_empty()
        {
            scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        }
        self.sync_open_request_with(false, options, cx);
        self.emit_highlight(None, cx);
    }

    fn emit_highlight(&self, keystroke: Option<Keystroke>, cx: &mut Context<Self>) {
        if self.is_open()
            && let Some(active) = self.active
            && let Some(index) = self.visible.iter().position(|&item| item == active)
        {
            let value = &self.suggestions()[active].value;
            if let Some(callback) = &self.on_highlight {
                callback(
                    Some(value),
                    crate::lists::ListHighlightDetails {
                        index: Some(index),
                        event: keystroke.clone().map(|keystroke| {
                            crate::kernel::InputEvent::Key(KeyDownEvent {
                                keystroke,
                                is_held: false,
                                prefer_character_input: false,
                            })
                        }),
                    },
                );
            }
            cx.emit(TriggerHighlightChanged {
                value: value.clone(),
                index,
                keystroke,
            });
        }
    }

    fn enabled(&self) -> impl Iterator<Item = usize> + '_ {
        self.visible
            .iter()
            .copied()
            .filter(|&item| !self.suggestions()[item].disabled)
    }

    /// Writes text or a token into the attached editor, replacing the active match.
    pub fn insert(
        &mut self,
        content: crate::text::EditorContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(editor) = self.external_editor.clone() {
            if let Some(focus) = editor.element(cx) {
                focus.focus(window, cx);
            }
            let Some(selection) = editor.selection(window, cx) else {
                return false;
            };
            let start = self
                .matched()
                .map_or(selection.start, |matched| matched.start);
            editor.replace(
                (start..selection.end).into(),
                content,
                Default::default(),
                window,
                cx,
            );
            self.dismiss(cx);
            return true;
        }
        self.insert_in_token_editor(content, cx)
    }

    fn insert_in_token_editor(
        &mut self,
        content: crate::text::EditorContent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(editor) = self.token_editor.as_ref().and_then(WeakEntity::upgrade) else {
            return false;
        };
        let Some(caret) = self.editor_caret else {
            return false;
        };
        let start = self.matched().map_or(caret, |matched| matched.start);
        let changed = editor.update(cx, |editor, cx| {
            let text = editor.offset_text();
            if text != self.editor_text || text.get(start..caret).is_none() {
                return false;
            }
            let range = text[..start].chars().count()..text[..caret].chars().count();
            match content {
                crate::text::EditorContent::Text(text) => {
                    editor.replace_range(range, vec![crate::inputs::TokenSegment::Text(text)], cx)
                }
                crate::text::EditorContent::Token(token) => editor.complete(range, token, cx),
            }
        });
        if changed {
            self.dismiss(cx);
        }
        changed
    }

    /// Chooses the visible, enabled suggestion with this value in the current level.
    pub fn choose_value(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        if !self.is_open() {
            return false;
        }
        let item = self
            .enabled()
            .find(|&id| self.suggestions()[id].value.as_ref() == value);
        item.is_some_and(|id| self.choose(id, false, None, cx))
    }

    fn choose(
        &mut self,
        item: usize,
        tab: bool,
        event: Option<crate::kernel::InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_open() || !self.enabled().any(|id| id == item) {
            return false;
        }
        let Some((id, matched)) = self.matched.clone() else {
            return false;
        };
        if self.command.is_some() {
            return self.accept_argument(Some(item), tab, event, cx);
        }
        let item = self.rules[id].items[item].clone();
        if let Some(arguments) = self
            .command_arguments
            .get(&(matched.trigger.clone(), item.value.clone()))
            .or_else(|| (!item.arguments.is_empty()).then_some(&item.arguments))
            && !arguments.is_empty()
        {
            let prefix = format!("{}{} ", matched.trigger, item.label);
            let edit = TriggerArgumentEdit {
                range: matched.range(),
                replacement: prefix.clone(),
            };
            let arguments = arguments.clone();
            self.command = Some(Command {
                rule: id,
                matched,
                item,
                arguments,
                frames: vec![ArgumentFrame {
                    prefix,
                    value: None,
                }],
            });
            self.enter_argument(edit, event, cx);
            return true;
        }
        let after = if tab && item.after == TriggerAfter::Submit {
            TriggerAfter::Compose
        } else {
            item.after
        };
        let replacement = item.insert.as_ref().map_or_else(
            || format!("{}{} ", matched.trigger, item.label),
            ToString::to_string,
        );
        self.continuation =
            (after == TriggerAfter::Continue).then_some((id, matched.start + replacement.len()));
        let selection = TriggerSelected {
            value: item.value.clone(),
            matched,
            replacement,
            after,
        };
        self.dismiss_with_options(
            TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::ItemPress),
                event: event.clone(),
            },
            cx,
        );
        self.complete_selection(selection, item, None, event, cx);
        true
    }

    fn enter_argument(
        &mut self,
        edit: TriggerArgumentEdit,
        event: Option<crate::kernel::InputEvent>,
        cx: &mut Context<Self>,
    ) {
        let changed_query = self
            .candidate()
            .is_some_and(|(_, matched)| !matched.query.is_empty());
        let command = self.command.as_ref().unwrap();
        let start = command.start();
        let matched = TriggerMatch {
            trigger: command.matched.trigger.clone(),
            start,
            end: start,
            query: String::new(),
        };
        self.matched = Some((command.rule, matched.clone()));
        self.dismissed = None;
        if changed_query {
            self.report_query(TriggerMenuQueryChangeReason::ItemPress, event);
        }
        self.refresh(cx);
        self.cancel_load();
        cx.emit(edit);
        cx.emit(TriggerQueryChanged(Some(matched)));
        cx.notify();
    }

    fn accept_argument(
        &mut self,
        selected: Option<usize>,
        tab: bool,
        event: Option<crate::kernel::InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((id, matched)) = self.matched.clone() else {
            return false;
        };
        let chosen = selected.map(|item| self.suggestions()[item].clone());
        let command = self.command.as_mut().unwrap();
        let argument = command.argument();
        let query = matched.query.trim();
        let (value, label) = if let Some(chosen) = &chosen {
            (chosen.value.as_ref(), chosen.label.as_ref())
        } else if argument.allow_custom_value {
            (query, query)
        } else {
            ("", "")
        };
        if value.is_empty() && argument.required {
            return false;
        }
        let text = if label.is_empty() {
            String::new()
        } else {
            format!("{label} ")
        };
        let frame = command.frames.last_mut().unwrap();
        frame.value = (!value.is_empty()).then(|| value.to_owned());
        let prefix = format!("{}{text}", frame.prefix);
        let rest = &command.arguments[command.frames.len()..];
        if !rest.is_empty() && (tab || rest.iter().any(|arg| arg.required)) {
            command.frames.push(ArgumentFrame {
                prefix,
                value: None,
            });
            self.enter_argument(
                TriggerArgumentEdit {
                    range: matched.range(),
                    replacement: text,
                },
                event,
                cx,
            );
            return true;
        }

        self.dismiss_with_options(
            TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::ItemPress),
                event: event.clone(),
            },
            cx,
        );
        let command = self.command.take().unwrap();
        let mut replacement = format!("{}{} ", command.matched.trigger, command.item.label);
        let arguments = command
            .arguments
            .iter()
            .zip(command.frames)
            .filter_map(|(argument, frame)| {
                let value = frame.value?;
                replacement.push_str(&value);
                replacement.push(' ');
                Some((argument.name.to_string(), value))
            })
            .collect();
        let mut whole_match = command.matched;
        whole_match.end = matched.end;
        let after = if tab && command.item.after == TriggerAfter::Submit {
            TriggerAfter::Compose
        } else {
            command.item.after
        };
        let replacement = command
            .item
            .insert
            .as_ref()
            .map_or(replacement, ToString::to_string);
        self.continuation = (after == TriggerAfter::Continue)
            .then_some((id, whole_match.start + replacement.len()));
        let selection = TriggerSelected {
            value: command.item.value.clone(),
            matched: whole_match,
            replacement,
            after,
        };
        self.complete_selection(selection, command.item, Some(arguments), event, cx);
        true
    }

    fn complete_selection(
        &mut self,
        selection: TriggerSelected,
        item: TriggerSuggestion,
        arguments: Option<BTreeMap<String, String>>,
        event: Option<crate::kernel::InputEvent>,
        cx: &mut Context<Self>,
    ) {
        let is_command = arguments.is_some();
        let mut details = TriggerMenuSelectDetails {
            trigger: selection.matched.trigger.clone(),
            r#match: selection.matched.clone(),
            item: item.clone(),
            source: event.as_ref().map_or(
                crate::kernel::ChangeSource::Programmatic,
                crate::kernel::InputEvent::source,
            ),
            event,
            selection,
            arguments: arguments.unwrap_or_default(),
            prevented: false,
            replacement: None,
            pending: None,
        };
        if let Some(handler) = self
            .item_select
            .get(&(details.trigger.clone(), details.item.value.clone()))
        {
            handler(&mut details);
        }
        if !details.default_prevented()
            && let Some(handler) = &self.on_select
        {
            handler(&mut details);
        }
        if !details.default_prevented()
            && let Some(insert) = self
                .rules
                .iter()
                .find(|rule| rule.r#char == details.trigger)
                .and_then(|rule| rule.insert.as_ref())
        {
            details.replacement = Some(insert(&details.item, &details.r#match, &details.arguments));
        }
        if details.prevented && details.replacement.is_none() {
            self.continuation = None;
            return;
        }
        let token_type = self
            .token_kinds
            .get(&details.trigger)
            .cloned()
            .or_else(|| {
                self.rules
                    .iter()
                    .find(|rule| rule.r#char == details.trigger)
                    .map(|rule| rule.r#type.clone())
            })
            .unwrap_or_else(|| "mention".into());
        if (self.token_editor.is_some() || self.external_editor.is_some())
            && let Some(pending) = details.pending.take()
        {
            details.pending = Some(self.track_pending_announcement(pending, cx));
        }
        let mut selection = details.selection;
        if let Some(content) = &details.replacement {
            selection.replacement = match content {
                crate::text::EditorContent::Text(text) => text.clone(),
                crate::text::EditorContent::Token(token) => token.label.clone(),
            };
            if let Some((_, start)) = &mut self.continuation {
                *start = selection.matched.start + selection.replacement.len();
            }
        }

        if let Some(editor) = self.token_editor.as_ref().and_then(WeakEntity::upgrade) {
            editor.update(cx, |editor, cx| {
                let text = editor.offset_text();
                let range = selection.matched.range();
                if text != self.editor_text || text.get(range.clone()).is_none() {
                    return;
                }
                let range = text[..range.start].chars().count()..text[..range.end].chars().count();
                if let Some(content) = details.replacement {
                    match content {
                        crate::text::EditorContent::Text(text) => {
                            editor.replace_range(
                                range,
                                vec![crate::inputs::TokenSegment::Text(text)],
                                cx,
                            );
                        }
                        crate::text::EditorContent::Token(token) => {
                            if let Some(pending) = details.pending {
                                editor.complete_pending(range, token, pending, cx);
                            } else {
                                editor.complete(range, token, cx);
                            }
                        }
                    }
                    return;
                }
                if item.insert.is_some() {
                    editor.replace_range(
                        range,
                        vec![crate::inputs::TokenSegment::Text(selection.replacement)],
                        cx,
                    );
                    return;
                }
                let label = std::iter::once(item.label.as_ref())
                    .chain(details.arguments.values().map(String::as_str))
                    .collect::<Vec<_>>()
                    .join(" ");
                let token = Token {
                    id: String::new(),
                    r#type: token_type.to_string(),
                    value: item.value.to_string(),
                    label,
                    ..Token::default()
                };
                if let Some(pending) = details.pending {
                    editor.complete_pending(range, token, pending, cx);
                } else {
                    editor.complete(range, token, cx);
                }
            });
            if let Some((_, start)) = &mut self.continuation {
                let editor = editor.read(cx);
                let text = editor.offset_text();
                let scalar = editor.selection().end;
                *start = text
                    .char_indices()
                    .nth(scalar)
                    .map_or(text.len(), |(byte, _)| byte);
            }
            return;
        }
        if let Some(editor) = self.external_editor.clone()
            && let Some(window) = self.external_window
        {
            let range = selection.matched.range();
            let content = details.replacement.unwrap_or_else(|| {
                if editor.tokens() && item.insert.is_none() {
                    crate::text::EditorContent::Token(Token {
                        r#type: token_type.to_string(),
                        value: item.value.to_string(),
                        label: item.label.to_string(),
                        ..Token::default()
                    })
                } else {
                    crate::text::EditorContent::Text(selection.replacement)
                }
            });
            let submit = selection.after == TriggerAfter::Submit;
            let pending = details
                .pending
                .map(|pending| cx.spawn(async move |_, _| pending.await.map(Some)));
            cx.defer(move |cx| {
                _ = window.update(cx, |_, window, cx| {
                    editor.replace(
                        range.into(),
                        content,
                        crate::text::EditorReplaceOptions { pending },
                        window,
                        cx,
                    );
                    if submit {
                        editor.submit(window, cx);
                    }
                });
            });
            return;
        }
        if is_command {
            cx.emit(TriggerCommandSelected {
                selection: selection.clone(),
                arguments: details.arguments,
            });
        }
        cx.emit(selection);
    }

    fn track_pending_announcement(
        &mut self,
        pending: PendingToken,
        cx: &mut Context<Self>,
    ) -> PendingToken {
        let status = self.pending_status.upgrade().unwrap_or_else(|| {
            let timer = cx
                .background_executor()
                .timer(crate::kernel::PENDING_ANNOUNCE_DELAY);
            let status = Rc::new(PendingStatus {
                visible: std::cell::Cell::new(false),
                _timer: cx.spawn(async move |view, cx| {
                    timer.await;
                    _ = view.update(cx, |menu, cx| {
                        if let Some(status) = menu.pending_status.upgrade() {
                            status.visible.set(true);
                            cx.notify();
                        }
                    });
                }),
            });
            self.pending_status = Rc::downgrade(&status);
            status
        });
        Box::pin(cx.spawn(async move |view, cx| {
            let result = pending.await;
            drop(status);
            _ = view.update(cx, |_, cx| cx.notify());
            result
        }))
    }

    /// Handles popup keys forwarded by the editor. Returns whether the editor
    /// should consume the event.
    pub fn handle_key(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        use crate::platform::ShortcutPlatform;

        let platform = if crate::platform::is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        if crate::platform::matches_shortcut(stroke, &self.shortcut, platform) {
            return self.reopen(cx);
        }
        // The owner can still hold the popup open after the editor's level ends.
        if self.candidate().is_none() {
            return false;
        }
        let open = self.is_open() && self.pending_owner_close.is_none();
        if open && self.panel_input.key(stroke) {
            cx.notify();
        }
        let mods = stroke.modifiers;
        let emacs = platform == ShortcutPlatform::Apple
            && mods.control
            && !mods.platform
            && !mods.alt
            && !mods.shift;
        let distance: i32 = match stroke.key.as_str() {
            "up" if !mods.alt && !mods.platform => -1,
            "down" if !mods.alt && !mods.platform => 1,
            "pageup" => -10,
            "pagedown" => 10,
            "p" if emacs => -1,
            "n" if emacs => 1,
            _ => 0,
        };
        if distance != 0 {
            if open {
                self.move_highlight(distance, stroke, cx);
            }
            return open;
        }
        let event = || {
            Some(crate::kernel::InputEvent::Key(KeyDownEvent {
                keystroke: stroke.clone(),
                is_held: false,
                prefer_character_input: false,
            }))
        };
        match stroke.key.as_str() {
            "escape" => {
                self.dismiss_with_options(
                    TriggerMenuChangeOptions {
                        reason: Some(TriggerMenuOpenChangeReason::EscapeKey),
                        event: event(),
                    },
                    cx,
                );
                true
            }
            "enter" | "tab" => {
                let tab = stroke.key == "tab";
                if mods.shift || mods.alt || mods.function {
                    return false;
                }
                if mods.control || mods.platform {
                    return open && !tab;
                }
                if self.argument().is_some() {
                    self.accept_argument(self.active, tab, event(), cx);
                    return true;
                }
                if !open {
                    return false;
                }
                if let Some(item) = self.active {
                    self.choose(item, tab, event(), cx);
                    return true;
                }
                !tab
            }
            _ => false,
        }
    }

    fn move_highlight(&mut self, distance: i32, stroke: &Keystroke, cx: &mut Context<Self>) {
        let enabled = self.enabled().collect::<Vec<_>>();
        self.active = if distance.unsigned_abs() == 1 {
            step(&enabled, self.active, distance > 0, self.wrap)
        } else if let Some(index) = enabled.iter().position(|item| Some(*item) == self.active) {
            let index = index
                .saturating_add_signed(distance as isize)
                .min(enabled.len() - 1);
            Some(enabled[index])
        } else if distance > 0 {
            enabled.first().copied()
        } else {
            enabled.last().copied()
        };
        self.announce_highlight = true;
        self.emit_highlight(Some(stroke.clone()), cx);
        if let Some(index) = self
            .active
            .and_then(|id| self.visible.iter().position(|&item| item == id))
        {
            if let Some((_, scroll)) = self.virtual_rows.as_ref().filter(|_| self.can_virtualize())
            {
                scroll.scroll_to_item(index, gpui::ScrollStrategy::Nearest);
            } else if self.suggestion_groups().is_some() {
                if let Some(bounds) = self.row_geometry.borrow().get(&self.visible[index]) {
                    crate::lists::reveal_scroll_row(&self.scroll, *bounds);
                }
            } else {
                self.scroll.scroll_to_item(index);
            }
        }
        cx.notify();
    }
}

impl TriggerMenu {
    fn content_state(&self) -> crate::trigger_menu::TriggerMenuContentState<'_> {
        let matched = self.matched();
        crate::trigger_menu::TriggerMenuContentState {
            modality: self.is_open().then(|| self.panel_input.name()),
            argument: self.argument(),
            items: if let Some(exit) = self.pending_exit.as_ref().or(self.exit.as_ref()) {
                exit.items.iter().collect()
            } else if self.is_open() {
                self.visible
                    .iter()
                    .filter_map(|&index| self.suggestions().get(index))
                    .collect()
            } else {
                Vec::new()
            },
            open: self.is_open(),
            query: matched.map_or("", |matched| matched.query.as_str()),
            status: self.loading(),
            trigger: matched.map(|matched| &matched.trigger),
        }
    }

    fn logical_list(&self, list: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
        list.role(Role::ListBox)
            .aria_label(self.label.clone())
            .when(*self.loading() == AsyncOptionsStatus::Loading, |list| {
                list.a11y_synthetic_children(|tree| tree.parent_node().set_busy())
            })
    }

    fn content_shell(&self) -> gpui::Div {
        self.content.as_ref().map_or_else(
            || self.parts.as_ref().map_or_else(div, |parts| (parts.list)()),
            |content| (content.render)(self.content_state()),
        )
    }

    fn place_content(&self, cx: &Context<Self>, el: impl IntoElement) -> gpui::AnyElement {
        let bounds = self
            .pending_exit
            .as_ref()
            .or(self.exit.as_ref())
            .map_or(self.anchor, |exit| exit.anchor);
        if let Some(content) = &self.content {
            let anchor = content.props.anchor.clone().unwrap_or_else(|| {
                crate::platform::VirtualAnchor::Rect(Rc::new(move || bounds)).into()
            });
            let menu = cx.weak_entity();
            let session = self.session;
            gpui::deferred(crate::menu::PlacedMenuPanel {
                element: el.into_any_element(),
                anchor: Some(crate::platform::PositionAnchor::Explicit(anchor)),
                in_dialog: false,
                position: self.position.clone(),
                on_anchor_hidden: Rc::new(move |_, cx| {
                    _ = menu.update(cx, |menu, cx| {
                        if menu.session == session {
                            menu.dismiss_with_options(
                                TriggerMenuChangeOptions {
                                    reason: Some(TriggerMenuOpenChangeReason::AnchorHidden),
                                    event: None,
                                },
                                cx,
                            );
                        }
                    });
                }),
                options: content.props.position_options(),
                submenu_inset: None,
                arrow: None,
            })
            .into_any_element()
        } else {
            super::suggestion_popup(bounds, el).into_any_element()
        }
    }

    fn can_virtualize(&self) -> bool {
        self.virtual_rows.is_some()
            && self.command.is_none()
            && self.matched().is_none_or(|matched| {
                self.groups.get(&matched.trigger).is_none_or(Vec::is_empty)
                    && self
                        .separators
                        .get(&matched.trigger)
                        .is_none_or(Vec::is_empty)
            })
    }

    fn render_suggestions(&self, window: &Window, cx: &Context<Self>) -> Vec<gpui::AnyElement> {
        let view = cx.weak_entity();
        if let Some((row_height, scroll)) =
            self.virtual_rows.as_ref().filter(|_| self.can_virtualize())
        {
            let row_height = *row_height;
            let count = self.visible.len();
            if count == 0 {
                return Vec::new();
            }
            return vec![
                gpui::uniform_list("trigger-menu-virtualizer", count, move |range, _, cx| {
                    let Some(entity) = view.upgrade() else {
                        return Vec::new();
                    };
                    let menu = entity.read(cx);
                    range
                        .filter_map(|position| {
                            let index = *menu.visible.get(position)?;
                            Some(menu.render_suggestion(position, index, &view).h(row_height))
                        })
                        .collect()
                })
                .h((row_height * count as f32)
                    .min(px(240.))
                    .min(window.viewport_size().height))
                .track_scroll(scroll)
                .into_any_element(),
            ];
        }
        self.layout_suggestions(
            &self.visible,
            self.suggestion_groups().unwrap_or_default(),
            self.suggestion_separators(),
            |position, index| self.render_suggestion(position, index, &view),
        )
    }

    fn suggestion_separators(&self) -> &[usize] {
        self.matched()
            .filter(|_| self.command.is_none())
            .and_then(|matched| self.separators.get(&matched.trigger))
            .map_or(&[], Vec::as_slice)
    }

    fn layout_suggestions(
        &self,
        indices: &[usize],
        groups: &[(Range<usize>, SharedString)],
        separators: &[usize],
        render: impl Fn(usize, usize) -> gpui::Div,
    ) -> Vec<gpui::AnyElement> {
        let mut visible = indices.iter().copied().enumerate().peekable();
        let mut rows = Vec::new();
        while let Some((position, index)) = visible.next() {
            if position > 0
                && separators
                    .iter()
                    .any(|&boundary| indices[position - 1] < boundary && boundary <= index)
            {
                rows.push(
                    self.parts
                        .as_ref()
                        .map_or_else(div, |parts| (parts.separator)())
                        .id(("trigger-separator", position))
                        .role(Role::Splitter)
                        .a11y_synthetic_children(|tree| tree.parent_node().set_hidden())
                        .into_any_element(),
                );
            }
            let row = render(position, index);
            if let Some((range, label)) = groups.iter().find(|(range, _)| range.contains(&index)) {
                let mut group = div()
                    .id(("trigger-group", range.start))
                    .role(Role::Group)
                    .flex()
                    .flex_col()
                    .when(!label.is_empty(), |group| {
                        let heading = self.parts.as_ref().map_or_else(
                            || div().px_2().child(label.clone()),
                            |parts| (parts.group_label)(label.clone()),
                        );
                        group.aria_label(label.clone()).child(
                            heading
                                .id("trigger-heading")
                                .role(Role::Heading)
                                .aria_label(label.clone()),
                        )
                    })
                    .child(row);
                while let Some((next_position, next_index)) =
                    visible.next_if(|(_, index)| range.contains(index))
                {
                    group = group.child(render(next_position, next_index));
                }
                rows.push(group.into_any_element());
            } else {
                rows.push(row.into_any_element());
            }
        }
        rows
    }

    fn suggestion_groups(&self) -> Option<&[(Range<usize>, SharedString)]> {
        let matched = self.matched()?;
        if self.command.is_some() {
            return None;
        }
        self.groups.get(&matched.trigger).map(Vec::as_slice)
    }

    fn suggestion_row(
        parts: Option<&TriggerMenuParts>,
        item: &TriggerSuggestion,
        active: bool,
    ) -> gpui::Div {
        parts.map_or_else(
            || {
                div()
                    .h(px(30.))
                    .px_2()
                    .flex()
                    .items_center()
                    .child(item.label.clone())
            },
            |parts| {
                (parts.item)(
                    item,
                    TriggerMenuItemState {
                        disabled: item.disabled,
                        highlighted: active,
                    },
                )
            },
        )
    }

    // Rebuild the app's visuals from the last filtered items. Live handlers
    // and selection must never resolve against a different editor query.
    fn retained_list(&self, exit: &TriggerExit, window: &Window) -> gpui::AnyElement {
        let parts = self.parts.clone();
        let items = exit.items.clone();
        let highlighted = exit.highlighted;
        let render = move |index: usize| {
            super::visual_only(Self::suggestion_row(
                parts.as_ref(),
                &items[index],
                highlighted == Some(index),
            ))
        };
        let count = exit.items.len();
        let rows = if exit.empty {
            let empty = self.parts.as_ref().map_or_else(
                || div().p_2().child("No suggestions"),
                |parts| {
                    (parts.empty)(crate::trigger_menu::TriggerMenuEmptyState {
                        empty: true,
                        loading: false,
                        query: "",
                    })
                },
            );
            vec![super::visual_only(empty).into_any_element()]
        } else if count > 0
            && exit.virtualized
            && let Some((height, scroll)) = &self.virtual_rows
        {
            let height = *height;
            vec![
                gpui::uniform_list("trigger-menu-virtualizer", count, move |range, _, _| {
                    range.map(|index| render(index).h(height)).collect()
                })
                .h((height * count as f32)
                    .min(px(240.))
                    .min(window.viewport_size().height))
                .track_scroll(scroll)
                .into_any_element(),
            ]
        } else {
            self.layout_suggestions(
                &exit.visible,
                &exit.groups,
                &exit.separators,
                |position, _| render(position),
            )
        };
        let panel = super::visual_only(self.content_shell())
            .id("trigger-menu-exit")
            .max_h(px(240.).min(window.viewport_size().height))
            .when(!exit.virtualized, |panel| {
                panel.overflow_y_scroll().track_scroll(&self.scroll)
            })
            .when(self.parts.is_none(), |panel| panel.min_w(px(160.)).p_1())
            .a11y_synthetic_children(|tree| tree.parent_node().set_hidden());
        let panel = if let Some(list) = &self.list {
            panel.child(super::visual_only((list.0)(self.content_state())).children(rows))
        } else {
            panel.children(rows)
        };
        if self.exit.is_some() {
            panel
                .with_animation(
                    "trigger-menu-exit-fade",
                    Animation::new(self.exit_duration),
                    |panel, progress| panel.opacity(1. - progress),
                )
                .into_any_element()
        } else {
            panel.into_any_element()
        }
    }

    fn render_suggestion(
        &self,
        position: usize,
        index: usize,
        view: &WeakEntity<Self>,
    ) -> gpui::Div {
        let indexed = self
            .matched()
            .is_some_and(|matched| !self.unindexed.contains(&matched.trigger));
        let groups = self.suggestion_groups();
        let item = &self.suggestions()[index];
        let active = self.active == Some(index);
        let hover_view = view.clone();
        let click_view = view.clone();
        let accessibility_view = view.clone();
        let row = Self::suggestion_row(self.parts.as_ref(), item, active)
            .id(("suggestion", index))
            .debug_selector(move || format!("trigger-suggestion-{index}"))
            .role(Role::ListBoxOption)
            .aria_label(item.label.clone())
            .aria_selected(active && self.announce_highlight)
            .when(indexed, |row| {
                row.aria_position_in_set(position + 1)
                    .aria_size_of_set(self.visible.len())
            })
            .when(item.disabled, |d| d.aria_description("Unavailable"))
            .when(!item.disabled, |d| {
                d.cursor_pointer()
                    .on_hover(move |hovered, _, cx| {
                        if *hovered {
                            _ = hover_view.update(cx, |this, cx| {
                                if this.is_open()
                                    && this.enabled().any(|id| id == index)
                                    && this.active != Some(index)
                                {
                                    this.active = Some(index);
                                    this.announce_highlight = true;
                                    this.emit_highlight(None, cx);
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .on_click(move |event, window, cx| {
                        if !window.default_prevented() {
                            _ = click_view.update(cx, |this, cx| {
                                this.choose(
                                    index,
                                    false,
                                    Some(crate::kernel::InputEvent::Click(event.clone())),
                                    cx,
                                )
                            });
                        }
                    })
                    .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                        _ = accessibility_view
                            .update(cx, |this, cx| this.choose(index, false, None, cx));
                    })
            });
        div()
            .when(groups.is_some(), |row| {
                let geometry = self.row_geometry.clone();
                row.on_children_prepainted(move |children, _, _| {
                    if let Some(bounds) = children.last() {
                        geometry.borrow_mut().insert(index, *bounds);
                    }
                })
            })
            .child(row)
    }
}

#[derive(PartialEq, Eq)]
struct StatusRequest {
    matched: TriggerMatch,
    message: SharedString,
}

fn status_liveness(node: &mut gpui::accesskit::Node) {
    node.set_live(gpui::accesskit::Live::Polite);
    node.set_live_atomic();
}

impl TriggerMenu {
    fn argument_hint(&self) -> Option<String> {
        self.argument()?;
        let command = self.command.as_ref()?;
        let typing = self
            .matched()
            .is_some_and(|matched| !matched.query.is_empty());
        let hint = command.arguments[command.frames.len() - usize::from(!typing)..]
            .iter()
            .map(|arg| {
                arg.hint
                    .as_ref()
                    .map_or_else(|| format!("<{}>", arg.name), ToString::to_string)
            })
            .collect::<Vec<_>>()
            .join(" ");
        (!hint.is_empty()).then_some(hint)
    }

    fn status_request(&self, hint: Option<&str>) -> Option<StatusRequest> {
        let (_, matched) = self.candidate()?;
        let message = if *self.loading() == AsyncOptionsStatus::Loading {
            "Loading".into()
        } else if let Some(argument) = self.argument().filter(|arg| arg.items.is_none()) {
            match hint {
                Some(hint) => format!("{}. {hint}", argument.name).into(),
                None => format!("{}.", argument.name).into(),
            }
        } else if !self.is_open() {
            return None;
        } else if self.visible.is_empty() {
            "No matches".into()
        } else {
            let count = self.visible.len();
            let suggestions = if count == 1 {
                "suggestion"
            } else {
                "suggestions"
            };
            let next = if self.command.is_some() {
                ", Tab for the next"
            } else {
                ""
            };
            format!("{count} {suggestions}. Up and Down to choose, Enter to insert{next}").into()
        };
        Some(StatusRequest {
            matched: matched.clone(),
            message,
        })
    }

    fn update_status_announcement(
        &mut self,
        hint: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .parts
            .as_ref()
            .is_some_and(|parts| parts.status.is_some())
        {
            return;
        }
        let request = self.status_request(hint);
        if self.status_request == request {
            return;
        }
        self.status_task.take();
        self.status_request = request;
        let Some(request) = &self.status_request else {
            self.status_message = SharedString::default();
            return;
        };
        let message = request.message.clone();
        if self.parts.is_none() {
            crate::platform::announce(
                message,
                crate::platform::AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
            return;
        }
        let pause = cx.background_executor().timer(Duration::from_millis(350));
        self.status_task = Some(cx.spawn(async move |menu, cx| {
            pause.await;
            _ = menu.update(cx, |menu, cx| {
                // Updating a live node to the same label does not announce it again.
                menu.status_message = if menu.status_message == message {
                    format!("{message}\u{00a0}").into()
                } else {
                    message
                };
                cx.notify();
            });
        }));
    }
}

impl Render for TriggerMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = self.argument_hint();
        self.update_status_announcement(hint.as_deref(), window, cx);
        let argument = self.argument();
        div()
            .id("trigger-menu")
            .when_some(self.parts.as_ref(), |view, parts| {
                let Some(render) = &parts.status else {
                    return view.child(crate::platform::live_region(
                        "trigger-menu-status", Role::Status, self.status_message.clone(),
                    ));
                };
                let message = match self.loading() {
                    AsyncOptionsStatus::Idle => SharedString::default(),
                    AsyncOptionsStatus::Loading => "Loading suggestions…".into(),
                    AsyncOptionsStatus::Error => self.load_error.clone().unwrap_or_else(|| "Could not load suggestions".into()),
                };
                view.child(render(crate::trigger_menu::TriggerMenuStatusState {
                    argument,
                    count: self.visible.len(),
                    loading: *self.loading() == AsyncOptionsStatus::Loading,
                    open: self.is_open(),
                    status: self.loading(),
                    message,
                }).id("trigger-load-status")
                    .role(Role::Status)
                    .a11y_synthetic_children(|tree| status_liveness(tree.parent_node())))
            })
            .when(
                !self.pending_announcement.is_empty()
                    && self.pending_status.upgrade().is_some_and(|status| status.visible.get()),
                |view| {
                    view.child(crate::platform::live_region(
                        "trigger-pending-status",
                        Role::Status,
                        self.pending_announcement.clone(),
                    ))
                },
            )
            .when(
                !self.is_open() && self.exit.is_none()
                    && self
                        .content
                        .as_ref()
                        .is_some_and(|content| content.props.keep_mounted),
                |view| {
                    view.child(
                        self.content_shell()
                            .id("trigger-menu-kept-content")
                            .absolute()
                            .hidden(),
                    )
                },
            )
            .when_some(self.exit.as_ref().or(self.pending_exit.as_ref()), |view, exit| {
                view.child(self.place_content(cx, crate::popups::ExitingPanel(self.retained_list(exit, window))))
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !window.default_prevented() && this.handle_key(&event.keystroke, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }))
            .when_some(hint, |view, hint| {
                let hint: SharedString = hint.into();
                let render = self.parts.as_ref().map(|parts| parts.hint.clone());
                let argument = argument.cloned();
                let bounds = self.anchor;
                view.child(crate::platform::position(
                    crate::platform::VirtualAnchor::Rect(Rc::new(move || bounds)),
                    move |_, _, _| {
                        render.as_ref().map_or_else(
                            || div().child(hint.clone()),
                            |render| render(crate::trigger_menu::TriggerMenuHintState {
                                argument: argument.as_ref(),
                                hint: hint.clone(),
                            }),
                        )
                        .id("trigger-argument-hint")
                        .a11y_synthetic_children(|tree| tree.parent_node().set_hidden())
                        .into_any_element()
                    },
                    crate::platform::PositionOptions {
                        side: crate::platform::Side::InlineEnd,
                        align: crate::platform::Align::Center,
                        side_offset: px(2.),
                        collision_padding: px(0.),
                        rtl: self.editor_text.rsplit('\n').next().is_some_and(|line| {
                            unicode_bidi::get_base_direction(line) == unicode_bidi::Direction::Rtl
                        }),
                        ..Default::default()
                    },
                    None,
                ))
            })
            .when(
                self.is_open() && self.pending_owner_close.is_none() && self.argument().is_none_or(|arg| arg.items.is_some()),
                |view| {
                    view.child(
                        self.place_content(cx,
                            self.content_shell()
                                .id("trigger-menu-options")
                                .map(|panel| PanelInput::bind(panel, cx, |menu| Some(&mut menu.panel_input)))
                                .occlude()
                                .max_h(px(240.).min(window.viewport_size().height))
                                .when(!self.can_virtualize(), |panel| {
                                    panel.overflow_y_scroll().track_scroll(&self.scroll)
                                })
                                .when(self.parts.is_none(), |d| d.min_w(px(160.)).p_1())
                                .on_mouse_down(MouseButton::Left, |_, window, _| {
                                    window.prevent_default()
                                })
                                .on_mouse_down_out(cx.listener(
                                    |this, event: &gpui::MouseDownEvent, _, cx| {
                                        this.dismiss_with_options(
                                            TriggerMenuChangeOptions {
                                                reason: Some(
                                                    TriggerMenuOpenChangeReason::OutsidePress,
                                                ),
                                                event: Some(crate::kernel::InputEvent::MouseDown(
                                                    event.clone(),
                                                )),
                                            },
                                            cx,
                                        );
                                    },
                                ))
                                .when(
                                    self.visible.is_empty()
                                        && *self.loading() == AsyncOptionsStatus::Idle,
                                    |d| {
                                        d.child(
                                            self.parts
                                                .as_ref()
                                                .map_or_else(
                                                    || div().p_2().child("No suggestions"),
                                                    |parts| (parts.empty)(crate::trigger_menu::TriggerMenuEmptyState {
                                                    empty: true, loading: false,
                                                    query: self.matched().map_or("", |matched| &matched.query),
                                                }),
                                                )
                                                .id("trigger-menu-empty")
                                                .role(Role::Status)
                                                .a11y_synthetic_children(|tree| status_liveness(tree.parent_node())),
                                        )
                                    },
                                )
                                .map(|panel| {
                                let rows = self.render_suggestions(window, cx);
                                if let Some(list) = &self.list {
                                    panel.child(self.logical_list((list.0)(self.content_state()).id("trigger-menu-list")).children(rows))
                                } else {
                                    self.logical_list(panel).children(rows)
                                }
                            }),
                        ),
                    )
                },
            )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::cell::{Cell, RefCell};

    #[gpui::test]
    fn async_menu_trigger_cancels_started_load_on_query_change(cx: &mut TestAppContext) {
        use std::cell::Cell;

        struct MarkDropped(Rc<Cell<bool>>);
        impl Drop for MarkDropped {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }

        let clock = cx.executor();
        let cancelled = Rc::new(Cell::new(false));
        let started = Rc::new(Cell::new(false));
        let (menu, cx) = cx.add_window_view(|_, cx| {
            let cancelled = cancelled.clone();
            let started = started.clone();
            TriggerMenu::new(
                "Tags",
                vec![TriggerDefinition::new("#", vec![])],
                cx.focus_handle(),
            )
            .with_loader("#", move |query| {
                let cancelled = cancelled.clone();
                let started = started.clone();
                async move {
                    if query == "a" {
                        let _guard = MarkDropped(cancelled);
                        started.set(true);
                        std::future::pending::<()>().await;
                    }
                    if query == "al" {
                        Ok(vec![TriggerMenuDataEntry::Item(TriggerSuggestion::new(
                            "alpha",
                            "First letter",
                        ))])
                    } else {
                        assert_eq!(query, "alz");
                        Ok(Vec::new())
                    }
                }
            })
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("#a", 2..2, Bounds::default(), cx)
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(150));
        while clock.tick() {}
        assert!(started.get());
        menu.update(cx, |menu, cx| {
            menu.update_editor("#al", 3..3, Bounds::default(), cx)
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(150));
        while clock.tick() {}
        assert!(cancelled.get());
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.visible.len(), 1);
            assert_eq!(menu.suggestions()[menu.visible[0]].value.as_ref(), "alpha");
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Idle);
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("#alz", 4..4, Bounds::default(), cx);
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Loading);
            assert_eq!(menu.suggestions()[menu.visible[0]].value.as_ref(), "alpha");
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(150));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Idle);
            assert!(menu.visible.is_empty());
        });
    }

    #[gpui::test]
    fn async_menu_trigger_close_before_debounce_reloads_same_query(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|_, cx| {
            let calls = calls.clone();
            TriggerMenu::new(
                "Tags",
                vec![TriggerDefinition::new("#", vec![])],
                cx.focus_handle(),
            )
            .with_loader("#", move |query| {
                calls.borrow_mut().push(query);
                async { Ok(vec![TriggerMenuDataEntry::Text("alpha".into())]) }
            })
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("#", 1..1, Bounds::default(), cx);
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Loading);
            menu.update_editor("", 0..0, Bounds::default(), cx);
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Idle);
            menu.update_editor("#", 1..1, Bounds::default(), cx);
        });
        assert!(calls.borrow().is_empty());
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(150));
        while clock.tick() {}
        assert_eq!(*calls.borrow(), [""]);
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open());
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Idle);
            assert_eq!(menu.visible.len(), 1);
            assert_eq!(menu.suggestions()[menu.visible[0]].value.as_ref(), "alpha");
        });
    }

    #[test]
    fn matches_normalized_marker_and_keeps_original_utf8_range() {
        let rule = TriggerDefinition::new("@", Vec::new());
        let text = "猫 ＠É";
        let (_, matched) = find(
            text,
            text.len(),
            0,
            std::slice::from_ref(&rule),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(&text[matched.range()], "＠É");
        assert_eq!(matched.query, "É");
        assert!(
            find(
                "abc@x",
                "abc@x".len(),
                0,
                std::slice::from_ref(&rule),
                &HashMap::new()
            )
            .is_none()
        );
        assert!(find(text, text.len() - 1, 0, &[rule], &HashMap::new()).is_none());
    }

    #[test]
    fn nearest_trigger_wins() {
        let rule = TriggerDefinition::new("@", Vec::new());
        let text = "@ann @bo";
        let (_, matched) = find(text, text.len(), 0, &[rule], &HashMap::new()).unwrap();
        assert_eq!(matched.range(), 5..8);
        assert_eq!(matched.query, "bo");
    }

    #[gpui::test]
    fn query_filters_caps_and_reopens_after_backspace(cx: &mut TestAppContext) {
        let menu = cx.new(|cx| {
            let mut rule = TriggerDefinition::new(
                "@",
                vec![
                    TriggerSuggestion::new("alice", "Alice"),
                    TriggerSuggestion::new("alan", "Alan"),
                    TriggerSuggestion::new("bob", "Bob"),
                ],
            );
            rule.max_visible = Some(2);
            TriggerMenu::new("People", vec![rule], cx.focus_handle())
        });
        menu.update(cx, |menu, cx| {
            let anchor = Bounds::default();
            menu.update_editor("hi @", 4..4, anchor, cx);
            assert!(menu.is_open());
            assert_eq!(menu.visible, [0, 1]);
            menu.update_editor("hi @b", 5..5, anchor, cx);
            assert_eq!(menu.visible, [2]);
            menu.update_editor("hi @al", 6..6, anchor, cx);
            assert_eq!(menu.matched().unwrap().query, "al");
            assert_eq!(menu.visible, [0, 1]);
            menu.update_editor("hi @alx", 7..7, anchor, cx);
            assert!(!menu.is_open());
            assert!(menu.matched().is_none());
            menu.update_editor("hi @alx", 6..6, anchor, cx);
            assert!(!menu.is_open());
            menu.update_editor("hi @al", 6..6, anchor, cx);
            assert!(menu.is_open());
            assert_eq!(menu.visible, [0, 1]);
        });
    }

    #[gpui::test]
    fn highlight_reports_visible_index_and_arrow_keystroke(cx: &mut TestAppContext) {
        let menu = cx.new(|cx| {
            let items = (1..=100)
                .map(|n| TriggerSuggestion::new(format!("item-{n}"), format!("Item {n}")))
                .collect();
            TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", items)],
                cx.focus_handle(),
            )
        });
        let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let heard = heard.clone();
            cx.subscribe(&menu, move |_, event: &TriggerHighlightChanged, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("@", 1..1, Bounds::default(), cx);
        });
        let down = Keystroke::parse("down").unwrap();
        let up = Keystroke::parse("up").unwrap();
        menu.update(cx, |menu, cx| {
            assert!(menu.handle_key(&up, cx));
            menu.update_editor("@10", 3..3, Bounds::default(), cx);
            assert!(menu.handle_key(&down, cx));
            assert!(menu.handle_key(&up, cx));
        });
        let heard = heard.borrow();
        let actual = heard
            .iter()
            .map(|event| {
                (
                    event.value.as_ref(),
                    event.index,
                    event.keystroke.as_ref().map(|stroke| stroke.key.as_str()),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            actual,
            [
                ("item-1", 0, None),
                ("item-100", 99, Some("up")),
                ("item-10", 0, None),
                ("item-100", 1, Some("down")),
                ("item-10", 0, Some("up")),
            ]
        );
    }

    #[gpui::test]
    fn named_argument_choice_ignores_highlight_and_rejects_disabled(cx: &mut TestAppContext) {
        let menu = cx.new(|cx| {
            let mut disabled = TriggerSuggestion::new("bob", "Bob");
            disabled.disabled = true;
            let mut person = TriggerArgument::new("person");
            person.required = true;
            person.items = Some(vec![
                TriggerSuggestion::new("alice", "Alice"),
                TriggerSuggestion::new("alan", "Alan"),
                disabled,
            ]);
            TriggerMenu::new(
                "Commands",
                vec![TriggerDefinition::new(
                    "/",
                    vec![TriggerSuggestion::new("invite", "invite")],
                )],
                cx.focus_handle(),
            )
            .with_command_arguments("/", "invite", vec![person])
        });
        let selected = Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let selected = selected.clone();
            cx.subscribe(&menu, move |_, choice: &TriggerCommandSelected, _| {
                selected.borrow_mut().push(choice.clone());
            })
            .detach();
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("/", 1..1, Bounds::default(), cx);
            assert!(menu.choose_value("invite", cx));
            menu.update_editor("/invite ", 8..8, Bounds::default(), cx);
            assert_eq!(menu.active, Some(0));
            assert!(!menu.choose_value("bob", cx));
            assert!(menu.is_open());
        });
        assert!(selected.borrow().is_empty());
        menu.update(cx, |menu, cx| {
            assert!(menu.choose_value("alan", cx));
            assert!(!menu.is_open());
            assert!(!menu.choose_value("alan", cx));
        });
        let selected = selected.borrow();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].selection.value.as_ref(), "invite");
        assert_eq!(selected[0].selection.replacement, "/invite alan ");
        assert_eq!(selected[0].arguments["person"], "alan");
    }

    #[gpui::test]
    fn loader_closes_empty_results_and_reopens_for_the_next_query(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let menu = cx.new(|cx| {
            TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", vec![])],
                cx.focus_handle(),
            )
            .with_loader("@", |query| async move {
                Ok(if query == "a" {
                    vec![TriggerMenuDataEntry::Item(TriggerSuggestion::new(
                        "alice", "Alice",
                    ))]
                } else {
                    vec![]
                })
            })
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("@z", 2..2, Bounds::default(), cx);
            assert!(menu.is_open());
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Loading);
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(150));
        while clock.tick() {}
        menu.update(cx, |menu, cx| {
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Idle);
            assert!(!menu.is_open());
            menu.update_editor("@a", 2..2, Bounds::default(), cx);
            assert!(menu.is_open());
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(150));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.loading(), &AsyncOptionsStatus::Idle);
            assert!(menu.is_open());
            assert_eq!(menu.suggestions()[menu.visible[0]].value.as_ref(), "alice");
        });
    }

    #[gpui::test]
    fn moving_the_caret_cannot_open_or_switch_matches(cx: &mut TestAppContext) {
        let closed = Rc::new(RefCell::new(Vec::new()));
        let log = closed.clone();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            TriggerMenu::from_options(
                "People",
                cx.focus_handle(),
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new("@", Vec::new())],
                    on_open_change: Some(Rc::new(move |open, trigger, details| {
                        if !open {
                            assert_eq!(trigger, Some("@"));
                            log.borrow_mut().push(details.reason);
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        menu.update(cx, |menu, cx| {
            let caret = Bounds::default();
            menu.update_editor("@al x", 5..5, caret, cx);
            menu.update_editor("@al x", 3..3, caret, cx);
            assert!(!menu.is_open());
            assert!(menu.reopen(cx));
            assert_eq!(menu.matched().unwrap().query, "al");
            menu.update_editor("@al x @", 7..7, caret, cx);
            assert_eq!(menu.matched().unwrap().range(), 6..7);
            menu.update_editor("@al x @", 1..1, caret, cx);
            assert!(!menu.is_open());
        });
        assert_eq!(*closed.borrow(), [TriggerMenuOpenChangeReason::CaretMove]);
    }

    #[gpui::test]
    fn programmatic_editor_changes_do_not_open_suggestions(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|_, cx| {
            TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", Vec::new())],
                cx.focus_handle(),
            )
        });
        menu.update(cx, |menu, cx| {
            menu.sync_editor_without_opening("@al", 3..3, Bounds::default(), cx);
            assert!(!menu.is_open());
            assert!(menu.reopen(cx));
            assert_eq!(menu.matched().unwrap().query, "al");
            menu.update_editor("@ali", 4..4, Bounds::default(), cx);
            assert_eq!(menu.matched().unwrap().query, "ali");
        });
    }

    #[gpui::test]
    fn reopening_without_a_match_stays_closed(cx: &mut TestAppContext) {
        let menu = cx.new(|cx| {
            TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", vec![])],
                cx.focus_handle(),
            )
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("hi", 2..2, Bounds::default(), cx);
            assert!(!menu.reopen(cx));
            assert!(!menu.is_open());
        });
    }

    #[gpui::test]
    fn trigger_query_reports_read_only_editor_text_once_per_query(cx: &mut TestAppContext) {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            TriggerMenu::from_options(
                "People",
                cx.focus_handle(),
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new("@", vec![])],
                    on_query_change: Some(Rc::new({
                        let heard = heard.clone();
                        move |query, details| {
                            assert_eq!(details.trigger, "@");
                            assert_eq!(
                                details.change.reason,
                                TriggerMenuQueryChangeReason::InputChange
                            );
                            heard.borrow_mut().push(query.to_owned());
                            details.change.cancel();
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("@al", 3..3, Bounds::default(), cx);
            assert_eq!(menu.matched().unwrap().query, "al");
            menu.update_editor("Hi @al", 6..6, Bounds::default(), cx);
            assert_eq!(menu.matched().unwrap().query, "al");
            menu.update_editor("Hi @ali", 7..7, Bounds::default(), cx);
            assert_eq!(menu.matched().unwrap().query, "ali");
        });
        assert_eq!(*heard.borrow(), ["al", "ali"]);
    }

    #[gpui::test]
    fn trigger_controller_set_open_and_close_preserve_options_and_veto(cx: &mut TestAppContext) {
        let controller = crate::trigger_menu::create_trigger_menu_controller();
        let veto = Rc::new(Cell::new(true));
        let heard = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            TriggerMenu::from_options(
                "People",
                cx.focus_handle(),
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new("@", vec![])],
                    controller: Some(controller.clone()),
                    on_open_change: Some(Rc::new({
                        let veto = veto.clone();
                        let heard = heard.clone();
                        move |open, trigger, details| {
                            if details.reason != TriggerMenuOpenChangeReason::InputChange {
                                assert_eq!(trigger, Some("@"));
                                assert!(matches!(&details.event, Some(crate::kernel::InputEvent::Key(key)) if key.keystroke.key == "escape"));
                                heard.borrow_mut().push((open, details.reason));
                                if !open && veto.get() {
                                    details.cancel();
                                }
                            }
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("@al", 3..3, Bounds::default(), cx);
            assert!(menu.is_open());
        });
        let event = Some(crate::kernel::InputEvent::Key(KeyDownEvent {
            keystroke: Keystroke::parse("escape").unwrap(),
            is_held: false,
            prefer_character_input: false,
        }));
        cx.update(|_, cx| {
            let close = TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::EscapeKey),
                event: event.clone(),
            };
            assert!(!controller.close(close.clone(), cx));
            assert!(menu.read(cx).is_open());
            veto.set(false);
            assert!(controller.set_open(false, close.clone(), cx));
            assert!(!controller.close(close, cx));
            assert!(controller.set_open(
                true,
                TriggerMenuChangeOptions {
                    reason: Some(TriggerMenuOpenChangeReason::Imperative),
                    event,
                },
                cx
            ));
            assert!(menu.read(cx).is_open());
        });
        assert_eq!(
            *heard.borrow(),
            [
                (false, TriggerMenuOpenChangeReason::EscapeKey),
                (false, TriggerMenuOpenChangeReason::EscapeKey),
                (true, TriggerMenuOpenChangeReason::Imperative),
            ]
        );
    }

    #[gpui::test]
    fn programmatic_reopen_restores_the_dismissed_query(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|_, cx| {
            TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", Vec::new())],
                cx.focus_handle(),
            )
        });
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&menu, move |_, changed: &TriggerQueryChanged, _| {
                events.borrow_mut().push(changed.0.clone());
            })
            .detach();
        });
        menu.update(cx, |menu, cx| {
            menu.update_editor("hi @al", 6..6, Bounds::default(), cx);
        });
        let matched = menu.read_with(cx, |menu, _| menu.matched().unwrap().clone());
        assert_eq!(*events.borrow(), [Some(matched.clone())]);
        menu.update(cx, |menu, cx| menu.dismiss(cx));
        assert_eq!(*events.borrow(), [Some(matched.clone()), None]);
        menu.update(cx, |menu, cx| {
            assert!(!menu.set_items(&matched, Vec::new(), cx));
            assert!(menu.reopen(cx));
        });
        assert_eq!(matched.query, "al");
        assert_eq!(
            *events.borrow(),
            [Some(matched.clone()), None, Some(matched)]
        );
    }

    #[gpui::test]
    fn command_collects_required_free_text_and_suggested_values(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|_, cx| {
            let mut name = TriggerArgument::new("name");
            name.required = true;
            let mut effort = TriggerArgument::new("effort");
            effort.required = true;
            effort.allow_custom_value = false;
            effort.items = Some(vec![TriggerSuggestion::new("high", "High")]);
            TriggerMenu::new(
                "Commands",
                vec![TriggerDefinition::new(
                    "/",
                    vec![TriggerSuggestion::new("model", "model")],
                )],
                cx.focus_handle(),
            )
            .with_command_arguments(
                "/",
                "model",
                vec![name, effort, TriggerArgument::new("notes")],
            )
        });
        let edits = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let selected = std::rc::Rc::new(std::cell::RefCell::new(None));
        cx.update(|_, cx| {
            let edits = edits.clone();
            cx.subscribe(&menu, move |_, edit: &TriggerArgumentEdit, _| {
                edits.borrow_mut().push(edit.clone())
            })
            .detach();
            let selected = selected.clone();
            cx.subscribe(&menu, move |_, selection: &TriggerCommandSelected, _| {
                selected.replace(Some(selection.clone()));
            })
            .detach();
        });
        let enter = Keystroke::parse("enter").unwrap();
        menu.update(cx, |menu, cx| {
            let mut sync = |menu: &mut TriggerMenu, text: &str| {
                menu.update_editor(text, text.len()..text.len(), Bounds::default(), cx)
            };
            sync(menu, "猫 /mo");
            assert!(menu.handle_key(&enter, cx));
            assert_eq!(menu.argument().unwrap().name.as_ref(), "name");
            assert!(menu.handle_key(&enter, cx));
            assert_eq!(menu.argument().unwrap().name.as_ref(), "name");
            let text = "猫 /model Ada Lovelace";
            menu.update_editor(text, text.len()..text.len(), Bounds::default(), cx);
            assert!(menu.handle_key(&enter, cx));
            assert_eq!(menu.argument().unwrap().name.as_ref(), "effort");
            let text = "猫 /model Ada Lovelace invalid";
            menu.update_editor(text, text.len()..text.len(), Bounds::default(), cx);
            assert!(menu.handle_key(&enter, cx));
            assert_eq!(menu.argument().unwrap().name.as_ref(), "effort");
            let text = "猫 /model Ada Lovelace hi";
            menu.update_editor(text, text.len()..text.len(), Bounds::default(), cx);
            assert!(menu.handle_key(&enter, cx));
            assert!(!menu.is_open());
        });
        assert_eq!(
            edits.borrow()[0],
            TriggerArgumentEdit {
                range: 4..7,
                replacement: "/model ".into()
            }
        );
        assert_eq!(edits.borrow()[1].replacement, "Ada Lovelace ");
        let selected = selected.borrow();
        let command = selected.as_ref().unwrap();
        assert_eq!(
            command.arguments,
            BTreeMap::from([
                ("name".into(), "Ada Lovelace".into()),
                ("effort".into(), "high".into())
            ])
        );
        assert_eq!(
            command.selection.matched.range(),
            4.."猫 /model Ada Lovelace hi".len()
        );
        assert_eq!(command.selection.replacement, "/model Ada Lovelace high ");
    }

    #[gpui::test]
    fn editor_can_dismiss_reopen_and_choose_with_tab(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|_, cx| {
            let mut item = TriggerSuggestion::new("ada", "Ada");
            item.after = TriggerAfter::Submit;
            let mut menu = TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", vec![item])],
                cx.focus_handle(),
            );
            menu.update_editor("Ping @a", 7..7, Bounds::default(), cx);
            menu
        });
        let selected = std::rc::Rc::new(std::cell::RefCell::new(None));
        cx.update({
            let selected = selected.clone();
            let menu = menu.clone();
            move |_, cx| {
                cx.subscribe(&menu, move |_, selection: &TriggerSelected, _| {
                    selected.replace(Some(selection.clone()));
                })
                .detach()
            }
        });
        menu.update(cx, |menu, cx| {
            assert!(menu.handle_key(&Keystroke::parse("escape").unwrap(), cx));
            menu.update_editor("Ping @ad", 8..8, Bounds::default(), cx);
            assert!(!menu.is_open());
            assert!(menu.handle_key(&Keystroke::parse("ctrl-space").unwrap(), cx));
            assert!(menu.is_open());
            assert!(menu.handle_key(&Keystroke::parse("tab").unwrap(), cx));
        });
        let chosen = selected.borrow();
        let chosen = chosen.as_ref().unwrap();
        assert_eq!(chosen.matched.range(), 5..8);
        assert_eq!(chosen.replacement, "@Ada ");
        assert_eq!(chosen.after, TriggerAfter::Compose);
    }
}
