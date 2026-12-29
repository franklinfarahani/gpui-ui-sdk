//! Public listbox behavior from `foundation/lists/listbox-behavior.ts`.
//! Native focus handles identify bound options. A binding keeps its subscription
//! until the part leaves the list.

use super::*;
use crate::kernel::{Attrs, id_part};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, KeyDownEvent, ScrollHandle, Subscription, Window,
};
use std::fmt;

type Score = Rc<dyn Fn(&ListItem, &str) -> f64>;
type Predicate = Rc<dyn Fn(&ListItem, &str) -> bool>;
/// How a query narrows data and mounted options.
#[derive(Default, Clone)]
pub enum ListFilter {
    /// Case and accent insensitive substring.
    #[default]
    Contains,
    /// Case and accent insensitive prefix.
    StartsWith,
    /// Keep server results unchanged.
    Off,
    /// Include an item when this returns true.
    Custom(Predicate),
    /// Sort positive scores from highest to lowest.
    Rank(Score),
}
impl fmt::Debug for ListFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Contains => "Contains",
            Self::StartsWith => "StartsWith",
            Self::Off => "Off",
            Self::Custom(_) => "Custom",
            Self::Rank(_) => "Rank",
        })
    }
}
/// Search controls additionally support fuzzy ranking.
#[derive(Debug, Clone)]
pub enum SearchFilter {
    /// A list filter.
    List(ListFilter),
    /// Score subsequence matches.
    Fuzzy,
}
impl From<ListFilter> for SearchFilter {
    fn from(value: ListFilter) -> Self {
        Self::List(value)
    }
}

impl ListFilter {
    pub(crate) fn attribute(raw: &str) -> Self {
        match raw {
            "false" => Self::Off,
            "startsWith" => Self::StartsWith,
            _ => Self::Contains,
        }
    }

    pub(crate) fn same_filter(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Rank(a), Self::Rank(b)) => Rc::ptr_eq(a, b),
            (Self::Custom(a), Self::Custom(b)) => Rc::ptr_eq(a, b),
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    pub(crate) fn scorer<'a>(&'a self, query: &'a str) -> impl Fn(&ListItem) -> f64 + 'a {
        let empty = query.trim().is_empty();
        let search = (!empty && matches!(self, Self::Contains | Self::StartsWith)).then(|| {
            let folder = crate::text::Folder::user();
            let needle = folder.fold(query.trim());
            (folder, needle)
        });
        move |item| {
            if let Some((folder, needle)) = &search {
                return f64::from(std::iter::once(&item.label).chain(&item.keywords).any(
                    |label| {
                        let text = folder.fold(label);
                        if matches!(self, Self::StartsWith) {
                            text.trim_start_matches(|ch| ch <= ' ').starts_with(needle)
                        } else {
                            text.contains(needle)
                        }
                    },
                ));
            }
            match self {
                Self::Rank(score) if !empty => score(item, query),
                Self::Custom(test) if !empty => f64::from(test(item, query)),
                _ => 1.,
            }
        }
    }

    pub(crate) fn filter(&self, data: &ListData, query: &str) -> ListData {
        if query.trim().is_empty() || matches!(self, Self::Off) {
            return data.clone();
        }
        let score = self.scorer(query);
        let mut entries = Vec::new();
        let mut separator = false;
        for entry in data.iter() {
            let (score, entry) = match entry {
                ListEntry::Separator => {
                    separator = true;
                    continue;
                }
                ListEntry::Item(item) => (score(item), entry.clone()),
                ListEntry::Group { label, items } => {
                    let mut kept: Vec<_> = items
                        .iter()
                        .map(|item| (score(item), item))
                        .filter(|(score, _)| *score > 0.)
                        .collect();
                    kept.sort_by(|a, b| b.0.total_cmp(&a.0));
                    let Some(&(best, _)) = kept.first() else {
                        continue;
                    };
                    (
                        best,
                        ListEntry::Group {
                            label: label.clone(),
                            items: kept.into_iter().map(|(_, item)| item.clone()).collect(),
                        },
                    )
                }
            };
            if score > 0. {
                entries.push((score, separator && !entries.is_empty(), entry));
                separator = false;
            }
        }
        let reordered = entries.windows(2).any(|pair| pair[0].0 < pair[1].0);
        if reordered {
            entries.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        let mut result = Vec::new();
        for (_, separator, entry) in entries {
            if separator && !reordered {
                result.push(ListEntry::Separator);
            }
            result.push(entry);
        }
        result.into()
    }
}

/// Current props of a mounted option.
#[derive(Debug, Clone)]
pub struct ListboxOption {
    /// Key used as its identity.
    pub key: SharedString,
    /// Value, label, keywords and disabled state.
    pub props: ListItem,
}
/// Where keyboard focus stays during navigation.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFocus {
    /// Move the native focus handle.
    #[default]
    Real,
    /// Keep focus in a text field or trigger.
    Virtual,
}
/// Movement requested by a keyboard or a controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMove {
    /// First enabled option.
    First,
    /// Last enabled option.
    Last,
    /// Signed number of steps.
    By(isize),
}
type HighlightListener = Rc<dyn Fn(Option<&str>, ListHighlightDetails)>;
/// Dynamic inputs to the listbox engine. The shared cell replaces a JS store
/// field selected by a string.
#[derive(Default)]
pub struct ListboxBehaviorOptions {
    /// Highlighted key in the owner.
    pub key: Rc<RefCell<Option<SharedString>>>,
    /// Real or virtual focus.
    pub focus: ListFocus,
    /// Data source, otherwise the list consists of its bound parts.
    pub items: Option<Rc<dyn Fn() -> ListData>>,
    /// Current search text.
    pub query: Option<Rc<dyn Fn() -> SharedString>>,
    /// Filter or rank function.
    pub filter: Option<Rc<dyn Fn() -> ListFilter>>,
    /// Wrap around the ends. Defaults to true.
    pub r#loop: Option<Rc<dyn Fn() -> bool>>,
    /// Receives changes including a cleared highlight.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<HighlightListener>,
    /// Requests another page.
    #[doc(alias = "onEnd")]
    pub on_end: Option<Rc<dyn Fn()>>,
}
impl fmt::Debug for ListboxBehaviorOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListboxBehaviorOptions")
            .field("key", &self.key)
            .field("focus", &self.focus)
            .finish_non_exhaustive()
    }
}
struct Bound {
    option: ListboxOption,
    focus: FocusHandle,
    _watch: Option<Subscription>,
}

