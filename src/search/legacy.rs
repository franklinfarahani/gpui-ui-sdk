//! Test fixtures for searchable list behaviors awaiting migration to the native parts.
//! Production Command uses the dedicated engine in the parent module.

#![allow(dead_code)]

use crate::lists::{AsyncOptions, AsyncOptionsStatus};
use crate::text::{MatchMode, fuzzy_score, match_ranges, match_segments};

use crate::{
    agent::{Control, State},
    collections::{Command as RankedItem, rank_commands},
    forms::{FormControl, FormValue, Violation},
    text::TextInput,
};
use gpui::{prelude::*, *};
use serde::Serialize;
use serde_json::Value;
use std::{future::Future, marker::PhantomData, pin::Pin, time::Duration};

/// Option or command shown in a search list.
#[derive(Clone, Debug)]
pub(crate) struct SearchItem<K> {
    /// Stable identity, unique within the field.
    pub(crate) key: K,
    /// Displayed and searched text.
    pub(crate) label: SharedString,
    /// Additional searchable terms.
    pub(crate) keywords: Vec<String>,
    /// Optional heading shared by adjacent rows.
    pub(crate) group: Option<SharedString>,
    /// Whether the item is unavailable.
    pub(crate) disabled: bool,
    /// Optional command shortcut.
    pub(crate) shortcut: Option<Keystroke>,
    /// Child page, if selecting this command opens a page.
    pub(crate) page: Option<Vec<Self>>,
}

impl<K> SearchItem<K> {
    /// Creates an enabled item with no additional search terms or child page.
    pub(crate) fn new(key: K, label: impl Into<SharedString>) -> Self {
        Self {
            key,
            label: label.into(),
            keywords: Vec::new(),
            group: None,
            disabled: false,
            shortcut: None,
            page: None,
        }
    }
}

/// Which option receives the highlight as the visible results change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AutoHighlight {
    /// Retain a surviving highlight without choosing a replacement.
    #[default]
    None,
    /// Automatically highlight the first enabled result for a nonempty query.
    OnQuery,
    /// Automatically highlight the first enabled result even for an empty query.
    Always,
    /// Prefer the selected item.
    Selected,
}

/// Initial options shared by the native search controls.
#[derive(Clone, Debug)]
pub(crate) struct SearchOptions<K> {
    /// Search mode, or the control's default when omitted.
    pub(crate) filter: Option<MatchMode>,
    /// Highlight policy, or the control's default when omitted.
    pub(crate) auto_highlight: Option<AutoHighlight>,
    /// Show these items in place of the regular list for an empty query.
    pub(crate) empty_items: Option<Vec<SearchItem<K>>>,
    /// Wrap keyboard navigation at the ends.
    pub(crate) looping: bool,
    /// Disable all input and activation.
    pub(crate) disabled: bool,
    /// Display the field value without accepting edits.
    pub(crate) read_only: bool,
    /// Text shown when a completed load has no results.
    pub(crate) empty_message: SharedString,
}

impl<K> Default for SearchOptions<K> {
    fn default() -> Self {
        Self {
            filter: None,
            auto_highlight: None,
            empty_items: None,
            looping: false,
            disabled: false,
            read_only: false,
            empty_message: "No results".into(),
        }
    }
}

/// Convert free-form input to a typed selection.
pub(crate) type CustomValue<K> = Box<dyn Fn(&str) -> Option<K>>;

/// Combobox construction options. A key is used for both listed and custom values.
pub(crate) struct ComboboxOptions<K> {
    /// Shared list and field behavior.
    pub(crate) search: SearchOptions<K>,
    /// Initial selection in display order.
    pub(crate) selected: Vec<K>,
    /// Initial query. A single selection's label is used when omitted.
    pub(crate) query: Option<String>,
    /// Start with the list open.
    pub(crate) open: bool,
    /// Toggle individual selections and display removable chips.
    pub(crate) multiple: bool,
    /// Maximum number of selections in multiple mode.
    pub(crate) max_selected: Option<usize>,
    /// Preserve text after adding an item in multiple mode.
    pub(crate) keep_query: bool,
    /// Convert unmatched committed text into a value. Returning None rejects it.
    pub(crate) custom_value: Option<CustomValue<K>>,
}

impl<K> std::fmt::Debug for ComboboxOptions<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComboboxOptions")
            .field("query", &self.query)
            .field("open", &self.open)
            .field("multiple", &self.multiple)
            .field("max_selected", &self.max_selected)
            .field("keep_query", &self.keep_query)
            .finish_non_exhaustive()
    }
}

impl<K> Default for ComboboxOptions<K> {
    fn default() -> Self {
        Self {
            search: SearchOptions::default(),
            selected: Vec::new(),
            query: None,
            open: false,
            multiple: false,
            max_selected: None,
            keep_query: false,
            custom_value: None,
        }
    }
}

/// Autocomplete construction options.
#[derive(Clone, Debug, Default)]
pub(crate) struct AutocompleteOptions {
    /// Shared list and field behavior.
    pub(crate) search: SearchOptions<String>,
    /// Initial text.
    pub(crate) value: String,
    /// Start with the suggestions open.
    pub(crate) open: bool,
    /// Open suggestions when the editor gains focus.
    pub(crate) open_on_focus: bool,
    /// Show a matching suffix selected in the input. Right or End accepts it.
    pub(crate) inline_complete: bool,
    /// Submit immediately when a suggestion is selected.
    pub(crate) submit_on_select: bool,
}

/// A selection, text, popup, or navigation event from a search control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchEvent<K> {
    /// Text used to filter the list changed, or a controlled command requested a change.
    QueryChanged(String),
    /// The popup opened or closed.
    OpenChanged(bool),
    /// The option highlight changed, or a controlled command requested a change.
    HighlightChanged(Option<K>),
    /// Combobox selection changed.
    SelectionChanged(Vec<K>),
    /// Autocomplete text was submitted, including free input.
    Submitted(String),
    /// An autocomplete suggestion was chosen, identified by its key.
    SuggestionSelected(K),
    /// A command was invoked.
    Action(K),
    /// Command page stack changed.
    PagesChanged(Vec<K>),
    /// The user requested more options.
    LoadMore,
}

/// Where the search editor is mounted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SearchInputPlacement {
    /// Keeps the editor beside the trigger.
    #[default]
    Inline,
    /// Mounts a search-only editor inside the popup.
    Popup,
    /// Moves the editor into the bottom sheet header while open.
    SheetHeader,
}

/// Autocomplete text requested by a user edit or suggestion press.
#[derive(Clone, Debug)]
pub(crate) struct SearchValueChanged<K> {
    /// What requested the change.
    pub(crate) reason: SearchValueReason,
    /// The requested editor text.
    pub(crate) value: String,
    /// The pressed suggestion, including its key even when labels match.
    pub(crate) item: Option<SearchItem<K>>,
}

/// The user action that requested an autocomplete value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchValueReason {
    /// The user edited the search text.
    InputChange,
    /// The user selected a suggestion.
    ItemPress,
}

#[derive(Debug)]
struct PopupExit<K> {
    rows: Vec<SearchItem<K>>,
    duration: Duration,
    query: String,
    committed_label: bool,
    _task: Task<()>,
}

enum Behavior<K> {
    Combobox {
        multiple: bool,
        selected: Vec<K>,
        max_selected: Option<usize>,
        keep_query: bool,
        custom_value: Option<CustomValue<K>>,
        selected_labels: Vec<(K, SharedString)>,
    },
    Autocomplete {
        open_on_focus: bool,
        inline_complete: bool,
        submit_on_select: bool,
    },
    Command {
        pages: Vec<K>,
        previous_queries: Vec<String>,
    },
}

type SelectionGuard<K> = Box<dyn Fn(&[K]) -> bool>;

type QueryEdit = Box<dyn Fn(&str) -> Option<String>>;

type ValueChangeListener<K> = Box<dyn Fn(&SearchValueChanged<K>)>;

type Filter<K> = Box<dyn Fn(&SearchItem<K>, &str) -> f64>;

type ActionGuard<K> = Box<dyn Fn(&K) -> bool>;

/// A cancellable selection dispatched before a command opens a page or runs an action.
#[derive(Debug)]
pub(crate) struct CommandSelectEvent<'a, K> {
    key: &'a K,
    default_prevented: bool,
}

impl<'a, K> CommandSelectEvent<'a, K> {
    /// Returns the selected command's key.
    #[must_use]
    pub(crate) fn key(&self) -> &'a K {
        self.key
    }

    /// Cancels the command's default behavior.
    pub(crate) fn prevent_default(&mut self) {
        self.default_prevented = true;
    }

    /// Returns whether the command's default behavior was canceled.
    #[must_use]
    pub(crate) fn default_prevented(&self) -> bool {
        self.default_prevented
    }
}

type CommandSelectListener<K> = Box<dyn Fn(&mut CommandSelectEvent<'_, K>)>;

type ActionFuture = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;

/// Historical GPUI implementation behind [Combobox] and [Autocomplete].
pub(crate) struct Search<K, Options> {
    pub(crate) input: Entity<TextInput>,
    pub(crate) focus: FocusHandle,
    label: SharedString,
    pub(crate) scroll: ScrollHandle,
    options: SearchOptions<K>,
    field_disabled: bool,
    mode: MatchMode,
    filter: Option<Filter<K>>,
    auto_highlight: AutoHighlight,
    items: Vec<SearchItem<K>>,
    behavior: Behavior<K>,
    query: String,
    initial_query: String,
    initial_selection: Vec<K>,
    open: bool,
    exit_duration: Duration,
    exit: Option<PopupExit<K>>,
    input_placement: SearchInputPlacement,
    adaptive_popup: Option<bool>,
    trigger_focus: FocusHandle,
    trigger_label: Option<SharedString>,
    separators_before: Vec<K>,
    pub(crate) highlighted: Option<K>,
    highlight_moved: bool,
    controlled_highlight: bool,
    pub(crate) controlled_pages: bool,
    controlled_query: bool,
    composing_query: Option<String>,
    proposed_query: Option<String>,
    proposed_highlight: Option<Option<K>>,
    inline_eligible: bool,
    query_edit: Option<QueryEdit>,
    value_change_listener: Option<ValueChangeListener<K>>,
    selection_guard: Option<SelectionGuard<K>>,
    close_on_focus_out: bool,
    opening_guard: Option<Box<dyn Fn() -> bool>>,
    chips_label: Option<SharedString>,
    deleted_selection: Option<(K, Option<SharedString>)>,
    status: AsyncOptionsStatus,
    source: Option<(Entity<AsyncOptions<SearchItem<K>>>, Subscription)>,
    more: bool,
    async_results_pending: bool,
    action_guard: Option<ActionGuard<K>>,
    command_select_listener: Option<CommandSelectListener<K>>,
    action: Option<Box<dyn Fn(K) -> ActionFuture>>,
    pending: Vec<(K, Task<()>)>,
    action_error: Option<(K, SharedString)>,
    create_action: Option<Box<dyn Fn(String) -> ActionFuture>>,
    create_task: Option<Task<()>>,
    create_highlighted: bool,
    create_error: Option<SharedString>,
    popup_session: u64,
    committed_label: bool,
    _options: PhantomData<Options>,
    _subscriptions: Vec<Subscription>,
}

impl<K, Options> std::fmt::Debug for Search<K, Options> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Search")
            .field("input", &self.input)
            .field("focus", &self.focus)
            .field("label", &self.label)
            .field("scroll", &self.scroll)
            .field("field_disabled", &self.field_disabled)
            .field("mode", &self.mode)
            .field("auto_highlight", &self.auto_highlight)
            .field("query", &self.query)
            .field("initial_query", &self.initial_query)
            .field("open", &self.open)
            .field("exit_duration", &self.exit_duration)
            .field("input_placement", &self.input_placement)
            .field("adaptive_popup", &self.adaptive_popup)
            .field("trigger_focus", &self.trigger_focus)
            .field("trigger_label", &self.trigger_label)
            .field("highlight_moved", &self.highlight_moved)
            .field("controlled_highlight", &self.controlled_highlight)
            .field("controlled_query", &self.controlled_query)
            .field("composing_query", &self.composing_query)
            .field("proposed_query", &self.proposed_query)
            .field("inline_eligible", &self.inline_eligible)
            .field("close_on_focus_out", &self.close_on_focus_out)
            .field("chips_label", &self.chips_label)
            .field("status", &self.status)
            .field("more", &self.more)
            .field("async_results_pending", &self.async_results_pending)
            .field("create_task", &self.create_task)
            .field("create_highlighted", &self.create_highlighted)
            .field("create_error", &self.create_error)
            .field("popup_session", &self.popup_session)
            .field("committed_label", &self.committed_label)
            .field("_subscriptions", &self._subscriptions)
            .finish_non_exhaustive()
    }
}

