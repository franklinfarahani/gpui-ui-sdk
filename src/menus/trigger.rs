//! Suggestions attached to the caret of an external editor.

use super::step;
use crate::text::{Token, TokenPatch};
use crate::{
    editors::{TokenChanged, TokenEdit, TokenInput},
    fold,
    lists::AsyncOptionsStatus,
};
use gpui::{
    AccessibleAction, Animation, AnimationExt, App, Bounds, Context, Entity, EventEmitter,
    FocusHandle, Focusable, KeyDownEvent, Keystroke, MouseButton, Pixels, Role, ScrollHandle,
    SharedString, Subscription, Task, WeakEntity, Window, div, prelude::*, px, rgb,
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
    Start,
    /// At the start of any line.
    Line,
    /// After whitespace, an opening delimiter, or an inline token.
    #[default]
    Word,
    /// At any character boundary.
    Anywhere,
}

/// What choosing a suggestion asks the editor to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerAfter {
    /// Insert and let the user keep composing.
    #[default]
    Compose,
    /// Keep offering the same trigger's suggestions after insertion.
    Continue,
    /// Insert and request submission, except when chosen with Tab.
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
        }
    }
}

/// Suggestions displayed under a common heading.
#[derive(Debug)]
pub struct TriggerSuggestionGroup {
    /// The heading displayed above the group's visible suggestions.
    pub label: SharedString,
    /// Suggestions in this group.
    pub items: Vec<TriggerSuggestion>,
}

/// Defines a trigger and the suggestions available for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerDefinition {
    /// Text opening the suggestions, such as `@` or `[[`.
    pub marker: SharedString,
    /// Boundary required before the marker.
    pub boundary: TriggerBoundary,
    /// Maximum query length in UTF-16 code units.
    pub max_length: usize,
    /// Maximum number of space-separated words, or no limit.
    pub max_words: Option<usize>,
    /// Maximum number of visible suggestions.
    pub max_visible: Option<usize>,
    /// Suggestions filtered by label.
    pub items: Vec<TriggerSuggestion>,
}

impl TriggerDefinition {
    /// Creates a word-boundary trigger accepting a single query word.
    pub fn new(marker: impl Into<SharedString>, items: Vec<TriggerSuggestion>) -> Self {
        Self {
            marker: marker.into(),
            boundary: TriggerBoundary::Word,
            max_length: 50,
            max_words: Some(1),
            max_visible: None,
            items,
        }
    }
}

/// The editor range matched by a trigger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerMatch {
    /// Trigger text.
    pub marker: SharedString,
    /// UTF-8 byte range of the trigger and query.
    pub range: Range<usize>,
    /// Text after the trigger and before the caret.
    pub query: String,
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

type PendingToken = Pin<Box<dyn Future<Output = Result<TokenPatch, String>>>>;
type SelectHandler = Rc<dyn Fn(&mut TriggerSelectDetails)>;

/// A selection before the default editor insertion.
pub struct TriggerSelectDetails {
    /// The edit that would be applied by default.
    pub selection: TriggerSelected,
    /// Accepted command arguments.
    pub arguments: BTreeMap<String, String>,
    prevented: bool,
    pending: Option<PendingToken>,
}

impl std::fmt::Debug for TriggerSelectDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerSelectDetails")
            .field("selection", &self.selection)
            .field("arguments", &self.arguments)
            .field("prevented", &self.prevented)
            .finish_non_exhaustive()
    }
}

impl TriggerSelectDetails {
    /// Leaves the matched text in place when the menu closes.
    pub fn prevent_default(&mut self) {
        self.prevented = true;
    }

