//! Upstream: `select` in `@ui-sdk/core`, `packages/core/src/components/select/select.ts`.
//!
//! Upstream's `multiple` and `defaultValue: ["viewer"]` options are:
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::select::*;
//! # fn roles() -> impl IntoElement {
//! Select::new().multiple().default_value(["viewer"])
//! # }
//! ```
//!
//! Forced adaptations:
//!
//! - `live`, `direct` and `selects` limit which parts render → the root's view
//!   renders: GPUI renders whole views.
//! - A root renders no element → [`Select`] is a plain `div` an app can style:
//!   GPUI's `Display` has no `display: contents`.
//! - React context → `Scope`, set in all three element passes: lists build rows
//!   in the second pass.
//! - Instance identity from the tree → a `Select` is told apart by where it is
//!   written, then by its order among those drawn from that place in a frame. A
//!   list that reorders needs `.id()`: keyed state needs an ID.
//! - `textContent` names an item → only text passed straight to the part
//!   counts, otherwise `label` or `SelectItemText`: an element's text can't be
//!   read without downcasting it.
//! - CSS variables and data attributes → state passed to `with_state`,
//!   including `geometry` ([`PopupGeometry`](crate::platform::PopupGeometry),
//!   with the transform origin): no CSS.
//! - A child function such as `SelectList`'s → `with_state(|list, state| ..)`: a
//!   Rust child can't be either a node or a function.
//! - `loop` → `r#loop`: a Rust keyword, kept as a raw identifier.
//! - `itemKey` reads an object value's `value` or `id` at runtime → the
//!   [`ItemKey`](crate::kernel::ItemKey) trait gives the default key: Rust can't read a field a type
//!   doesn't declare.
//! - `value: T | T[]` by `multiple` → `.multiple()` returns `Select<T, Multiple>`:
//!   one Rust method has one type.
//! - `SelectItemIcon` children cloned into `SelectValueIcon` → it takes a
//!   function: `AnyElement` isn't `Clone`.
//! - `aria-disabled`, `-required`, `-readonly` → `aria_description`
//!   "Unavailable", "Required", "Read only"; `aria-labelledby` → the label's text
//!   is copied; `aria-controls` and `aria-haspopup` are absent: GPUI has no
//!   setters for them.
//! - Virtual focus reports the active item → only to a focused ancestor, so not
//!   from the trigger.
//! - The browser moves focus on Tab → `Select` closes and moves focus itself:
//!   GPUI gives Tab no default.
//! - The trigger opens on `pointerdown` → same, and it claims the press so
//!   GPUI's focus doesn't run last.
//! - A clear button over the trigger → the slot occludes: overlapping siblings
//!   all hear a press unless a hitbox blocks it.
//! - A hidden list is prepared on `pointerenter` or focus → same, as a
//!   `display: none` layout: hidden children lay out but never prepaint.
//! - `<input>` in `SelectInput` → this crate's `TextInput`, drawn bare. Its
//!   accessible role is a text input, not a combobox: GPUI has no text field.
//!
//! Select: a button that opens a list of options and shows the chosen one,
//! like a native `<select>`.
//!
//! Compose the parts inside a [`Select`]. They have no styles of their own.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::select::*;
//! # fn select() -> impl IntoElement {
//! Select::new()
//!     .placeholder("Select a role")
//!     .child(SelectTrigger::new().child(SelectValue::new()).child("▾"))
//!     .child(
//!         SelectContent::new()
//!             .child(SelectItem::new("viewer").child("Viewer"))
//!             .child(SelectItem::new("editor").child("Editor")),
//!     )
//! # }
//! ```

mod api;
mod binding;
pub use binding::SelectBinding;
mod core;
mod input;
mod swipe;
pub use api::*;
mod slots;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "select")))]
mod tests;

use crate::lists::{
    AsyncOptionsStatus, ListAnnouncement, ListFilter, ListHighlightDetails, ListItem,
    ListOpenOptions,
};
use crate::lists::{ListEntry, Value};
pub use core::{
    SelectApi, SelectContentProps, SelectDetails, SelectDismissAttempt, SelectFinalFocus,
    SelectFocusResolver, SelectInitialFocus, SelectKey, SelectModal, SelectOptions,
    SelectPresentation, SelectSharedOptions, SelectState,
};
pub use slots::{
    SelectArrowState, SelectClearProps, SelectClearState, SelectContentState, SelectEmptyState,
    SelectGroupLabelProps, SelectInputProps, SelectInputState, SelectItemIconProps,
    SelectItemIconState, SelectItemIndicatorProps, SelectItemIndicatorState, SelectItemProps,
    SelectItemState, SelectItemTextState, SelectLabelState, SelectListState,
    SelectScrollArrowState, SelectSelectAllState, SelectStatusState, SelectTriggerProps,
    SelectTriggerState, SelectValueProps, SelectValueState,
};

use crate::{
    field::Around,
    foundation::forms::announcement,
    foundation::popup::{PopupElement, Top},
    kernel::{
        ActionResult, CanceledAction, ChangeReason, ChangeSource, Controller, PartContext, Pending,
        PrimitiveInstance, PromiseLike, Scope, SlotDefinition, create_controller,
    },
    parts::{Mount, PartElement, PartSpec, Provide, use_instance},
    platform::{Align, Anchor, PositionOptions, Side},
};
use core::{InitialHighlight, Interaction, how};
use gpui::{
    AnyElement, App, Div, ElementId, Empty, InteractiveElement, Interactivity, IntoElement,
    ParentElement, Pixels, RenderOnce, SharedString, StyleRefinement, Styled, Window, div,
};
use slots::{AroundGroup, AroundItem};
use std::{marker::PhantomData, panic::Location, rc::Rc};

/// How many items a select holds, and so what its value is.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a select mode for values of type `{T}`",
    note = "upstream chooses with the `multiple` option; here the mode is the type `Single` (the default) or `Multiple`",
    note = "both need `{T}: Into<Value> + Clone`"
)]
pub trait SelectMode<T>: 'static {
    /// `Option<T>` for one item, `Vec<T>` for several.
    type Value;
    /// Reads the value from the selected items' values.
    fn read(value: &[Value]) -> Self::Value;
    /// The selected items' values for a value.
    fn write(value: Self::Value) -> Vec<Value>;
}

/// The select holds one item or none.
#[derive(Debug)]
pub struct Single;

