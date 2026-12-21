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
    fn score(&self, item: &ListItem, query: &str) -> f64 {
        if query.trim().is_empty() {
            return 1.;
        }
        match self {
            Self::Off => 1.,
            Self::Rank(score) => score(item, query),
            Self::Custom(test) => f64::from(test(item, query)),
            Self::Contains | Self::StartsWith => {
                let needle = crate::text::fold_text(query.trim());
                f64::from(
                    std::iter::once(&item.label)
                        .chain(&item.keywords)
                        .any(|text| {
                            let text = crate::text::fold_text(text);
                            if matches!(self, Self::StartsWith) {
                                text.starts_with(&needle)
                            } else {
                                text.contains(&needle)
                            }
                        }),
                )
            }
        }
    }
    fn filter(&self, data: &ListData, query: &str) -> ListData {
        if query.trim().is_empty() || matches!(self, Self::Off) {
            return data.clone();
        }
        let mut entries = Vec::new();
        let mut separator = false;
        for entry in data.iter() {
            let (score, entry) = match entry {
                ListEntry::Separator => {
                    separator = true;
                    continue;
                }
                ListEntry::Item(item) => (self.score(item, query), entry.clone()),
                ListEntry::Group { label, items } => {
                    let mut kept: Vec<_> = items
                        .iter()
                        .map(|item| (self.score(item, query), item))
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
/// Navigation, filtering and focus shared by list controls.
pub struct ListboxBehavior {
    id: SharedString,
    options: ListboxBehaviorOptions,
    bound: Vec<Bound>,
    placed: Option<ListMove>,
    typeahead: Typeahead,
    started: web_time::Instant,
    viewport: Option<(FocusHandle, ScrollHandle)>,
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
    cx.new(|cx| ListboxBehavior {
        id: id.into(),
        options,
        bound: Vec::new(),
        placed: None,
        typeahead: Typeahead::default(),
        started: cx.background_executor().now(),
        viewport: None,
    })
}
impl ListboxBehavior {
    /// Supply the list's focus fallback and scroll handle.
    pub fn connect(&mut self, focus: FocusHandle, scroll: ScrollHandle) {
        self.viewport = Some((focus, scroll));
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
        if let Some(old) = self
            .bound
            .iter_mut()
            .find(|b| b.option.key == bound.option.key)
        {
            *old = bound;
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
        if focused && let Some((list, _)) = &self.viewport {
            list.focus(window, cx);
        }
        self.refresh(window, cx);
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
            self.options.query.as_ref().map(|q| q()).unwrap_or_default(),
        )
    }
    /// Current filtered data, empty for bound-only lists.
    #[must_use]
    pub fn items(&self) -> ListData {
        let Some(items) = &self.options.items else {
            return Rc::default();
        };
        let (filter, query) = self.filter();
        filter.filter(&items(), &query)
    }
    /// Whether a mounted option belongs in the current results.
    #[must_use]
    pub fn shows(&self, option: &ListboxOption) -> bool {
        if self.options.items.is_some() {
            return true;
        }
        let (filter, query) = self.filter();
        filter.score(&option.props, &query) > 0.
    }
    fn rows(&self) -> Vec<Row> {
        if self.options.items.is_some() {
            return flatten_data(&self.items(), Value::default_key);
        }
        self.bound
            .iter()
            .map(|b| &b.option)
            .filter(|o| self.shows(o))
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
        self.placed = None;
        let rows = self.rows();
        let index = key
            .as_ref()
            .and_then(|key| rows.iter().position(|row| &row.key == key && !row.disabled));
        let key = index.map(|i| rows[i].key.clone());
        if *self.options.key.borrow() == key {
            return;
        }
        self.options.key.replace(key.clone());
        if let Some(key) = &key {
            if self.options.focus == ListFocus::Real
                && let Some(bound) = self.bound.iter().find(|b| &b.option.key == key)
            {
                bound.focus.focus(window, cx);
            }
            if !matches!(
                event,
                Some(
                    InputEvent::MouseMove(_)
                        | InputEvent::MouseDown(_)
                        | InputEvent::MouseUp(_)
                        | InputEvent::Click(_)
                )
            ) && let (Some((_, scroll)), Some(index)) = (&self.viewport, index)
            {
                scroll.scroll_to_item(index);
            }
        }
        if let Some(listener) = &self.options.on_highlight {
            listener(key.as_deref(), ListHighlightDetails { index, event });
        }
        if index.is_some_and(|index| index + 1 == rows.len())
            && let Some(end) = &self.options.on_end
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
        let mut key = self.options.key.borrow().clone();
        let wrap = self.options.r#loop.as_ref().is_none_or(|f| f());
        let (movement, n) = match direction {
            ListMove::First => (Step::First, 1),
            ListMove::Last => (Step::Last, 1),
            ListMove::By(n) => (
                if n < 0 { Step::Previous } else { Step::Next },
                n.unsigned_abs(),
            ),
        };
        for _ in 0..n.min(rows.len().max(1)) {
            key =
                step(&rows, key.as_deref(), movement, wrap && n == 1).map(|i| rows[i].key.clone());
        }
        self.highlight(key, event, window, cx);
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
                self.highlight(
                    Some(rows[found].key.clone()),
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
        assert_eq!(ListFilter::StartsWith.score(&item, "equ"), 1.);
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
    fn list_labels_use_a_conjunction_when_a_limit_is_supplied() {
        let labels = ["Apple", "Banana", "Orange", "Pear"].map(SharedString::from);
        let more = |count| format!("{count} more").into();
        assert_eq!(
            join_labels(&labels[..3], None, more),
            "Apple, Banana, Orange"
        );
        assert_eq!(
            join_labels(&labels, Some(2), more),
            "Apple, Banana, and 2 more"
        );
        assert_eq!(join_labels(&labels[..2], Some(2), more), "Apple and Banana");
        assert_eq!(
            join_labels(&labels[..3], Some(1), |n| format!("+{n}").into()),
            "Apple and +2"
        );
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
