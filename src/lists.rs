//! Options and selection from `packages/core/src/foundation/lists`.
//! Use `ListItem::new("fr", "France")` for a labelled value.
//! GPUI erases the type of a child element. Values retain their concrete
//! payload and the root supplies the callbacks used by every mounted part.

/// How a list moves to a requested row or to its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBehavior {
    /// Use the viewport preference, falling back to immediate scrolling.
    #[default]
    Auto,
    /// Move immediately, even when the viewport uses smooth scrolling.
    Instant,
    /// Animate unless the user prefers reduced motion.
    Smooth,
}

pub(crate) mod group_labels;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod icon_tests;
pub(crate) mod icons;
mod inline_edit;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod name_tests;
mod scroll_picker;
mod stick_to_bottom;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod touch_tests;
mod virtualizer;
pub use crate::scroll::ScrollAxis;
pub use inline_edit::*;
pub use scroll_picker::*;
pub use stick_to_bottom::*;
pub use virtualizer::*;
mod async_options;
mod tree_checked;
mod tree_collection;
use crate::kernel::{InputEvent, ItemKey};
use crate::navigation::Item;
use crate::text::Typeahead;
pub use async_options::*;
use gpui::{Modifiers, Pixels, SharedString, px};
use std::{any::Any, cell::RefCell, collections::HashMap, rc::Rc, time::Duration};
pub use tree_checked::*;
pub use tree_collection::*;

/// An option's original payload, retained across GPUI's erased part boundary.
#[derive(Clone)]
pub struct Value {
    value: Rc<dyn Any>,
    text: Option<SharedString>,
    default_key: fn(&dyn Any) -> SharedString,
    restored_key: bool,
    null_item: bool,
}

impl Value {
    /// Borrow the original payload as its concrete type.
    #[must_use]
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.value
            .downcast_ref()
            .or_else(|| (self.text.as_ref()? as &dyn Any).downcast_ref())
    }

    pub(crate) fn restored(key: SharedString) -> Self {
        let mut value = Self::from(key);
        value.restored_key = true;
        value
    }

    pub(crate) fn is_restored_key(&self) -> bool {
        self.restored_key
    }

    fn default_key(&self) -> SharedString {
        (self.default_key)(self.value.as_ref())
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.restored_key == other.restored_key
            && (Rc::ptr_eq(&self.value, &other.value)
                || self
                    .get::<SharedString>()
                    .is_some_and(|s| Some(s) == other.get::<SharedString>()))
    }
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.default_key().fmt(f)
    }
}

impl<T: ItemKey + 'static> From<T> for Value {
    fn from(value: T) -> Self {
        let any = &value as &dyn Any;
        // Preserve the original type for typed callbacks. Select's default
        // SharedString root also accepts string literals and owned strings.
        let text = any
            .downcast_ref::<&'static str>()
            .map(|text| SharedString::new_static(text))
            .or_else(|| any.downcast_ref::<String>().map(SharedString::new));
        Self {
            text,
            null_item: value.is_null_item(),
            value: Rc::new(value),
            restored_key: false,
            default_key: |item| {
                item.downcast_ref::<T>()
                    .expect("stored item type")
                    .item_key()
            },
        }
    }
}

type ItemText = Rc<dyn Fn(&Value) -> SharedString>;
type ItemEquality = Rc<dyn Fn(&Value, &Value) -> bool>;

/// The root owns these functions. Keys are derived when reading a row,
/// including when the same data is reused in a different control.
#[derive(Clone, Default)]
pub(crate) struct ListControlOptions {
    pub item_to_value: Option<ItemText>,
    pub item_to_label: Option<ItemText>,
    pub is_item_equal_to_value: Option<ItemEquality>,
}

