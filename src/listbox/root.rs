use crate::text::Typeahead;
use crate::{
    field::Around,
    foundation::forms::{Control, FormData, Missing, Validity},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, ChangeSource, Controller,
        EventDetails, Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, Scope,
        SlotDefinition, SlotFactory, create_change, create_controller,
    },
    lists::{
        ListControlOptions, ListData, ListHighlightDetails, Row, Step, Value, arrow_step,
        flatten_data, step, typed,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::prelude::*;
use gpui::{
    App, Bounds, Orientation, Pixels, Role, ScrollHandle, SharedString, StatefulInteractiveElement,
    Window,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    rc::Rc,
};
use web_time::Instant;

/// What caused a change to the listbox selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListboxValueChangeReason {
    /// A press on an option.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Selection followed navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// A native form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Restoration of application state.
    #[doc(alias = "restore")]
    Restore,
    /// An explicit controller request.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Options for a controller write.
pub type ListboxChangeOptions = ChangeOptions<ListboxValueChangeReason>;

/// The value supplied to or returned from a listbox.
#[derive(Clone, Debug, PartialEq)]
pub enum ListboxValue {
    /// A single value, or no selection.
    Single(Option<Value>),
    /// Several values in selection order.
    Multiple(Vec<Value>),
}

impl ListboxValue {
    fn values(&self) -> &[Value] {
        match self {
            Self::Single(value) => value.as_slice(),
            Self::Multiple(values) => values,
        }
    }
}

/// Whether moving the highlight selects an option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListboxActivation {
    /// Selection follows focus.
    Automatic,
    /// Only activation changes the selection.
    Manual,
}

type ValueChange =
    Rc<dyn Fn(&ListboxValue, &mut ChangeDetails<ListboxValueChangeReason, InputEvent>)>;
type KeyCallback = Rc<dyn Fn(&Value) -> SharedString>;
type EqualityCallback = Rc<dyn Fn(&Value, &Value) -> bool>;
type HighlightChange = Rc<dyn Fn(Option<&Value>, ListHighlightDetails)>;

/// Shared options of the listbox, independent from selection mode.
#[derive(Clone)]
pub struct ListboxSharedOptions {
    /// How movement affects selection.
    pub activation: Option<ListboxActivation>,
    /// Whether pressing a selected single option clears the value.
    pub deselectable: bool,
    /// Which arrow keys move between items.
    pub orientation: Orientation,
    /// Whether horizontal navigation follows right-to-left reading order.
    pub rtl: bool,
    /// Whether navigation wraps.
    pub r#loop: bool,
    /// Whether focus remains on the root while navigating.
    #[doc(alias = "virtualFocus")]
    pub virtual_focus: bool,
    /// Whether navigation reveals the highlighted item.
    #[doc(alias = "keepInView")]
    pub keep_in_view: bool,
    /// Items provided as data.
    pub items: Option<ListData>,
    /// Whether the listbox and its items are unavailable.
    pub disabled: bool,
    /// Whether the selection can be changed.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether a selection is required.
    pub required: bool,
    /// Native form submission name.
    pub name: Option<SharedString>,
    /// ID of the native form.
    pub form: Option<SharedString>,
    /// Reads and writes a mounted listbox.
    pub controller: Option<ListboxController>,
    /// Receives highlight changes and the full-list data index when available.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<HighlightChange>,
    /// Enables diagnostics.
    pub debug: bool,
    control: ListControlOptions,
    scroll: Option<ScrollHandle>,
}

impl fmt::Debug for ListboxSharedOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListboxSharedOptions")
            .field("activation", &self.activation)
            .field("orientation", &self.orientation)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl Default for ListboxSharedOptions {
    fn default() -> Self {
        Self {
            activation: None,
            deselectable: false,
            orientation: Orientation::Vertical,
            rtl: false,
            r#loop: true,
            virtual_focus: false,
            keep_in_view: true,
            items: None,
            disabled: false,
            read_only: false,
            required: false,
            name: None,
            form: None,
            controller: None,
            on_highlight: None,
            debug: false,
            control: ListControlOptions::default(),
            scroll: None,
        }
    }
}

impl ListboxSharedOptions {
    /// The callback that derives a key and form value.
    #[must_use]
    #[doc(alias = "itemToValue")]
    pub fn item_to_value(&self) -> Option<&KeyCallback> {
        self.control.item_to_value.as_ref()
    }

    /// The callback that compares an item to a selected value.
    #[must_use]
    #[doc(alias = "isItemEqualToValue")]
    pub fn is_item_equal_to_value(&self) -> Option<&EqualityCallback> {
        self.control.is_item_equal_to_value.as_ref()
    }
}

/// Options applied to the listbox root.
#[derive(Clone, Default)]
pub struct ListboxOptions {
    /// The controlled selection.
    pub value: Option<ListboxValue>,
    /// The initial uncontrolled selection.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<ListboxValue>,
    /// Whether to allow several selected values.
    pub multiple: bool,
    /// Options used by both single and multiple listboxes.
    pub shared: ListboxSharedOptions,
    on_value_change: Option<ValueChange>,
}

impl fmt::Debug for ListboxOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListboxOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("multiple", &self.multiple)
            .field("shared", &self.shared)
            .finish_non_exhaustive()
    }
}

impl std::ops::Deref for ListboxOptions {
    type Target = ListboxSharedOptions;
    fn deref(&self) -> &Self::Target {
        &self.shared
    }
}
impl std::ops::DerefMut for ListboxOptions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.shared
    }
}

impl ListboxOptions {
    /// Controls the key and submitted string of a value.
    #[must_use]
    #[doc(alias = "itemToValue")]
    pub fn item_to_value(mut self, callback: impl Fn(&Value) -> SharedString + 'static) -> Self {
        self.control.item_to_value = Some(Rc::new(callback));
        self
    }

    /// Compares a rendered item with a selected value.
    #[must_use]
    #[doc(alias = "isItemEqualToValue")]
    pub fn is_item_equal_to_value(
        mut self,
        callback: impl Fn(&Value, &Value) -> bool + 'static,
    ) -> Self {
        self.control.is_item_equal_to_value = Some(Rc::new(callback));
        self
    }

    /// Receives a proposed selection and can veto it.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        mut self,
        callback: impl Fn(&ListboxValue, &mut ChangeDetails<ListboxValueChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.on_value_change = Some(Rc::new(callback));
        self
    }

    /// Receives highlight changes with the full-list data index when available.
    #[must_use]
    #[doc(alias = "onHighlight")]
    pub fn on_highlight(
        mut self,
        callback: impl Fn(Option<&Value>, ListHighlightDetails) + 'static,
    ) -> Self {
        self.on_highlight = Some(Rc::new(callback));
        self
    }
}

/// State delivered to the root's render function.
#[derive(Clone, Debug)]
pub struct ListboxState {
    /// The focused root’s data-modality, either "keyboard" or "pointer".
    pub modality: Option<&'static str>,
    /// Whether the list accepts several items.
    pub multiple: bool,
    /// Its navigation axis.
    pub orientation: Orientation,
    /// Whether it is unavailable.
    pub disabled: bool,
    /// Whether it refuses changes while remaining focusable.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the form needs a selection.
    pub required: bool,
    /// Items supplied as data.
    pub items: ListData,
}

/// Selection, current highlight and remembered tab stop for the native listbox.
#[derive(Clone, Debug, PartialEq)]
pub struct ListboxStore {
    group_names: crate::lists::group_labels::Names,
    selection: ListboxValue,
    highlighted: Option<SharedString>,
    stop: Option<SharedString>,
}

// Selection uses caller-defined equality. All rows must recheck it. For
// navigation the keys are already resolved, and a single move may change
// both the highlight and the stop on each affected row.
fn moved_rows(before: &ListboxStore, after: &ListboxStore, notify: &mut dyn FnMut(&str)) -> bool {
    if before.selection != after.selection || before.stop.is_some() != after.stop.is_some() {
        return true;
    }
    let mut keys = [None; 4];
    if before.highlighted != after.highlighted {
        keys[0] = before.highlighted.as_deref();
        keys[1] = after.highlighted.as_deref();
    }
    if before.stop != after.stop {
        keys[2] = before.stop.as_deref();
        keys[3] = after.stop.as_deref();
    }
    for (index, key) in keys.iter().enumerate() {
        if let Some(key) = key
            && !keys[..index].contains(&Some(*key))
        {
            notify(key);
        }
    }
    false
}

/// The unstyled listbox primitive.
#[derive(Debug)]
pub struct ListboxApi {
    context: PrimitiveContext<Self>,
    modality: Cell<Option<&'static str>>,
    owns_keydown: Cell<bool>,
    last_pointer: Cell<Option<gpui::Point<Pixels>>>,
    selection: Change<ListboxStore, (), ListboxValue>,
    initial: RefCell<Option<ListboxValue>>,
    typeahead: RefCell<Typeahead>,
    headings: crate::lists::group_labels::Headings,
    labels: RefCell<std::collections::HashMap<SharedString, SharedString>>,
    started: Instant,
    range: RefCell<Option<Range>>,
    data_rows: RefCell<Option<DataRows>>,
}

struct DataRows {
    data: ListData,
    key: Option<KeyCallback>,
    rows: Rc<[Row]>,
    by_key: HashMap<SharedString, usize>,
}

impl fmt::Debug for DataRows {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataRows")
            .field("count", &self.rows.len())
            .finish_non_exhaustive()
    }
}

struct Range {
    anchor: SharedString,
    base: Vec<SharedString>,
}

impl fmt::Debug for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Range")
            .field("anchor", &self.anchor)
            .finish_non_exhaustive()
    }
}

/// The native listbox primitive definition.
pub type ListboxPrimitive = ListboxApi;

impl crate::lists::group_labels::Grouped for ListboxApi {
    fn headings(&self) -> &crate::lists::group_labels::Headings {
        &self.headings
    }
    fn set_names(&self, names: crate::lists::group_labels::Names) -> bool {
        self.context
            .store()
            .update(vec![()], false, |state| state.group_names = names)
    }
}

impl Primitive for ListboxApi {
    const NAME: &'static str = "listbox";
    type Options = ListboxOptions;
    type State = ListboxStore;
    type Key = ();

    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }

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
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(options: &Self::Options) -> Self::State {
        ListboxStore {
            group_names: Rc::default(),
            highlighted: None,
            stop: None,
            selection: options
                .value
                .clone()
                .or_else(|| options.default_value.clone())
                .unwrap_or_else(|| empty_value(options.multiple)),
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let selection = create_change(
            context.store().clone(),
            (),
            |state| &state.selection,
            |state, value| state.selection = value,
        );
        let options = context.options();
        selection.sync(options.value.clone());
        Self {
            context: context.clone(),
            modality: Cell::default(),
            owns_keydown: Cell::default(),
            last_pointer: Cell::default(),
            selection,
            initial: RefCell::new(options.default_value.clone()),
            typeahead: RefCell::default(),
            labels: RefCell::default(),
            headings: Default::default(),
            started: Instant::now(),
            range: RefCell::default(),
            data_rows: RefCell::default(),
        }
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let options = context.options();
        if let Some(default) = &options.default_value {
            self.initial.replace(Some(default.clone()));
        }
        let previous = self.get_value();
        if self.selection.sync(options.value.clone()).is_none() && self.get_value() != previous {
            self.range.take();
        }
    }
}

fn empty_value(multiple: bool) -> ListboxValue {
    if multiple {
        ListboxValue::Multiple(Vec::new())
    } else {
        ListboxValue::Single(None)
    }
}