/// The select holds any number of items.
#[derive(Debug)]
pub struct Multiple;

// A saved key participates in submission while an asynchronous page loads.
// Only the owner can supply the corresponding opaque Rust payload.
fn resolved<T: Clone + 'static>(value: &Value) -> Option<T> {
    if value.is_restored_key() {
        value.get::<T>().cloned()
    } else {
        Some(typed(value))
    }
}

fn typed<T: Clone + 'static>(value: &Value) -> T {
    value
        .get::<T>()
        .expect("an item's value has the type of the select's value")
        .clone()
}

impl<T: Into<Value> + Clone + 'static> SelectMode<T> for Single {
    type Value = Option<T>;

    fn read(value: &[Value]) -> Option<T> {
        value.first().and_then(resolved)
    }

    fn write(value: Option<T>) -> Vec<Value> {
        value.into_iter().map(Into::into).collect()
    }
}

impl<T: Into<Value> + Clone + 'static> SelectMode<T> for Multiple {
    type Value = Vec<T>;

    fn read(value: &[Value]) -> Vec<T> {
        value.iter().filter_map(resolved).collect()
    }

    fn write(value: Vec<T>) -> Vec<Value> {
        value.into_iter().map(Into::into).collect()
    }
}

/// One value or none. `"fr"`, `Some("fr")` and `None::<&str>` all work.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be a select's value",
    label = "not an item value or an `Option` of one",
    note = "upstream `value` and `defaultValue` take an item's value or null",
    note = "pass a value that converts into `Value`, such as `\"fr\"`, `Some(\"fr\")` or `None::<&str>`, or implement `kernel::ItemKey` for your type"
)]
pub trait IntoSelected<T = SharedString> {
    /// The values it selects.
    fn into_selected(self) -> Vec<Value>;
}

impl<V: Into<Value>> IntoSelected<V> for V {
    fn into_selected(self) -> Vec<Value> {
        vec![self.into()]
    }
}

impl<V: Into<Value>> IntoSelected<V> for Option<V> {
    fn into_selected(self) -> Vec<Value> {
        self.into_iter().map(Into::into).collect()
    }
}

macro_rules! text_selection {
    ($text:ty) => {
        impl IntoSelected<SharedString> for $text {
            fn into_selected(self) -> Vec<Value> {
                vec![self.into()]
            }
        }
        impl IntoSelected<SharedString> for Option<$text> {
            fn into_selected(self) -> Vec<Value> {
                self.into_iter().map(Value::from).collect()
            }
        }
    };
}
text_selection!(&'static str);
text_selection!(String);

/// The root of a select. It holds the value and whether the list is open, and
/// its parts find it wherever they are inside it.
#[derive(IntoElement)]
pub struct Select<T: 'static = SharedString, M: 'static = Single> {
    id: ElementId,
    options: SelectOptions,
    marker: PhantomData<fn() -> (T, M)>,
    host: Div,
    children: Vec<AnyElement>,
}

impl<T: 'static, M: 'static> std::fmt::Debug for Select<T, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Select")
            .field("id", &self.id)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl Select {
    /// Makes a select whose values are text. GPUI tells selects apart by where
    /// they are written, and several made in one place by their order. Give
    /// each one an [`id`](Self::id) when that order can change.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::of()
    }

    /// Makes a select whose values are of type `T`, as in `Select::of::<Person>()`.
    #[track_caller]
    #[must_use]
    pub fn of<T: 'static>() -> Select<T> {
        Select {
            id: ElementId::CodeLocation(*Location::caller()),
            options: SelectOptions::default(),
            marker: PhantomData,
            host: div(),
            children: Vec::new(),
        }
    }
}

impl<T: 'static> Select<T> {
    /// Lets several items be selected. The value is then a list, and the list
    /// stays open as items toggle. Call it before the value's methods.
    #[must_use]
    pub fn multiple(self) -> Select<T, Multiple> {
        Select {
            id: self.id,
            options: SelectOptions {
                multiple: true,
                controller: None,
                ..self.options
            },
            marker: PhantomData,
            host: self.host,
            children: self.children,
        }
    }

    /// The selected value. Pass it to control the select. `None` selects nothing.
    #[must_use]
    pub fn value(mut self, value: impl IntoSelected<T>) -> Self {
        self.options.value = Some(value.into_selected());
        self
    }

    /// The value selected at first, when uncontrolled.
    #[doc(alias = "defaultValue")]
    #[must_use]
    pub fn default_value(mut self, value: impl IntoSelected<T>) -> Self {
        self.options.default_value = value.into_selected();
        self.options.has_default = true;
        self
    }
}

impl<T: 'static> Select<T, Multiple> {
    /// The selected values. Pass them to control the select.
    #[must_use]
    pub fn value<V: Into<Value>>(mut self, value: impl IntoIterator<Item = V>) -> Self {
        self.options.value = Some(value.into_iter().map(Into::into).collect());
        self
    }

    /// The values selected at first, when uncontrolled.
    #[must_use]
    pub fn default_value<V: Into<Value>>(mut self, value: impl IntoIterator<Item = V>) -> Self {
        self.options.default_value = value.into_iter().map(Into::into).collect();
        self.options.has_default = true;
        self
    }
}

impl<T: 'static, M: SelectMode<T>> Select<T, M> {
    /// Runs when a user, a form reset or a controller wants to change the value.
    /// The details say why, and `cancel` stops it.
    #[doc(alias = "onValueChange")]
    #[must_use]
    pub fn on_value_change(
        mut self,
        heard: impl Fn(&M::Value, &mut SelectDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.options.on_value_change = Some(Rc::new(move |value, details, window, cx| {
            heard(&M::read(value), details, window, cx)
        }));
        self
    }
}

impl<T: 'static, M: 'static> Select<T, M> {
    fn set(mut self, set: impl FnOnce(&mut SelectOptions)) -> Self {
        set(&mut self.options);
        self
    }

    /// Returns the key used for registration, lookup and submission.
    ///
    /// # Panics
    /// Evaluating this callback panics if a child supplies a value of a different
    /// type from the root's `T`. GPUI erases the types of child elements.
    #[must_use]
    #[doc(alias = "itemToValue")]
    pub fn item_to_value(self, key: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.set(|options| {
            options.list.item_to_value = Some(Rc::new(move |item| {
                key(item.get().expect("item of the root's type"))
            }))
        })
    }