/// Editable single or multiple selection from a list of options.
pub(crate) type Combobox<K = String> = Search<K, ComboboxOptions<K>>;

/// Free-text input with optional suggestions.
pub(crate) type Autocomplete = Search<String, AutocompleteOptions>;

impl<K: Clone + Eq + 'static> Combobox<K> {
    /// Creates a combobox using the shared native text editor.
    pub(crate) fn new(
        placeholder: impl Into<SharedString>,
        items: Vec<SearchItem<K>>,
        options: ComboboxOptions<K>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut selected = Vec::new();
        let mut selected_labels = Vec::new();
        for key in options.selected {
            if selected.contains(&key) {
                continue;
            }
            if let Some(item) = find_item(&items, &key).or_else(|| {
                find_item(
                    options.search.empty_items.as_deref().unwrap_or_default(),
                    &key,
                )
            }) {
                selected_labels.push((key.clone(), item.label.clone()));
            }
            selected.push(key);
            if !options.multiple {
                break;
            }
        }
        let query = options.query.unwrap_or_else(|| {
            if options.multiple {
                String::new()
            } else {
                selected_labels
                    .first()
                    .map_or_else(String::new, |(_, label)| label.to_string())
            }
        });
        let behavior = Behavior::Combobox {
            multiple: options.multiple,
            selected,
            max_selected: options.max_selected,
            keep_query: options.keep_query,
            custom_value: options.custom_value,
            selected_labels,
        };
        Self::build(
            placeholder,
            items,
            options.search,
            behavior,
            (query, options.open),
            window,
            cx,
        )
    }

    /// Returns the selected keys in insertion order.
    pub(crate) fn selected(&self) -> &[K] {
        match &self.behavior {
            Behavior::Combobox { selected, .. } => selected,
            _ => unreachable!(),
        }
    }

    /// Replaces the selected values, retaining order and ignoring duplicate keys.
    pub(crate) fn set_selected(
        &mut self,
        keys: impl IntoIterator<Item = K>,
        cx: &mut Context<Self>,
    ) {
        self.deleted_selection = None;
        let Behavior::Combobox {
            selected,
            selected_labels,
            multiple,
            ..
        } = &mut self.behavior
        else {
            return;
        };
        let mut next = Vec::new();
        let mut labels = Vec::new();
        for key in keys {
            if next.contains(&key) {
                continue;
            }
            let label = find_item(&self.items, &key)
                .or_else(|| {
                    find_item(
                        self.options.empty_items.as_deref().unwrap_or_default(),
                        &key,
                    )
                })
                .map(|item| item.label.clone())
                .or_else(|| {
                    selected_labels
                        .iter()
                        .find(|(current, _)| current == &key)
                        .map(|(_, label)| label.clone())
                });
            if let Some(label) = label {
                labels.push((key.clone(), label));
            }
            next.push(key);
            if !*multiple {
                break;
            }
        }
        if *selected != next {
            *selected = next;
            *selected_labels = labels;
            cx.emit(SearchEvent::SelectionChanged(selected.clone()));
        }
        if !*multiple {
            let label = selected_labels
                .first()
                .map_or_else(String::new, |(_, label)| label.to_string());
            self.committed_label = !selected.is_empty();
            self.write_input(&label, cx);
            self.change_query(label, false, cx);
        }
        self.reconcile(cx);
        cx.notify();
    }

    /// Clears the selection and editor when the field is editable.
    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        if self.editable() && self.selection_allowed(&[]) {
            self.set_selected([], cx);
            self.set_query("", cx);
        }
    }

    /// Overrides the accessible name of the chips toolbar.
    pub(crate) fn set_chips_label(
        &mut self,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.chips_label = Some(label.into());
        cx.notify();
    }

    /// Shows a Create option for unmatched text and runs its async action.
    /// The owner can update the selection and items independently.
    pub(crate) fn set_create_action<F>(
        &mut self,
        action: impl Fn(String) -> F + 'static,
        cx: &mut Context<Self>,
    ) where
        F: Future<Output = Result<(), SharedString>> + 'static,
    {
        self.cancel_create(cx);
        self.create_action = Some(Box::new(move |query| Box::pin(action(query))));
        cx.notify();
    }

    /// Whether the Create action is running.
    pub(crate) fn is_creating(&self) -> bool {
        self.create_task.is_some()
    }

    /// The failure from the last Create action.
    pub(crate) fn create_error(&self) -> Option<&str> {
        self.create_error.as_deref()
    }

    /// Cancels an outstanding Create action and clears its error.
    pub(crate) fn cancel_create(&mut self, cx: &mut Context<Self>) {
        if self.create_task.take().is_some() || self.create_error.is_some() {
            self.create_error = None;
            cx.notify();
        }
    }

    /// Runs the Create action for the current text if the option is available.
    pub(crate) fn create(&mut self, cx: &mut Context<Self>) -> bool {
        self.start_create(cx)
    }

    /// Installs a guard for user selection changes.
    pub(crate) fn set_selection_guard(&mut self, guard: impl Fn(&[K]) -> bool + 'static) {
        self.selection_guard = Some(Box::new(guard));
    }

    /// Removes a selected value, as a chip's remove button would.
    pub(crate) fn remove(&mut self, key: &K, cx: &mut Context<Self>) {
        if self.selected() == std::slice::from_ref(key)
            && matches!(
                self.behavior,
                Behavior::Combobox {
                    multiple: false,
                    ..
                }
            )
        {
            self.clear(cx);
        } else {
            self.remove_selection(key, cx);
        }
    }
}

impl Autocomplete {
    /// Creates a text field with searchable suggestions.
    pub(crate) fn new(
        placeholder: impl Into<SharedString>,
        items: Vec<SearchItem<String>>,
        options: AutocompleteOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let behavior = Behavior::Autocomplete {
            open_on_focus: options.open_on_focus,
            inline_complete: options.inline_complete,
            submit_on_select: options.submit_on_select,
        };
        Self::build(
            placeholder,
            items,
            options.search,
            behavior,
            (options.value, options.open),
            window,
            cx,
        )
    }

    /// Sets the text displayed in the input.
    pub(crate) fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.set_query(value, cx);
    }

    /// Observes user value changes with the identity of the pressed suggestion, if any.
    pub(crate) fn on_value_change(
        &mut self,
        listener: impl Fn(&SearchValueChanged<String>) + 'static,
    ) {
        self.value_change_listener = Some(Box::new(listener));
    }

    /// Returns the text displayed in the input.
    #[must_use]
    pub(crate) fn value(&self) -> &str {
        self.query()
    }
}

fn child_page<'a, K: Eq>(items: &'a [SearchItem<K>], key: &K) -> Option<&'a [SearchItem<K>]> {
    items.iter().find(|item| &item.key == key)?.page.as_deref()
}

fn page_path<K: Eq + Clone>(items: &[SearchItem<K>], target: &K, path: &mut Vec<K>) -> bool {
    for item in items {
        let Some(children) = &item.page else { continue };
        if item.disabled {
            continue;
        }
        path.push(item.key.clone());
        if &item.key == target || page_path(children, target, path) {
            return true;
        }
        path.pop();
    }
    false
}

fn find_shortcut<K>(
    items: &[SearchItem<K>],
    matches: impl Fn(&SearchItem<K>) -> bool + Copy,
) -> Option<&SearchItem<K>> {
    for item in items {
        if matches(item) {
            return Some(item);
        }
        if let Some(found) = item
            .page
            .as_deref()
            .and_then(|page| find_shortcut(page, matches))
        {
            return Some(found);
        }
    }
    None
}

fn find_item<'a, K: Eq>(items: &'a [SearchItem<K>], key: &K) -> Option<&'a SearchItem<K>> {
    items.iter().find(|item| &item.key == key).or_else(|| {
        items
            .iter()
            .find_map(|item| find_item(item.page.as_deref()?, key))
    })
}

impl<K: 'static, O: 'static> EventEmitter<SearchEvent<K>> for Search<K, O> {}

