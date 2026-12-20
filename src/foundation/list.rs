//! The list engine behind a select's and a combobox's options: what they are,
//! how keys and typing move through them, and how values compare.

use crate::navigation::Item;
use crate::text::Typeahead;
use gpui::{Modifiers, SharedString};
use std::{any::Any, cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

/// What an item's value can be. Two values with the same key are the same value.
///
/// Upstream takes any value and the functions `itemToValue`, `itemToLabel` and
/// `isItemEqualToValue`. Rust can't read a field that a type doesn't declare, so
/// the type says it once here.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be an item's value",
    note = "upstream reads an object value's `value` or `id`, or calls `itemToValue` and `itemToLabel`",
    note = "implement `ItemValue` for `{Self}`: `key` returns that string, and `label` the text"
)]
pub trait ItemValue: Clone + 'static {
    /// The string the value submits as and is identified by.
    fn key(&self) -> SharedString;

    /// The text the value shows when its item isn't rendered, like an async result's.
    fn label(&self) -> Option<SharedString> {
        None
    }
}

impl ItemValue for SharedString {
    fn key(&self) -> SharedString {
        self.clone()
    }
}

macro_rules! number_values {
    ($($number:ty)*) => {
        $(impl ItemValue for $number {
            fn key(&self) -> SharedString {
                self.to_string().into()
            }
        })*
    };
}
number_values!(i32 i64 u32 u64 usize);

/// An item's value of any type.
#[derive(Clone)]
pub struct Value {
    key: SharedString,
    label: Option<SharedString>,
    value: Rc<dyn Any>,
}

impl Value {
    /// The string the value submits as and is identified by.
    #[must_use]
    pub fn key(&self) -> &SharedString {
        &self.key
    }

    /// The text the value's type gives it.
    #[must_use]
    pub fn label(&self) -> Option<&SharedString> {
        self.label.as_ref()
    }

    /// The value as its own type.
    #[must_use]
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.value.downcast_ref()
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", &*self.key)
    }
}

impl<T: ItemValue> From<T> for Value {
    fn from(value: T) -> Self {
        Self {
            key: value.key(),
            label: value.label(),
            value: Rc::new(value),
        }
    }
}

impl From<&'static str> for Value {
    fn from(value: &'static str) -> Self {
        SharedString::new_static(value).into()
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        SharedString::from(value).into()
    }
}

/// One item as data.
#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    /// What the component's value becomes when the item is chosen.
    pub value: Value,
    /// The text it shows and typing finds.
    pub label: SharedString,
    /// Keeps the item from being chosen.
    pub disabled: bool,
}

impl ListItem {
    /// An enabled item.
    pub fn new(value: impl Into<Value>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
        }
    }

    /// Keeps the item from being chosen.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// One entry of a list given as data.
#[derive(Clone, Debug, PartialEq)]
pub enum ListEntry {
    /// An item.
    Item(ListItem),
    /// A line between items.
    Separator,
    /// Items under a label.
    Group {
        /// What names the group.
        label: SharedString,
        /// The items in it.
        items: Vec<ListItem>,
    },
}

impl From<ListItem> for ListEntry {
    fn from(item: ListItem) -> Self {
        Self::Item(item)
    }
}

/// A list given as data.
pub type ListData = Rc<[ListEntry]>;

/// An option that is in the list now, rendered or as data.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub key: SharedString,
    pub value: Value,
    pub label: SharedString,
    pub disabled: bool,
    pub group: Option<SharedString>,
    pub index: Option<usize>,
    /// A row that isn't an item, such as select-all. The list never opens on it.
    pub pinned: bool,
}

pub(crate) fn data_rows(data: &[ListEntry]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |item: &ListItem, group: Option<SharedString>| {
        rows.push(Row {
            key: item.value.key().clone(),
            value: item.value.clone(),
            label: item.label.clone(),
            disabled: item.disabled,
            group,
            index: Some(rows.len()),
            pinned: false,
        })
    };
    for entry in data {
        match entry {
            ListEntry::Item(item) => add(item, None),
            ListEntry::Separator => {}
            ListEntry::Group { label, items } => {
                items.iter().for_each(|item| add(item, Some(label.clone())))
            }
        }
    }
    rows
}

/// The options that rendered, in the order they laid out.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    // `None` while the list hasn't laid out in this frame.
    joining: RefCell<Option<Vec<Row>>>,
    known: RefCell<Vec<Row>>,
    places: RefCell<HashMap<SharedString, usize>>,
}

impl Listing {
    pub(crate) fn begin_frame(&self) {
        if let Some(rows) = self.joining.take() {
            self.known.replace(rows);
        }
    }

    /// Forgets this frame's options, for a frame that left some out.
    pub(crate) fn discard(&self) {
        self.joining.take();
    }

    /// Starts collecting options, as the list lays out.
    pub(crate) fn open(&self) {
        self.joining.replace(Some(Vec::new()));
        self.places.borrow_mut().clear();
    }