impl ListControlOptions {
    pub(crate) fn to_key(&self, value: &Value) -> SharedString {
        if value.null_item || value.is_restored_key() {
            return value.default_key();
        }
        self.item_to_value
            .as_ref()
            .map_or_else(|| value.default_key(), |key| key(value))
    }
    pub(crate) fn equal(&self, item: &Value, value: &Value) -> bool {
        if item.is_restored_key() || value.is_restored_key() {
            return self.to_key(item) == self.to_key(value);
        }
        self.is_item_equal_to_value.as_ref().map_or_else(
            || self.to_key(item) == self.to_key(value),
            |equal| equal(item, value),
        )
    }
    pub(crate) fn selected(&self, values: &[Value], item: &Value) -> bool {
        values.iter().any(|value| self.equal(item, value))
    }
    pub(crate) fn label(
        &self,
        value: &Value,
        rendered: impl FnOnce() -> Option<SharedString>,
    ) -> Option<SharedString> {
        if value.is_restored_key() {
            return rendered();
        }
        self.item_to_label
            .as_ref()
            .map(|label| label(value))
            .or_else(rendered)
    }
    pub(crate) fn fallback(&self, value: &Value) -> SharedString {
        value
            .get::<SharedString>()
            .cloned()
            .unwrap_or_else(|| self.to_key(value))
    }
}

pub(crate) const SELECT_ALL: &str = "\0select-all";
/// The reserved key for a global or grouped select-all option.
#[must_use]
#[doc(alias = "selectAllKey")]
pub fn select_all_key(group: Option<&str>) -> SharedString {
    group.map_or_else(
        || SELECT_ALL.into(),
        |group| format!("{SELECT_ALL}:{group}").into(),
    )
}

/// One item as data.
#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    /// What the component's value becomes when the item is chosen.
    pub value: Value,
    /// The text it shows and typing finds.
    pub label: SharedString,
    /// Additional words matched by filtering.
    pub keywords: Vec<SharedString>,
    /// Keeps the item from being chosen.
    pub disabled: bool,
}