impl<K: Clone + Eq + 'static, O: 'static> Search<K, O> {
    fn build(
        placeholder: impl Into<SharedString>,
        items: Vec<SearchItem<K>>,
        options: SearchOptions<K>,
        behavior: Behavior<K>,
        (query, open): (String, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let label = placeholder.into();
        let query = query.replace(['\r', '\n'], " ");
        let input = cx.new(|cx| {
            let mut field = TextInput::new(label.clone(), window, cx).bare();
            field.set_disabled(options.disabled, cx);
            field.set_read_only(options.read_only, cx);
            field
        });
        if !query.is_empty() {
            input.update(cx, |input, cx| input.set_value(query.clone(), cx));
        }
        let subscriptions = vec![
            cx.observe(&input, |this, input, cx| {
                let field = input.read(cx);
                if field.is_composing() || field.has_preview() {
                    return;
                }
                let value = field.value().to_owned();
                if let Some(query) = this.composing_query.take() {
                    this.committed_label = false;
                    this.inline_eligible = false;
                    this.change_query(query, true, cx);
                }
                if value != this.query {
                    this.typed(value, cx);
                }
            }),
            cx.on_focus_in(&focus, window, |this, _, cx| {
                if !this.popup_editor()
                    && matches!(
                        this.behavior,
                        Behavior::Autocomplete {
                            open_on_focus: true,
                            ..
                        }
                    )
                {
                    this.set_open(true, cx);
                }
            }),
            cx.on_focus_out(&focus, window, |this, _, _, cx| {
                if this.close_on_focus_out {
                    if this.open
                        && this.editable()
                        && !this.committed_label
                        && let Behavior::Combobox {
                            multiple: false,
                            custom_value: Some(create),
                            ..
                        } = &this.behavior
                        && !this.query.trim().is_empty()
                        && let Some(key) = create(this.query.trim())
                    {
                        this.select(key, this.query.trim().to_owned().into(), cx);
                    }
                    this.dismiss(cx);
                }
            }),
        ];
        let command = matches!(behavior, Behavior::Command { .. });
        let mode = options.filter.unwrap_or(if command {
            MatchMode::Fuzzy
        } else {
            MatchMode::Contains
        });
        let auto_highlight = options.auto_highlight.unwrap_or(if command {
            AutoHighlight::Always
        } else {
            AutoHighlight::None
        });
        let open = open && (command || (!options.disabled && !options.read_only));
        let initial_selection = match &behavior {
            Behavior::Combobox { selected, .. } => selected.clone(),
            _ => Vec::new(),
        };
        let mut this = Self {
            field_disabled: false,
            input,
            focus,
            label,
            scroll: ScrollHandle::new(),
            options,
            mode,
            filter: None,
            auto_highlight,
            items,
            behavior,
            initial_query: query.clone(),
            initial_selection,
            query,
            open,
            exit_duration: Duration::ZERO,
            exit: None,
            input_placement: SearchInputPlacement::Inline,
            adaptive_popup: None,
            trigger_focus: cx.focus_handle(),
            trigger_label: None,
            separators_before: Vec::new(),
            highlighted: None,
            highlight_moved: false,
            controlled_highlight: false,
            controlled_pages: false,
            controlled_query: false,
            composing_query: None,
            proposed_query: None,
            proposed_highlight: None,
            inline_eligible: false,
            query_edit: None,
            value_change_listener: None,
            selection_guard: None,
            close_on_focus_out: true,
            opening_guard: None,
            chips_label: None,
            deleted_selection: None,
            status: AsyncOptionsStatus::Idle,
            source: None,
            more: false,
            async_results_pending: false,
            action_guard: None,
            command_select_listener: None,
            action: None,
            pending: Vec::new(),
            action_error: None,
            create_action: None,
            create_task: None,
            create_highlighted: false,
            create_error: None,
            popup_session: 0,
            committed_label: false,
            _options: PhantomData,
            _subscriptions: subscriptions,
        };
        this.committed_label = matches!(&this.behavior, Behavior::Combobox {
            multiple: false, selected_labels, ..
        } if selected_labels.first().map_or(this.query.is_empty(), |(_, label)| label.as_ref() == this.query));
        this.highlighted = this.reconciled_highlight().map(|(_, key)| key);
        this
    }

    /// Returns the text currently used to filter the list.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Installs a filter and ranking function. Scores at or below zero exclude an option.
    pub(crate) fn set_filter(
        &mut self,
        filter: impl Fn(&SearchItem<K>, &str) -> f64 + 'static,
        cx: &mut Context<Self>,
    ) {
        self.filter = Some(Box::new(filter));
        self.reconcile(cx);
        cx.notify();
    }

    /// Sets how user edits are accepted. Return the accepted text, a replacement,
    /// or `None` to retain the current query. Programmatic setters bypass this hook.
    pub(crate) fn set_query_edit(&mut self, edit: impl Fn(&str) -> Option<String> + 'static) {
        self.query_edit = Some(Box::new(edit));
    }

    /// Sets whether moving focus outside the control dismisses the popup.
    pub(crate) fn set_close_on_focus_out(&mut self, close: bool) {
        self.close_on_focus_out = close;
    }

    /// Changes when results receive an automatic highlight.
    pub(crate) fn set_auto_highlight(&mut self, mode: AutoHighlight, cx: &mut Context<Self>) {
        self.auto_highlight = mode;
        self.reconcile(cx);
    }

    /// Returns the key currently highlighted for keyboard activation.
    pub(crate) fn highlighted(&self) -> Option<&K> {
        self.highlighted.as_ref()
    }

    /// Sets how long the popup fades after it closes.
    pub(crate) fn set_exit_duration(&mut self, duration: Duration) {
        self.exit_duration = duration;
    }

    /// Whether the popup is mounted, including during its exit.
    pub(crate) fn is_popup_mounted(&self) -> bool {
        self.open || self.exit.is_some()
    }

    /// Places the editor inline, inside the popup, or in its sheet header.
    pub(crate) fn set_input_placement(
        &mut self,
        placement: SearchInputPlacement,
        cx: &mut Context<Self>,
    ) {
        if !self.is_command() {
            self.adaptive_popup = None;
            self.input_placement = placement;
            cx.notify();
        }
    }

    /// Choose between a popup and a sheet at each trigger opening.
    /// Supply the host's coarse pointer preference. Direct touch also enables sheets.
    pub(crate) fn set_adaptive_popup(&mut self, coarse_pointer: bool, cx: &mut Context<Self>) {
        if !self.is_command() {
            self.adaptive_popup = Some(coarse_pointer);
            if !self.open {
                self.input_placement = SearchInputPlacement::Popup;
            }
            cx.notify();
        }
    }

    /// Sets the accessible trigger name independently of the search editor.
    pub(crate) fn set_trigger_label(
        &mut self,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.trigger_label = Some(label.into());
        cx.notify();
    }

    fn popup_editor(&self) -> bool {
        self.input_placement != SearchInputPlacement::Inline
    }

    /// Whether the results are visible.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Installs a guard for requests to open the suggestions.
    pub(crate) fn set_opening_guard(&mut self, guard: impl Fn() -> bool + 'static) {
        self.opening_guard = Some(Box::new(guard));
    }

    /// Changes popup visibility. A command list stays visible.
    pub(crate) fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.is_command()
            || self.open == open
            || (open
                && (!self.editable() || self.opening_guard.as_ref().is_some_and(|guard| !guard())))
        {
            return;
        }
        self.open = open;
        if open {
            self.exit = None;
        } else {
            if !self.exit_duration.is_zero() {
                let timer = cx.background_executor().timer(self.exit_duration);
                let task = cx.spawn(async move |this, cx| {
                    timer.await;
                    let _ = this.update(cx, |this, cx| {
                        this.exit = None;
                        cx.notify();
                    });
                });
                self.exit = Some(PopupExit {
                    rows: self.visible().into_iter().cloned().collect(),
                    duration: self.exit_duration,
                    query: self.query.clone(),
                    committed_label: self.committed_label,
                    _task: task,
                });
            }
            self.popup_session = self.popup_session.wrapping_add(1);
            self.create_highlighted = false;
            self.deleted_selection = None;
            self.highlight_moved = false;
            self.inline_eligible = false;
            self.clear_preview(cx);
        }
        self.reconcile(cx);
        if open
            && let Some(key) = &self.highlighted
            && let Some(row) = self.visible().into_iter().position(|item| &item.key == key)
        {
            self.scroll.scroll_to_item(row);
        }
        cx.emit(SearchEvent::OpenChanged(open));
        cx.notify();
    }