    /// Returns the displayed label, taking precedence over rendered text.
    ///
    /// # Panics
    /// Evaluating this callback panics if a child supplies a value of a different
    /// type from the root's `T`. GPUI erases the types of child elements.
    #[must_use]
    #[doc(alias = "itemToLabel")]
    pub fn item_to_label(self, label: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.set(|options| {
            options.list.item_to_label = Some(Rc::new(move |item| {
                label(item.get().expect("item of the root's type"))
            }))
        })
    }

    /// Tests an item against a selected value. Defaults to comparing keys.
    ///
    /// # Panics
    /// Evaluating this callback panics if a child supplies a value of a different
    /// type from the root's `T`. GPUI erases the types of child elements.
    #[must_use]
    #[doc(alias = "isItemEqualToValue")]
    pub fn is_item_equal_to_value(self, equal: impl Fn(&T, &T) -> bool + 'static) -> Self {
        self.set(|options| {
            options.list.is_item_equal_to_value = Some(Rc::new(move |item, value| {
                equal(
                    item.get().expect("item of the root's type"),
                    value.get().expect("value of the root's type"),
                )
            }))
        })
    }

    /// Tells the select apart from others made in the same place.
    #[must_use]
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Whether the list is open. Pass it to control it.
    #[must_use]
    pub fn open(self, open: bool) -> Self {
        self.set(|options| options.open = Some(open))
    }

    /// Whether the list starts open, when uncontrolled.
    #[doc(alias = "defaultOpen")]
    #[must_use]
    pub fn default_open(self, open: bool) -> Self {
        self.set(|options| options.default_open = open)
    }

    /// Runs when the list wants to open or close. The details say why, and
    /// `cancel` stops it.
    #[doc(alias = "onOpenChange")]
    #[must_use]
    pub fn on_open_change(
        self,
        heard: impl Fn(bool, &mut SelectDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| {
            options.on_open_change = Some(Rc::new(move |open, details, window, cx| {
                heard(*open, details, window, cx)
            }))
        })
    }

    /// Runs once the list has finished opening or closing.
    #[doc(alias = "onOpenChangeComplete")]
    #[must_use]
    pub fn on_open_change_complete(
        self,
        heard: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| options.on_open_change_complete = Some(Rc::new(heard)))
    }

    /// The items as data. Shows labels and finds items by typing before the
    /// list has ever opened, and fills a content part that has no children.
    #[must_use]
    pub fn items<I: Into<ListEntry>>(self, items: impl IntoIterator<Item = I>) -> Self {
        self.set(|options| options.items = Some(items.into_iter().map(Into::into).collect()))
    }

    /// What a list with a search field shows until someone types, such as recent
    /// items. The select still reads labels from `items`.
    #[doc(alias = "emptyItems")]
    #[must_use]
    pub fn empty_items<I: Into<ListEntry>>(self, items: impl IntoIterator<Item = I>) -> Self {
        self.set(|options| options.empty_items = Some(items.into_iter().map(Into::into).collect()))
    }

    /// How the search field narrows the list.
    #[must_use]
    pub fn filter(self, filter: ListFilter) -> Self {
        self.set(|options| options.filter = filter)
    }

    /// The text in the search field. Pass it to control it.
    #[must_use]
    pub fn query(self, query: impl Into<SharedString>) -> Self {
        self.set(|options| options.query = Some(query.into()))
    }

    /// The search text at first, when uncontrolled.
    #[doc(alias = "defaultQuery")]
    #[must_use]
    pub fn default_query(self, query: impl Into<SharedString>) -> Self {
        self.set(|options| options.default_query = query.into())
    }

    /// Runs as the search text changes, and when closing empties it.
    #[doc(alias = "onQueryChange")]
    #[must_use]
    pub fn on_query_change(
        self,
        heard: impl Fn(&SharedString, &mut crate::kernel::TextChangeDetails, &mut Window, &mut App)
        + 'static,
    ) -> Self {
        self.set(|options| options.on_query_change = Some(Rc::new(heard)))
    }

    /// Whether results are loading or failed, for the status and empty parts.
    #[must_use]
    pub fn status(self, status: AsyncOptionsStatus) -> Self {
        self.set(|options| options.status = status)
    }

    /// Runs when the highlight or scrolling reaches the last item, so the next
    /// page can load. Not again for the same items, unless the last load failed.
    #[doc(alias = "onLoadMore")]
    #[must_use]
    pub fn on_load_more(self, load: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.set(|options| options.on_load_more = Some(Rc::new(load)))
    }

    /// Sets the page language used with a localized `get_more_label`.
    #[must_use]
    pub fn locale(self, locale: impl Into<SharedString>) -> Self {
        self.set(|options| options.locale = Some(locale.into()))
    }

    /// What the value shows while nothing is selected.
    #[must_use]
    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.set(|options| options.placeholder = Some(placeholder.into()))
    }

    /// Runs when the highlight moves, with the item's index, so a virtualized
    /// list can scroll to it.
    #[doc(alias = "onHighlight")]
    #[must_use]
    pub fn on_highlight(
        self,
        heard: impl Fn(Option<&Value>, ListHighlightDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| options.on_highlight = Some(Rc::new(heard)))
    }

    /// Enable diagnostic output for this root.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|options| options.debug = debug)
    }

    /// Whether arrow keys wrap from the last item to the first. They do by default.
    #[must_use]
    pub fn r#loop(self, r#loop: bool) -> Self {
        self.set(|options| options.r#loop = r#loop)
    }

    /// Keeps focus on the trigger while the list is open, as on a native select.
    #[doc(alias = "virtualFocus")]
    #[must_use]
    pub fn virtual_focus(self, virtual_focus: bool) -> Self {
        self.set(|options| options.virtual_focus = virtual_focus)
    }

    /// What an outside press does while the list is open.
    #[must_use]
    pub fn modal(self, modal: SelectModal) -> Self {
        self.set(|options| options.modal = modal)
    }

    /// Keeps the select from being focused or changed.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|options| options.disabled = disabled)
    }

    /// Keeps the select focusable, but stops changes.
    #[doc(alias = "readOnly")]
    #[must_use]
    pub fn read_only(self, read_only: bool) -> Self {
        self.set(|options| options.read_only = read_only)
    }

    /// What screen readers hear after typing pauses in the search field, when
    /// no [`SelectStatus`] is rendered. Return `None` for nothing. By default
    /// "3 results", "No results" or "Loading", from [`crate::lists::describe_list`].
    #[must_use]
    pub fn announcement(
        self,
        announcement: impl Fn(&ListAnnouncement) -> Option<SharedString> + 'static,
    ) -> Self {
        self.set(|options| options.announcement = Some(Rc::new(announcement)))
    }

    /// How the list presents: beside the trigger, as a sheet from the bottom
    /// of the window, or a sheet only on small touch screens.
    #[must_use]
    pub fn presentation(self, presentation: SelectPresentation) -> Self {
        self.set(|options| options.presentation = presentation)
    }

    /// Says a value must be selected before its form submits.
    #[must_use]
    pub fn required(self, required: bool) -> Self {
        self.set(|options| options.required = required)
    }

    /// The name the value submits under. Without one, a [`Field`](crate::field::Field)'s name.
    #[must_use]
    pub fn name(self, name: impl Into<SharedString>) -> Self {
        self.set(|options| options.name = Some(name.into()))
    }

    /// The [`Form`](crate::form::Form) the select belongs to, by its id, when it is outside it.
    #[must_use]
    pub fn form(self, form: impl Into<SharedString>) -> Self {
        self.set(|options| options.form = Some(form.into()))
    }

    /// The kind of value, such as `country`, for autofill. GPUI has no
    /// autofill, so it is kept and not used.
    #[doc(alias = "autoComplete")]
    #[must_use]
    pub fn auto_complete(self, auto_complete: impl Into<SharedString>) -> Self {
        self.set(|options| options.auto_complete = Some(auto_complete.into()))
    }

    /// Whether Escape, an outside press and focus leaving can close the list.
    #[must_use]
    pub fn dismissible(self, dismissible: bool) -> Self {
        self.set(|options| options.dismissible = dismissible)
    }

    /// Runs when `dismissible` refused Escape or an outside press.
    #[doc(alias = "onDismissAttempt")]
    #[must_use]
    pub fn on_dismiss_attempt(
        self,
        heard: impl Fn(&SelectDismissAttempt, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| options.on_dismiss_attempt = Some(Rc::new(heard)))
    }

    /// Opens, closes, reads and sets the select from anywhere.
    #[must_use]
    pub fn controller(mut self, controller: &SelectController<T, M>) -> Self {
        self.options.controller = Some(controller.0.clone());
        self.options.bindings = controller.1.clone();
        self
    }
}