impl ListboxApi {
    /// Returns the primitive's native slots.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(ListboxRootPart::slot())
            .slot(ListboxItemPart::slot())
            .slot(ListboxItemIndicatorPart::slot())
            .slot(ListboxItemIconPart::slot())
            .slot(ListboxGroupPart::slot())
            .slot(ListboxGroupLabelPart::slot())
            .slot(ListboxSeparatorPart::slot())
    }

    /// Returns the primitive's option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        let mut schema = crate::kernel::PropSchema::default();
        for key in ["value", "defaultValue", "items", "controller"] {
            schema = schema.with(key, Value);
        }
        for key in ["name", "form", "orientation", "activation"] {
            schema = schema.with(key, String);
        }
        for key in [
            "multiple",
            "loop",
            "virtualFocus",
            "keepInView",
            "deselectable",
            "disabled",
            "readOnly",
            "required",
            "debug",
        ] {
            schema = schema.with(key, Boolean);
        }
        for key in [
            "onValueChange",
            "onHighlight",
            "itemToValue",
            "isItemEqualToValue",
        ] {
            schema = schema.with(key, Callback);
        }
        schema
    }

    /// Reads the current selection.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> ListboxValue {
        self.selection.get()
    }

    /// Proposes a controlled or uncontrolled selection.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: ListboxValue,
        options: ListboxChangeOptions,
        cx: &mut App,
    ) -> bool {
        let accepted = self.request(value, Self::change_details(options), cx);
        if accepted {
            self.range.take();
        }
        accepted
    }

    fn change_details(
        options: ListboxChangeOptions,
    ) -> EventDetails<ListboxValueChangeReason, InputEvent> {
        let reason = options
            .reason
            .unwrap_or(ListboxValueChangeReason::Imperative);
        let kernel_reason = match reason {
            ListboxValueChangeReason::ItemPress => ChangeReason::ItemPress,
            ListboxValueChangeReason::ListNavigation => ChangeReason::ListNavigation,
            ListboxValueChangeReason::Reset => ChangeReason::Reset,
            ListboxValueChangeReason::Restore => ChangeReason::Restore,
            ListboxValueChangeReason::Imperative => ChangeReason::Imperative,
        };
        let source = kernel_reason.source(
            options.event.as_ref().map(InputEvent::source),
            crate::kernel::Cause::default(),
        );
        EventDetails {
            reason,
            source,
            event: options.event,
        }
    }

    fn request(
        &self,
        value: ListboxValue,
        details: EventDetails<ListboxValueChangeReason, InputEvent>,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if details.reason != ListboxValueChangeReason::Reset
            && (options.disabled || options.read_only)
        {
            return false;
        }
        if options.multiple != matches!(value, ListboxValue::Multiple(_)) {
            return false;
        }
        let empty = value.values().is_empty();
        let accepted = self.selection.request(value, details, |value, details| {
            if let Some(callback) = &options.on_value_change {
                callback(value, details);
            }
        });
        if accepted {
            if empty {
                self.range.take();
            }
            self.context.notify(cx);
        }
        accepted
    }

    fn choose(
        &self,
        item: &Value,
        toggle: bool,
        details: EventDetails<ListboxValueChangeReason, InputEvent>,
        cx: &mut App,
    ) {
        let options = self.context.options();
        let current = self.get_value();
        if options.multiple {
            let key = options.control.to_key(item);
            let existing = current
                .values()
                .iter()
                .find(|value| options.control.to_key(value) == key);
            let mut values = if toggle {
                current.values().to_vec()
            } else {
                Vec::new()
            };
            if toggle && existing.is_some() {
                values.retain(|value| options.control.to_key(value) != key);
            } else {
                values.push(existing.unwrap_or(item).clone());
            }
            let proposed = ListboxValue::Multiple(values.clone());
            let accepted = (!toggle && proposed == current) || self.request(proposed, details, cx);
            if accepted && !values.is_empty() {
                self.range.replace(Some(Range {
                    anchor: key,
                    base: values
                        .iter()
                        .map(|value| options.control.to_key(value))
                        .collect(),
                }));
            }
            return;
        }
        let proposed = if options.control.selected(current.values(), item) {
            if !toggle || !options.deselectable {
                return;
            }
            ListboxValue::Single(None)
        } else {
            ListboxValue::Single(Some(item.clone()))
        };
        self.request(proposed, details, cx);
    }

    fn update_highlight(
        &self,
        key: SharedString,
        item: &ListboxItemProps,
        event: Option<InputEvent>,
        cx: &mut App,
    ) {
        if self.context.store().get().highlighted.as_ref() == Some(&key) {
            return;
        }
        self.context.store().update(vec![()], false, |state| {
            state.stop = Some(key.clone());
            state.highlighted = Some(key.clone());
        });
        if let Some(callback) = &self.context.options().on_highlight {
            let row = self.data_row(&key);
            let value = row.as_ref().map_or(&item.value, |row| &row.value);
            callback(
                Some(value),
                ListHighlightDetails {
                    index: row.as_ref().and_then(|row| row.index).or(item.index),
                    event,
                },
            );
        }
        self.context.notify(cx);
    }

    fn tab_stop(&self) -> Option<SharedString> {
        let options = self.context.options();
        if options.disabled {
            return None;
        }
        let handles = self.context.parts().all("item");
        let mut enabled = handles.iter().filter_map(|handle| {
            let props = self
                .context
                .props::<ListboxItemProps>("item", handle.key())?;
            (!self.item_disabled(handle.key(), &props)).then_some((handle.key(), props))
        });
        let previous = self.context.store().get().stop;
        let selected = self.get_value();
        enabled
            .clone()
            .find(|(key, _)| Some(*key) == previous.as_ref())
            .or_else(|| {
                enabled.clone().find(|(key, props)| {
                    options
                        .control
                        .selected(selected.values(), &self.item_value(key, &props.value))
                })
            })
            .or_else(|| enabled.next())
            .map(|(key, _)| key.clone())
    }

    fn set_stop(&self, key: Option<SharedString>) {
        self.context
            .store()
            .update(vec![()], false, |state| state.stop = key);
    }

    fn refresh_tab_stop(&self) {
        if self.context.options().virtual_focus {
            return;
        }
        let key = self.tab_stop();
        for part in self.context.parts().all("item") {
            part.focus()
                .clone()
                .tab_stop(key.as_ref() == Some(part.key()));
        }
        self.set_stop(key);
    }

    fn mounted_rows(&self) -> Vec<Row> {
        let options = self.context.options();
        self.context
            .parts()
            .all("item")
            .iter()
            .filter_map(|handle| {
                let props = self
                    .context
                    .props::<ListboxItemProps>("item", handle.key())?;
                Some(Row {
                    key: handle.key().clone(),
                    value: props.value.clone(),
                    label: props
                        .label
                        .clone()
                        .or_else(|| self.labels.borrow().get(handle.key()).cloned())
                        .unwrap_or_else(|| options.control.fallback(&props.value)),
                    disabled: props.disabled,
                    group: None,
                    index: props.index,
                    pinned: false,
                })
            })
            .collect()
    }

    fn rows(&self) -> Rc<[Row]> {
        let options = self.context.options();
        let Some(data) = options.items.as_ref() else {
            self.data_rows.take();
            return self.mounted_rows().into();
        };
        let same_callback = |a: &Option<KeyCallback>, b: &Option<KeyCallback>| match (a, b) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if let Some(cached) = self.data_rows.borrow().as_ref()
            && Rc::ptr_eq(&cached.data, data)
            && same_callback(&cached.key, &options.control.item_to_value)
        {
            return cached.rows.clone();
        }

        let rows: Rc<[Row]> = flatten_data(data, |value| options.control.to_key(value)).into();
        let mut by_key = HashMap::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            by_key.entry(row.key.clone()).or_insert(index);
        }
        self.data_rows.replace(Some(DataRows {
            data: data.clone(),
            key: options.control.item_to_value.clone(),
            rows: rows.clone(),
            by_key,
        }));
        rows
    }

    fn data_row(&self, key: &str) -> Option<Row> {
        self.context.options().items.as_ref()?;
        let rows = self.rows();
        let data = self.data_rows.borrow();
        let index = *data.as_ref()?.by_key.get(key)?;
        rows.get(index).cloned()
    }

    fn item_value(&self, key: &str, fallback: &Value) -> Value {
        // An authored row can carry only the key while the list owns the
        // original object used by equality and change callbacks.
        self.data_row(key)
            .map_or_else(|| fallback.clone(), |row| row.value)
    }

    fn item_disabled(&self, key: &str, props: &ListboxItemProps) -> bool {
        props.disabled || self.data_row(key).is_some_and(|row| row.disabled)
    }

    fn restore_keys(&self, keys: &[SharedString], cx: &mut App) -> bool {
        let options = self.context.options();
        let mut seen = std::collections::HashSet::new();
        let rows = self.rows();
        let replacements = keys
            .iter()
            .filter(|key| seen.insert((*key).clone()))
            .map(|key| {
                rows.iter()
                    .find(|row| row.key == *key && !row.disabled)
                    .map_or_else(|| Value::restored(key.clone()), |row| row.value.clone())
            });
        let value = if options.multiple {
            ListboxValue::Multiple(replacements.collect())
        } else {
            ListboxValue::Single(replacements.into_iter().next())
        };
        self.request(
            value,
            EventDetails {
                reason: ListboxValueChangeReason::Restore,
                source: ChangeSource::Programmatic,
                event: None,
            },
            cx,
        )
    }

    fn resolve_restored_values(&self, cx: &mut App) {
        let options = self.context.options();
        let mut next = self.get_value();
        if options.value.is_some() || !next.values().iter().any(Value::is_restored_key) {
            return;
        }
        let values = match &mut next {
            ListboxValue::Single(value) => value.as_mut_slice(),
            ListboxValue::Multiple(values) => values.as_mut_slice(),
        };
        if crate::lists::fill_restored(values, &self.rows()) {
            self.context
                .store()
                .update(vec![()], false, |state| state.selection = next);
            self.context.notify(cx);
        }
    }

    /// The instance identifier.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    /// Proposes an empty selection.
    pub fn clear(&self, options: ListboxChangeOptions, cx: &mut App) -> bool {
        self.set_value(empty_value(self.context.options().multiple), options, cx)
    }

    /// Adds every enabled row in a multiple listbox.
    #[doc(alias = "selectAll")]
    pub fn select_all(&self, details: ListboxChangeOptions, cx: &mut App) -> bool {
        // Like a keyboard Select All, this changes the keys without replacing
        // the last choice that anchors a subsequent Shift range.
        self.all_selected()
            .is_some_and(|next| self.request(next, Self::change_details(details), cx))
    }

    fn all_selected(&self) -> Option<ListboxValue> {
        let options = self.context.options();
        if !options.multiple {
            return None;
        }
        let mut values = self.get_value().values().to_vec();
        let count = values.len();
        let mut keys: std::collections::HashSet<_> = values
            .iter()
            .map(|value| options.control.to_key(value))
            .collect();
        for row in self.rows().iter().filter(|row| !row.disabled) {
            if keys.insert(row.key.clone()) {
                values.push(row.value.clone());
            }
        }
        (values.len() > count).then_some(ListboxValue::Multiple(values))
    }

    /// Reads the highlighted value.
    #[must_use]
    #[doc(alias = "getHighlighted")]
    pub fn get_highlighted(&self) -> Option<Value> {
        let key = self.context.store().get().highlighted?;
        self.rows()
            .iter()
            .find(|row| row.key == key)
            .map(|row| row.value.clone())
    }

    /// Focuses the remembered or selected enabled option, or the virtual-focus owner.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.disabled {
            return;
        }
        let Some(root) = self.context.element("root", None) else {
            return;
        };
        if options.virtual_focus {
            root.focus().focus(window, cx);
            self.focus_virtual_stop(cx);
        } else if let Some(handle) = self
            .tab_stop()
            .and_then(|key| self.context.parts().get("item", &key))
        {
            handle.focus().focus(window, cx);
            if let Some(props) = handle.props::<ListboxItemProps>() {
                self.update_highlight(handle.key().clone(), &props, None, cx);
            }
            self.reveal(handle.key());
        }
    }

    fn set_modality(&self, modality: Option<&'static str>, cx: &mut App) {
        if self.modality.replace(modality) != modality {
            self.context.notify(cx);
        }
    }

    fn focus_virtual_stop(&self, cx: &mut App) {
        if self.context.store().get().highlighted.is_some() {
            return;
        }
        // A virtual stop can be outside the mounted window of options.
        let rows = self.rows();
        let previous = self.context.store().get().stop;
        let selected = self.get_value();
        let options = self.context.options();
        let mut enabled = rows.iter().filter(|row| !row.disabled);
        if let Some(row) = enabled
            .clone()
            .find(|row| Some(&row.key) == previous.as_ref())
            .or_else(|| {
                enabled
                    .clone()
                    .find(|row| options.control.selected(selected.values(), &row.value))
            })
            .or_else(|| enabled.next())
            .or_else(|| rows.first())
        {
            let item = ListboxItemProps {
                value: row.value.clone(),
                label: Some(row.label.clone()),
                disabled: row.disabled,
                index: row.index,
            };
            self.update_highlight(row.key.clone(), &item, None, cx);
            self.reveal(&row.key);
        }
    }

    /// Highlights an enabled value or clears the highlight with `None`.
    /// Outside the list, the item becomes the next tab stop.
    pub fn highlight(&self, value: Option<&Value>, window: &mut Window, cx: &mut App) -> bool {
        let options = self.context.options();
        if options.disabled {
            return false;
        }
        let focused = self
            .context
            .element("root", None)
            .is_some_and(|part| part.focus().contains_focused(window, cx));
        let Some(value) = value else {
            return focused && self.clear_highlight(cx);
        };
        let key = options.control.to_key(value);
        let rows = self.rows();
        let Some(row) = rows.iter().find(|row| !row.disabled && row.key == key) else {
            return false;
        };
        if focused {
            if self.context.store().get().highlighted.as_ref() == Some(&row.key) {
                return false;
            }
            let props = ListboxItemProps {
                value: row.value.clone(),
                label: Some(row.label.clone()),
                disabled: row.disabled,
                index: row.index,
            };
            self.update_highlight(row.key.clone(), &props, None, cx);
            if !options.virtual_focus
                && let Some(handle) = self.context.parts().get("item", &row.key)
            {
                handle.focus().focus(window, cx);
            }
        } else {
            self.set_stop(Some(row.key.clone()));
            self.clear_highlight(cx);
            self.refresh_tab_stop();
        }
        self.reveal(&row.key);
        true
    }

    fn clear_highlight(&self, cx: &mut App) -> bool {
        if !self
            .context
            .store()
            .update(vec![()], false, |state| state.highlighted = None)
        {
            return false;
        }
        if let Some(callback) = &self.context.options().on_highlight {
            callback(
                None,
                ListHighlightDetails {
                    index: None,
                    event: None,
                },
            );
        }
        self.context.notify(cx);
        true
    }

    fn reveal(&self, key: &str) {
        let options = self.context.options();
        if !options.keep_in_view {
            return;
        }
        let Some(scroll) = options.scroll.as_ref() else {
            return;
        };
        let Some(bounds) = self
            .context
            .parts()
            .get("item", key)
            .and_then(|part| part.bounds())
        else {
            return;
        };
        crate::lists::reveal_scroll_row(scroll, bounds);
    }

    fn selected_keys(&self) -> Vec<SharedString> {
        let options = self.context.options();
        self.get_value()
            .values()
            .iter()
            .map(|value| options.control.to_key(value))
            .collect()
    }

    fn set_keys(
        &self,
        rows: &[Row],
        keys: Vec<SharedString>,
        details: EventDetails<ListboxValueChangeReason, InputEvent>,
        cx: &mut App,
    ) {
        let options = self.context.options();
        let current = self.get_value();
        let mut values: HashMap<_, _> = current
            .values()
            .iter()
            .map(|value| (options.control.to_key(value), value))
            .collect();
        for row in rows {
            values.entry(row.key.clone()).or_insert(&row.value);
        }
        let next = keys
            .into_iter()
            .filter_map(|key| values.get(&key).copied().cloned())
            .collect();
        self.request(ListboxValue::Multiple(next), details, cx);
    }

    fn toggle_all(&self, rows: &[Row], event: Option<InputEvent>, cx: &mut App) {
        let enabled: Vec<_> = rows
            .iter()
            .filter(|row| !row.disabled)
            .map(|row| row.key.clone())
            .collect();
        let keys = crate::selection::all_toggled(&self.selected_keys(), &enabled);
        self.set_keys(
            rows,
            keys,
            EventDetails {
                reason: ListboxValueChangeReason::ListNavigation,
                source: ChangeSource::Keyboard,
                event,
            },
            cx,
        );
    }

    fn extend(
        &self,
        rows: &[Row],
        active: Option<SharedString>,
        target: &Row,
        details: EventDetails<ListboxValueChangeReason, InputEvent>,
        add: bool,
        cx: &mut App,
    ) {
        let order: Vec<_> = rows.iter().map(|row| row.key.clone()).collect();
        let disabled: std::collections::HashSet<_> = rows
            .iter()
            .filter(|row| row.disabled)
            .map(|row| &row.key)
            .collect();
        let mut slot = self.range.borrow_mut();
        if slot
            .as_ref()
            .is_none_or(|range| !order.contains(&range.anchor))
        {
            *slot = Some(Range {
                anchor: active
                    .filter(|key| order.contains(key))
                    .unwrap_or_else(|| target.key.clone()),
                base: self.selected_keys(),
            });
        }
        let range = slot.as_ref().unwrap();
        let keys = crate::selection::range_selection(
            &order,
            &range.anchor,
            &target.key,
            if add { &range.base } else { &[] },
            |key| !disabled.contains(key),
        );
        drop(slot);
        self.set_keys(rows, keys, details, cx);
    }

    fn keydown(&self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.disabled {
            return;
        }
        let rows = self.rows();
        let focused = self
            .context
            .parts()
            .all("item")
            .into_iter()
            .find(|handle| handle.focus().is_focused(window));
        let state = self.context.store().get();
        let active = state
            .highlighted
            .or_else(|| focused.as_ref().map(|handle| handle.key().clone()))
            .or(state.stop);
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let mac = crate::platform::is_apple(cx);
        let input = Some(InputEvent::Key(event.clone()));
        if modifiers.alt {
            return;
        }
        let modified = modifiers.control || modifiers.platform;
        let manual = options.activation != Some(ListboxActivation::Automatic);
        if options.multiple && key == "a" && modified && !modifiers.shift {
            self.toggle_all(&rows, input, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        let arrow = match (key, options.orientation) {
            ("right", Orientation::Horizontal) => {
                if options.rtl {
                    "up"
                } else {
                    "down"
                }
            }
            ("left", Orientation::Horizontal) => {
                if options.rtl {
                    "down"
                } else {
                    "up"
                }
            }
            ("down" | "up", Orientation::Horizontal) => "",
            ("left" | "right", Orientation::Vertical) => "",
            _ => key,
        };
        let movement = match key {
            "home" => Some(Step::First),
            "end" => Some(Step::Last),
            _ if arrow == "down" => Some(Step::Next),
            _ if arrow == "up" => Some(Step::Previous),
            _ => arrow_step(arrow, modifiers, mac),
        };
        let next = if let Some(movement) = movement {
            step(
                &rows,
                active.as_deref(),
                movement,
                options.r#loop && !(options.multiple && modifiers.shift),
            )
        } else if matches!(key, "pageup" | "pagedown") {
            let reverse = key == "pageup";
            let direction = if reverse { Step::Previous } else { Step::Next };
            let index = active
                .as_ref()
                .and_then(|key| rows.iter().position(|row| &row.key == key));
            let count = if index.is_none() { 1 } else { 10 };
            let mut current = index;
            for _ in 0..count {
                current = step(
                    &rows,
                    current.map(|index| rows[index].key.as_ref()),
                    direction,
                    false,
                );
            }
            current
        } else if crate::text::is_typeahead_key(event) {
            let Some(ch) = crate::printable_key(&event.keystroke) else {
                return;
            };
            let now = self.started.elapsed();
            let mut typeahead = self.typeahead.borrow_mut();
            if ch == ' ' && !typeahead.active(now) {
                None
            } else {
                let next = typed(&mut typeahead, &rows, active.as_deref(), ch, now);
                if ch == ' ' && next.is_none() {
                    typeahead.reset();
                }
                next
            }
        } else {
            None
        };
        let Some(row) = next.and_then(|i| rows.get(i)) else {
            // GPUI activates the focused option on Space release. With virtual
            // focus the root owns that key and must activate the row itself.
            if (key == "enter" || (options.virtual_focus && key == "space"))
                && let Some(row) = rows
                    .iter()
                    .find(|row| !row.disabled && Some(&row.key) == active.as_ref())
            {
                window.prevent_default();
                cx.stop_propagation();
                if event.is_held {
                    return;
                }
                let details = EventDetails {
                    reason: ListboxValueChangeReason::ItemPress,
                    source: ChangeSource::Keyboard,
                    event: input,
                };
                if options.multiple && modifiers.shift {
                    self.extend(&rows, active, row, details, manual || modified, cx);
                } else {
                    self.choose(
                        &row.value,
                        !options.multiple || manual || modified,
                        details,
                        cx,
                    );
                }
            }
            return;
        };
        window.prevent_default();
        cx.stop_propagation();
        let item = ListboxItemProps {
            value: row.value.clone(),
            disabled: row.disabled,
            label: Some(row.label.clone()),
            index: row.index,
        };
        self.update_highlight(row.key.clone(), &item, input.clone(), cx);
        self.reveal(&row.key);
        if !options.virtual_focus
            && let Some(handle) = self.context.parts().get("item", &row.key)
        {
            handle.focus().focus(window, cx);
        }
        if options.multiple && modifiers.shift {
            self.extend(
                &rows,
                active,
                row,
                EventDetails {
                    reason: ListboxValueChangeReason::ListNavigation,
                    source: ChangeSource::Keyboard,
                    event: input,
                },
                manual || modified,
                cx,
            );
            return;
        }
        if modified
            && matches!(
                key,
                "up" | "down" | "left" | "right" | "pageup" | "pagedown" | "end" | "home"
            )
        {
            return;
        }
        if options.activation.unwrap_or(if options.multiple {
            ListboxActivation::Manual
        } else {
            ListboxActivation::Automatic
        }) == ListboxActivation::Automatic
        {
            self.choose(
                &row.value,
                false,
                EventDetails {
                    reason: ListboxValueChangeReason::ListNavigation,
                    source: ChangeSource::Keyboard,
                    event: input,
                },
                cx,
            );
        }
    }
}

/// The root slot.
#[derive(Debug)]
pub struct ListboxRootPart;

impl PartSpec for ListboxRootPart {
    type Primitive = ListboxApi;
    type Props = ();
    type State = ListboxState;

    fn children(
        _: &PartContext<Self::Primitive, Self::Props>,
        state: &Self::State,
    ) -> Option<gpui::AnyElement> {
        let mut index = 0;
        let mut item = |props: &crate::lists::ListItem| {
            let row = ListboxItem::with_props(ListboxItemProps {
                value: props.value.clone(),
                label: Some(props.label.clone()),
                index: Some(index),
                disabled: props.disabled,
            })
            .child(props.label.clone());
            index += 1;
            row
        };
        (!state.items.is_empty()).then(|| {
            gpui::div()
                .children(state.items.iter().map(|entry| {
                    match entry {
                            crate::lists::ListEntry::Item(props) => item(props).into_any_element(),
                            crate::lists::ListEntry::Separator => {
                                ListboxSeparator::with_props(()).into_any_element()
                            }
                            crate::lists::ListEntry::Group { label, items } => {
                                ListboxGroup::with_props(())
                                    .child(
                                        ListboxGroupLabel::with_props(
                                            ListboxGroupLabelProps::default(),
                                        )
                                        .child(label.clone()),
                                    )
                                    .children(items.iter().map(&mut item))
                                    .into_any_element()
                            }
                        }
                }))
                .into_any_element()
        })
    }

    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
        SlotDefinition::new("root", |_, part: &PartContext<ListboxApi, ()>| {
            let options = part.instance.context.options();
            ListboxState {
                modality: part.instance.modality.get(),
                multiple: options.multiple,
                orientation: options.orientation,
                disabled: options.disabled,
                read_only: options.read_only,
                required: options.required,
                items: options.items.clone().unwrap_or_default(),
            }
        })
        .role(Role::ListBox)
        .keys(&[
            "ArrowLeft",
            "ArrowRight",
            "ArrowUp",
            "ArrowDown",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Enter",
            " ",
            "typeahead",
            "mod+a",
        ])
        .attrs(|_, part| {
            let options = part.instance.context.options();
            Attrs {
                orientation: Some(options.orientation),
                disabled: options.disabled,
                ..Default::default()
            }
        })
        .focusable(|_, part| {
            let options = part.instance.context.options();
            if options.disabled {
                Focusable::No
            } else if options.virtual_focus {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .bind_native(|part, window, cx| {
            let weak = Rc::downgrade(&part.instance);
            let enter = window.on_focus_in(part.handle.focus(), cx, move |window, cx| {
                let Some(instance) = weak.upgrade() else {
                    return;
                };
                if instance.modality.get().is_none() {
                    let source = crate::kernel::source_of(None, window);
                    let modality = if crate::kernel::pointer_modality(source, None) {
                        "pointer"
                    } else {
                        "keyboard"
                    };
                    instance.set_modality(Some(modality), cx);
                }
                if instance.context.options().virtual_focus {
                    instance.focus_virtual_stop(cx);
                }
            });
            let weak = Rc::downgrade(&part.instance);
            let watcher = window.on_focus_out(part.handle.focus(), cx, move |_, window, cx| {
                if let Some(instance) = weak.upgrade() {
                    instance.last_pointer.set(None);
                    instance.set_modality(None, cx);
                }
                let weak = weak.clone();
                window.defer(cx, move |window, cx| {
                    if let Some(instance) = weak.upgrade()
                        && !instance
                            .context
                            .element("root", None)
                            .is_some_and(|root| root.focus().contains_focused(window, cx))
                    {
                        instance.clear_highlight(cx);
                    }
                });
            });
            crate::kernel::Subscription::new(move || drop((enter, watcher)))
        })
        .capture_key_down(|part, event, _, cx| {
            // Capture visits outer roots first. Only the closest listbox may
            // interpret a key, even when it leaves that key for the page.
            part.instance.owns_keydown.set(true);
            if let Some(parent) = part
                .around
                .find_where::<crate::kernel::PrimitiveInstance<ListboxApi>>(|other| {
                    !std::ptr::eq(other, part.instance.as_ref())
                })
            {
                parent.owns_keydown.set(false);
            }
            if part.instance.modality.get().is_some()
                && crate::kernel::modality_key(&event.keystroke)
            {
                part.instance.set_modality(Some("keyboard"), cx);
            }
        })
        .on_mouse_down(|part, _, _, cx| {
            if part.instance.modality.get().is_some() {
                part.instance.set_modality(Some("pointer"), cx);
            }
        })
        .on_mouse_move(|part, event, _, cx| {
            if part.instance.modality.get().is_some()
                && crate::kernel::pointer_moved(
                    part.instance.last_pointer.replace(Some(event.position)),
                    event.position,
                )
            {
                part.instance.set_modality(Some("pointer"), cx);
            }
        })
        .on_mouse_down_out(|part, _, window, cx| {
            if part.instance.context.options().virtual_focus
                || !part.handle.focus().is_focused(window)
            {
                return;
            }
            let waiting_for_row = part
                .instance
                .context
                .store()
                .get()
                .highlighted
                .as_ref()
                .is_some_and(|key| part.instance.context.parts().get("item", key).is_none());
            if waiting_for_row {
                part.instance.clear_highlight(cx);
                window.blur(cx);
            }
        })
        .on_key_down(|part, event, window, cx| {
            if part.instance.owns_keydown.get() {
                part.instance.keydown(event, window, cx);
            }
        })
    }
}
impl RootPart for ListboxRootPart {
    fn prepare(options: &mut ListboxOptions, scope: &Scope) {
        let field = Around::find(scope, options.form.as_ref(), None).props();
        options.disabled |= field.disabled;
        if options.name.is_none() {
            options.name = field.name;
        }
    }

    fn rendered(
        instance: &Rc<crate::kernel::PrimitiveInstance<ListboxApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = instance.context.options();
        Around::find(scope, options.form.as_ref(), None).join(instance.clone());
        let was_focused = window
            .focused(cx)
            .filter(|focus| instance.context.parts().own(focus));
        let weak = Rc::downgrade(instance);
        window.defer(cx, move |window, cx| {
            if let Some(instance) = weak.upgrade()
                && !instance.is_destroyed()
            {
                instance.resolve_restored_values(cx);
                instance.refresh_tab_stop();
                instance
                    .labels
                    .borrow_mut()
                    .retain(|key, _| instance.context.parts().get("item", key).is_some());
                if let Some(focus) = was_focused
                    && !focus.is_rendered(window)
                    && window.focused(cx).is_none_or(|current| current == focus)
                    && let Some(root) = instance.context.element("root", None)
                    && !instance.context.options().disabled
                {
                    root.focus().focus(window, cx);
                }
            }
        });
    }
}

impl Control for crate::kernel::PrimitiveInstance<ListboxApi> {
    fn disabled(&self) -> bool {
        self.context.options().disabled
    }

    fn required(&self) -> bool {
        self.context.options().required
    }

    fn validity(&self) -> Validity {
        if self.required() && self.get_value().values().is_empty() {
            Validity::missing(Missing::Select)
        } else {
            Validity::default()
        }
    }

    fn entries(&self, data: &mut FormData) {
        let options = self.context.options();
        if let Some(name) = &options.name {
            for value in self.get_value().values() {
                data.append(name.clone(), options.control.to_key(value));
            }
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        ListboxApi::focus(self, window, cx);
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.context
            .element("root", None)
            .is_some_and(|part| part.focus().contains_focused(window, cx))
    }

    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context.element("root", None)
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        Control::part(self)?.bounds()
    }

    fn reset(&self, _: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let initial = self
            .initial
            .borrow()
            .clone()
            .unwrap_or_else(|| empty_value(options.multiple));
        self.set_value(
            initial,
            ListboxChangeOptions {
                reason: Some(ListboxValueChangeReason::Reset),
                event: None,
            },
            cx,
        );
    }
}

/// An unstyled listbox.
pub type Listbox = Root<ListboxRootPart>;

impl Listbox {
    /// Makes a listbox with the supplied options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: ListboxOptions) -> Self {
        Self::make(options)
    }

    /// Selection behavior when focus changes.
    #[must_use]
    pub fn activation(self, value: ListboxActivation) -> Self {
        self.set(|options| options.activation = Some(value))
    }

    /// Whether pressing a selected item clears it.
    #[must_use]
    pub fn deselectable(self, value: bool) -> Self {
        self.set(|options| options.deselectable = value)
    }

    /// Direction of arrow key navigation.
    #[must_use]
    pub fn orientation(self, value: Orientation) -> Self {
        self.set(|options| options.orientation = value)
    }

    /// Whether navigation wraps.
    #[must_use]
    pub fn r#loop(self, value: bool) -> Self {
        self.set(|options| options.r#loop = value)
    }

    /// Whether input focus stays on the root.
    #[must_use]
    #[doc(alias = "virtualFocus")]
    pub fn virtual_focus(self, value: bool) -> Self {
        self.set(|options| options.virtual_focus = value)
    }

    /// Whether navigation scrolls the active item into view.
    #[must_use]
    #[doc(alias = "keepInView")]
    pub fn keep_in_view(self, value: bool) -> Self {
        self.set(|options| options.keep_in_view = value)
    }

    /// Data for generated or virtualized options.
    #[must_use]
    pub fn items(self, value: ListData) -> Self {
        self.set(|options| options.items = Some(value))
    }

    /// Whether the root is unavailable.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|options| options.disabled = value)
    }

    /// Whether the selection is read only.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(self, value: bool) -> Self {
        self.set(|options| options.read_only = value)
    }

    /// Whether the form requires a selection.
    #[must_use]
    pub fn required(self, value: bool) -> Self {
        self.set(|options| options.required = value)
    }

    /// The form submission name.
    #[must_use]
    pub fn name(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.name = Some(value.into()))
    }

    /// An external owner form's identifier.
    #[must_use]
    pub fn form(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.form = Some(value.into()))
    }

    /// An external controller.
    #[must_use]
    pub fn controller(self, value: ListboxController) -> Self {
        self.set(|options| options.controller = Some(value))
    }

    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, value: bool) -> Self {
        self.set(|options| options.debug = value)
    }

    /// Receives highlight updates.
    #[must_use]
    #[doc(alias = "onHighlight")]
    pub fn on_highlight(
        self,
        callback: impl Fn(Option<&Value>, ListHighlightDetails) + 'static,
    ) -> Self {
        self.set(|options| options.on_highlight = Some(Rc::new(callback)))
    }

    /// Tracks native overflow so keyboard navigation can reveal the option.
    #[must_use]
    pub fn scroll_handle(self, scroll: &ScrollHandle) -> Self {
        self.set(|options| options.scroll = Some(scroll.clone()))
            .track_scroll(scroll)
    }
}

