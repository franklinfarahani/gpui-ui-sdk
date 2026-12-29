//! Upstream `packages/core/src/components/combobox/combobox.ts`.
//!
//! Mount a `Combobox::new(options, cx)` in a GPUI entity and supply its parts
//! with `set_parts`. The native Input owns IME and focus, and the popup uses
//! the measured input bounds as its anchor.

mod agent;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "combobox")))]
mod cases;
mod chips;
mod form;
mod inline;
mod options;
mod parts;
mod reasons;
mod touch;
pub use chips::ComboboxChipsOverflowProps;
pub use parts::*;
pub use reasons::*;

use crate::{
    input::{Input, InputController, create_input_controller},
    kernel::{
        ChangeDetails, ChangeOptions, ChangeReason, DismissAttemptDetails, InputEvent, dispatch,
    },
    lists::{
        AsyncOptions, AsyncOptionsStatus, ListAnnouncement, ListControlOptions, ListData,
        ListEntry, ListFilter, ListFocus, ListHighlightDetails, ListMove, ListboxBehavior,
        ListboxBehaviorOptions, Value, create_listbox_with_control,
    },
    parts::Provide,
    platform::{Anchor, VirtualAnchor},
    popups::{
        Modal, POPOVER_PRESET, PopupChangeOptions, PopupContentProps, PopupController,
        PopupFocusTarget, PopupLease, PopupOptions, Presentation, create_popup_for, popup_content,
    },
};
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, KeyDownEvent, MouseButton, Pixels, Render,
    Role, ScrollHandle, ScrollStrategy, SharedString, Subscription, Task, UniformListScrollHandle,
    WeakEntity, Window, canvas, div, prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    fmt,
    ops::{Deref, DerefMut},
    rc::Rc,
    time::Duration,
};

/// The value of the combobox.
#[derive(Clone, Debug, PartialEq)]
pub enum ComboboxSelection {
    /// A selection in single mode.
    Single(Option<Value>),
    /// Selection in order in multiple mode.
    Multiple(Vec<Value>),
}

impl ComboboxSelection {
    fn values(&self) -> &[Value] {
        match self {
            Self::Single(value) => value.as_slice(),
            Self::Multiple(values) => values,
        }
    }
}

/// Options supplied to an imperative change.
pub type ComboboxChangeOptions<Reason> = ChangeOptions<Reason>;

type OnChange<T, R> = Rc<dyn Fn(&T, &mut ChangeDetails<R, InputEvent>)>;
type OnQueryChange =
    Rc<dyn Fn(&SharedString, &mut crate::kernel::TextChangeDetails<ComboboxQueryChangeReason>)>;
type OnHighlight = Rc<dyn Fn(Option<&Value>, ListHighlightDetails)>;
type ItemConfirmation = dyn Fn(&Value) -> Option<SharedString>;
type ItemTextRender = dyn Fn(ComboboxItemState, ComboboxItemTextState) -> Div;
type GroupRender = dyn Fn(SharedString) -> Div;
type SelectAllRender = dyn Fn(ComboboxSelectAllState) -> Div;
type GroupSelectAllRender = dyn Fn(SharedString, ComboboxSelectAllState) -> Div;
type SelectAllBounds = Rc<RefCell<std::collections::HashMap<SelectAllScope, Bounds<Pixels>>>>;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum SelectAllScope {
    All,
    Group(SharedString),
}

impl SelectAllScope {
    fn covers(&self, row: &crate::lists::Row) -> bool {
        !row.disabled
            && !row.pinned
            && match self {
                Self::All => true,
                Self::Group(key) => row.group.as_ref() == Some(key),
            }
    }
}
type CreateRender = Rc<dyn Fn(ComboboxCreateState) -> Div>;
type ChipRender = Rc<dyn Fn(ComboboxChipState, ComboboxChipRemove) -> Div>;
type ChipRemoveHandler = dyn Fn(Option<InputEvent>, &mut Window, &mut App);
type HighlightQueue = Rc<RefCell<Vec<(Option<SharedString>, ListHighlightDetails)>>>;

/// The automatic highlight policy.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ComboboxAutoHighlight {
    /// Start without a highlight.
    #[default]
    Off,
    /// Highlight the first matching result while typing.
    OnQuery,
    /// Also highlight the selected option or the first option on open.
    Always,
    /// Highlight the selected option on open when one exists.
    Selected,
}
impl From<bool> for ComboboxAutoHighlight {
    fn from(highlight: bool) -> Self {
        if highlight { Self::OnQuery } else { Self::Off }
    }
}

/// Modal behavior of the popup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComboboxModal {
    /// The page remains interactive.
    None,
    /// The popup excludes pointer interactions outside it.
    Pointer,
    /// The popup excludes input and traps focus.
    Full,
}
impl ComboboxModal {
    // Suggestion popups support pointer modality but no trap-focus-only mode.
    pub(crate) fn attribute(raw: &str) -> Self {
        match raw {
            "false" => Self::None,
            "pointer" => Self::Pointer,
            _ => Self::Full,
        }
    }
}

impl From<ComboboxModal> for Modal {
    fn from(modal: ComboboxModal) -> Self {
        match modal {
            ComboboxModal::None => Self::None,
            ComboboxModal::Pointer => Self::Pointer,
            ComboboxModal::Full => Self::Full,
        }
    }
}

/// How the native popup is presented.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComboboxPresentation {
    /// Position the list against the field.
    Popover,
    /// Show an edge-attached sheet.
    Sheet,
    /// Use a sheet where the native viewport calls for one.
    Auto,
}
impl From<ComboboxPresentation> for Presentation {
    fn from(presentation: ComboboxPresentation) -> Self {
        match presentation {
            ComboboxPresentation::Popover => Self::Popover,
            ComboboxPresentation::Sheet => Self::Sheet,
            ComboboxPresentation::Auto => Self::Auto,
        }
    }
}

type ItemText = dyn Fn(&Value) -> SharedString;
type ItemEquality = dyn Fn(&Value, &Value) -> bool;
type Announcement = dyn Fn(&ListAnnouncement) -> Option<SharedString>;

pub(crate) type SubmitText = dyn Fn(&SharedString, Option<InputEvent>) -> bool;

/// Options shared by single and multiple comboboxes.
#[derive(Clone)]
pub struct ComboboxSharedOptions {
    /// Reads and writes this combobox while mounted.
    pub controller: Option<ComboboxController>,
    /// Data shown in the list.
    pub items: ListData,
    /// Data shown for an empty query.
    #[doc(alias = "emptyItems")]
    pub empty_items: Option<ListData>,
    /// The search strategy.
    pub filter: ListFilter,
    /// The controlled input query.
    pub query: Option<SharedString>,
    /// The initial uncontrolled query.
    #[doc(alias = "defaultQuery")]
    pub default_query: Option<SharedString>,
    /// The controlled open state.
    pub open: Option<bool>,
    /// Whether the list starts open.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Selection limit in multiple mode.
    #[doc(alias = "maxSelected")]
    pub max_selected: Option<usize>,
    /// Whether navigation wraps.
    pub r#loop: bool,
    /// Disable editing and selection.
    pub disabled: bool,
    /// Keep the field focusable while preventing edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Give the editable field its accessible name.
    pub label: Option<SharedString>,
    /// Give the editable field its placeholder.
    pub placeholder: Option<SharedString>,
    /// Inherited page language for localized selection summaries. GPUI has no DOM lang.
    pub locale: Option<SharedString>,
    /// Receives text edits before they apply.
    #[doc(alias = "onQueryChange")]
    pub on_query_change: Option<OnQueryChange>,
    /// Receives open proposals before they apply.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OnChange<bool, ComboboxOpenChangeReason>>,
    /// Receives the active value and its data index.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<OnHighlight>,
    /// Controls automatic highlighting while opening and editing.
    #[doc(alias = "autoHighlight")]
    pub auto_highlight: ComboboxAutoHighlight,
    /// Keeps the query when picking an item in multiple mode.
    #[doc(alias = "keepQuery")]
    pub keep_query: bool,
    /// Accepts unmatched text values.
    #[doc(alias = "allowCustomValue")]
    pub allow_custom_value: bool,
    /// Shows a pending message for prolonged creation.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: Option<SharedString>,
    /// Customizes what screen readers hear when the result count changes.
    pub announcement: Option<Rc<Announcement>>,
    /// Status of application-owned loading.
    pub status: AsyncOptionsStatus,
    /// Selects pointer or full modal behavior.
    pub modal: Option<ComboboxModal>,
    /// Sheet, popover or adaptive presentation.
    pub presentation: Option<ComboboxPresentation>,
    /// Whether dismissal by outside press or Escape is allowed.
    pub dismissible: Option<bool>,
    /// Called at the end of open or close presentation.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Notifies the app when the last enabled result is reached.
    #[doc(alias = "onLoadMore")]
    pub on_load_more: Option<Rc<dyn Fn()>>,
    /// Called when a dismissal is refused.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DismissAttemptDetails)>>,
    /// Subject to native primitive diagnostics.
    pub debug: bool,
    /// The key for an application value.
    #[doc(alias = "itemToValue")]
    pub item_to_value: Option<Rc<ItemText>>,
    /// The display label for an application value.
    #[doc(alias = "itemToLabel")]
    pub item_to_label: Option<Rc<ItemText>>,
    /// Compares an item with the selected value.
    #[doc(alias = "isItemEqualToValue")]
    pub is_item_equal_to_value: Option<Rc<ItemEquality>>,
    /// Whether a native form needs a selected value.
    pub required: bool,
    /// The native form submission name.
    pub name: Option<SharedString>,
    /// ID of a native form outside this combobox.
    pub form: Option<SharedString>,
}

impl Default for ComboboxSharedOptions {
    fn default() -> Self {
        Self {
            controller: None,
            items: Rc::from([]),
            empty_items: None,
            filter: ListFilter::Contains,
            query: None,
            default_query: None,
            open: None,
            default_open: false,
            max_selected: None,
            r#loop: true,
            disabled: false,
            read_only: false,
            label: None,
            placeholder: None,
            locale: None,
            on_query_change: None,
            on_open_change: None,
            on_highlight: None,
            auto_highlight: ComboboxAutoHighlight::Off,
            keep_query: false,
            allow_custom_value: false,
            pending_announcement: None,
            announcement: None,
            status: AsyncOptionsStatus::Idle,
            modal: None,
            presentation: None,
            dismissible: None,
            on_open_change_complete: None,
            on_load_more: None,
            on_dismiss_attempt: None,
            debug: false,
            item_to_value: None,
            item_to_label: None,
            is_item_equal_to_value: None,
            required: false,
            name: None,
            form: None,
        }
    }
}

impl fmt::Debug for ComboboxSharedOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxSharedOptions")
            .field("open", &self.open)
            .field("auto_highlight", &self.auto_highlight)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Controlled and initial values, data, and native interactions.
/// Access common fields such as `options.items` through [`ComboboxSharedOptions`]
/// using the automatic dereference.
#[derive(Clone, Default)]
pub struct ComboboxOptions {
    shared: ComboboxSharedOptions,
    /// The controlled selection.
    pub value: Option<ComboboxSelection>,
    /// The initial uncontrolled selection.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<ComboboxSelection>,
    /// Selects whether multiple values are allowed.
    pub multiple: bool,
    control: ListControlOptions,
    on_value_change: Option<OnChange<ComboboxSelection, ComboboxValueChangeReason>>,
    pub(crate) text_value: bool,
    pub(crate) on_text_open_change: Option<crate::autocomplete::OpenChange>,
    pub(crate) on_text_change: Option<crate::autocomplete::ValueChange>,
    pub(crate) inline_complete: bool,
    pub(crate) open_on_focus: bool,
    pub(crate) submit: Option<Rc<SubmitText>>,
    pub(crate) submit_on_select: bool,
}

impl Deref for ComboboxOptions {
    type Target = ComboboxSharedOptions;

    fn deref(&self) -> &Self::Target {
        &self.shared
    }
}
impl DerefMut for ComboboxOptions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.shared
    }
}

impl fmt::Debug for ComboboxOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxOptions")
            .field("multiple", &self.multiple)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .finish_non_exhaustive()
    }
}

