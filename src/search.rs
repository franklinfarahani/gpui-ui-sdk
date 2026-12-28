//! Shared data, navigation and execution for the native Command palette.

use crate::{
    collections::{Command as RankedItem, rank_commands},
    lists::AsyncOptionsStatus,
    platform::ShortcutPlatform,
    text::{MatchMode, TextInput, fuzzy_score, match_ranges},
};
use gpui::{prelude::*, *};
use std::{future::Future, pin::Pin, rc::Rc};

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
mod command_tests;

/// Option or command shown in a search list.
#[derive(Clone, Debug)]
pub(crate) struct SearchItem<K> {
    /// Stable identity, unique within the field.
    pub key: K,
    /// Displayed and searched text.
    pub label: SharedString,
    /// Additional searchable terms.
    pub keywords: Vec<String>,
    /// Optional heading shared by adjacent rows.
    pub group: Option<SharedString>,
    /// Location in this page's data. Distinct groups can share a heading.
    pub entry: usize,
    pub child: usize,
    /// Whether the item is unavailable.
    pub disabled: bool,
    /// Optional command shortcut.
    pub shortcut: Option<String>,
    /// Child page, if selecting this command opens a page.
    pub page: Option<Vec<Self>>,
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
impl<K> SearchItem<K> {
    /// Creates an enabled item with no additional search terms or child page.
    pub(crate) fn new(key: K, label: impl Into<SharedString>) -> Self {
        Self {
            key,
            label: label.into(),
            keywords: Vec::new(),
            group: None,
            entry: 0,
            child: 0,
            disabled: false,
            shortcut: None,
            page: None,
        }
    }
}

/// How typed queries choose a highlight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AutoHighlight {
    /// Keep a surviving highlight without choosing a replacement.
    #[default]
    None,
    /// Highlight the first enabled result.
    Always,
}

/// Initial options shared by the native search controls.
#[derive(Clone)]
pub(crate) struct SearchOptions<K> {
    /// Search mode, or the control's default when omitted.
    pub filter: Option<MatchMode>,
    pub score: Option<Rc<Filter<K>>>,
    /// Highlight policy, or the control's default when omitted.
    pub auto_highlight: Option<AutoHighlight>,
    /// Show these items in place of the regular list for an empty query.
    pub empty_items: Option<Vec<SearchItem<K>>>,
    /// Wrap keyboard navigation at the ends.
    pub looping: bool,
    /// Disable all input and activation.
    pub disabled: bool,
    /// Display the field value without accepting edits.
    pub read_only: bool,
}

impl<K> Default for SearchOptions<K> {
    fn default() -> Self {
        Self {
            filter: None,
            score: None,
            auto_highlight: None,
            empty_items: None,
            looping: false,
            disabled: false,
            read_only: false,
        }
    }
}

/// Construction options for the command engine.
pub(crate) struct CommandOptions<K> {
    /// Shared list and field behavior.
    pub search: SearchOptions<K>,
    /// Initial query.
    pub query: String,
    /// Initial stack of page keys.
    pub pages: Vec<K>,
}

impl<K> Default for CommandOptions<K> {
    fn default() -> Self {
        Self {
            search: SearchOptions {
                looping: true,
                ..Default::default()
            },
            query: String::new(),
            pages: Vec::new(),
        }
    }
}

/// Changes the command adapter observes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchEvent<K> {
    /// Text used to filter the current page.
    QueryChanged(String),
    /// Current highlighted command.
    HighlightChanged(Option<K>),
    /// A command action was invoked.
    Action(K),
    /// A new page stack was requested or applied.
    PagesChanged(Vec<K>),
    /// More results are needed.
    LoadMore,
}
#[derive(Debug)]
/// A command selection request.
pub(crate) struct CommandSelectEvent<'a, K> {
    key: &'a K,
    pub(crate) in_page: Option<&'a K>,
    pub(crate) target: Option<K>,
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
    fn default_prevented(&self) -> bool {
        self.default_prevented
    }
}