/// The item slot's inputs.
#[derive(Clone, Debug)]
pub struct ListboxItemProps {
    /// The original application value.
    pub value: Value,
    /// Text used by list navigation.
    pub label: Option<SharedString>,
    /// Whether interaction is unavailable.
    pub disabled: bool,
    /// Index in the full data set when virtualized.
    pub index: Option<usize>,
}

/// State delivered to the item's render function.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ListboxItemState {
    /// The option currently highlighted.
    pub highlighted: bool,
    /// The option is selected.
    pub selected: bool,
    /// Interaction is unavailable.
    pub disabled: bool,
}

/// The item slot.
#[derive(Debug)]
pub struct ListboxItemPart;

impl PartSpec for ListboxItemPart {
    type Primitive = ListboxApi;
    type Props = ListboxItemProps;
    type State = ListboxItemState;

    fn key(props: &Self::Props, around: &Scope) -> SharedString {
        around
            .find::<crate::kernel::PrimitiveInstance<ListboxApi>>()
            .map_or_else(
                || ListControlOptions::default().to_key(&props.value),
                |instance| {
                    if let Some(key) = props.value.get::<SharedString>()
                        && instance.data_row(key).is_some()
                    {
                        return key.clone();
                    }
                    instance.context.options().control.to_key(&props.value)
                },
            )
    }

    fn provide(part: &PartContext<Self::Primitive, Self::Props>) -> Scope {
        let Some(row) = part.instance.data_row(part.handle.key()) else {
            return part.around.clone().with(part.props.clone());
        };
        part.around.clone().with(Rc::new(ListboxItemProps {
            value: row.value,
            ..(*part.props).clone()
        }))
    }