impl<T: 'static, M: 'static> Styled for Select<T, M> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.host.style()
    }
}

impl<T: 'static, M: 'static> InteractiveElement for Select<T, M> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.host.interactivity()
    }
}

impl<T: 'static, M: 'static> ParentElement for Select<T, M> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl<T: 'static, M: 'static> RenderOnce for Select<T, M> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scope = Scope::for_window(window);
        let around = Around::find(
            &scope,
            self.options.form.as_ref(),
            crate::parts::NamedRoot::from_id(window, &self.id),
        );
        self.options.field = around.props();
        let (select, id) = use_instance::<SelectApi>(self.id, self.options, window, cx);
        begin_frame(&select, window, cx);
        around.join(select.clone());
        select.hold(&select);
        let said = select.announced.borrow().clone();
        let said = said.map(|text| announcement("select-announcement", text));
        scope
            .with(select)
            .wrap(self.host.id(id).children(self.children).children(said))
    }
}

/// Opens, closes, reads and sets a select from outside it. Its methods do
/// nothing until the select it is passed to has rendered.
#[derive(Debug)]
pub struct SelectController<T: 'static = SharedString, M: 'static = Single>(
    Controller<SelectApi>,
    Rc<std::cell::RefCell<Vec<gpui::WeakEntity<SelectBinding>>>>,
    PhantomData<fn() -> (T, M)>,
);

impl<T: 'static, M: 'static> Clone for SelectController<T, M> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), self.1.clone(), PhantomData)
    }
}

impl<T: 'static, M: 'static> Default for SelectController<T, M> {
    fn default() -> Self {
        Self(create_controller(), Default::default(), PhantomData)
    }
}

// Like upstream popupResult, opening a select can be awaited without
// making the button that opened it pending until the list closes.
struct SelectClosed(Option<futures_channel::oneshot::Receiver<Interaction>>);

impl PromiseLike for SelectClosed {}

impl ActionResult for SelectClosed {
    fn into_pending(self) -> Result<Option<Pending>, CanceledAction> {
        Ok(None)
    }
}

impl Future for SelectClosed {
    type Output = (ChangeReason, ChangeSource);

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let gone = (ChangeReason::Unmount, ChangeSource::Programmatic);
        let Some(closed) = &mut self.get_mut().0 else {
            return std::task::Poll::Ready(gone);
        };
        std::pin::Pin::new(closed)
            .poll(cx)
            .map(|result| result.map_or(gone, |how| (how.reason, how.source)))
    }
}

impl<T: 'static, M: 'static> SelectController<T, M> {
    /// Makes a controller to pass to a select.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Read the search field, including controlled updates.
    #[must_use]
    #[doc(alias = "getQuery")]
    pub fn get_query(&self) -> SharedString {
        self.0.instance().map(|s| s.get_query()).unwrap_or_default()
    }

