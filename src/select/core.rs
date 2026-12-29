//! Select without elements: options, state, API and slots. Values and opening
//! live here, keys and the pointer in `input.rs`, and parts in `slots.rs`.

use super::slots::{SelectItemIconProps, SelectItemProps, SelectTriggerProps};
use crate::{
    field::FieldProps,
    foundation::{
        forms::{Control, FormData, Missing, Validity},
        popup::PopupLayout,
    },
    kernel::{
        Change, ChangeDetails, ChangeOptions, ChangeReason, ChangeSource, Controller, EventDetails,
        InputEvent, PartHandle, Press, Primitive, PrimitiveContext, PrimitiveInstance,
        create_change,
    },
    lists::{
        AsyncOptionsStatus, ListAnnouncement, ListControlOptions, ListData, ListEntry, Listing,
        Row, Step, Value, describe_list, flatten_data, step,
    },
    platform::{PopupGeometry, PositionProps, compute_arrow},
    text::{MatchMode, TextInput, Typeahead, match_ranges, match_segments},
};
use futures_channel::oneshot::{Receiver, Sender, channel};
use gpui::{
    AnyElement, App, Bounds, Entity, FocusHandle, Pixels, Point, SharedString, Size, Subscription,
    Window, point, px,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    rc::{Rc, Weak},
    time::Duration,
};

/// Why and how a select's value, list or search text wants to change.
pub type SelectDetails = ChangeDetails<ChangeReason, InputEvent>;
pub(crate) type Interaction = EventDetails<ChangeReason, InputEvent>;

pub(super) type OnChange<T> = Rc<dyn Fn(&T, &mut SelectDetails, &mut Window, &mut App)>;
pub(super) type IconRender = Rc<dyn Fn() -> AnyElement>;

use crate::kernel::TextChangeDetails;
use crate::lists::{ListFilter, ListHighlightDetails};
use crate::motion::{Presence, PresenceMotion, PresencePhase, animate_in, animate_out};
use gpui::AppContext as _;

/// What an outside press does while the list is open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SelectModal {
    /// It only closes the list.
    #[default]
    Pointer,
    /// It only closes the list, and the rest of the window ignores the pointer.
    Full,
    /// It closes the list and reaches what it hit.
    Off,
}

type Announce = Rc<dyn Fn(&ListAnnouncement) -> Option<SharedString>>;

// How long typing must pause before result counts are said.
const ANNOUNCE_DELAY: Duration = Duration::from_millis(500);

/// How the list presents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SelectPresentation {
    /// Beside the trigger.
    #[default]
    Popover,
    /// As a sheet from the bottom of the window, which keeps the rest of the
    /// window from hearing the pointer.
    Sheet,
    /// A sheet on a small touch screen, else beside the trigger.
    Auto,
}

type ResolveFocus = dyn Fn(&Window, &App) -> Option<FocusHandle>;

/// A target looked up after the content has mounted, or when it closes.
#[derive(Clone)]
pub struct SelectFocusResolver(Rc<ResolveFocus>);

impl SelectFocusResolver {
    /// Read the current target each time focus is requested.
    pub fn new(resolve: impl Fn(&Window, &App) -> Option<FocusHandle> + 'static) -> Self {
        Self(Rc::new(resolve))
    }
}

impl std::fmt::Debug for SelectFocusResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SelectFocusResolver(..)")
    }
}

/// Where focus goes when the list opens.
#[derive(Clone, Debug, Default)]
pub enum SelectInitialFocus {
    /// The selected item, or the search field when there is one.
    #[default]
    Auto,
    /// Focus the search editor even when a touch opened the popup.
    Search,
    /// Focus an option by its public key after it mounts.
    Item(SharedString),
    /// The list itself.
    Content,
    /// Nowhere. It stays where it is.
    None,
    /// A specific element.
    Handle(FocusHandle),
    /// Resolve the current target when focus moves.
    Resolve(SelectFocusResolver),
}

/// Where focus goes when the list closes while focus is inside it.
#[derive(Clone, Debug, Default)]
pub enum SelectFinalFocus {
    /// Back to the trigger, or to the next tab stop if the trigger is disabled.
    #[default]
    Trigger,
    /// Nowhere.
    None,
    /// A specific element.
    Handle(FocusHandle),
    /// Resolve the current target when focus moves.
    Resolve(SelectFocusResolver),
}

/// A dismissal that `dismissible(false)` refused.
pub type SelectDismissAttempt = EventDetails<ChangeReason, InputEvent>;

type OnHighlight = Rc<dyn Fn(Option<&Value>, ListHighlightDetails, &mut Window, &mut App)>;
type OnComplete = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type OnLoadMore = Rc<dyn Fn(&mut Window, &mut App)>;
type OnQuery = Rc<dyn Fn(&SharedString, &mut TextChangeDetails, &mut Window, &mut App)>;
type OnDismissAttempt = Rc<dyn Fn(&SelectDismissAttempt, &mut Window, &mut App)>;

/// The select's options. `Select` takes each as a method.
#[derive(Clone)]
pub struct SelectSharedOptions {
    /// Enable diagnostics for this root.
    pub debug: bool,
    pub(super) bindings: Rc<RefCell<Vec<gpui::WeakEntity<super::SelectBinding>>>>,
    pub(super) list: ListControlOptions,
    /// Opens, closes, reads and sets the select from anywhere. Create one with `createSelectController()`.
    pub controller: Option<Controller<SelectApi>>,
    pub(super) value: Option<Vec<Value>>,
    pub(super) default_value: Vec<Value>,
    pub(super) has_default: bool,
    pub(super) on_value_change: Option<OnChange<Vec<Value>>>,
    /// Whether the list is open. Pass it to control it.
    pub open: Option<bool>,
    /// Whether the list starts open, when uncontrolled.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Runs when the list wants to open or close. `details.reason` says why, and `details.cancel()` stops it.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OnChange<bool>>,
    /// Runs once the list has finished opening or closing, after any animation.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<OnComplete>,
    /// The text in the search field, which filters the list. Pass it to control it. Closing the list empties it.
    pub query: Option<SharedString>,
    /// The search field's text at first, when uncontrolled.
    #[doc(alias = "defaultQuery")]
    pub default_query: SharedString,
    /// Runs when the search field's text wants to change: typing, or closing the list, which empties it.
    #[doc(alias = "onQueryChange")]
    pub on_query_change: Option<OnQuery>,
    /// How a `SelectInput` narrows the list: `"contains"`, `"startsWith"`, a function of the item and the text, whose numeric result also sorts data items, or `false` to keep every item, for results a server already filtered.
    pub filter: ListFilter,
    pub(super) multiple: bool,
    /// The items as data. Renders the list for you, and lets the trigger show labels and find items by typing before the list has ever opened.
    pub items: Option<ListData>,
    /// Items shown instead of `items` while the search field is empty, like recent choices. Groups work, like `{ type: "group", label: "Recent", items }`. Needs `items` and a `SelectInput`.
    #[doc(alias = "emptyItems")]
    pub empty_items: Option<ListData>,
    /// Whether results are loading or failed, for the status and empty parts. Sets `aria-busy` on the list while loading.
    pub status: AsyncOptionsStatus,
    /// Runs when the highlight or scrolling reaches the last item, so the next page can load, like `createAsyncOptions`'s `loadMore`. Not again for the same items, unless the last load failed.
    #[doc(alias = "onLoadMore")]
    pub on_load_more: Option<OnLoadMore>,
    /// What the value shows while nothing is selected.
    pub placeholder: Option<SharedString>,
    /// Inherited page language for localized selection summaries. GPUI has no DOM lang.
    pub locale: Option<SharedString>,
    /// Runs when the highlight moves, with the item's index among the visible items, so a virtualized list can scroll to it.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<OnHighlight>,
    /// Whether arrow keys wrap from the last item to the first.
    pub r#loop: bool,
    /// Keeps focus on the trigger while the list is open, as on a native select: arrow keys, Home, End and typing move the highlight, and the trigger points at the highlighted item with `aria-activedescendant`. A search field in the list still takes focus.
    #[doc(alias = "virtualFocus")]
    pub virtual_focus: bool,
    /// `"pointer"`: an outside press only closes the list. `true`: also locks scroll and makes the rest of the page inert. `false`: outside presses reach what they hit.
    pub modal: SelectModal,
    /// How the list presents. `"sheet"` slides it up from the bottom of the screen, where it can be swiped away, and `"auto"` does that on small touch screens. Decided each time it opens; the server renders `"popover"` for `"auto"`.
    pub presentation: SelectPresentation,
    /// What screen readers hear after typing pauses in the search field, when no `SelectStatus` is rendered. Return null for nothing.
    pub announcement: Option<Announce>,
    /// Disables the select like a native one: it can't be focused or changed, and the value isn't submitted.
    pub disabled: bool,
    /// Keeps the select focusable and its value submitted, but stops changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Blocks form submission until a value is selected, with the browser's own message.
    pub required: bool,
    /// The name the value submits under. Without one, the select submits nothing.
    pub name: Option<SharedString>,
    /// The id of a form to belong to, when the select isn't inside that form.
    pub form: Option<SharedString>,
    /// A hint for the browser's autofill, like `"country"`.
    #[doc(alias = "autoComplete")]
    pub auto_complete: Option<SharedString>,
    /// Whether Escape, an outside press, focus or the window leaving, Android's back gesture and a
    pub dismissible: bool,
    /// Runs when `dismissible` refused a dismissal made on purpose: Escape, an outside press, back or
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<OnDismissAttempt>,
    pub(super) field: FieldProps,
}