    /// Disables input and activation and closes suggestions.
    pub(crate) fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.options.disabled = disabled;
        self.refresh_disabled(cx);
    }

    fn refresh_disabled(&mut self, cx: &mut Context<Self>) {
        let disabled = self.options.disabled || self.field_disabled;
        self.input
            .update(cx, |input, cx| input.set_disabled(disabled, cx));
        if disabled {
            self.create_task = None;
            self.dismiss(cx);
        }
        self.reconcile(cx);
        cx.notify();
    }

    /// Prevents edits and activation while keeping the field available for reading.
    pub(crate) fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.options.read_only = read_only;
        self.input
            .update(cx, |input, cx| input.set_read_only(read_only, cx));
        if read_only {
            self.create_task = None;
            self.dismiss(cx);
        }
        self.reconcile(cx);
        cx.notify();
    }

    /// Uses the owner's query. Typing requests a query change without applying it.
    pub(crate) fn set_controlled_query(
        &mut self,
        query: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.controlled_query = true;
        let query = query.into();
        if self.input.read(cx).is_composing() {
            self.composing_query = Some(query.replace(['\r', '\n'], " "));
        } else {
            self.set_query(query, cx);
        }
    }

    /// Sets the query and updates the editor, list, and attached async source.
    pub(crate) fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into().replace(['\r', '\n'], " ");
        self.committed_label = false;
        self.inline_eligible = false;
        self.write_input(&query, cx);
        self.change_query(query, true, cx);
    }

    /// Replaces root options and preserves the highlight and page path if valid.
    pub(crate) fn set_items(&mut self, items: Vec<SearchItem<K>>, cx: &mut Context<Self>) {
        let had_preview = self.input.read(cx).has_preview();
        let refresh_preview = self.inline_eligible || had_preview;
        self.clear_preview(cx);
        self.items = items;
        if let Behavior::Combobox {
            selected_labels,
            selected,
            ..
        } = &mut self.behavior
        {
            for key in selected {
                let Some(item) = find_item(&self.items, key) else {
                    continue;
                };
                if let Some((_, label)) = selected_labels.iter_mut().find(|(k, _)| k == key) {
                    *label = item.label.clone();
                } else {
                    selected_labels.push((key.clone(), item.label.clone()));
                }
            }
        }
        if self.committed_label
            && let Behavior::Combobox {
                multiple: false,
                selected_labels,
                ..
            } = &self.behavior
            && let Some((_, label)) = selected_labels.first()
        {
            let label = label.to_string();
            self.write_input(&label, cx);
            self.change_query(label, false, cx);
        }
        let mut level = self.items.as_slice();
        let valid_depth = self
            .page_keys()
            .iter()
            .take_while(|key| {
                if let Some(page) = child_page(level, *key) {
                    level = page;
                    true
                } else {
                    false
                }
            })
            .count();
        while self.page_keys().len() > valid_depth {
            self.pop(cx);
        }
        if self.is_command() && !self.controlled_highlight && self.highlighted.is_some() {
            self.highlight_moved = true;
        }
        self.reconcile(cx);
        if refresh_preview {
            self.preview_inline(self.highlight_moved, cx);
        }
        cx.notify();
    }

    /// Sets status for manually supplied options.
    pub(crate) fn set_status(
        &mut self,
        status: AsyncOptionsStatus,
        has_more: bool,
        cx: &mut Context<Self>,
    ) {
        self.status = status;
        self.more = has_more;
        self.reconcile(cx);
        cx.notify();
    }

    /// Connects an async loader. Set the filter to [`MatchMode::Unfiltered`] for server-side filtering.
    pub(crate) fn connect_options(
        &mut self,
        source: Entity<AsyncOptions<SearchItem<K>>>,
        cx: &mut Context<Self>,
    ) {
        self.source = Some((
            source.clone(),
            cx.observe(&source, |this, source, cx| {
                this.sync_options(&source, cx);
            }),
        ));
        if source.read(cx).get_state().query != self.query {
            source.update(cx, |source, cx| {
                source.set_query(self.query.clone(), false, cx)
            });
        }
        self.sync_options(&source, cx);
    }

    /// Requests the next page from an attached loader and emits a load event.
    pub(crate) fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.status == AsyncOptionsStatus::Loading {
            return;
        }
        if let Some((source, _)) = &self.source {
            source.update(cx, |source, cx| source.load_more(cx));
        }
        cx.emit(SearchEvent::LoadMore);
    }

    fn sync_options(
        &mut self,
        source: &Entity<AsyncOptions<SearchItem<K>>>,
        cx: &mut Context<Self>,
    ) {
        let state = source.read(cx);
        if state.get_state().query != self.query && !self.committed_label {
            return;
        }
        self.status = state.get_state().status;
        self.more = state.get_state().has_more;
        if self.async_results_pending && self.status == AsyncOptionsStatus::Loading {
            self.reconcile(cx);
            cx.notify();
            return;
        }
        let items = state.current_items().to_vec();
        self.async_results_pending = false;
        self.set_items(items, cx);
    }

    fn write_input(&mut self, query: &str, cx: &mut Context<Self>) {
        self.clear_preview(cx);
        if self.input.read(cx).value() != query {
            self.input
                .update(cx, |input, cx| input.set_value(query, cx));
        }
    }

    fn typed(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query == query || self.input.read(cx).value() != query {
            return;
        }
        if !self.editable() {
            self.write_input(&self.query.clone(), cx);
            return;
        }
        let accepted = match &self.query_edit {
            Some(edit) => edit(&query).map(|query| query.replace(['\r', '\n'], " ")),
            None => Some(query.clone()),
        };
        let Some(accepted) = accepted else {
            self.inline_eligible = false;
            self.write_input(&self.query.clone(), cx);
            return;
        };
        self.inline_eligible = accepted == query
            && query.len() > self.query.len()
            && self.input.read(cx).caret_at_end();
        if accepted != query {
            self.write_input(&accepted, cx);
        }
        let query = accepted;
        if query.is_empty()
            && self.input_placement != SearchInputPlacement::Popup
            && self.selection_allowed(&[])
            && let Behavior::Combobox {
                multiple: false,
                selected,
                selected_labels,
                ..
            } = &mut self.behavior
            && let Some(key) = selected.pop()
        {
            self.deleted_selection = Some((key, selected_labels.pop().map(|(_, label)| label)));
            cx.emit(SearchEvent::SelectionChanged(Vec::new()));
        }
        if self.controlled_query {
            self.write_input(&self.query.clone(), cx);
            if query != self.query {
                self.proposed_query = Some(query.clone());
                cx.emit(SearchEvent::QueryChanged(query.clone()));
                if let Some(listener) = &self.value_change_listener {
                    listener(&SearchValueChanged {
                        reason: SearchValueReason::InputChange,
                        value: query.clone(),
                        item: None,
                    });
                }
                if !self.is_command() {
                    self.set_open(true, cx);
                }
                if self.controlled_highlight && self.filters_command() {
                    let highlight = (self.auto_highlight != AutoHighlight::None).then(|| {
                        self.visible_for(&query)
                            .into_iter()
                            .find(|item| self.can_highlight(item))
                            .map(|item| item.key.clone())
                    });
                    if let Some(highlight) = highlight {
                        self.highlight(highlight, cx);
                    }
                }
            }
            return;
        }
        self.exit = None;
        if let Some(listener) = &self.value_change_listener {
            listener(&SearchValueChanged {
                reason: SearchValueReason::InputChange,
                value: query.clone(),
                item: None,
            });
        }
        let opening_autocomplete = !self.open
            && !query.is_empty()
            && self.auto_highlight != AutoHighlight::None
            && matches!(self.behavior, Behavior::Autocomplete { .. });
        self.committed_label = false;
        self.change_query(query, true, cx);
        self.set_open(true, cx);
        if opening_autocomplete && self.open && self.highlighted.is_none() {
            self.navigate("down", cx);
        }
        if self.inline_eligible {
            self.preview_inline(false, cx);
        }
    }

    fn apply_user_query(&mut self, query: String, load: bool, cx: &mut Context<Self>) {
        if self.controlled_query {
            if self.query != query {
                cx.emit(SearchEvent::QueryChanged(query));
            }
        } else {
            self.write_input(&query, cx);
            self.change_query(query, load, cx);
        }
    }

    fn clear_preview(&self, cx: &mut Context<Self>) {
        if self.input.read(cx).has_preview() {
            self.input.update(cx, |field, cx| field.clear_preview(cx));
        }
    }

    fn preview_inline(&mut self, navigating: bool, cx: &mut Context<Self>) {
        if !matches!(
            self.behavior,
            Behavior::Autocomplete {
                inline_complete: true,
                ..
            }
        ) || !self.open
            || self.query.trim() != self.query
            || self.query.is_empty()
            || self.input.read(cx).is_composing()
        {
            return;
        }
        let candidate = self
            .visible()
            .into_iter()
            .filter(|item| {
                self.can_activate(item)
                    && (!navigating || Some(&item.key) == self.highlighted.as_ref())
            })
            .find_map(|item| {
                let prefix = match_ranges(&item.label, &self.query, MatchMode::StartsWith)
                    .into_iter()
                    .next()?;
                (prefix.start == 0).then(|| (item.key.clone(), item.label[prefix.end..].to_owned()))
            });
        if let Some((key, suffix)) = candidate {
            self.input
                .update(cx, |field, cx| field.preview_suffix(&suffix, cx));
            self.highlight(Some(key), cx);
        } else {
            self.clear_preview(cx);
        }
    }

    fn change_query(&mut self, query: String, load: bool, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.query = query;
        self.create_highlighted = false;
        if !(self.is_command() && self.mode == MatchMode::Unfiltered && self.filter.is_none()) {
            self.highlight_moved = false;
        }
        if load && let Some((source, _)) = &self.source {
            self.async_results_pending = true;
            source.update(cx, |source, cx| {
                source.set_query(self.query.clone(), false, cx)
            });
            let source = source.read(cx);
            self.status = source.get_state().status;
            self.more = source.get_state().has_more;
        }
        if !self.controlled_query {
            cx.emit(SearchEvent::QueryChanged(self.query.clone()));
        }
        if !(self.controlled_query && self.is_command() && !self.filters_command()) {
            self.reconcile(cx);
        }
        cx.notify();
    }

    fn editable(&self) -> bool {
        !self.options.disabled && !self.field_disabled && !self.options.read_only
    }

    fn is_command(&self) -> bool {
        matches!(self.behavior, Behavior::Command { .. })
    }

    fn page_keys(&self) -> &[K] {
        match &self.behavior {
            Behavior::Command { pages, .. } => pages,
            _ => &[],
        }
    }

    fn locate(&self, key: &K) -> Option<&SearchItem<K>> {
        if !self.committed_label && self.async_results_pending {
            return None;
        }
        find_item(&self.items, key).or_else(|| find_item(self.options.empty_items.as_deref()?, key))
    }

    fn current_items(&self) -> &[SearchItem<K>] {
        self.items_for(&self.query, self.committed_label)
    }

    fn items_for(&self, query: &str, committed_label: bool) -> &[SearchItem<K>] {
        if !committed_label && self.async_results_pending {
            return &[];
        }
        if query.trim().is_empty()
            && self.page_keys().is_empty()
            && let Some(items) = &self.options.empty_items
        {
            return items;
        }
        self.page_keys()
            .iter()
            .try_fold(self.items.as_slice(), child_page)
            .unwrap_or_default()
    }

    fn filters_command(&self) -> bool {
        self.mode != MatchMode::Unfiltered || self.filter.is_some()
    }

    pub(crate) fn visible(&self) -> Vec<&SearchItem<K>> {
        if let Some(exit) = &self.exit {
            exit.rows.iter().collect()
        } else {
            self.filter_rows(&self.query, self.committed_label)
        }
    }

    fn result_query(&self) -> (&str, bool) {
        self.exit
            .as_ref()
            .map_or((&self.query, self.committed_label), |exit| {
                (&exit.query, exit.committed_label)
            })
    }

    fn visible_for(&self, query: &str) -> Vec<&SearchItem<K>> {
        self.filter_rows(query, false)
    }

    fn filter_rows(&self, query: &str, committed_label: bool) -> Vec<&SearchItem<K>> {
        let items = self.items_for(query, committed_label);
        if query.trim().is_empty() || committed_label {
            return items.iter().collect();
        }
        if self.is_command()
            && self.filters_command()
            && items.iter().any(|item| item.group.is_some())
            && (self.filter.is_some() || self.mode == MatchMode::Fuzzy)
        {
            let mut groups: Vec<Vec<(&SearchItem<K>, f64)>> = Vec::new();
            for group in
                items.chunk_by(|left, right| left.group.is_some() && left.group == right.group)
            {
                let mut matches: Vec<_> = group
                    .iter()
                    .filter_map(|item| {
                        let score = self.filter.as_ref().map_or_else(
                            || {
                                item.keywords
                                    .iter()
                                    .fold(fuzzy_score(&item.label, query), |score, word| {
                                        score.max(fuzzy_score(word, query) * 0.95)
                                    })
                            },
                            |filter| filter(item, query),
                        );
                        (score > 0.0).then_some((item, score))
                    })
                    .collect();
                if !matches.is_empty() {
                    matches.sort_by(|left, right| right.1.total_cmp(&left.1));
                    groups.push(matches);
                }
            }
            groups.sort_by(|left, right| right[0].1.total_cmp(&left[0].1));
            return groups.into_iter().flatten().map(|(item, _)| item).collect();
        }
        if let Some(filter) = &self.filter {
            let mut ranked: Vec<_> = items
                .iter()
                .filter_map(|item| {
                    let score = filter(item, query);
                    (score > 0.0).then_some((item, score))
                })
                .collect();
            ranked.sort_by(|left, right| right.1.total_cmp(&left.1));
            return ranked.into_iter().map(|(item, _)| item).collect();
        }
        if self.mode == MatchMode::Unfiltered {
            return items.iter().collect();
        }
        if self.mode == MatchMode::Fuzzy {
            let data: Vec<_> = items
                .iter()
                .map(|item| RankedItem {
                    key: item,
                    label: item.label.to_string(),
                    keywords: item.keywords.clone(),
                })
                .collect();
            return rank_commands(&data, query)
                .into_iter()
                .map(|row| row.command.key)
                .collect();
        }
        items
            .iter()
            .filter(|item| {
                std::iter::once(item.label.as_ref())
                    .chain(item.keywords.iter().map(String::as_str))
                    .any(|label| !match_ranges(label, query, self.mode).is_empty())
            })
            .collect()
    }

    fn separator_rows(&self, rows: &[&SearchItem<K>]) -> Vec<usize> {
        if self.separators_before.is_empty() {
            return Vec::new();
        }
        let (query, committed_label) = self.result_query();
        let source = self.items_for(query, committed_label);
        let mut entry_positions = std::collections::HashMap::with_capacity(source.len());
        let mut entry_start = 0;
        for (index, item) in source.iter().enumerate() {
            if index == 0 || item.group.is_none() || source[index - 1].group != item.group {
                entry_start = index;
            }
            entry_positions.insert(std::ptr::from_ref(item), entry_start);
        }
        let mut previous = None;
        let mut separators = Vec::new();
        for (row, item) in rows.iter().enumerate() {
            let index = entry_positions[&std::ptr::from_ref(*item)];
            if previous.is_some_and(|previous| previous > index) {
                return Vec::new();
            }
            if previous == Some(index) {
                continue;
            }
            let start = previous.map_or(0, |previous| previous + 1);
            if (previous.is_some() || query.trim().is_empty())
                && source[start..=index]
                    .iter()
                    .any(|item| self.separators_before.contains(&item.key))
            {
                separators.push(row);
            }
            previous = Some(index);
        }
        separators
    }

    fn is_selected(&self, key: &K) -> bool {
        matches!(&self.behavior, Behavior::Combobox { selected, .. } if selected.contains(key))
    }

    pub(crate) fn is_pending(&self, key: &K) -> bool {
        self.pending.iter().any(|(current, _)| current == key)
    }

    fn can_highlight(&self, item: &SearchItem<K>) -> bool {
        self.editable() && !item.disabled && !self.is_pending(&item.key)
    }

    fn can_activate(&self, item: &SearchItem<K>) -> bool {
        self.can_highlight(item)
            && !matches!(&self.behavior, Behavior::Combobox {
                multiple: true, selected, max_selected: Some(max), ..
            } if selected.len() >= *max && !selected.contains(&item.key))
    }

    pub(crate) fn highlight(&mut self, key: Option<K>, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.create_highlighted) {
            cx.notify();
        }
        if self.highlighted != key {
            if self.controlled_highlight {
                if self.proposed_highlight.as_ref() != Some(&key) {
                    self.proposed_highlight = Some(key.clone());
                    cx.emit(SearchEvent::HighlightChanged(key));
                }
                return;
            }
            self.highlighted = key;
            cx.emit(SearchEvent::HighlightChanged(self.highlighted.clone()));
            cx.notify();
        }
    }

    fn reconcile(&mut self, cx: &mut Context<Self>) {
        if !self.create_highlighted || !self.create_available() {
            let next = self.reconciled_highlight();
            if self.is_command()
                && !self.controlled_highlight
                && let Some((row, _)) = &next
            {
                self.scroll.scroll_to_item(*row);
            }
            self.highlight(next.map(|(_, key)| key), cx);
        }
    }

    fn reconciled_highlight(&self) -> Option<(usize, K)> {
        if !self.open {
            return None;
        }
        let rows = self.visible();
        let mut enabled = rows
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, item)| self.can_highlight(item));
        let filtering = !self.committed_label && !self.query.trim().is_empty();
        let selected = enabled
            .clone()
            .find(|(_, item)| self.is_selected(&item.key));
        let keep = enabled
            .clone()
            .find(|(_, item)| self.highlighted.as_ref() == Some(&item.key))
            .filter(|_| self.highlight_moved || self.auto_highlight == AutoHighlight::None);
        let choose = match self.auto_highlight {
            AutoHighlight::Always if !filtering => selected.or_else(|| enabled.next()),
            AutoHighlight::Always => enabled.next(),
            AutoHighlight::OnQuery | AutoHighlight::Selected if filtering => enabled.next(),
            AutoHighlight::Selected => selected,
            _ => None,
        };
        keep.or(choose).map(|(row, item)| (row, item.key.clone()))
    }

    fn navigate(&mut self, key: &str, cx: &mut Context<Self>) {
        let rows = self.visible();
        let mut enabled: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, item)| self.can_highlight(item))
            .map(|(index, item)| (index, Some(&item.key)))
            .collect();
        if self.create_task.is_none() && self.create_available() {
            enabled.push((rows.len(), None));
        }
        let Some(last) = enabled.len().checked_sub(1) else {
            return;
        };
        let current = enabled.iter().position(|(_, key)| match key {
            Some(key) => self.highlighted.as_ref() == Some(key),
            None => self.create_highlighted,
        });
        let next = match (key, current) {
            ("home", _) | ("down" | "pagedown", None) => 0,
            ("end", _) | ("up" | "pageup", None) => last,
            ("down", Some(index)) if index == last && self.options.looping => 0,
            ("up", Some(0)) if self.options.looping => last,
            ("down", Some(index)) => (index + 1).min(last),
            ("pagedown", Some(index)) => (index + 10).min(last),
            ("pageup", Some(index)) => index.saturating_sub(10),
            (_, Some(index)) => index.saturating_sub(1),
            (_, None) => return,
        };
        let (row, item_key) = enabled[next];
        let item_key = item_key.cloned();
        if !self.controlled_highlight {
            self.scroll.scroll_to_item(row);
            self.highlight_moved = true;
        } else {
            self.proposed_highlight = None;
        }
        let create = item_key.is_none();
        self.highlight(item_key, cx);
        self.create_highlighted = create;
        if create {
            cx.notify();
        }
        self.preview_inline(true, cx);
        if next == last && matches!(key, "down" | "pagedown") && current == Some(last) && self.more
        {
            self.load_more(cx);
        }
    }

    fn create_available(&self) -> bool {
        let query = self.query.trim();
        self.create_action.is_some()
            && self.editable()
            && !query.is_empty()
            && !self.committed_label
            && !self
                .items
                .iter()
                .any(|item| crate::fold(&item.label) == crate::fold(query))
    }

    fn start_create(&mut self, cx: &mut Context<Self>) -> bool {
        if self.create_task.is_some() || !self.create_available() {
            return false;
        }
        let Some(action) = &self.create_action else {
            return false;
        };
        let query = self.query.clone();
        let request = action(query.trim().to_owned());
        let session = self.popup_session;
        self.create_error = None;
        self.create_highlighted = false;
        self.create_task = Some(cx.spawn(async move |entity, cx| {
            let result = request.await;
            let _ = entity.update(cx, |this, cx| {
                this.create_task = None;
                match result {
                    Err(error) => this.create_error = Some(error),
                    Ok(()) => match &this.behavior {
                        Behavior::Combobox {
                            multiple: false, ..
                        } if session == this.popup_session => {
                            this.dismiss(cx);
                        }
                        Behavior::Combobox {
                            multiple: true,
                            keep_query: false,
                            ..
                        } if this.query == query => {
                            this.set_query("", cx);
                        }
                        _ => {}
                    },
                }
                cx.notify();
            });
        }));
        cx.notify();
        true
    }

    fn toggle_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.dismiss(cx);
            if self.popup_editor() {
                self.trigger_focus.focus(window, cx);
            }
        } else {
            let touch = window.last_input_was_touch();
            if let Some(coarse) = self.adaptive_popup {
                self.input_placement = if crate::popups::matches_sheet(
                    window.viewport_size().width,
                    coarse || touch,
                ) {
                    SearchInputPlacement::SheetHeader
                } else {
                    SearchInputPlacement::Popup
                };
            }
            self.set_open(true, cx);
            if self.open {
                if touch && self.input_placement == SearchInputPlacement::SheetHeader {
                    self.focus.focus(window, cx);
                } else {
                    self.focus_handle(cx).focus(window, cx);
                }
            }
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !self.open || self.is_command() {
            return;
        }
        self.set_open(false, cx);
        if let Behavior::Combobox {
            multiple,
            selected_labels,
            keep_query,
            ..
        } = &self.behavior
            && !(*multiple && *keep_query)
        {
            let query = if *multiple {
                String::new()
            } else {
                selected_labels
                    .first()
                    .map_or_else(String::new, |(_, label)| label.to_string())
            };
            self.committed_label = !self.controlled_query && !*multiple && !query.is_empty();
            self.apply_user_query(query, true, cx);
        }
    }

    fn selection_allowed(&self, keys: &[K]) -> bool {
        self.selection_guard
            .as_ref()
            .is_none_or(|guard| guard(keys))
    }

    fn remove_selection(&mut self, key: &K, cx: &mut Context<Self>) -> bool {
        if !self.editable() {
            return false;
        }
        let Behavior::Combobox {
            selected,
            selected_labels,
            ..
        } = &mut self.behavior
        else {
            return false;
        };
        let Some(index) = selected.iter().position(|current| current == key) else {
            return false;
        };
        let mut next = selected.clone();
        next.remove(index);
        if self
            .selection_guard
            .as_ref()
            .is_some_and(|guard| !guard(&next))
        {
            return false;
        }
        *selected = next;
        selected_labels.retain(|(current, _)| current != key);
        cx.emit(SearchEvent::SelectionChanged(selected.clone()));
        self.reconcile(cx);
        cx.notify();
        true
    }

    pub(crate) fn press_command(&mut self, key: &K, window: &mut Window, cx: &mut Context<Self>) {
        if window.default_prevented() {
            return;
        }
        if !self.choose(key, cx) {
            window.prevent_default();
            return;
        }
        self.focus_handle(cx).focus(window, cx);
    }

    fn choose(&mut self, key: &K, cx: &mut Context<Self>) -> bool {
        let Some(item) = self
            .visible()
            .into_iter()
            .find(|item| &item.key == key && self.can_activate(item))
            .cloned()
        else {
            return false;
        };
        match &self.behavior {
            Behavior::Command { .. } => return self.run_item(item, cx),
            Behavior::Autocomplete {
                submit_on_select, ..
            } => {
                let submit = *submit_on_select;
                self.set_open(false, cx);
                if let Some(listener) = &self.value_change_listener {
                    listener(&SearchValueChanged {
                        reason: SearchValueReason::ItemPress,
                        value: item.label.to_string(),
                        item: Some(item.clone()),
                    });
                }
                self.apply_user_query(item.label.to_string(), false, cx);
                cx.emit(SearchEvent::SuggestionSelected(item.key));
                if submit {
                    cx.emit(SearchEvent::Submitted(item.label.to_string()));
                }
            }
            Behavior::Combobox { .. } => self.select(item.key, item.label, cx),
        }
        true
    }

    fn select(&mut self, key: K, label: SharedString, cx: &mut Context<Self>) {
        let Behavior::Combobox {
            selected,
            selected_labels,
            multiple,
            max_selected,
            keep_query,
            ..
        } = &mut self.behavior
        else {
            return;
        };
        self.deleted_selection = None;
        let multiple = *multiple;
        let keep_query = *keep_query;
        if multiple && selected.contains(&key) {
            if !self.remove_selection(&key, cx) {
                return;
            }
        } else if !multiple || max_selected.is_none_or(|max| selected.len() < max) {
            let mut next = if multiple {
                selected.clone()
            } else {
                Vec::new()
            };
            next.push(key.clone());
            if self
                .selection_guard
                .as_ref()
                .is_some_and(|guard| !guard(&next))
            {
                if !multiple {
                    self.dismiss(cx);
                }
                return;
            }
            if !multiple {
                selected_labels.clear();
            }
            *selected = next;
            selected_labels.push((key, label.clone()));
            cx.emit(SearchEvent::SelectionChanged(selected.clone()));
        } else {
            return;
        }
        if !multiple {
            self.set_open(false, cx);
        }
        if !multiple || !keep_query {
            let query = if multiple {
                String::new()
            } else {
                label.to_string()
            };
            self.committed_label = !self.controlled_query && !multiple;
            self.apply_user_query(query, multiple, cx);
        }
        self.reconcile(cx);
        cx.notify();
    }

    fn push(&mut self, key: K, cx: &mut Context<Self>) -> bool {
        let mut path = self.page_keys().to_vec();
        if child_page(self.current_items(), &key).is_some() {
            path.push(key);
        } else {
            path.clear();
            if !page_path(&self.items, &key, &mut path) {
                return false;
            }
        }
        let Behavior::Command {
            pages,
            previous_queries,
        } = &mut self.behavior
        else {
            return false;
        };
        let common = path
            .iter()
            .zip(pages.iter())
            .take_while(|(a, b)| a == b)
            .count();
        if common == pages.len() && path.len() == common + 1 {
            previous_queries.push(self.query.clone());
        } else {
            previous_queries.truncate(common + 1);
            previous_queries.resize(path.len(), String::new());
        }
        if self.controlled_pages {
            cx.emit(SearchEvent::PagesChanged(path));
        } else {
            *pages = path;
            cx.emit(SearchEvent::PagesChanged(pages.clone()));
        }
        self.apply_page_query(String::new(), cx);
        cx.notify();
        true
    }

    fn pop(&mut self, cx: &mut Context<Self>) -> bool {
        let Behavior::Command {
            pages,
            previous_queries,
        } = &mut self.behavior
        else {
            return false;
        };
        if pages.is_empty() {
            return false;
        }
        if self.controlled_pages {
            cx.emit(SearchEvent::PagesChanged(pages[..pages.len() - 1].to_vec()));
        } else {
            pages.pop();
            cx.emit(SearchEvent::PagesChanged(pages.clone()));
        }
        let query = previous_queries.pop().unwrap_or_default();
        self.apply_page_query(query, cx);
        cx.notify();
        true
    }

    fn apply_page_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.highlight_moved = false;
        if !self.controlled_highlight {
            self.highlight(None, cx);
        }
        if self.controlled_query {
            if self.query != query {
                cx.emit(SearchEvent::QueryChanged(query));
            }
        } else {
            self.set_query(query, cx);
        }
        self.reconcile(cx);
    }

    fn run_item(&mut self, item: SearchItem<K>, cx: &mut Context<Self>) -> bool {
        let key = item.key;
        if self.action_guard.as_ref().is_some_and(|guard| !guard(&key)) {
            return false;
        }
        if let Some(listener) = &self.command_select_listener {
            let mut event = CommandSelectEvent {
                key: &key,
                default_prevented: false,
            };
            listener(&mut event);
            if event.default_prevented() {
                return false;
            }
        }
        if item.page.is_some() {
            self.push(key, cx);
            return true;
        }
        if self
            .action_error
            .as_ref()
            .is_some_and(|(failed, _)| *failed == key)
        {
            self.action_error = None;
        }
        cx.emit(SearchEvent::Action(key.clone()));
        if let Some(action) = &self.action {
            let request = action(key.clone());
            let running = key.clone();
            let task = cx.spawn(async move |entity, cx| {
                let result = request.await;
                let _ = entity.update(cx, |state, cx| {
                    state.pending.retain(|(current, _)| *current != running);
                    if let Err(error) = result {
                        state.action_error = Some((running, error));
                    }
                    state.reconcile(cx);
                    cx.notify();
                });
            });
            self.pending.push((key, task));
        }
        self.reconcile(cx);
        cx.notify();
        true
    }

    fn matches_shortcut(&self, item: &SearchItem<K>, stroke: &Keystroke) -> bool {
        self.can_activate(item)
            && item.shortcut.as_ref().is_some_and(|shortcut| {
                shortcut.key == stroke.key && shortcut.modifiers == stroke.modifiers
            })
    }

    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.input.read(cx).is_composing() {
            return;
        }
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let modifiers = stroke.modifiers;
        let modified = modifiers.control || modifiers.platform || modifiers.alt;
        if self.trigger_focus.is_focused(window)
            && !modified
            && !event.is_held
            && matches!(key, "enter" | "space" | "down")
        {
            self.toggle_popup(window, cx);
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        if self.is_command()
            && !self.async_results_pending
            && !event.is_held
            && let Some(item) = self
                .current_items()
                .iter()
                .find(|item| self.matches_shortcut(item, stroke))
                .or_else(|| find_shortcut(&self.items, |item| self.matches_shortcut(item, stroke)))
                .cloned()
        {
            self.run_item(item, cx);
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        if self.input.read(cx).has_preview() && !modified && !modifiers.shift {
            match key {
                "right" | "end" => {
                    self.inline_eligible = false;
                    self.input.update(cx, |field, cx| field.accept_preview(cx));
                    let value = self.input.read(cx).value().to_owned();
                    if self.controlled_query {
                        self.typed(value, cx);
                    } else {
                        self.change_query(value, true, cx);
                    }
                }
                "escape" | "backspace" | "delete" => {
                    self.inline_eligible = false;
                    self.clear_preview(cx);
                }
                _ => return self.handle_key(event, window, cx),
            }
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        self.handle_key(event, window, cx);
    }

    fn handle_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let modifiers = stroke.modifiers;
        let modified = modifiers.control || modifiers.platform || modifiers.alt;
        match key {
            "down" if modifiers.alt && !self.open => self.set_open(true, cx),
            "up" if modifiers.alt && self.open => self.dismiss(cx),
            "down" | "up" if !modified => {
                let was_open = self.open;
                self.set_open(true, cx);
                if self.open && (was_open || self.highlighted.is_none()) {
                    self.navigate(key, cx);
                }
            }
            "home" | "end" | "pagedown" | "pageup"
                if self.open
                    && !modified
                    && !modifiers.shift
                    && (self.highlighted.is_some() || matches!(key, "pagedown" | "pageup")) =>
            {
                self.navigate(key, cx);
            }
            "enter" if !event.is_held => {
                let chosen = self.open
                    && if self.create_highlighted {
                        self.start_create(cx);
                        true
                    } else {
                        self.highlighted
                            .clone()
                            .is_some_and(|key| self.choose(&key, cx))
                    };
                let exact = !chosen
                    && self.open
                    && matches!(self.behavior, Behavior::Combobox { .. })
                    && self
                        .visible()
                        .into_iter()
                        .find(|item| {
                            self.can_activate(item)
                                && crate::fold(&item.label) == crate::fold(self.query.trim())
                        })
                        .map(|item| item.key.clone())
                        .is_some_and(|key| self.choose(&key, cx));
                if !chosen
                    && !exact
                    && !(self.open && (self.create_task.is_some() || self.start_create(cx)))
                {
                    if matches!(self.behavior, Behavior::Autocomplete { .. }) {
                        self.set_open(false, cx);
                        cx.emit(SearchEvent::Submitted(self.query.clone()));
                        return;
                    } else if let Behavior::Combobox {
                        multiple,
                        custom_value: Some(create),
                        ..
                    } = &self.behavior
                        && (self.open || *multiple)
                        && !self.query.trim().is_empty()
                        && let Some(key) = create(self.query.trim())
                    {
                        self.select(key, self.query.trim().to_owned().into(), cx);
                    } else if !self.is_command() && !self.open {
                        return;
                    }
                }
            }
            "escape" if self.is_command() && !self.query.is_empty() => {
                if self.controlled_query {
                    cx.emit(SearchEvent::QueryChanged(String::new()));
                } else {
                    self.set_query("", cx);
                }
            }
            "escape" | "backspace"
                if self.is_command() && self.query.is_empty() && !self.page_keys().is_empty() =>
            {
                self.pop(cx);
            }
            "escape" if self.open && !self.is_command() => {
                self.create_task = None;
                if let Some((key, label)) = self.deleted_selection.take()
                    && self.selection_allowed(std::slice::from_ref(&key))
                    && let Behavior::Combobox {
                        selected,
                        selected_labels,
                        ..
                    } = &mut self.behavior
                {
                    selected.push(key.clone());
                    if let Some(label) = label {
                        selected_labels.push((key, label));
                    }
                    cx.emit(SearchEvent::SelectionChanged(selected.clone()));
                }
                self.dismiss(cx);
            }
            "backspace" if self.query.is_empty() && !modified && !modifiers.shift => {
                let Behavior::Combobox {
                    multiple: true,
                    selected,
                    ..
                } = &self.behavior
                else {
                    return;
                };
                let Some(key) = selected.last().cloned() else {
                    return;
                };
                self.remove_selection(&key, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        if !self.open && self.popup_editor() {
            self.trigger_focus.focus(window, cx);
        }
        window.prevent_default();
    }
}

impl<K: Clone + Eq + Serialize + 'static> FormControl for Combobox<K> {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.field_disabled = disabled;
        self.refresh_disabled(cx);
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.options.disabled || self.field_disabled {
            return Vec::new();
        }
        self.selected()
            .iter()
            .filter(|key| !self.locate(key).is_some_and(|item| item.disabled))
            .filter_map(|key| serde_json::to_value(key).ok())
            .map(|value| {
                FormValue::Text(match value {
                    Value::String(text) => text.into(),
                    value => value.to_string().into(),
                })
            })
            .collect()
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.cancel_create(cx);
        self.set_open(false, cx);
        self.set_selected(self.initial_selection.clone(), cx);
        let committed = self.query == self.initial_query && self.committed_label;
        self.set_query(self.initial_query.clone(), cx);
        self.committed_label = committed;
        self.reconcile(cx);
    }
}

impl FormControl for Autocomplete {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.field_disabled = disabled;
        self.refresh_disabled(cx);
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.options.disabled || self.field_disabled {
            Vec::new()
        } else {
            vec![FormValue::Text(self.value().to_owned().into())]
        }
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.set_open(false, cx);
        self.set_value(self.initial_query.clone(), cx);
    }
}

