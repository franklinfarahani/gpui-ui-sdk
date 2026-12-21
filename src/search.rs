//! Shared data, navigation and execution for the native Command palette.

use crate::{
    collections::{Command as RankedItem, rank_commands},
    lists::AsyncOptionsStatus,
    text::{MatchMode, TextInput, fuzzy_score, match_ranges},
};
use gpui::{prelude::*, *};
use std::{future::Future, pin::Pin};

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
    /// Whether the item is unavailable.
    pub disabled: bool,
    /// Optional command shortcut.
    pub shortcut: Option<Keystroke>,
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
#[derive(Clone, Debug)]
pub(crate) struct SearchOptions<K> {
    /// Search mode, or the control's default when omitted.
    pub filter: Option<MatchMode>,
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

type CommandSelectListener<K> = Box<dyn Fn(&mut CommandSelectEvent<'_, K>)>;

type Filter<K> = dyn Fn(&SearchItem<K>, &str) -> f64;

type ActionFuture = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;

/// Unstyled command list and editor behavior.
pub(crate) struct Command<K = String> {
    pub(crate) input: Entity<TextInput>,
    pub(crate) focus: FocusHandle,
    pub(crate) scroll: ScrollHandle,
    options: SearchOptions<K>,
    mode: MatchMode,
    filter: Option<Box<Filter<K>>>,
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
    separators_before: Vec<K>,
    auto_highlight: AutoHighlight,
    items: Vec<SearchItem<K>>,
    pages: Vec<K>,
    previous_queries: Vec<String>,
    query: String,
    pub(crate) highlighted: Option<K>,
    highlight_moved: bool,
    controlled_highlight: bool,
    pub(crate) controlled_pages: bool,
    controlled_query: bool,
    composing_query: Option<String>,
    proposed_query: Option<String>,
    proposed_highlight: Option<Option<K>>,
    status: AsyncOptionsStatus,
    more: bool,
    command_select_listener: Option<CommandSelectListener<K>>,
    action: Option<Box<dyn Fn(K) -> ActionFuture>>,
    pending: Vec<(K, Task<()>)>,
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
        let input_subscription = cx.observe(&input, |this: &mut Self, input, cx| {
            let editor = input.read(cx);
            if editor.is_composing() {
                return;
            }
            let text = editor.value().to_owned();
            if let Some(query) = this.composing_query.take() {
                this.change_query(query, cx);
            }
            if text != this.query {
                this.typed(text, cx);
            }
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
            mode: options.search.filter.unwrap_or(MatchMode::Fuzzy),
            filter: None,
            #[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
            separators_before: Vec::new(),
            auto_highlight: options
                .search
                .auto_highlight
                .unwrap_or(AutoHighlight::Always),
            options: options.search,
            items,
            pages,
            previous_queries: vec![String::new(); depth],
            query,
            highlighted: None,
            highlight_moved: false,
            controlled_highlight: false,
            controlled_pages: false,
            controlled_query: false,
            composing_query: None,
            proposed_query: None,
            proposed_highlight: None,
            status: AsyncOptionsStatus::Idle,
            more: false,
            command_select_listener: None,
            action: None,
            pending: Vec::new(),
            action_error: None,
            _input_subscription: input_subscription,
        };
        engine.highlighted = engine.reconciled_highlight().map(|(_, key)| key);
        engine
    }

    pub(crate) fn sync_pages(&mut self, pages: &[K], cx: &mut Context<Self>) {
        if self.pages == pages {
            return;
        }
        self.previous_queries.resize(pages.len(), String::new());
        self.pages = pages.to_vec();
        self.reconcile(cx);
        cx.notify();
    }

    pub(crate) fn set_items(&mut self, items: Vec<SearchItem<K>>, cx: &mut Context<Self>) {
        self.items = items;
        let mut level = self.items.as_slice();
        let valid_depth = self
            .pages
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
        if self.controlled_pages && self.pages.len() > valid_depth {
            cx.emit(SearchEvent::PagesChanged(
                self.pages[..valid_depth].to_vec(),
            ));
        } else {
            while self.pages.len() > valid_depth {
                self.pop(cx);
            }
        }
        if !self.controlled_highlight && self.highlighted.is_some() {
            self.highlight_moved = true;
        }
        self.reconcile(cx);
        cx.notify();
    }

    pub(crate) fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into().replace(['\r', '\n'], " ");
        self.write_input(&query, cx);
        self.change_query(query, cx);
    }

    fn typed(&mut self, query: String, cx: &mut Context<Self>) {
        if !self.editable() {
            self.write_input(&self.query.clone(), cx);
            return;
        }
        if self.controlled_query {
            self.write_input(&self.query.clone(), cx);
            self.proposed_query = Some(query.clone());
            cx.emit(SearchEvent::QueryChanged(query.clone()));
            if self.controlled_highlight
                && self.filters_command()
                && self.auto_highlight != AutoHighlight::None
            {
                let highlight = self
                    .filter_rows(&query)
                    .into_iter()
                    .find(|item| self.can_highlight(item))
                    .map(|item| item.key.clone());
                self.highlight(highlight, cx);
            }
        } else {
            self.change_query(query, cx);
        }
    }

    fn change_query(&mut self, query: String, cx: &mut Context<Self>) {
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
        if !self.controlled_query || self.filters_command() {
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
        self.pages
            .iter()
            .try_fold(self.items.as_slice(), child_page)
            .unwrap_or_default()
    }

    fn current_items(&self) -> &[SearchItem<K>] {
        self.items_for(&self.query)
    }

    fn locate(&self, key: &K) -> Option<&SearchItem<K>> {
        find_item(&self.items, key).or_else(|| find_item(self.options.empty_items.as_deref()?, key))
    }

    fn filters_command(&self) -> bool {
        self.mode != MatchMode::Unfiltered || self.filter.is_some()
    }

    pub(crate) fn visible(&self) -> Vec<&SearchItem<K>> {
        self.filter_rows(&self.query)
    }

    fn reconcile(&mut self, cx: &mut Context<Self>) {
        let next = self.reconciled_highlight();
        if !self.controlled_highlight
            && let Some((index, _)) = &next
        {
            self.scroll.scroll_to_item(*index);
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
        if !event.is_held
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
        let key = stroke.key.as_str();
        let modifiers = stroke.modifiers;
        let modified = modifiers.control || modifiers.platform || modifiers.alt;
        match key {
            "down" | "up" if !modified => self.navigate(key, cx),
            "home" | "end" | "pagedown" | "pageup"
                if !modified
                    && !modifiers.shift
                    && (self.highlighted.is_some() || matches!(key, "pagedown" | "pageup")) =>
            {
                self.navigate(key, cx);
            }
            "enter" if !event.is_held => {
                if let Some(key) = self.highlighted.clone() {
                    self.choose(&key, cx);
                }
            }
            "escape" if !self.query.is_empty() => self.request_query(String::new(), cx),
            "escape" | "backspace" if self.query.is_empty() && !self.pages.is_empty() => {
                self.pop(cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    fn filter_rows(&self, query: &str) -> Vec<&SearchItem<K>> {
        let items = self.items_for(query);
        if query.trim().is_empty() {
            return items.iter().collect();
        }
        if self.filters_command()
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

    pub(crate) fn replace_pages(&mut self, next: &[K], cx: &mut Context<Self>) {
        if !self.controlled_pages {
            self.sync_pages(next, cx);
        }
        cx.emit(SearchEvent::PagesChanged(next.to_vec()));
    }

    pub(crate) fn request_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.controlled_query {
            cx.emit(SearchEvent::QueryChanged(query));
        } else {
            self.set_query(query, cx);
        }
    }

    pub(crate) fn set_controlled_highlight(&mut self, key: Option<K>, cx: &mut Context<Self>) {
        self.controlled_highlight = true;
        self.highlight_moved = false;
        let accepted = self
            .proposed_highlight
            .take()
            .is_some_and(|request| request == key);
        self.highlighted = key;
        if let Some(key) = &self.highlighted
            && let Some(row) = self.visible().iter().position(|item| &item.key == key)
        {
            self.scroll.scroll_to_item(row);
        }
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
        listener: impl Fn(&mut CommandSelectEvent<'_, K>) + 'static,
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
        &self.query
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

    pub(crate) fn highlight(&mut self, key: Option<K>, cx: &mut Context<Self>) {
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

    fn navigate(&mut self, key: &str, cx: &mut Context<Self>) {
        let rows = self.visible();
        let enabled: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, item)| self.can_highlight(item))
            .map(|(index, item)| (index, &item.key))
            .collect();
        let Some(last) = enabled.len().checked_sub(1) else {
            return;
        };
        let current = enabled
            .iter()
            .position(|(_, key)| self.highlighted.as_ref() == Some(*key));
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
        let item_key = item_key.clone();
        if !self.controlled_highlight {
            self.scroll.scroll_to_item(row);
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
        if child_page(self.current_items(), &key).is_some() {
            path.push(key);
        } else {
            path.clear();
            if !page_path(&self.items, &key, &mut path) {
                return false;
            }
        }
        let (pages, previous_queries) = (&mut self.pages, &mut self.previous_queries);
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
        let (pages, previous_queries) = (&mut self.pages, &mut self.previous_queries);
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
        self.can_highlight(item)
            && item.shortcut.as_ref().is_some_and(|shortcut| {
                shortcut.key == stroke.key && shortcut.modifiers == stroke.modifiers
            })
    }

    pub(crate) fn set_match_mode(&mut self, mode: MatchMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.filter = None;
        self.reconcile(cx);
        cx.notify();
    }

    pub(crate) fn set_filter(
        &mut self,
        filter: impl Fn(&SearchItem<K>, &str) -> f64 + 'static,
        cx: &mut Context<Self>,
    ) {
        self.filter = Some(Box::new(filter));
        self.reconcile(cx);
        cx.notify();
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

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
    fn set_separators_before(&mut self, keys: Vec<K>, cx: &mut Context<Self>) {
        self.separators_before = keys;
        cx.notify();
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "search", sdk_focus = "command")))]
    fn separator_rows(&self, rows: &[&SearchItem<K>]) -> Vec<usize> {
        let source = self.current_items();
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
            if previous.is_some_and(|before| before > index) {
                return Vec::new();
            }
            if previous == Some(index) {
                continue;
            }
            let start = previous.map_or(0, |before| before + 1);
            if (previous.is_some() || self.query.trim().is_empty())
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

    pub(crate) fn action_error(&self) -> Option<(&K, &str)> {
        self.action_error
            .as_ref()
            .map(|(key, error)| (key, error.as_ref()))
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