/// Options shared by the typed single and multiple root builders.
pub type SelectOptions = SelectSharedOptions;

impl SelectSharedOptions {
    /// Derive an item's key with the root's callback.
    #[must_use]
    #[doc(alias = "itemToValue")]
    pub fn item_to_value(&self, item: &Value) -> SharedString {
        self.list.to_key(item)
    }
    /// Resolve the configured label before consulting mounted labels.
    #[must_use]
    #[doc(alias = "itemToLabel")]
    pub fn item_to_label(&self, item: &Value) -> Option<SharedString> {
        self.list.label(item, || None)
    }
    /// Compare a rendered option with a selected value.
    #[must_use]
    #[doc(alias = "isItemEqualToValue")]
    pub fn is_item_equal_to_value(&self, item: &Value, value: &Value) -> bool {
        self.list.equal(item, value)
    }
}

impl std::fmt::Debug for SelectOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectOptions")
            .field("controller", &self.controller)
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("has_default", &self.has_default)
            .field("open", &self.open)
            .field("default_open", &self.default_open)
            .field("query", &self.query)
            .field("default_query", &self.default_query)
            .field("filter", &self.filter)
            .field("multiple", &self.multiple)
            .field("items", &self.items)
            .field("empty_items", &self.empty_items)
            .field("status", &self.status)
            .field("placeholder", &self.placeholder)
            .field("loop", &self.r#loop)
            .field("virtual_focus", &self.virtual_focus)
            .field("modal", &self.modal)
            .field("presentation", &self.presentation)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("name", &self.name)
            .field("form", &self.form)
            .field("auto_complete", &self.auto_complete)
            .field("dismissible", &self.dismissible)
            .field("field", &self.field)
            .finish_non_exhaustive()
    }
}

impl Default for SelectOptions {
    fn default() -> Self {
        Self {
            debug: false,
            bindings: Default::default(),
            list: ListControlOptions::default(),
            controller: None,
            value: None,
            default_value: Vec::new(),
            has_default: false,
            on_value_change: None,
            open: None,
            default_open: false,
            on_open_change: None,
            on_open_change_complete: None,
            query: None,
            default_query: SharedString::default(),
            on_query_change: None,
            filter: ListFilter::default(),
            multiple: false,
            items: None,
            empty_items: None,
            status: AsyncOptionsStatus::default(),
            on_load_more: None,
            placeholder: None,
            locale: None,
            on_highlight: None,
            r#loop: true,
            virtual_focus: false,
            modal: SelectModal::default(),
            presentation: SelectPresentation::default(),
            announcement: None,
            disabled: false,
            read_only: false,
            required: false,
            name: None,
            form: None,
            auto_complete: None,
            dismissible: true,
            on_dismiss_attempt: None,
            field: FieldProps::default(),
        }
    }
}

// Authored rows and data-rendered rows follow the same filter. An authored
// label can differ from the source text and omit its keywords.
struct FilteredItems {
    options: Weak<SelectOptions>,
    query: SharedString,
    shown: ListData,
    hidden: Rc<HashSet<SharedString>>,
}

// The derived option state belongs to the data set, independently of which
// slice of it the current frame mounts for measurement and interaction.
struct ListingInputs {
    source: ListData,
    empty: Option<ListData>,
    hidden: Option<Rc<HashSet<SharedString>>>,
    shown: ListData,
    pinned: usize,
    value: Vec<Value>,
    list: ListControlOptions,
}

impl PartialEq for ListingInputs {
    fn eq(&self, other: &Self) -> bool {
        fn same<T: ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        self.pinned == other.pinned
            && self.value == other.value
            && same(&self.list.item_to_value, &other.list.item_to_value)
            && same(
                &self.list.is_item_equal_to_value,
                &other.list.is_item_equal_to_value,
            )
            && self.hidden == other.hidden
            && self.empty == other.empty
            && self.source == other.source
            && self.shown == other.shown
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OptionState {
    shown: bool,
    selected: bool,
}

fn data_items(entry: &ListEntry) -> &[crate::lists::ListItem] {
    match entry {
        ListEntry::Item(item) => std::slice::from_ref(item),
        ListEntry::Group { items, .. } => items,
        ListEntry::Separator => &[],
    }
}

impl ListingInputs {
    fn project(&self) -> (BTreeMap<SharedString, OptionState>, usize) {
        let mut listing = BTreeMap::new();
        let size = self.pinned
            + self
                .shown
                .iter()
                .map(|entry| data_items(entry).len())
                .sum::<usize>();
        // Absent keys mean visible and unselected. Without a custom comparator,
        // ordinary selections need only their own keys, even on a large page.
        let mut select = |key| {
            listing.insert(
                key,
                OptionState {
                    shown: true,
                    selected: true,
                },
            );
        };
        if self.list.is_item_equal_to_value.is_none() {
            for item in &self.value {
                select(self.list.to_key(item));
            }
        } else {
            let mut seen = HashSet::new();
            for item in self
                .shown
                .iter()
                .chain(self.source.iter())
                .chain(self.empty.iter().flat_map(|items| items.iter()))
                .flat_map(data_items)
            {
                let key = self.list.to_key(&item.value);
                if seen.insert(key.clone()) && self.list.selected(&self.value, &item.value) {
                    select(key);
                }
            }
        }
        if let Some(hidden) = &self.hidden {
            for key in hidden.iter() {
                listing
                    .entry(key.clone())
                    .and_modify(|entry| entry.shown = false)
                    .or_insert(OptionState {
                        shown: false,
                        selected: false,
                    });
            }
        }
        (listing, size)
    }
}

/// What a select's parts show.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectState {
    pub(super) value: Vec<Value>,
    /// Whether the list is open. Pass it to control it.
    pub open: bool,
    /// The text in the search field, which filters the list. Pass it to control it. Closing the list empties it.
    pub query: SharedString,
    pub(super) highlighted: Option<SharedString>,
    pub(super) listing: Rc<BTreeMap<SharedString, OptionState>>,
    pub(super) listing_size: Option<usize>,
    pub(super) virtual_focus: bool,
    pub(super) group_names: crate::lists::group_labels::Names,
    // Labels the list taught, which stay once their items leave.
    pub(super) labels: Rc<BTreeMap<SharedString, SharedString>>,
}

/// Names the fields of [`SelectState`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectKey {
    /// The selected values.
    Value,
    /// Whether the list is open.
    Open,
    /// The search text.
    Query,
    /// The highlighted item.
    Highlighted,
    /// Visibility, selection and indexed set size of the options.
    Listing,
    /// The labels learned from items.
    Labels,
}

/// Which item takes the highlight once the list opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum InitialHighlight {
    Selected,
    First,
    Last,
}

#[derive(Debug)]
pub(super) struct Closing {
    pub how: Interaction,
    pub return_focus: bool,
}

/// What the content part was last given, which opening and closing read.
#[derive(Debug, Clone, Default)]
pub struct SelectContentProps {
    pub(super) at: PositionProps,
    pub(super) align_item_with_trigger: bool,
    pub(super) initial_focus: SelectInitialFocus,
    pub(super) final_focus: SelectFinalFocus,
    pub(super) keep_mounted: bool,
    pub(super) motion: Option<PresenceMotion>,
    pub(super) scroll_padding: Pixels,
}