    /// Resolves a token's metadata after the token is inserted.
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
        self.matched.range.start + self.frames.last().unwrap().prefix.len()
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

mod matching;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod parity_tests;
use matching::{Dismissed, accepts, default_pattern, find, snapshot_edit};

type TriggerLoad = Pin<Box<dyn Future<Output = Result<Vec<TriggerSuggestion>, SharedString>>>>;
type TriggerLoader = Rc<dyn Fn(String) -> TriggerLoad>;

#[derive(Debug)]
struct TriggerExit {
    anchor: Bounds<Pixels>,
    labels: Vec<SharedString>,
}

/// Caret-anchored suggestions for an external GPUI editor.
///
/// Forward editor updates through [`Self::update_editor`] and key events through
/// [`Self::handle_key`]. Apply [`TriggerSelected`] edits in the editor. Mount the view
/// alongside the editor to render suggestions without transferring focus.
pub struct TriggerMenu {
    label: SharedString,
    command_arguments: HashMap<(SharedString, SharedString), Vec<TriggerArgument>>,
    command: Option<Command>,
    rules: Vec<TriggerDefinition>,
    loaders: HashMap<SharedString, TriggerLoader>,
    load_task: Option<Task<()>>,
    groups: HashMap<SharedString, Vec<(Range<usize>, SharedString)>>,
    empty_part: Option<bool>,
    unindexed: HashSet<SharedString>,
    unfiltered: HashSet<SharedString>,
    controlled_open: Option<bool>,
    requested_open: bool,
    exit_duration: Duration,
    exit: Option<TriggerExit>,
    exit_task: Option<Task<()>>,
    load_status: AsyncOptionsStatus,
    load_error: Option<SharedString>,
    external_status: AsyncOptionsStatus,
    token_editor: Option<WeakEntity<TokenInput>>,
    editor_subscription: Option<Subscription>,
    token_kinds: HashMap<SharedString, SharedString>,
    on_select: Option<SelectHandler>,
    matched: Option<(usize, TriggerMatch)>,
    dismissed: Option<Dismissed>,
    patterns: HashMap<SharedString, fn(char) -> bool>,
    continuation: Option<(usize, usize)>,
    anchor: Bounds<Pixels>,
    editor_text: String,
    editor_caret: Option<usize>,
    visible: Vec<usize>,
    active: Option<usize>,
    focus: FocusHandle,
    scroll: ScrollHandle,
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

impl TriggerMenu {
    /// Creates a trigger menu using the editor's focus handle.
    pub fn new(
        label: impl Into<SharedString>,
        rules: Vec<TriggerDefinition>,
        focus: FocusHandle,
    ) -> Self {
        Self {
            label: label.into(),
            command_arguments: HashMap::new(),
            command: None,
            rules,
            loaders: HashMap::new(),
            load_task: None,
            groups: HashMap::new(),
            empty_part: None,
            unindexed: HashSet::new(),
            unfiltered: HashSet::new(),
            controlled_open: None,
            requested_open: false,
            exit_duration: Duration::ZERO,
            exit: None,
            exit_task: None,
            load_status: AsyncOptionsStatus::Idle,
            load_error: None,
            external_status: AsyncOptionsStatus::Idle,
            token_editor: None,
            editor_subscription: None,
            token_kinds: HashMap::new(),
            on_select: None,
            matched: None,
            dismissed: None,
            patterns: HashMap::new(),
            continuation: None,
            anchor: Bounds::default(),
            editor_text: String::new(),
            editor_caret: None,
            visible: Vec::new(),
            active: None,
            focus,
            scroll: ScrollHandle::new(),
            wrap: true,
            auto_highlight: true,
            announce_highlight: false,
        }
    }

    /// Replaces a marker's static suggestions with groups sharing one visible-item limit.
    #[must_use]
    pub fn with_groups(mut self, marker: &str, groups: Vec<TriggerSuggestionGroup>) -> Self {
        if let Some(rule) = self
            .rules
            .iter_mut()
            .find(|rule| rule.marker.as_ref() == marker)
        {
            rule.items.clear();
            let headings = groups
                .into_iter()
                .map(|group| {
                    let start = rule.items.len();
                    rule.items.extend(group.items);
                    (start..rule.items.len(), group.label)
                })
                .collect();
            self.groups.insert(rule.marker.clone(), headings);
        }
        self
    }

    /// Retains the filtered rows for this long after the menu closes.
    #[must_use]
    pub fn with_exit_duration(mut self, duration: Duration) -> Self {
        self.exit_duration = duration;
        self
    }

    fn exit_snapshot(&self) -> Option<TriggerExit> {
        (self.is_open() && !self.exit_duration.is_zero() && !self.visible.is_empty()).then(|| {
            TriggerExit {
                anchor: self.anchor,
                labels: self
                    .visible
                    .iter()
                    .map(|&index| self.suggestions()[index].label.clone())
                    .collect(),
            }
        })
    }