macro_rules! shared_option_builders {
    ($($(#[$attr:meta])* $name:ident: $ty:ty => $doc:literal),+ $(,)?) => {
        impl ComboboxOptions {
            $(
                $(#[$attr])*
                #[doc = $doc]
                #[must_use]
                pub fn $name(mut self, value: $ty) -> Self {
                    self.shared.$name = value;
                    self
                }
            )+
        }
    };
}

shared_option_builders!(
    #[doc(alias = "allowCustomValue")]
    allow_custom_value: bool => "Accepts unmatched text as an application string value.",
    #[doc(alias = "autoHighlight")]
    auto_highlight: ComboboxAutoHighlight => "Selects a highlight policy.",
    controller: Option<ComboboxController> => "Attaches a controller to this root.",
    debug: bool => "Enables diagnostic reporting for this root.",
    #[doc(alias = "defaultOpen")]
    default_open: bool => "Sets the initial uncontrolled popup state.",
    #[doc(alias = "defaultQuery")]
    default_query: Option<SharedString> => "Sets the initial uncontrolled query.",
    disabled: bool => "Disables the input and options.",
    dismissible: Option<bool> => "Controls Escape and outside-press dismissal.",
    #[doc(alias = "emptyItems")]
    empty_items: Option<ListData> => "Sets the data shown while the editor is empty.",
    filter: ListFilter => "Applies a query filter.",
    form: Option<SharedString> => "Associates this field with a named native form.",
    items: ListData => "Supplies the result data.",
    #[doc(alias = "keepQuery")]
    keep_query: bool => "Keeps the typed query after a choice in multiple mode.",
    r#loop: bool => "Wraps navigation across the list ends.",
    modal: Option<ComboboxModal> => "Configures the popup's modality.",
    name: Option<SharedString> => "Sets the native form name.",
    #[doc(alias = "pendingAnnouncement")]
    pending_announcement: Option<SharedString> => "Sets the text announced during prolonged creation.",
    presentation: Option<ComboboxPresentation> => "Selects the native popup presentation.",
    #[doc(alias = "readOnly")]
    read_only: bool => "Prevents edits while keeping focus available.",
    required: bool => "Requires a selected value before native form submission.",
    status: AsyncOptionsStatus => "Sets the application's async result status.",
);

impl ComboboxOptions {
    /// Sets the selection limit in multiple mode.
    #[must_use]
    #[doc(alias = "maxSelected")]
    pub fn max_selected(mut self, limit: usize) -> Self {
        self.shared.max_selected = Some(limit);
        self
    }

    /// Supplies the owner's query.
    #[must_use]
    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.shared.query = Some(query.into());
        self
    }

    /// Derives the identifying key of the application value.
    #[must_use]
    #[doc(alias = "itemToValue")]
    pub fn item_to_value(mut self, key: impl Fn(&Value) -> SharedString + 'static) -> Self {
        self.shared.item_to_value = Some(Rc::new(key));
        self
    }

    /// Derives the label of a selected value.
    #[must_use]
    #[doc(alias = "itemToLabel")]
    pub fn item_to_label(mut self, label: impl Fn(&Value) -> SharedString + 'static) -> Self {
        self.shared.item_to_label = Some(Rc::new(label));
        self
    }

    /// Compares a rendered item with a selected value.
    #[must_use]
    #[doc(alias = "isItemEqualToValue")]
    pub fn is_item_equal_to_value(
        mut self,
        equal: impl Fn(&Value, &Value) -> bool + 'static,
    ) -> Self {
        self.shared.is_item_equal_to_value = Some(Rc::new(equal));
        self
    }

    /// Maps result and removal announcements to the app's language.
    #[must_use]
    pub fn announcement(
        mut self,
        announce: impl Fn(&ListAnnouncement) -> Option<SharedString> + 'static,
    ) -> Self {
        self.shared.announcement = Some(Rc::new(announce));
        self
    }

    /// Receives native open and close completions.
    #[must_use]
    #[doc(alias = "onOpenChangeComplete")]
    pub fn on_open_change_complete(mut self, complete: impl Fn(bool) + 'static) -> Self {
        self.shared.on_open_change_complete = Some(Rc::new(complete));
        self
    }

    /// Receives refused outside and Escape dismissal attempts.
    #[must_use]
    #[doc(alias = "onDismissAttempt")]
    pub fn on_dismiss_attempt(
        mut self,
        attempted: impl Fn(DismissAttemptDetails) + 'static,
    ) -> Self {
        self.shared.on_dismiss_attempt = Some(Rc::new(attempted));
        self
    }

    /// Requests more data when navigation reaches the last enabled result.
    #[must_use]
    #[doc(alias = "onLoadMore")]
    pub fn on_load_more(mut self, load_more: impl Fn() + 'static) -> Self {
        self.shared.on_load_more = Some(Rc::new(load_more));
        self
    }

    /// Observes and can cancel selection requests.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        mut self,
        callback: impl Fn(&ComboboxSelection, &mut ChangeDetails<ComboboxValueChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.on_value_change = Some(Rc::new(callback));
        self
    }

    /// Observes and can cancel edit requests.
    #[must_use]
    #[doc(alias = "onQueryChange")]
    pub fn on_query_change(
        mut self,
        callback: impl Fn(
            &SharedString,
            &mut crate::kernel::TextChangeDetails<ComboboxQueryChangeReason>,
        ) + 'static,
    ) -> Self {
        self.on_query_change = Some(Rc::new(callback));
        self
    }

    /// Observes and can cancel opening and closing.
    #[must_use]
    #[doc(alias = "onOpenChange")]
    pub fn on_open_change(
        mut self,
        callback: impl Fn(&bool, &mut ChangeDetails<ComboboxOpenChangeReason, InputEvent>) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(callback));
        self
    }

    /// Observes the highlighted value and its data index.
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

/// The visual state of one combobox option.
#[derive(Clone, Debug)]
pub struct ComboboxItemState {
    /// Item text.
    pub label: SharedString,
    /// Selection compared using the root's equality callback.
    pub selected: bool,
    /// Whether the item is highlighted.
    pub highlighted: bool,
    /// Whether selection is unavailable.
    pub disabled: bool,
    /// Whether the selection limit prevents choosing this option.
    #[doc(alias = "maxReached")]
    pub max_reached: bool,
}

/// An item selected in a multiple combobox.
#[derive(Clone, Debug)]
pub struct ComboboxChipState {
    /// The underlying application value.
    pub value: Value,
    /// Label resolved by the root's list callbacks.
    pub label: SharedString,
    /// Whether the chip cannot be removed.
    pub disabled: bool,
}

/// Binds the remove action inside a selected chip.
#[derive(Clone)]
pub struct ComboboxChipRemove {
    disabled: bool,
    remove: Rc<ChipRemoveHandler>,
}

impl fmt::Debug for ComboboxChipRemove {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxChipRemove")
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl ComboboxChipRemove {
    /// Connects a removal control drawn by the app.
    #[must_use]
    pub fn bind(self, element: Div, label: impl Into<SharedString>) -> gpui::AnyElement {
        let remove = self.remove;
        element
            .id("remove")
            .role(Role::Button)
            .aria_label(label.into())
            .when(!self.disabled, |element| {
                element
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(move |event, window, cx| {
                        (remove)(Some(InputEvent::Click(event.clone())), window, cx)
                    })
            })
            .into_any_element()
    }
}

/// The editable field's location.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ComboboxInputPlacement {
    /// The native editor is the popup anchor.
    #[default]
    Anchor,
    /// Move the editor into the popup header in every presentation.
    Popup,
    /// Move it into the popup header only in sheet presentation.
    Sheet,
}

type TriggerRender = dyn Fn(ComboboxTriggerState, crate::button::Button) -> Div;

/// App-supplied presentation of the editable field, popup and items.
#[derive(Clone)]
pub struct ComboboxParts {
    /// Whether the native editor lives in the anchor or the popup header.
    pub input_placement: ComboboxInputPlacement,
    /// Draws the button beside an inline editor, or the anchor when the editor
    /// is in the popup. With sheet-only placement it is used only on the sheet.
    pub trigger: Option<Rc<TriggerRender>>,
    /// Overrides the accessible name of the popup anchor and its sheet.
    pub trigger_label: Option<SharedString>,
    /// Styles or wraps the native editable field.
    pub input: Rc<dyn Fn(Input) -> Div>,
    /// Draws a selectable row covering the enabled results.
    pub select_all: Option<Rc<SelectAllRender>>,
    /// Draws a selection option in each visible data group. Receives its heading and selection state.
    pub group_select_all: Option<Rc<GroupSelectAllRender>>,
    /// Creates a choice from unmatched text.
    pub create: Option<(ComboboxCreateProps, CreateRender)>,
    /// Container for the chips and editor when a chip renderer is supplied.
    pub chips: Rc<dyn Fn() -> Div>,
    /// Overrides the chips toolbar name inherited from the input.
    pub chips_label: Option<SharedString>,
    /// Reverses the chip navigation axis when the app lays out right-to-left.
    pub rtl: bool,
    /// Collapses the chip display to fit the anchor's measured width.
    pub chips_overflow: Option<ComboboxChipsOverflowProps>,
    /// Shows a selected chip, with an optional remove control.
    pub chip: Option<ChipRender>,
    /// Draws a status message with the current query and loading state when no options match.
    pub empty: Option<Rc<dyn Fn(ComboboxEmptyState) -> Div>>,
    /// Positions and mounts popup content.
    pub content_props: ComboboxContentProps,
    /// Maximum viewport height when only visible ungrouped, uniform-height options should mount.
    pub virtualized_height: Option<Pixels>,
    /// Draws the heading supplied by a data group.
    pub group_label: Rc<GroupRender>,
    /// Draws the separator supplied by the list data.
    pub separator: Rc<dyn Fn() -> Div>,
    /// Explicit results summary. Suppresses the separate live announcement.
    pub status: Option<Rc<dyn Fn(ComboboxStatusState) -> Div>>,
    /// Place the status above the results instead of after them.
    pub status_before_list: bool,
    /// Styles the scrollable results container.
    pub content: Rc<dyn Fn() -> Div>,
    /// Renders an option with its matched text fragments.
    pub item_text: Option<Rc<ItemTextRender>>,
    /// Native confirmation required before the agent changes an item's selection.
    pub agent_item_confirmation: Option<Rc<ItemConfirmation>>,
    /// Signals when options registered asynchronously on open can supply their agent marks.
    pub agent_choices_ready: Option<Rc<dyn Fn() -> bool>>,
    /// Renders a result with its current state.
    pub item: Rc<dyn Fn(ComboboxItemState) -> Div>,
}

impl fmt::Debug for ComboboxParts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxParts").finish_non_exhaustive()
    }
}

impl Default for ComboboxParts {
    fn default() -> Self {
        Self {
            input_placement: ComboboxInputPlacement::Anchor,
            trigger: None,
            trigger_label: None,
            input: Rc::new(|input| div().child(input)),
            empty: None,
            select_all: None,
            group_select_all: None,
            create: None,
            chips: Rc::new(div),
            chips_label: None,
            rtl: false,
            chips_overflow: None,
            chip: None,
            content_props: ComboboxContentProps::default(),
            virtualized_height: None,
            group_label: Rc::new(|label| div().child(label)),
            separator: Rc::new(div),
            status: None,
            status_before_list: false,
            content: Rc::new(div),
            item: Rc::new(|state| div().child(state.label)),
            item_text: None,
            agent_item_confirmation: None,
            agent_choices_ready: None,
        }
    }
}

#[derive(Debug)]
struct ComboboxData {
    wrap: bool,
    items: ListData,
    empty_items: Option<ListData>,
}

// A public change reason describes the event, not whether the text is a
// selection label or an active filter.
enum QueryWrite {
    Search,
    Display,
    Suggestion(crate::autocomplete::AutocompleteSuggestion),
}

/// A native combobox root. It owns the editable Input and the shared list engine.
#[derive(Debug)]
pub struct ComboboxApi {
    options: ComboboxOptions,
    field: crate::field::FieldProps,
    bound_to_form: bool,
    native_form: std::rc::Weak<crate::kernel::PrimitiveInstance<crate::form::FormApi>>,
    id: SharedString,
    parts: ComboboxParts,
    _popup_lease: PopupLease<(), ()>,
    popup: PopupController<(), ()>,
    displayed_results: Option<DisplayedResults>,
    list: Entity<ListboxBehavior>,
    input: InputController,
    editor: Option<Entity<crate::text::TextInput>>,
    trigger_focus: FocusHandle,
    trigger_control: Rc<RefCell<Option<FocusHandle>>>,
    query: Rc<RefCell<SharedString>>,
    inline_value: Option<SharedString>,
    text_proposed: Cell<bool>,
    dirty: Rc<Cell<bool>>,
    composition: Rc<RefCell<Option<(SharedString, bool)>>>,
    composition_watch: Option<Subscription>,
    pending_close: Rc<RefCell<Option<ChangeOptions>>>,
    agent_inspecting: Rc<Cell<bool>>,
    cleared_value: Option<Value>,
    data: Rc<RefCell<ComboboxData>>,
    filter: Rc<RefCell<ListFilter>>,
    requested_page: RefCell<Option<(usize, SharedString)>>,
    source: Option<(Entity<AsyncOptions<ListEntry>>, Subscription)>,
    more_requested: Rc<Cell<bool>>,
    selected: ComboboxSelection,
    initial_selection: ComboboxSelection,
    initial_text: SharedString,
    highlights: HighlightQueue,
    highlight: Rc<RefCell<Option<SharedString>>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    content_focus: FocusHandle,
    root_focus: FocusHandle,
    focus_watch: Option<Subscription>,
    blur_watch: Option<Subscription>,
    editor_blur_watch: Option<Subscription>,
    touch_press: Option<touch::Press>,
    window: Option<gpui::AnyWindowHandle>,
    announce_task: Option<Task<()>>,
    create_task: Option<Task<()>>,
    pending_announcement: Option<Task<()>>,
    create_error: Option<SharedString>,
    auto_placed: Rc<Cell<bool>>,
    create_highlighted: Cell<bool>,
    select_all_highlighted: RefCell<Option<SelectAllScope>>,
    select_all_bounds: SelectAllBounds,
    scroll: ScrollHandle,
    reveal: Rc<Cell<Option<usize>>>,
    virtual_scroll: UniformListScrollHandle,
    chip_measurements: Rc<chips::ChipMeasurements>,
    chip_focus: RefCell<std::collections::HashMap<SharedString, FocusHandle>>,
}

/// The mounted unstyled combobox root.
pub type Combobox = ComboboxApi;

impl ComboboxOptions {
    fn selection_keys(&self, selection: &ComboboxSelection) -> serde_json::Value {
        let mut keys = selection
            .values()
            .iter()
            .map(|value| serde_json::json!(self.control.to_key(value).as_str()));
        if self.multiple {
            serde_json::Value::Array(keys.collect())
        } else {
            keys.next().unwrap_or_default()
        }
    }

    fn component(&self) -> &'static str {
        if self.text_value {
            "autocomplete"
        } else {
            "combobox"
        }
    }

    #[cfg(debug_assertions)]
    fn report(&self, id: &str, action: &str) {
        let mut controlled = Vec::new();
        if self.open.is_some() {
            controlled.push("open");
        }
        if self.query.is_some() {
            controlled.push(if self.text_value { "value" } else { "query" });
        }
        if self.value.is_some() {
            controlled.push("value");
        }
        crate::kernel::dev::events::instance(self.component(), id, action, &controlled);
    }
}

#[cfg(debug_assertions)]
impl Drop for ComboboxApi {
    fn drop(&mut self) {
        self.options.report(&self.id, "destroy");
    }
}