/// The text field behind the search part.
#[derive(Debug)]
pub(super) struct SearchField {
    pub input: Entity<TextInput>,
    pub _changes: Subscription,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TriggerPress {
    pub at: Duration,
    pub position: Point<Pixels>,
}

/// The select's API, which its slots and controller call.
pub struct SelectApi {
    pub(super) context: PrimitiveContext<Self>,
    value: Change<SelectState, SelectKey, Vec<Value>>,
    open: Change<SelectState, SelectKey, bool>,
    query: Change<SelectState, SelectKey, SharedString>,
    pub(super) listing: Listing,
    listing_inputs: RefCell<Option<ListingInputs>>,
    filtered: RefCell<Option<Rc<FilteredItems>>>,
    #[cfg(test)]
    pub(super) listing_runs: Cell<usize>,
    pub(super) layout: Rc<PopupLayout>,
    pub(super) content: RefCell<SelectContentProps>,
    pub(super) typeahead: RefCell<Typeahead>,
    pub(super) press: Cell<Option<TriggerPress>>,
    pub(super) pointer: Cell<Option<Point<Pixels>>>,
    pub(super) label: RefCell<Option<SharedString>>,
    headings: crate::lists::group_labels::Headings,
    icons: RefCell<HashMap<SharedString, Rc<SelectItemIconProps>>>,
    // What each item says, and which items each group has, searched or not.
    pub(super) texts: RefCell<HashMap<SharedString, SharedString>>,
    pub(super) members:
        RefCell<HashMap<SharedString, BTreeMap<SharedString, crate::lists::ListItem>>>,
    pub(super) near_trigger: Cell<bool>,
    pub(super) inspecting: Cell<bool>,
    pub(super) shows_icon: Cell<bool>,
    composing_from: RefCell<Option<SharedString>>,
    pub(super) sheet_swipe: RefCell<Option<super::swipe::SwipeGesture>>,
    aborts: RefCell<Vec<gpui::Task<()>>>,
    pub(super) field: RefCell<Option<SearchField>>,
    touched: Cell<bool>,
    pub(super) sheet: Cell<bool>,
    pub(super) announced: RefCell<Option<SharedString>>,
    announcing: RefCell<Option<gpui::Task<()>>>,
    this: RefCell<std::rc::Weak<PrimitiveInstance<SelectApi>>>,
    pub(super) layer: RefCell<Option<crate::platform::NativeLayer>>,
    pub(super) focus_out: RefCell<Option<Subscription>>,
    started: Cell<Option<web_time::Instant>>,
    pending: Cell<Option<InitialHighlight>>,
    closing: RefCell<Option<Closing>>,
    presence: RefCell<Option<(Entity<Presence>, Subscription)>>,
    settled_open: Cell<bool>,
    // Highlight, focus and completion callbacks may close and reopen synchronously.
    open_session: Cell<u64>,
    ready: Cell<bool>,
    reveal: Cell<bool>,
    // The list's height and scroll offset when it last revealed the highlight.
    revealed: Cell<Option<(Pixels, Pixels)>>,
    ends: Cell<(bool, bool)>,
    item_offset: Cell<Option<Pixels>>,
    loaded: Cell<Option<usize>>,
    scrolling: Cell<bool>,
    results: RefCell<Vec<Sender<Interaction>>>,
}

impl std::fmt::Debug for SelectApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectApi")
            .field("context", &self.context)
            .field("value", &self.value)
            .field("open", &self.open)
            .field("query", &self.query)
            .field("listing", &self.listing)
            .field("layout", &self.layout)
            .field("content", &self.content)
            .field("typeahead", &self.typeahead)
            .field("press", &self.press)
            .field("pointer", &self.pointer)
            .field("label", &self.label)
            .field("headings", &self.headings)
            .field("texts", &self.texts)
            .field("members", &self.members)
            .field("near_trigger", &self.near_trigger)
            .field("shows_icon", &self.shows_icon)
            .field("field", &self.field)
            .field("touched", &self.touched)
            .field("sheet", &self.sheet)
            .field("announced", &self.announced)
            .field("announcing", &self.announcing)
            .field("this", &self.this)
            .field("focus_out", &self.focus_out)
            .field("started", &self.started)
            .field("pending", &self.pending)
            .field("closing", &self.closing)
            .field("settled_open", &self.settled_open)
            .field("ready", &self.ready)
            .field("reveal", &self.reveal)
            .field("revealed", &self.revealed)
            .field("ends", &self.ends)
            .field("item_offset", &self.item_offset)
            .field("loaded", &self.loaded)
            .field("scrolling", &self.scrolling)
            .field("results", &self.results)
            .finish_non_exhaustive()
    }
}

impl crate::lists::group_labels::Grouped for SelectApi {
    fn headings(&self) -> &crate::lists::group_labels::Headings {
        &self.headings
    }
    fn set_names(&self, names: crate::lists::group_labels::Names) -> bool {
        self.context
            .store()
            .update(vec![SelectKey::Labels], false, |state| {
                state.group_names = names
            })
    }
}

impl Primitive for SelectApi {
    fn options() -> crate::kernel::PropSchema {
        super::SelectPrimitive::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        super::declared_slots()
    }

    const NAME: &'static str = "select";
    const LIVE: &'static [SelectKey] = &[SelectKey::Highlighted];
    type Options = SelectOptions;
    type State = SelectState;
    type Key = SelectKey;

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options.controller.clone()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("open", o.open.is_some(), o.default_open);
        visit("value", o.value.is_some(), !o.default_value.is_empty());
        visit("query", o.query.is_some(), !o.default_query.is_empty());
    }

    fn state(options: &SelectOptions) -> SelectState {
        SelectState {
            value: options
                .value
                .clone()
                .unwrap_or_else(|| options.default_value.clone()),
            open: options.open.unwrap_or(options.default_open),
            query: options
                .query
                .clone()
                .unwrap_or_else(|| options.default_query.clone()),
            highlighted: None,
            labels: Rc::default(),
            group_names: Rc::default(),
            listing: Rc::default(),
            listing_size: None,
            virtual_focus: false,
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let store = context.store();
        let api = Self {
            context: context.clone(),
            value: create_change(
                store.clone(),
                SelectKey::Value,
                |state| &state.value,
                |state, value| state.value = value,
            ),
            open: create_change(
                store.clone(),
                SelectKey::Open,
                |state| &state.open,
                |state, open| state.open = open,
            ),
            query: create_change(
                store.clone(),
                SelectKey::Query,
                |state| &state.query,
                |state, query| state.query = query,
            ),
            listing: Listing::default(),
            listing_inputs: RefCell::default(),
            filtered: RefCell::default(),
            #[cfg(test)]
            listing_runs: Cell::default(),
            layout: Rc::default(),
            content: RefCell::default(),
            typeahead: RefCell::default(),
            press: Cell::default(),
            pointer: Cell::default(),
            label: RefCell::default(),
            headings: Default::default(),
            icons: RefCell::default(),
            texts: RefCell::default(),
            members: RefCell::default(),
            near_trigger: Cell::default(),
            inspecting: Cell::default(),
            shows_icon: Cell::default(),
            composing_from: RefCell::default(),
            sheet_swipe: RefCell::default(),
            aborts: RefCell::default(),
            field: RefCell::default(),
            touched: Cell::default(),
            sheet: Cell::default(),
            announced: RefCell::default(),
            announcing: RefCell::default(),
            this: RefCell::default(),
            layer: RefCell::default(),
            focus_out: RefCell::default(),
            started: Cell::default(),
            pending: Cell::default(),
            closing: RefCell::default(),
            presence: RefCell::default(),
            settled_open: Cell::default(),
            open_session: Cell::default(),
            ready: Cell::default(),
            reveal: Cell::default(),
            revealed: Cell::default(),
            ends: Cell::default(),
            item_offset: Cell::default(),
            loaded: Cell::default(),
            scrolling: Cell::default(),
            results: RefCell::default(),
        };
        api.sync_controlled();
        api
    }

    fn sync(&self, _: &SelectOptions, _: &PrimitiveContext<Self>) {
        self.sync_controlled();
    }
}

/// An interaction with the source its reason and event give it.
pub(super) fn how(reason: ChangeReason, event: Option<InputEvent>) -> Interaction {
    ChangeOptions {
        event,
        ..Default::default()
    }
    .resolve(reason)
}

impl SelectApi {
    fn sync_controlled(&self) {
        let options = self.options();
        self.value.sync(options.value.clone());
        self.open.sync(options.open);
        self.query.sync(options.query.clone());
    }

    pub(super) fn options(&self) -> Rc<SelectOptions> {
        self.context.options()
    }

    pub(super) fn state(&self) -> SelectState {
        self.context.store().get()
    }

    /// Whether the list is open.
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// The selected values, in the order they were selected.
    pub(super) fn value(&self) -> Vec<Value> {
        self.value.get()
    }

    /// The text in the search field.
    pub(super) fn query(&self) -> SharedString {
        self.query.get()
    }