    /// Set the search text and highlight the first match.
    #[doc(alias = "setQuery")]
    pub fn set_query(
        &self,
        query: impl Into<SharedString>,
        options: SelectChangeOptions<SelectQueryChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setQuery")
            .is_some_and(|s| s.set_query(query, options, window, cx))
    }
    /// Propose an open state.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: SelectChangeOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setOpen")
            .is_some_and(|s| s.set_open(open, options, window, cx))
    }
    /// Whether the list is open.
    #[doc(alias = "isOpen")]
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.0.instance().is_some_and(|select| select.is_open())
    }

    /// Opens the list, and resolves once it closes, with why and how. Resolves
    /// with the reason `Unmount` when the select leaves the page.
    pub fn open(
        &self,
        options: ListOpenOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = (ChangeReason, ChangeSource)> + ActionResult + use<T, M> {
        self.0
            .for_action("open")
            .map_or(SelectClosed(None), |select| {
                select.open_result(options, window, cx)
            })
    }

    /// Close and return focus to the trigger.
    pub fn close(
        &self,
        options: SelectChangeOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(false, options, window, cx)
    }
    /// Switch the current open state.
    pub fn toggle(
        &self,
        options: SelectChangeOptions<SelectOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(!self.is_open(), options, window, cx)
    }
    /// Clear a writable selection, or pass Reset to clear while locked.
    pub fn clear(
        &self,
        options: SelectChangeOptions<SelectValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("clear")
            .is_some_and(|s| s.clear(options, window, cx))
    }
    /// Returns the value to its default, as a form's reset does.
    #[cfg(test)]
    fn reset(&self, window: &mut Window, cx: &mut App) {
        if let Some(select) = self.0.for_action("reset") {
            select.reset(window, cx);
        }
    }

    /// Check the mounted trigger's native focus handle without moving focus.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn trigger_focused(&self, window: &Window, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.focus_of("trigger", "", cx).is_focused(window))
    }

    #[cfg(test)]
    pub(crate) fn option_keys_for_test(&self) -> Vec<SharedString> {
        self.0.instance().map_or_else(Vec::new, |select| {
            select
                .rows()
                .into_iter()
                .filter(|row| !row.pinned)
                .map(|row| row.key)
                .collect()
        })
    }

    #[cfg(test)]
    pub(crate) fn row_focus_for_test(&self, label: &str) -> Option<gpui::FocusHandle> {
        let select = self.0.instance()?;
        let row = select
            .rows()
            .into_iter()
            .find(|row| row.label.as_ref() == label)?;
        let slot = if row.key.starts_with(crate::lists::SELECT_ALL) {
            "select-all"
        } else {
            "item"
        };
        select
            .context
            .parts()
            .get(slot, &row.key)
            .map(|row| row.focus().clone())
    }

    /// Moves focus to the trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(select) = self.0.for_action("focus") {
            select.focus(window, cx);
        }
    }
}

impl<T: 'static, M: SelectMode<T>> SelectController<T, M> {
    /// The selected value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> M::Value {
        M::read(
            &self
                .0
                .instance()
                .map(|select| select.value())
                .unwrap_or_default(),
        )
    }

    /// Selects a value, as a user would. Returns false when nothing changed,
    /// or it was canceled. Disabled and read-only selects accept only Reset.
    ///
    /// Escape closes the popup. It cannot be the reason for a value change.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::{kernel::InputEvent, select::*};
    /// # fn change(event: InputEvent, window: &mut gpui::Window, cx: &mut gpui::App) {
    /// let select = create_select_controller::<String, Single>();
    /// select.set_value(Some("b".into()), SelectChangeOptions {
    ///     reason: Some(SelectOpenChangeReason::EscapeKey),
    ///     event: Some(event),
    /// }, window, cx);
    /// # }
    /// ```
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: M::Value,
        options: SelectChangeOptions<SelectValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setValue")
            .is_some_and(|s| s.set_value(M::write(value), options, window, cx))
    }
}

type Part<Props> = PartContext<SelectApi, Props>;