impl<K: Clone + Eq + Serialize + 'static, O: 'static> Search<K, O> {
    fn agent_state(&self, value: Value, actions: &[&'static str]) -> State {
        let mut state = State::writable(value);
        state.actions = if self.editable() {
            actions.to_vec()
        } else {
            Vec::new()
        };
        let choices: Vec<_> = self
            .current_items()
            .iter()
            .filter_map(|item| {
                Some((
                    serde_json::to_value(&item.key).ok()?,
                    item.label.to_string(),
                ))
            })
            .collect();
        state.items = choices.iter().map(|(_, label)| label.clone()).collect();
        state.choice_labels = Some(choices);
        state.properties.insert(
            "disabled".into(),
            (self.options.disabled || self.field_disabled).into(),
        );
        state
            .properties
            .insert("readOnly".into(), self.options.read_only.into());
        state
            .properties
            .insert("query".into(), self.query.clone().into());
        state.properties.insert("open".into(), self.open.into());
        state
    }
}

fn agent_item<'a, K: Serialize>(
    items: impl IntoIterator<Item = &'a SearchItem<K>>,
    value: &Value,
) -> Result<Option<&'a SearchItem<K>>, String> {
    let label = value.as_str().map(crate::fold);
    let mut by_label = None;
    let mut ambiguous = false;
    for item in items {
        if serde_json::to_value(&item.key).is_ok_and(|key| &key == value) {
            return if item.disabled {
                Err("Search option is unavailable".into())
            } else {
                Ok(Some(item))
            };
        }
        if label
            .as_ref()
            .is_some_and(|label| *label == crate::fold(&item.label))
        {
            ambiguous |= by_label.replace(item).is_some();
        }
    }
    if ambiguous || by_label.is_some_and(|item| item.disabled) {
        return Err("Expected an enabled search option with a unique key or label".into());
    }
    Ok(by_label)
}