    pub(super) fn is_disabled(&self) -> bool {
        let options = self.options();
        options.disabled || options.field.disabled
    }

    pub(super) fn is_locked(&self) -> bool {
        self.is_disabled() || self.options().read_only
    }

    pub(super) fn is_virtual(&self) -> bool {
        self.is_searchable() || (self.options().virtual_focus && !self.touched.get())
    }

    /// Whether the list has a search field.
    pub(super) fn is_searchable(&self) -> bool {
        self.context.parts().first("input").is_some()
    }

    // Time since the first call, on the clock tests can move.
    pub(super) fn now(&self, cx: &App) -> Duration {
        let now = cx.background_executor().now();
        let started = self.started.get().unwrap_or(now);
        self.started.set(Some(started));
        now.saturating_duration_since(started)
    }

    pub(super) fn focus_of(&self, slot: &'static str, key: &str, cx: &mut App) -> FocusHandle {
        let key = SharedString::from(key.to_owned());
        self.context.parts().ensure(slot, &key, cx).focus().clone()
    }

    fn focus_of_row(&self, key: &str, cx: &mut App) -> FocusHandle {
        self.focus_of(row_slot(key), key, cx)
    }

    // ---- The list ----

    /// The options in the list: those that rendered, or the data when none has.
    pub(super) fn rows(&self) -> Vec<Row> {
        self.rows_from(self.shown_items().as_ref())
    }

    fn rows_from(&self, shown: Option<&ListData>) -> Vec<Row> {
        let rows = self.listing.rows();
        // Hidden content registers authored parts only. An empty closed
        // mount says nothing about the data available for trigger typeahead.
        let unknown = rows.is_empty() && (!self.is_open() || !self.listing.is_fresh());
        match shown {
            Some(items) if unknown || renders_some(&rows) => {
                flatten_data(items, |value| self.to_key(value))
            }
            _ => rows,
        }
    }

    fn filter_query(&self) -> SharedString {
        self.composing_from
            .borrow()
            .clone()
            .unwrap_or_else(|| self.query())
    }

    fn filtered_items(&self, options: &Rc<SelectOptions>, items: &ListData) -> Rc<FilteredItems> {
        let query = self.filter_query();
        if let Some(cached) = self.filtered.borrow().as_ref()
            && cached.options.as_ptr() == Rc::as_ptr(options)
            && cached.query == query
        {
            return cached.clone();
        }
        let shown = options.filter.filter(items, &query);
        // Authored extras outside both data sources remain visible.
        let mut hidden: HashSet<_> = items
            .iter()
            .chain(options.empty_items.iter().flat_map(|items| items.iter()))
            .flat_map(data_items)
            .map(|item| options.list.to_key(&item.value))
            .collect();
        for item in shown.iter().flat_map(data_items) {
            hidden.remove(&options.list.to_key(&item.value));
        }
        let filtered = Rc::new(FilteredItems {
            options: Rc::downgrade(options),
            shown,
            query,
            hidden: Rc::new(hidden),
        });
        self.filtered.replace(Some(filtered.clone()));
        filtered
    }

    pub(super) fn matches(&self, key: &str, item: &crate::lists::ListItem) -> bool {
        if !self.is_searching() {
            return true;
        }
        let options = self.options();
        let Some(items) = &options.items else {
            return options.filter.scorer(&self.filter_query())(item) > 0.;
        };
        !self.filtered_items(&options, items).hidden.contains(key)
    }

    /// Whether text in the search field narrows the list.
    pub(super) fn is_searching(&self) -> bool {
        self.is_searchable() && self.is_open() && !self.filter_query().trim().is_empty()
    }

    /// The data items to show: `empty_items` until someone searches.
    pub(super) fn shown_items(&self) -> Option<ListData> {
        let options = self.options();
        if self.is_searching()
            && let Some(items) = &options.items
        {
            return Some(self.filtered_items(&options, items).shown.clone());
        }
        self.filtered.take();
        if self.is_searchable()
            && !self.is_searching()
            && let Some(empty) = &options.empty_items
        {
            return Some(empty.clone());
        }
        options.items.clone()
    }

    /// Whether a group has an item that passes the search.
    pub(super) fn group_matches(&self, group: &str) -> bool {
        self.members
            .borrow()
            .get(group)
            .is_none_or(|items| items.iter().any(|(key, item)| self.matches(key, item)))
    }