// Like upstream visibleData, retain just the last immutable data set and
// its filtered view. A new source, query or filter invalidates both views.
struct VisibleData {
    source: ListData,
    query: SharedString,
    filter: ListFilter,
    items: ListData,
    rows: Rc<[Row]>,
}

struct ListViewport {
    focus: FocusHandle,
    reveal: Box<dyn Fn(usize)>,
}

/// Navigation, filtering and focus shared by list controls.
pub struct ListboxBehavior {
    id: SharedString,
    options: ListboxBehaviorOptions,
    control: ListControlOptions,
    skip_disabled: bool,
    bound: Vec<Bound>,
    visible: RefCell<Option<VisibleData>>,
    placed: Option<ListMove>,
    typeahead: Typeahead,
    started: web_time::Instant,
    viewport: Option<ListViewport>,
    revealed_index: Option<usize>,
}
impl fmt::Debug for ListboxBehavior {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListboxBehavior")
            .field("id", &self.id)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}
/// Create the engine once per primitive instance.
#[doc(alias = "createListbox")]
pub fn create_listbox(
    id: impl Into<SharedString>,
    options: ListboxBehaviorOptions,
    cx: &mut App,
) -> Entity<ListboxBehavior> {
    create_listbox_with_control(id.into(), options, ListControlOptions::default(), cx)
}

pub(crate) fn create_listbox_with_control(
    id: SharedString,
    options: ListboxBehaviorOptions,
    control: ListControlOptions,
    cx: &mut App,
) -> Entity<ListboxBehavior> {
    create_filtered_listbox(id, options, control, true, cx)
}

fn create_filtered_listbox(
    id: SharedString,
    options: ListboxBehaviorOptions,
    control: ListControlOptions,
    skip_disabled: bool,
    cx: &mut App,
) -> Entity<ListboxBehavior> {
    cx.new(|cx| ListboxBehavior {
        id,
        control,
        options,
        skip_disabled,
        bound: Vec::new(),
        visible: RefCell::default(),
        placed: None,
        typeahead: Typeahead::default(),
        started: cx.background_executor().now(),
        viewport: None,
        revealed_index: None,
    })
}
impl ListboxBehavior {
    /// Supply the list's focus fallback and scroll handle.
    pub fn connect(&mut self, focus: FocusHandle, scroll: ScrollHandle) {
        self.connect_with_reveal(focus, move |index| scroll.scroll_to_item(index));
    }

    pub(crate) fn connect_with_reveal(
        &mut self,
        focus: FocusHandle,
        reveal: impl Fn(usize) + 'static,
    ) {
        self.viewport = Some(ListViewport {
            focus,
            reveal: Box::new(reveal),
        });
        self.revealed_index = None;
    }
    /// Register a mounted option or update its props.
    pub fn bind(
        &mut self,
        option: ListboxOption,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = option.key.clone();
        let watch = (self.options.focus == ListFocus::Real).then(|| {
            cx.on_focus(&focus, window, move |this, window, cx| {
                if this.options.key.borrow().as_ref() != Some(&key) {
                    this.highlight(Some(key.clone()), None, window, cx);
                }
            })
        });
        let bound = Bound {
            option,
            focus,
            _watch: watch,
        };
        let index = self
            .bound
            .iter()
            .position(|b| b.option.key == bound.option.key);
        if self.options.focus == ListFocus::Real
            && self.options.key.borrow().as_ref() == Some(&bound.option.key)
            && index.is_none_or(|i| self.bound[i].focus != bound.focus)
        {
            // Navigation can reach a data row before the virtualizer mounts it.
            // Do not focus a stale binding if the highlight moves again first.
            let key = bound.option.key.clone();
            let focus = bound.focus.clone();
            cx.defer_in(window, move |list, window, cx| {
                if list.options.key.borrow().as_ref() == Some(&key)
                    && list
                        .bound
                        .iter()
                        .any(|b| b.option.key == key && b.focus == focus)
                    && !focus.is_focused(window)
                {
                    focus.focus(window, cx);
                }
            });
        }
        if let Some(i) = index {
            self.bound[i] = bound;
        } else {
            self.bound.push(bound);
        }
        self.refresh(window, cx);
    }
    /// Release the focus subscription when a part leaves.
    pub fn unbind(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self
            .bound
            .iter()
            .any(|b| b.option.key == key && b.focus.is_focused(window));
        self.bound.retain(|b| b.option.key != key);
        if focused && let Some(ListViewport { focus: list, .. }) = &self.viewport {
            list.focus(window, cx);
        }
        self.refresh(window, cx);
    }
    pub(crate) fn set_control(&mut self, control: ListControlOptions) {
        // Cached row keys also depend on the owner's item-to-value function.
        let same_keys = match (&self.control.item_to_value, &control.item_to_value) {
            (Some(old), Some(next)) => Rc::ptr_eq(old, next),
            (None, None) => true,
            _ => false,
        };
        if !same_keys {
            self.visible.take();
        }
        self.control = control;
    }