impl<K: Clone + Eq + Serialize + 'static> Control for Combobox<K> {
    fn name(&self) -> (&str, &str) {
        (
            "combobox",
            if self.popup_editor() {
                self.trigger_label.as_ref().unwrap_or(&self.label)
            } else {
                &self.label
            },
        )
    }

    fn inspect(&self) -> State {
        let Behavior::Combobox {
            multiple, selected, ..
        } = &self.behavior
        else {
            unreachable!()
        };
        let value = if *multiple {
            serde_json::to_value(selected)
        } else {
            serde_json::to_value(selected.first())
        };
        let mut state = self.agent_state(
            value.unwrap_or(Value::Null),
            &["setValue", "clear", "open", "close"],
        );
        let labels = state.choice_labels.get_or_insert_default();
        if let Behavior::Combobox {
            selected_labels, ..
        } = &self.behavior
        {
            for (key, label) in selected_labels {
                if let Ok(key) = serde_json::to_value(key)
                    && !labels.iter().any(|(k, _)| k == &key)
                {
                    labels.push((key, label.to_string()));
                }
            }
        }
        state
            .properties
            .insert("multiple".into(), (*multiple).into());
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.editable() || self.input.read(cx).is_composing() {
            return Err("Combobox is unavailable for this action".into());
        }
        let Behavior::Combobox {
            multiple,
            max_selected,
            selected,
            ..
        } = &self.behavior
        else {
            unreachable!()
        };
        match (action, args) {
            ("clear", []) => self.clear(cx),
            ("setValue", [Value::Null]) => self.set_selected([], cx),
            ("open", []) => self.set_open(true, cx),
            ("close", []) => self.dismiss(cx),
            ("setValue", [value]) => {
                let values = match value.as_array() {
                    Some(values) if *multiple => values.as_slice(),
                    Some(_) => return Err("Only one choice is allowed".into()),
                    None => std::slice::from_ref(value),
                };
                let mut keys = Vec::new();
                for value in values {
                    let items = self.items.iter().chain(
                        self.options
                            .empty_items
                            .iter()
                            .flatten()
                            .filter(|item| find_item(&self.items, &item.key).is_none()),
                    );
                    let key = match agent_item(items, value)? {
                        Some(item) => item.key.clone(),
                        None => selected
                            .iter()
                            .find(|key| serde_json::to_value(key).is_ok_and(|key| &key == value))
                            .cloned()
                            .ok_or("Unknown combobox option")?,
                    };
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
                if max_selected.is_some_and(|max| *multiple && keys.len() > max) {
                    return Err("Combobox selection limit exceeded".into());
                }
                self.set_selected(keys, cx);
            }
            _ => return Err("Invalid combobox action".into()),
        }
        Ok(())
    }
}

impl Control for Autocomplete {
    fn name(&self) -> (&str, &str) {
        ("autocomplete", &self.label)
    }

    fn inspect(&self) -> State {
        self.agent_state(self.value().into(), &["setValue", "open", "close"])
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.editable() || self.input.read(cx).is_composing() {
            return Err("Autocomplete is unavailable for this action".into());
        }
        match (action, args) {
            ("setValue", [Value::String(value)]) => self.set_value(value, cx),
            ("open", []) => self.set_open(true, cx),
            ("close", []) => self.dismiss(cx),
            _ => return Err("Invalid autocomplete action".into()),
        }
        Ok(())
    }
}

impl<K: 'static, O: 'static> Focusable for Search<K, O> {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.input_placement != SearchInputPlacement::Inline && !self.open {
            self.trigger_focus.clone()
        } else {
            self.input.read(cx).focus_handle(cx)
        }
    }
}