    /// A label in runs that match the search and runs that don't.
    pub(super) fn segments(&self, label: SharedString) -> Vec<(SharedString, bool)> {
        if !self.is_searching() {
            return vec![(label, false)];
        }
        let ranges = match_ranges(&label, self.filter_query().trim(), MatchMode::Contains);
        match_segments(&label, &ranges)
            .into_iter()
            .map(|segment| (SharedString::from(segment.text.to_owned()), segment.r#match))
            .collect()
    }

    pub(super) fn item_present(&self, handle: &PartHandle, props: &SelectItemProps) -> bool {
        let key = handle.key();
        if self.listing.place(key).is_some() {
            return true;
        }
        // A rendered item already asked the filter when joining this frame.
        if self.context.parts().rendered(handle) {
            return false;
        }
        let label = props
            .label
            .clone()
            .or_else(|| self.listing.label(key))
            .unwrap_or_else(|| key.clone());
        self.matches(
            key,
            &crate::lists::ListItem::new(props.value.clone(), label).disabled(props.disabled),
        )
    }

    fn update_listing(&self, shown: Option<ListData>) -> bool {
        let value = self.value();
        let mounted = self.listing.rows();
        let options = self.options();
        let inputs = shown.map(|shown| ListingInputs {
            source: options.items.clone().unwrap_or_else(|| shown.clone()),
            empty: options.empty_items.clone(),
            hidden: options
                .items
                .as_ref()
                .filter(|_| self.is_searching())
                .map(|items| self.filtered_items(&options, items).hidden.clone()),
            shown,
            pinned: mounted.iter().filter(|row| row.pinned).count(),
            value: value.clone(),
            list: options.list.clone(),
        });
        let virtual_focus = self.is_virtual();
        if inputs.is_some() && *self.listing_inputs.borrow() == inputs {
            if self.state().virtual_focus != virtual_focus {
                self.context
                    .store()
                    .update(vec![SelectKey::Listing], false, |state| {
                        state.virtual_focus = virtual_focus
                    });
            }
            return false;
        }

        #[cfg(test)]
        self.listing_runs.set(self.listing_runs.get() + 1);
        let (listing, size) = if let Some(data) = &inputs {
            let (listing, count) = data.project();
            (listing, Some(count))
        } else {
            let mut listing: BTreeMap<_, _> = mounted
                .into_iter()
                .filter(|row| !row.pinned)
                .map(|row| {
                    (
                        row.key,
                        OptionState {
                            shown: true,
                            selected: self.selected(&value, &row.value),
                        },
                    )
                })
                .collect();
            // A subscribed item can be absent from the viewport, including
            // while its first render and a query change share one turn.
            for part in self.context.parts().registered("item") {
                let key = part.key();
                if !listing.contains_key(key)
                    && let Some(props) = part.props::<SelectItemProps>()
                {
                    let shown = self.item_present(&part, &props);
                    let selected = self.selected(&value, &props.value);
                    if !shown || selected {
                        listing.insert(key.clone(), OptionState { shown, selected });
                    }
                }
            }
            (listing, None)
        };
        self.listing_inputs.replace(inputs);
        let resized = self.state().listing_size != size;
        self.context
            .store()
            .update(vec![SelectKey::Listing], false, |state| {
                state.listing = Rc::new(listing);
                state.listing_size = size;
                state.virtual_focus = virtual_focus;
            });
        resized
    }

    pub(super) fn to_key(&self, value: &Value) -> SharedString {
        self.options().list.to_key(value)
    }

    pub(super) fn selected(&self, values: &[Value], item: &Value) -> bool {
        self.options().list.selected(values, item)
    }

    // Retain the rendering function and its direction setting when an item leaves.
    // GPUI rebuilds closures each frame, so pointer identity cannot signal a change.
    pub(super) fn remember_icon(
        &self,
        key: &SharedString,
        icon: Rc<SelectItemIconProps>,
        cx: &mut App,
    ) {
        let mirror = icon.mirror;
        let previous = self.icons.borrow_mut().insert(key.clone(), icon);
        if previous.is_none_or(|old| old.mirror != mirror)
            && let [value] = self.value().as_slice()
            && self.to_key(value) == *key
        {
            self.context.notify(cx);
        }
    }

    pub(super) fn selected_icon(&self, values: &[Value]) -> Option<Rc<SelectItemIconProps>> {
        let [value] = values else { return None };
        let key = self.to_key(value);
        self.icons.borrow().get(&key).cloned()
    }

    pub(super) fn label_of(&self, value: &Value) -> Option<SharedString> {
        let options = self.options();
        options.list.label(value, || {
            let key = self.to_key(value);
            options
                .items
                .iter()
                .chain(&options.empty_items)
                .find_map(|data| {
                    flatten_data(data, |item| self.to_key(item))
                        .into_iter()
                        .find(|row| row.key == key)
                        .map(|row| row.label)
                })
                .or_else(|| self.listing.label(&key))
                .or_else(|| self.state().labels.get(&key).cloned())
        })
    }

    /// Each selected value's label. A value whose label isn't known yet shows its key.
    pub(super) fn labels(&self) -> Vec<SharedString> {
        let value = self.value();
        value
            .iter()
            .map(|value| {
                self.label_of(value)
                    .unwrap_or_else(|| self.options().list.fallback(value))
            })
            .collect()
    }

    /// Whether the closed list has to lay out out of sight, for a label only its
    /// items know, or for typing on the trigger to find them.
    pub(super) fn needs_list(&self) -> bool {
        let options = self.options();
        if self.content.borrow().keep_mounted || self.value().iter().any(Value::is_restored_key) {
            return true;
        }
        // A controller can be registered with an agent after this frame.
        // Keep explicitly authored items available to check their marks.
        // Hidden mounts never generate children from the data collection.
        if options.controller.is_some()
            && options.items.is_some()
            && !self.is_disabled()
            && (options.on_open_change.is_some() || !options.bindings.borrow().is_empty())
        {
            return true;
        }
        if options.items.is_none() && !self.is_disabled() && self.near_trigger.get() {
            return true;
        }
        let icons = self.icons.borrow();
        self.value().iter().any(|value| {
            self.label_of(value).is_none()
                || (self.shows_icon.get() && !icons.contains_key(&self.to_key(value)))
        })
    }

    fn remember(&self, rows: &[Row]) -> bool {
        let value = self.value();
        let learned: Vec<_> = rows
            .iter()
            .filter(|row| !row.pinned && !row.label.is_empty() && self.selected(&value, &row.value))
            .collect();
        self.context
            .store()
            .update(vec![SelectKey::Labels], false, |state| {
                if learned
                    .iter()
                    .any(|row| state.labels.get(&row.key) != Some(&row.label))
                {
                    let labels = Rc::make_mut(&mut state.labels);
                    labels.extend(
                        learned
                            .iter()
                            .map(|row| (row.key.clone(), row.label.clone())),
                    );
                }
            })
    }

    /// Runs after a frame in which the list laid out, with every option and its
    /// bounds known. `shown` is false when it laid out closed, out of sight.
    pub(super) fn laid_out(&self, shown: bool, window: &mut Window, cx: &mut App) {
        // The deferred layout callback can outlive its root.
        if self.context.is_destroyed() {
            return;
        }
        // A cached view left items out. They join the next frame.
        if self.context.parts().is_partial() {
            self.listing.discard();
            return;
        }
        let data = self.shown_items();
        let rows = self.rows_from(data.as_ref());
        let mut changed = self.listing.changed() | self.remember(&rows);
        if self.options().value.is_none() && self.value().iter().any(Value::is_restored_key) {
            let available = self.agent_rows();
            let mut values = self.value();
            if crate::lists::fill_restored(&mut values, &available) {
                self.context
                    .store()
                    .update(vec![SelectKey::Value], false, |state| state.value = values);
                self.notify_bindings(cx);
                changed = true;
            }
        }
        changed |= self.update_listing(data);
        if shown && self.is_open() {
            let session = self.open_session.get();
            let current = || self.is_open() && self.open_session.get() == session;
            let first_frame = !self.ready.get();
            if let Some(initial) = self.pending.take() {
                self.highlight_initial(initial, &rows, window, cx);
            } else {
                self.keep_highlight(&rows, window, cx);
            }
            if !current() {
                return;
            }
            changed |= first_frame;
            let scroller = self.scroller();
            let scroll = scroller.as_ref().map(|scroller| scroller.scroll());
            let view = scroll.map(|scroll| (scroll.bounds().size.height, scroll.offset().y));
            // Scroll arrows appear once the list has scrolled, and take room from it.
            if self.reveal.take() || self.revealed.get() != view && self.reveals_at(view) {
                changed |= self.reveal_highlighted();
                self.revealed
                    .set(scroll.map(|scroll| (scroll.bounds().size.height, scroll.offset().y)));
            }
            let ends = (self.can_scroll(false), self.can_scroll(true));
            changed |= self.ends.replace(ends) != ends;
            self.ready.set(true);
            if first_frame {
                let focus = self.content.borrow().initial_focus.clone();
                if let SelectInitialFocus::Resolve(resolve) = focus
                    && let Some(handle) = (resolve.0)(window, cx)
                    && current()
                {
                    handle.focus(window, cx);
                }
                if !current() {
                    return;
                }
                self.transition(true, window, cx);
            }
            if current() {
                self.load_more(None, &rows, window, cx);
            }
        }
        if changed {
            self.context.notify(cx);
        }
    }

    /// Whether the list is where it belongs, with its highlight in view.
    pub(super) fn is_ready(&self) -> bool {
        self.ready.get()
    }

    fn initial_target<'a>(&self, initial: InitialHighlight, rows: &'a [Row]) -> Option<&'a Row> {
        let value = self.value();
        let mut items = rows.iter().filter(|row| !row.disabled && !row.pinned);
        if let SelectInitialFocus::Item(key) = &self.content.borrow().initial_focus
            && let Some(row) = items.clone().find(|row| &row.key == key)
        {
            return Some(row);
        }
        match initial {
            InitialHighlight::Selected => items
                .clone()
                .find(|row| !row.pinned && self.selected(&value, &row.value))
                .or_else(|| items.next()),
            InitialHighlight::First => items.next(),
            InitialHighlight::Last => items.next_back(),
        }
    }

    /// Whether the list can show in the frame it just laid out: its content
    /// was built with the highlight and side it has now.
    pub(super) fn can_show(&self) -> bool {
        if self.is_ready() {
            return true;
        }
        let rows = self.rows();
        let target = self
            .pending
            .get()
            .and_then(|initial| self.initial_target(initial, &rows));
        self.layout.settled.get() && target.map(|row| &row.key) == self.state().highlighted.as_ref()
    }

    /// Before the first frame, highlights the item the list will open on, as
    /// far as the items it knows tell, so that frame can show.
    fn predict_highlight(&self, window: &mut Window, cx: &mut App) {
        if let Some(initial) = self.pending.get() {
            let rows = self.rows();
            let target = self.initial_target(initial, &rows);
            self.set_highlight(target, &rows, None, false, window, cx);
        }
    }

    /// Scrolls the highlighted item into view from layout alone, before the
    /// list's first frame prepaints.
    pub(super) fn reveal_before_paint(&self, view: Bounds<Pixels>, window: &mut Window) {
        let Some(key) = self.state().highlighted else {
            return;
        };
        let parts = self.context.parts();
        let (Some(item), Some(scroller)) = (
            parts
                .get(row_slot(&key), &key)
                .and_then(|item| item.layout()),
            self.scroller(),
        ) else {
            return;
        };
        let item = window.layout_bounds(item);
        let padding = self.content.borrow().scroll_padding;
        let below = item.bottom() - (view.bottom() - padding);
        let above = (view.top() + padding) - item.top();
        let y = if below > px(0.) {
            -below
        } else if above > px(0.) {
            px(0.)
        } else {
            return;
        };
        scroller.scroll().set_offset(point(px(0.), y.min(px(0.))));
    }

    fn highlight_initial(
        &self,
        initial: InitialHighlight,
        rows: &[Row],
        window: &mut Window,
        cx: &mut App,
    ) {
        let session = self.open_session.get();
        let target = self.initial_target(initial, rows);
        let focus = self.content.borrow().initial_focus.clone();
        let auto = matches!(focus, SelectInitialFocus::Auto);
        self.set_highlight(
            target,
            rows,
            None,
            auto || matches!(focus, SelectInitialFocus::Item(_)),
            window,
            cx,
        );
        if !self.is_open() || session != self.open_session.get() {
            return;
        }
        self.reveal.set(true);
        // On a phone, focusing the field would cover the list with a keyboard.
        if matches!(focus, SelectInitialFocus::Search) || (auto && !self.touched.get()) {
            self.focus_field(window, cx);
        }
    }

    fn focus_field(&self, window: &mut Window, cx: &mut App) {
        if self.is_searchable()
            && let Some(field) = &*self.field.borrow()
        {
            let focus = field.input.read(cx).focus().clone();
            focus.focus(window, cx);
        }
    }