macro_rules! parts {
    ($($(#[$doc:meta])* $name:ident = $spec:ident { $props:ty, $state:ty, $slot:expr $(, $($extra:item)+)? })*) => {
        fn declared_slots() -> crate::kernel::SlotFactory<SelectApi> {
            crate::kernel::SlotFactory::default()$(.slot($spec::slot()))*
        }

        $(
            #[doc = concat!("The part behind [`", stringify!($name), "`].")]
            #[derive(Debug)]
            pub struct $spec;

            impl PartSpec for $spec {
                type Primitive = SelectApi;
                type Props = $props;
                type State = $state;

                fn slot() -> SlotDefinition<SelectApi, $props, $state> {
                    $slot
                }

                $($($extra)+)?
            }

            $(#[$doc])*
            pub type $name = PartElement<$spec>;
        )*
    };
}

macro_rules! plain_parts {
    ($($name:ident)*) => {
        $(impl $name {
            /// Makes the part. It goes anywhere inside a [`Select`].
            #[expect(clippy::new_without_default, reason = "a part is always a child")]
            pub fn new() -> Self {
                Self::with_props(Default::default())
            }
        })*
    };
}

parts! {
    /// The text that names the select. A press on it focuses the trigger.
    SelectLabel = LabelPart { (), SelectLabelState, slots::label(),
        fn bind(part: &Part<()>, text: SharedString, _: &mut Window, cx: &mut App) {
            let text = (!text.is_empty()).then_some(text);
            if part.instance.label.replace(text.clone()) != text {
                part.instance.context.notify(cx);
            }
        }
    }

    /// The button that opens the list.
    SelectTrigger = TriggerPart { SelectTriggerProps, SelectTriggerState, slots::trigger(),
        fn bind(part: &Part<SelectTriggerProps>, _: SharedString, window: &mut Window, _: &mut App) {
            // Typing on the trigger needs the list's labels.
            if part.handle.focus().is_focused(window) {
                part.instance.near_trigger.set(true);
            }
            // A trigger outside the select is its field's control.
            if part.props.controller.is_some() {
                Around::find(&part.around, None, None).join(part.instance.clone());
            }
        }

        fn controller(props: &SelectTriggerProps) -> Option<&Controller<SelectApi>> {
            props.controller.as_ref()
        }
    }

    /// What the trigger shows: the selected item's label, or the placeholder.
    /// Give it children to show something else.
    SelectValue = ValuePart { SelectValueProps, SelectValueState, slots::value(),
        fn children(part: &Part<SelectValueProps>, state: &SelectValueState) -> Option<AnyElement> {
            let text = if state.placeholder {
                let own = part.props.placeholder.clone();
                own.or_else(|| part.instance.options().placeholder.clone())?
            } else {
                state.label.clone()
            };
            Some(text.into_any_element())
        }
    }

    /// The list, above everything else and beside the trigger. It exists while
    /// the list is open.
    SelectContent = ContentPart { SelectContentProps, SelectContentState, slots::content(),
        fn children(part: &Part<SelectContentProps>, _: &SelectContentState) -> Option<AnyElement> {
            Some(data_items(&part.instance.shown_items()?))
        }

        fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
            place_content(mount, window, cx)
        }
    }

    /// The options, when the content also holds other parts, such as a search
    /// field. It scrolls instead of the content.
    SelectList = ListPart { (), SelectListState, slots::list(),
        fn children(part: &Part<()>, _: &SelectListState) -> Option<AnyElement> {
            Some(data_items(&part.instance.shown_items()?))
        }
    }

    /// A search field that narrows the list. It has focus while the list is open.
    SelectInput = InputPart { SelectInputProps, SelectInputState, slots::input(),
        fn bind(part: &Part<SelectInputProps>, _: SharedString, window: &mut Window, cx: &mut App) {
            slots::join_input(part, window, cx);
        }

        fn children(part: &Part<SelectInputProps>, _: &SelectInputState) -> Option<AnyElement> {
            let field = part.instance.field.borrow();
            field.as_ref().map(|field| field.input.clone().into_any_element())
        }
    }

    /// One option.
    SelectItem = ItemPart { SelectItemProps, SelectItemState, slots::item(),
        fn key(props: &SelectItemProps, around: &Scope) -> SharedString {
            around.find::<PrimitiveInstance<SelectApi>>().map(|root| root.to_key(&props.value)).unwrap_or_default()
        }

        fn bind(part: &Part<SelectItemProps>, text: SharedString, _: &mut Window, _: &mut App) {
            slots::join_item(part, text);
        }

        fn place(mut mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
            let part = mount.context();
            let listing = &part.instance.listing;
            if part.props.index.is_none() && let Some(place) = listing.place(part.handle.key()) {
                let count = listing.settled_len();
                mount = mount.set_position(place, count);
            }
            mount.build(window, cx)
        }

        fn provide(part: &Part<SelectItemProps>) -> Scope {
            part.around.clone().with(Rc::new(AroundItem {
                owner: Rc::downgrade(&part.instance),
                key: part.handle.key().clone(),
                value: part.props.value.clone(),
                labeled: part.props.label.is_some(),
            }))
        }
    }

    /// The item's text, for an item that shows more than text. It names the item.
    SelectItemText = ItemTextPart { (), SelectItemTextState, slots::item_text(),
        fn bind(part: &Part<()>, text: SharedString, _: &mut Window, _: &mut App) {
            slots::name_item(part, text);
        }

        fn children(_: &Part<()>, state: &SelectItemTextState) -> Option<AnyElement> {
            let text: String = state.segments.iter().map(|(text, _)| text.as_ref()).collect();
            Some(text.into_any_element())
        }
    }

    /// A check inside an item. It exists while the item is selected.
    SelectItemIndicator = ItemIndicatorPart {
        SelectItemIndicatorProps, SelectItemIndicatorState, slots::item_indicator()
    }

    /// An icon inside an item. [`SelectValueIcon`] shows the selected item's.
    SelectItemIcon = ItemIconPart { SelectItemIconProps, SelectItemIconState, slots::item_icon(),
        fn bind(part: &Part<SelectItemIconProps>, _: SharedString, _: &mut Window, cx: &mut App) {
            if let Some(item) = part.around.find::<AroundItem>() && part.props.icon.is_some() {
                part.instance.remember_icon(&item.key, part.props.clone(), cx);
            }
        }

        fn children(part: &Part<SelectItemIconProps>, _: &SelectItemIconState) -> Option<AnyElement> {
            part.props.icon.as_ref().map(|icon| icon())
        }
    }

    /// The selected item's icon, in the trigger, while exactly one item is selected.
    SelectValueIcon = ValueIconPart { (), SelectItemIconState, slots::value_icon(),
        fn bind(part: &Part<()>, _: SharedString, _: &mut Window, _: &mut App) {
            part.instance.shows_icon.set(true);
        }

        fn children(part: &Part<()>, _: &SelectItemIconState) -> Option<AnyElement> {
            let props = part.instance.selected_icon(&part.instance.value())?;
            props.icon.as_ref().map(|icon| icon())
        }
    }

    /// Items under a label.
    SelectGroup = GroupPart { (), (), slots::group(),
        fn provide(part: &Part<()>) -> Scope {
            let group = AroundGroup(part.handle.key().clone());
            part.around.clone().with(Rc::new(group))
        }
    }

    /// The text that names the group around it.
    SelectGroupLabel = GroupLabelPart { SelectGroupLabelProps, (), slots::group_label(),
        fn bind(part: &Part<SelectGroupLabelProps>, text: SharedString, _: &mut Window, cx: &mut App) {
            let group = part.props.group.clone().or_else(|| part.around.find::<AroundGroup>().map(|g| g.0.clone()));
            crate::lists::group_labels::remember(part, group, text, cx);
        }
    }

    /// The full-window parent around sheet content.
    SelectViewport = ViewportPart { (), (), SlotDefinition::new("viewport",|_,_:&Part<()>|()).present(|_,p|p.instance.sheet.get()) }

    /// A line between items.
    SelectSeparator = SeparatorPart { (), (), slots::separator() }

    /// What shows when no item matches.
    SelectEmpty = EmptyPart { (), SelectEmptyState, slots::empty() }

    /// Says how many items match, or that they are loading.
    SelectStatus = StatusPart { (), SelectStatusState, slots::status() }

    /// A button that selects nothing. It exists while there is a value to clear.
    SelectClear = ClearPart { SelectClearProps, SelectClearState, slots::clear() }

    /// A pointer from the list to the trigger.
    SelectArrow = ArrowPart { (), SelectArrowState, slots::arrow() }

    /// An option that selects every item, or every item in the group around it,
    /// with `multiple`.
    SelectSelectAll = SelectAllPart { (), SelectSelectAllState, slots::select_all(),
        fn key(_: &(), around: &Scope) -> SharedString {
            slots::select_all_key(around)
        }

        fn bind(part: &Part<()>, text: SharedString, _: &mut Window, _: &mut App) {
            slots::join_select_all(part, text);
        }
    }

    /// Scrolls the list up while the pointer rests on it.
    SelectScrollUpArrow = ScrollUpArrowPart {
        (), SelectScrollArrowState, slots::scroll_arrow::<false>()
    }

    /// Scrolls the list down while the pointer rests on it.
    SelectScrollDownArrow = ScrollDownArrowPart {
        (), SelectScrollArrowState, slots::scroll_arrow::<true>()
    }
}

plain_parts! {
    SelectLabel SelectTrigger SelectValue SelectContent SelectList SelectItemText
    SelectItemIndicator SelectValueIcon SelectGroup SelectGroupLabel SelectSeparator
    SelectEmpty SelectStatus SelectClear SelectArrow SelectSelectAll
    SelectScrollUpArrow SelectScrollDownArrow SelectViewport
}

impl SelectGroupLabel {
    /// Identify the labelled group.
    #[must_use]
    pub fn group(self, id: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.group = Some(id.into()))
    }
}
impl SelectTrigger {
    /// Stops the trigger from opening the list.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|props| props.disabled = disabled)
    }

    /// Connects a trigger outside the select to the select with this
    /// controller. It shows as a bare element until the select draws.
    #[must_use]
    pub fn controller<T: 'static, M: 'static>(self, controller: &SelectController<T, M>) -> Self {
        let controller = controller.0.clone();
        self.map_props(|props| props.controller = Some(controller))
    }
}