impl<K: Clone + Eq + 'static, O: 'static> Render for Search<K, O> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let viewport = window.viewport_size();
        let editable = self.editable();
        let popup_editor = self.popup_editor();
        let sheet = self.input_placement == SearchInputPlacement::SheetHeader;
        let command = self.is_command();
        let open = self.open;
        let chips = match &self.behavior {
            Behavior::Combobox {
                multiple: true,
                selected_labels,
                ..
            } => selected_labels.as_slice(),
            _ => &[],
        };
        let rows = self.visible();
        let (filter_query, committed_label) = self.result_query();
        let separators = self.separator_rows(&rows);
        let list =
            div()
                .id("results")
                .role(Role::ListBox)
                .w_full()
                .max_h(px(232.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .p_1()
                .border_1()
                .border_color(rgb(palette.border))
                .rounded_md()
                .children(rows.iter().enumerate().map(|(index, item)| {
                    let key = item.key.clone();
                    let hovered_key = key.clone();
                    let enabled = open && self.can_activate(item);
                    let navigable = open && self.can_highlight(item);
                    let selected = self.is_selected(&key);
                    let active = self.highlighted.as_ref() == Some(&key);
                    let pending = self.is_pending(&key);
                    let group = item.group.as_ref().filter(|group| {
                        index == 0 || rows[index - 1].group.as_ref() != Some(*group)
                    });
                    let ranges = if committed_label {
                        Vec::new()
                    } else {
                        match_ranges(&item.label, filter_query, self.mode)
                    };
                    div()
                        .when(separators.contains(&index), |row| {
                            row.child(
                                div()
                                    .id(("separator", index))
                                    .role(Role::Splitter)
                                    .my_1()
                                    .h(px(1.))
                                    .bg(rgb(palette.border)),
                            )
                        })
                        .when_some(group.cloned(), |row, name| {
                            row.child(
                                div()
                                    .id(("group", index))
                                    .role(Role::Heading)
                                    .px_2()
                                    .text_color(rgb(palette.muted))
                                    .child(name),
                            )
                        })
                        .child(
                            div()
                                .id(("option", index))
                                .debug_selector(move || format!("option-{index}"))
                                .role(Role::ListBoxOption)
                                .aria_label(item.label.clone())
                                .aria_selected(selected)
                                .min_h(px(32.))
                                .px_2()
                                .flex()
                                .items_center()
                                .gap_2()
                                .rounded_sm()
                                .when(active, |row| {
                                    row.bg(rgb(palette.highlight)).aria_active_descendant()
                                })
                                .when(!enabled, |row| {
                                    row.opacity(0.5).aria_description("Unavailable")
                                })
                                .when(navigable, |row| {
                                    let entity = cx.weak_entity();
                                    let a11y_key = key.clone();
                                    row.cursor_pointer()
                                        .on_a11y_action(
                                            AccessibleAction::Focus,
                                            move |_, window, cx| {
                                                let _ = entity.update(cx, |this, cx| {
                                                    this.focus_handle(cx).focus(window, cx);
                                                    this.highlight_moved =
                                                        !this.controlled_highlight;
                                                    this.highlight(Some(a11y_key.clone()), cx);
                                                });
                                            },
                                        )
                                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                                            if *hovered {
                                                this.highlight_moved = !this.controlled_highlight;
                                                this.highlight(Some(hovered_key.clone()), cx);
                                            }
                                        }))
                                })
                                .when(command && open, |row| {
                                    let key = key.clone();
                                    row.on_click(cx.listener(move |this, _, window, cx| {
                                        this.press_command(&key, window, cx);
                                    }))
                                })
                                .when(enabled && !command, |row| {
                                    row.on_click(cx.listener(move |this, _, window, cx| {
                                        this.focus_handle(cx).focus(window, cx);
                                        this.choose(&key, cx);
                                        if !this.open && this.popup_editor() {
                                            this.trigger_focus.focus(window, cx);
                                        }
                                    }))
                                })
                                .child(div().flex_1().flex().children(
                                    match_segments(&item.label, &ranges).into_iter().map(
                                        |segment| {
                                            div()
                                                .when(segment.r#match, |text| {
                                                    text.font_weight(FontWeight::BOLD)
                                                })
                                                .child(segment.text.to_owned())
                                        },
                                    ),
                                ))
                                .when(selected, |row| row.child("✓"))
                                .when(pending, |row| row.child("Running…"))
                                .when_some(item.shortcut.as_ref(), |row, shortcut| {
                                    row.child(shortcut.display(cx.platform_info().os).to_string())
                                }),
                        )
                }));
        let results = list
            .when(
                open && (self.create_available() || self.create_task.is_some()),
                |list| {
                    let pending = self.create_task.is_some();
                    list.child(
                        div()
                            .id("create-option")
                            .role(Role::ListBoxOption)
                            .aria_selected(false)
                            .aria_label(if pending {
                                "Creating…".to_string()
                            } else {
                                format!("Create {}", self.query.trim())
                            })
                            .when(self.create_highlighted || pending, |row| {
                                row.bg(rgb(palette.highlight)).aria_active_descendant()
                            })
                            .when(pending, |row| row.aria_description("Creation in progress"))
                            .px_2()
                            .when(!pending, |row| {
                                row.cursor_pointer()
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        if *hovered && !this.create_highlighted {
                                            this.highlight(None, cx);
                                            this.create_highlighted = true;
                                            cx.notify();
                                        }
                                    }))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.focus_handle(cx).focus(window, cx);
                                        this.start_create(cx);
                                    }))
                            })
                            .child(if pending {
                                "Creating…".to_owned()
                            } else {
                                format!("Create {}", self.query.trim())
                            }),
                    )
                },
            )
            .when_some(self.create_error.as_ref(), |list, error| {
                list.child(
                    div()
                        .id("create-error")
                        .role(Role::Alert)
                        .px_2()
                        .child(error.clone()),
                )
            })
            .when(self.status == AsyncOptionsStatus::Loading, |list| {
                list.child(
                    div()
                        .id("loading")
                        .role(Role::Status)
                        .px_2()
                        .child("Loading…"),
                )
            })
            .when_some(
                match &self.status {
                    AsyncOptionsStatus::Error => Some(
                        self.source
                            .as_ref()
                            .and_then(|(source, _)| source.read(cx).get_state().error.cloned())
                            .unwrap_or_else(|| "Could not load options".into()),
                    ),
                    _ => None,
                },
                |list, error| {
                    list.child(div().id("load-error").role(Role::Alert).px_2().child(error))
                },
            )
            .when(
                self.status == AsyncOptionsStatus::Idle && rows.is_empty(),
                |list| {
                    list.child(
                        div()
                            .id("empty")
                            .role(Role::Status)
                            .px_2()
                            .child(self.options.empty_message.clone()),
                    )
                },
            )
            .when(
                open && editable && self.more && self.status != AsyncOptionsStatus::Loading,
                |list| {
                    list.child(
                        div()
                            .id("load-more")
                            .role(Role::Button)
                            .px_2()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.load_more(cx)))
                            .child("Load more"),
                    )
                },
            );
        let editor = div()
            .flex_1()
            .min_w(px(96.))
            .id("field")
            .role(Role::ComboBox)
            .aria_label(self.label.clone())
            .aria_value(self.query.clone())
            .aria_expanded(open)
            .when(!editable, |field| {
                field.aria_description(if self.options.disabled || self.field_disabled {
                    "Disabled"
                } else {
                    "Read only"
                })
            })
            .when(!self.options.disabled && !self.field_disabled, |field| {
                field.child(self.input.clone())
            })
            .when(self.options.disabled || self.field_disabled, |field| {
                field.child(self.query.clone())
            });
        let (inline_editor, popup_input) = if popup_editor {
            (None, open.then_some(editor))
        } else {
            (Some(editor), None)
        };
        let popup = div()
            .id("search-popup")
            .when(sheet, |popup| {
                popup
                    .role(Role::Dialog)
                    .aria_label(self.trigger_label.as_ref().unwrap_or(&self.label).clone())
                    .w(viewport.width)
                    .p_2()
                    .bg(rgb(palette.surface))
            })
            .when_some(popup_input, |popup, editor| {
                if sheet {
                    popup.child(
                        div()
                            .id("sheet-header")
                            .debug_selector(|| "sheet-header".into())
                            .child(editor),
                    )
                } else {
                    popup.child(editor)
                }
            })
            .child(results);
        let popup = if let Some(exit) = &self.exit {
            popup
                .with_animation(
                    ("search-exit", self.popup_session as usize),
                    Animation::new(exit.duration),
                    |popup, progress| popup.opacity(1. - progress),
                )
                .into_any_element()
        } else {
            popup.into_any_element()
        };
        let popup = if sheet {
            deferred(
                anchored()
                    .position(point(px(0.), viewport.height))
                    .anchor(Anchor::BottomLeft)
                    .child(
                        div()
                            .relative()
                            .w(viewport.width)
                            .h(viewport.height)
                            .flex()
                            .flex_col()
                            .justify_end()
                            .when(open, |sheet| {
                                sheet.child(
                                    div()
                                        .id("sheet-backdrop")
                                        .absolute()
                                        .inset_0()
                                        .bg(rgba(crate::theme::SCRIM))
                                        .occlude()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _: &MouseDownEvent, window, cx| {
                                                this.dismiss(cx);
                                                this.trigger_focus.focus(window, cx);
                                            }),
                                        ),
                                )
                            })
                            .child(div().relative().occlude().child(popup)),
                    ),
            )
            .into_any_element()
        } else {
            popup
        };
        div()
            .id("search")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .gap_1()
            .text_sm()
            .text_color(rgb(palette.text))
            .capture_key_down(cx.listener(Self::key_down))
            .when(!sheet, |view| {
                view.on_mouse_down_out(
                    cx.listener(|this, _: &MouseDownEvent, _, cx| this.dismiss(cx)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .when(
                        matches!(self.behavior, Behavior::Combobox { multiple: true, .. }),
                        |row| {
                            row.child(
                                div()
                                    .id("chips")
                                    .role(Role::Toolbar)
                                    .aria_label(
                                        self.chips_label.as_ref().unwrap_or(&self.label).clone(),
                                    )
                                    .flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .children(chips.iter().enumerate().map(
                                        |(index, (key, label))| {
                                            let key = key.clone();
                                            div()
                                                .id(("chip", index))
                                                .role(Role::Group)
                                                .aria_label(label.clone())
                                                .child(
                                                    div()
                                                        .id(("remove-chip", index))
                                                        .role(Role::Button)
                                                        .rounded_md()
                                                        .px_1()
                                                        .bg(rgb(palette.highlight))
                                                        .aria_label(format!("Remove {label}"))
                                                        .when(editable, |chip| {
                                                            chip.cursor_pointer().on_click(
                                                                cx.listener(
                                                                    move |this, _, window, cx| {
                                                                        this.focus_handle(cx)
                                                                            .focus(window, cx);
                                                                        this.remove_selection(
                                                                            &key, cx,
                                                                        );
                                                                    },
                                                                ),
                                                            )
                                                        })
                                                        .child(format!("{label} ×")),
                                                )
                                        },
                                    )),
                            )
                        },
                    )
                    .children(inline_editor)
                    .when(!command && (editable || popup_editor), |field| {
                        field.child(
                            div()
                                .id("toggle")
                                .debug_selector(|| "search-trigger".into())
                                .track_focus(
                                    &self
                                        .trigger_focus
                                        .clone()
                                        .tab_stop(editable && popup_editor && !open),
                                )
                                .role(Role::Button)
                                .aria_label(self.trigger_label.clone().unwrap_or_else(|| {
                                    if popup_editor {
                                        self.label.clone()
                                    } else {
                                        "Toggle suggestions".into()
                                    }
                                }))
                                .aria_expanded(open)
                                .px_2()
                                .child(if popup_editor {
                                    self.label.clone()
                                } else {
                                    "▾".into()
                                })
                                .when(editable, |trigger| {
                                    let entity = cx.weak_entity();
                                    trigger
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, event, window, cx| {
                                            if !matches!(event, gpui::ClickEvent::Keyboard(_)) {
                                                this.toggle_popup(window, cx);
                                            }
                                        }))
                                        .on_a11y_action(
                                            AccessibleAction::Click,
                                            move |_, window, cx| {
                                                let _ = entity.update(cx, |this, cx| {
                                                    this.toggle_popup(window, cx)
                                                });
                                            },
                                        )
                                }),
                        )
                    }),
            )
            .when(self.is_popup_mounted(), |view| view.child(popup))
            .when_some(self.action_error.as_ref(), |view, (_, error)| {
                view.child(
                    div()
                        .id("action-error")
                        .role(Role::Alert)
                        .child(error.clone()),
                )
            })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "search")))]
mod tests {
    use super::{AsyncOptions, Autocomplete, Combobox, ComboboxOptions, SearchEvent, SearchItem};
    use crate::lists::{AsyncOptionsOptions, OptionsPage};
    use gpui::{AppContext, Context, SharedString, TestAppContext, VisualContext};