    // An option that left takes its focus with it.
    fn keep_highlight(&self, rows: &[Row], window: &mut Window, cx: &mut App) {
        let Some(key) = self.state().highlighted else {
            return;
        };
        if self.context.parts().get(row_slot(&key), &key).is_some() || !self.listing.is_fresh() {
            return;
        }
        let had_focus = self.focus_of_row(&key, cx).is_focused(window);
        // It scrolled out of a list that renders only some options, so it keeps
        // the highlight. Keys need focus on something that rendered.
        if rows.iter().any(|row| row.key == key) {
            if had_focus {
                self.focus_of("content", "", cx).focus(window, cx);
            }
            return;
        }
        let first = rows
            .iter()
            .find(|row| !row.disabled && !row.pinned)
            .filter(|_| self.is_searchable());
        self.set_highlight(first, rows, None, false, window, cx);
        if had_focus {
            self.focus_of("content", "", cx).focus(window, cx);
        }
    }

    /// Moves the highlight, and focus with it unless focus stays on the trigger
    /// or in the search field.
    pub(super) fn highlight(
        &self,
        row: &Row,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let rows = self.rows();
        if !matches!(event, Some(InputEvent::MouseMove(_))) {
            self.reveal.set(true);
        }
        self.set_highlight(Some(row), &rows, event, true, window, cx);
        self.load_more(Some(row), &rows, window, cx);
        self.context.notify(cx);
    }

    fn set_highlight(
        &self,
        row: Option<&Row>,
        rows: &[Row],
        event: Option<InputEvent>,
        focus: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let key = row.map(|row| row.key.clone());
        let changed = self
            .context
            .store()
            .update(vec![SelectKey::Highlighted], false, |state| {
                state.highlighted = key
            });
        if let Some(row) = row.filter(|_| focus && !self.is_virtual()) {
            self.focus_of_row(&row.key, cx).focus(window, cx);
        }
        if changed && let Some(heard) = &self.options().on_highlight {
            let index = row.and_then(|row| {
                row.index
                    .or_else(|| rows.iter().position(|other| other.key == row.key))
            });
            heard(
                row.map(|row| &row.value),
                ListHighlightDetails { index, event },
                window,
                cx,
            );
        }
    }

    pub(super) fn move_highlight(
        &self,
        to: Step,
        event: InputEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let rows = self.rows();
        let from = self.state().highlighted;
        if let Some(index) = step(&rows, from.as_deref(), to, self.options().r#loop) {
            self.highlight(&rows[index], Some(event), window, cx);
        }
    }

    // The scrolling part is the list when there is one, and the content otherwise.
    pub(super) fn scroller(&self) -> Option<Rc<PartHandle>> {
        let parts = self.context.parts();
        parts.first("list").or_else(|| parts.first("content"))
    }

    // Whether the list is still where the last reveal left it.
    fn reveals_at(&self, view: Option<(Pixels, Pixels)>) -> bool {
        matches!((self.revealed.get(), view), (Some(old), Some(new)) if old.1 == new.1)
    }

    fn reveal_highlighted(&self) -> bool {
        let Some(key) = self.state().highlighted else {
            return false;
        };
        let item = self.context.parts().get(row_slot(&key), &key);
        let (Some(scroller), Some(item)) = (self.scroller(), item.and_then(|item| item.bounds()))
        else {
            return false;
        };
        let view = scroller.scroll().bounds();
        let padding = self.content.borrow().scroll_padding;
        let scroll = -scroller.scroll().offset().y;
        let start = item.top() - view.top() + scroll;
        let shown = crate::lists::reveal_in_list(
            scroll,
            view.size.height,
            start..start + item.size.height,
            padding,
            scroller.scroll().max_offset().y.abs(),
        );
        shown != scroll && self.scroll_by(scroll - shown)
    }

    /// Scrolls the list by a distance, within its ends.
    pub(super) fn scroll_by(&self, shift: Pixels) -> bool {
        let Some(scroller) = self.scroller() else {
            return false;
        };
        let scroll = scroller.scroll();
        let offset = scroll.offset();
        let y = (offset.y + shift)
            .max(-scroll.max_offset().y.abs())
            .min(px(0.));
        scroll.set_offset(point(offset.x, y));
        y != offset.y
    }

    /// Asks for the next page once per page, or again after a failure.
    fn load_more(&self, reached: Option<&Row>, rows: &[Row], window: &mut Window, cx: &mut App) {
        let options = self.options();
        let Some(load) = &options.on_load_more else {
            return;
        };
        let at_end = match (reached, rows.last()) {
            (Some(reached), Some(last)) => reached.key == last.key,
            (None, Some(_)) => self.scroller().is_some_and(|scroller| {
                let scroll = scroller.scroll();
                let end = scroll.max_offset().y.abs();
                end > px(0.) && -scroll.offset().y >= end - px(1.)
            }),
            _ => false,
        };
        let asked =
            self.loaded.get() == Some(rows.len()) && options.status != AsyncOptionsStatus::Error;
        if at_end && !asked && options.status != AsyncOptionsStatus::Loading {
            self.loaded.set(Some(rows.len()));
            load(window, cx);
        }
    }

    // ---- The value ----

    fn notify_bindings(&self, cx: &mut App) {
        self.options().bindings.borrow_mut().retain(|weak| {
            if let Some(binding) = weak.upgrade() {
                cx.notify(binding.entity_id());
                true
            } else {
                false
            }
        });
    }

    /// Proposes a value. Returns false when nothing changed or it was canceled.
    pub(super) fn request_value(
        &self,
        value: Vec<Value>,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_locked() && how.reason != ChangeReason::Reset {
            return false;
        }
        let callback = self.options().on_value_change.clone();
        let changed = self.value.request_for(
            &self.context,
            "value",
            value,
            how,
            cx,
            |value, details, cx| {
                if let Some(callback) = callback {
                    callback(value, details, window, cx)
                }
            },
        );
        if changed {
            self.remember(&self.rows());
            self.context.notify(cx);
        }
        if changed {
            self.notify_bindings(cx);
        }
        changed
    }

    /// Chooses an item: selects it and closes, or toggles it with `multiple`.
    pub(super) fn choose(&self, key: &str, how: Interaction, window: &mut Window, cx: &mut App) {
        if !self.is_open() || self.is_locked() {
            return;
        }
        if let Some(covered) = key.strip_prefix(SELECT_ALL) {
            return self.toggle_all(
                covered.strip_prefix(':').unwrap_or(covered),
                how,
                window,
                cx,
            );
        }
        let rows = self.rows();
        let Some(row) = rows.iter().find(|row| row.key == key && !row.disabled) else {
            return;
        };
        if self.options().multiple {
            let mut value = self.value();
            if self.selected(&value, &row.value) {
                value.retain(|other| !self.options().list.equal(&row.value, other));
            } else {
                value.push(row.value.clone());
            }
            self.request_value(value, how, window, cx);
        } else {
            self.request_value(vec![row.value.clone()], how.clone(), window, cx);
            self.hide(how, true, window, cx);
        }
    }

    /// The options a select-all covers: every one that matches and can be
    /// chosen, in its group or in the whole list.
    pub(super) fn covered(&self, group: &str, mut rows: Vec<Row>) -> Vec<Row> {
        rows.retain(|row| {
            !row.disabled
                && !row.pinned
                && (group.is_empty() || row.group.as_deref() == Some(group))
        });
        rows
    }

    fn toggle_all(&self, group: &str, how: Interaction, window: &mut Window, cx: &mut App) {
        let covered = self.covered(group, self.rows());
        let mut value = self.value();
        if covered.iter().all(|row| self.selected(&value, &row.value)) {
            value.retain(|value| {
                !covered
                    .iter()
                    .any(|row| self.options().list.equal(&row.value, value))
            });
        } else {
            for row in covered {
                if !self.selected(&value, &row.value) {
                    value.push(row.value);
                }
            }
        }
        self.request_value(value, how, window, cx);
    }

    /// Focuses the trigger, so focus has somewhere to be once the button
    /// leaves, then selects nothing.
    pub(super) fn clear_press(&self, press: Press<'_>, window: &mut Window, cx: &mut App) {
        self.focus(window, cx);
        let event = press.event.cloned().map(InputEvent::Click);
        let mut how = how(ChangeReason::ClearPress, event);
        how.source = press.source;
        self.request_value(Vec::new(), how, window, cx);
    }