impl SelectValue {
    /// What shows while nothing is selected, instead of the select's placeholder.
    #[must_use]
    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.placeholder = Some(placeholder.into()))
    }

    /// How many labels show before the rest are counted, as in "Apple, Banana,
    /// and 2 more".
    #[doc(alias = "maxLabels")]
    #[must_use]
    pub fn max_labels(self, max: usize) -> Self {
        self.map_props(|props| props.max_labels = Some(max))
    }

    /// The words for the labels past `max_labels`.
    #[must_use]
    #[doc(alias = "getMoreLabel")]
    pub fn get_more_label(self, more: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.map_props(|props| props.more_label = Some(Rc::new(more)))
    }
}

impl SelectContent {
    /// Which side of the trigger the list opens on.
    #[must_use]
    pub fn side(self, side: Side) -> Self {
        self.map_props(|props| props.at.side = Some(side))
    }

    /// How the list lines up with the trigger along that side.
    #[must_use]
    pub fn align(self, align: Align) -> Self {
        self.map_props(|props| props.at.align = Some(align))
    }

    /// Gap between the trigger and the list.
    #[doc(alias = "sideOffset")]
    #[must_use]
    pub fn side_offset(self, offset: impl Into<Pixels>) -> Self {
        self.map_props(|props| props.at.side_offset = Some(offset.into()))
    }

    /// Shift along the trigger.
    #[doc(alias = "alignOffset")]
    #[must_use]
    pub fn align_offset(self, offset: impl Into<Pixels>) -> Self {
        self.map_props(|props| props.at.align_offset = Some(offset.into()))
    }

    /// Clearance from the window's edges.
    #[doc(alias = "collisionPadding")]
    #[must_use]
    pub fn collision_padding(self, padding: impl Into<Pixels>) -> Self {
        self.map_props(|props| props.at.collision_padding = Some(padding.into()))
    }

    /// Clearance between the arrow and the list's corners.
    #[doc(alias = "arrowPadding")]
    #[must_use]
    pub fn arrow_padding(self, padding: impl Into<Pixels>) -> Self {
        self.map_props(|props| props.at.arrow_padding = Some(padding.into()))
    }

    /// Positions the list against this instead of the trigger: a part, a
    /// point or a rectangle. It's read on every frame, so it can move.
    #[must_use]
    pub fn anchor(self, anchor: impl Into<Anchor>) -> Self {
        let anchor = anchor.into();
        self.map_props(move |props| props.at.anchor = Some(anchor))
    }

    /// Puts the selected item over the trigger, like a native select on macOS.
    /// The list opens below when that doesn't fit.
    #[doc(alias = "alignItemWithTrigger")]
    #[must_use]
    pub fn align_item_with_trigger(self, align: bool) -> Self {
        self.map_props(|props| props.align_item_with_trigger = align)
    }

    /// Use the shared presence animation for the list and report completion
    /// after it settles. GPUI cannot observe animations inside opaque children.
    #[must_use]
    pub fn motion(self, motion: crate::motion::PresenceMotion) -> Self {
        self.map_props(|props| props.motion = Some(motion))
    }

    /// Where focus goes when the list opens.
    #[doc(alias = "initialFocus")]
    #[must_use]
    pub fn initial_focus(self, focus: SelectInitialFocus) -> Self {
        self.map_props(|props| props.initial_focus = focus)
    }

    /// Where focus goes when the list closes while focus is inside it.
    #[doc(alias = "finalFocus")]
    #[must_use]
    pub fn final_focus(self, focus: SelectFinalFocus) -> Self {
        self.map_props(|props| props.final_focus = focus)
    }

    /// Keeps the content's elements laid out, out of sight, while the list is
    /// closed, so they keep their state between opens.
    #[doc(alias = "keepMounted")]
    #[must_use]
    pub fn keep_mounted(self, keep: bool) -> Self {
        self.map_props(|props| props.keep_mounted = keep)
    }

    /// Room kept between a highlighted item and the list's edges, like CSS's
    /// `scroll-padding`.
    #[must_use]
    pub fn scroll_padding(self, padding: impl Into<Pixels>) -> Self {
        self.map_props(|props| props.scroll_padding = padding.into())
    }
}

impl SelectInput {
    /// Makes a search field. Its label is for assistive technology.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self::with_props(SelectInputProps {
            label: label.into(),
            placeholder: SharedString::default(),
        })
    }

    /// What the field shows while it is empty.
    #[must_use]
    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.placeholder = placeholder.into())
    }
}

impl SelectItem {
    /// Makes an item. The select's value becomes `value` when it is chosen.
    pub fn new(value: impl Into<Value>) -> Self {
        Self::with_props(SelectItemProps {
            projected: false,
            value: value.into(),
            label: None,
            disabled: false,
            index: None,
            agent_confirm: None,
        })
    }

    /// The text the trigger shows and typing finds, when the children aren't
    /// plain text.
    #[must_use]
    pub fn label(self, label: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.label = Some(label.into()))
    }

    /// Keeps the item from being chosen. The keyboard and the pointer skip it.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|props| props.disabled = disabled)
    }

    /// Requires agent approval to change this option's selection while the part is registered.
    #[must_use]
    pub fn agent_confirm(self, prompt: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.agent_confirm = Some(prompt.into()))
    }

    /// The item's position among all items, for a list that renders only some.
    #[must_use]
    pub fn index(self, index: usize) -> Self {
        self.map_props(|props| props.index = Some(index))
    }
}

impl SelectItemIndicator {
    /// Keeps the indicator while its item isn't selected, to style both states.
    #[doc(alias = "keepMounted")]
    #[must_use]
    pub fn keep_mounted(self, keep: bool) -> Self {
        self.map_props(|props| props.keep_mounted = keep)
    }
}