impl ListItem {
    /// An enabled item.
    pub fn new(value: impl Into<Value>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            keywords: Vec::new(),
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
pub struct Row {
    /// The option key.
    pub key: SharedString,
    /// Original payload.
    pub value: Value,
    /// Text used for matching.
    pub label: SharedString,
    /// Whether navigation skips this row.
    pub disabled: bool,
    /// Group key, when grouped.
    pub group: Option<SharedString>,
    /// Index in the complete data.
    pub index: Option<usize>,
    /// A row that isn't an item, such as select-all. The list never opens on it.
    pub pinned: bool,
}

/// Resolve only the saved slots still waiting for a page of options. A value
/// supplied by an owner, even one with the same key, keeps its own payload.
pub(crate) fn fill_restored(values: &mut [Value], rows: &[Row]) -> bool {
    let mut changed = false;
    for value in values.iter_mut().filter(|v| v.is_restored_key()) {
        let key = value.default_key();
        if let Some(row) = rows
            .iter()
            .find(|row| row.key == key && !row.disabled && !row.pinned)
        {
            *value = row.value.clone();
            changed = true;
        }
    }
    changed
}

/// Expand data in display order, skipping separators.
#[must_use]
#[doc(alias = "flattenData")]
pub fn flatten_data(data: &[ListEntry], to_key: impl Fn(&Value) -> SharedString) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |item: &ListItem, group: Option<SharedString>| {
        rows.push(Row {
            key: to_key(&item.value),
            value: item.value.clone(),
            label: item.label.clone(),
            disabled: item.disabled,
            group,
            index: Some(rows.len()),
            pinned: false,
        })
    };
    for (index, entry) in data.iter().enumerate() {
        match entry {
            ListEntry::Item(item) => add(item, None),
            ListEntry::Separator => {}
            ListEntry::Group { items, .. } => {
                let label: SharedString = format!("group-{index}").into();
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
        self.joining.borrow().as_ref().is_some_and(|rows| {
            // Rebuilt object payloads may have a new allocation every frame.
            // A second layout is needed only when the registered rows change.
            let known = self.known.borrow();
            rows.len() != known.len()
                || rows.iter().zip(known.iter()).any(|(a, b)| {
                    a.key != b.key
                        || a.label != b.label
                        || a.disabled != b.disabled
                        || a.group != b.group
                        || a.index != b.index
                        || a.pinned != b.pinned
                })
        })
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
    step_with_disabled(rows, from, step, wrap, true)
}

pub(crate) fn step_with_disabled(
    rows: &[Row],
    from: Option<&str>,
    step: Step,
    wrap: bool,
    skip_disabled: bool,
) -> Option<usize> {
    let enabled = |index: &usize| !skip_disabled || !rows[*index].disabled;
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

pub(crate) fn reveal_scroll_row(scroll: &gpui::ScrollHandle, bounds: gpui::Bounds<Pixels>) {
    let viewport = scroll.bounds();
    let offset = scroll.offset();
    let top = bounds.top() - viewport.top() - offset.y;
    let target = reveal_in_list(
        -offset.y,
        viewport.size.height,
        top..top + bounds.size.height,
        px(0.),
        scroll.max_offset().y,
    );
    scroll.set_offset(gpui::point(offset.x, -target));
}

/// Native scroll positions and layout bounds are both in logical pixels.
/// Return a positive distance from the top, clamped to the list's ends.
pub(crate) fn reveal_in_list(
    scroll: Pixels,
    viewport: Pixels,
    item: std::ops::Range<Pixels>,
    padding: Pixels,
    max_scroll: Pixels,
) -> Pixels {
    let target = if item.start - padding < scroll {
        item.start - padding
    } else if item.end + padding > scroll + viewport {
        item.end + padding - viewport
    } else {
        scroll
    };
    target.clamp(px(0.), max_scroll)
}

mod labels;
pub(crate) use labels::join_labels;

/// What a list says to screen readers: how many items match after typing.
#[derive(Clone, Debug, PartialEq)]
pub enum ListAnnouncement {
    /// Typing paused.
    Results {
        /// How many items match.
        count: usize,
        /// The text they match.
        query: SharedString,
        /// Whether results are still loading.
        loading: bool,
    },
    /// A value was removed.
    Removed {
        /// The label of the value that was removed.
        label: SharedString,
    },
}

/// What a list says by default, in English: "3 results", "No results",
/// "Loading" or "Pear removed".
#[must_use]
pub fn describe_list(change: &ListAnnouncement) -> Option<SharedString> {
    Some(match change {
        ListAnnouncement::Removed { label } => format!("{label} removed").into(),
        ListAnnouncement::Results { loading: true, .. } => "Loading".into(),
        ListAnnouncement::Results { count: 0, .. } => "No results".into(),
        ListAnnouncement::Results { count: 1, .. } => "1 result".into(),
        ListAnnouncement::Results { count, .. } => format!("{count} results").into(),
    })
}

/// A request to open a Select, Combobox or Autocomplete list.
///
/// Use the open reason for the control receiving the request.
///
/// ```compile_fail,E0308
/// use gpui_ui_sdk::{combobox::*, lists::ListOpenOptions};
/// # fn change(window: &mut gpui::Window, cx: &mut gpui::App) {
/// drop(create_combobox_controller().open(ListOpenOptions {
///     reason: Some(ComboboxValueChangeReason::Reset),
///     ..Default::default()
/// }, window, cx));
/// # }
/// ```
#[derive(Debug)]
pub struct ListOpenOptions<Reason> {
    /// Override the default imperative reason.
    pub reason: Option<Reason>,
    /// Input responsible for this request.
    pub event: Option<InputEvent>,
    /// Sending requests an imperative close. Dropping the sender does nothing.
    pub signal: Option<futures_channel::oneshot::Receiver<()>>,
}

impl<Reason> Default for ListOpenOptions<Reason> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
            signal: None,
        }
    }
}

impl<Reason: Into<crate::kernel::ChangeReason>> ListOpenOptions<Reason> {
    pub(crate) fn into_popup(self) -> crate::popups::PopupOpenOptions {
        crate::popups::PopupOpenOptions {
            reason: self.reason.map(Into::into),
            event: self.event,
            signal: self.signal,
            ..Default::default()
        }
    }
}

/// Where the highlight is among the items, for a list that renders only some.
#[derive(Clone, Debug)]
pub struct ListHighlightDetails {
    /// The item's index among the visible items.
    pub index: Option<usize>,
    /// The event that moved it.
    pub event: Option<InputEvent>,
}

mod behavior;
pub use behavior::*;

/// Discriminant for a data group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GroupType {
    /// A group of options.
    #[default]
    Group,
}
/// A labelled group of options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListGroup {
    /// Identifies a group entry.
    pub r#type: GroupType,
    /// Optional group heading.
    pub label: Option<SharedString>,
    /// Options belonging to the group.
    pub items: Vec<ListItem>,
}
impl From<ListGroup> for ListEntry {
    fn from(group: ListGroup) -> Self {
        Self::Group {
            label: group.label.unwrap_or_default(),
            items: group.items,
        }
    }
}
/// Discriminant for a separator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SeparatorType {
    /// A dividing line.
    #[default]
    Separator,
}
/// A separator between options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListSeparator {
    /// Identifies a separator entry.
    pub r#type: SeparatorType,
}
impl From<ListSeparator> for ListEntry {
    fn from(_: ListSeparator) -> Self {
        Self::Separator
    }
}
impl From<&'static str> for ListEntry {
    fn from(text: &'static str) -> Self {
        ListItem::new(text, text).into()
    }
}
/// Direction settings for a decorative item icon.
#[derive(Debug, Clone, Copy, Default)]
pub struct ItemIconProps {
    /// Whether this icon should flip in right-to-left text.
    pub mirror: bool,
}
/// State exposed to an icon renderer.
#[derive(Debug, Clone, Copy, Default)]
pub struct ItemIconState {
    /// Whether the renderer should flip this icon in right-to-left text.
    pub mirror: bool,
}
/// State of the empty results message.
#[derive(Debug, Clone, Default)]
pub struct ListEmptyState {
    /// No matching rows.
    pub empty: bool,
    /// A request is outstanding.
    pub loading: bool,
    /// Current search text.
    pub query: SharedString,
}
/// State of the status part.
#[derive(Debug, Clone, Default)]
pub struct ListStatusState {
    /// Matching items.
    pub count: usize,
    /// A request is outstanding.
    pub loading: bool,
    /// Last load status.
    pub status: AsyncOptionsStatus,
}
/// Highlighted text runs for a search result.
#[derive(Debug, Clone, Default)]
pub struct ListItemTextState {
    /// Any matching run.
    pub matched: bool,
    /// Text runs paired with their match flags.
    pub segments: Vec<(SharedString, bool)>,
}
/// What a select-all option shows.
#[derive(Clone, Debug, PartialEq)]
pub struct ListSelectAllState {
    /// Whether every item it covers is selected.
    pub checked: bool,
    /// Whether only some are.
    pub indeterminate: bool,
    /// Whether it has keyboard focus or is under the pointer.
    pub highlighted: bool,
    /// Whether it covers nothing that can be chosen.
    pub disabled: bool,
}

// Hold the previous list projection while an IME converts a phrase. Android
// keyboards mark ordinary words and Hangul IMEs mark each syllable.
pub(crate) fn defer_marked_text(
    editor: &gpui::Entity<crate::text::TextInput>,
    value: &str,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> bool {
    use gpui::EntityInputHandler as _;
    if cx.platform_info().os == gpui::OperatingSystem::Android {
        return false;
    }
    let Some(marked) = editor.update(cx, |editor, cx| editor.marked_text_range(window, cx)) else {
        return false;
    };
    !value
        .encode_utf16()
        .skip(marked.start)
        .take(marked.len())
        .any(|unit| matches!(unit, 0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af))
}