    /// Returns the value to its default, unless the app controls it without one.
    pub(super) fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.options();
        if options.value.is_none() || options.has_default {
            let how = how(ChangeReason::Reset, None);
            self.request_value(options.default_value.clone(), how, window, cx);
        }
    }

    // ---- The search ----

    /// Changes the search text and highlights the first match.
    pub(super) fn request_query(
        &self,
        query: SharedString,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.edit_query(query, how, false, window, cx)
    }

    pub(super) fn edit_query(
        &self,
        query: SharedString,
        how: Interaction,
        composing: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let previous = self.query();
        let held = self.composing_from.borrow().is_some();
        if composing && !held {
            self.composing_from.replace(Some(previous.clone()));
        }
        let committed = held && !composing;
        if committed {
            self.composing_from.take();
        }
        let callback = self.options().on_query_change.clone();
        // Unmarking does not necessarily change the editor's text.
        let changed = if committed && previous == query {
            if let Some(callback) = callback {
                TextChangeDetails::dispatch(how, false, |details| {
                    callback(&query, details, window, cx)
                });
            }
            false
        } else {
            self.query.request_for(
                &self.context,
                "query",
                query,
                how,
                cx,
                |query, details, cx| {
                    if let Some(callback) = callback
                        && TextChangeDetails::dispatch(
                            details.interaction.clone(),
                            composing,
                            |text| callback(query, text, window, cx),
                        )
                    {
                        details.cancel();
                    }
                },
            )
        };
        if changed || committed {
            if !composing {
                if self.is_open() {
                    self.pending.set(Some(InitialHighlight::First));
                }
                self.announce_later(cx);
            }
            self.context.notify(cx);
        }
        if changed {
            self.notify_bindings(cx);
        }
        changed
    }

    /// Remembers the select for work that runs later.
    pub(crate) fn hold(&self, this: &Rc<PrimitiveInstance<SelectApi>>) {
        self.this.replace(Rc::downgrade(this));
    }

    // Says how many items match once typing pauses, unless a status part
    // says it instead. GPUI has no announcer, so the root shows it in a live
    // region.
    fn announce_later(&self, cx: &mut App) {
        let select = self.this.borrow().clone();
        let task = cx.spawn(async move |cx| {
            cx.background_executor().timer(ANNOUNCE_DELAY).await;
            cx.update(|cx| {
                if let Some(select) = select.upgrade() {
                    select.announce(cx);
                }
            });
        });
        self.announcing.replace(Some(task));
    }

    fn announce(&self, cx: &mut App) {
        let query = self.query();
        let parts = self.context.parts();
        // An empty field shows everything, which isn't results to count.
        if !self.is_open() || parts.get("status", "").is_some() || query.trim().is_empty() {
            return;
        }
        let options = self.options();
        let change = ListAnnouncement::Results {
            count: self.rows().len(),
            query,
            loading: options.status == AsyncOptionsStatus::Loading,
        };
        // An empty part says no match in the app's own words.
        if matches!(
            change,
            ListAnnouncement::Results {
                count: 0,
                loading: false,
                ..
            }
        ) && parts.get("empty", "").is_some()
        {
            return;
        }
        let message = match &options.announcement {
            Some(announcement) => announcement(&change),
            None => Some(describe_list(&change)),
        };
        self.announced
            .replace(message.filter(|message| !message.is_empty()));
        self.context.notify(cx);
    }

    // ---- Opening and closing ----

    pub(super) fn show(
        &self,
        highlight: InitialHighlight,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() || self.is_open() {
            return false;
        }
        self.pending.set(Some(highlight));
        self.touched.set(how.source == ChangeSource::Touch);
        self.request_open(true, how, window, cx)
    }

    pub(super) fn hide(
        &self,
        how: Interaction,
        return_focus: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.is_open() {
            return false;
        }
        let options = self.options();
        if !crate::popups::dismissal::allows(how.reason, options.dismissible, None, |_| {
            if let Some(attempt) = &options.on_dismiss_attempt {
                attempt(&how, window, cx);
            }
        }) {
            return false;
        }
        self.closing.replace(Some(Closing {
            how: how.clone(),
            return_focus,
        }));
        let accepted = self.request_open(false, how, window, cx);
        if !accepted && self.is_open() {
            self.closing.take();
        }
        accepted
    }

    fn request_open(
        &self,
        open: bool,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let callback = self.options().on_open_change.clone();
        let changed =
            self.open
                .request_for(&self.context, "open", open, how, cx, |open, details, cx| {
                    if let Some(callback) = callback {
                        callback(open, details, window, cx)
                    }
                });
        self.settle(window, cx);
        self.context.notify(cx);
        if changed {
            self.notify_bindings(cx);
        }
        changed
    }

    /// Runs what opening and closing do once the state says so. A controlled
    /// select gets there when its owner's value arrives.
    pub(super) fn settle(&self, window: &mut Window, cx: &mut App) {
        let open = self.is_open();
        if self.settled_open.replace(open) == open {
            return;
        }
        if open {
            self.opened(window, cx);
        } else {
            self.closed(window, cx);
        }
    }

    pub(super) fn needs_settling(&self) -> bool {
        self.settled_open.get() != self.is_open()
    }

    pub(super) fn finish_inspection(&self, window: &mut Window, cx: &mut App) {
        if !self.inspecting.get() {
            return;
        }
        self.hide(how(ChangeReason::Imperative, None), false, window, cx);
        // A veto or controlled owner can leave the popup open. In that case
        // run the normal opening work that the hidden inspection deferred.
        if self.inspecting.replace(false) && self.is_open() {
            self.closing.take();
            self.opened(window, cx);
            self.context.notify(cx);
            self.notify_bindings(cx);
        }
    }

    fn transition(&self, open: bool, window: &mut Window, cx: &mut App) {
        let motion = self.content.borrow().motion;
        let Some(motion) =
            motion.filter(|motion| !motion.duration.is_zero() && !cx.reduce_motion())
        else {
            self.presence.take();
            if let Some(complete) = &self.options().on_open_change_complete {
                complete(open, window, cx);
            }
            return;
        };
        let weak = self.this.borrow().clone();
        let mut state = self.presence.borrow_mut();
        let (presence, _) = state.get_or_insert_with(|| {
            let presence = cx.new(|_| Presence::new(!open));
            let owner = weak.clone();
            let watch = window.observe(&presence, cx, move |_, _, cx| {
                if let Some(select) = owner.upgrade() {
                    select.context.notify(cx);
                }
            });
            (presence, watch)
        });
        let animate = if open { animate_in } else { animate_out };
        animate(
            presence,
            motion,
            Some(Box::new(move |window, cx| {
                if let Some(select) = weak.upgrade()
                    && open == select.is_open()
                    && let Some(complete) = &select.options().on_open_change_complete
                {
                    complete(open, window, cx);
                }
            })),
            window,
            cx,
        );
    }

    pub(super) fn exiting(&self, cx: &App) -> bool {
        self.presence
            .borrow()
            .as_ref()
            .is_some_and(|(state, _)| state.read(cx).phase() == PresencePhase::Exiting)
    }

    pub(super) fn opacity(&self, cx: &App) -> Option<f32> {
        self.content
            .borrow()
            .motion
            .filter(|motion| !motion.duration.is_zero() && !cx.reduce_motion())?;
        Some(self.presence.borrow().as_ref().map_or_else(
            || {
                if self.is_ready() && self.is_open() {
                    1.
                } else {
                    0.
                }
            },
            |(state, _)| state.read(cx).progress(cx),
        ))
    }

    fn opened(&self, window: &mut Window, cx: &mut App) {
        if self.inspecting.get() {
            return;
        }
        // A small touch screen is under 640 pixels wide. GPUI can't ask what
        // kind of pointer a device has, so the press that opened it tells.
        let sheet = match self.options().presentation {
            SelectPresentation::Popover => false,
            SelectPresentation::Sheet => true,
            SelectPresentation::Auto => {
                crate::popups::matches_sheet(window.viewport_size().width, self.touched.get())
            }
        };
        self.sheet.set(sheet);
        self.ready.set(false);
        self.revealed.set(None);
        self.item_offset.set(None);
        self.loaded.set(None);
        self.layout.reset();
        self.pointer.set(None);
        self.typeahead.borrow_mut().reset();
        if self.pending.get().is_none() {
            self.pending.set(Some(InitialHighlight::Selected));
        }
        let session = self.open_session.get().wrapping_add(1);
        self.open_session.set(session);
        self.predict_highlight(window, cx);
        if !self.is_open() || self.open_session.get() != session {
            return;
        }
        let initial = self.content.borrow().initial_focus.clone();
        match initial {
            SelectInitialFocus::None => {}
            SelectInitialFocus::Handle(focus) => focus.focus(window, cx),
            SelectInitialFocus::Auto if self.options().virtual_focus && !self.touched.get() => {
                self.focus_of("trigger", "", cx).focus(window, cx)
            }
            _ => self.focus_of("content", "", cx).focus(window, cx),
        }
    }

    fn closed(&self, window: &mut Window, cx: &mut App) {
        if self.inspecting.replace(false) {
            self.pending.take();
            self.closing.take();
            return;
        }
        self.announced.take();
        self.announcing.take();
        let closing = self.closing.take().unwrap_or_else(|| Closing {
            how: how(ChangeReason::Imperative, None),
            return_focus: true,
        });
        self.pending.set(None);
        if self.layer.take().is_some() {
            let trigger = self.focus_of("trigger", "", cx);
            let target = trigger.is_rendered(window).then(|| trigger.downgrade());
            crate::platform::mark_layer_closed(
                window.window_handle().window_id(),
                crate::platform::ClosedLayer::Target(target),
                cx,
            );
        }
        self.focus_out.take();
        self.field.take();
        self.composing_from.take();
        self.sheet_swipe.take();
        self.aborts.borrow_mut().clear();
        self.typeahead.borrow_mut().reset();
        self.context
            .store()
            .update(vec![SelectKey::Highlighted], false, |state| {
                state.highlighted = None
            });
        let content = self.focus_of("content", "", cx);
        let inside = content.contains_focused(window, cx)
            || window
                .focused(cx)
                .is_some_and(|focus| self.context.parts().own(&focus));
        if closing.return_focus && inside {
            let focus = self.content.borrow().final_focus.clone();
            match focus {
                SelectFinalFocus::Trigger => self.restore_trigger_focus(&content, window, cx),
                SelectFinalFocus::None => {}
                SelectFinalFocus::Handle(focus) => focus.focus(window, cx),
                SelectFinalFocus::Resolve(resolve) => {
                    if let Some(handle) = (resolve.0)(window, cx) {
                        handle.focus(window, cx);
                    } else {
                        self.restore_trigger_focus(&content, window, cx);
                    }
                }
            }
        }
        for waiter in self.results.take() {
            let _ = waiter.send(closing.how.clone());
        }
        self.transition(false, window, cx);
        if !self.query().is_empty() {
            self.request_query(SharedString::default(), closing.how, window, cx);
        }
    }

    fn restore_trigger_focus(&self, content: &FocusHandle, window: &mut Window, cx: &mut App) {
        let trigger_disabled = self.is_disabled()
            || self
                .context
                .props::<SelectTriggerProps>("trigger", "")
                .is_some_and(|props| props.disabled);
        self.focus(window, cx);
        if trigger_disabled {
            crate::focus::focus_past_closing_surface(content, window, cx);
        }
    }

    /// Moves focus to the trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_of("trigger", "", cx).focus(window, cx);
    }

    pub(super) fn abort_on(&self, signal: Receiver<()>, window: &mut Window, cx: &mut App) {
        let weak = self.this.borrow().clone();
        let task = window.spawn(cx, async move |cx| {
            if signal.await.is_ok()
                && let Some(select) = weak.upgrade()
            {
                let _ = cx.update(|window, cx| {
                    select.hide(how(ChangeReason::Imperative, None), true, window, cx);
                });
            }
        });
        self.aborts.borrow_mut().push(task);
    }

    pub(super) fn wait(&self, request: Interaction) -> Receiver<Interaction> {
        let (send, receive) = channel();
        if self.is_open() {
            self.results.borrow_mut().push(send);
        } else {
            let _ = send.send(request);
        }
        receive
    }

    /// Closes the list when focus moves to something outside it.
    pub(super) fn focus_left(&self, window: &mut Window, cx: &mut App) {
        let outside = window
            .focused(cx)
            .is_none_or(|focus| !self.context.parts().own(&focus));
        let content = self.focus_of("content", "", cx);
        if self.is_open()
            && outside
            && window.is_window_active()
            && !content.contains_focused(window, cx)
        {
            self.hide(how(ChangeReason::FocusOut, None), false, window, cx);
        }
    }

    // ---- Placement ----

    pub(super) fn geometry(&self) -> PopupGeometry {
        self.layout.geometry.get()
    }

    /// Where an arrow of a size sits along the list's edge.
    pub(super) fn arrow_offset(&self, arrow: Size<Pixels>) -> Pixels {
        let content = self.content.borrow();
        let anchor = match &content.at.anchor {
            Some(anchor) => anchor.rect(),
            None => self
                .context
                .parts()
                .first("trigger")
                .and_then(|trigger| trigger.bounds()),
        };
        let (Some(anchor), Some(popup)) = (anchor, self.layout.bounds.get()) else {
            return px(0.);
        };
        let padding = content
            .at
            .options(crate::platform::PositionOptions::default())
            .arrow_padding;
        compute_arrow(anchor, popup, arrow, self.geometry().side, padding).offset
    }

    /// Whether the list can scroll down, or up.
    pub(super) fn can_scroll(&self, down: bool) -> bool {
        self.scroller().is_some_and(|scroller| {
            let scroll = scroller.scroll();
            let offset = -scroll.offset().y;
            if down {
                scroll.max_offset().y.abs() - offset > px(1.)
            } else {
                offset > px(1.)
            }
        })
    }

    /// The top that puts the selected item over the trigger, when it fits.
    /// The item's place is measured from layout once per open, so scrolling
    /// the list doesn't move it.
    pub(super) fn aligned_top(&self, popup: Size<Pixels>, window: &mut Window) -> Option<Pixels> {
        if !self.content.borrow().align_item_with_trigger || self.touched.get() {
            return None;
        }
        let parts = self.context.parts();
        let trigger: Bounds<Pixels> = parts.first("trigger")?.bounds()?;
        if self.item_offset.get().is_none() {
            let value = self.value();
            let item = self
                .rows()
                .iter()
                .filter(|row| !row.pinned && self.selected(&value, &row.value))
                .find_map(|row| parts.get("item", &row.key)?.layout())?;
            let content = parts.first("content")?.layout()?;
            let offset =
                window.layout_bounds(item).center().y - window.layout_bounds(content).top();
            self.item_offset.set(Some(offset));
        }
        let top = trigger.center().y - self.item_offset.get()?;
        let fits = top >= px(8.) && top + popup.height <= window.viewport_size().height - px(8.);
        fits.then_some(top)
    }
}