    fn update_exit(&mut self, snapshot: Option<TriggerExit>, cx: &mut Context<Self>) {
        if self.is_open() {
            self.exit.take();
            self.exit_task.take();
        } else if let Some(snapshot) = snapshot {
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
        let exit = self.exit_snapshot();
        self.controlled_open = Some(open);
        self.update_exit(exit, cx);
        let current = self.matched().cloned();
        if previous != current {
            cx.emit(TriggerQueryChanged(current));
        }
        cx.notify();
    }

    fn sync_open_request(&mut self, cx: &mut Context<Self>) {
        let open = self.wants_open();
        if open != self.requested_open {
            self.requested_open = open;
            if self.controlled_open.is_some() {
                cx.emit(TriggerOpenRequested(open));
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

    /// Applies token selections directly to this editor. Continue forwarding editor snapshots and keys.
    #[must_use]
    pub fn with_token_editor(mut self, editor: &Entity<TokenInput>) -> Self {
        self.token_editor = Some(editor.downgrade());
        self
    }

    /// Follows a token editor's edits until detached. Forward caret-only moves and keys separately.
    pub fn follow_token_editor(
        &mut self,
        editor: Option<&Entity<TokenInput>>,
        cx: &mut Context<Self>,
    ) {
        self.editor_subscription.take();
        self.dismiss(cx);
        self.command = None;
        self.continuation = None;
        self.matched = None;
        self.dismissed = None;
        self.refresh(cx);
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
            self.anchor,
            user_edit,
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
    pub fn on_select(mut self, handler: impl Fn(&mut TriggerSelectDetails) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// Updates an externally managed status, including when the query has no rows.
    pub fn set_status(&mut self, status: AsyncOptionsStatus, cx: &mut Context<Self>) {
        let previous = self.matched().cloned();
        let exit = self.exit_snapshot();
        self.external_status = status;
        self.sync_open_request(cx);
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
        F: Future<Output = Result<Vec<TriggerSuggestion>, SharedString>> + 'static,
    {
        self.loaders
            .insert(marker.into(), Rc::new(move |query| Box::pin(load(query))));
        self
    }

    /// Returns the current trigger's loader status.
    #[must_use]
    pub fn loading(&self) -> &AsyncOptionsStatus {
        if self.external_status == AsyncOptionsStatus::Idle {
            &self.load_status
        } else {
            &self.external_status
        }
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        self.cancel_load();
        let Some((id, expected)) = self.candidate().cloned() else {
            return;
        };
        let Some(loader) = self
            .loaders
            .get(&expected.marker)
            .filter(|_| self.command.is_none())
            .cloned()
        else {
            return;
        };
        self.rules[id].items.clear();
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
                        this.rules[id].items = items;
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
        self.load_error = None;
    }

    /// Sets whether arrow movement wraps and the first enabled match starts highlighted.
    #[must_use]
    pub fn with_keyboard_options(mut self, wrap: bool, auto_highlight: bool) -> Self {
        self.wrap = wrap;
        self.auto_highlight = auto_highlight;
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
        self.command
            .as_ref()
            .filter(|_| self.is_open())
            .map(Command::argument)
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
        let typed = text.get(command.matched.range.start..caret)?;
        while !typed.starts_with(&command.frames.last()?.prefix) {
            command.frames.pop();
        }
        let start = command.start();
        let query = text.get(start..caret)?;
        (!query.contains(['\n', '\r'])).then(|| {
            (
                command.rule,
                TriggerMatch {
                    marker: command.matched.marker.clone(),
                    range: start..caret,
                    query: query.to_owned(),
                },
            )
        })
    }

    /// Returns the match currently offering suggestions.
    #[must_use]
    pub fn matched(&self) -> Option<&TriggerMatch> {
        self.matched
            .as_ref()
            .filter(|_| self.is_open())
            .map(|(_, matched)| matched)
    }

    fn candidate(&self) -> Option<&(usize, TriggerMatch)> {
        self.matched
            .as_ref()
            .filter(|(id, matched)| !self.is_dismissed(*id, matched))
    }

    fn is_dismissed(&self, id: usize, matched: &TriggerMatch) -> bool {
        self.dismissed.as_ref().is_some_and(|dismissed| {
            dismissed.rule == id && dismissed.range.start == matched.range.start
        })
    }

    /// Whether the current match is showing suggestions, argument input, or an empty or loading state.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.controlled_open != Some(false) && self.wants_open()
    }

    fn wants_open(&self) -> bool {
        self.candidate().is_some_and(|(id, matched)| {
            self.command.is_some()
                || !self.visible.is_empty()
                || *self.loading() != AsyncOptionsStatus::Idle
                || self.empty_part.unwrap_or_else(|| {
                    self.rules[*id].items.is_empty() && !self.loaders.contains_key(&matched.marker)
                })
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
        self.sync_editor(text, selection, caret, true, cx);
    }

    /// Synchronizes a programmatic editor update without opening suggestions.
    pub fn sync_editor_without_opening(
        &mut self,
        text: &str,
        selection: Range<usize>,
        caret: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.sync_editor(text, selection, caret, false, cx);
    }

    fn sync_editor(
        &mut self,
        text: &str,
        selection: Range<usize>,
        caret: Bounds<Pixels>,
        user_edit: bool,
        cx: &mut Context<Self>,
    ) {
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
                        .get(&self.rules[id].marker)
                        .copied()
                        .unwrap_or(default_pattern),
                )
                .then(|| {
                    (
                        id,
                        TriggerMatch {
                            marker: self.rules[id].marker.clone(),
                            range: start..selection.end,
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
                        && matched.range.start == old.range.start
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
        if result.is_none() {
            self.continuation = None;
        }
        if self.matched != result {
            self.matched = result;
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
            .position(|rule| rule.marker.as_ref() == marker)
        else {
            return false;
        };
        let previous = self.matched().cloned();
        let exit = self.exit_snapshot();
        self.empty_part = Some(empty_part);
        self.unindexed.insert(self.rules[rule].marker.clone());
        self.groups.remove(marker);
        self.rules[rule].items = items;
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
        items: Vec<TriggerSuggestion>,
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
        self.groups.remove(&self.rules[id].marker);
        self.rules[id].items = items;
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
        if self.is_open()
            && let Some((id, matched)) = &self.matched
        {
            let exit = self.exit_snapshot();
            self.dismissed = Some(Dismissed {
                rule: *id,
                range: matched.range.clone(),
                marker_len: (matched.range.len() - matched.query.len())
                    .max(usize::from(self.command.is_some())),
            });
            self.cancel_load();
            self.sync_open_request(cx);
            self.update_exit(exit, cx);
            cx.emit(TriggerQueryChanged(None));
            cx.notify();
        }
    }

    /// Explicitly requests suggestions at the current caret, including after a selection move.
    pub fn reopen(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_open() {
            return false;
        }
        if self.matched.is_none() {
            self.matched = self
                .editor_caret
                .and_then(|caret| find(&self.editor_text, caret, 0, &self.rules, &self.patterns));
        }
        if self.matched.is_none() {
            return false;
        }
        self.dismissed = None;
        self.start_load(cx);
        self.refresh(cx);
        if !self.is_open() {
            return false;
        }
        self.update_exit(None, cx);
        cx.emit(TriggerQueryChanged(self.matched().cloned()));
        cx.notify();
        true
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.visible.clear();
        if let Some((id, matched)) = &self.matched {
            let rule = &self.rules[*id];
            let remote = self.command.is_none() && self.loaders.contains_key(&matched.marker);
            let unfiltered = remote || self.unfiltered.contains(&rule.marker);
            let query = fold(&matched.query);
            self.visible = self
                .suggestions()
                .iter()
                .enumerate()
                .filter(|(_, item)| unfiltered || fold(&item.label).contains(&query))
                .take(rule.max_visible.unwrap_or(usize::MAX))
                .map(|(id, _)| id)
                .collect();
        }
        self.active = if self.auto_highlight {
            self.enabled().next()
        } else {
            None
        };
        self.announce_highlight = false;
        self.sync_open_request(cx);
        self.emit_highlight(None, cx);
    }

    fn emit_highlight(&self, keystroke: Option<Keystroke>, cx: &mut Context<Self>) {
        if self.is_open()
            && let Some(active) = self.active
            && let Some(index) = self.visible.iter().position(|&item| item == active)
        {
            cx.emit(TriggerHighlightChanged {
                value: self.suggestions()[active].value.clone(),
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

    /// Chooses the visible, enabled suggestion with this value in the current level.
    pub fn choose_value(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        if !self.is_open() {
            return false;
        }
        let item = self
            .enabled()
            .find(|&id| self.suggestions()[id].value.as_ref() == value);
        item.is_some_and(|id| self.choose(id, false, cx))
    }

    fn choose(&mut self, item: usize, tab: bool, cx: &mut Context<Self>) -> bool {
        if !self.is_open() || !self.enabled().any(|id| id == item) {
            return false;
        }
        let Some((id, matched)) = self.matched.clone() else {
            return false;
        };
        if self.command.is_some() {
            return self.accept_argument(Some(item), tab, cx);
        }
        let item = self.rules[id].items[item].clone();
        if let Some(arguments) = self
            .command_arguments
            .get(&(matched.marker.clone(), item.value.clone()))
            && !arguments.is_empty()
        {
            let prefix = format!("{}{} ", matched.marker, item.label);
            let edit = TriggerArgumentEdit {
                range: matched.range.clone(),
                replacement: prefix.clone(),
            };
            self.command = Some(Command {
                rule: id,
                matched,
                item,
                arguments: arguments.clone(),
                frames: vec![ArgumentFrame {
                    prefix,
                    value: None,
                }],
            });
            self.enter_argument(edit, cx);
            return true;
        }
        let after = if tab && item.after == TriggerAfter::Submit {
            TriggerAfter::Compose
        } else {
            item.after
        };
        let replacement = item.insert.as_ref().map_or_else(
            || format!("{}{} ", matched.marker, item.label),
            ToString::to_string,
        );
        self.continuation = (after == TriggerAfter::Continue)
            .then_some((id, matched.range.start + replacement.len()));
        let selection = TriggerSelected {
            value: item.value.clone(),
            matched,
            replacement,
            after,
        };
        self.dismiss(cx);
        self.complete_selection(selection, item, None, cx);
        true
    }

    fn enter_argument(&mut self, edit: TriggerArgumentEdit, cx: &mut Context<Self>) {
        let command = self.command.as_ref().unwrap();
        let start = command.start();
        let matched = TriggerMatch {
            marker: command.matched.marker.clone(),
            range: start..start,
            query: String::new(),
        };
        self.matched = Some((command.rule, matched.clone()));
        self.dismissed = None;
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
                    range: matched.range,
                    replacement: text,
                },
                cx,
            );
            return true;
        }

        self.dismiss(cx);
        let command = self.command.take().unwrap();
        let mut replacement = format!("{}{} ", command.matched.marker, command.item.label);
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
        whole_match.range.end = matched.range.end;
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
            .then_some((id, whole_match.range.start + replacement.len()));
        let selection = TriggerSelected {
            value: command.item.value.clone(),
            matched: whole_match,
            replacement,
            after,
        };
        self.complete_selection(selection, command.item, Some(arguments), cx);
        true
    }

    fn complete_selection(
        &mut self,
        selection: TriggerSelected,
        item: TriggerSuggestion,
        arguments: Option<BTreeMap<String, String>>,
        cx: &mut Context<Self>,
    ) {
        let is_command = arguments.is_some();
        let mut details = TriggerSelectDetails {
            selection,
            arguments: arguments.unwrap_or_default(),
            prevented: false,
            pending: None,
        };
        if let Some(handler) = &self.on_select {
            handler(&mut details);
        }
        if details.prevented {
            self.continuation = None;
            return;
        }
        let selection = details.selection;
        if let Some(editor) = self.token_editor.as_ref().and_then(WeakEntity::upgrade) {
            editor.update(cx, |editor, cx| {
                let text = editor.offset_text();
                let range = selection.matched.range.clone();
                if text != self.editor_text || text.get(range.clone()).is_none() {
                    return;
                }
                let range = text[..range.start].chars().count()..text[..range.end].chars().count();
                if item.insert.is_some() {
                    editor.replace_range(
                        range,
                        vec![crate::inputs::TokenSegment::Text(selection.replacement)],
                        cx,
                    );
                    return;
                }
                let kind = self
                    .token_kinds
                    .get(&selection.matched.marker)
                    .map_or("mention", |kind| kind.as_ref());
                let label = std::iter::once(item.label.as_ref())
                    .chain(details.arguments.values().map(String::as_str))
                    .collect::<Vec<_>>()
                    .join(" ");
                let token = Token {
                    id: String::new(),
                    r#type: kind.to_owned(),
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
        if is_command {
            cx.emit(TriggerCommandSelected {
                selection: selection.clone(),
                arguments: details.arguments,
            });
        }
        cx.emit(selection);
    }

    /// Handles popup keys forwarded by the editor. Returns whether the editor
    /// should consume the event. Modifier keys, typing, and caret motion stay in the editor.
    pub fn handle_key(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let mods = stroke.modifiers;
        if stroke.key == "space" && mods.control && !mods.shift && !mods.alt && !mods.platform {
            return self.reopen(cx);
        }
        if self.is_open() && stroke.key == "enter" && (mods.control || mods.platform) {
            return true;
        }
        if !self.is_open()
            || mods.control
            || mods.platform
            || mods.alt
            || mods.shift
            || mods.function
        {
            return false;
        }
        match stroke.key.as_str() {
            "escape" => self.dismiss(cx),
            "up" | "down" => {
                let enabled = self.enabled().collect::<Vec<_>>();
                self.active = step(&enabled, self.active, stroke.key == "down", self.wrap);
                self.announce_highlight = true;
                self.emit_highlight(Some(stroke.clone()), cx);
                if let Some(index) = self
                    .active
                    .and_then(|id| self.visible.iter().position(|&item| item == id))
                {
                    self.scroll.scroll_to_item(index);
                }
                cx.notify();
            }
            "enter" | "tab" => {
                let tab = stroke.key == "tab";
                let chosen = if self.command.is_some() {
                    self.accept_argument(self.active, tab, cx)
                } else {
                    self.active.is_some_and(|item| self.choose(item, tab, cx))
                };
                return chosen || stroke.key == "enter";
            }
            _ => return false,
        }
        true
    }
}

impl Render for TriggerMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let argument = self.argument();
        let hint = self
            .command
            .as_ref()
            .filter(|_| self.is_open())
            .map(|command| {
                let typing = self
                    .matched()
                    .is_some_and(|matched| !matched.query.is_empty());
                command.arguments[command.frames.len() - usize::from(!typing)..]
                    .iter()
                    .map(|arg| {
                        arg.hint
                            .as_ref()
                            .map_or_else(|| format!("<{}>", arg.name), ToString::to_string)
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|hint| !hint.is_empty());
        let indexed = self
            .matched()
            .is_some_and(|matched| !self.unindexed.contains(&matched.marker));
        let groups = self
            .matched()
            .and_then(|matched| self.groups.get(&matched.marker))
            .filter(|_| {
                self.command.is_none()
                    && self
                        .matched()
                        .is_some_and(|matched| !self.loaders.contains_key(&matched.marker))
            });
        div()
            .id("trigger-menu")
            .when_some(self.exit.as_ref(), |view, exit| {
                view.child(crate::popup(
                    exit.anchor,
                    div()
                        .id("trigger-menu-exit")
                        .p_1()
                        .bg(rgb(palette.surface))
                        .rounded_md()
                        .shadow_lg()
                        .children(
                            exit.labels
                                .iter()
                                .cloned()
                                .map(|label| div().h(px(30.)).px_2().child(label)),
                        )
                        .with_animation(
                            "trigger-menu-exit-fade",
                            Animation::new(self.exit_duration),
                            |panel, progress| panel.opacity(1. - progress),
                        ),
                ))
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_key(&event.keystroke, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }))
            .when_some(
                hint.clone()
                    .filter(|_| argument.is_some_and(|arg| arg.items.is_none())),
                |view, hint| {
                    view.child(crate::popup(
                        self.anchor,
                        div()
                            .id("trigger-argument-hint")
                            .role(Role::Status)
                            .child(hint),
                    ))
                },
            )
            .when(
                self.is_open() && self.argument().is_none_or(|arg| arg.items.is_some()),
                |view| {
                    view.child(crate::popup(
                        self.anchor,
                        div()
                            .id("trigger-menu-options")
                            .role(Role::ListBox)
                            .aria_label(self.label.clone())
                            .occlude()
                            .min_w(px(160.))
                            .max_h(px(240.).min(window.viewport_size().height))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .bg(rgb(palette.surface))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .rounded_md()
                            .shadow_lg()
                            .p_1()
                            .when_some(hint, |view, hint| {
                                view.child(
                                    div()
                                        .id("trigger-argument-hint")
                                        .role(Role::Status)
                                        .child(hint),
                                )
                            })
                            .when_some(
                                match self.loading() {
                                    AsyncOptionsStatus::Idle => None,
                                    AsyncOptionsStatus::Loading => {
                                        Some("Loading suggestions…".into())
                                    }
                                    AsyncOptionsStatus::Error => self
                                        .load_error
                                        .clone()
                                        .or_else(|| Some("Could not load suggestions".into())),
                                },
                                |view, status| {
                                    view.child(
                                        div()
                                            .id("trigger-load-status")
                                            .role(Role::Status)
                                            .child(status),
                                    )
                                },
                            )
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                            .on_mouse_down_out(
                                cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                                    this.dismiss(cx)
                                }),
                            )
                            .when(
                                self.visible.is_empty()
                                    && *self.loading() == AsyncOptionsStatus::Idle,
                                |d| {
                                    d.child(
                                        div()
                                            .id("trigger-menu-empty")
                                            .role(Role::Status)
                                            .p_2()
                                            .child("No suggestions"),
                                    )
                                },
                            )
                            .children(self.visible.iter().enumerate().map(|(position, &index)| {
                                let item = &self.suggestions()[index];
                                let active = self.active == Some(index);
                                let view = cx.weak_entity();
                                let heading = groups.and_then(|groups| {
                                    groups.iter().find_map(|(range, label)| {
                                        (range.contains(&index)
                                            && (position == 0
                                                || !range.contains(&self.visible[position - 1])))
                                        .then(|| label.clone())
                                    })
                                });
                                let row = div()
                                    .id(("suggestion", index))
                                    .debug_selector(move || format!("trigger-suggestion-{index}"))
                                    .role(Role::ListBoxOption)
                                    .aria_label(item.label.clone())
                                    .aria_selected(active && self.announce_highlight)
                                    .when(indexed, |row| {
                                        row.aria_position_in_set(position + 1)
                                            .aria_size_of_set(self.visible.len())
                                    })
                                    .h(px(30.))
                                    .px_2()
                                    .flex()
                                    .items_center()
                                    .rounded_sm()
                                    .child(item.label.clone())
                                    .when(active, |d| d.bg(rgb(palette.highlight)))
                                    .when(item.disabled, |d| {
                                        d.opacity(0.45).aria_description("Unavailable")
                                    })
                                    .when(!item.disabled, |d| {
                                        d.cursor_pointer()
                                            .on_hover(cx.listener(
                                                move |this, hovered: &bool, _, cx| {
                                                    if *hovered
                                                        && this.is_open()
                                                        && this.enabled().any(|id| id == index)
                                                        && this.active != Some(index)
                                                    {
                                                        this.active = Some(index);
                                                        this.announce_highlight = true;
                                                        this.emit_highlight(None, cx);
                                                        cx.notify();
                                                    }
                                                },
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.choose(index, false, cx);
                                            }))
                                            .on_a11y_action(
                                                AccessibleAction::Click,
                                                move |_, _, cx| {
                                                    _ = view.update(cx, |this, cx| {
                                                        this.choose(index, false, cx)
                                                    });
                                                },
                                            )
                                    });
                                div()
                                    .when_some(heading, |group, label| {
                                        group.child(div().px_2().child(label))
                                    })
                                    .child(row)
                            })),
                    ))
                },
            )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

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
                    assert_eq!(query, "al");
                    Ok(vec![TriggerSuggestion::new("alpha", "First letter")])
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
                async { Ok(vec![TriggerSuggestion::new("alpha", "alpha")]) }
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
        assert_eq!(&text[matched.range], "＠É");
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
        assert_eq!(matched.range, 5..8);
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
                    vec![TriggerSuggestion::new("alice", "Alice")]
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
        let (menu, cx) = cx.add_window_view(|_, cx| {
            TriggerMenu::new(
                "People",
                vec![TriggerDefinition::new("@", Vec::new())],
                cx.focus_handle(),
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
            assert_eq!(menu.matched().unwrap().range, 6..7);
            menu.update_editor("@al x @", 1..1, caret, cx);
            assert!(!menu.is_open());
        });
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
            command.selection.matched.range,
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
        assert_eq!(chosen.matched.range, 5..8);
        assert_eq!(chosen.replacement, "@Ada ");
        assert_eq!(chosen.after, TriggerAfter::Compose);
    }
}