    fn async_options<T: 'static, F>(
        mut options: AsyncOptionsOptions<T>,
        load: impl Fn(String, usize) -> F + 'static,
        cx: &mut Context<AsyncOptions<T>>,
    ) -> AsyncOptions<T>
    where
        F: Future<Output = Result<OptionsPage<T>, SharedString>> + 'static,
    {
        options.load = Box::new(move |query, context| Box::pin(load(query, context.page)));
        AsyncOptions::new(options, cx)
    }

    use std::{cell::RefCell, rc::Rc, time::Duration};

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn adaptive_popup_avoids_the_keyboard_on_touch(cx: &mut TestAppContext) {
        use gpui::{Focusable, TouchEvent, TouchId, TouchPhase, px, size};
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut combo = Combobox::new(
                "Choose",
                vec![SearchItem::new(1, "One")],
                Default::default(),
                window,
                cx,
            );
            combo.set_adaptive_popup(false, cx);
            combo
        });
        cx.simulate_resize(size(px(480.), px(540.)));
        let position = cx.debug_bounds("search-trigger").unwrap().center();
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            cx.simulate_event(TouchEvent {
                id: TouchId(1),
                phase,
                position,
                ..Default::default()
            });
        }
        assert!(cx.debug_bounds("sheet-header").is_some());
        cx.update(|window, app| {
            assert!(
                !view
                    .read(app)
                    .input
                    .read(app)
                    .focus_handle(app)
                    .is_focused(window)
            )
        });
        cx.simulate_resize(size(px(800.), px(540.)));
        assert!(cx.debug_bounds("sheet-header").is_some());
        cx.simulate_keystrokes("escape enter");
        assert!(cx.debug_bounds("sheet-header").is_none());
        view.read_with(cx, |view, _| assert!(view.is_open()));
    }

    #[gpui::test]
    fn combobox_exit_keeps_filter_until_unmount_and_reopens_with_new_text(cx: &mut TestAppContext) {
        for (multiple, choose, empty_items) in [
            (false, false, None),
            (true, false, None),
            (false, true, None),
            (
                false,
                false,
                Some(vec![SearchItem::new("Recent", "Recent")]),
            ),
        ] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                let mut combo = Combobox::new(
                    "Framework",
                    ["Angular", "Astro", "Next.js", "Nuxt"]
                        .map(|label| SearchItem::new(label, label))
                        .into(),
                    ComboboxOptions {
                        multiple,
                        search: super::SearchOptions {
                            empty_items: empty_items.clone(),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    window,
                    cx,
                );
                combo.set_exit_duration(Duration::from_millis(100));
                combo
            });
            let labels = |combo: &Combobox<&'static str>| {
                combo
                    .visible()
                    .into_iter()
                    .map(|item| item.key)
                    .collect::<Vec<_>>()
            };
            cx.focus(&view);
            cx.simulate_keystrokes("n");
            view.read_with(cx, |combo, _| {
                assert_eq!(labels(combo), ["Angular", "Next.js", "Nuxt"])
            });
            if choose {
                view.update(cx, |combo, cx| assert!(combo.choose(&"Nuxt", cx)));
            } else {
                cx.simulate_keystrokes("escape");
            }
            view.read_with(cx, |combo, _| {
                assert!(!combo.is_open());
                assert!(combo.is_popup_mounted());
                assert_eq!(combo.query(), if choose { "Nuxt" } else { "" });
                assert_eq!(labels(combo), ["Angular", "Next.js", "Nuxt"]);
            });
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            view.read_with(cx, |combo, _| {
                assert!(!combo.is_popup_mounted());
                if empty_items.is_some() {
                    assert_eq!(labels(combo), ["Recent"]);
                } else {
                    assert_eq!(labels(combo), ["Angular", "Astro", "Next.js", "Nuxt"]);
                }
            });

            if choose {
                continue;
            }
            view.update(cx, |combo, cx| combo.set_query("", cx));
            cx.simulate_keystrokes("n escape a s");
            view.read_with(cx, |combo, _| {
                assert!(combo.is_open());
                assert_eq!(labels(combo), ["Astro"]);
            });
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            view.read_with(cx, |combo, _| assert!(combo.is_popup_mounted()));
        }
    }

    #[gpui::test]
    fn combobox_popup_editor_keeps_selection_but_sheet_editor_clears_it(cx: &mut TestAppContext) {
        for placement in [
            super::SearchInputPlacement::Popup,
            super::SearchInputPlacement::SheetHeader,
        ] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                let mut combo = Combobox::new(
                    "Search countries",
                    vec![
                        SearchItem::new("jp", "Japan"),
                        SearchItem::new("de", "Germany"),
                    ],
                    ComboboxOptions {
                        selected: vec!["jp"],
                        ..Default::default()
                    },
                    window,
                    cx,
                );
                combo.set_input_placement(placement, cx);
                combo.set_trigger_label("Country", cx);
                combo
            });
            cx.update(|window, _| window.activate_window());
            cx.simulate_accessibility_activation();
            cx.run_until_parked();
            cx.focus(&view);
            let tree = |json: String, role: &str, name: &str| {
                let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
                tree["nodes"]
                    .as_object()
                    .unwrap()
                    .values()
                    .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == name)
            };
            let closed = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            assert!(tree(closed.clone(), "Button", "Country"));
            assert!(!tree(closed, "ComboBox", "Search countries"));
            assert!(cx.debug_bounds("sheet-header").is_none());
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
            assert_eq!(
                cx.debug_bounds("sheet-header").is_some(),
                placement == super::SearchInputPlacement::SheetHeader,
            );
            view.read_with(cx, |combo, _| {
                assert!(combo.is_open());
                assert_eq!(crate::agent::Control::name(combo), ("combobox", "Country"));
            });
            let open = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            assert!(tree(open.clone(), "ComboBox", "Search countries"));
            assert_eq!(
                tree(open, "Dialog", "Country"),
                placement == super::SearchInputPlacement::SheetHeader
            );
            view.update(cx, |combo, cx| {
                combo
                    .input
                    .update(cx, |input, cx| input.set_value("ger", cx));
            });
            view.update(cx, |combo, cx| {
                combo.input.update(cx, |input, cx| input.set_value("", cx));
            });
            cx.update(|window, cx| {
                window.draw(cx).clear(cx);
                window.blur(cx);
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
            view.read_with(cx, |combo, _| {
                assert!(!combo.is_open());
                assert_eq!(
                    combo.selected(),
                    if placement == super::SearchInputPlacement::Popup {
                        &["jp"][..]
                    } else {
                        &[]
                    }
                );
            });
        }
    }

    #[gpui::test]
    fn combobox_chips_expose_native_group_and_toolbar_names(cx: &mut TestAppContext) {
        for custom in [None, Some("Chosen frameworks")] {
            let (_, cx) = cx.add_window_view(|window, cx| {
                let combo = cx.new(|cx| {
                    let mut combo = Combobox::new(
                        "Frameworks",
                        vec![SearchItem::new("astro", "Astro")],
                        ComboboxOptions {
                            multiple: true,
                            selected: vec!["astro"],
                            ..Default::default()
                        },
                        window,
                        cx,
                    );
                    if let Some(label) = custom {
                        combo.set_chips_label(label, cx);
                    }
                    combo
                });
                crate::forms::Field::new("frameworks", "Frameworks", combo, cx)
            });
            cx.simulate_accessibility_activation();
            cx.run_until_parked();
            let json = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            let named = |role, label| {
                nodes
                    .values()
                    .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == label)
            };
            assert!(named("Group", "Astro"), "{json}");
            assert!(named("Toolbar", custom.unwrap_or("Frameworks")), "{json}");
        }
    }

    #[gpui::test]
    fn combobox_async_creation_rejects_retries_and_cancels(cx: &mut TestAppContext) {
        let executor = cx.executor();
        let attempts = Rc::new(std::cell::Cell::new(0));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut combo = Combobox::new(
                "Framework",
                vec![SearchItem::new("astro", "Astro")],
                Default::default(),
                window,
                cx,
            );
            combo.set_create_action(
                move |_| {
                    let attempt = attempts.get();
                    attempts.set(attempt + 1);
                    let timer = executor.timer(Duration::from_millis(20));
                    async move {
                        timer.await;
                        if attempt == 0 {
                            Err("offline".into())
                        } else {
                            Ok(())
                        }
                    }
                },
                cx,
            );
            combo
        });
        view.update(cx, |combo, cx| {
            combo.set_open(true, cx);
            combo.set_query("Astro", cx);
            assert!(!combo.create(cx));
            combo.set_query("Kiwi", cx);
            assert!(combo.create(cx));
        });
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        view.update(cx, |combo, cx| {
            assert_eq!(combo.create_error(), Some("offline"));
            assert!(!combo.is_creating());
            assert!(combo.is_open());
            assert_eq!(combo.query(), "Kiwi");
            assert!(combo.create(cx));
            assert_eq!(combo.create_error(), None);
            combo.cancel_create(cx);
        });
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        view.update(cx, |combo, cx| {
            assert!(!combo.is_creating());
            assert_eq!(combo.create_error(), None);
            assert!(combo.is_open());
            assert!(combo.create(cx));
        });
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        view.read_with(cx, |combo, _| {
            assert!(!combo.is_open());
            assert!(!combo.is_creating());
        });
    }

    #[gpui::test]
    fn inline_completion_selects_a_suffix_and_keeps_the_typed_query(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Autocomplete::new(
                "Fruit",
                vec![
                    SearchItem::new("black".into(), "blackberry"),
                    SearchItem::new("blue".into(), "blueberry"),
                ],
                super::AutocompleteOptions {
                    inline_complete: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.focus(&view);
        cx.simulate_keystrokes("b l");
        view.read_with(cx, |v, cx| {
            assert_eq!(v.value(), "bl");
            assert_eq!(v.input.read(cx).value(), "blackberry");
        });
        cx.simulate_keystrokes("backspace");
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).value(), "bl"));
        cx.simulate_keystrokes("down");
        view.read_with(cx, |v, cx| {
            assert_eq!(v.input.read(cx).value(), "blueberry")
        });
        cx.simulate_keystrokes("end");
        view.read_with(cx, |v, _| assert_eq!(v.value(), "blueberry"));
        view.update(cx, |v, cx| v.set_value("", cx));
        cx.simulate_keystrokes("b escape");
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).value(), "b"));
    }

    #[gpui::test]
    fn autocomplete_applies_controlled_replacements_and_rejects_edits(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut search = Autocomplete::new(
                "Fruit",
                vec![
                    SearchItem::new("apple".into(), "Apple"),
                    SearchItem::new("banana".into(), "Banana"),
                ],
                Default::default(),
                window,
                cx,
            );
            search.set_query_edit(|text| match text {
                "a" => Some("ban".into()),
                _ => None,
            });
            search
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let changes = changes.clone();
            app.subscribe(&view, move |_, event, _| {
                if let SearchEvent::QueryChanged(query) = event {
                    changes.borrow_mut().push(query.clone());
                }
            })
            .detach();
        });
        cx.focus(&view);
        cx.simulate_keystrokes("a x");
        view.read_with(cx, |v, cx| {
            assert_eq!(v.value(), "ban");
            assert_eq!(v.input.read(cx).value(), "ban");
            assert_eq!(
                v.visible()
                    .iter()
                    .map(|row| row.key.as_str())
                    .collect::<Vec<_>>(),
                ["banana"]
            );
        });
        assert_eq!(*changes.borrow(), ["ban"]);
    }

    #[gpui::test]
    fn combobox_retries_automatic_highlight_but_retains_keyboard_highlight(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            Combobox::new(
                "People",
                vec![SearchItem::new(1, "Ada")],
                ComboboxOptions {
                    search: super::SearchOptions {
                        auto_highlight: Some(super::AutoHighlight::Always),
                        ..Default::default()
                    },
                    open: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.focus(&view);
        cx.simulate_keystrokes("a");
        view.update(cx, |v, cx| {
            v.set_items(
                vec![SearchItem::new(2, "Ava"), SearchItem::new(1, "Ada")],
                cx,
            );
            assert_eq!(v.highlighted(), Some(&2));
        });
        cx.simulate_keystrokes("down up");
        view.update(cx, |v, cx| {
            v.set_items(
                vec![SearchItem::new(3, "Grace"), SearchItem::new(2, "Ava")],
                cx,
            );
            assert_eq!(v.highlighted(), Some(&2));
        });
    }

    #[gpui::test]
    fn search_forms_reset_and_agent_actions_follow_current_policy(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use crate::forms::{FormControl, FormValue};
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut blocked = SearchItem::new(3, "Blocked");
            blocked.disabled = true;
            Combobox::new(
                "Choice",
                vec![
                    SearchItem::new(1, "One"),
                    SearchItem::new(2, "Two"),
                    blocked,
                ],
                ComboboxOptions {
                    selected: vec![1],
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            view.apply("setValue", &["Two".into()], cx).unwrap();
            assert!(view.apply("setValue", &[3.into()], cx).is_err());
            view.set_read_only(true, cx);
            assert_eq!(view.form_values(), [FormValue::Text("2".into())]);
            assert!(view.apply("clear", &[], cx).is_err());
            view.set_disabled(true, cx);
            assert!(view.form_values().is_empty());
            view.reset(cx);
            view.set_disabled(false, cx);
            view.set_read_only(false, cx);
            assert_eq!(view.form_values(), [FormValue::Text("1".into())]);
            assert_eq!(view.query(), "One");
            view.apply("setValue", &[2.into()], cx).unwrap();
        });
        let (text, cx) = cx.add_window_view(|window, cx| {
            Autocomplete::new(
                "City",
                vec![],
                super::AutocompleteOptions {
                    value: "Initial".into(),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        text.update(cx, |view, cx| {
            view.apply("setValue", &["Replacement".into()], cx).unwrap();
            view.set_disabled(true, cx);
            assert!(view.inspect().actions.is_empty());
            assert!(view.form_values().is_empty());
            view.reset(cx);
            view.set_disabled(false, cx);
            assert_eq!(view.form_values(), [FormValue::Text("Initial".into())]);
        });
    }
}