impl ComboboxApi {
    /// Starts the native combobox. Mount the root by rendering its GPUI entity.
    pub fn new(mut options: ComboboxOptions, cx: &mut Context<Self>) -> Self {
        options.prepare();
        let id: SharedString = format!("{}-{:?}", options.component(), cx.entity_id()).into();
        if let Some(controller) = &options.controller {
            controller.0.replace(Some(cx.weak_entity()));
        }
        let initial_selection = options.default_value.clone().unwrap_or_else(|| {
            if options.multiple {
                ComboboxSelection::Multiple(Vec::new())
            } else {
                ComboboxSelection::Single(None)
            }
        });
        let selected = options
            .value
            .clone()
            .unwrap_or_else(|| initial_selection.clone());
        let initial_text = options.default_query.clone().unwrap_or_default();
        let query = Rc::new(RefCell::new(
            options
                .query
                .clone()
                .or_else(|| options.default_query.clone())
                .unwrap_or_else(|| selection_query(&options, &selected)),
        ));
        let dirty = Rc::new(Cell::new(
            options.text_value
                || options.multiple
                || options.query.is_some()
                || options.default_query.is_some(),
        ));
        let data = Rc::new(RefCell::new(ComboboxData {
            wrap: options.r#loop,
            items: options.items.clone(),
            empty_items: options.empty_items.clone(),
        }));
        let composition: Rc<RefCell<Option<(SharedString, bool)>>> = Rc::default();
        let highlight = Rc::new(RefCell::new(None));
        let highlights = Rc::new(RefCell::new(Vec::new()));
        let events = highlights.clone();
        let auto_placed = Rc::new(Cell::new(false));
        let placement = auto_placed.clone();
        let filter = Rc::new(RefCell::new(options.filter.clone()));
        let more_requested = Rc::new(Cell::new(false));
        let list = create_listbox_with_control(
            id.clone(),
            ListboxBehaviorOptions {
                key: highlight.clone(),
                focus: ListFocus::Virtual,
                items: Some(Rc::new({
                    let data = data.clone();
                    let query = query.clone();
                    let composition = composition.clone();
                    move || {
                        let data = data.borrow();
                        let empty_query = composition
                            .borrow()
                            .as_ref()
                            .map_or_else(|| query.borrow().trim().is_empty(), |(_, empty)| *empty);
                        if empty_query && let Some(empty) = &data.empty_items {
                            return empty.clone();
                        }
                        data.items.clone()
                    }
                })),
                filter: Some(Rc::new({
                    let filter = filter.clone();
                    move || filter.borrow().clone()
                })),
                query: Some(Rc::new({
                    let query = query.clone();
                    let dirty = dirty.clone();
                    let composition = composition.clone();
                    move || {
                        if let Some((before, _)) = composition.borrow().as_ref() {
                            return before.clone();
                        }
                        if dirty.get() {
                            query.borrow().clone()
                        } else {
                            SharedString::default()
                        }
                    }
                })),
                r#loop: Some(Rc::new({
                    let data = data.clone();
                    move || data.borrow().wrap
                })),
                on_end: Some(Rc::new({
                    let requested = more_requested.clone();
                    move || requested.set(true)
                })),
                on_highlight: Some(Rc::new(move |key, details| {
                    placement.set(false);
                    events
                        .borrow_mut()
                        .push((key.map(|key| key.to_owned().into()), details));
                })),
            },
            options.control.clone(),
            cx,
        );
        let content_focus = cx.focus_handle();
        let scroll = ScrollHandle::new();
        let reveal = Rc::new(Cell::new(None));
        list.update(cx, |engine, _| {
            let reveal = reveal.clone();
            engine.connect_with_reveal(content_focus.clone(), move |index| reveal.set(Some(index)));
        });
        #[cfg(debug_assertions)]
        options.report(&id, "create");
        let popup = create_popup_for(
            POPOVER_PRESET,
            options.open,
            Some(options.default_open),
            #[cfg(debug_assertions)]
            Some((options.component(), id.clone(), options.debug)),
        );
        popup.notify_on_open_change(cx.entity_id());
        Self {
            _popup_lease: popup.mount(),
            popup,
            displayed_results: None,
            input: create_input_controller(),
            editor: None,
            trigger_focus: cx.focus_handle(),
            trigger_control: Rc::default(),
            parts: ComboboxParts::default(),
            options,
            field: crate::field::FieldProps::default(),
            bound_to_form: false,
            native_form: std::rc::Weak::new(),
            id,
            list,
            query,
            inline_value: None,
            text_proposed: Cell::new(false),
            dirty,
            composition,
            composition_watch: None,
            pending_close: Rc::default(),
            agent_inspecting: Rc::default(),
            cleared_value: None,
            data,
            filter,
            requested_page: RefCell::default(),
            source: None,
            more_requested,
            selected,
            initial_selection,
            initial_text,
            highlight,
            highlights,
            bounds: Rc::default(),
            content_focus,
            root_focus: cx.focus_handle(),
            focus_watch: None,
            blur_watch: None,
            editor_blur_watch: None,
            touch_press: None,
            window: None,
            announce_task: None,
            create_task: None,
            pending_announcement: None,
            create_error: None,
            auto_placed,
            create_highlighted: Cell::new(false),
            select_all_highlighted: RefCell::default(),
            select_all_bounds: Rc::default(),
            scroll,
            reveal,
            virtual_scroll: UniformListScrollHandle::new(),
            chip_measurements: Rc::default(),
            chip_focus: RefCell::default(),
        }
    }

    /// Supplies the app's render functions.
    pub fn set_parts(&mut self, parts: ComboboxParts, cx: &mut Context<Self>) {
        self.parts = parts;
        cx.notify();
    }

    pub(crate) fn is_disabled(&self) -> bool {
        self.options.disabled || self.field.disabled
    }

    fn editable(&self) -> bool {
        !self.is_disabled() && !self.options.read_only
    }

    /// The instance identifier.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// Requests dismissal of the popup.
    pub fn close(
        &self,
        options: ComboboxChangeOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(false, options, window, cx)
    }

    /// Requests opening the list and resolves on the next close.
    pub fn open(
        &self,
        options: crate::lists::ListOpenOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl std::future::Future<Output = crate::popups::PopupResult<()>> + use<> {
        self.open_popup(options.into_popup(), window, cx)
    }

    fn open_popup(
        &self,
        options: crate::popups::PopupOpenOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> impl std::future::Future<Output = crate::popups::PopupResult<()>> + use<> {
        let was_open = self.is_open();
        let event = options.event.clone();
        let result = self.popup.open_when(self.editable(), options, window, cx);
        if !was_open && self.is_open() {
            self.initial_highlight(event, window, cx);
        }
        result
    }

    /// Requests the opposite popup state.
    pub fn toggle(
        &self,
        options: ComboboxChangeOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(!self.is_open(), options, window, cx)
    }

    /// Clears the selected values and the editable query.
    pub fn clear(
        &mut self,
        options: ComboboxChangeOptions<ComboboxValueChangeReason>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editable() {
            return false;
        }
        let had_value = !self.selected.values().is_empty();
        let empty = match self.selected {
            ComboboxSelection::Single(_) => ComboboxSelection::Single(None),
            ComboboxSelection::Multiple(_) => ComboboxSelection::Multiple(Vec::new()),
        };
        if had_value && !self.set_value(empty, options.clone(), cx) {
            return false;
        }
        self.cleared_value = None;
        let query_reason = if options.reason == Some(ComboboxValueChangeReason::ClearPress) {
            ChangeReason::ClearPress
        } else {
            ChangeReason::Imperative
        };
        let cleared_query = self.change_query(
            SharedString::default(),
            QueryWrite::Display,
            ComboboxChangeOptions {
                reason: Some(query_reason),
                event: options.event,
            },
            window,
            cx,
        );
        had_value || cleared_query
    }

    /// Highlights a matching option without selecting it.
    pub fn highlight(
        &self,
        value: Option<&Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_open() {
            return false;
        }
        let key = value.map(|value| self.options.control.to_key(value));
        let before = self.highlight.borrow().clone();
        if key.as_ref().is_some_and(|key| {
            !self
                .list
                .read(cx)
                .visible_rows()
                .iter()
                .any(|row| &row.key == key && !self.item_state(row).disabled)
        }) {
            return false;
        }
        let had_action =
            self.create_highlighted.replace(false) || self.select_all_highlighted.take().is_some();
        if had_action {
            self.auto_placed.set(false);
        }
        self.list
            .update(cx, |list, cx| list.highlight(key, None, window, cx));
        self.emit_highlights(cx);
        cx.notify();
        had_action || *self.highlight.borrow() != before
    }

    /// Reads the current value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> &ComboboxSelection {
        &self.selected
    }

    /// Reads the editable query.
    #[must_use]
    #[doc(alias = "getQuery")]
    pub fn get_query(&self) -> SharedString {
        self.query.borrow().clone()
    }

    // A controlled Autocomplete owner must be able to acknowledge the edit
    // before the next input event, even while the displayed text is unchanged.
    pub(crate) fn take_text_proposal(&self) -> bool {
        self.text_proposed.take()
    }

    pub(crate) fn input_value(&self) -> SharedString {
        if let Some(value) = &self.inline_value {
            return self.options.query.as_ref().unwrap_or(value).clone();
        }
        self.query.borrow().clone()
    }

    /// Whether the popup is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub(crate) fn read_only(&self) -> bool {
        self.options.read_only
    }

    pub(crate) fn input_controller(&self) -> InputController {
        self.input.clone()
    }

    /// Focuses the native editable field.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(focus) = self.focus_target(cx) {
            focus.focus(window, cx);
        }
    }

    fn focus_target(&self, cx: &App) -> Option<FocusHandle> {
        if self.is_disabled() {
            None
        } else if self.popup_editor() && !self.is_open() {
            Some(self.trigger_target())
        } else {
            self.editor
                .as_ref()
                .map(|editor| editor.read(cx).focus().clone())
        }
    }

    fn trigger_target(&self) -> FocusHandle {
        self.trigger_control
            .borrow()
            .clone()
            .unwrap_or_else(|| self.trigger_focus.clone())
    }

    fn field_focus_target(&self, cx: &App) -> Option<FocusHandle> {
        if self.parts.input_placement == ComboboxInputPlacement::Popup {
            (!self.is_disabled()).then(|| self.trigger_target())
        } else {
            self.focus_target(cx)
        }
    }

    /// Opens or closes the popup.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        details: ComboboxChangeOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.change_open(open, reasons::native(details), window, cx)
    }

    pub(crate) fn change_open(
        &self,
        open: bool,
        details: ChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if open && !self.editable() {
            return false;
        }
        let changed = self.popup.set_open(
            open,
            PopupChangeOptions {
                reason: details.reason,
                event: details.event.clone(),
            },
            window,
            cx,
        );
        if changed && open && self.is_open() {
            self.initial_highlight(details.event, window, cx);
        }
        changed
    }

    fn initial_highlight(&self, event: Option<InputEvent>, window: &mut Window, cx: &mut App) {
        self.settle_highlight(false, event, window, cx);
        self.dispatch_highlights(cx);
    }

    // A new search can move a manual highlight. Replacing results or changing
    // policy only moves it if its row disappeared or we placed it ourselves.
    fn settle_highlight(
        &self,
        fresh: bool,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        use ComboboxAutoHighlight::{Always, Off, Selected};

        if !self.is_open() {
            return;
        }
        let list = self.list.read(cx);
        let rows = list.visible_rows();
        let filter = list.filter_query();
        let searching = !filter.is_empty();
        let current = self.highlight.borrow().clone();
        let kept = current
            .as_ref()
            .is_some_and(|key| rows.iter().any(|row| row.key == *key));
        let keep_create = self.create_highlighted.get() && self.create_state().is_some();
        let mode = self.options.auto_highlight;
        let enabled = || rows.iter().filter(|row| !row.disabled);
        let selected = if !searching && matches!(mode, Always | Selected) {
            enabled().find(|row| {
                self.options
                    .control
                    .selected(self.selected.values(), &row.value)
            })
        } else {
            None
        };
        let automatic = mode == Always
            || (searching && (mode != Off || self.options.inline_complete))
            || selected.is_some();
        let follow = automatic
            && (fresh
                || (self.auto_placed.get() && !self.options.text_value)
                || (!kept && !keep_create && self.select_all_highlighted.borrow().is_none()));
        let next = if follow {
            let preferred = if searching && self.options.inline_complete {
                enabled().find(|row| inline::prefix_end(&row.label, &filter).is_some())
            } else {
                None
            };
            selected
                .or(preferred)
                .or_else(|| enabled().next())
                .map(|row| row.key.clone())
        } else {
            current.clone().filter(|_| kept)
        };
        let create = if follow {
            searching && next.is_none() && self.create_state().is_some()
        } else {
            keep_create
        };
        if create && !self.create_highlighted.get() {
            self.scroll.scroll_to_bottom();
        }
        if follow {
            self.select_all_highlighted.take();
        }
        self.create_highlighted.set(create);
        if current != next {
            self.list
                .update(cx, |list, cx| list.highlight(next, event, window, cx));
        } else if current.is_none()
            && !follow
            && !create
            && self.select_all_highlighted.borrow().is_none()
        {
            // Arrow-open can request the first or last row before an async page arrives.
            self.list.update(cx, |list, cx| list.refresh(window, cx));
        }
        if follow {
            self.auto_placed.set(true);
        }
    }

    /// Enables or disables editing and excludes a disabled field from form submission.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.options.disabled != disabled {
            self.options.disabled = disabled;
            cx.notify();
        }
    }

    /// Updates the application language used to join custom value labels.
    pub fn set_locale(&mut self, locale: Option<SharedString>, cx: &mut Context<Self>) {
        if self.options.locale != locale {
            self.options.locale = locale;
            cx.notify();
        }
    }

    /// Applies the owner's controlled values without issuing a new request.
    pub fn sync(
        &mut self,
        value: Option<ComboboxSelection>,
        query: Option<SharedString>,
        open: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query_changed = query.as_ref().is_some_and(|query| {
            self.inline_value.as_ref() != Some(query) && *query != self.get_query()
        });
        if query_changed {
            self.select_all_highlighted.take();
            self.select_all_bounds.borrow_mut().clear();
        }
        if let Some(value) = &value {
            let selected_changed = self.selected != *value;
            self.selected = value.clone();
            if selected_changed
                && !self.dirty.get()
                && query.is_none()
                && !self.options.multiple
                && !self.options.text_value
            {
                let label = selection_query(&self.options, &self.selected);
                if label != self.get_query() {
                    // The owner already supplied this value. Its label is a
                    // report, so canceling cannot roll the display back.
                    self.query.replace(label.clone());
                    self.notify_query(
                        &label,
                        None,
                        false,
                        ChangeOptions::default().resolve(ChangeReason::Imperative),
                    );
                }
            }
        }
        if let Some(query) = &query
            && self.inline_value.as_ref() != Some(query)
        {
            self.clear_completion(cx);
            self.dirty.set(true);
            self.query.replace(query.clone());
        }
        self.options.value = value;
        self.options.query = query;
        self.options.open = open;
        let was_open = self.is_open();
        self.configure(window, cx);
        if was_open && !self.is_open() {
            // Consume this close before the owner can reopen in the same frame.
            self.pending_close.borrow_mut().get_or_insert_default();
            self.reconcile_closed(window, cx);
        } else if !was_open && self.is_open() {
            self.initial_highlight(None, window, cx);
        }
        self.refresh_query_list(query_changed, window, cx);
        cx.notify();
    }

    fn refresh_query_list(&self, query_changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_highlight(query_changed, None, window, cx);
        self.emit_highlights(cx);
    }

    /// Updates suggestions while retaining an unfinished query.
    pub fn set_items(&mut self, items: ListData, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all_highlighted.take();
        self.select_all_bounds.borrow_mut().clear();
        self.options.items = items.clone();
        self.data.borrow_mut().items = items;
        self.fill_restored_selection();
        self.refresh_display_label();
        self.refresh_query_list(false, window, cx);
        if self.inline_value.is_some() {
            self.refresh_completion(window, cx);
        }
        cx.notify();
    }

    fn fill_restored_selection(&mut self) {
        if self.options.value.is_none() && self.selected.values().iter().any(Value::is_restored_key)
        {
            let rows = crate::lists::flatten_data(&self.options.items, |value| {
                self.options.control.to_key(value)
            });
            let values = match &mut self.selected {
                ComboboxSelection::Single(value) => value.as_mut_slice(),
                ComboboxSelection::Multiple(values) => values.as_mut_slice(),
            };
            crate::lists::fill_restored(values, &rows);
        }
    }

    fn refresh_display_label(&self) {
        if !self.options.multiple
            && !self.dirty.get()
            && self.options.query.is_none()
            && let Some(value) = self.selected.values().first()
        {
            self.query.replace(value_label(&self.options, value));
        }
    }

    /// Updates automatic highlighting without changing the current query.
    pub fn set_auto_highlight(
        &mut self,
        policy: ComboboxAutoHighlight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.options.auto_highlight != policy {
            self.options.auto_highlight = policy;
            self.refresh_query_list(false, window, cx);
            cx.notify();
        }
    }

    /// Changes the native filter while keeping the current query.
    pub fn set_filter(&mut self, filter: ListFilter, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all_highlighted.take();
        self.select_all_bounds.borrow_mut().clear();
        self.options.filter = filter.clone();
        self.filter.replace(filter);
        self.refresh_query_list(false, window, cx);
        cx.notify();
    }

    /// Connects a shared async source to the editor's active query.
    pub fn connect_options(
        &mut self,
        source: Entity<AsyncOptions<ListEntry>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.weak_entity();
        let subscription = window.observe(&source, cx, move |_, window, cx| {
            _ = weak.update(cx, |combo, cx| combo.refresh_source(window, cx));
        });
        self.requested_page.take();
        self.source = Some((source.clone(), subscription));
        let query = self.get_query();
        let controlled = self.dirty.get();
        source.update(cx, |source, cx| {
            source.set_query(
                if controlled {
                    query.to_string()
                } else {
                    String::new()
                },
                false,
                cx,
            );
        });
        self.refresh_source(window, cx);
    }

    fn refresh_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((source, _)) = &self.source else {
            return;
        };
        let source = source.read(cx);
        let state = source.get_state();
        let query = self.get_query();
        // A selected label clears the local filter, but the application
        // still receives that label as its new search text.
        if state.query != query.as_ref() && (self.dirty.get() || !state.query.is_empty()) {
            return;
        }
        let status = state.status;
        // Keep the last successful page during a search. Inline completion
        // must never write a previous query's suggestion into the editor.
        let items = if self.options.inline_complete {
            source.current_items()
        } else {
            state.items
        }
        .to_vec()
        .into();
        self.set_status(status, cx);
        self.set_items(items, window, cx);
        if self.options.inline_complete
            && status == AsyncOptionsStatus::Idle
            && self.inline_value.is_none()
        {
            self.refresh_completion(window, cx);
        }
    }

    fn request_more(&self, cx: &mut Context<Self>) {
        if self.options.status == AsyncOptionsStatus::Loading
            || (self.source.is_none() && self.options.on_load_more.is_none())
        {
            return;
        }
        if let Some((source, _)) = &self.source
            && !source.read(cx).get_state().has_more
        {
            return;
        }
        let list = self.list.read(cx);
        let page = (list.count(), list.filter_query());
        if self.options.status != AsyncOptionsStatus::Error
            && self.requested_page.borrow().as_ref() == Some(&page)
        {
            return;
        }
        self.requested_page.replace(Some(page));
        if let Some((source, _)) = &self.source {
            source.update(cx, |source, cx| source.load_more(cx));
        } else if let Some(load) = &self.options.on_load_more {
            load();
        }
    }

    /// Reflects the application's latest async loading state.
    pub fn set_status(&mut self, status: AsyncOptionsStatus, cx: &mut Context<Self>) {
        if self.options.status != status {
            self.options.status = status;
            if self.is_open() {
                self.schedule_result_announcement(cx);
            }
            cx.notify();
        }
    }

    fn configure(&self, window: &mut Window, cx: &mut App) {
        self.popup
            .set_enter_duration(self.parts.content_props.enter_duration);
        let on_open_change = self.options.on_open_change.clone();
        let on_text_open_change = self.options.on_text_open_change.clone();
        let pending = self.pending_close.clone();
        let complete = self.options.on_open_change_complete.clone();
        let inspecting = self.agent_inspecting.clone();
        self.popup.configure(
            PopupOptions {
                open: self.options.open,
                modal: self.options.modal.map(Into::into),
                presentation: self.options.presentation.map(Into::into),
                dismissible: self.options.dismissible,
                exit_duration: self.parts.content_props.exit_duration,
                on_open_change_complete: complete,
                on_dismiss_attempt: self.options.on_dismiss_attempt.clone(),
                disabled: self.is_disabled(),
                on_open_change: Some(Rc::new(move |open, details| {
                    if let Some(callback) = &on_text_open_change {
                        reasons::notify(&open, details, callback);
                    } else if let Some(callback) = &on_open_change {
                        reasons::notify(&open, details, callback);
                    }
                    if !details.canceled() && !inspecting.get() {
                        pending.replace((!open).then(|| ComboboxChangeOptions {
                            reason: Some(details.reason),
                            event: details.event.clone(),
                        }));
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
    }

    /// Proposes a new selected value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &mut self,
        value: ComboboxSelection,
        how: ComboboxChangeOptions<ComboboxValueChangeReason>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.write_value(value, reasons::native(how), cx)
    }

    fn write_value(
        &mut self,
        value: ComboboxSelection,
        how: ChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        if how.reason != Some(ChangeReason::Reset) && !self.editable() {
            return false;
        }
        self.request_value(value, how, cx)
    }

    // Both forms and explicit Reset requests use the same cancelable writer.
    fn request_value(
        &mut self,
        value: ComboboxSelection,
        how: ChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        let equal = self.selected.values().len() == value.values().len()
            && self
                .selected
                .values()
                .iter()
                .zip(value.values())
                .all(|(old, new)| {
                    old.is_restored_key() == new.is_restored_key()
                        && self.options.control.equal(old, new)
                });
        if equal
            || self.options.multiple != matches!(value, ComboboxSelection::Multiple(_))
            || self
                .options
                .max_selected
                .is_some_and(|max| self.options.multiple && value.values().len() > max)
        {
            return false;
        }
        let interaction = how.resolve(ChangeReason::Imperative);
        #[cfg(debug_assertions)]
        let proposal = crate::kernel::dev::enabled()
            .then(|| self.proposal("value", self.options.selection_keys(&value), &interaction));
        let canceled = self
            .options
            .on_value_change
            .as_ref()
            .is_some_and(|callback| {
                dispatch(
                    &value,
                    reasons::interaction(interaction.clone()),
                    callback.as_ref(),
                )
            });
        #[cfg(debug_assertions)]
        if let Some((write, keys)) = proposal {
            write.change(keys, canceled, self.options.value.is_some());
        }
        if canceled {
            return false;
        }
        if self.options.value.is_none() {
            self.selected = value;
            if !self.options.multiple && !self.dirty.get() {
                let selected = self.selected.values().first();
                if interaction.reason == ChangeReason::Restore && self.options.query.is_none() {
                    let label = selected
                        .map(|value| value_label(&self.options, value))
                        .unwrap_or_default();
                    self.query.replace(label);
                    self.dirty.set(false);
                } else if interaction.reason == ChangeReason::Imperative
                    && let Some(new) = selected
                {
                    let label = value_label(&self.options, new);
                    if label != self.get_query()
                        && !self.notify_query(&label, None, false, interaction)
                        && self.options.query.is_none()
                    {
                        self.query.replace(label);
                        self.dirty.set(false);
                    }
                }
            }
        }
        cx.notify();
        true
    }

    /// Proposes a new query and refreshes the shared filtered list when accepted.
    #[doc(alias = "setQuery")]
    pub fn set_query(
        &mut self,
        value: impl Into<SharedString>,
        how: ComboboxChangeOptions<ComboboxQueryChangeReason>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.search(value, reasons::native(how), window, cx)
    }

    pub(crate) fn search(
        &mut self,
        value: impl Into<SharedString>,
        how: ChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // The native editor enforces user input locks. A controller can still
        // update the search independently of the guarded selection.
        if self.options.text_value && !self.editable() && how.reason != Some(ChangeReason::Reset) {
            return false;
        }
        self.change_query(value.into(), QueryWrite::Search, how, window, cx)
    }

    fn defer_marked_text(&self, value: &str, window: &mut Window, cx: &mut App) -> bool {
        let Some(editor) = self
            .editor
            .as_ref()
            .filter(|editor| editor.read(cx).is_composing())
        else {
            return false;
        };
        crate::lists::defer_marked_text(editor, value, window, cx)
    }

    #[cfg(debug_assertions)]
    fn proposal(
        &self,
        key: &'static str,
        value: serde_json::Value,
        interaction: &crate::kernel::EventDetails<ChangeReason, InputEvent>,
    ) -> (crate::kernel::dev::events::Write<'_>, serde_json::Value) {
        let write = crate::kernel::dev::events::Write {
            component: self.options.component(),
            id: &self.id,
            key,
            reason: interaction.reason,
            source: interaction.source,
        };
        write.trace(self.options.debug, &value);
        (write, value)
    }

    fn notify_query(
        &self,
        value: &SharedString,
        item: Option<crate::autocomplete::AutocompleteSuggestion>,
        composing: bool,
        interaction: crate::kernel::EventDetails<ChangeReason, InputEvent>,
    ) -> bool {
        #[cfg(debug_assertions)]
        let proposal = crate::kernel::dev::enabled().then(|| {
            let key = if self.options.text_value {
                "value"
            } else {
                "query"
            };
            self.proposal(key, value.as_str().into(), &interaction)
        });
        let canceled = if let Some(callback) = &self.options.on_text_change {
            dispatch(
                value,
                reasons::interaction(interaction),
                |value, details| {
                    let mut text = crate::autocomplete::AutocompleteValueChangeDetails {
                        change: details.clone(),
                        item,
                        composing,
                    };
                    callback(value, &mut text);
                    if text.canceled() {
                        details.cancel();
                    }
                },
            )
        } else if let Some(callback) = &self.options.on_query_change {
            crate::kernel::TextChangeDetails::dispatch(
                reasons::interaction(interaction),
                composing,
                |details| {
                    callback(value, details);
                },
            )
        } else {
            false
        };
        if !canceled && self.options.query.is_some() && self.options.on_text_change.is_some() {
            self.text_proposed.set(true);
        }
        #[cfg(debug_assertions)]
        if let Some((write, text)) = proposal {
            write.change(text, canceled, self.options.query.is_some());
        }
        canceled
    }

    fn change_query(
        &mut self,
        value: SharedString,
        write: QueryWrite,
        how: ChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let dirty = self.options.multiple
            || self.options.text_value
            || self.options.query.is_some()
            || matches!(write, QueryWrite::Search);
        if value == self.input_value() {
            if self.options.text_value && matches!(write, QueryWrite::Suggestion(_)) {
                self.clear_completion(cx);
                self.query.replace(value);
                self.refresh_query_list(true, window, cx);
                cx.notify();
                return true;
            }
            // The same text can switch from an unfiltered label to a search
            // (or back) without proposing a text change.
            let filter_changed = self.dirty.replace(dirty) != dirty;
            let settle = matches!(write, QueryWrite::Search)
                && self.is_open()
                && self.composition.borrow().is_none()
                && !value.trim().is_empty()
                && self.options.auto_highlight != ComboboxAutoHighlight::Off;
            if filter_changed || settle {
                self.refresh_query_list(settle, window, cx);
            }
            if filter_changed {
                cx.notify();
            }
            // Choosing an already displayed Autocomplete suggestion still closes its list.
            return matches!(write, QueryWrite::Suggestion(_));
        }
        let item = match write {
            QueryWrite::Suggestion(item) => Some(item),
            _ => None,
        };
        let reason = how.reason;
        let event = how.event.clone();
        let composing = self.defer_marked_text(&value, window, cx);
        if self.notify_query(
            &value,
            item,
            composing,
            how.resolve(ChangeReason::Imperative),
        ) {
            return false;
        }
        if composing && self.composition.borrow().is_none() {
            let previous = self.get_query();
            let filter = if self.dirty.get() {
                previous.clone()
            } else {
                SharedString::default()
            };
            self.composition
                .replace(Some((filter, previous.trim().is_empty())));
        }
        if !composing
            && reason == Some(ChangeReason::InputChange)
            && value.is_empty()
            && !self.options.multiple
            && !self.options.text_value
            && (self.parts.input_placement != ComboboxInputPlacement::Popup
                || self.popup.state().presentation == Presentation::Sheet)
            && let ComboboxSelection::Single(Some(previous)) = &self.selected
        {
            let previous = previous.clone();
            if self.write_value(
                ComboboxSelection::Single(None),
                ComboboxChangeOptions { reason, event },
                cx,
            ) {
                self.cleared_value = Some(previous);
            }
        }
        if self.options.query.is_none() {
            self.clear_completion(cx);
            self.dirty.set(dirty);
            self.query.replace(value);
            self.create_error = None;
            self.create_highlighted.set(false);
            self.select_all_highlighted.take();
            self.select_all_bounds.borrow_mut().clear();
            if composing {
                cx.notify();
                return true;
            }
            self.composition.take();
            if let Some((source, _)) = &self.source {
                let query = self.get_query().to_string();
                source.update(cx, |source, cx| source.set_query(query, false, cx));
                self.refresh_source(window, cx);
            }
            self.refresh_query_list(true, window, cx);
            self.schedule_result_announcement(cx);
        }
        cx.notify();
        true
    }

    fn announce(&self, message: ListAnnouncement, cx: &mut App) {
        let text = match &self.options.announcement {
            Some(announce) => announce(&message),
            None => Some(crate::lists::describe_list(&message)),
        };
        if let Some(text) = text {
            crate::platform::announce(
                text,
                crate::platform::AnnounceOptions {
                    window: self.window,
                    ..Default::default()
                },
                cx,
            );
        }
    }

    fn schedule_result_announcement(&mut self, cx: &mut Context<Self>) {
        self.announce_task = Some(cx.spawn(async |combo, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            _ = combo.update(cx, |combo, cx| {
                if combo.is_open() && combo.parts.status.is_none() {
                    combo.announce(
                        ListAnnouncement::Results {
                            count: combo.list.read(cx).count(),
                            query: combo.get_query(),
                            loading: combo.options.status == AsyncOptionsStatus::Loading,
                        },
                        cx,
                    );
                }
            });
        }));
    }

    /// Reads the highlighted application value.
    #[must_use]
    #[doc(alias = "getHighlighted")]
    pub fn get_highlighted(&self, cx: &App) -> Option<Value> {
        let key = self.highlight.borrow().clone()?;
        self.list.read(cx).value_of(&key)
    }

    fn emit_highlights(&self, cx: &mut Context<Self>) {
        if self.more_requested.replace(false) {
            self.request_more(cx);
        }
        self.dispatch_highlights(cx);
    }

    fn dispatch_highlights(&self, cx: &App) {
        for (key, details) in self.highlights.take() {
            if let Some(listener) = &self.options.on_highlight {
                let value = key.and_then(|key| self.list.read(cx).value_of(&key));
                listener(value.as_ref(), details);
            }
        }
    }

    fn item_state(&self, row: &crate::lists::Row) -> ComboboxItemState {
        let selected = self
            .options
            .control
            .selected(self.selected.values(), &row.value);
        let max_reached = !selected
            && self.options.multiple
            && self
                .options
                .max_selected
                .is_some_and(|max| self.selected.values().len() >= max);
        ComboboxItemState {
            label: row.label.clone(),
            selected,
            highlighted: self.highlight.borrow().as_ref() == Some(&row.key),
            disabled: !self.editable() || row.disabled || max_reached,
            max_reached,
        }
    }

    fn popup_editor(&self) -> bool {
        self.parts.input_placement == ComboboxInputPlacement::Popup
            || self.popup.state().presentation == Presentation::Sheet
    }

    fn editor_element(
        &mut self,
        text: Entity<crate::text::TextInput>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl Fn() -> Div + use<> {
        let state = ComboboxInputState {
            disabled: self.is_disabled(),
            open: self.is_open(),
            read_only: self.options.read_only,
            required: self.options.required,
        };
        text.update(cx, |input, _| input.set_popup_expanded(state.open));
        if self.options.open_on_focus && self.focus_watch.is_none() {
            let focus = text.read(cx).focus().clone();
            self.focus_watch = Some(cx.on_focus_in(&focus, window, |combo, window, cx| {
                if !combo.is_disabled()
                    && !combo.options.read_only
                    && combo.change_open(
                        true,
                        ComboboxChangeOptions {
                            reason: Some(ChangeReason::TriggerFocus),
                            event: None,
                        },
                        window,
                        cx,
                    )
                {
                    cx.notify();
                }
            }));
        }
        if self.editor_blur_watch.is_none() {
            let focus = text.read(cx).focus().clone();
            self.editor_blur_watch =
                Some(cx.on_focus_out(&focus, window, |combo, _, window, cx| {
                    combo.focus_out(window, cx)
                }));
        }
        if self.composition_watch.is_none() {
            let owner = cx.weak_entity();
            self.composition_watch = Some(window.observe(&text, cx, move |text, window, cx| {
                if !text.read(cx).is_composing() {
                    _ = owner.update(cx, |combo, cx| {
                        // Typing the final selected character leaves the visible value
                        // unchanged, so Input has no value proposal to dispatch.
                        if combo.inline_value.is_some()
                            && text.read(cx).inserted_at_end()
                            && !text.read(cx).has_preview()
                            && combo.inline_value.as_deref() == Some(text.read(cx).value())
                        {
                            combo.query.replace(combo.inline_value.take().unwrap());
                            combo.refresh_query_list(true, window, cx);
                            cx.notify();
                        }
                        if combo.composition.take().is_some() {
                            combo.notify_query(
                                &combo.get_query(),
                                None,
                                false,
                                ChangeOptions::default().resolve(ChangeReason::InputChange),
                            );
                            if let Some((source, _)) = &combo.source {
                                let query = combo.get_query().to_string();
                                source.update(cx, |source, cx| source.set_query(query, false, cx));
                                combo.refresh_source(window, cx);
                            }
                            combo.refresh_query_list(true, window, cx);
                            combo.schedule_result_announcement(cx);
                            cx.notify();
                        }
                    });
                }
            }));
        }
        let query = self.input_value();
        let controller = self.input.clone();
        let render = self.parts.input.clone();
        let owner = cx.weak_entity();
        let label = self.options.label.clone().or_else(|| {
            (self.parts.input_placement != ComboboxInputPlacement::Popup)
                .then(|| self.field.label.clone())
                .flatten()
        });
        let placeholder = self.options.placeholder.clone();
        let embed = !self.options.text_value || self.bound_to_form;
        // Autocomplete reopens on a press after Escape when focus never left.
        let open_on_input_press = !self.options.text_value || self.options.open_on_focus;

        let name = self.options.name.clone();
        let form = self.options.form.clone();
        move || {
            let observed = owner.clone();
            let press = owner.clone();
            render(
                ComboboxInput::bind(Input::new(), state)
                    .native_editor(text.clone())
                    .when(open_on_input_press, |input| {
                        input.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            _ = press.update(cx, |combo, cx| {
                                if !combo.is_open()
                                    && !combo.options.read_only
                                    && !combo
                                        .editor
                                        .as_ref()
                                        .is_some_and(|e| e.read(cx).is_composing())
                                {
                                    combo.change_open(
                                        true,
                                        ComboboxChangeOptions {
                                            reason: Some(ChangeReason::TriggerPress),
                                            event: Some(InputEvent::MouseDown(event.clone())),
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            });
                        })
                    })
                    .controller(&controller)
                    .value(query.clone())
                    .when_some(label.clone(), |input, label| input.aria_label(label))
                    .when_some(placeholder.clone(), |input, placeholder| {
                        input.placeholder(placeholder)
                    })
                    .when(embed, Input::embedded)
                    .when_some(name.clone(), |input, name| input.name(name))
                    .when_some(form.clone(), |input, form| input.form(form))
                    .on_value_change(move |query, proposed, window, cx| {
                        let accepted = observed
                            .update(cx, |combo, cx| {
                                let accepted = combo.complete_input(
                                    query.clone(),
                                    ComboboxChangeOptions {
                                        reason: Some(ChangeReason::InputChange),
                                        event: proposed.event.clone(),
                                    },
                                    window,
                                    cx,
                                );
                                if accepted {
                                    combo.change_open(
                                        true,
                                        ComboboxChangeOptions {
                                            reason: Some(ChangeReason::InputChange),
                                            event: proposed.event.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                }
                                accepted
                            })
                            .unwrap_or(false);
                        if !accepted {
                            proposed.cancel();
                        }
                    }),
            )
        }
    }

    fn trigger_label(&self) -> Option<&SharedString> {
        self.parts
            .trigger_label
            .as_ref()
            .or(self.options.label.as_ref())
            .or(self.field.label.as_ref())
    }

    fn trigger_element(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let state = ComboboxTriggerState {
            disabled: self.is_disabled(),
            open: self.is_open(),
            read_only: self.options.read_only,
            required: self.options.required,
        };
        let value = self
            .selected
            .values()
            .first()
            .map(|value| value_label(&self.options, value))
            .or_else(|| self.options.placeholder.clone())
            .unwrap_or_else(|| "Choose an option".into());
        let field_uses_trigger = self.parts.input_placement == ComboboxInputPlacement::Popup;
        let label = self
            .parts
            .trigger_label
            .clone()
            .or_else(|| {
                field_uses_trigger
                    .then(|| {
                        self.field
                            .label
                            .as_ref()
                            .map(|label| format!("{label} {value}").into())
                    })
                    .flatten()
            })
            .or_else(|| self.options.label.clone())
            .unwrap_or_else(|| "Combobox".into());
        let description = field_uses_trigger
            .then(|| {
                let phrases = [
                    self.field.invalid.then_some("Invalid"),
                    self.field.description.as_deref(),
                ];
                let text = phrases.into_iter().flatten().collect::<Vec<_>>().join(". ");
                (!text.is_empty()).then(|| SharedString::from(text))
            })
            .flatten();
        let trigger_focus = self.trigger_focus.clone();
        let control = self.trigger_control.clone();
        let inline = !self.popup_editor();
        let button = crate::button::Button::new()
            .popup_trigger(state.open, inline)
            .aria_label(label)
            .with_state(move |button, _| {
                let scope = crate::kernel::Scope::current();
                let handle = scope
                    .find::<crate::kernel::PrimitiveInstance<crate::button::ButtonApi>>()
                    .and_then(|button| button.context().parts().first("root"))
                    .map(|part| part.focus().clone());
                control.replace(handle);
                button.when_some(description, |button, description| {
                    button.aria_description(description)
                })
            });
        let button = ComboboxTrigger::bind_button(button, state, move || owner.upgrade());
        let visual = if let Some(render) = &self.parts.trigger {
            render(state, button)
        } else {
            div().child(button.child(value))
        };
        div().child(
            div()
                .id("combobox-anchor")
                .track_focus(&trigger_focus)
                .tab_stop(false)
                .child(visual),
        )
    }

    fn focus_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.focused(cx).is_none() && self.hold_touch_blur(window, cx) {
            return;
        }
        self.close_if_unfocused(window, cx);
    }

    fn close_if_unfocused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open()
            || self.root_focus.contains_focused(window, cx)
            || self.content_focus.contains_focused(window, cx)
        {
            return;
        }
        if window.focused(cx).is_none()
            && (self.popup.state().presentation == Presentation::Sheet
                || !window.is_window_active())
        {
            return;
        }
        self.popup.hold_content_blur(false);
        self.touch_press = None;
        self.change_open(
            false,
            ComboboxChangeOptions {
                reason: Some(ChangeReason::FocusOut),
                event: None,
            },
            window,
            cx,
        );
        self.reconcile_closed(window, cx);
        cx.notify();
    }

    fn reconcile_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            return;
        }
        self.touch_press = None;
        let Some(details) = self.pending_close.take() else {
            return;
        };
        self.list
            .update(cx, |list, cx| list.highlight(None, None, window, cx));
        self.emit_highlights(cx);
        self.select_all_highlighted.take();
        self.create_highlighted.set(false);
        if self.options.text_value {
            if details.reason == Some(ChangeReason::EscapeKey) && self.inline_value.is_some() {
                self.change_query(self.get_query(), QueryWrite::Search, details, window, cx);
            }
            return;
        }
        if self.options.multiple {
            if !self.options.keep_query {
                self.change_query("".into(), QueryWrite::Display, details, window, cx);
                self.sync_editor_query(cx);
            }
            return;
        }
        let previous = self.cleared_value.take();
        if !self.dirty.get() {
            return;
        }
        if self.options.allow_custom_value && !self.get_query().trim().is_empty() {
            // Closing settles typed text without forwarding the dismissal event.
            self.commit_custom(
                ChangeOptions {
                    reason: details.reason,
                    event: None,
                },
                window,
                cx,
            );
            self.sync_editor_query(cx);
            return;
        }
        if details.reason == Some(ChangeReason::EscapeKey)
            && self.selected.values().is_empty()
            && let Some(previous) = previous
        {
            self.write_value(
                ComboboxSelection::Single(Some(previous)),
                details.clone(),
                cx,
            );
        }
        let label = self
            .selected
            .values()
            .first()
            .map(|value| value_label(&self.options, value))
            .unwrap_or_default();
        self.change_query(label, QueryWrite::Display, details, window, cx);
        self.sync_editor_query(cx);
        self.dirty.set(self.options.query.is_some());
    }

    fn sync_editor_query(&self, cx: &mut App) {
        if let Some(editor) = &self.editor {
            let query = self.get_query();
            editor.update(cx, |editor, cx| {
                editor.set_controlled_value(Some(&query), cx);
                editor.set_controlled_value(None, cx);
            });
        }
    }

    // Returns whether the callback or this binding handled the default action.
    fn submit_text(&self, event: Option<InputEvent>, window: &mut Window, cx: &mut App) -> bool {
        if self
            .options
            .submit
            .as_ref()
            .is_some_and(|submit| !submit(&self.input_value(), event))
        {
            return true;
        }
        if self.bound_to_form {
            self.submit_form(window, cx);
            return true;
        }
        // The standalone native Input can submit its own form.
        false
    }

    fn submit_form(&self, window: &mut Window, cx: &mut App) {
        let form = self.native_form.clone();
        if form.strong_count() > 0 {
            window.defer(cx, move |window, cx| {
                if let Some(form) = form.upgrade() {
                    form.submit_implicitly(window, cx);
                }
            });
        }
    }

    fn commit_custom(
        &mut self,
        query_change: ChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = Value::from(SharedString::from(self.get_query().trim().to_owned()));
        let input = ChangeOptions {
            reason: Some(ChangeReason::InputChange),
            event: query_change.event.clone(),
        };
        if self.options.multiple {
            if !self
                .options
                .control
                .selected(self.selected.values(), &value)
            {
                let mut values = self.selected.values().to_vec();
                values.push(value);
                self.write_value(ComboboxSelection::Multiple(values), input, cx);
            }
            if !self.options.keep_query {
                self.change_query(
                    SharedString::default(),
                    QueryWrite::Display,
                    query_change,
                    window,
                    cx,
                );
            }
        } else {
            let accepted = self.write_value(ComboboxSelection::Single(Some(value)), input, cx);
            // A custom commit already settled the text. The ensuing popup close
            // must not submit it again while an owner is considering the request.
            self.dirty.set(false);
            if accepted {
                self.cleared_value = None;
                self.refresh_query_list(false, window, cx);
            } else {
                let label = self
                    .selected
                    .values()
                    .first()
                    .map(|value| value_label(&self.options, value))
                    .unwrap_or_default();
                self.change_query(label, QueryWrite::Display, query_change, window, cx);
            }
        }
    }

    fn exact_item(&self, query: &str, cx: &App) -> Option<crate::lists::Row> {
        let needle = crate::text::normalize(query);
        if needle.is_empty() {
            return None;
        }
        self.list
            .read(cx)
            .visible_rows()
            .iter()
            .find(|row| !row.pinned && crate::text::normalize(&row.label) == needle)
            .cloned()
    }

    fn choose(
        &mut self,
        value: Value,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.options.text_value {
            let query = value_label(&self.options, &value);
            let how = ComboboxChangeOptions {
                reason: Some(ChangeReason::ItemPress),
                event,
            };
            let item = crate::autocomplete::AutocompleteSuggestion {
                value: self.options.control.to_key(&value),
                label: query.clone(),
            };
            if self.change_query(query, QueryWrite::Suggestion(item), how.clone(), window, cx) {
                self.change_open(false, how.clone(), window, cx);
                if self.options.submit_on_select {
                    self.submit_text(how.event, window, cx);
                }
            }
            self.focus(window, cx);
            return;
        }
        let already_selected = !self.options.multiple
            && self
                .options
                .control
                .selected(self.selected.values(), &value);
        let next = if self.options.multiple {
            let mut values = self.selected.values().to_vec();
            if let Some(i) = values
                .iter()
                .position(|old| self.options.control.equal(&value, old))
            {
                values.remove(i);
            } else {
                values.push(value.clone());
            }
            ComboboxSelection::Multiple(values)
        } else {
            ComboboxSelection::Single(Some(value.clone()))
        };
        let how = ComboboxChangeOptions {
            reason: Some(ChangeReason::ItemPress),
            event,
        };
        let accepted = already_selected || self.write_value(next, how.clone(), cx);
        if self.options.multiple {
            if accepted && !self.options.keep_query {
                self.change_query(
                    SharedString::default(),
                    QueryWrite::Display,
                    how,
                    window,
                    cx,
                );
            }
        } else {
            let label = if accepted {
                value_label(&self.options, &value)
            } else {
                self.selected
                    .values()
                    .first()
                    .map(|value| value_label(&self.options, value))
                    .unwrap_or_default()
            };
            self.change_query(label, QueryWrite::Display, how.clone(), window, cx);
            self.change_open(false, how, window, cx);
        }
        if accepted {
            self.cleared_value = None;
        }
        self.focus(window, cx);
    }

    fn toggle_scoped_all(
        &mut self,
        scope: &SelectAllScope,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        let rows = self.list.read(cx).visible_rows();
        let state = ComboboxSelectAll::scoped_state(self, scope, &rows);
        if state.disabled {
            return;
        }
        let covered = rows.iter().filter(|row| scope.covers(row));
        let mut values = self.selected.values().to_vec();
        if state.checked {
            values.retain(|value| {
                !covered
                    .clone()
                    .any(|row| self.options.control.equal(&row.value, value))
            });
        } else {
            for row in covered {
                if !self.options.control.selected(&values, &row.value) {
                    values.push(row.value.clone());
                }
            }
        }
        self.write_value(
            ComboboxSelection::Multiple(values),
            ComboboxChangeOptions {
                reason: Some(ChangeReason::ItemPress),
                event,
            },
            cx,
        );
    }

    fn create_state(&self) -> Option<ComboboxCreateState> {
        let (props, _) = self.parts.create.as_ref()?;
        if !self.editable() || (!self.options.multiple && !self.dirty.get()) {
            return None;
        }
        let query = self.get_query();
        if !ComboboxCreate::present(props, &query, false) {
            return None;
        }
        // A filter can hide an existing label. Creation checks the source data.
        let needle = crate::text::normalize(query.trim());
        let exact_match = data_items(&self.options.items)
            .any(|item| crate::text::normalize(&item.label) == needle);
        (!exact_match).then(|| ComboboxCreateState {
            query: query.trim().to_owned().into(),
            highlighted: self.create_highlighted.get(),
            pending: self.create_task.is_some(),
            error: self.create_error.clone(),
        })
    }

    /// Cancels an outstanding create action and its pending announcement.
    pub fn cancel_create(&mut self, cx: &mut Context<Self>) {
        if self.create_task.take().is_some() {
            self.pending_announcement.take();
            cx.notify();
        }
    }

    fn create(&mut self, event: Option<InputEvent>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.create_state().filter(|state| !state.pending) else {
            return;
        };
        let Some((props, _)) = &self.parts.create else {
            return;
        };
        let query = state.query;
        let started = self.popup.session();
        let future = (props.on_create)(query.clone());
        self.create_error = None;
        self.pending_announcement = Some(cx.spawn_in(window, async |combo, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            _ = combo.update_in(cx, |combo, window, cx| {
                let message = combo
                    .options
                    .pending_announcement
                    .clone()
                    .unwrap_or_else(|| "Loading".into());
                crate::platform::announce(
                    message,
                    crate::platform::AnnounceOptions {
                        window: Some(window.window_handle()),
                        ..Default::default()
                    },
                    cx,
                );
            });
        }));
        self.create_task = Some(cx.spawn_in(window, async move |combo, cx| {
            let created = future.await;
            _ = combo.update_in(cx, |combo, window, cx| {
                combo.create_task.take();
                combo.pending_announcement.take();
                match created {
                    Err(error) => combo.create_error = Some(error),
                    Ok(None) => {
                        let options = ComboboxChangeOptions {
                            reason: Some(ChangeReason::ItemPress),
                            event,
                        };
                        if combo.options.multiple {
                            if !combo.options.keep_query
                                && combo.get_query().trim() == query.as_ref()
                            {
                                combo.change_query(
                                    "".into(),
                                    QueryWrite::Display,
                                    options,
                                    window,
                                    cx,
                                );
                            }
                        } else if combo.popup.session() == started {
                            combo.change_open(false, options, window, cx);
                        }
                    }
                    Ok(Some(value))
                        if combo.popup.session() == started
                            && combo.get_query().trim() == query.as_ref() =>
                    {
                        combo.choose(value, event, window, cx);
                    }
                    Ok(Some(value)) => {
                        let next = if combo.options.multiple {
                            let mut values = combo.selected.values().to_vec();
                            if !combo.options.control.selected(&values, &value) {
                                values.push(value);
                            }
                            ComboboxSelection::Multiple(values)
                        } else {
                            ComboboxSelection::Single(Some(value))
                        };
                        combo.write_value(
                            next,
                            ComboboxChangeOptions {
                                reason: Some(ChangeReason::ItemPress),
                                event,
                            },
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn remove_chip(&mut self, value: &Value, event: Option<InputEvent>, cx: &mut Context<Self>) {
        let ComboboxSelection::Multiple(mut values) = self.selected.clone() else {
            return;
        };
        values.retain(|item| !self.options.control.equal(item, value));
        if self.write_value(
            ComboboxSelection::Multiple(values),
            ComboboxChangeOptions {
                reason: Some(ChangeReason::RemovePress),
                event,
            },
            cx,
        ) {
            self.announce(
                ListAnnouncement::Removed {
                    label: value_label(&self.options, value),
                },
                cx,
            );
        }
    }

    fn highlight_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.create_highlighted.get() {
            self.select_all_highlighted.take();
            self.auto_placed.set(false);
            self.create_highlighted.set(true);
            self.list
                .update(cx, |list, cx| list.highlight(None, None, window, cx));
            self.emit_highlights(cx);
            self.scroll.scroll_to_bottom();
            cx.notify();
        }
    }

    fn highlight_all(
        &mut self,
        scope: SelectAllScope,
        event: InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.select_all_highlighted.borrow().as_ref() == Some(&scope) {
            return;
        }
        if matches!(event, InputEvent::Key(_)) {
            if let Some(bounds) = self.select_all_bounds.borrow().get(&scope) {
                let view = self.scroll.bounds();
                let offset = self.scroll.offset();
                let top = bounds.top() - view.top();
                let bottom = bounds.bottom() - view.bottom();
                self.scroll.set_offset(gpui::point(
                    offset.x,
                    offset.y
                        - if top < px(0.) {
                            top
                        } else {
                            bottom.max(px(0.))
                        },
                ));
            } else if scope == SelectAllScope::All {
                self.scroll.set_offset(gpui::Point::default());
            }
        }
        self.auto_placed.set(false);
        self.select_all_highlighted.replace(Some(scope));
        self.create_highlighted.set(false);
        self.list
            .update(cx, |list, cx| list.highlight(None, Some(event), window, cx));
        self.emit_highlights(cx);
        cx.notify();
    }

    fn navigate_select_all(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        if !matches!(key, "down" | "up")
            || event.keystroke.modifiers.modified()
            || self.create_highlighted.get()
            || (self.parts.select_all.is_none() && self.parts.group_select_all.is_none())
            || !self.options.multiple
        {
            return false;
        }
        enum Target<'a> {
            Bulk(SelectAllScope),
            Item(&'a SharedString),
        }
        let rows = self.list.read(cx).visible_rows();
        let mut targets = Vec::new();
        if self.parts.select_all.is_some()
            && !ComboboxSelectAll::scoped_state(self, &SelectAllScope::All, &rows).disabled
        {
            targets.push(Target::Bulk(SelectAllScope::All));
        }
        for segment in rows.chunk_by(|left, right| left.group == right.group) {
            if let Some(group) = segment[0]
                .group
                .as_ref()
                .filter(|_| self.parts.group_select_all.is_some())
            {
                let scope = SelectAllScope::Group(group.clone());
                if !ComboboxSelectAll::scoped_state(self, &scope, segment).disabled {
                    targets.push(Target::Bulk(scope));
                }
            }
            targets.extend(
                segment
                    .iter()
                    .filter(|row| !row.disabled)
                    .map(|row| Target::Item(&row.key)),
            );
        }
        let highlighted = self.highlight.borrow().clone();
        let current = targets.iter().position(|target| match target {
            Target::Bulk(scope) => self.select_all_highlighted.borrow().as_ref() == Some(scope),
            Target::Item(key) => highlighted.as_ref() == Some(*key),
        });
        let boundary = || {
            (self.options.r#loop && self.create_state().is_none()).then(|| {
                if key == "up" {
                    targets.len().saturating_sub(1)
                } else {
                    0
                }
            })
        };
        let next = match (current, key) {
            (Some(index), "up") => index.checked_sub(1).or_else(boundary),
            (Some(index), _) if index + 1 < targets.len() => Some(index + 1),
            (Some(_), _) => boundary(),
            (None, "up") => targets.len().checked_sub(1),
            (None, _) => Some(0),
        };
        let input = InputEvent::Key(event.clone());
        match next.and_then(|index| targets.get(index)) {
            Some(Target::Bulk(scope)) => {
                self.highlight_all(scope.clone(), input, window, cx);
                true
            }
            Some(Target::Item(key)) if self.select_all_highlighted.take().is_some() => {
                let key = (*key).clone();
                self.list.update(cx, |list, cx| {
                    list.highlight(Some(key), Some(input), window, cx)
                });
                true
            }
            None => self.select_all_highlighted.borrow().is_some(),
            _ => false,
        }
    }

    fn navigate_create(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        if !matches!(key, "down" | "up") || self.create_state().is_none() {
            return false;
        }
        if self.create_highlighted.get() {
            if key == "up" || self.options.r#loop {
                self.create_highlighted.set(false);
                let direction = if key == "up" {
                    ListMove::Last
                } else {
                    ListMove::First
                };
                self.list.update(cx, |list, cx| {
                    list.r#move(direction, Some(InputEvent::Key(event.clone())), window, cx);
                });
                self.emit_highlights(cx);
            }
            return true;
        }
        let rows = self.list.read(cx).visible_rows();
        let last = rows.iter().rfind(|row| !row.disabled);
        if (key == "down"
            && last.is_some_and(|row| Some(&row.key) == self.highlight.borrow().as_ref()))
            || last.is_none()
        {
            self.highlight_create(window, cx);
            return true;
        }
        false
    }

    fn chip_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.parts.chip.is_none() || event.keystroke.modifiers.modified() {
            return false;
        }
        let toward = if self.parts.rtl { "right" } else { "left" };
        let away = if self.parts.rtl { "left" } else { "right" };
        let key = event.keystroke.key.as_str();
        let visible = {
            let focus = self.chip_focus.borrow();
            self.selected
                .values()
                .iter()
                .filter_map(|value| {
                    let key = self.options.control.to_key(value);
                    focus
                        .get(&key)
                        .filter(|focus| focus.is_rendered(window))
                        .map(|focus| (value.clone(), focus.clone()))
                })
                .collect::<Vec<_>>()
        };
        if let Some(current) = visible
            .iter()
            .position(|(_, focus)| focus.is_focused(window))
        {
            match key {
                "backspace" | "delete" => {
                    self.remove_chip(
                        &visible[current].0,
                        Some(InputEvent::Key(event.clone())),
                        cx,
                    );
                    if current > 0 {
                        visible[current - 1].1.focus(window, cx);
                    } else {
                        self.focus(window, cx);
                    }
                }
                _ if key == toward => visible[current.saturating_sub(1)].1.focus(window, cx),
                _ if key == away => {
                    if let Some((_, focus)) = visible.get(current + 1) {
                        focus.focus(window, cx);
                    } else {
                        self.focus(window, cx);
                    }
                }
                _ => return false,
            }
        } else if key == toward
            && self.editor.as_ref().is_some_and(|editor| {
                let field = editor.read(cx);
                field.focus().is_focused(window) && field.caret_at_start()
            })
        {
            let Some((_, last)) = visible.last() else {
                return false;
            };
            last.focus(window, cx);
        } else {
            return false;
        }
        window.prevent_default();
        cx.stop_propagation();
        true
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_disabled()
            || self.options.read_only
            || self
                .input
                .editor()
                .is_some_and(|input| input.read(cx).is_composing())
            || self.inline_key(event, window, cx)
            || self.chip_key(event, window, cx)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "enter" && (event.is_held || window.default_prevented()) {
            #[cfg(target_family = "wasm")]
            if self.native_form.strong_count() > 0
                || self.is_open()
                || self.options.submit.is_some()
            {
                cx.stop_propagation();
            }
            return;
        }
        let input = Some(InputEvent::Key(event.clone()));
        match key {
            "enter" if self.is_open() && self.select_all_highlighted.borrow().is_some() => {
                let scope = self
                    .select_all_highlighted
                    .borrow()
                    .clone()
                    .expect("highlighted scope");
                self.toggle_scoped_all(&scope, input, cx);
            }
            "enter" | "space"
                if self.popup_editor()
                    && !self.is_open()
                    && (self.trigger_focus.is_focused(window)
                        || (key == "enter" && self.trigger_target().is_focused(window)))
                    && !event.is_held =>
            {
                self.change_open(
                    true,
                    ComboboxChangeOptions {
                        reason: Some(ChangeReason::TriggerPress),
                        event: input,
                    },
                    window,
                    cx,
                );
            }
            "enter" if self.options.text_value && self.get_highlighted(cx).is_none() => {
                self.change_open(
                    false,
                    ComboboxChangeOptions {
                        reason: Some(ChangeReason::InputCommit),
                        event: input.clone(),
                    },
                    window,
                    cx,
                );
                if self.submit_text(input, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
                return;
            }
            "enter"
                if self.is_open()
                    || (self.options.multiple
                        && self.options.allow_custom_value
                        && !self.get_query().trim().is_empty()) =>
            {
                if self.is_open() && self.create_highlighted.get() {
                    self.create(input, window, cx);
                } else if self.is_open()
                    && let Some(value) = self.get_highlighted(cx)
                {
                    self.choose(value, input, window, cx);
                } else if let Some(row) = self.exact_item(&self.get_query(), cx) {
                    if !self.item_state(&row).disabled {
                        self.choose(row.value, input, window, cx);
                    }
                } else if self.create_state().is_some() {
                    self.create(input, window, cx);
                } else if self.options.allow_custom_value && !self.get_query().trim().is_empty() {
                    self.commit_custom(
                        ChangeOptions {
                            reason: Some(ChangeReason::InputChange),
                            event: input.clone(),
                        },
                        window,
                        cx,
                    );
                    if !self.options.multiple {
                        self.change_open(
                            false,
                            ChangeOptions {
                                reason: Some(ChangeReason::ItemPress),
                                event: input,
                            },
                            window,
                            cx,
                        );
                    }
                }
            }
            "enter"
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|editor| editor.read(cx).focus().is_focused(window)) =>
            {
                // A closed field with no custom chip to add leaves Enter to
                // the form. Defer submission, but cancel web replay now.
                #[cfg(target_family = "wasm")]
                if self.native_form.strong_count() > 0 {
                    cx.stop_propagation();
                }
                self.submit_form(window, cx);
                return;
            }
            "backspace" if self.options.multiple && self.query.borrow().is_empty() => {
                let Some(value) = self.selected.values().last().cloned() else {
                    return;
                };
                self.remove_chip(&value, input, cx);
            }
            _ if !self.is_open() && closed_list_step(event, cx).is_some() => {
                let step = closed_list_step(event, cx).expect("closed navigation step");
                if !self.change_open(
                    true,
                    ComboboxChangeOptions {
                        reason: Some(ChangeReason::TriggerPress),
                        event: input.clone(),
                    },
                    window,
                    cx,
                ) {
                    return;
                }
                // Opening may already have placed the automatic highlight.
                // Otherwise a leading Select All precedes the first data row.
                let placed = self.highlight.borrow().is_some();
                if !placed && !self.navigate_select_all(event, window, cx) {
                    let direction = match step {
                        crate::lists::Step::Previous | crate::lists::Step::Last => ListMove::Last,
                        _ => ListMove::First,
                    };
                    self.list.update(cx, |list, cx| {
                        list.r#move(direction, input, window, cx);
                    });
                }
            }
            _ if self.is_open() && self.navigate_select_all(event, window, cx) => {}
            _ if self.is_open() && self.navigate_create(event, window, cx) => {}
            _ if self.is_open() => {
                if crate::lists::arrow_step(
                    key,
                    event.keystroke.modifiers,
                    crate::platform::is_apple(cx),
                )
                .is_none()
                    && !matches!(key, "pageup" | "pagedown")
                {
                    return;
                }
                self.list
                    .update(cx, |list, cx| list.keydown(event, window, cx));
            }
            _ => return,
        }
        self.emit_highlights(cx);
        self.fill_navigation(event, window, cx);
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

/// A handle that attaches to its mounted combobox.
#[derive(Clone, Debug, Default)]
pub struct ComboboxController(Rc<RefCell<Option<WeakEntity<Combobox>>>>);

/// Creates a controller without mounting a combobox yet.
#[must_use]
#[doc(alias = "createComboboxController")]
pub fn create_combobox_controller() -> ComboboxController {
    ComboboxController::default()
}

impl ComboboxController {
    pub(crate) fn entity(&self) -> Option<Entity<Combobox>> {
        self.0.borrow().as_ref()?.upgrade()
    }

    /// Reads the selected value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self, cx: &App) -> Option<ComboboxSelection> {
        Some(self.entity()?.read(cx).get_value().clone())
    }

    /// Reads the editable query.
    #[must_use]
    #[doc(alias = "getQuery")]
    pub fn get_query(&self, cx: &App) -> Option<SharedString> {
        Some(self.entity()?.read(cx).input_value())
    }

    /// Reads the highlighted value.
    #[must_use]
    #[doc(alias = "getHighlighted")]
    pub fn get_highlighted(&self, cx: &App) -> Option<Value> {
        self.entity()?.read(cx).get_highlighted(cx)
    }

    /// Reads the open state.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self, cx: &App) -> bool {
        self.entity().is_some_and(|combo| combo.read(cx).is_open())
    }

    /// Focuses the native input of the mounted combobox.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(input) = self.entity().map(|combo| combo.read(cx).input_controller()) {
            input.focus(window, cx);
        }
    }

    /// Proposes a selected value.
    ///
    /// An outside press can close the list. It cannot explain a value edit.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::combobox::*;
    /// # fn change(cx: &mut gpui::App) {
    /// create_combobox_controller().set_value(
    ///     ComboboxSelection::Single(None),
    ///     ComboboxChangeOptions {
    ///         reason: Some(ComboboxOpenChangeReason::OutsidePress),
    ///         event: None,
    ///     },
    ///     cx,
    /// );
    /// # }
    /// ```
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: ComboboxSelection,
        options: ComboboxChangeOptions<ComboboxValueChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.entity()
            .is_some_and(|combo| combo.update(cx, |combo, cx| combo.set_value(value, options, cx)))
    }

    /// Proposes a query.
    ///
    /// Restoring saved keys is a value operation.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::combobox::*;
    /// # fn change(window: &mut gpui::Window, cx: &mut gpui::App) {
    /// create_combobox_controller().set_query("ap", ComboboxChangeOptions {
    ///     reason: Some(ComboboxValueChangeReason::Restore),
    ///     event: None,
    /// }, window, cx);
    /// # }
    /// ```
    #[doc(alias = "setQuery")]
    pub fn set_query(
        &self,
        value: impl Into<SharedString>,
        options: ComboboxChangeOptions<ComboboxQueryChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.search(value, reasons::native(options), window, cx)
    }

    pub(crate) fn search(
        &self,
        value: impl Into<SharedString>,
        options: ChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.entity().is_some_and(|combo| {
            combo.update(cx, |combo, cx| combo.search(value, options, window, cx))
        })
    }

    /// Highlights a matching option.
    pub fn highlight(&self, value: Option<&Value>, window: &mut Window, cx: &mut App) -> bool {
        self.entity()
            .is_some_and(|combo| combo.update(cx, |combo, cx| combo.highlight(value, window, cx)))
    }

    /// Clears the value and input.
    pub fn clear(
        &self,
        options: ComboboxChangeOptions<ComboboxValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.entity()
            .is_some_and(|combo| combo.update(cx, |combo, cx| combo.clear(options, window, cx)))
    }

    /// Requests the popup state.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: ComboboxChangeOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.change_open(open, reasons::native(options), window, cx)
    }

    pub(crate) fn change_open(
        &self,
        open: bool,
        options: ChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.entity().is_some_and(|combo| {
            combo.update(cx, |combo, cx| combo.change_open(open, options, window, cx))
        })
    }

    /// Requests opening and resolves when the popup next closes.
    pub fn open(
        &self,
        options: crate::lists::ListOpenOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl std::future::Future<Output = crate::popups::PopupResult<()>> + use<> {
        self.open_popup(options.into_popup(), window, cx)
    }

    pub(crate) fn open_popup(
        &self,
        options: crate::popups::PopupOpenOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> impl std::future::Future<Output = crate::popups::PopupResult<()>> + use<> {
        let future = self
            .entity()
            .map(|combo| combo.update(cx, |combo, cx| combo.open_popup(options, window, cx)));
        async move {
            if let Some(future) = future {
                future.await
            } else {
                crate::popups::PopupResult {
                    reason: ChangeReason::Unmount,
                    return_value: None,
                    source: crate::kernel::ChangeSource::Programmatic,
                }
            }
        }
    }

    /// Requests popup dismissal.
    pub fn close(
        &self,
        options: ComboboxChangeOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(false, options, window, cx)
    }

    /// Requests the opposite popup state.
    pub fn toggle(
        &self,
        options: ComboboxChangeOptions<ComboboxOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let open = self.is_open(cx);
        self.set_open(!open, options, window, cx)
    }
}

fn data_items(items: &ListData) -> impl Iterator<Item = &crate::lists::ListItem> {
    items.iter().flat_map(|entry| match entry {
        ListEntry::Item(item) => std::slice::from_ref(item),
        ListEntry::Group { items, .. } => items.as_slice(),
        ListEntry::Separator => &[],
    })
}

fn selection_query(options: &ComboboxOptions, selection: &ComboboxSelection) -> SharedString {
    if options.multiple {
        return SharedString::default();
    }
    selection
        .values()
        .first()
        .map(|value| value_label(options, value))
        .unwrap_or_default()
}

fn value_label(options: &ComboboxOptions, value: &Value) -> SharedString {
    options
        .control
        .label(value, || {
            data_items(&options.items)
                .find(|item| options.control.equal(&item.value, value))
                .map(|item| item.label.clone())
        })
        .unwrap_or_else(|| options.control.fallback(value))
}

fn closed_list_step(event: &KeyDownEvent, cx: &App) -> Option<crate::lists::Step> {
    crate::lists::arrow_step(
        &event.keystroke.key,
        event.keystroke.modifiers,
        crate::platform::is_apple(cx),
    )
}

#[derive(Clone, Debug)]
struct ResultRow {
    key: SharedString,
    value: Value,
    state: ComboboxItemState,
    group_select_all: Option<(SelectAllScope, ComboboxSelectAllState)>,
}

#[derive(Clone, Debug)]
struct DisplayedResults {
    rows: Rc<[ResultRow]>,
    items: ListData,
    query: SharedString,
    uniform: bool,
}

#[derive(Clone)]
struct RowRenderer {
    owner: WeakEntity<Combobox>,
    item: Rc<dyn Fn(ComboboxItemState) -> Div>,
    item_text: Option<Rc<ItemTextRender>>,
    query: SharedString,
    match_mode: crate::text::MatchMode,
    group_label: Rc<GroupRender>,
    group_select_all: Option<Rc<GroupSelectAllRender>>,
    select_all_bounds: SelectAllBounds,
    separator: Rc<dyn Fn() -> Div>,
    interactive: bool,
}

fn render_select_all(
    scope: SelectAllScope,
    state: ComboboxSelectAllState,
    content: Div,
    owner: WeakEntity<Combobox>,
    bounds: SelectAllBounds,
    interactive: bool,
) -> gpui::AnyElement {
    if !interactive {
        return content.into_any_element();
    }
    let id: SharedString = match &scope {
        SelectAllScope::All => "combobox-select-all".into(),
        SelectAllScope::Group(key) => format!("combobox-select-all-{key}").into(),
    };
    let hover = owner.clone();
    let hovered = scope.clone();
    let measured = scope.clone();
    content
        .relative()
        .child(
            canvas(
                move |position, _, _| {
                    bounds.borrow_mut().insert(measured, position);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .id(id)
        .role(Role::ListBoxOption)
        .aria_selected(state.checked)
        .aria_toggled(if state.indeterminate {
            gpui::Toggled::Mixed
        } else {
            gpui::Toggled::from(state.checked)
        })
        .when(state.highlighted, |row| row.aria_active_descendant())
        .when(state.disabled, |row| {
            row.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
        })
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .when(!state.disabled, |row| {
            row.on_mouse_move(move |event, window, cx| {
                _ = hover.update(cx, |combo, cx| {
                    combo.highlight_all(
                        hovered.clone(),
                        InputEvent::MouseMove(event.clone()),
                        window,
                        cx,
                    );
                });
            })
            .on_click(move |event, _, cx| {
                _ = owner.update(cx, |combo, cx| {
                    combo.toggle_scoped_all(&scope, Some(InputEvent::Click(event.clone())), cx);
                });
            })
        })
        .into_any_element()
}

impl RowRenderer {
    fn draw(&self, row: ResultRow, position: Option<(usize, usize)>) -> Div {
        let click = self.owner.clone();
        let hover = self.owner.clone();
        let key = row.key.clone();
        let item_visual = if let Some(render) = &self.item_text {
            render(
                row.state.clone(),
                ComboboxItemText::state(&row.state.label, &self.query, self.match_mode),
            )
        } else {
            (self.item)(row.state.clone())
        };
        let item = if self.interactive {
            ComboboxItem::bind(item_visual, row.key, &row.state)
                .when_some(position, |item, (index, count)| {
                    item.aria_position_in_set(index + 1).aria_size_of_set(count)
                })
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .when(!row.state.disabled, |item| {
                    item.on_mouse_move(move |event, window, cx| {
                        _ = hover.update(cx, |combo, cx| {
                            if combo.create_highlighted.get()
                                || combo.select_all_highlighted.borrow().is_some()
                                || combo.highlight.borrow().as_ref() != Some(&key)
                            {
                                combo.create_highlighted.set(false);
                                combo.select_all_highlighted.take();
                                combo.list.update(cx, |list, cx| {
                                    list.highlight(
                                        Some(key.clone()),
                                        Some(InputEvent::MouseMove(event.clone())),
                                        window,
                                        cx,
                                    );
                                });
                                combo.emit_highlights(cx);
                                cx.notify();
                            }
                        });
                    })
                    .on_click(move |event, window, cx| {
                        _ = click.update(cx, |combo, cx| {
                            combo.choose(
                                row.value.clone(),
                                Some(InputEvent::Click(event.clone())),
                                window,
                                cx,
                            );
                        });
                    })
                })
                .into_any_element()
        } else {
            item_visual.into_any_element()
        };
        div().child(item)
    }

    fn draw_list(
        &self,
        entries: &[ListEntry],
        rows: &[ResultRow],
        reveal: Option<usize>,
        scroll: &ScrollHandle,
    ) -> Vec<gpui::AnyElement> {
        let mut children = Vec::with_capacity(entries.len());
        let mut remaining = rows.iter().enumerate().peekable();
        // Grouped options are not direct ScrollHandle children. Reveal the
        // requested row at its position after filtering and heading layout.
        let draw = |(index, row): (usize, &ResultRow)| {
            let item = self.draw(row.clone(), None);
            if reveal != Some(index) {
                return item;
            }
            let scroll = scroll.clone();
            item.on_children_prepainted(move |children, window, cx| {
                if let Some(bounds) = children.first() {
                    let before = scroll.offset();
                    crate::lists::reveal_scroll_row(&scroll, *bounds);
                    if scroll.offset() != before {
                        window.defer(cx, |window, _| window.refresh());
                    }
                }
            })
        };
        let mut separator = false;
        for (index, entry) in entries.iter().enumerate() {
            let content = match entry {
                ListEntry::Separator => {
                    separator = true;
                    continue;
                }
                ListEntry::Item(_) => {
                    draw(remaining.next().expect("one row per visible item")).into_any_element()
                }
                ListEntry::Group { label, items } => {
                    if items.is_empty() {
                        continue;
                    }
                    let mut body = div();
                    if !label.is_empty() {
                        body = body.child(
                            ComboboxGroupLabel::bind((self.group_label)(label.clone()))
                                .aria_label(label.clone()),
                        );
                    }
                    if let Some((scope, state)) = remaining
                        .peek()
                        .and_then(|(_, row)| row.group_select_all.clone())
                        && let Some(render) = &self.group_select_all
                    {
                        body = body.child(render_select_all(
                            scope,
                            state,
                            render(label.clone(), state),
                            self.owner.clone(),
                            self.select_all_bounds.clone(),
                            self.interactive,
                        ));
                    }
                    let group = ComboboxGroup::bind(
                        body.children(remaining.by_ref().take(items.len()).map(draw)),
                    )
                    .when(!label.is_empty(), |group| group.aria_label(label.clone()));
                    div()
                        .id(("combobox-section", index))
                        .child(group)
                        .into_any_element()
                }
            };
            if std::mem::take(&mut separator) {
                let section = div()
                    .id(("combobox-divider", index))
                    .child(ComboboxSeparator::bind((self.separator)()));
                children.push(section.child(content).into_any_element());
            } else {
                children.push(content);
            }
        }
        children
    }
}

impl Combobox {
    fn capture_results(&self, cx: &App) -> DisplayedResults {
        let list = self.list.read(cx);
        let items = list.items();
        let visible = list.visible_rows();
        let mut rows = visible
            .iter()
            .map(|row| ResultRow {
                key: row.key.clone(),
                value: row.value.clone(),
                state: self.item_state(row),
                group_select_all: None,
            })
            .collect::<Vec<_>>();
        if self.options.multiple && self.parts.group_select_all.is_some() {
            let mut start = 0;
            for segment in visible.chunk_by(|left, right| left.group == right.group) {
                if let Some(key) = &segment[0].group {
                    let scope = SelectAllScope::Group(key.clone());
                    let state = ComboboxSelectAll::scoped_state(self, &scope, segment);
                    rows[start].group_select_all = Some((scope, state));
                }
                start += segment.len();
            }
        }
        DisplayedResults {
            rows: rows.into(),
            // Empty groups and trailing separators never draw a row.
            uniform: items
                .iter()
                .rev()
                .filter(
                    |entry| !matches!(entry, ListEntry::Group { items, .. } if items.is_empty()),
                )
                .skip_while(|entry| matches!(entry, ListEntry::Separator))
                .all(|entry| matches!(entry, ListEntry::Item(_))),
            items,
            query: self.get_query(),
        }
    }
}

// Input resolves its Field and any part-supplied label during layout. Read
// that name after the editor has bound, including inside a popup header.
#[derive(IntoElement)]
struct ResultsList {
    surface: gpui::Stateful<Div>,
    editor: Entity<crate::text::TextInput>,
}

impl RenderOnce for ResultsList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.surface
            .when_some(self.editor.read(cx).accessible_label(), |list, label| {
                list.aria_label(label)
            })
    }
}

impl Render for Combobox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        self.configure(window, cx);
        if self.editor.is_none() && self.is_open() {
            self.initial_highlight(None, window, cx);
        }
        self.reconcile_closed(window, cx);
        if self.blur_watch.is_none() {
            self.blur_watch =
                Some(
                    cx.on_focus_out(&self.root_focus, window, |combo, event, window, cx| {
                        let editor_blurred = combo.editor.as_ref().is_some_and(|editor| {
                            event.blurred.upgrade().as_ref() == Some(editor.read(cx).focus())
                        });
                        if !editor_blurred {
                            combo.focus_out(window, cx);
                        }
                    }),
                );
        }
        let inspecting = self.agent_inspecting.get();
        let open = self.is_open() && !inspecting;
        let popup_editor = self.popup_editor();
        let dedicated_popup_editor = self.parts.input_placement == ComboboxInputPlacement::Popup;
        let text = self
            .editor
            .get_or_insert_with(|| cx.new(|cx| crate::text::TextInput::new("", window, cx).bare()))
            .clone();
        let editor = self.editor_element(text.clone(), window, cx);
        let bounds = self.bounds.clone();
        let tracks_width = self.parts.chips_overflow.is_some();
        let release = self.popup.clone();
        let measured = canvas(
            move |bounds_now, window, _| {
                let old = bounds.replace(bounds_now);
                if tracks_width && old.size.width != bounds_now.size.width {
                    window.request_animation_frame();
                }
            },
            move |_, _, window, _| release.watch_release(window),
        )
        .absolute()
        .size_full();
        let field = if popup_editor {
            self.trigger_element(cx).into_any_element()
        } else if self.parts.chip.is_some() {
            let label = self
                .parts
                .chips_label
                .clone()
                .or_else(|| self.options.label.clone())
                .or_else(|| self.field.label.clone());
            ComboboxChips::bind((self.parts.chips)())
                .when_some(label, |chips, label| chips.aria_label(label))
                .children(self.chip_elements(cx))
                .child(editor())
                .into_any_element()
        } else {
            editor().into_any_element()
        };
        let mut root = div()
            .id(("combobox", cx.entity_id()))
            .track_focus(&self.root_focus)
            .relative()
            .role(Role::ComboBox)
            .when_some(
                (open && popup_editor)
                    .then(|| {
                        self.options
                            .label
                            .clone()
                            .or_else(|| self.field.label.clone())
                    })
                    .flatten(),
                |root, label| root.aria_label(label),
            )
            .aria_expanded(open)
            .child(measured)
            .child(field)
            .when(
                !popup_editor
                    && self.parts.input_placement == ComboboxInputPlacement::Anchor
                    && self.parts.trigger.is_some(),
                |root| root.child(self.trigger_element(cx)),
            )
            .capture_key_down(
                cx.listener(|this, event, window, cx| this.keydown(event, window, cx)),
            );
        let exiting = !inspecting && !open && self.popup.state().mounted;
        if !open && !exiting {
            self.displayed_results = None;
        }
        if !inspecting && (open || exiting || self.parts.content_props.keep_mounted) {
            let content = self.parts.content.clone();
            let empty = self.parts.empty.clone();
            let owner = cx.weak_entity();
            let displayed = if exiting {
                self.displayed_results
                    .clone()
                    .unwrap_or_else(|| self.capture_results(cx))
            } else {
                self.capture_results(cx)
            };
            if open && !self.parts.content_props.exit_duration.is_zero() {
                self.displayed_results = Some(displayed.clone());
            }
            let states = displayed.rows;
            let reveal = self.reveal.take().filter(|&index| {
                open && states.get(index).is_some_and(|row| row.state.highlighted)
            });
            if displayed.uniform
                && let Some(index) = reveal
            {
                if self.parts.virtualized_height.is_some() {
                    self.virtual_scroll
                        .scroll_to_item(index, ScrollStrategy::Nearest);
                } else {
                    self.scroll.scroll_to_item(index);
                }
            }
            let status = self.parts.status.clone();
            let status_before_list = self.parts.status_before_list;
            let select_all = self
                .parts
                .select_all
                .as_ref()
                .filter(|_| open && self.options.multiple)
                .map(|render| (ComboboxSelectAll::state(self, cx), render.clone()));
            let query = displayed.query;
            let create = self.create_state().filter(|_| open).and_then(|state| {
                self.parts
                    .create
                    .as_ref()
                    .map(|(_, render)| (state, render.clone()))
            });
            let draw_row = RowRenderer {
                owner: owner.clone(),
                item: self.parts.item.clone(),
                item_text: self.parts.item_text.clone(),
                query: query.clone(),
                match_mode: if matches!(self.options.filter, ListFilter::StartsWith) {
                    crate::text::MatchMode::StartsWith
                } else {
                    crate::text::MatchMode::Contains
                },
                group_label: self.parts.group_label.clone(),
                group_select_all: self.parts.group_select_all.clone(),
                select_all_bounds: self.select_all_bounds.clone(),
                separator: self.parts.separator.clone(),
                interactive: open,
            };
            let popup = ComboboxContent::bind(self, window, cx, {
                let scroll = self.scroll.clone();
                let virtual_scroll = self.virtual_scroll.clone();
                let request_on_scroll =
                    open && (self.options.on_load_more.is_some() || self.source.is_some());
                let virtual_height = self.parts.virtualized_height.filter(|_| displayed.uniform);
                move |content_state| {
                    let status_state = ComboboxStatusState {
                        count: states.len(),
                        loading: content_state.status == AsyncOptionsStatus::Loading,
                        status: content_state.status,
                    };
                    let scroll_to_watch = if virtual_height.is_some() {
                        virtual_scroll.0.borrow().base_handle.clone()
                    } else {
                        scroll.clone()
                    };
                    let mut list_surface = content();
                    if request_on_scroll {
                        let owner = owner.clone();
                        let previous = scroll_to_watch.offset().y;
                        list_surface
                            .interactivity()
                            .on_scroll(move |_, window, cx| {
                                let owner = owner.clone();
                                let handle = scroll_to_watch.clone();
                                window.defer(cx, move |_, cx| {
                                    let end = handle.max_offset().y;
                                    // GPUI reports wheel input even at a boundary. Match
                                    // createLoadMore only when the list actually scrolls.
                                    let offset = (-handle.offset().y).clamp(gpui::px(0.), end);
                                    if offset != -previous && offset >= end - gpui::px(40.) {
                                        _ = owner.update(cx, |combo, cx| {
                                            combo.request_more(cx);
                                            cx.notify();
                                        });
                                    }
                                });
                            });
                    }
                    let list = match virtual_height {
                        Some(height) if !states.is_empty() => {
                            let visible_rows = states.clone();
                            let draw = draw_row.clone();
                            ComboboxList::surface(list_surface).child(
                                gpui::uniform_list(
                                    "combobox-virtual-list",
                                    states.len(),
                                    move |range, _, _| {
                                        range
                                            .map(|index| {
                                                draw.draw(
                                                    visible_rows[index].clone(),
                                                    Some((index, visible_rows.len())),
                                                )
                                            })
                                            .collect()
                                    },
                                )
                                // Measure the list against the popup's available space. A fixed
                                // viewport scrolls the highlight into the clipped area below it.
                                .with_sizing_behavior(gpui::ListSizingBehavior::Infer)
                                .max_h(height)
                                .min_h_0()
                                .w_full()
                                .track_scroll(&virtual_scroll),
                            )
                        }
                        _ => ComboboxList::bind(list_surface, &scroll)
                            .when_some(
                                empty.as_ref().filter(|_| create.is_none()),
                                |list, render| {
                                    list.children(ComboboxEmpty::bind(
                                        ComboboxEmptyState {
                                            empty: states.is_empty(),
                                            loading: status_state.loading,
                                            query: query.clone(),
                                        },
                                        |state| render(state),
                                    ))
                                },
                            )
                            .children(draw_row.draw_list(
                                &displayed.items,
                                &states,
                                reveal.filter(|_| !displayed.uniform),
                                &scroll,
                            )),
                    };
                    let mut summary = status
                        .as_ref()
                        .map(|render| ComboboxStatus::bind(status_state, |state| render(state)));
                    div()
                        .when(
                            content_state.open && content_state.presentation != Presentation::Sheet,
                            |popup| popup.relative().child(touch::watch(owner.clone())),
                        )
                        .when(popup_editor && content_state.open, |popup| {
                            let editor = editor();
                            let header = if dedicated_popup_editor {
                                div().child(crate::kernel::Scope::default().wrap(editor))
                            } else {
                                editor
                            };
                            if content_state.presentation == Presentation::Sheet {
                                popup.child(
                                    ComboboxHeader::bind(header)
                                        .debug_selector(|| "combobox-header".into()),
                                )
                            } else {
                                popup.child(header)
                            }
                        })
                        .when(status_before_list, |popup| popup.children(summary.take()))
                        .when_some(select_all.clone(), |popup, (state, render)| {
                            popup.child(render_select_all(
                                SelectAllScope::All,
                                state,
                                render(state),
                                owner.clone(),
                                draw_row.select_all_bounds.clone(),
                                open,
                            ))
                        })
                        .child(ResultsList {
                            surface: list,
                            editor: text.clone(),
                        })
                        .when_some(create.clone(), |popup, (state, render)| {
                            let click = owner.clone();
                            let hover = owner.clone();
                            popup.child(ComboboxCreate::bind(&state, render(state.clone())).when(
                                !state.pending,
                                |item| {
                                    item.on_mouse_move(move |_, window, cx| {
                                        _ = hover.update(cx, |combo, cx| {
                                            combo.highlight_create(window, cx)
                                        });
                                    })
                                    .on_click(
                                        move |event, window, cx| {
                                            _ = click.update(cx, |combo, cx| {
                                                combo.create(
                                                    Some(InputEvent::Click(event.clone())),
                                                    window,
                                                    cx,
                                                );
                                            });
                                        },
                                    )
                                },
                            ))
                        })
                        .children(summary)
                }
            });
            if let Some(content) = popup {
                root = root.child(content);
            }
        }
        root
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "combobox")))]
mod tests {
    use super::*;
    use crate::lists::ListItem;
    use gpui::TestAppContext;

    #[derive(Clone, Debug)]
    struct City(u32, &'static str);

    impl crate::kernel::ItemKey for City {
        fn item_key(&self) -> SharedString {
            panic!("the combobox supplies the key callback")
        }
    }

    #[gpui::test]
    fn ime_keeps_the_previous_filter_until_composition_commits(cx: &mut TestAppContext) {
        use gpui::EntityInputHandler as _;
        let (combo, cx) = cx.add_window_view(|_, cx| {
            Combobox::new(
                ComboboxOptions::default().items(Rc::from([
                    ListItem::new("zurich", "Zürich").into(),
                    ListItem::new("tokyo", "東京").into(),
                    ListItem::new("osaka", "大阪").into(),
                ])),
                cx,
            )
        });
        combo.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        let editor = combo.read_with(cx, |combo, _| combo.editor.clone().unwrap());
        editor.update_in(cx, |editor, window, cx| {
            editor.replace_and_mark_text_in_range(None, "とうk", None, window, cx);
            editor.replace_and_mark_text_in_range(None, "東京", None, window, cx);
        });
        combo.read_with(cx, |combo, cx| {
            assert_eq!(editor.read(cx).value(), "東京");
            assert_eq!(combo.list.read(cx).count(), 3);
        });
        editor.update_in(cx, |editor, window, cx| editor.unmark_text(window, cx));
        cx.run_until_parked();
        combo.read_with(cx, |combo, cx| {
            assert_eq!(combo.get_query(), "東京");
            let rows = combo.list.read(cx).visible_rows();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].key, "tokyo");
        });
        combo.update_in(cx, |combo, window, cx| {
            combo.set_query("z", Default::default(), window, cx);
        });
        editor.update_in(cx, |editor, window, cx| {
            editor.replace_and_mark_text_in_range(Some(0..1), "z¨", None, window, cx);
        });
        combo.read_with(cx, |combo, cx| {
            let rows = combo.list.read(cx).visible_rows();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].key, "zurich");
        });
    }

    #[gpui::test]
    fn popup_keeps_one_native_editor_when_the_header_mounts(cx: &mut TestAppContext) {
        let (combo, cx) = cx.add_window_view(|_, cx| {
            let mut combo = Combobox::new(ComboboxOptions::default(), cx);
            combo.set_parts(
                ComboboxParts {
                    input_placement: ComboboxInputPlacement::Popup,
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        let editor = combo.read_with(cx, |combo, _| combo.editor.as_ref().unwrap().entity_id());
        combo.update_in(cx, |combo, window, cx| {
            combo.set_open(true, Default::default(), window, cx);
        });
        cx.run_until_parked();
        combo.read_with(cx, |combo, _| {
            assert!(combo.is_open());
            assert_eq!(combo.input.editor().unwrap().entity_id(), editor);
        });
    }

    #[gpui::test]
    fn virtualized_results_render_a_small_window_of_the_data(cx: &mut TestAppContext) {
        let mounted = Rc::new(Cell::new(0));
        let count = mounted.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| {
            let options = ComboboxOptions::default().default_open(true).items(
                (0..10_000)
                    .map(|index| ListItem::new(index.to_string(), format!("Item {index}")).into())
                    .chain([
                        ListEntry::Group {
                            label: "Empty".into(),
                            items: Vec::new(),
                        },
                        ListEntry::Separator,
                    ])
                    .collect::<Vec<_>>()
                    .into(),
            );
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(
                ComboboxParts {
                    virtualized_height: Some(gpui::px(160.)),
                    item: Rc::new(move |state| {
                        count.set(count.get() + 1);
                        div()
                            .h(gpui::px(32.))
                            .when(state.highlighted, |item| {
                                item.debug_selector(|| "highlighted".into())
                            })
                            .child(state.label)
                    }),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        cx.run_until_parked();
        assert!(
            (1..200).contains(&mounted.get()),
            "rendered {} items",
            mounted.get()
        );
        view.update_in(cx, |combo, window, cx| {
            assert!(combo.highlight(Some(&"9999".into()), window, cx));
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("highlighted").is_some());
        assert!(mounted.get() < 400);
    }

    #[gpui::test]
    fn choosing_a_multiple_value_preserves_the_query_when_requested(cx: &mut TestAppContext) {
        let (combo, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default().keep_query(true);
            options.multiple = true;
            options.items = Rc::from([
                ListItem::new("apple", "Apple").into(),
                ListItem::new("apricot", "Apricot").into(),
            ]);
            Combobox::new(options, cx)
        });
        combo.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        cx.simulate_keystrokes("a p down enter");
        combo.read_with(cx, |combo, _| {
            assert!(combo.is_open());
            assert_eq!(combo.get_query(), "ap");
            assert_eq!(combo.get_value().values(), &[Value::from("apple")]);
        });
    }

    #[gpui::test]
    fn creating_an_unmatched_value_selects_the_returned_item(cx: &mut TestAppContext) {
        let (combo, cx) = cx.add_window_view(|_, cx| {
            let mut combo = Combobox::new(ComboboxOptions::default(), cx);
            combo.set_parts(
                ComboboxParts {
                    create: Some((
                        ComboboxCreateProps {
                            min_length: 2,
                            on_create: Rc::new(|query| {
                                Box::pin(async move { Ok(Some(Value::from(query))) })
                            }),
                        },
                        Rc::new(|state| div().child(state.query)),
                    )),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        combo.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        cx.simulate_keystrokes("n e w enter");
        cx.run_until_parked();
        combo.read_with(cx, |combo, _| {
            assert_eq!(combo.get_value().values(), &[Value::from("new")]);
            assert!(!combo.is_open());
        });
    }

    #[gpui::test]
    fn combobox_filters_and_selects_application_values_with_native_input(cx: &mut TestAppContext) {
        let (combo, cx) = cx.add_window_view(|_, cx| {
            let mut options = ComboboxOptions::default()
                .item_to_value(|value| value.get::<City>().unwrap().0.to_string().into())
                .item_to_label(|value| value.get::<City>().unwrap().1.into())
                .is_item_equal_to_value(|a, b| {
                    a.get::<City>().unwrap().0 == b.get::<City>().unwrap().0
                });
            options.items = Rc::from([
                ListItem::new(City(1, "Vancouver"), "Vancouver").into(),
                ListItem::new(City(2, "Victoria"), "Victoria").into(),
            ]);
            Combobox::new(options, cx)
        });
        combo.update_in(cx, |combo, window, cx| combo.focus(window, cx));
        cx.simulate_keystrokes("v i down enter");
        combo.read_with(cx, |combo, cx| {
            assert!(!combo.is_open());
            assert_eq!(combo.get_query().as_ref(), "Victoria");
            assert_eq!(combo.get_value().values()[0].get::<City>().unwrap().0, 2);
            assert_eq!(combo.list.read(cx).count(), 2);
        });
    }
}