    fn bind(
        part: &PartContext<Self::Primitive, Self::Props>,
        text: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !text.is_empty() {
            part.instance.labels.borrow_mut().insert(
                part.handle.key().clone(),
                crate::text::visible_label(&text).into(),
            );
        }
        let key = part.handle.key();
        let options = part.instance.context.options();
        let disabled = part.instance.item_disabled(key, &part.props);
        if !options.virtual_focus
            && !options.disabled
            && !disabled
            && part.handle.focus().is_focused(window)
            && part.instance.context.store().get().highlighted.as_ref() != Some(key)
        {
            let weak = Rc::downgrade(&part.instance);
            let key = key.clone();
            let focus = part.handle.focus().clone();
            let item = part.props.clone();
            window.defer(cx, move |window, cx| {
                if let Some(api) = weak.upgrade()
                    && focus.is_focused(window)
                {
                    api.update_highlight(key, &item, None, cx);
                }
            });
        }
        if part.instance.context.store().get().highlighted.as_ref() == Some(key) && !disabled {
            let weak = Rc::downgrade(&part.instance);
            let key = key.clone();
            window.defer(cx, move |window, cx| {
                let Some(api) = weak.upgrade() else {
                    return;
                };
                if api.context.options().virtual_focus
                    || api.context.store().get().highlighted.as_ref() != Some(&key)
                {
                    return;
                }
                let parts = api.context.parts();
                if let Some(root) = parts.first("root")
                    && root.focus().contains_focused(window, cx)
                    && let Some(handle) = parts.get("item", &key)
                    && !handle.focus().is_focused(window)
                {
                    handle.focus().focus(window, cx);
                    api.reveal(&key);
                }
            });
        }
    }

    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
        SlotDefinition::new(
            "item",
            |state, part: &PartContext<ListboxApi, ListboxItemProps>| {
                let options = part.instance.context.options();
                let key = part.handle.key();
                let value = part.instance.item_value(key, &part.props.value);
                ListboxItemState {
                    highlighted: state.highlighted.as_ref() == Some(key),
                    selected: options.control.selected(state.selection.values(), &value),
                    disabled: options.disabled || part.instance.item_disabled(key, &part.props),
                }
            },
        )
        .role(Role::ListBoxOption)
        .selects(crate::kernel::Selects::reader(
            (),
            "navigation",
            |part| vec![part.handle.key().clone()],
            moved_rows,
        ))
        .attrs(|state, part| {
            let options = part.instance.context.options();
            let key = part.handle.key();
            let row = part.instance.data_row(key);
            let value = row.as_ref().map_or(&part.props.value, |row| &row.value);
            Attrs {
                label: part
                    .instance
                    .labels
                    .borrow()
                    .get(key)
                    .cloned()
                    .or_else(|| row.as_ref().map(|row| row.label.clone())),
                selected: Some(options.control.selected(state.selection.values(), value)),
                disabled: options.disabled
                    || part.props.disabled
                    || row.is_some_and(|row| row.disabled),
                active_descendant: options.virtual_focus && state.highlighted.as_ref() == Some(key),
                position_in_set: part.props.index.map(|index| index + 1),
                size_of_set: part
                    .props
                    .index
                    .and(options.items.as_ref())
                    .map(|_| part.instance.rows().len()),
                ..Default::default()
            }
        })
        .focusable(|state, part| {
            let options = part.instance.context.options();
            if options.disabled
                || part.instance.item_disabled(part.handle.key(), &part.props)
                || options.virtual_focus
            {
                return Focusable::No;
            }
            if state.stop.as_ref() == Some(part.handle.key()) {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .on_mouse_move(|part, event, _, cx| {
            let options = part.instance.context.options();
            if options.virtual_focus
                && !options.disabled
                && !part.instance.item_disabled(part.handle.key(), &part.props)
            {
                part.instance.update_highlight(
                    part.handle.key().clone(),
                    &part.props,
                    Some(InputEvent::MouseMove(event.clone())),
                    cx,
                );
            }
        })
        .bind_native(|part, window, cx| {
            if part.instance.context.options().virtual_focus {
                return crate::kernel::Subscription::new(|| {});
            }
            let weak = Rc::downgrade(&part.instance);
            let key = part.handle.key().clone();
            let watcher = window.on_focus_in(part.handle.focus(), cx, move |_, cx| {
                if let Some(instance) = weak.upgrade()
                    && let Some(props) = instance.context.props::<ListboxItemProps>("item", &key)
                    && !instance.item_disabled(&key, &props)
                {
                    instance.update_highlight(key.clone(), &props, None, cx);
                }
            });
            crate::kernel::Subscription::new(move || drop(watcher))
        })
        .press_after_touch_focus()
        .press(|part, press, window, cx| {
            let options = part.instance.context.options();
            if options.disabled || part.instance.item_disabled(part.handle.key(), &part.props) {
                return;
            }
            // An AccessKit activation carries its own source. GPUI leaves
            // the last hardware input unchanged when moving focus.
            if press.source == ChangeSource::Virtual && part.instance.modality.get().is_none() {
                part.instance.set_modality(Some("keyboard"), cx);
            }
            if options.virtual_focus {
                if let Some(root) = part.instance.context.element("root", None) {
                    root.focus().focus(window, cx);
                }
            } else {
                part.handle.focus().focus(window, cx);
            }
            let input = press.event.cloned().map(InputEvent::Click);
            part.instance.update_highlight(
                part.handle.key().clone(),
                &part.props,
                input.clone(),
                cx,
            );
            let modifiers = press
                .event
                .map(gpui::ClickEvent::modifiers)
                .unwrap_or_default();
            let manual = options.activation != Some(ListboxActivation::Automatic);
            let modified = modifiers.control || modifiers.platform;
            let can_modify = press.event.is_some()
                && !matches!(press.source, ChangeSource::Touch | ChangeSource::Virtual);
            if options.multiple && can_modify && modifiers.shift {
                let rows = part.instance.rows();
                if let Some(target) = rows.iter().find(|row| row.key == *part.handle.key()) {
                    part.instance.extend(
                        &rows,
                        None,
                        target,
                        EventDetails {
                            reason: ListboxValueChangeReason::ItemPress,
                            source: press.source,
                            event: input,
                        },
                        manual || modified,
                        cx,
                    );
                }
                return;
            }
            let toggle = !options.multiple || manual || !can_modify || modified;
            let value = part
                .instance
                .item_value(part.handle.key(), &part.props.value);
            part.instance.choose(
                &value,
                toggle,
                EventDetails {
                    reason: ListboxValueChangeReason::ItemPress,
                    source: press.source,
                    event: input,
                },
                cx,
            );
        })
    }
}

/// Composable listbox option.
pub type ListboxItem = PartElement<ListboxItemPart>;

impl ListboxItem {
    /// Creates an item with supplied props.
    #[must_use]
    pub fn new(value: impl Into<Value>) -> Self {
        Self::with_props(ListboxItemProps {
            value: value.into(),
            label: None,
            disabled: false,
            index: None,
        })
    }

    /// Keeps this item from being chosen.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|props| props.disabled = disabled)
    }

    /// Supplies its index in a virtualized list.
    #[must_use]
    pub fn index(self, index: usize) -> Self {
        self.map_props(|props| props.index = Some(index))
    }
}

/// Inputs to an item indicator.
#[derive(Clone, Copy, Debug, Default)]
pub struct ListboxItemIndicatorProps {
    /// Keeps the indicator mounted while unselected.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// State supplied to an item indicator.
#[derive(Clone, Copy, Debug, Default)]
pub struct ListboxItemIndicatorState {
    /// Whether its enclosing option is selected.
    pub selected: bool,
}

/// The item indicator slot.
#[derive(Debug)]
pub struct ListboxItemIndicatorPart;

impl PartSpec for ListboxItemIndicatorPart {
    type Primitive = ListboxApi;
    type Props = ListboxItemIndicatorProps;
    type State = ListboxItemIndicatorState;

    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
        SlotDefinition::new("item-indicator", |store, part| ListboxItemIndicatorState {
            selected: indicator_selected(store, part),
        })
        .present(|store, part| part.props.keep_mounted || indicator_selected(store, part))
    }
}

fn indicator_selected(
    store: &ListboxStore,
    part: &PartContext<ListboxApi, ListboxItemIndicatorProps>,
) -> bool {
    part.around.find::<ListboxItemProps>().is_some_and(|item| {
        part.instance
            .context
            .options()
            .control
            .selected(store.selection.values(), &item.value)
    })
}

/// Composable selection indicator inside an item.
pub type ListboxItemIndicator = PartElement<ListboxItemIndicatorPart>;

impl ListboxItemIndicator {
    /// Makes an indicator with the supplied mount policy.
    #[must_use]
    pub fn new(keep_mounted: bool) -> Self {
        Self::with_props(ListboxItemIndicatorProps { keep_mounted })
    }
}

/// Props for the icon inside a listbox item.
pub type ListboxItemIconProps = crate::lists::ItemIconProps;

/// State delivered to an item icon.
pub type ListboxItemIconState = crate::lists::ItemIconState;

/// The icon slot.
#[derive(Debug)]
pub struct ListboxItemIconPart;

impl PartSpec for ListboxItemIconPart {
    type Primitive = ListboxApi;
    type Props = ListboxItemIconProps;
    type State = ListboxItemIconState;

    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
        crate::lists::icons::item("item-icon")
    }
}

/// An icon supplied by the application inside a listbox item.
pub type ListboxItemIcon = PartElement<ListboxItemIconPart>;

#[derive(Debug)]
struct GroupKey(SharedString);

/// The native listbox group slot.
#[derive(Debug)]
pub struct ListboxGroupPart;

impl PartSpec for ListboxGroupPart {
    type Primitive = ListboxApi;
    type Props = ();
    type State = ();

    fn provide(part: &PartContext<ListboxApi, ()>) -> Scope {
        part.around
            .clone()
            .with(Rc::new(GroupKey(part.handle.key().clone())))
    }

    fn slot() -> SlotDefinition<ListboxApi, (), ()> {
        SlotDefinition::new("group", |_, _| ())
            .props(crate::lists::group_labels::group_schema())
            .role(Role::Group)
            .attrs(|state: &ListboxStore, part| Attrs {
                label: state.group_names.get(part.handle.key()).cloned(),
                ..Attrs::default()
            })
    }
}

/// A group of related options.
pub type ListboxGroup = PartElement<ListboxGroupPart>;

/// Identifies the group named by a heading.
#[derive(Clone, Debug, Default)]
pub struct ListboxGroupLabelProps {
    /// The group's key, or the enclosing group's key when omitted.
    pub group: Option<SharedString>,
}

/// The heading of an option group.
#[derive(Debug)]
pub struct ListboxGroupLabelPart;

impl PartSpec for ListboxGroupLabelPart {
    type Primitive = ListboxApi;
    type Props = ListboxGroupLabelProps;
    type State = ();

    fn bind(
        part: &PartContext<ListboxApi, ListboxGroupLabelProps>,
        text: SharedString,
        _: &mut Window,
        cx: &mut App,
    ) {
        let group = part
            .props
            .group
            .clone()
            .or_else(|| part.around.find::<GroupKey>().map(|key| key.0.clone()));
        crate::lists::group_labels::remember(part, group, text, cx);
    }

    fn slot() -> SlotDefinition<ListboxApi, ListboxGroupLabelProps, ()> {
        SlotDefinition::new("group-label", |_, _| ())
            .role(Role::Heading)
            .props(crate::lists::group_labels::heading_schema())
            .bind_rendered_text()
            .bind_native(crate::lists::group_labels::keep)
    }
}

/// Heading that supplies a name to its group.
pub type ListboxGroupLabel = PartElement<ListboxGroupLabelPart>;

/// A decorative separator between listbox options.
#[derive(Debug)]
pub struct ListboxSeparatorPart;

impl PartSpec for ListboxSeparatorPart {
    type Primitive = ListboxApi;
    type Props = ();
    type State = ();

    fn slot() -> SlotDefinition<ListboxApi, (), ()> {
        SlotDefinition::new("separator", |_, _| ()).attrs(|_, _| Attrs {
            hidden: true,
            ..Default::default()
        })
    }
}

/// A separator between options, hidden from assistive technology.
pub type ListboxSeparator = PartElement<ListboxSeparatorPart>;

/// A handle to a mounted listbox.
#[derive(Clone, Debug, Default)]
pub struct ListboxController(Controller<ListboxApi>);

/// Creates a controller for a native listbox.
#[must_use]
#[doc(alias = "createListboxController")]
pub fn create_listbox_controller() -> ListboxController {
    ListboxController(create_controller())
}

impl ListboxController {
    /// Reads the current selection when mounted.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<ListboxValue> {
        self.0.instance().map(|listbox| listbox.get_value())
    }

    /// Proposes a value when mounted.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: ListboxValue,
        options: ListboxChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|listbox| listbox.set_value(value, options, cx))
    }

    #[cfg(test)]
    pub(crate) fn root_focus(&self) -> Option<gpui::FocusHandle> {
        self.0
            .instance()?
            .context
            .element("root", None)
            .map(|part| part.focus().clone())
    }

    #[cfg(test)]
    pub(crate) fn item_focus(&self, key: &str) -> Option<gpui::FocusHandle> {
        self.0
            .instance()?
            .context
            .element("item", Some(key))
            .map(|part| part.focus().clone())
    }

    /// Clears the mounted selection.
    pub fn clear(&self, options: ListboxChangeOptions, cx: &mut App) -> bool {
        self.0.instance().is_some_and(|api| api.clear(options, cx))
    }

    /// Selects all enabled rows in a multiple listbox.
    #[doc(alias = "selectAll")]
    pub fn select_all(&self, options: ListboxChangeOptions, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.select_all(options, cx))
    }

    /// Gets the current highlighted value.
    #[must_use]
    #[doc(alias = "getHighlighted")]
    pub fn get_highlighted(&self) -> Option<Value> {
        self.0.instance().and_then(|api| api.get_highlighted())
    }

    /// Highlights an enabled item, or clears the highlight.
    pub fn highlight(&self, value: Option<&Value>, window: &mut Window, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.highlight(value, window, cx))
    }

    /// Focuses the mounted listbox.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(listbox) = self.0.instance() {
            ListboxApi::focus(&listbox, window, cx);
        }
    }
}

/// Registers a native Listbox controller with an in-process agent.
///
/// The binding reads the mounted primitive. It owns no additional selection.
#[derive(Clone, Debug)]
pub struct ListboxAgentBinding {
    label: SharedString,
    controller: ListboxController,
}

impl ListboxAgentBinding {
    /// Creates a binding for the controller installed on a Listbox root.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: ListboxController) -> Self {
        Self {
            label: label.into(),
            controller,
        }
    }

    fn resolve(rows: &[Row], value: &serde_json::Value) -> Result<Value, String> {
        let text = value.as_str().ok_or("Expected an option key or label")?;
        if let Some(row) = rows.iter().find(|row| row.key == text) {
            return Ok(row.value.clone());
        }
        let folded = crate::fold(text);
        let mut matches = rows.iter().filter(|row| crate::fold(&row.label) == folded);
        match (matches.next(), matches.next()) {
            (Some(row), None) => Ok(row.value.clone()),
            (Some(_), Some(_)) => Err("The option label is ambiguous".into()),
            _ => Err("No option matches that key or label".into()),
        }
    }
}