    /// Reconcile the highlight after replacing the data or query.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(placement) = self.placed {
            self.r#move(placement, None, window, cx);
        } else if self
            .options
            .key
            .borrow()
            .as_ref()
            .is_some_and(|key| !self.rows().iter().any(|row| &row.key == key))
        {
            self.highlight(None, None, window, cx);
        }
    }
    fn filter(&self) -> (ListFilter, SharedString) {
        (
            self.options
                .filter
                .as_ref()
                .map(|f| f())
                .unwrap_or_default(),
            self.filter_query(),
        )
    }

    pub(crate) fn filter_query(&self) -> SharedString {
        self.options.query.as_ref().map(|q| q()).unwrap_or_default()
    }

    fn visible_data(&self) -> Option<(ListData, Rc<[Row]>)> {
        let source = self.options.items.as_ref()?();
        let (filter, query) = self.filter();
        if let Some(view) = self.visible.borrow().as_ref()
            && Rc::ptr_eq(&view.source, &source)
            && view.query == query
            && view.filter.same_filter(&filter)
        {
            return Some((view.items.clone(), view.rows.clone()));
        }
        let items = filter.filter(&source, &query);
        let rows: Rc<[Row]> = flatten_data(&items, |value| self.control.to_key(value)).into();
        self.visible.replace(Some(VisibleData {
            source,
            query,
            filter,
            items: items.clone(),
            rows: rows.clone(),
        }));
        Some((items, rows))
    }

    /// Current filtered data, empty for bound-only lists.
    #[must_use]
    pub fn items(&self) -> ListData {
        self.visible_data()
            .map(|(items, _)| items)
            .unwrap_or_default()
    }
    /// Whether a mounted option belongs in the current results.
    #[must_use]
    pub fn shows(&self, option: &ListboxOption) -> bool {
        if self.options.items.is_some() {
            return true;
        }
        let (filter, query) = self.filter();
        filter.scorer(&query)(&option.props) > 0.
    }
    fn rows(&self) -> Rc<[Row]> {
        if let Some((_, rows)) = self.visible_data() {
            return rows;
        }
        let (filter, query) = self.filter();
        let score = filter.scorer(&query);
        self.bound
            .iter()
            .map(|b| &b.option)
            .filter(|o| score(&o.props) > 0.)
            .enumerate()
            .map(|(index, o)| Row {
                key: o.key.clone(),
                value: o.props.value.clone(),
                label: o.props.label.clone(),
                disabled: o.props.disabled,
                group: None,
                index: Some(index),
                pinned: false,
            })
            .collect()
    }
    pub(crate) fn visible_rows(&self) -> Rc<[Row]> {
        self.rows()
    }

    pub(crate) fn value_of(&self, key: &str) -> Option<Value> {
        self.rows()
            .iter()
            .find(|row| row.key == key)
            .map(|row| row.value.clone())
    }

    /// Number of matches including disabled options.
    #[must_use]
    pub fn count(&self) -> usize {
        self.rows().len()
    }
    /// Native option attributes, available before binding.
    #[must_use]
    pub fn attrs(&self, option: &ListboxOption) -> Attrs {
        Attrs {
            role: Some(gpui::accesskit::Role::ListBoxOption),
            label: Some(option.props.label.clone()),
            disabled: option.props.disabled,
            active_descendant: self.options.key.borrow().as_ref() == Some(&option.key),
            ..Attrs::default()
        }
    }
    /// Stable id of the highlighted option.
    #[must_use]
    #[doc(alias = "activeId")]
    pub fn active_id(&self) -> Option<SharedString> {
        self.options.key.borrow().as_ref().map(|key| {
            if let Some(name) = key.strip_prefix('\0') {
                format!(
                    "{}-{}",
                    self.id,
                    name.replace(
                        |c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-',
                        "-"
                    )
                )
                .into()
            } else {
                format!("{}-option-{}", self.id, id_part(key)).into()
            }
        })
    }
    /// Change the highlight. Pointer movement preserves the scroll position.
    pub fn highlight(
        &mut self,
        key: Option<SharedString>,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.rows();
        let index = key.as_ref().and_then(|key| {
            rows.iter()
                .position(|row| &row.key == key && (!self.skip_disabled || !row.disabled))
        });
        self.highlight_row(&rows, index, event, window, cx);
    }

    fn highlight_row(
        &mut self,
        rows: &[Row],
        index: Option<usize>,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.placed = None;
        let key = index.map(|i| rows[i].key.clone());
        let changed = *self.options.key.borrow() != key;
        if changed {
            self.revealed_index = None;
        }
        if self.revealed_index != index
            && !matches!(
                event,
                Some(
                    InputEvent::MouseMove(_)
                        | InputEvent::MouseDown(_)
                        | InputEvent::MouseUp(_)
                        | InputEvent::Click(_)
                )
            )
            && let (Some(viewport), Some(index)) = (&self.viewport, index)
        {
            // The same highlighted key can move when filtering changes its index.
            (viewport.reveal)(index);
            self.revealed_index = Some(index);
            if !changed {
                cx.notify();
            }
        }
        if !changed {
            return;
        }
        self.options.key.replace(key.clone());
        if let Some(key) = &key
            && self.options.focus == ListFocus::Real
            && let Some(bound) = self.bound.iter().find(|b| &b.option.key == key)
        {
            bound.focus.focus(window, cx);
        }
        if let Some(listener) = &self.options.on_highlight {
            listener(key.as_deref(), ListHighlightDetails { index, event });
        }
        if let (Some(index), Some(end)) = (index, &self.options.on_end)
            && if self.skip_disabled {
                rows[index + 1..].iter().all(|row| row.disabled)
            } else {
                index + 1 == rows.len()
            }
        {
            end();
        }
        cx.notify();
    }
    /// Move by a signed distance or keep the first or last option highlighted as rows join.
    pub fn r#move(
        &mut self,
        direction: ListMove,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.rows();
        let key = self.options.key.borrow().clone();
        let wrap = self.options.r#loop.as_ref().is_none_or(|f| f());
        let (movement, n) = match direction {
            ListMove::First => (Step::First, 1),
            ListMove::Last => (Step::Last, 1),
            ListMove::By(n) => (
                if n < 0 { Step::Previous } else { Step::Next },
                n.unsigned_abs(),
            ),
        };
        // A page step without a current row enters at the nearest enabled edge.
        let index = if n != 1
            && let Some(i) = key
                .as_deref()
                .and_then(|key| rows.iter().position(|row| row.key == key))
        {
            let enabled = |&j: &usize| !self.skip_disabled || !rows[j].disabled;
            if movement == Step::Previous {
                (0..i).rev().filter(enabled).take(n).last()
            } else {
                (i + 1..rows.len()).filter(enabled).take(n).last()
            }
            .or(Some(i))
        } else if n == 0 {
            None
        } else {
            step_with_disabled(
                &rows,
                key.as_deref(),
                movement,
                wrap && n == 1,
                self.skip_disabled,
            )
        };
        let index = index.filter(|&index| {
            !self.skip_disabled
                || !rows[index].disabled
                || (!wrap && rows.iter().any(|row| !row.disabled))
        });
        self.highlight_row(&rows, index, event, window, cx);
        self.placed = (!matches!(direction, ListMove::By(_))).then_some(direction);
    }
    /// Handle list navigation keys, leaving editing keys to a virtually focused input.
    pub fn keydown(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<SharedString> {
        let key = event.keystroke.key.as_str();
        let real = self.options.focus == ListFocus::Real;
        let movement = match key {
            "home" if real => ListMove::First,
            "end" if real => ListMove::Last,
            "pageup" => ListMove::By(-10),
            "pagedown" => ListMove::By(10),
            _ if real && crate::text::is_typeahead_key(event) => {
                let now = cx
                    .background_executor()
                    .now()
                    .saturating_duration_since(self.started);
                let ch = crate::printable_key(&event.keystroke)?;
                if ch == ' ' && !self.typeahead.active(now) {
                    return None;
                }
                let rows = self.rows();
                let found = typed(
                    &mut self.typeahead,
                    &rows,
                    self.options.key.borrow().as_deref(),
                    ch,
                    now,
                )?;
                window.prevent_default();
                self.highlight_row(
                    &rows,
                    Some(found),
                    Some(InputEvent::Key(event.clone())),
                    window,
                    cx,
                );
                return self.options.key.borrow().clone();
            }
            _ => match arrow_step(
                key,
                event.keystroke.modifiers,
                crate::platform::is_apple(cx),
            )? {
                Step::First => ListMove::First,
                Step::Last => ListMove::Last,
                Step::Next => ListMove::By(1),
                Step::Previous => ListMove::By(-1),
            },
        };
        window.prevent_default();
        self.r#move(movement, Some(InputEvent::Key(event.clone())), window, cx);
        self.placed = None;
        self.options.key.borrow().clone()
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;
    use gpui::{IntoElement, Keystroke, Render, TestAppContext, div};
    use std::cell::Cell;

    struct Host;
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn key(text: &'static str) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: Keystroke::parse(text).unwrap(),
            is_held: false,
            prefer_character_input: false,
        }
    }

    #[gpui::test]
    fn list_end_fires_on_last_enabled_data_row(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let ends = Rc::new(Cell::new(0));
            let end = ends.clone();
            let data: ListData = vec![
                ListItem::new("a", "A").into(),
                ListItem::new("b", "B").into(),
                ListItem::new("c", "C").disabled(true).into(),
            ]
            .into();
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    items: Some(Rc::new(move || data.clone())),
                    on_end: Some(Rc::new(move || end.set(end.get() + 1))),
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                assert_eq!(list.keydown(&key("down"), window, cx).as_deref(), Some("a"));
                assert_eq!(ends.get(), 0);
                list.r#move(ListMove::Last, None, window, cx);
                assert_eq!(list.active_id().as_deref(), Some("p-option-b"));
                assert_eq!(ends.get(), 1);
            });
        });
    }

    #[gpui::test]
    fn listbox_can_focus_disabled_options_without_choosing_them(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let key = Rc::new(RefCell::new(None));
            let data: ListData = [("apple", false), ("cherry", true), ("éclair", false)]
                .into_iter()
                .map(|(key, disabled)| ListItem::new(key, key).disabled(disabled).into())
                .collect();
            let list = create_filtered_listbox(
                "include-disabled".into(),
                ListboxBehaviorOptions {
                    key: key.clone(),
                    items: Some(Rc::new(move || data.clone())),
                    ..Default::default()
                },
                ListControlOptions::default(),
                false,
                cx,
            );
            list.update(cx, |list, cx| {
                for (direction, expected) in [
                    (ListMove::By(1), "apple"),
                    (ListMove::Last, "éclair"),
                    (ListMove::By(1), "apple"),
                    (ListMove::By(-1), "éclair"),
                    (ListMove::By(-1), "cherry"),
                ] {
                    list.r#move(direction, None, window, cx);
                    assert_eq!(key.borrow().as_deref(), Some(expected));
                }
                assert!(list.visible_rows()[1].disabled);
            });
        });
    }

    #[gpui::test]
    fn steps_from_disabled_rows_count_from_their_visible_position(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let key = Rc::new(RefCell::new(None));
            let data: ListData = [
                ("a", true),
                ("b", false),
                ("c", true),
                ("d", false),
                ("e", true),
            ]
            .into_iter()
            .map(|(key, disabled)| ListItem::new(key, key).disabled(disabled).into())
            .collect();
            let list = create_listbox(
                "disabled-steps",
                ListboxBehaviorOptions {
                    key: key.clone(),
                    items: Some(Rc::new(move || data.clone())),
                    r#loop: Some(Rc::new(|| false)),
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                for (from, distance, expected) in [
                    ("c", -1, "b"),
                    ("c", 1, "d"),
                    ("a", -1, "a"),
                    ("e", 1, "e"),
                    ("e", 10, "e"),
                ] {
                    key.replace(Some(from.into()));
                    list.r#move(ListMove::By(distance), None, window, cx);
                    assert_eq!(key.borrow().as_deref(), Some(expected));
                }
            });
        });
    }

    #[gpui::test]
    fn navigation_has_no_destination_when_every_row_is_disabled(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let key = Rc::new(RefCell::new(None));
            let data: ListData = ["a", "b"]
                .into_iter()
                .map(|key| ListItem::new(key, key).disabled(true).into())
                .collect();
            let list = create_listbox(
                "all-disabled",
                ListboxBehaviorOptions {
                    key: key.clone(),
                    items: Some(Rc::new(move || data.clone())),
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                for direction in [
                    ListMove::First,
                    ListMove::Last,
                    ListMove::By(-1),
                    ListMove::By(10),
                ] {
                    list.r#move(direction, None, window, cx);
                    assert!(key.borrow().is_none());
                }
            });
        });
    }

    #[gpui::test]
    fn list_page_keys_start_at_an_enabled_edge_then_step_by_ten(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let data: ListData = (0..16)
                .map(|i| {
                    ListItem::new(i.to_string(), i.to_string())
                        .disabled(matches!(i, 0 | 5 | 15))
                        .into()
                })
                .collect();
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    items: Some(Rc::new(move || data.clone())),
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                for (press, first, next) in [("pagedown", "1", "12"), ("pageup", "14", "3")] {
                    list.highlight(None, None, window, cx);
                    assert_eq!(
                        list.keydown(&key(press), window, cx).as_deref(),
                        Some(first)
                    );
                    assert_eq!(list.keydown(&key(press), window, cx).as_deref(), Some(next));
                }
            });
        });
    }

    #[gpui::test]
    fn list_late_binding_focuses_only_the_current_real_highlight(cx: &mut TestAppContext) {
        for mode in [ListFocus::Real, ListFocus::Virtual] {
            let (_, visual) = cx.add_window_view(|_, _| Host);
            let (list, root, apple, pear) = visual.update(|window, cx| {
                let data: ListData = vec!["apple".into(), "pear".into()].into();
                let list = create_listbox(
                    "p",
                    ListboxBehaviorOptions {
                        items: Some(Rc::new(move || data.clone())),
                        focus: mode,
                        ..Default::default()
                    },
                    cx,
                );
                let root = cx.focus_handle();
                let apple = cx.focus_handle();
                let pear = cx.focus_handle();
                root.focus(window, cx);
                list.update(cx, |list, cx| {
                    list.connect(root.clone(), ScrollHandle::new());
                    list.keydown(&key("down"), window, cx);
                    list.bind(
                        ListboxOption {
                            key: "apple".into(),
                            props: ListItem::new("apple", "Apple"),
                        },
                        apple.clone(),
                        window,
                        cx,
                    );
                    list.keydown(&key("down"), window, cx);
                });
                (list, root, apple, pear)
            });
            visual.run_until_parked();
            visual.update(|window, cx| {
                assert!(root.is_focused(window));
                assert!(!apple.is_focused(window));
                list.update(cx, |list, cx| {
                    list.bind(
                        ListboxOption {
                            key: "pear".into(),
                            props: ListItem::new("pear", "Pear"),
                        },
                        pear.clone(),
                        window,
                        cx,
                    );
                });
            });
            visual.run_until_parked();
            visual.update(|window, _| {
                assert_eq!(pear.is_focused(window), mode == ListFocus::Real);
                assert_eq!(root.is_focused(window), mode == ListFocus::Virtual);
            });
        }
    }

    #[gpui::test]
    fn list_navigation_reuses_ranked_data_until_inputs_change(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let calls = Rc::new(Cell::new(0));
            let counted = calls.clone();
            let filter = Rc::new(RefCell::new(ListFilter::Rank(Rc::new(move |_, _| {
                counted.set(counted.get() + 1);
                1.
            }))));
            let data = Rc::new(RefCell::new(ListData::from(vec![
                "apple".into(),
                "pear".into(),
            ])));
            let query = Rc::new(RefCell::new(SharedString::from("a")));
            let (source, search, rank) = (data.clone(), query.clone(), filter.clone());
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    items: Some(Rc::new(move || source.borrow().clone())),
                    query: Some(Rc::new(move || search.borrow().clone())),
                    filter: Some(Rc::new(move || rank.borrow().clone())),
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                list.keydown(&key("down"), window, cx);
                assert_eq!(calls.get(), 2);
                list.keydown(&key("down"), window, cx);
                assert_eq!(list.items().len(), 2);
                assert_eq!(calls.get(), 2);
                query.replace("p".into());
                assert_eq!(list.count(), 2);
                assert_eq!(calls.get(), 4);
                data.replace(vec!["pine".into()].into());
                assert_eq!(list.count(), 1);
                assert_eq!(calls.get(), 5);
                filter.replace(ListFilter::Rank(Rc::new(|_, _| 0.)));
                assert_eq!(list.count(), 0);
            });
        });
    }

    #[test]
    fn native_prefix_filter_skips_pinned_leading_spaces() {
        let data = vec![
            ListItem::new("a", "  Äpple").into(),
            ListItem::new("b", "Pear").into(),
        ]
        .into();
        let filtered = ListFilter::StartsWith.filter(&data, "  äp  ");
        assert!(matches!(
            &*filtered,
            [ListEntry::Item(item)] if item.label == "  Äpple"
        ));
    }

    #[gpui::test]
    fn list_behavior_moves_and_filters_ten_thousand_items(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let data: ListData = (0..10_000)
                .map(|i| ListItem::new(format!("item-{i}"), format!("Item {i}")).into())
                .collect();
            let query = Rc::new(RefCell::new(SharedString::default()));
            let search = query.clone();
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    items: Some(Rc::new(move || data.clone())),
                    query: Some(Rc::new(move || search.borrow().clone())),
                    focus: ListFocus::Virtual,
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                assert_eq!(list.count(), 10_000);
                let start = web_time::Instant::now();
                for _ in 0..100 {
                    list.r#move(ListMove::By(1), None, window, cx);
                }
                let motion = start.elapsed() / 100;
                assert_eq!(list.active_id().as_deref(), Some("p-option-item-99"));
                query.replace("99".into());
                let start = web_time::Instant::now();
                assert_eq!(list.count(), 280);
                let filter = start.elapsed();
                assert!(motion < Duration::from_millis(4), "{motion:?}");
                assert!(filter < Duration::from_millis(50), "{filter:?}");
            });
        });
    }

    #[gpui::test]
    fn listbox_virtual_focus_and_late_matches(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let query = Rc::new(RefCell::new(SharedString::default()));
            let read = query.clone();
            let ends = Rc::new(Cell::new(0));
            let end = ends.clone();
            let history = Rc::new(RefCell::new(Vec::new()));
            let log = history.clone();
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    query: Some(Rc::new(move || read.borrow().clone())),
                    focus: ListFocus::Virtual,
                    on_highlight: Some(Rc::new(move |key, details| {
                        log.borrow_mut()
                            .push((key.map(str::to_owned), details.index))
                    })),
                    on_end: Some(Rc::new(move || end.set(end.get() + 1))),
                    ..Default::default()
                },
                cx,
            );
            let input = cx.focus_handle();
            input.focus(window, cx);
            list.update(cx, |list, cx| {
                let option = |name: &'static str| ListboxOption {
                    key: name.into(),
                    props: ListItem::new(name, name).disabled(name == "cherry"),
                };
                assert!(list.attrs(&option("cherry")).disabled);
                assert_eq!(list.active_id(), None);
                for name in ["apple", "banana", "cherry", "date"] {
                    list.bind(option(name), cx.focus_handle(), window, cx);
                }
                for (press, expected) in [
                    ("down", "apple"),
                    ("down", "banana"),
                    ("down", "date"),
                    ("down", "apple"),
                ] {
                    assert_eq!(
                        list.keydown(&key(press), window, cx).as_deref(),
                        Some(expected)
                    );
                }
                assert_eq!(ends.get(), 1);
                assert_eq!(history.borrow()[2].1, Some(3));
                assert_eq!(list.active_id().as_deref(), Some("p-option-apple"));
                assert!(input.is_focused(window));
                assert_eq!(list.keydown(&key("home"), window, cx), None);
                query.replace("ban".into());
                list.refresh(window, cx);
                assert_eq!(list.count(), 1);
                assert_eq!(history.borrow().last(), Some(&(None, None)));
                query.replace("fig".into());
                list.r#move(ListMove::First, None, window, cx);
                assert_eq!(list.active_id(), None);
                list.bind(option("fig"), cx.focus_handle(), window, cx);
                assert_eq!(list.active_id().as_deref(), Some("p-option-fig"));
                list.unbind("fig", window, cx);
                assert_eq!(list.active_id(), None);
            });
        });
    }

    #[gpui::test]
    fn real_list_focus_steps_types_and_returns_on_unmount(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| Host);
        visual.update(|window, cx| {
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    r#loop: Some(Rc::new(|| false)),
                    ..Default::default()
                },
                cx,
            );
            let root = cx.focus_handle();
            let apple = cx.focus_handle();
            let banana = cx.focus_handle();
            list.update(cx, |list, cx| {
                list.connect(root.clone(), ScrollHandle::new());
                for (name, focus) in [("apple", apple.clone()), ("banana", banana.clone())] {
                    list.bind(
                        ListboxOption {
                            key: name.into(),
                            props: ListItem::new(name, name),
                        },
                        focus,
                        window,
                        cx,
                    );
                }
                for (press, focus) in [
                    ("end", &banana),
                    ("down", &banana),
                    ("home", &apple),
                    ("b", &banana),
                ] {
                    list.keydown(&key(press), window, cx);
                    assert!(focus.is_focused(window), "{press}");
                }
                list.unbind("banana", window, cx);
                assert!(root.is_focused(window));
            });
        });
    }

    #[test]
    fn keywords_match_and_custom_filter_uses_its_own_query() {
        let mut item = ListItem::new("station", "Zürich");
        item.keywords.push("Gare".into());
        assert_eq!(ListFilter::Contains.scorer("uri")(&item), 1.);
        assert_eq!(ListFilter::StartsWith.scorer("ZUR")(&item), 1.);
        assert_eq!(ListFilter::StartsWith.scorer("gar")(&item), 1.);
        assert_eq!(ListFilter::Off.scorer("unrelated")(&item), 1.);
        let custom = ListFilter::Custom(Rc::new(|_, query| query == "CaseSensitive"));
        assert_eq!(custom.scorer("casesensitive")(&item), 0.);
        assert_eq!(custom.scorer("CaseSensitive")(&item), 1.);
    }

    #[test]
    fn listbox_ranks_groups_and_collapses_separators() {
        let data: ListData = vec![
            "Apple".into(),
            ListEntry::Separator,
            ListEntry::Group {
                label: "Berries".into(),
                items: vec![
                    ListItem::new("b", "Blueberry"),
                    ListItem::new("r", "Raspberry"),
                ],
            },
        ]
        .into();
        let rank = ListFilter::Rank(Rc::new(|item, q| {
            let text = item.label.to_lowercase();
            if text.starts_with(q) {
                2.
            } else {
                f64::from(text.contains(q))
            }
        }));
        assert!(Rc::ptr_eq(&rank.filter(&data, ""), &data));
        let filtered = rank.filter(&data, "r");
        assert_eq!(filtered.len(), 1);
        let rows = flatten_data(&filtered, Value::default_key);
        assert_eq!(rows[0].label, "Raspberry");
        assert_eq!(rows[1].label, "Blueberry");
        assert_eq!(rows[0].group.as_deref(), Some("group-0"));
        let mut item = ListItem::new("pro", "Pro");
        item.keywords.push("Équipe".into());
        assert_eq!(ListFilter::StartsWith.scorer("equ")(&item), 1.);
    }

    #[test]
    fn list_reveal_respects_padding_and_both_scroll_limits() {
        let show = |scroll, start, padding| {
            reveal_in_list(
                px(scroll),
                px(100.),
                px(start)..px(start + 20.),
                px(padding),
                px(300.),
            )
        };
        assert_eq!(show(0., 100., 32.), px(52.));
        assert_eq!(show(200., 160., 32.), px(128.));
        assert_eq!(show(0., 40., 32.), px(0.));
        assert_eq!(show(50., 0., 32.), px(0.));
        assert_eq!(show(0., 380., 32.), px(300.));
        assert_eq!(show(0., 100., 0.), px(20.));
        assert_eq!(show(200., 160., 0.), px(160.));
    }

    #[test]
    fn list_drops_unmounted_rows_even_without_a_filter() {
        let listing = Listing::default();
        let data = ["a", "b"].map(|key| ListEntry::Item(ListItem::new(key, key)));
        listing.open();
        for row in flatten_data(&data, Value::default_key) {
            listing.join(row);
        }
        listing.begin_frame();
        assert_eq!(listing.rows().len(), 2);
        listing.open();
        listing.begin_frame();
        assert!(listing.rows().is_empty());
    }

    #[test]
    fn list_value_callbacks_are_local_to_the_root() {
        let value = Value::from("name");
        let defaults = ListControlOptions::default();
        let custom = ListControlOptions {
            item_to_value: Some(Rc::new(|_| "key".into())),
            item_to_label: Some(Rc::new(|_| "explicit".into())),
            is_item_equal_to_value: Some(Rc::new(|item, selected| {
                item.get::<SharedString>() == selected.get::<SharedString>()
            })),
        };
        assert_eq!(defaults.to_key(&value), "name");
        assert_eq!(custom.to_key(&value), "key");
        assert_eq!(custom.to_key(&Value::from(None::<String>)), "");
        assert_eq!(custom.to_key(&Value::from("")), "key");
        assert_eq!(custom.fallback(&value), "name");
        assert_eq!(
            custom
                .label(&value, || panic!("explicit label wins"))
                .unwrap(),
            "explicit"
        );
        assert_eq!(
            defaults.label(&value, || Some("rendered".into())).unwrap(),
            "rendered"
        );
        assert!(!custom.selected(&["other".into()], &value));
        assert!(defaults.selected(&["name".into()], &value));
        assert_eq!(select_all_key(Some("g")), "\0select-all:g");
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod native_tests {
    use super::*;
    use gpui::{
        InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled,
        TestAppContext, div, point, px,
    };
    use std::cell::Cell;

    #[gpui::test]
    fn option_attributes_are_available_before_native_binding(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    focus: ListFocus::Virtual,
                    ..Default::default()
                },
                cx,
            );
            let list = list.read(cx);
            let attrs = list.attrs(&ListboxOption {
                key: "apple".into(),
                props: ListItem::new("apple", "Apple").disabled(true),
            });
            assert_eq!(attrs.role, Some(gpui::accesskit::Role::ListBoxOption));
            assert_eq!(attrs.label.as_deref(), Some("Apple"));
            assert!(attrs.disabled);
            assert!(!attrs.active_descendant);
            assert_eq!(list.active_id(), None);
        });
    }

    struct Scroller(ScrollHandle);
    impl Render for Scroller {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("list")
                .w(px(100.))
                .h(px(40.))
                .overflow_y_scroll()
                .track_scroll(&self.0)
                .children(
                    ["alder", "beech", "cedar", "elm", "fir"]
                        .map(|name| div().h(px(24.)).child(name)),
                )
        }
    }

    #[gpui::test]
    fn pointer_highlight_leaves_the_measured_viewport_where_it_scrolled(cx: &mut TestAppContext) {
        let scroll = ScrollHandle::new();
        let (_, visual) = cx.add_window_view(|_, _| Scroller(scroll.clone()));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        let list = visual.update(|window, cx| {
            let list = create_listbox(
                "p",
                ListboxBehaviorOptions {
                    focus: ListFocus::Virtual,
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                list.connect(cx.focus_handle(), scroll.clone());
                for name in ["alder", "beech", "cedar", "elm", "fir"] {
                    list.bind(
                        ListboxOption {
                            key: name.into(),
                            props: ListItem::new(name, name),
                        },
                        cx.focus_handle(),
                        window,
                        cx,
                    );
                }
                list.highlight(
                    Some("elm".into()),
                    Some(InputEvent::MouseMove(gpui::MouseMoveEvent::default())),
                    window,
                    cx,
                );
            });
            list
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(scroll.offset().y, px(0.));
        list.read_with(visual, |list, _| {
            assert_eq!(list.active_id().as_deref(), Some("p-option-elm"))
        });
        visual.update(|window, cx| {
            list.update(cx, |list, cx| {
                list.highlight(Some("fir".into()), None, window, cx)
            })
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(scroll.offset().y < point(px(0.), px(0.)).y);
    }

    #[gpui::test]
    fn filtered_list_reveals_the_highlight_at_its_new_layout_index(cx: &mut TestAppContext) {
        struct FilteredViewport {
            list: Entity<ListboxBehavior>,
            scroll: ScrollHandle,
            _watch: Subscription,
        }
        impl Render for FilteredViewport {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let list = self.list.read(cx);
                div()
                    .id("filtered-viewport")
                    .w(px(200.))
                    .h(px(100.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(
                        list.visible_rows()
                            .iter()
                            .map(|row| div().h(px(20.)).flex_none().child(row.label.clone())),
                    )
            }
        }
        let query = Rc::new(RefCell::new(SharedString::default()));
        let search = query.clone();
        let scroll = ScrollHandle::new();
        let (host, visual) = cx.add_window_view(|_, cx| {
            let data: ListData = (0..40)
                .map(|index| {
                    let kind = if index < 30 { "Page" } else { "Chart" };
                    ListItem::new(format!("{kind} {index}"), format!("{kind} {index}")).into()
                })
                .collect();
            let list = create_listbox(
                "results",
                ListboxBehaviorOptions {
                    focus: ListFocus::Virtual,
                    items: Some(Rc::new(move || data.clone())),
                    query: Some(Rc::new(move || search.borrow().clone())),
                    ..Default::default()
                },
                cx,
            );
            list.update(cx, |list, cx| {
                list.connect(cx.focus_handle(), scroll.clone())
            });
            let watch = cx.observe(&list, |_, _, cx| cx.notify());
            FilteredViewport {
                list,
                scroll: scroll.clone(),
                _watch: watch,
            }
        });
        crate::testing::settle(visual);
        let list = host.read_with(visual, |host, _| host.list.clone());
        visual.update(|window, cx| {
            list.update(cx, |list, cx| {
                list.highlight(Some("Chart 30".into()), None, window, cx);
            });
        });
        crate::testing::settle(visual);
        assert!(scroll.offset().y < px(-100.));
        query.replace("chart".into());
        visual.update(|window, cx| {
            list.update(cx, |list, cx| {
                list.r#move(ListMove::First, None, window, cx)
            });
        });
        crate::testing::settle(visual);
        list.read_with(visual, |list, _| {
            assert_eq!(list.count(), 10);
            assert_eq!(
                list.active_id().as_deref(),
                Some("results-option-Chart%2030")
            );
        });
        assert_eq!(scroll.offset().y, px(0.));
    }

    #[gpui::test]
    fn recording_one_virtual_measurement_does_not_read_every_row_key(cx: &mut TestAppContext) {
        let calls = Rc::new(Cell::new(0));
        let read = calls.clone();
        let list = cx.update(|cx| {
            crate::lists::create_virtualizer(
                crate::lists::VirtualizerOptions {
                    count: Box::new(|| 256),
                    estimate: Box::new(|_| 20.0),
                    key: Some(Box::new(move |index| {
                        read.set(read.get() + 1);
                        index.to_string().into()
                    })),
                    ..Default::default()
                },
                |_, _, _| div().into_any_element(),
                cx,
            )
        });
        assert_eq!(calls.get(), 256);
        list.update(cx, |list, cx| {
            list.measure(3, &"3".into(), 25., cx);
            assert_eq!(list.size(), 5125.);
        });
        assert_eq!(calls.get(), 256);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod keyboard_tests {
    use super::*;
    use crate::platform::{ShortcutPlatform, set_platform};
    use gpui::{IntoElement, Keystroke, Render, TestAppContext, div};

    #[test]
    fn emacs_arrows_map_only_on_macos_with_control_alone() {
        for (key, step) in [("p", Step::Previous), ("n", Step::Next)] {
            let control = Modifiers {
                control: true,
                ..Default::default()
            };
            assert_eq!(arrow_step(key, control, true), Some(step));
            assert_eq!(arrow_step(key, control, false), None);
            for modified in [
                Modifiers::default(),
                Modifiers {
                    shift: true,
                    ..control
                },
                Modifiers {
                    alt: true,
                    ..control
                },
                Modifiers {
                    platform: true,
                    ..control
                },
                Modifiers {
                    function: true,
                    ..control
                },
            ] {
                assert_eq!(arrow_step(key, modified, true), None);
            }
        }
    }

    #[test]
    fn command_arrows_step_to_list_edges() {
        let modifiers = Modifiers {
            platform: true,
            ..Default::default()
        };
        assert_eq!(arrow_step("down", modifiers, true), Some(Step::Last));
        assert_eq!(arrow_step("up", modifiers, true), Some(Step::First));
    }

    #[test]
    fn home_end_and_enter_are_not_shared_arrow_steps() {
        for key in ["home", "end", "enter"] {
            assert_eq!(arrow_step(key, Modifiers::default(), true), None);
        }
    }

    struct BlankListHost;
    impl Render for BlankListHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[gpui::test]
    fn apple_control_keys_move_the_shared_list_in_both_focus_modes(cx: &mut TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| BlankListHost);
        visual.update(|window, cx| {
            let event = |key: &'static str| KeyDownEvent {
                keystroke: Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            };
            for focus in [ListFocus::Real, ListFocus::Virtual] {
                let list = create_listbox(
                    "fruit",
                    ListboxBehaviorOptions {
                        focus,
                        ..Default::default()
                    },
                    cx,
                );
                list.update(cx, |list, cx| {
                    for name in ["apple", "banana", "cherry", "date"] {
                        list.bind(
                            ListboxOption {
                                key: name.into(),
                                props: ListItem::new(name, name),
                            },
                            cx.focus_handle(),
                            window,
                            cx,
                        );
                    }
                    set_platform(cx, ShortcutPlatform::Other);
                    assert_eq!(list.keydown(&event("ctrl-n"), window, cx), None);
                    assert_eq!(list.active_id(), None);
                    set_platform(cx, ShortcutPlatform::Apple);
                    for (key, expected) in [
                        ("ctrl-n", "apple"),
                        ("ctrl-n", "banana"),
                        ("ctrl-p", "apple"),
                    ] {
                        assert_eq!(
                            list.keydown(&event(key), window, cx).as_deref(),
                            Some(expected)
                        );
                    }
                    for (key, expected) in [("down", "date"), ("up", "apple")] {
                        let mut command = event(key);
                        command.keystroke.modifiers.platform = true;
                        assert_eq!(
                            list.keydown(&command, window, cx).as_deref(),
                            Some(expected)
                        );
                    }
                });
            }
        });
    }
}