/// Scrolls the list on every frame while the pointer is over the arrow.
pub(super) fn scroll_while_over<const DOWN: bool>(
    select: &Rc<PrimitiveInstance<SelectApi>>,
    arrow: &Rc<PartHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    if !select.scrolling.replace(true) {
        scroll_frame::<DOWN>(select.clone(), arrow.clone(), window, cx);
    }
}

fn scroll_frame<const DOWN: bool>(
    select: Rc<PrimitiveInstance<SelectApi>>,
    arrow: Rc<PartHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    let over = arrow
        .bounds()
        .is_some_and(|bounds| bounds.contains(&window.mouse_position()));
    let shift = if DOWN {
        px(-SCROLL_STEP)
    } else {
        px(SCROLL_STEP)
    };
    if !select.is_open() || !over || !select.scroll_by(shift) {
        select.scrolling.set(false);
        return;
    }
    select.context.notify(cx);
    window.on_next_frame(move |window, cx| scroll_frame::<DOWN>(select, arrow, window, cx));
}

// How far the list scrolls in a frame while the pointer rests on a scroll arrow.
const SCROLL_STEP: f32 = 8.;

// Whether the list says where each of its options is, since it leaves some out.
fn renders_some(rows: &[Row]) -> bool {
    rows.iter().any(|row| row.index.is_some())
}

fn row_slot(key: &str) -> &'static str {
    if key.starts_with(SELECT_ALL) {
        "select-all"
    } else {
        "item"
    }
}

pub(super) use crate::lists::SELECT_ALL;

impl Control for PrimitiveInstance<SelectApi> {
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context().parts().all("trigger").into_iter().next()
    }

    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn required(&self) -> bool {
        self.options().required
    }

    fn validity(&self) -> Validity {
        if self.options().required && self.value().is_empty() {
            Validity::missing(Missing::Select)
        } else {
            Validity::default()
        }
    }

    fn entries(&self, data: &mut FormData) {
        let options = self.options();
        if let Some(name) = options.name.clone().or_else(|| options.field.name.clone()) {
            for value in self.value() {
                data.append(name.clone(), self.to_key(&value));
            }
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        SelectApi::focus(self, window, cx);
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        window
            .focused(cx)
            .is_some_and(|focus| self.context.parts().own(&focus))
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        SelectApi::reset(self, window, cx);
    }
}