impl crate::agent::Control for ListboxAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("listbox", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        use serde_json::json;
        let Some(api) = self.controller.0.instance() else {
            return crate::agent::State::default();
        };
        let options = api.context.options();
        let rows = api.rows();
        let value = api.get_value();
        let keys = value
            .values()
            .iter()
            .map(|value| options.control.to_key(value));
        let mut state = crate::agent::State::writable(if options.multiple {
            json!(keys.collect::<Vec<_>>())
        } else {
            json!(keys.into_iter().next())
        });
        state.items = rows.iter().map(|row| row.label.to_string()).collect();
        state.choice_labels = Some(
            rows.iter()
                .map(|row| (json!(row.key), row.label.to_string()))
                .collect(),
        );
        state
            .properties
            .insert("multiple".into(), options.multiple.into());
        state
            .properties
            .insert("disabled".into(), options.disabled.into());
        state
            .properties
            .insert("readOnly".into(), options.read_only.into());
        state.properties.insert(
            "disabledItems".into(),
            json!(
                rows.iter()
                    .filter(|row| row.disabled)
                    .map(|row| &row.key)
                    .collect::<Vec<_>>()
            ),
        );
        if options.disabled || options.read_only {
            state.actions.clear();
        } else {
            state.actions.push("clear");
            if options.multiple {
                state.actions.push("selectAll");
            }
        }
        state
    }

    fn resolve_choice(&self, value: &serde_json::Value) -> Result<serde_json::Value, String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The listbox is unmounted")?;
        let value = Self::resolve(&api.rows(), value)?;
        Ok(serde_json::json!(
            api.context.options().control.to_key(&value)
        ))
    }

    fn restore(
        &mut self,
        value: &serde_json::Value,
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The listbox is unmounted")?;
        let keys = match value {
            serde_json::Value::Null => Vec::new(),
            serde_json::Value::Array(values) => values
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .map(|key| SharedString::from(key.to_owned()))
                        .ok_or("Expected an option key")
                })
                .collect::<Result<Vec<_>, _>>()?,
            serde_json::Value::String(value) => vec![SharedString::from(value.clone())],
            _ => return Err("Expected saved option keys".into()),
        };
        if api.restore_keys(&keys, cx) {
            cx.notify();
            Ok(())
        } else {
            Err("Listbox restoration was canceled or unchanged".into())
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The listbox is unmounted")?;
        let options = api.context.options();
        let rows = api.rows();
        let next = match (action, args) {
            ("clear", []) | ("setValue", [serde_json::Value::Null]) => {
                empty_value(options.multiple)
            }
            ("selectAll", []) => api
                .all_selected()
                .ok_or("Listbox selection was unchanged")?,
            ("setValue", [value]) => {
                let values = value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice);
                let mut values = values
                    .iter()
                    .map(|value| Self::resolve(&rows, value))
                    .collect::<Result<Vec<_>, _>>()?;
                if values.iter().any(|value| {
                    rows.iter()
                        .any(|row| row.disabled && options.control.equal(&row.value, value))
                }) {
                    return Err("An option is disabled".into());
                }
                if options.multiple {
                    ListboxValue::Multiple(values)
                } else if values.len() <= 1 {
                    ListboxValue::Single(values.pop())
                } else {
                    return Err("Only one option can be selected".into());
                }
            }
            _ => return Err("Expected a listbox selection action".into()),
        };
        let changed = api.request(
            next,
            EventDetails {
                reason: ListboxValueChangeReason::Imperative,
                source: ChangeSource::Agent,
                event: None,
            },
            cx,
        );
        if changed {
            cx.notify();
            Ok(())
        } else {
            Err("Listbox change was canceled or unchanged".into())
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "listbox")))]
#[path = "tests.rs"]
mod group_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "listbox")))]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext, px};

    #[derive(Debug, Clone)]
    struct Person(u32, &'static str);

    impl crate::kernel::ItemKey for Person {
        fn item_key(&self) -> SharedString {
            panic!("the consumer supplies its own key")
        }
    }

    struct Example(ListboxController, bool);

    fn person_item(id: u32, label: &'static str, disabled: bool) -> ListboxItem {
        ListboxItem::with_props(ListboxItemProps {
            value: Person(id, label).into(),
            label: Some(label.into()),
            index: None,
            disabled,
        })
    }

    impl Render for Example {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut options = ListboxOptions::default()
                .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into())
                .is_item_equal_to_value(|item, value| {
                    item.get::<Person>().unwrap().0 == value.get::<Person>().unwrap().0
                });
            options.virtual_focus = true;
            options.controller = Some(self.0.clone());
            options.multiple = self.1;
            Listbox::with_options(options)
                .aria_label("People")
                .children([
                    person_item(1, "Ada", false).child("Option A"),
                    person_item(2, "Grace", true).child("Option B"),
                    person_item(3, "Lin", false).child("Option C"),
                ])
        }
    }

    #[gpui::test]
    fn automatic_selection_retains_selected_object_when_choosing_its_row(cx: &mut TestAppContext) {
        for multiple in [false, true] {
            let controller = create_listbox_controller();
            let changes = Rc::new(RefCell::new(Vec::new()));
            let recorded = changes.clone();
            let (_, cx) = cx.add_window_view(|_, _| {
                let owner = Person(1, "Owner").into();
                let mut options = ListboxOptions::default()
                    .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into())
                    .is_item_equal_to_value(|item, value| {
                        item.get::<Person>().unwrap().0 == value.get::<Person>().unwrap().0
                    })
                    .on_value_change(move |value, details| {
                        recorded.borrow_mut().push((value.clone(), details.reason));
                    });
                options.activation = Some(ListboxActivation::Automatic);
                options.virtual_focus = true;
                options.multiple = multiple;
                options.controller = Some(controller.clone());
                options.default_value = Some(if multiple {
                    ListboxValue::Multiple(vec![owner])
                } else {
                    ListboxValue::Single(Some(owner))
                });
                options.items = Some(
                    [
                        crate::lists::ListItem::new(Person(1, "Ada"), "Ada").into(),
                        crate::lists::ListItem::new(Person(3, "Lin"), "Lin").into(),
                    ]
                    .into(),
                );
                KeyboardExample { options }
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("home enter");
            let selected = controller.get_value().unwrap();
            assert_eq!(selected.values()[0].get::<Person>().unwrap().1, "Owner");
            assert!(changes.borrow().is_empty());

            cx.simulate_keystrokes("end");
            let calls = changes.borrow();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0.values()[0].get::<Person>().unwrap().1, "Lin");
            assert_eq!(calls[0].1, ListboxValueChangeReason::ListNavigation);
        }
    }

    #[gpui::test]
    fn typeahead_distinguishes_item_labels_from_displayed_text(cx: &mut TestAppContext) {
        struct Commands(ListboxController, bool);
        impl Render for Commands {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Listbox::with_options(ListboxOptions::default())
                    .controller(self.0.clone())
                    .virtual_focus(true)
                    .aria_label("Commands")
                    .children([
                        ListboxItem::new("start").child("Start"),
                        ListboxItem::new("file")
                            .map_props(|p| p.label = self.1.then(|| "Open    file".into()))
                            .child("Open    file"),
                        ListboxItem::new("folder").child("Open folder"),
                    ])
            }
        }
        for (explicit, expected) in [(true, "folder"), (false, "file")] {
            let controller = create_listbox_controller();
            let (view, cx) = cx.add_window_view(|_, _| Commands(controller.clone(), explicit));
            view.update_in(cx, |_, window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("o p e n space f");
            let Some(ListboxValue::Single(Some(selected))) = controller.get_value() else {
                panic!("expected a matching command");
            };
            assert_eq!(
                selected.get::<SharedString>().unwrap().as_ref(),
                expected,
                "explicit={explicit}"
            );
        }
    }

    #[gpui::test]
    fn virtual_focus_navigates_object_items_using_shared_callbacks(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, _| Example(controller.clone(), false));
        view.update_in(cx, |_, window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        let Some(ListboxValue::Single(Some(selected))) = controller.get_value() else {
            panic!("navigation should select an enabled item");
        };
        assert_eq!(selected.get::<Person>().unwrap().0, 3);
        view.update_in(cx, |_, window, _| {
            let api = controller.0.instance().unwrap();
            let root = api.context.element("root", None).unwrap();
            assert!(root.focus().is_focused(window));
            assert_eq!(api.context.store().get().highlighted.as_deref(), Some("3"));
        });
        cx.simulate_keystrokes("a");
        let Some(ListboxValue::Single(Some(selected))) = controller.get_value() else {
            panic!("typeahead should select the matching item");
        };
        assert_eq!(selected.get::<Person>().unwrap().0, 1);
    }

    #[gpui::test]
    fn agent_selects_multiple_listbox_object_values_by_key_and_label(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use serde_json::json;

        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| Example(controller.clone(), true));
        crate::testing::settle(cx);
        let binding =
            cx.update(|_, cx| cx.new(|_| ListboxAgentBinding::new("People", controller.clone())));
        binding.update(cx, |binding, cx| {
            assert_eq!(
                binding.inspect().choice_labels.unwrap(),
                [
                    (json!("1"), "Ada".into()),
                    (json!("2"), "Grace".into()),
                    (json!("3"), "Lin".into())
                ]
            );
            binding
                .apply("setValue", &[json!(["Lin", "1"])], cx)
                .unwrap();
            assert_eq!(binding.inspect().value, json!(["3", "1"]));
        });
        let Some(ListboxValue::Multiple(values)) = controller.get_value() else {
            panic!("the mounted binding should retain typed values");
        };
        assert_eq!(
            values
                .iter()
                .map(|value| value.get::<Person>().unwrap().0)
                .collect::<Vec<_>>(),
            [3, 1]
        );
    }

    #[gpui::test]
    fn mounted_listbox_disabling_guards_root_items_and_agent(app: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            field::FieldSet,
            page::AgentStep,
        };
        use gpui::Modifiers;
        use serde_json::json;
        use std::cell::Cell;

        struct Fruit {
            controller: ListboxController,
            direct: bool,
            inherited: bool,
            changes: Rc<Cell<usize>>,
        }
        impl Render for Fruit {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let disabled = self.direct || self.inherited;
                let changes = self.changes.clone();
                FieldSet::new().disabled(self.inherited).child(
                    Listbox::with_options(
                        ListboxOptions::default()
                            .on_value_change(move |_, _| changes.set(changes.get() + 1)),
                    )
                    .controller(self.controller.clone())
                    .disabled(self.direct)
                    .aria_label("Fruit")
                    .render(move |mut props, state, _, _| {
                        assert_eq!(state.disabled, disabled);
                        assert_eq!(props.attrs_mut().disabled, disabled);
                        props.apply(gpui::div().w(px(96.)).h(px(80.)))
                    })
                    .children([("apple", "Apple"), ("pear", "Pear")].map(|(key, label)| {
                        ListboxItem::new(key)
                            .child(label)
                            .render(move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled, "{key}");
                                assert_eq!(props.attrs_mut().disabled, disabled, "{key}");
                                props.apply(gpui::div().h(px(24.)))
                            })
                    })),
                )
            }
        }

        let controller = create_listbox_controller();
        let changes = Rc::new(Cell::new(0));
        let (view, cx) = app.add_window_view(|_, _| Fruit {
            controller: controller.clone(),
            direct: false,
            inherited: false,
            changes: changes.clone(),
        });
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        let (binding, agent) = cx.update(|_, cx| {
            let binding = cx.new(|_| ListboxAgentBinding::new("Fruit", controller.clone()));
            let agent = cx.new(|cx| {
                let mut agent = Agent::default();
                agent.track(&binding, Access::Interactive, cx);
                agent
            });
            (binding, agent)
        });
        let select = |value| AgentStep {
            r#ref: "Fruit".into(),
            action: "setValue".into(),
            args: vec![value],
        };
        let current = || {
            let Some(ListboxValue::Single(value)) = controller.get_value() else {
                panic!("expected a mounted single-selection listbox");
            };
            value.map(|value| value.get::<SharedString>().unwrap().clone())
        };

        for (direct, inherited) in [
            (false, false),
            (true, false),
            (false, false),
            (false, true),
            (false, false),
        ] {
            let disabled = direct || inherited;
            view.update(cx, |view, cx| {
                view.direct = direct;
                view.inherited = inherited;
                cx.notify();
            });
            crate::testing::settle(cx);
            let before = changes.get();
            let api = controller.0.instance().unwrap();
            let root = api.context.element("root", None).unwrap().bounds().unwrap();
            cx.simulate_click(
                root.origin + gpui::point(px(4.), px(70.)),
                Modifiers::none(),
            );
            assert_eq!(changes.get(), before);
            assert_eq!(current(), None);
            for key in ["apple", "pear"] {
                let item = api.context.parts().get("item", key).unwrap();
                cx.simulate_click(item.bounds().unwrap().center(), Modifiers::none());
                crate::testing::settle(cx);
                assert_eq!(current().as_deref(), (!disabled).then_some(key));
            }
            assert_eq!(changes.get(), before + 2 * usize::from(!disabled));

            agent.update(cx, |agent, cx| {
                let snapshot = agent.snapshot(cx);
                assert_eq!(snapshot.len(), 1);
                let state = &snapshot[0].state;
                assert_eq!(state.properties["disabled"], disabled);
                assert_eq!(
                    state.value,
                    if disabled { json!(null) } else { json!("pear") }
                );
                if disabled {
                    assert!(state.actions.is_empty());
                    assert!(agent.act(&[select(json!("apple"))], cx).is_err());
                    assert_eq!(current(), None);
                } else {
                    assert!(state.actions.contains(&"setValue"));
                    agent.act(&[select(json!("apple"))], cx).unwrap();
                    assert_eq!(current().as_deref(), Some("apple"));
                    agent.act(&[select(json!(null))], cx).unwrap();
                    assert_eq!(current(), None);
                }
            });
            assert_eq!(changes.get(), before + 4 * usize::from(!disabled));
        }
        drop(binding);
    }

    struct Multiple(ListboxController, bool);

    impl Render for Multiple {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Listbox::with_options(ListboxOptions {
                multiple: true,
                ..Default::default()
            })
            .controller(self.0.clone())
            .virtual_focus(self.1)
            .aria_label("Toppings")
            .child(ListboxItem::new("basil").h(px(32.)).child("Basil"))
            .child(ListboxItem::new("cheese").h(px(32.)).child("Cheese"))
            .child(
                ListboxItem::new("olive")
                    .disabled(true)
                    .h(px(32.))
                    .child("Olive"),
            )
            .child(ListboxItem::new("onion").h(px(32.)).child("Onion"))
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn hover_skips_disabled_rows_and_does_not_choose(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| Multiple(controller.clone(), true));
        crate::testing::settle(cx);
        for (item, expected) in [
            ("listbox-item-basil", "basil"),
            ("listbox-item-olive", "basil"),
            ("listbox-item-onion", "onion"),
        ] {
            let bounds = cx.debug_bounds(item).unwrap();
            cx.simulate_mouse_move(bounds.center(), None, gpui::Modifiers::default());
            assert_eq!(controller.get_highlighted(), Some(expected.into()));
        }
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(Vec::new()))
        );
    }

    struct ScrollingExample(ListboxController, ScrollHandle);

    impl Render for ScrollingExample {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Listbox::with_options(ListboxOptions::default())
                .controller(self.0.clone())
                .virtual_focus(true)
                .aria_label("Options")
                .h(px(100.))
                .overflow_y_scroll()
                .scroll_handle(&self.1)
                .children((0..40).map(|index| {
                    ListboxItem::new(index.to_string())
                        .h(px(28.))
                        .child(index.to_string())
                }))
        }
    }

    #[gpui::test]
    fn end_and_home_scroll_the_focused_row_into_view(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let scroll = ScrollHandle::new();
        let (_, cx) =
            cx.add_window_view(|_, _| ScrollingExample(controller.clone(), scroll.clone()));
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("end");
        crate::testing::settle(cx);
        assert_eq!(controller.get_highlighted(), Some("39".into()));
        let end_offset = scroll.offset().y;
        assert!(end_offset < px(0.));
        cx.simulate_keystrokes("home");
        crate::testing::settle(cx);
        assert_eq!(controller.get_highlighted(), Some("0".into()));
        assert!(scroll.offset().y > end_offset);
    }

    #[gpui::test]
    fn controller_sets_clears_and_selects_every_enabled_item(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| Multiple(controller.clone(), false));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(controller.select_all(ListboxChangeOptions::default(), cx));
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(
                    ["basil", "cheese", "onion"].map(Value::from).into()
                ))
            );
            assert!(!controller.select_all(ListboxChangeOptions::default(), cx));
            assert!(controller.clear(ListboxChangeOptions::default(), cx));
            assert!(!controller.clear(ListboxChangeOptions::default(), cx));
            assert!(controller.set_value(
                ListboxValue::Multiple(vec!["onion".into()]),
                ListboxChangeOptions::default(),
                cx
            ));
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec!["onion".into()]))
            );
        });
    }

    #[gpui::test]
    fn external_highlight_remembers_the_next_tab_stop(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| Multiple(controller.clone(), false));
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(!controller.highlight(Some(&"olive".into()), window, cx));
            assert!(controller.highlight(Some(&"onion".into()), window, cx));
            assert!(controller.get_highlighted().is_none());
            controller.focus(window, cx);
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_highlighted(), Some("onion".into()));
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn shift_click_extends_the_native_selection_over_enabled_rows(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| Multiple(controller.clone(), false));
        crate::testing::settle(cx);
        let first = cx.debug_bounds("listbox-item-basil").unwrap().center();
        cx.simulate_click(first, gpui::Modifiers::default());
        let last = cx.debug_bounds("listbox-item-onion").unwrap().center();
        cx.simulate_click(
            last,
            gpui::Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(
                ["basil", "cheese", "onion"].map(Value::from).into()
            )),
        );
    }

    #[test]
    fn native_listbox_reuses_ten_thousand_data_rows_across_navigation() {
        use std::cell::Cell;
        let calls = Rc::new(Cell::new(0));
        let mut options = ListboxOptions::default().item_to_value({
            let calls = calls.clone();
            move |value| {
                calls.set(calls.get() + 1);
                value.get::<SharedString>().unwrap().clone()
            }
        });
        options.items = Some(
            (0..10_000)
                .map(|index| {
                    let value: SharedString = format!("item-{index}").into();
                    crate::lists::ListItem::new(value.clone(), value).into()
                })
                .collect::<Vec<_>>()
                .into(),
        );
        let instance =
            crate::kernel::define_primitive::<ListboxApi>().create("list", options.clone());
        let rows = instance.rows();
        assert_eq!(calls.get(), 10_000);
        let next = instance.rows();
        assert!(Rc::ptr_eq(&rows, &next));
        assert_eq!(step(&next, None, Step::Last, false), Some(9_999));
        assert_eq!(calls.get(), 10_000);
        instance.set_options(
            options.item_to_value(|value| {
                format!("new-{}", value.get::<SharedString>().unwrap()).into()
            }),
        );
        let replaced = instance.rows();
        assert!(!Rc::ptr_eq(&rows, &replaced));
        assert_eq!(replaced[0].key.as_ref(), "new-item-0");
    }

    fn data(items: &[(&'static str, &'static str, bool)]) -> ListData {
        items
            .iter()
            .map(|(value, label, disabled)| {
                let mut item = crate::lists::ListItem::new(*value, *label);
                item.disabled = *disabled;
                item.into()
            })
            .collect::<Vec<_>>()
            .into()
    }

    #[gpui::test]
    fn pending_listbox_restore_keeps_a_newer_string_or_object_write(cx: &mut TestAppContext) {
        for multiple in [false, true] {
            for same_key in [false, true] {
                let mut options = ListboxOptions::default().item_to_value(|value| {
                    value.get::<Person>().map_or_else(
                        || value.get::<SharedString>().expect("string key").clone(),
                        |person| person.0.to_string().into(),
                    )
                });
                options.multiple = multiple;
                options.items = Some(data(&[]));
                let api =
                    crate::kernel::define_primitive::<ListboxApi>().create("l", options.clone());
                cx.update(|cx| {
                    assert!(api.restore_keys(&["2".into()], cx));
                    assert!(api.get_value().values()[0].is_restored_key());

                    let replacement = if same_key {
                        Value::from("2")
                    } else {
                        Value::from(Person(1, "New owner value"))
                    };
                    let next = if multiple {
                        ListboxValue::Multiple(vec![replacement])
                    } else {
                        ListboxValue::Single(Some(replacement))
                    };
                    assert!(api.set_value(next, ListboxChangeOptions::default(), cx));

                    options.items = Some(
                        vec![
                            crate::lists::ListItem::new(Person(1, "Ada"), "Ada").into(),
                            crate::lists::ListItem::new(Person(2, "Grace"), "Grace").into(),
                        ]
                        .into(),
                    );
                    api.set_options(options);
                    api.resolve_restored_values(cx);

                    let selection = api.get_value();
                    assert_eq!(selection.values().len(), 1);
                    assert_eq!(matches!(&selection, ListboxValue::Multiple(_)), multiple);
                    let value = &selection.values()[0];
                    assert!(!value.is_restored_key());
                    if same_key {
                        assert_eq!(value.get::<&str>().copied(), Some("2"));
                    } else {
                        let person = value.get::<Person>().expect("owner's person value");
                        assert_eq!((person.0, person.1), (1, "New owner value"));
                    }
                });
            }
        }
    }

    #[gpui::test]
    fn destroyed_listbox_ignores_queued_restore_resolution(cx: &mut TestAppContext) {
        for multiple in [false, true] {
            let mut options = ListboxOptions::default()
                .item_to_value(|v| v.get::<Person>().unwrap().0.to_string().into());
            options.multiple = multiple;
            options.items = Some(data(&[]));
            let api = crate::kernel::define_primitive::<ListboxApi>().create("l", options.clone());
            let window = cx.add_empty_window();
            window.update(|window, cx| {
                assert!(api.restore_keys(&["2".into()], cx));
                options.items = Some(
                    vec![crate::lists::ListItem::new(Person(2, "Grace"), "Grace").into()].into(),
                );
                api.set_options(options.clone());
                ListboxRootPart::rendered(&api, &Scope::current(), window, cx);
                api.destroy();
                api.set_options(options);
            });
            window.run_until_parked();
            let value = api.get_value();
            assert_eq!(value.values().len(), 1);
            assert!(value.values()[0].is_restored_key());
            assert_eq!(value.values()[0].get::<SharedString>().unwrap(), "2");
        }
    }

    #[gpui::test]
    fn pending_listbox_restore_submits_keys_and_yields_to_an_owner_write(cx: &mut TestAppContext) {
        let mut options = ListboxOptions::default()
            .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into());
        options.name = Some("people".into());
        options.multiple = true;
        options.items = Some(data(&[]));
        let api = crate::kernel::define_primitive::<ListboxApi>().create("l", options.clone());
        let submitted = || {
            let mut form = FormData::default();
            api.entries(&mut form);
            form.get_all("people")
                .into_iter()
                .filter_map(crate::forms::FormValue::as_text)
                .cloned()
                .collect::<Vec<_>>()
        };
        cx.update(|cx| {
            assert!(api.restore_keys(&["2".into(), "1".into()], cx));
            assert_eq!(
                submitted(),
                vec![SharedString::from("2"), SharedString::from("1")]
            );
            options.items =
                Some(vec![crate::lists::ListItem::new(Person(1, "Ada"), "Ada").into()].into());
            api.set_options(options.clone());
            api.resolve_restored_values(cx);
            assert!(api.get_value().values()[0].is_restored_key());
            assert_eq!(
                api.get_value().values()[1].get::<Person>().unwrap().1,
                "Ada"
            );
            assert_eq!(
                submitted(),
                vec![SharedString::from("2"), SharedString::from("1")]
            );
            options.items = Some(
                vec![
                    crate::lists::ListItem::new(Person(1, "Ada"), "Ada").into(),
                    crate::lists::ListItem::new(Person(2, "Grace"), "Grace").into(),
                ]
                .into(),
            );
            api.set_options(options.clone());
            api.resolve_restored_values(cx);
            assert_eq!(
                api.get_value().values()[0].get::<Person>().unwrap().1,
                "Grace"
            );
            assert_eq!(
                submitted(),
                vec![SharedString::from("2"), SharedString::from("1")]
            );
            assert!(api.restore_keys(&["3".into()], cx));
            assert!(api.clear(ListboxChangeOptions::default(), cx));
            options.items =
                Some(vec![crate::lists::ListItem::new(Person(3, "Lin"), "Lin").into()].into());
            api.set_options(options);
            api.resolve_restored_values(cx);
            assert!(submitted().is_empty());
        });
    }

    #[gpui::test]
    fn pending_listbox_restore_retains_unloaded_keys_after_native_toggle(cx: &mut TestAppContext) {
        let options = ListboxOptions {
            multiple: true,
            shared: ListboxSharedOptions {
                name: Some("fruit".into()),
                items: Some(data(&[
                    ("apple", "Apple", false),
                    ("cherry", "Cherry", false),
                ])),
                ..Default::default()
            },
            ..Default::default()
        };
        let api = crate::kernel::define_primitive::<ListboxApi>().create("l", options);
        cx.update(|cx| {
            assert!(api.restore_keys(&["banana".into(), "apple".into()], cx));
            api.choose(
                &"cherry".into(),
                true,
                EventDetails {
                    reason: ListboxValueChangeReason::ItemPress,
                    source: ChangeSource::Mouse,
                    event: None,
                },
                cx,
            );
            let mut form = FormData::default();
            api.entries(&mut form);
            let values: Vec<_> = form
                .get_all("fruit")
                .into_iter()
                .filter_map(crate::forms::FormValue::as_text)
                .map(SharedString::as_ref)
                .collect();
            assert_eq!(values, ["banana", "apple", "cherry"]);
        });
    }

    #[gpui::test]
    fn listbox_keeps_new_values_and_revises_searchable_labels_only(cx: &mut TestAppContext) {
        let mut options = ListboxOptions::default()
            .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into())
            .is_item_equal_to_value(|a, b| {
                a.get::<Person>().unwrap().0 == b.get::<Person>().unwrap().0
            });
        options.items =
            Some(vec![crate::lists::ListItem::new(Person(1, "Ada"), "Ada").into()].into());
        let api = crate::kernel::define_primitive::<ListboxApi>().create("l", options.clone());
        cx.update(|cx| {
            assert!(api.set_value(
                ListboxValue::Single(Some(Person(1, "Ada").into())),
                ListboxChangeOptions::default(),
                cx
            ));
            options.items = Some(
                vec![crate::lists::ListItem::new(Person(1, "Augusta"), "Augusta").into()].into(),
            );
            api.set_options(options);
            let rows = api.rows();
            assert_eq!(rows[0].label.as_ref(), "Augusta");
            assert_eq!(rows[0].key.as_ref(), "1");
            assert_eq!(rows[0].value.get::<Person>().unwrap().1, "Augusta");
            assert!(
                api.context
                    .options()
                    .control
                    .selected(api.get_value().values(), &rows[0].value)
            );
        });
    }

    #[gpui::test]
    fn only_the_innermost_listbox_handles_navigation(cx: &mut TestAppContext) {
        struct Nested(ListboxController, ListboxController);
        impl Render for Nested {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Listbox::with_options(Default::default())
                    .id("outer")
                    .virtual_focus(true)
                    .controller(self.0.clone())
                    .items(data(&[("a", "A", false), ("b", "B", false)]))
                    .child(
                        Listbox::with_options(Default::default())
                            .id("inner")
                            .orientation(Orientation::Horizontal)
                            .virtual_focus(true)
                            .controller(self.1.clone())
                            .items(data(&[("x", "X", false), ("y", "Y", false)])),
                    )
            }
        }
        let outer = create_listbox_controller();
        let inner = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| Nested(outer.clone(), inner.clone()));
        crate::testing::settle(cx);
        cx.update(|window, cx| inner.focus(window, cx));
        let outer_before = outer.get_highlighted();
        cx.simulate_keystrokes("down");
        assert_eq!(outer.get_highlighted(), outer_before);
        cx.simulate_keystrokes("right");
        assert_eq!(inner.get_highlighted(), Some("y".into()));
        cx.update(|window, cx| outer.focus(window, cx));
        assert_eq!(outer.get_highlighted(), Some("a".into()));
        cx.simulate_keystrokes("down");
        assert_eq!(outer.get_highlighted(), Some("b".into()));
    }

    struct KeyboardExample {
        options: ListboxOptions,
    }

    impl Render for KeyboardExample {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Listbox::with_options(self.options.clone())
                .id("test-keyboard-listbox")
                .aria_label("Choices")
        }
    }

    #[gpui::test]
    fn arrows_wrap_enabled_rows_unless_looping_is_off_or_extending(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            let options = ListboxOptions {
                multiple: true,
                shared: ListboxSharedOptions {
                    controller: Some(controller.clone()),
                    virtual_focus: true,
                    items: Some(data(&[
                        ("a", "A", false),
                        ("b", "B", true),
                        ("c", "C", false),
                        ("d", "D", false),
                        ("e", "E", false),
                    ])),
                    ..Default::default()
                },
                ..Default::default()
            };
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        for (keys, expected) in [("up", "e"), ("down", "a"), ("down", "c")] {
            cx.simulate_keystrokes(keys);
            assert_eq!(controller.get_highlighted(), Some(expected.into()));
        }
        cx.simulate_keystrokes("home shift-up");
        assert_eq!(controller.get_highlighted(), Some("a".into()));
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(vec!["a".into()]))
        );
        view.update(cx, |view, cx| {
            view.options.r#loop = false;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("up");
        assert_eq!(controller.get_highlighted(), Some("a".into()));
    }

    #[gpui::test]
    fn shift_down_extends_from_the_focused_row_with_list_navigation(cx: &mut TestAppContext) {
        for virtual_focus in [false, true] {
            let controller = create_listbox_controller();
            let requests = Rc::new(RefCell::new(Vec::new()));
            let recorded = requests.clone();
            let mut page = crate::testing::mount(cx, |_, _| {
                let mut options =
                    ListboxOptions::default().on_value_change(move |value, details| {
                        assert_eq!(details.source, ChangeSource::Keyboard);
                        assert!(matches!(
                            &details.event,
                            Some(InputEvent::Key(e))
                                if e.keystroke.modifiers.shift && e.keystroke.key == "down"
                        ));
                        recorded.borrow_mut().push((value.clone(), details.reason));
                    });
                options.controller = Some(controller.clone());
                options.virtual_focus = virtual_focus;
                options.multiple = true;
                options.items = Some(data(&[
                    ("a", "A", false),
                    ("b", "B", false),
                    ("c", "C", false),
                ]));
                KeyboardExample { options }
            });
            page.context().update(|window, cx| {
                if virtual_focus {
                    controller.focus(window, cx);
                } else {
                    controller.item_focus("a").unwrap().focus(window, cx);
                }
            });
            page.settle();
            let focused = |key: &str, window: &Window| {
                if virtual_focus {
                    controller.root_focus().unwrap().is_focused(window)
                } else {
                    controller.item_focus(key).unwrap().is_focused(window)
                }
            };
            assert!(page.read(|_, window, _| focused("a", window)));
            assert_eq!(controller.get_highlighted(), Some("a".into()));
            assert!(requests.borrow().is_empty());
            page.keys("shift-down");
            let expected = ListboxValue::Multiple(vec!["a".into(), "b".into()]);
            assert_eq!(
                &*requests.borrow(),
                &[(expected.clone(), ListboxValueChangeReason::ListNavigation)]
            );
            assert_eq!(controller.get_value(), Some(expected));
            assert_eq!(controller.get_highlighted(), Some("b".into()));
            assert!(page.read(|_, window, _| focused("b", window)));
        }
    }

    #[gpui::test]
    fn keyboard_ranges_toggle_all_and_emit_changes(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = events.clone();
        let (_, cx) = cx.add_window_view(|_, _| {
            let mut options = ListboxOptions::default()
                .on_value_change(move |value, _| recorded.borrow_mut().push(value.clone()));
            options.controller = Some(controller.clone());
            options.virtual_focus = true;
            options.multiple = true;
            options.items = Some(data(&[
                ("a", "A", false),
                ("b", "B", true),
                ("c", "C", false),
                ("d", "D", false),
                ("e", "E", false),
            ]));
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("space space shift-end shift-up ctrl-a ctrl-a");
        assert_eq!(
            &*events.borrow(),
            &[
                vec!["a"],
                vec![],
                vec!["a", "c", "d", "e"],
                vec!["a", "c", "d"],
                vec!["a", "c", "d", "e"],
                vec![],
            ]
            .map(|keys| ListboxValue::Multiple(keys.into_iter().map(Value::from).collect()))
        );
    }

    #[gpui::test]
    fn manual_navigation_keeps_range_anchor_until_an_external_write(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            let options = ListboxOptions {
                multiple: true,
                shared: ListboxSharedOptions {
                    controller: Some(controller.clone()),
                    virtual_focus: true,
                    items: Some(data(&[
                        ("a", "A", false),
                        ("b", "B", false),
                        ("c", "C", false),
                        ("d", "D", false),
                    ])),
                    ..Default::default()
                },
                ..Default::default()
            };
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("space down");
        cx.update(|_, cx| assert!(controller.select_all(Default::default(), cx)));
        cx.simulate_keystrokes("shift-down");
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(vec![
                "a".into(),
                "b".into(),
                "c".into()
            ]))
        );
        cx.simulate_keystrokes("shift-down");
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(vec![
                "a".into(),
                "b".into(),
                "c".into(),
                "d".into(),
            ]))
        );

        cx.update(|_, cx| assert!(controller.clear(Default::default(), cx)));
        cx.simulate_keystrokes("up shift-up");
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(vec!["b".into(), "c".into()]))
        );
    }

    #[gpui::test]
    fn acknowledged_ranges_shrink_back_to_their_original_anchor(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let requested = Rc::new(RefCell::new(None));
        let recorded = requested.clone();
        let (view, cx) = cx.add_window_view(|_, _| {
            let mut options = fruit(&controller).on_value_change(move |value, _| {
                recorded.replace(Some(value.clone()));
            });
            options.multiple = true;
            options.value = Some(ListboxValue::Multiple(vec!["apple".into()]));
            options.items = Some(data(&[
                ("apple", "Apple", false),
                ("banana", "Banana", false),
                ("cherry", "Cherry", false),
            ]));
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        for (keys, expected) in [
            ("shift-end", &["apple", "banana", "cherry"][..]),
            ("shift-up", &["apple", "banana"]),
        ] {
            cx.simulate_keystrokes(keys);
            let actual = requested.borrow_mut().take();
            assert_eq!(
                actual,
                Some(ListboxValue::Multiple(
                    expected.iter().copied().map(Value::from).collect()
                ))
            );
            view.update(cx, |view, cx| {
                view.options.value = actual;
                cx.notify();
            });
            crate::testing::settle(cx);
        }
    }

    fn fruit(controller: &ListboxController) -> ListboxOptions {
        ListboxOptions {
            default_value: Some(ListboxValue::Single(Some("apple".into()))),
            shared: ListboxSharedOptions {
                controller: Some(controller.clone()),
                items: Some(data(&[
                    ("apple", "Apple", false),
                    ("banana", "Banana", true),
                    ("cherry", "Cherry", false),
                ])),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[gpui::test]
    fn listbox_subscriptions_follow_both_moving_rows_once_and_keep_selection_live(
        cx: &mut TestAppContext,
    ) {
        use crate::kernel::{BaseSlotProps, part_state, subscribe};
        let controller = create_listbox_controller();
        let mut page = crate::testing::mount(cx, |_, _| {
            let mut options = fruit(&controller);
            options.virtual_focus = true;
            options.activation = Some(ListboxActivation::Manual);
            KeyboardExample { options }
        });
        page.context()
            .update(|window, cx| controller.focus(window, cx));
        page.settle();
        let api = controller.0.instance().unwrap();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (items, _guards) = page.context().update(|_, cx| {
            let root = api
                .part::<(), ListboxState>("root", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            let events = changes.clone();
            let mut guards = vec![subscribe(&root, move |_| events.borrow_mut().push("root"))];
            let items = ["apple", "banana", "cherry"].map(|key| {
                let props = api.context.props::<ListboxItemProps>("item", key).unwrap();
                let item = api
                    .part::<_, ListboxItemState>(
                        "item",
                        BaseSlotProps {
                            id: Some(key.into()),
                        },
                        props,
                        cx,
                    )
                    .unwrap();
                let events = changes.clone();
                guards.push(subscribe(&item, move |_| events.borrow_mut().push(key)));
                item
            });
            (items, guards)
        });
        assert!(part_state(&items[0]).highlighted);
        page.keys("down");
        assert!(part_state(&items[2]).highlighted);
        assert!(!part_state(&items[0]).highlighted);
        let mut heard = changes.take();
        heard.sort_unstable();
        assert_eq!(heard, ["apple", "cherry", "root"]);
        page.keys("enter");
        assert!(part_state(&items[2]).selected);
        assert!(!part_state(&items[0]).selected);
        for key in ["apple", "cherry", "root"] {
            assert_eq!(
                changes.borrow().iter().filter(|item| **item == key).count(),
                1
            );
        }
    }

    #[gpui::test]
    fn public_listbox_restore_respects_owner_and_form_guards(cx: &mut TestAppContext) {
        struct Guarded(ListboxOptions, bool);
        impl Render for Guarded {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                crate::field::Field::new()
                    .disabled(self.1)
                    .child(Listbox::with_options(self.0.clone()).aria_label("Choices"))
            }
        }
        for multiple in [false, true] {
            for guard in ["disabled", "read-only", "form"] {
                let controller = create_listbox_controller();
                let (_, cx) = cx.add_window_view(|_, _| {
                    let mut options = fruit(&controller);
                    options.default_value = None;
                    options.multiple = multiple;
                    options.disabled = guard == "disabled";
                    options.read_only = guard == "read-only";
                    Guarded(options, guard == "form")
                });
                let value = if multiple {
                    ListboxValue::Multiple(vec!["cherry".into()])
                } else {
                    ListboxValue::Single(Some("cherry".into()))
                };
                let options = ListboxChangeOptions {
                    reason: Some(ListboxValueChangeReason::Restore),
                    event: None,
                };
                cx.update(|_, cx| assert!(!controller.set_value(value, options, cx), "{guard}"));
                let empty = if multiple {
                    ListboxValue::Multiple(vec![])
                } else {
                    ListboxValue::Single(None)
                };
                assert_eq!(controller.get_value(), Some(empty));
            }
        }
    }

    #[gpui::test]
    fn listbox_controller_no_ops_and_guards_preserve_the_initiating_key(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| {
            let mut options = fruit(&controller);
            options.on_value_change = Some(Rc::new({
                let changes = changes.clone();
                move |value, details| {
                    changes.borrow_mut().push((value.clone(), details.reason, details.source,
                        matches!(&details.event, Some(InputEvent::Key(key)) if key.keystroke.key == "space")));
                }
            }));
            KeyboardExample { options }
        });
        let cherry = ListboxValue::Single(Some("cherry".into()));
        cx.update(|_, cx| {
            let options = ListboxChangeOptions {
                reason: Some(ListboxValueChangeReason::ItemPress),
                event: Some(InputEvent::Key(gpui::KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("space").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                })),
            };
            assert!(controller.set_value(cherry.clone(), options.clone(), cx));
            assert!(!controller.set_value(cherry.clone(), options, cx));
            assert!(controller.clear(Default::default(), cx));
            assert!(!controller.clear(Default::default(), cx));
            assert!(!controller.select_all(Default::default(), cx));
        });
        assert_eq!(
            *changes.borrow(),
            [
                (
                    cherry.clone(),
                    ListboxValueChangeReason::ItemPress,
                    ChangeSource::Keyboard,
                    true
                ),
                (
                    ListboxValue::Single(None),
                    ListboxValueChangeReason::Imperative,
                    ChangeSource::Programmatic,
                    false
                ),
            ]
        );
        for (disabled, read_only) in [(true, false), (false, true)] {
            view.update(cx, |view, cx| {
                view.options.disabled = disabled;
                view.options.read_only = read_only;
                cx.notify();
            });
            cx.run_until_parked();
            cx.update(|_, cx| {
                let restore = ListboxChangeOptions {
                    reason: Some(ListboxValueChangeReason::Restore),
                    event: None,
                };
                assert!(!controller.set_value(cherry.clone(), restore, cx));
                assert_eq!(controller.get_value(), Some(ListboxValue::Single(None)));
            });
        }
        assert_eq!(changes.borrow().len(), 2);
    }

    #[gpui::test]
    fn select_all_retains_existing_object_for_a_matching_key(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            let mut options = ListboxOptions::default()
                .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into())
                .is_item_equal_to_value(|item, value| {
                    item.get::<Person>().unwrap().1 == value.get::<Person>().unwrap().1
                });
            options.controller = Some(controller.clone());
            options.multiple = true;
            options.name = Some("person".into());
            options.default_value =
                Some(ListboxValue::Multiple(vec![Person(1, "Stored Ada").into()]));
            options.items = Some(
                vec![
                    crate::lists::ListItem::new(Person(1, "Live Ada"), "Ada").into(),
                    crate::lists::ListItem::new(Person(2, "Grace"), "Grace").into(),
                ]
                .into(),
            );
            KeyboardExample { options }
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(controller.select_all(Default::default(), cx));
            assert!(!controller.select_all(Default::default(), cx));
            let selected = controller.get_value().unwrap();
            assert_eq!(
                selected
                    .values()
                    .iter()
                    .map(|value| value.get::<Person>().unwrap().1)
                    .collect::<Vec<_>>(),
                ["Stored Ada", "Grace"]
            );
            let mut form = FormData::default();
            controller.0.instance().unwrap().entries(&mut form);
            assert_eq!(
                form.get_all("person")
                    .into_iter()
                    .filter_map(crate::forms::FormValue::as_text)
                    .map(SharedString::as_ref)
                    .collect::<Vec<_>>(),
                ["1", "2"]
            );
        });
    }

    #[gpui::test]
    fn single_selection_follows_keyboard_navigation_and_typeahead(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| KeyboardExample {
            options: fruit(&controller),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("cherry".into())))
        );
        cx.simulate_keystrokes("a");
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("apple".into())))
        );
    }

    #[gpui::test]
    fn native_option_focus_follows_navigation_and_recovers_on_filter(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, _| KeyboardExample {
            options: fruit(&controller),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        cx.update(|window, _| assert!(controller.item_focus("cherry").unwrap().is_focused(window)));
        view.update(cx, |view, cx| {
            view.options.items = Some(data(&[("apple", "Apple", false)]));
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, _| assert!(controller.root_focus().unwrap().is_focused(window)));
        cx.simulate_keystrokes("home");
        cx.update(|window, _| assert!(controller.item_focus("apple").unwrap().is_focused(window)));
    }

    #[gpui::test]
    fn external_option_focus_moves_the_highlight(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| KeyboardExample {
            options: fruit(&controller),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.item_focus("cherry").unwrap().focus(window, cx));
        crate::testing::settle(cx);
        assert_eq!(controller.get_highlighted(), Some("cherry".into()));
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("apple".into())))
        );
    }

    #[gpui::test]
    fn read_only_browsing_and_replacement_preserve_selection(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            let mut options = fruit(&controller);
            options.read_only = true;
            options.virtual_focus = true;
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down enter");
        assert_eq!(controller.get_highlighted(), Some("cherry".into()));
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("apple".into())))
        );
        view.update(cx, |view, cx| {
            view.options.items = Some(data(&[("apple", "A new apple label", false)]));
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("apple".into())))
        );
    }

    #[gpui::test]
    fn canceled_listbox_press_moves_focus_without_changing_value(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (_, cx) = cx.add_window_view(|_, _| KeyboardExample {
            options: fruit(&controller).on_value_change(move |value, details| {
                recorded.borrow_mut().push(value.clone());
                details.cancel();
            }),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down enter");
        assert_eq!(controller.get_highlighted(), Some("cherry".into()));
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("apple".into())))
        );
        assert!(!requests.borrow().is_empty());
    }

    #[gpui::test]
    fn controlled_listbox_requests_value_before_owner_acknowledges(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (view, cx) = cx.add_window_view(|_, _| {
            let mut options = fruit(&controller).on_value_change(move |value, details| {
                recorded.borrow_mut().push((value.clone(), details.reason));
            });
            options.value = Some(ListboxValue::Single(Some("apple".into())));
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("apple".into())))
        );
        assert_eq!(
            &*requests.borrow(),
            &[(
                ListboxValue::Single(Some("cherry".into())),
                ListboxValueChangeReason::ListNavigation
            )]
        );
        view.update(cx, |view, cx| {
            view.options.value = Some(ListboxValue::Single(Some("cherry".into())));
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("cherry".into())))
        );
        assert_eq!(requests.borrow().len(), 1);
    }

    #[gpui::test]
    fn form_reset_restores_default_selection_after_replacement(cx: &mut TestAppContext) {
        let mut options = fruit(&create_listbox_controller());
        options.name = Some("fruit".into());
        let api = crate::kernel::define_primitive::<ListboxApi>().create("l", options.clone());
        let (_, cx) = cx.add_window_view(|_, _| KeyboardExample {
            options: ListboxOptions::default(),
        });
        cx.update(|window, cx| {
            assert!(api.set_value(
                ListboxValue::Single(Some("cherry".into())),
                ListboxChangeOptions::default(),
                cx
            ));
            options.items = Some(data(&[
                ("cherry", "Cherry", false),
                ("apple", "Apple", false),
            ]));
            options.disabled = true;
            api.set_options(options.clone());
            api.reset(window, cx);
            options.disabled = false;
            api.set_options(options);
            let mut form = FormData::default();
            api.entries(&mut form);
            assert_eq!(
                form.get("fruit").and_then(crate::forms::FormValue::as_text),
                Some(&SharedString::from("apple"))
            );
        });
    }

    #[gpui::test]
    fn mounted_reset_uses_latest_explicit_default_when_owners_omit_it(cx: &mut TestAppContext) {
        use crate::form::{Form, FormController};

        struct Page(FormController, ListboxOptions);

        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Form::new()
                    .controller(&self.0)
                    .child(Listbox::with_options(self.1.clone()).aria_label("Fruit"))
            }
        }

        for multiple in [false, true] {
            let value = |keys: &[&'static str]| {
                if multiple {
                    ListboxValue::Multiple(keys.iter().copied().map(Value::from).collect())
                } else {
                    ListboxValue::Single(keys.first().copied().map(Value::from))
                }
            };
            let form = FormController::new();
            let controller = create_listbox_controller();
            let resets = Rc::new(RefCell::new(Vec::new()));
            let recorded = resets.clone();
            let (view, cx) = cx.add_window_view(|_, _| {
                let mut options = fruit(&controller).on_value_change(move |value, details| {
                    if details.reason == ListboxValueChangeReason::Reset {
                        assert!(details.event.is_none());
                        recorded.borrow_mut().push(value.clone());
                    }
                });
                options.multiple = multiple;
                options.default_value = Some(value(&["apple"]));
                Page(form.clone(), options)
            });
            crate::testing::settle(cx);
            assert_eq!(controller.get_value(), Some(value(&["apple"])));

            view.update(cx, |page, cx| {
                page.1.default_value = Some(value(&["cherry"]));
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(controller.get_value(), Some(value(&["apple"])));
            assert!(resets.borrow().is_empty());

            view.update(cx, |page, cx| {
                page.1.default_value = None;
                page.1.value = Some(value(&["apple"]));
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| form.reset(window, cx));
            assert_eq!(controller.get_value(), Some(value(&["apple"])));
            assert!(resets.borrow().is_empty());

            view.update(cx, |page, cx| {
                page.1.value = None;
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| form.reset(window, cx));
            assert_eq!(controller.get_value(), Some(value(&["cherry"])));
            assert_eq!(&*resets.borrow(), &[value(&["cherry"])]);

            view.update(cx, |page, cx| {
                page.1.default_value = Some(value(&[]));
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(controller.get_value(), Some(value(&["cherry"])));
            view.update(cx, |page, cx| {
                page.1.default_value = None;
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| form.reset(window, cx));
            assert_eq!(controller.get_value(), Some(value(&[])));
            assert_eq!(&*resets.borrow(), &[value(&["cherry"]), value(&[])]);
        }
    }

    #[gpui::test]
    fn mounted_listbox_tracks_owner_add_remove_and_reorder_in_accessibility_and_form(
        cx: &mut TestAppContext,
    ) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            let mut options = fruit(&controller);
            options.multiple = true;
            options.name = Some("topping".into());
            options.items = Some(data(&[
                ("basil", "Basil", false),
                ("cheese", "Cheese", false),
                ("olive", "Olive", false),
            ]));
            options.default_value = None;
            options.value = Some(ListboxValue::Multiple(vec!["basil".into()]));
            KeyboardExample { options }
        });
        cx.simulate_accessibility_activation();
        for values in [
            &["basil"][..],
            &["basil", "cheese"],
            &["cheese"],
            &["basil", "cheese", "olive"],
            &["olive", "cheese", "basil"],
        ] {
            view.update(cx, |view, cx| {
                view.options.value = Some(ListboxValue::Multiple(
                    values.iter().map(|&value| value.into()).collect(),
                ));
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(
                    values.iter().map(|&value| value.into()).collect()
                ))
            );
            cx.update(|window, _| {
                let tree: serde_json::Value =
                    serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
                let nodes = tree["nodes"].as_object().unwrap();
                for (key, label) in [("basil", "Basil"), ("cheese", "Cheese"), ("olive", "Olive")] {
                    assert!(nodes.values().any(|node| {
                        node["aria"]["label"] == label
                            && node["aria"]["selected"] == values.contains(&key)
                    }));
                }

                let mut form = FormData::default();
                controller.0.instance().unwrap().entries(&mut form);
                let entries: Vec<_> = form
                    .get_all("topping")
                    .into_iter()
                    .filter_map(crate::forms::FormValue::as_text)
                    .map(SharedString::as_ref)
                    .collect();
                assert_eq!(entries, values);
            });
        }
    }

    #[gpui::test]
    fn mounted_listbox_matches_new_owner_objects_to_rows_by_custom_equality(
        cx: &mut TestAppContext,
    ) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            let mut options = ListboxOptions::default()
                .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into())
                .is_item_equal_to_value(|item, selected| {
                    item.get::<Person>().unwrap().0 == selected.get::<Person>().unwrap().0
                });
            options.controller = Some(controller.clone());
            options.multiple = true;
            options.name = Some("plan".into());
            options.items = Some(
                vec![
                    crate::lists::ListItem::new(Person(1, "Free row"), "Free").into(),
                    crate::lists::ListItem::new(Person(2, "Pro row"), "Pro").into(),
                ]
                .into(),
            );
            options.value = Some(ListboxValue::Multiple(vec![Person(1, "From owner").into()]));
            KeyboardExample { options }
        });
        cx.simulate_accessibility_activation();
        for pro in [false, true] {
            if pro {
                view.update(cx, |view, cx| {
                    view.options.value = Some(ListboxValue::Multiple(vec![
                        Person(1, "From owner").into(),
                        Person(2, "Also from owner").into(),
                    ]));
                    cx.notify();
                });
            }
            crate::testing::settle(cx);
            cx.update(|window, _| {
                let tree: serde_json::Value =
                    serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
                let nodes = tree["nodes"].as_object().unwrap();
                assert!(nodes.values().any(|node| {
                    node["aria"]["label"] == "Free" && node["aria"]["selected"] == true
                }));
                assert!(nodes.values().any(|node| {
                    node["aria"]["label"] == "Pro" && node["aria"]["selected"] == pro
                }));
                let mut form = FormData::default();
                controller.0.instance().unwrap().entries(&mut form);
                let entries: Vec<_> = form
                    .get_all("plan")
                    .into_iter()
                    .filter_map(crate::forms::FormValue::as_text)
                    .map(SharedString::as_ref)
                    .collect();
                assert_eq!(entries, if pro { &["1", "2"][..] } else { &["1"] });
            });
        }
    }

    #[gpui::test]
    fn mounted_key_only_options_use_data_values_for_state_press_and_form_submission(
        cx: &mut TestAppContext,
    ) {
        use crate::form::{Form, FormController};
        use std::cell::Cell;

        struct Plans {
            form: FormController,
            listbox: ListboxController,
            items: ListData,
            changes: Rc<Cell<usize>>,
            submitted: Rc<RefCell<Option<FormData>>>,
        }

        impl gpui::Render for Plans {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let changes = self.changes.clone();
                let submitted = self.submitted.clone();
                let mut options = ListboxOptions::default()
                    .item_to_value(|value| value.get::<Person>().unwrap().0.to_string().into())
                    .is_item_equal_to_value(|item, selected| {
                        item.get::<Person>().unwrap().0 == selected.get::<Person>().unwrap().0
                    })
                    .on_value_change(move |_, _| changes.set(changes.get() + 1));
                options.multiple = true;
                options.items = Some(self.items.clone());
                options.default_value = Some(ListboxValue::Multiple(vec![
                    Person(2, "Existing selection").into(),
                ]));
                Form::new()
                    .controller(&self.form)
                    .on_submit(move |data, _, _| {
                        submitted.replace(Some(data.clone()));
                    })
                    .child(
                        Listbox::with_options(options)
                            .name("plans")
                            .controller(self.listbox.clone())
                            .children(["1", "2", "3"].map(|key| {
                                ListboxItem::new(key)
                                    .w(px(120.))
                                    .h(px(30.))
                                    .child(
                                        gpui::div()
                                            .size_full()
                                            .debug_selector(move || format!("plan-{key}")),
                                    )
                                    .child(ListboxItemIndicator::new(false))
                            })),
                    )
            }
        }

        let form = FormController::new();
        let controller = create_listbox_controller();
        let changes = Rc::new(Cell::new(0));
        let submitted = Rc::new(RefCell::new(None));
        let mut page = crate::testing::mount(cx, |_, _| Plans {
            form: form.clone(),
            listbox: controller.clone(),
            items: vec![
                crate::lists::ListItem::new(Person(1, "Free row"), "Free").into(),
                crate::lists::ListItem::new(Person(2, "Pro row"), "Pro").into(),
                crate::lists::ListItem::new(Person(3, "Disabled row"), "Disabled")
                    .disabled(true)
                    .into(),
            ]
            .into(),
            changes: changes.clone(),
            submitted: submitted.clone(),
        });
        let tree = page.accessibility_tree().unwrap();
        let aria = |label| {
            &tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["label"] == label)
                .unwrap()["aria"]
        };
        assert_eq!(aria("Free")["selected"], false);
        assert_eq!(aria("Pro")["selected"], true);
        assert_eq!(aria("Disabled")["selected"], false);

        let disabled = page.part("plan-3").unwrap();
        page.click(disabled, Default::default());
        assert_eq!(changes.get(), 0);
        let free = page.part("plan-1").unwrap();
        page.click(free, Default::default());
        assert_eq!(changes.get(), 1);
        let value = controller.get_value().unwrap();
        let values: Vec<_> = value
            .values()
            .iter()
            .map(|value| {
                let person = value.get::<Person>().unwrap();
                (person.0, person.1)
            })
            .collect();
        assert_eq!(values, [(2, "Existing selection"), (1, "Free row")]);

        page.context().update(|window, cx| form.submit(window, cx));
        let submitted = submitted.borrow();
        let entries: Vec<_> = submitted
            .as_ref()
            .unwrap()
            .get_all("plans")
            .into_iter()
            .filter_map(crate::forms::FormValue::as_text)
            .map(SharedString::as_ref)
            .collect();
        assert_eq!(entries, ["2", "1"]);
    }

    #[gpui::test]
    fn two_native_mounts_of_one_row_publish_one_highlight_and_value_change(
        cx: &mut TestAppContext,
    ) {
        use std::cell::Cell;

        struct Duplicate {
            listbox: ListboxController,
            highlights: Rc<Cell<usize>>,
            changes: Rc<Cell<usize>>,
        }

        impl gpui::Render for Duplicate {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let highlights = self.highlights.clone();
                let changes = self.changes.clone();
                Listbox::with_options(ListboxOptions::default().on_value_change(move |_, _| {
                    changes.set(changes.get() + 1);
                }))
                .virtual_focus(true)
                .controller(self.listbox.clone())
                .on_highlight(move |value, _| {
                    if value.is_some() {
                        highlights.set(highlights.get() + 1);
                    }
                })
                .children(["first-row", "second-row"].map(|id| {
                    ListboxItem::new("shared")
                        .id(id)
                        .w(px(120.))
                        .h(px(25.))
                        .child(
                            gpui::div()
                                .size_full()
                                .debug_selector(move || id.into())
                                .child("Shared"),
                        )
                }))
            }
        }

        let listbox = create_listbox_controller();
        let highlights = Rc::new(Cell::new(0));
        let changes = Rc::new(Cell::new(0));
        let mut page = crate::testing::mount(cx, |_, _| Duplicate {
            listbox: listbox.clone(),
            highlights: highlights.clone(),
            changes: changes.clone(),
        });
        assert_eq!((highlights.get(), changes.get()), (0, 0));
        for name in ["second-row", "first-row"] {
            let at = page.part(name).unwrap();
            page.click(at, Default::default());
            page.settle();
            assert_eq!(
                listbox.get_value(),
                Some(ListboxValue::Single(Some("shared".into())))
            );
            assert_eq!((highlights.get(), changes.get()), (1, 1));
        }
    }

    #[gpui::test]
    fn accessibility_reports_selection_and_virtual_focus(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            let mut options = fruit(&controller);
            options.virtual_focus = true;
            options.activation = Some(ListboxActivation::Manual);
            KeyboardExample { options }
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        cx.update(|window, _| {
            use serde_json::Value;
            let tree: Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            assert!(nodes.values().any(|node| node["aria"]["role"] == "ListBox"));
            assert!(
                nodes.values().any(
                    |node| node["aria"]["label"] == "Apple" && node["aria"]["selected"] == true
                )
            );
            assert!(
                nodes
                    .values()
                    .any(|node| node["aria"]["label"] == "Cherry"
                        && node["aria"]["selected"] == false)
            );
            assert!(controller.root_focus().unwrap().is_focused(window));
            assert_eq!(controller.get_highlighted(), Some("cherry".into()));
        });
    }

    #[gpui::test]
    fn pages_count_enabled_rows_and_stop_at_the_edge(cx: &mut TestAppContext) {
        let controller = create_listbox_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            let options = ListboxOptions {
                shared: ListboxSharedOptions {
                    controller: Some(controller.clone()),
                    virtual_focus: true,
                    items: Some(
                        (0..50)
                            .map(|index| {
                                let key: SharedString = format!("row-{index}").into();
                                let mut item = crate::lists::ListItem::new(key.clone(), key);
                                item.disabled = index % 2 == 1;
                                item.into()
                            })
                            .collect::<Vec<_>>()
                            .into(),
                    ),
                    ..Default::default()
                },
                ..Default::default()
            };
            KeyboardExample { options }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("pageup");
        assert_eq!(controller.get_highlighted(), Some("row-0".into()));
        cx.simulate_keystrokes("pagedown");
        assert_eq!(controller.get_highlighted(), Some("row-20".into()));
        cx.simulate_keystrokes("pagedown pagedown");
        assert_eq!(controller.get_highlighted(), Some("row-48".into()));
    }
    struct Stops {
        options: ListboxOptions,
        before: gpui::FocusHandle,
        after: gpui::FocusHandle,
        show_last: bool,
        mounted: bool,
    }

    impl Render for Stops {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .child(gpui::div().id("before").track_focus(&self.before))
                .when(self.mounted, |page| {
                    page.child(
                        Listbox::with_options(self.options.clone())
                            .id("stops")
                            .child(ListboxItem::new("banana").disabled(true).child("Banana"))
                            .child(ListboxItem::new("apple").child("Apple"))
                            .when(self.show_last, |list| {
                                list.child(ListboxItem::new("cherry").child("Cherry"))
                            }),
                    )
                })
                .child(gpui::div().id("after").track_focus(&self.after))
        }
    }

    fn stops(controller: &ListboxController, cx: &mut App) -> Stops {
        let mut options = fruit(controller);
        options.default_value = Some(ListboxValue::Single(Some("cherry".into())));
        Stops {
            options,
            before: cx.focus_handle().tab_stop(true),
            after: cx.focus_handle().tab_stop(true),
            show_last: true,
            mounted: true,
        }
    }

    #[gpui::test]
    fn listbox_programmatic_highlight_preserves_external_focus_and_selection(
        cx: &mut TestAppContext,
    ) {
        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, cx| stops(&controller, cx));
        crate::testing::settle(cx);
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        let focus_callback = Rc::new(std::cell::Cell::new(false));
        let _watch = view.update_in(cx, |page, window, cx| {
            controller.focus(window, cx);
            assert!(controller.item_focus("cherry").unwrap().is_focused(window));
            assert!(controller.highlight(Some(&"apple".into()), window, cx));
            assert_eq!(controller.get_highlighted(), Some("apple".into()));
            assert!(controller.item_focus("apple").unwrap().is_focused(window));
            assert!(!controller.highlight(Some(&"apple".into()), window, cx));
            assert!(!controller.highlight(Some(&"banana".into()), window, cx));
            assert!(!controller.highlight(Some(&"missing".into()), window, cx));
            let controller = controller.clone();
            let focus_callback = focus_callback.clone();
            cx.on_focus(&page.after, window, move |page, window, cx| {
                assert!(controller.highlight(Some(&"apple".into()), window, cx));
                assert!(controller.get_highlighted().is_none());
                assert!(page.after.is_focused(window));
                focus_callback.set(true);
            })
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        view.update_in(cx, |page, window, cx| page.after.focus(window, cx));
        crate::testing::settle(cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(focus_callback.get());
        view.update_in(cx, |page, window, cx| {
            assert!(controller.get_highlighted().is_none());
            assert!(page.after.is_focused(window));
            assert!(!controller.highlight(None, window, cx));
            controller.focus(window, cx);
            assert!(controller.item_focus("apple").unwrap().is_focused(window));
        });
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Single(Some("cherry".into())))
        );
    }

    #[gpui::test]
    fn listbox_has_one_tab_stop_and_clears_virtual_highlight_on_exit(cx: &mut TestAppContext) {
        for (selected, disabled, virtual_focus, target) in [
            (true, false, false, "cherry"),
            (false, false, false, "apple"),
            (true, false, true, "root"),
            (true, true, false, "after"),
            (true, true, true, "after"),
        ] {
            let controller = create_listbox_controller();
            let (view, cx) = cx.add_window_view(|_, cx| {
                let mut page = stops(&controller, cx);
                page.options.disabled = disabled;
                page.options.virtual_focus = virtual_focus;
                if !selected {
                    page.options.default_value = None;
                }
                page
            });
            crate::testing::settle(cx);
            view.update_in(cx, |page, window, cx| {
                page.before.focus(window, cx);
                window.focus_next(cx);
            });
            crate::testing::settle(cx);
            view.update_in(cx, |page, window, cx| {
                let expected = match target {
                    "root" => controller.root_focus().unwrap(),
                    "after" => page.after.clone(),
                    key => controller.item_focus(key).unwrap(),
                };
                assert!(expected.is_focused(window), "expected {target}");
                if !disabled {
                    window.focus_next(cx);
                    assert!(page.after.is_focused(window));
                }
            });
            crate::testing::settle(cx);
            if virtual_focus {
                assert!(
                    controller.get_highlighted().is_none(),
                    "after leaving {target} {:?}",
                    controller.get_highlighted()
                );
            }
        }
    }

    #[gpui::test]
    fn a_remounted_row_recovers_focus_only_while_the_list_owns_it(cx: &mut TestAppContext) {
        for action in ["stay", "leave", "unmount", "navigate"] {
            let controller = create_listbox_controller();
            let (view, cx) = cx.add_window_view(|_, cx| stops(&controller, cx));
            crate::testing::settle(cx);
            cx.update(|window, cx| controller.focus(window, cx));
            crate::testing::settle(cx);
            cx.update(|window, _| {
                assert!(controller.item_focus("cherry").unwrap().is_focused(window))
            });
            view.update(cx, |page, cx| {
                page.show_last = false;
                cx.notify();
            });
            crate::testing::settle(cx);
            match action {
                "stay" => assert_eq!(controller.get_highlighted(), Some("cherry".into())),
                "leave" => view.update_in(cx, |page, window, cx| page.after.focus(window, cx)),
                "navigate" => cx.simulate_keystrokes("home"),
                _ => view.update(cx, |page, cx| {
                    page.mounted = false;
                    cx.notify();
                }),
            }
            crate::testing::settle(cx);
            view.update(cx, |page, cx| {
                page.show_last = true;
                page.mounted = true;
                cx.notify();
            });
            crate::testing::settle(cx);
            view.update_in(cx, |page, window, _| {
                assert_eq!(
                    controller.item_focus("cherry").unwrap().is_focused(window),
                    action == "stay",
                    "{action}"
                );
                match action {
                    "leave" => assert!(page.after.is_focused(window)),
                    "navigate" => {
                        assert!(controller.item_focus("apple").unwrap().is_focused(window))
                    }
                    "unmount" => assert!(controller.get_highlighted().is_none()),
                    _ => {}
                }
            });
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn outside_pointer_releases_focus_after_a_listbox_option_scrolls_out(cx: &mut TestAppContext) {
        struct Page(Stops);

        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                gpui::div()
                    .child(
                        gpui::div()
                            .h(gpui::px(36.))
                            .debug_selector(|| "outside-list".to_owned()),
                    )
                    .child(
                        Listbox::with_options(self.0.options.clone())
                            .id("pointer-recovery-list")
                            .child(ListboxItem::new("apple").child("Apple"))
                            .when(self.0.show_last, |list| {
                                list.child(ListboxItem::new("cherry").child("Cherry"))
                            }),
                    )
            }
        }

        let controller = create_listbox_controller();
        let (view, cx) = cx.add_window_view(|_, cx| Page(stops(&controller, cx)));
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        crate::testing::settle(cx);
        assert_eq!(controller.get_highlighted(), Some("cherry".into()));
        view.update(cx, |page, cx| {
            page.0.show_last = false;
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_highlighted(), Some("cherry".into()));
        let outside = cx.debug_bounds("outside-list").unwrap().center();
        cx.simulate_click(outside, gpui::Modifiers::default());
        crate::testing::settle(cx);
        assert!(controller.get_highlighted().is_none());
        view.update(cx, |page, cx| {
            page.0.show_last = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, _| {
            assert!(!controller.item_focus("cherry").unwrap().is_focused(window))
        });
    }

    #[gpui::test]
    fn automatic_listbox_modifier_navigation_moves_focus_without_replacing_selection(
        cx: &mut TestAppContext,
    ) {
        for virtual_focus in [false, true] {
            let controller = create_listbox_controller();
            let (_, cx) = cx.add_window_view(|_, _| {
                let mut options = fruit(&controller);
                options.virtual_focus = virtual_focus;
                options.multiple = true;
                options.default_value = Some(ListboxValue::Multiple(vec!["apple".into()]));
                options.activation = Some(ListboxActivation::Automatic);
                KeyboardExample { options }
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("ctrl-down");
            assert_eq!(controller.get_highlighted(), Some("cherry".into()));
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec!["apple".into()]))
            );
            cx.simulate_keystrokes("ctrl-enter");
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec![
                    "apple".into(),
                    "cherry".into()
                ]))
            );
            cx.simulate_keystrokes("enter");
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec!["cherry".into()]))
            );
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn listbox_taps_toggle_multiple_choices_in_both_activation_modes(cx: &mut TestAppContext) {
        for activation in [ListboxActivation::Automatic, ListboxActivation::Manual] {
            let controller = create_listbox_controller();
            let (_, cx) = cx.add_window_view(|_, _| {
                let mut options = fruit(&controller);
                options.multiple = true;
                options.default_value = None;
                options.activation = Some(activation);
                KeyboardExample { options }
            });
            crate::testing::settle(cx);
            for (index, key) in [
                "listbox-item-cherry",
                "listbox-item-apple",
                "listbox-item-cherry",
            ]
            .into_iter()
            .enumerate()
            {
                let position = cx.debug_bounds(key).unwrap().center();
                for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
                    cx.simulate_event(gpui::TouchEvent {
                        id: gpui::TouchId(index as u64),
                        phase,
                        position,
                        ..Default::default()
                    });
                }
                crate::testing::settle(cx);
                if index == 1 {
                    assert_eq!(
                        controller.get_value(),
                        Some(ListboxValue::Multiple(vec![
                            "cherry".into(),
                            "apple".into()
                        ]))
                    );
                }
            }
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Multiple(vec!["apple".into()]))
            );
        }
    }
}