type CommandSelectListener<K> = Box<dyn Fn(&mut CommandSelectEvent<'_, K>) -> Option<ActionFuture>>;

pub(crate) type Filter<K> = dyn Fn(&SearchItem<K>, &str) -> f64;

type ActionFuture = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;

type QueryProposal = Box<dyn Fn(&str, bool, bool) -> bool>;
type PagesProposal<K> = Box<dyn Fn(&[K]) -> bool>;
type HighlightProposal<K> = Box<dyn Fn(Option<&K>, Option<usize>) -> bool>;

pub(crate) struct CommandProposals<K> {
    pub(crate) shortcut: Box<dyn Fn()>,
    pub(crate) query: QueryProposal,
    pub(crate) pages: PagesProposal<K>,
    pub(crate) highlight: HighlightProposal<K>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultsChange {
    Unchanged,
    Refreshed,
    HighlightRemoved,
}

/// Unstyled command list and editor behavior.
pub(crate) struct Command<K = String> {
    pub(crate) input: Entity<TextInput>,
    pub(crate) focus: FocusHandle,
    pub(crate) scroll: ScrollHandle,
    // The renderer resolves a filtered row to its bounds after group layout.
    pub(crate) reveal: std::cell::Cell<bool>,
    options: SearchOptions<K>,
    mode: MatchMode,
    auto_highlight: AutoHighlight,
    items: Vec<SearchItem<K>>,
    pages: Vec<K>,
    composed: Vec<(Option<K>, Vec<SearchItem<K>>)>,
    proposals: Option<CommandProposals<K>>,
    previous_queries: Vec<String>,
    query: String,
    pub(crate) highlighted: Option<K>,
    highlight_moved: bool,
    controlled_highlight: bool,
    pub(crate) controlled_pages: bool,
    controlled_query: bool,
    composing_query: Option<String>,
    marked_query: Option<String>,
    proposed_query: Option<String>,
    proposed_highlight: Option<Option<K>>,
    status: AsyncOptionsStatus,
    more: bool,
    command_select_listener: Option<CommandSelectListener<K>>,
    action: Option<Box<dyn Fn(K) -> ActionFuture>>,
    pending: Vec<(K, Task<()>)>,
    pending_timer: Option<Task<()>>,
    pub(crate) announce_pending: bool,
    action_error: Option<(K, SharedString)>,
    _input_subscription: Subscription,
}

impl<K: 'static> EventEmitter<SearchEvent<K>> for Command<K> {}

impl<K> std::fmt::Debug for Command<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Command")
            .field("query", &self.query)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl<K: 'static> Focusable for Command<K> {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl<K: Clone + Eq + 'static> Command<K> {
    pub(crate) fn new(
        label: impl Into<SharedString>,
        items: Vec<SearchItem<K>>,
        options: CommandOptions<K>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let help = label.into();
        let query = options.query.replace(['\r', '\n'], " ");
        let input = cx.new(|cx| {
            let mut field = TextInput::new(help, window, cx).bare();
            field.set_disabled(options.search.disabled, cx);
            field.set_read_only(options.search.read_only, cx);
            if !query.is_empty() {
                field.set_value(&query, cx);
            }
            field
        });
        let owner = cx.weak_entity();
        let input_subscription = window.observe(&input, cx, move |input, window, cx| {
            let text = input.read(cx).value().to_owned();
            let composing = crate::lists::defer_marked_text(&input, &text, window, cx);
            let _ = owner.update(cx, |this, cx| {
                if composing {
                    if this.marked_query.as_deref() != Some(text.as_str())
                        && this.accepts_query(&text, true, true)
                    {
                        this.marked_query = Some(text);
                        cx.notify();
                    }
                    return;
                }
                if let Some(query) = this.composing_query.take() {
                    this.change_query(query, true, cx);
                }
                let was_marked = this.marked_query.take().is_some();
                if text != this.query {
                    this.typed(text, was_marked, cx);
                } else if was_marked {
                    // An acknowledged composition is reported at the boundary
                    // without issuing a second state request for the same query.
                    this.accepts_query(&text, false, true);
                    cx.notify();
                }
            });
        });
        let mut pages = options.pages;
        let mut level = items.as_slice();
        let depth = pages
            .iter()
            .take_while(|key| {
                if let Some(inner) = child_page(level, *key) {
                    level = inner;
                    true
                } else {
                    false
                }
            })
            .count();
        pages.truncate(depth);
        let mut engine = Self {
            input,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            reveal: std::cell::Cell::new(true),
            mode: options.search.filter.unwrap_or(MatchMode::Fuzzy),
            auto_highlight: options
                .search
                .auto_highlight
                .unwrap_or(AutoHighlight::Always),
            options: options.search,
            items,
            pages,
            composed: Vec::new(),
            proposals: None,
            previous_queries: vec![String::new(); depth],
            query,
            highlighted: None,
            highlight_moved: false,
            controlled_highlight: false,
            controlled_pages: false,
            controlled_query: false,
            composing_query: None,
            marked_query: None,
            proposed_query: None,
            proposed_highlight: None,
            status: AsyncOptionsStatus::Idle,
            more: false,
            command_select_listener: None,
            action: None,
            pending: Vec::new(),
            pending_timer: None,
            announce_pending: false,
            action_error: None,
            _input_subscription: input_subscription,
        };
        engine.highlighted = engine.reconciled_highlight().map(|(_, key)| key);
        engine
    }

    /// Replace the data and policies before reconciling any owner values.
    /// This keeps the editor, scroll handle, page history and running actions.
    pub(crate) fn configure(
        &mut self,
        items: Vec<SearchItem<K>>,
        options: SearchOptions<K>,
        status: AsyncOptionsStatus,
        more: bool,
    ) -> ResultsChange {
        let contained = self.controlled_highlight && self.contains_highlight();
        self.items = items;
        self.mode = options.filter.unwrap_or(MatchMode::Fuzzy);
        self.auto_highlight = options.auto_highlight.unwrap_or(AutoHighlight::Always);
        self.options = options;
        self.status = status;
        self.more = more;
        self.action = None;
        if contained && !self.contains_highlight() {
            ResultsChange::HighlightRemoved
        } else {
            ResultsChange::Refreshed
        }
    }

    fn contains_highlight(&self) -> bool {
        // Check membership with the active filter without ranking the full
        // collection again just to find one retained key.
        self.highlighted
            .as_ref()
            .and_then(|key| self.current_items().iter().find(|item| &item.key == key))
            .is_some_and(|item| {
                !self
                    .filter_items(std::slice::from_ref(item), &self.query)
                    .is_empty()
            })
    }

    pub(crate) fn apply_owner(
        &mut self,
        pages: Option<&[K]>,
        query: Option<&str>,
        value: Option<Option<K>>,
        results: ResultsChange,
        cx: &mut Context<Self>,
    ) {
        let refresh = results != ResultsChange::Unchanged;
        self.controlled_pages = pages.is_some();
        self.controlled_query = query.is_some();
        self.controlled_highlight = value.is_some();
        let page_changed = pages.is_some_and(|pages| self.pages != pages);
        if let Some(pages) = pages {
            self.pages = pages.to_vec();
        }
        let mut query_changed = false;
        if let Some(query) = query {
            let query = query.replace(['\r', '\n'], " ");
            if self.input.read(cx).is_composing() {
                self.composing_query = Some(query);
            } else {
                self.write_input(&query, cx);
                query_changed = self.query != query;
                self.query = query;
            }
        } else {
            self.proposed_query = None;
            self.composing_query = None;
        }
        if let Some(key) = value {
            let removed = results == ResultsChange::HighlightRemoved && key == self.highlighted;
            self.set_controlled_highlight(key, cx);
            if page_changed || removed {
                // Never move a controlled highlight until its owner accepts it.
                self.reconcile(cx);
            }
        } else {
            self.proposed_highlight = None;
            if page_changed || (query_changed && self.filters_command()) {
                self.highlight_moved = false;
            } else if refresh && self.highlighted.is_some() {
                self.highlight_moved = true;
            }
            if refresh || page_changed || (query_changed && self.filters_command()) {
                self.reconcile(cx);
            }
        }
        if refresh || page_changed || query_changed {
            cx.notify();
        }
    }

    pub(crate) fn set_proposals(&mut self, proposals: CommandProposals<K>) {
        self.proposals = Some(proposals);
    }

    fn accepts_query(&self, text: &str, composing: bool, from_editor: bool) -> bool {
        self.proposals
            .as_ref()
            .is_none_or(|callbacks| (callbacks.query)(text, composing, from_editor))
    }

    fn accepts_pages(&self, pages: &[K]) -> bool {
        self.proposals
            .as_ref()
            .is_none_or(|callbacks| (callbacks.pages)(pages))
    }

    pub(crate) fn sync_pages(&mut self, pages: &[K], cx: &mut Context<Self>) {
        if self.pages == pages {
            return;
        }
        // Only push and pop change the saved searches. Replacing the page
        // path or acknowledging an owner update leaves that history intact.
        self.pages = pages.to_vec();
        self.reconcile(cx);
        cx.notify();
    }

    pub(crate) fn set_composed(
        &mut self,
        pages: Vec<(Option<K>, Vec<SearchItem<K>>)>,
        choose_default: bool,
        cx: &mut Context<Self>,
    ) {
        self.composed = pages;
        // Composition is part of construction, before any user action.
        if choose_default && !self.controlled_highlight {
            self.highlighted = self.reconciled_highlight().map(|(_, key)| key);
        }
        cx.notify();
    }

    pub(crate) fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into().replace(['\r', '\n'], " ");
        self.write_input(&query, cx);
        self.change_query(query, true, cx);
    }

    fn typed(&mut self, query: String, composition_ended: bool, cx: &mut Context<Self>) {
        if !self.editable() || (!self.accepts_query(&query, false, true) && !composition_ended) {
            self.write_input(&self.query.clone(), cx);
            return;
        }
        if self.controlled_query {
            self.write_input(&self.query.clone(), cx);
            self.propose_controlled_query(query, true, cx);
        } else {
            self.change_query(query, true, cx);
        }
    }

    fn propose_controlled_query(
        &mut self,
        query: String,
        settle_search: bool,
        cx: &mut Context<Self>,
    ) {
        self.proposed_query = settle_search.then(|| query.clone());
        cx.emit(SearchEvent::QueryChanged(query.clone()));
        cx.notify();
        if settle_search
            && self.controlled_highlight
            && self.filters_command()
            && self.auto_highlight != AutoHighlight::None
        {
            let highlight = self
                .filter_rows(&query)
                .into_iter()
                .enumerate()
                .find(|(_, item)| self.can_highlight(item));
            let index = highlight.map(|(index, _)| index);
            let key = highlight.map(|(_, item)| item.key.clone());
            self.highlight_at(key, index, cx);
        }
    }

    fn change_query(&mut self, query: String, settle_search: bool, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.query = query;
        if self.filters_command() {
            self.highlight_moved = false;
        }
        if !self.controlled_query {
            cx.emit(SearchEvent::QueryChanged(self.query.clone()));
        }
        if settle_search && (!self.controlled_query || self.filters_command()) {
            self.reconcile(cx);
        }
        cx.notify();
    }

    fn page_keys(&self) -> &[K] {
        &self.pages
    }

    fn items_for(&self, query: &str) -> &[SearchItem<K>] {
        if query.trim().is_empty()
            && self.pages.is_empty()
            && let Some(items) = &self.options.empty_items
        {
            return items;
        }
        if let Some(commands) = self.composed_items() {
            return commands;
        }
        self.pages
            .iter()
            .try_fold(self.items.as_slice(), child_page)
            .unwrap_or_default()
    }

    fn composed_items(&self) -> Option<&[SearchItem<K>]> {
        self.composed
            .iter()
            .find(|(page, _)| page.as_ref() == self.pages.last())
            .map(|(_, commands)| commands.as_slice())
    }

    fn current_items(&self) -> &[SearchItem<K>] {
        self.items_for(&self.query)
    }

    fn locate(&self, key: &K) -> Option<&SearchItem<K>> {
        self.current_items()
            .iter()
            .find(|row| &row.key == key)
            .or_else(|| find_item(&self.items, key))
            .or_else(|| find_item(self.options.empty_items.as_deref()?, key))
    }

    pub(crate) fn showing_empty_items(&self) -> bool {
        self.pages.is_empty() && self.query.trim().is_empty() && self.options.empty_items.is_some()
    }

    pub(crate) fn filtering(&self) -> bool {
        !self.query.trim().is_empty() && self.filters_command()
    }

    fn filters_command(&self) -> bool {
        self.mode != MatchMode::Unfiltered || self.options.score.is_some()
    }

    pub(crate) fn visible(&self) -> Vec<&SearchItem<K>> {
        self.filter_rows(&self.query)
    }

    fn reconcile(&mut self, cx: &mut Context<Self>) {
        let next = self.reconciled_highlight();
        if !self.controlled_highlight {
            self.reveal.set(true);
        }
        self.highlight(next.map(|(_, key)| key), cx);
    }

    fn reconciled_highlight(&self) -> Option<(usize, K)> {
        let rows = self.visible();
        let mut enabled = rows
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, item)| self.can_highlight(item));
        let keep = enabled
            .clone()
            .find(|(_, item)| self.highlighted.as_ref() == Some(&item.key))
            .filter(|_| self.highlight_moved || self.auto_highlight == AutoHighlight::None);
        keep.or_else(|| {
            (self.auto_highlight == AutoHighlight::Always)
                .then(|| enabled.next())
                .flatten()
        })
        .map(|(index, item)| (index, item.key.clone()))
    }

    fn choose(&mut self, key: &K, cx: &mut Context<Self>) -> bool {
        let Some(item) = self
            .visible()
            .into_iter()
            .find(|item| &item.key == key && self.can_highlight(item))
            .cloned()
        else {
            return false;
        };
        self.run_item(item, cx)
    }

    fn load_more(&self, cx: &mut Context<Self>) {
        if self.more && self.status != AsyncOptionsStatus::Loading {
            cx.emit(SearchEvent::LoadMore);
        }
    }

    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.input.read(cx).is_composing() || window.default_prevented() {
            return;
        }
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        let modified = modifiers.control || modifiers.platform || modifiers.alt;
        let platform = ShortcutPlatform::current(cx);
        if modified
            && !event.prefer_character_input
            && !event.is_held
            && let Some(item) = self
                .current_items()
                .iter()
                .find(|item| self.matches_shortcut(item, stroke, platform))
                .or_else(|| {
                    find_shortcut(&self.items, |item| {
                        self.matches_shortcut(item, stroke, platform)
                    })
                })
                .cloned()
        {
            if let Some(callbacks) = &self.proposals {
                (callbacks.shortcut)();
            }
            self.run_item(item, cx);
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        let key = stroke.key.as_str();
        match key {
            "down" | "up" if !modified => self.navigate(key, cx),
            "home" | "end" | "pagedown" | "pageup"
                if !modified
                    && !modifiers.shift
                    && (self.highlighted.is_some() || matches!(key, "pagedown" | "pageup")) =>
            {
                self.navigate(key, cx);
            }
            "enter" => {
                if !event.is_held
                    && let Some(key) = self.highlighted.clone()
                {
                    self.choose(&key, cx);
                }
            }
            "escape" if !self.query.is_empty() => {
                self.request_query(String::new(), cx);
            }
            "escape" | "backspace" if self.query.is_empty() && !self.pages.is_empty() => {
                self.pop(cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    fn filter_rows(&self, query: &str) -> Vec<&SearchItem<K>> {
        self.filter_items(self.items_for(query), query)
    }

    fn filter_items<'a>(&self, items: &'a [SearchItem<K>], query: &str) -> Vec<&'a SearchItem<K>> {
        if query.trim().is_empty() {
            return items.iter().collect();
        }
        let scored = self.options.score.is_some() || self.mode == MatchMode::Fuzzy;
        let score = |item: &SearchItem<K>| {
            self.options.score.as_ref().map_or_else(
                || {
                    item.keywords
                        .iter()
                        .fold(fuzzy_score(&item.label, query), |score, word| {
                            score.max(fuzzy_score(word, query) * 0.95)
                        })
                },
                |filter| filter(item, query),
            )
        };
        // Composed commands keep their authored order for display and navigation.
        // Only data commands use the score to reorder matches.
        if scored && self.composed_items().is_some() {
            return items.iter().filter(|item| score(item) > 0.0).collect();
        }
        if scored && items.iter().any(|item| item.group.is_some()) {
            let mut groups: Vec<Vec<(&SearchItem<K>, f64)>> = Vec::new();
            for group in items.chunk_by(|left, right| {
                left.group.is_some() && left.entry == right.entry && left.group == right.group
            }) {
                let mut matches: Vec<_> = group
                    .iter()
                    .filter_map(|item| {
                        let score = score(item);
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
        if let Some(filter) = &self.options.score {
            let mut ranked = items
                .iter()
                .filter_map(|item| {
                    let score = filter(item, query);
                    (score > 0.0).then_some((item, score))
                })
                .collect::<Vec<_>>();
            ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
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

    pub(crate) fn replace_pages(&mut self, next: &[K], cx: &mut Context<Self>) -> bool {
        if self.pages == next || !self.accepts_pages(next) {
            return false;
        }
        if !self.controlled_pages {
            self.sync_pages(next, cx);
        } else {
            cx.notify();
        }
        cx.emit(SearchEvent::PagesChanged(next.to_vec()));
        true
    }

    pub(crate) fn request_query(&mut self, query: String, cx: &mut Context<Self>) -> bool {
        self.update_query(query, true, cx)
    }

    fn update_query(&mut self, query: String, settle_search: bool, cx: &mut Context<Self>) -> bool {
        let query = query.replace(['\r', '\n'], " ");
        if self.query() == query || !self.accepts_query(&query, false, false) {
            return false;
        }
        if self.controlled_query {
            self.propose_controlled_query(query, settle_search, cx);
        } else {
            self.marked_query = None;
            self.write_input(&query, cx);
            self.change_query(query, settle_search, cx);
        }
        true
    }

    pub(crate) fn set_controlled_highlight(&mut self, key: Option<K>, cx: &mut Context<Self>) {
        self.controlled_highlight = true;
        self.highlight_moved = false;
        let accepted = self
            .proposed_highlight
            .take()
            .is_some_and(|request| request == key);
        self.highlighted = key;
        self.reveal.set(true);
        if accepted && self.proposed_query.is_some() {
            let entity = cx.entity();
            cx.defer(move |cx| {
                entity.update(cx, |this, cx| {
                    if this
                        .proposed_query
                        .take()
                        .is_some_and(|query| query != this.query)
                    {
                        this.reconcile(cx);
                    }
                });
            });
        }
        cx.notify();
    }

    pub(crate) fn pages(&self) -> &[K] {
        self.page_keys()
    }

    pub(crate) fn push_page(&mut self, key: K, cx: &mut Context<Self>) -> bool {
        self.editable() && self.push(key, cx)
    }

    pub(crate) fn pop_page(&mut self, cx: &mut Context<Self>) -> bool {
        self.editable() && self.pop(cx)
    }

    pub(crate) fn run(&mut self, key: &K, cx: &mut Context<Self>) -> bool {
        if !self.editable() {
            return false;
        }
        let Some(item) = self.locate(key).cloned() else {
            return false;
        };
        if item.disabled || self.is_pending(key) {
            return false;
        }
        self.run_item(item, cx)
    }

    pub(crate) fn set_select_listener(
        &mut self,
        listener: impl Fn(&mut CommandSelectEvent<'_, K>) -> Option<ActionFuture> + 'static,
    ) {
        self.command_select_listener = Some(Box::new(listener));
    }

    pub(crate) fn set_action<F>(&mut self, action: impl Fn(K) -> F + 'static)
    where
        F: Future<Output = Result<(), SharedString>> + 'static,
    {
        self.action = Some(Box::new(move |key| Box::pin(action(key))));
    }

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

    pub(crate) fn query(&self) -> &str {
        if self.controlled_query {
            &self.query
        } else {
            self.marked_query.as_deref().unwrap_or(&self.query)
        }
    }

    pub(crate) fn highlighted(&self) -> Option<&K> {
        self.highlighted.as_ref()
    }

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

    fn write_input(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.input.read(cx).value() != query {
            self.input
                .update(cx, |input, cx| input.set_value(query, cx));
        }
    }

    fn editable(&self) -> bool {
        !self.options.disabled && !self.options.read_only
    }

    pub(crate) fn is_pending(&self, key: &K) -> bool {
        self.pending.iter().any(|(current, _)| current == key)
    }

    fn can_highlight(&self, item: &SearchItem<K>) -> bool {
        self.editable() && !item.disabled && !self.is_pending(&item.key)
    }

    pub(crate) fn highlight(&mut self, key: Option<K>, cx: &mut Context<Self>) -> bool {
        let index = key
            .as_ref()
            .and_then(|key| self.visible().iter().position(|row| &row.key == key));
        self.highlight_at(key, index, cx)
    }

    fn highlight_at(
        &mut self,
        key: Option<K>,
        index: Option<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.highlighted == key
            || (self.controlled_highlight && self.proposed_highlight.as_ref() == Some(&key))
        {
            return false;
        }
        if let Some(callbacks) = &self.proposals
            && !(callbacks.highlight)(key.as_ref(), index)
        {
            return false;
        }
        if self.controlled_highlight {
            self.proposed_highlight = Some(key.clone());
            cx.emit(SearchEvent::HighlightChanged(key));
        } else {
            self.highlighted = key;
            self.reveal.set(true);
            cx.emit(SearchEvent::HighlightChanged(self.highlighted.clone()));
        }
        cx.notify();
        true
    }

    fn navigate(&mut self, key: &str, cx: &mut Context<Self>) {
        let rows = self.visible();
        let enabled: Vec<_> = rows
            .iter()
            .filter(|item| self.can_highlight(item))
            .map(|item| &item.key)
            .collect();
        let Some(last) = enabled.len().checked_sub(1) else {
            return;
        };
        let current = enabled
            .iter()
            .position(|key| self.highlighted.as_ref() == Some(*key));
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
        let item_key = enabled[next].clone();
        if !self.controlled_highlight {
            self.highlight_moved = true;
        } else {
            self.proposed_highlight = None;
        }
        self.highlight(Some(item_key), cx);
        if next == last && matches!(key, "down" | "pagedown") && current == Some(last) && self.more
        {
            self.load_more(cx);
        }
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

    fn push(&mut self, key: K, cx: &mut Context<Self>) -> bool {
        let mut path = self.page_keys().to_vec();
        if self.proposals.is_some() || child_page(self.current_items(), &key).is_some() {
            path.push(key);
        } else {
            path.clear();
            if !page_path(&self.items, &key, &mut path) {
                return false;
            }
        }
        if path == self.pages || !self.accepts_pages(&path) {
            return false;
        }
        let (pages, previous_queries) = (&mut self.pages, &mut self.previous_queries);
        let common = path
            .iter()
            .zip(pages.iter())
            .take_while(|(a, b)| a == b)
            .count();
        if common == pages.len() && path.len() == common + 1 {
            previous_queries.truncate(common);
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
        let Some((_, next)) = self.pages.split_last() else {
            return false;
        };
        if !self.accepts_pages(next) {
            return false;
        }
        let len = next.len();
        if self.controlled_pages {
            cx.emit(SearchEvent::PagesChanged(next.to_vec()));
        } else {
            self.pages.pop();
            cx.emit(SearchEvent::PagesChanged(self.pages.clone()));
        }
        let query = self.previous_queries.get(len).cloned().unwrap_or_default();
        self.previous_queries.truncate(len);
        self.apply_page_query(query, cx);
        cx.notify();
        true
    }

    fn apply_page_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.highlight_moved = false;
        // A restored query belongs to the destination, so it must not
        // produce a provisional highlight against the page being left.
        self.update_query(query, false, cx);
        if !self.controlled_pages {
            self.reconcile(cx);
        }
    }

    fn run_item(&mut self, item: SearchItem<K>, cx: &mut Context<Self>) -> bool {
        let key = item.key;
        if self
            .action_error
            .as_ref()
            .is_some_and(|(failed, _)| *failed == key)
        {
            self.action_error = None;
            cx.notify();
        }
        let mut event = CommandSelectEvent {
            key: &key,
            in_page: self.pages.last(),
            target: item.page.is_some().then(|| key.clone()),
            default_prevented: false,
        };
        let selection = self
            .command_select_listener
            .as_ref()
            .and_then(|select| select(&mut event));
        let mut action = None;
        let accepted = if event.default_prevented() {
            false
        } else if let Some(target) = event.target {
            self.push(target, cx)
        } else {
            cx.emit(SearchEvent::Action(key.clone()));
            action = self.action.as_ref().map(|run| run(key.clone()));
            true
        };
        // Canceling the default action does not cancel work started by onSelect.
        if selection.is_some() || action.is_some() {
            let running = key.clone();
            let task = cx.spawn(async move |entity, cx| {
                let result = match (selection, action) {
                    (Some(select), Some(run)) => {
                        use futures_util::future::{Either, select as first};
                        // Both operations have started. A rejection clears pending immediately
                        // without dropping the other operation before it can finish.
                        let (result, other) = match first(select, run).await {
                            Either::Left(pair) | Either::Right(pair) => pair,
                        };
                        if result.is_err() {
                            cx.spawn(async move |_| {
                                let _ = other.await;
                            })
                            .detach();
                            result
                        } else {
                            other.await
                        }
                    }
                    (Some(work), None) | (None, Some(work)) => work.await,
                    (None, None) => unreachable!(),
                };
                let _ = entity.update(cx, |state, cx| {
                    state.pending.retain(|(current, _)| *current != running);
                    if state.pending.is_empty() {
                        state.pending_timer = None;
                        state.announce_pending = false;
                    }
                    if let Err(error) = result {
                        state.action_error = Some((running, error));
                    }
                    cx.notify();
                });
            });
            // The interval belongs to the palette, independent of which
            // command is highlighted or which task completes first.
            if self.pending.is_empty() {
                self.pending_timer = Some(cx.spawn(async move |entity, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(1))
                        .await;
                    let _ = entity.update(cx, |state, cx| {
                        state.announce_pending = true;
                        cx.notify();
                    });
                }));
            }
            self.pending.push((key, task));
        }
        // Pending state guards repeat activation without moving the highlight.
        cx.notify();
        accepted
    }

    fn matches_shortcut(
        &self,
        item: &SearchItem<K>,
        stroke: &Keystroke,
        platform: ShortcutPlatform,
    ) -> bool {
        self.can_highlight(item)
            && item.shortcut.as_ref().is_some_and(|shortcut| {
                crate::platform::matches_shortcut(stroke, shortcut, platform)
            })
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
    fn visible_for(&self, query: &str) -> Vec<&SearchItem<K>> {
        self.filter_rows(query)
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
    fn set_auto_highlight(&mut self, mode: AutoHighlight, cx: &mut Context<Self>) {
        self.auto_highlight = mode;
        self.reconcile(cx);
    }

    pub(crate) fn action_error(&self) -> Option<(&K, &str)> {
        self.action_error
            .as_ref()
            .map(|(key, error)| (key, error.as_ref()))
    }
}

fn child_page<'a, K: Eq>(items: &'a [SearchItem<K>], key: &K) -> Option<&'a [SearchItem<K>]> {
    // page_items resolves the last matching page when authors repeat a key.
    items.iter().rfind(|item| &item.key == key)?.page.as_deref()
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