impl SelectItemIcon {
    /// Makes an icon. It is a function, since [`SelectValueIcon`] makes the
    /// same icon again and GPUI elements can't be cloned.
    pub fn new<E: IntoElement>(icon: impl Fn() -> E + 'static) -> Self {
        Self::with_props(SelectItemIconProps {
            icon: Some(Rc::new(move || icon().into_any_element())),
            mirror: false,
        })
    }

    /// Says the icon points along the text, so it flips in right-to-left text.
    #[must_use]
    pub fn mirror(self, mirror: bool) -> Self {
        self.map_props(|props| props.mirror = mirror)
    }
}

impl SelectClear {
    /// Keeps the button while there is nothing to clear.
    #[doc(alias = "keepMounted")]
    #[must_use]
    pub fn keep_mounted(self, keep: bool) -> Self {
        self.map_props(|props| props.keep_mounted = keep)
    }
}

/// The list, when the app gives it as data and renders nothing itself.
fn data_items(items: &[ListEntry]) -> AnyElement {
    let item = |item: &ListItem| {
        SelectItem::new(item.value.clone())
            .map_props(|props| props.projected = true)
            .disabled(item.disabled)
            .child(item.label.clone())
    };
    div()
        .children(items.iter().map(|entry| {
            match entry {
                ListEntry::Item(data) => item(data).into_any_element(),
                ListEntry::Separator => SelectSeparator::new().into_any_element(),
                ListEntry::Group { label, items } => SelectGroup::new()
                    .child(SelectGroupLabel::new().child(label.clone()))
                    .children(items.iter().map(item))
                    .into_any_element(),
            }
        }))
        .into_any_element()
}

fn place_content(mount: Mount<ContentPart>, window: &mut Window, cx: &mut App) -> AnyElement {
    let part = mount.context();
    let select = part.instance.clone();
    select.content.replace((*part.props).clone());
    let laid_out = {
        let select = select.clone();
        let shown = select.is_open();
        move |window: &mut Window, cx: &mut App| {
            window.defer(cx, move |window, cx| select.laid_out(shown, window, cx));
        }
    };
    if select.inspecting.get() {
        select.listing.open();
        window.defer(cx, move |window, cx| select.laid_out(false, window, cx));
        return mount.hidden();
    }
    let exiting = select.exiting(cx);
    if !select.is_open() && !exiting {
        if !select.needs_list() {
            return Empty.into_any_element();
        }
        select.listing.open();
        laid_out(window, cx);
        return mount.hidden();
    }
    if !exiting && select.layer.borrow().is_none() {
        let weak = Rc::downgrade(&select);
        let trigger = select.focus_of("trigger", "", cx);
        select
            .layer
            .replace(Some(crate::platform::NativeLayer::push(
                window,
                cx,
                part.handle.focus(),
                Some(trigger),
                move |at, _| {
                    weak.upgrade().is_some_and(|select| {
                        select.sheet.get()
                            || select.on_trigger(at)
                            || select
                                .layout
                                .bounds
                                .get()
                                .is_some_and(|bounds| bounds.contains(&at))
                    })
                },
            )));
    }
    if !exiting && select.focus_out.borrow().is_none() {
        let left = Rc::downgrade(&select);
        let focus = part.handle.focus().clone();
        let subscription = window.on_focus_out(&focus, cx, move |_, window, cx| {
            if let Some(select) = left.upgrade() {
                select.focus_left(window, cx);
            }
        });
        select.focus_out.replace(Some(subscription));
    }
    // The trigger may come after the content, and has its bounds by the time
    // the popup is built.
    let trigger = select
        .context
        .parts()
        .ensure("trigger", &SharedString::default(), cx);
    let listing = select.clone();
    let sheet = select.sheet.get();
    let dialog = crate::overlays::DialogPanels::current(window, cx);
    let popup = PopupElement {
        owner: dialog.as_ref().map(|dialog| dialog.owner),
        anchor: part
            .props
            .at
            .anchor
            .clone()
            .unwrap_or(Anchor::Element(trigger)),
        layout: select.layout.clone(),
        at: part.props.at.options(PositionOptions::default()),
        top: (!sheet).then(|| -> Top {
            let select = select.clone();
            Box::new(move |popup, window| select.aligned_top(popup, window))
        }),
        // A sheet is modal for the pointer.
        blocks: !exiting && (sheet || select.options().modal == SelectModal::Full),
        covers: sheet,
        build: Some(Box::new(move |window, cx| {
            listing.listing.open();
            let mut built = mount.build(window, cx);
            if let Some(alpha) = listing.opacity(cx) {
                built = div().opacity(alpha).child(built).into_any_element();
            }
            if exiting {
                // Retain the painted list without activating the rows under the fade.
                built = div()
                    .child(built)
                    .child(div().absolute().inset_0().occlude())
                    .into_any_element();
            }
            if sheet {
                if !exiting {
                    built = swipe::bind_sheet_swipe(built, &listing);
                }
                // The full-window viewport a sheet sits in, at its bottom.
                built = Scope::current()
                    .with(listing.clone())
                    .wrap(
                        SelectViewport::new()
                            .debug_selector(|| "select-viewport".into())
                            .w(window.viewport_size().width)
                            .h(window.viewport_size().height)
                            .flex()
                            .flex_col()
                            .justify_end()
                            .child(built),
                    )
                    .into_any_element();
            }
            if !listing.is_ready()
                && let Some(scroller) = listing.scroller()
            {
                let select = Rc::downgrade(&listing);
                scroller.before_prepaint(move |view, window| {
                    if let Some(select) = select.upgrade() {
                        select.reveal_before_paint(view, window);
                    }
                });
            }
            built
        })),
        placed: Some(Box::new(move |window, cx| {
            laid_out(window, cx);
            select.can_show()
        })),
        child: None,
    };
    if let Some(dialog) = dialog {
        // This sibling paints outside the body scroll mask while retaining
        // the dialog's native accessibility ancestry.
        dialog.push(popup);
        Empty.into_any_element()
    } else {
        popup.into_popup()
    }
}

// Opening and closing that an owner or `default_open` asked for has no event
// to run in, so it runs after this frame.
fn begin_frame(select: &Rc<PrimitiveInstance<SelectApi>>, window: &mut Window, cx: &mut App) {
    select.listing.begin_frame();
    if select.needs_settling() {
        let select = select.clone();
        window.defer(cx, move |window, cx| select.settle(window, cx));
    }
}