    /// Adds an option and returns its place in the list.
    pub(crate) fn join(&self, row: Row) -> usize {
        let mut joining = self.joining.borrow_mut();
        let rows = joining.get_or_insert_default();
        let next = rows.len();
        let place = *self
            .places
            .borrow_mut()
            .entry(row.key.clone())
            .or_insert(next);
        if place == next {
            rows.push(row);
        } else {
            rows[place] = row;
        }
        place
    }

    /// An option's place in the list, if it has joined this frame.
    pub(crate) fn place(&self, key: &str) -> Option<usize> {
        self.places.borrow().get(key).copied()
    }

    /// Gives an option the text of a part inside it.
    pub(crate) fn relabel(&self, key: &str, label: SharedString) {
        if let Some(row) = self
            .joining
            .borrow_mut()
            .iter_mut()
            .flatten()
            .find(|row| row.key == key)
        {
            row.label = label;
        }
    }

    /// An option's text, now or from the last time the list laid out.
    pub(crate) fn label(&self, key: &str) -> Option<SharedString> {
        let find = |rows: &[Row]| {
            let row = rows.iter().find(|row| row.key == key)?;
            (!row.label.is_empty()).then(|| row.label.clone())
        };
        let joining = self.joining.borrow();
        joining
            .as_deref()
            .and_then(find)
            .or_else(|| find(&self.known.borrow()))
    }

    /// How many options the list had when it last finished laying out.
    pub(crate) fn settled_len(&self) -> usize {
        self.known.borrow().len()
    }

    /// The options from when the list last finished laying out.
    pub(crate) fn settled(&self) -> Vec<Row> {
        self.known.borrow().clone()
    }

    /// Whether this frame's options differ from the last frame's.
    pub(crate) fn changed(&self) -> bool {
        self.joining
            .borrow()
            .as_ref()
            .is_some_and(|rows| *rows != *self.known.borrow())
    }

    /// Whether the list laid out in this frame.
    pub(crate) fn is_fresh(&self) -> bool {
        self.joining.borrow().is_some()
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        self.joining
            .borrow()
            .clone()
            .unwrap_or_else(|| self.known.borrow().clone())
    }
}

/// How far a key moves through the options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    First,
    Last,
    Next,
    Previous,
}

/// The option a step lands on. Disabled options are skipped.
pub(crate) fn step(rows: &[Row], from: Option<&str>, step: Step, wrap: bool) -> Option<usize> {
    let enabled = |index: &usize| !rows[*index].disabled;
    let from = from.and_then(|key| rows.iter().position(|row| row.key == key));
    let (first, last) = (
        (0..rows.len()).find(enabled),
        (0..rows.len()).rfind(enabled),
    );
    match (step, from) {
        (Step::First, _) | (Step::Next, None) => first,
        (Step::Last, _) | (Step::Previous, None) => last,
        (Step::Next, Some(from)) => {
            (from + 1..rows.len())
                .find(enabled)
                .or(if wrap { first } else { Some(from) })
        }
        (Step::Previous, Some(from)) => {
            (0..from)
                .rfind(enabled)
                .or(if wrap { last } else { Some(from) })
        }
    }
}

/// The step an arrow key takes, with Control+N and Control+P, and Command with
/// an arrow, on a Mac.
pub(crate) fn arrow_step(key: &str, modifiers: Modifiers, mac: bool) -> Option<Step> {
    let plain = !modifiers.alt && !modifiers.function;
    if mac && plain && !modifiers.shift && modifiers.control && !modifiers.platform {
        return match key {
            "n" => Some(Step::Next),
            "p" => Some(Step::Previous),
            _ => None,
        };
    }
    if modifiers.control || modifiers.alt {
        return None;
    }
    match (key, modifiers.platform) {
        ("down", false) => Some(Step::Next),
        ("up", false) => Some(Step::Previous),
        ("down", true) => Some(Step::Last),
        ("up", true) => Some(Step::First),
        _ => None,
    }
}

/// The option that typing finds next. Space finds nothing unless a search is on.
pub(crate) fn typed(
    typeahead: &mut Typeahead,
    rows: &[Row],
    from: Option<&str>,
    key: char,
    now: Duration,
) -> Option<usize> {
    let items: Vec<Item> = rows
        .iter()
        .map(|row| Item {
            label: row.label.to_string(),
            disabled: row.disabled,
        })
        .collect();
    let from = from.and_then(|key| rows.iter().position(|row| row.key == key));
    typeahead.search_enabled(&items, from, key, now)
}

/// Labels joined for one line: `Apple, Banana, and 2 more` past `max`.
pub(crate) fn join_labels(
    labels: &[SharedString],
    max: Option<usize>,
    more: impl Fn(usize) -> SharedString,
) -> SharedString {
    let Some(max) = max.filter(|max| labels.len() > *max) else {
        return labels
            .iter()
            .map(|label| label.as_ref())
            .collect::<Vec<&str>>()
            .join(", ")
            .into();
    };
    let more = more(labels.len() - max);
    match &labels[..max] {
        [] => more,
        [one] => format!("{one} and {more}").into(),
        shown => {
            let shown = shown
                .iter()
                .map(|label| label.as_ref())
                .collect::<Vec<&str>>();
            format!("{}, and {more}", shown.join(", ")).into()
        }
    }
}
