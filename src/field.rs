//! Upstream: `field` in `@ui-sdk/core`, `packages/core/src/components/field/field.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::field::*;
//! # fn email() -> impl IntoElement {
//! Field::new().name("email").child(FieldLabel::new().child("Email"))
//! # }
//! ```
//!
//! Forced adaptations:
//!
//! - A root renders no element → [`Field`] is a plain `div` an app can style:
//!   GPUI's `Display` has no `display: contents`.
//!
//! Field: ties a control to its label, description and errors. It shows the
//! control's own validation once a submit finds it invalid, or the invalid
//! state the app passes. Values, custom rules and submitting stay with the
//! control and the form.
//!
//! [`FieldSet`] groups fields under a legend and can disable them all.
//! [`FieldGroup`] only lays fields out.

use crate::{
    form::{FormApi, form_of},
    foundation::forms::{Control, Members, Owner, Validity},
    kernel::{
        Attrs, Controller, PartContext, PartHandle, Primitive, PrimitiveContext, PrimitiveInstance,
        Scope, SlotDefinition, create_controller,
    },
    label::{LabelApi, labels_of},
    parts::{NamedRoot, PartElement, PartSpec, Provide, use_instance},
};
use gpui::{
    AnyElement, App, AppContext, Div, ElementId, InteractiveElement, Interactivity, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Window, accesskit::Role, div,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    panic::Location,
    rc::{Rc, Weak},
};

pub use crate::foundation::forms::ValidityKey;

/// The field's options.
#[derive(Debug, Clone, Default)]
pub struct FieldOptions {
    /// Enable diagnostics.
    pub debug: bool,
    name: Option<SharedString>,
    disabled: bool,
    invalid: Option<bool>,
    set: bool,
    controller: Option<FieldController>,
}

/// What the field remembers between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldStore {
    revealed: bool,
    focused: bool,
}

/// What the field's parts show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldState {
    /// Whether the field is disabled, by itself or by a [`FieldSet`].
    pub disabled: bool,
    /// Whether its control is required.
    pub required: bool,
    /// Whether focus is inside its control.
    pub focused: bool,
    /// Whether the field shows as invalid: `invalid` when the app passes it,
    /// else the control's validation once a submit showed it.
    pub invalid: bool,
    /// Whether the control's validation passes, once shown. Always false while
    /// the app passes `invalid`.
    pub valid: bool,
}

/// What a [`FieldError`] shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldErrorState {
    /// Whether the field is disabled, by itself or by a [`FieldSet`].
    pub disabled: bool,
    /// Whether its control is required.
    pub required: bool,
    /// Whether focus is inside its control.
    pub focused: bool,
    /// Whether the field shows as invalid: `invalid` when the app passes it,
    /// else the control's validation once a submit showed it.
    pub invalid: bool,
    /// Whether the control's validation passes, once shown. Always false while
    /// the app passes `invalid`.
    pub valid: bool,
    /// The control's message for the current problem. Children the app passes
    /// show instead.
    pub message: SharedString,
}

/// What a [`FieldSet`]'s parts show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldSetState {
    /// Whether the set is disabled, by itself or by a set around it.
    pub disabled: bool,
}

/// When a [`FieldError`] shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FieldErrorMatch {
    /// While the field shows as invalid.
    #[default]
    Any,
    /// Always, or never.
    Always(bool),
    /// Only for this problem of the control's own validation.
    Key(ValidityKey),
}

impl From<bool> for FieldErrorMatch {
    fn from(show: bool) -> Self {
        Self::Always(show)
    }
}

impl From<ValidityKey> for FieldErrorMatch {
    fn from(key: ValidityKey) -> Self {
        Self::Key(key)
    }
}

/// The field's API. A control inside the field reads its name and state here.
pub struct FieldApi {
    context: PrimitiveContext<Self>,
    controls: Members<dyn Control>,
    outer: RefCell<Weak<PrimitiveInstance<FieldApi>>>,
    registered: Rc<RefCell<Vec<Rc<FieldSetRegistration>>>>,
    texts: RefCell<HashMap<(&'static str, SharedString), SharedString>>,
    quiet: Cell<bool>,
}

impl std::fmt::Debug for FieldApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldApi")
            .field("context", &self.context)
            .field("outer", &self.outer)
            .field("texts", &self.texts)
            .finish_non_exhaustive()
    }
}

/// Core definition of Field.
pub type FieldPrimitive = FieldApi;
impl FieldApi {
    /// Declared option types.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
            .with("disabled", crate::kernel::PropKind::Boolean)
            .with("invalid", crate::kernel::PropKind::Boolean)
            .with("name", crate::kernel::PropKind::String)
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(SlotDefinition::new("root", |_, part: &Part<()>| {
                part.instance.field_state()
            }))
            .slot(ControlPart::slot())
            .slot(LabelPart::slot())
            .slot(DescriptionPart::slot())
            .slot(ErrorPart::slot())
            .slot(LegendPart::slot())
            .slot(SlotDefinition::new("set", |_, part: &Part<()>| {
                FieldSetState {
                    disabled: part.instance.disabled(),
                }
            }))
    }
}
impl Primitive for FieldApi {
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }

    const NAME: &'static str = "field";
    type Options = FieldOptions;
    type State = FieldStore;
    type Key = ();

    fn controller(options: &FieldOptions) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn state(_: &FieldOptions) -> FieldStore {
        FieldStore::default()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            controls: Members::default(),
            outer: RefCell::default(),
            registered: Rc::default(),
            texts: RefCell::default(),
            quiet: Cell::new(true),
        }
    }

    // Passing `invalid`, or no longer passing it, starts validation over.
    fn sync(&self, previous: &FieldOptions, context: &PrimitiveContext<Self>) {
        if previous.invalid.is_some() != context.options().invalid.is_some() {
            context
                .store()
                .update(vec![()], false, |store| store.revealed = false);
        }
    }
}

impl FieldApi {
    /// The identifier shared by the field and its parts.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }
    /// The explicitly mounted control or the first registered input.
    #[must_use]
    pub fn control(&self) -> Option<Rc<PartHandle>> {
        self.context
            .parts()
            .all("control")
            .into_iter()
            .next()
            .or_else(|| self.primary_control().and_then(|control| control.part()))
    }
    fn own_controls(&self) -> Vec<Rc<dyn Control>> {
        self.controls.live()
    }

    fn primary_control(&self) -> Option<Rc<dyn Control>> {
        self.own_controls()
            .into_iter()
            .min_by_key(|control| control.is_field_fallback())
    }

    fn validity(&self) -> Validity {
        let controls = self.own_controls();
        let invalid = controls
            .iter()
            .filter(|control| control.validates())
            .map(|control| control.validity())
            .find(|validity| !validity.is_valid());
        invalid.unwrap_or_default()
    }

    // Whether errors show: what the app passes, or the control's once a submit
    // found it invalid.
    /// Whether validation has been revealed.
    #[must_use]
    pub fn shown(&self) -> bool {
        let store = self.context.store().get();
        self.context.options().invalid.unwrap_or(store.revealed)
    }

    fn bad(&self) -> bool {
        let invalid = self.context.options().invalid;
        invalid.unwrap_or_else(|| !self.validity().is_valid())
    }

    /// The name the control submits under, when it has none of its own.
    fn name(&self) -> Option<SharedString> {
        self.context.options().name.clone()
    }

    /// What the field's label says.
    fn label(&self) -> Option<SharedString> {
        if self.context.options().set {
            let names = self.part_text("legend", Some(FieldSetList::Legends));
            return (!names.is_empty()).then(|| names.join(" ").into());
        }
        self.part_text("label", None).pop()
    }

    /// Whether the field disables its control, by itself or by a [`FieldSet`].
    pub fn disabled(&self) -> bool {
        let outer = self.outer.borrow().upgrade();
        self.context.options().disabled || outer.is_some_and(|outer| outer.disabled())
    }

    /// Whether the field shows its control's value as invalid.
    pub fn invalid(&self) -> bool {
        self.shown() && self.bad()
    }

    /// The field's state, as its parts show it.
    fn field_state(&self) -> FieldState {
        let store = self.context.store().get();
        let (shown, bad) = (self.shown(), self.bad());
        FieldState {
            disabled: self.disabled(),
            required: self.own_controls().iter().any(|control| control.required()),
            focused: store.focused,
            invalid: shown && bad,
            valid: self.context.options().invalid.is_none() && shown && !bad,
        }
    }

    fn error_shown(&self, matches: FieldErrorMatch) -> bool {
        if let FieldErrorMatch::Always(show) = matches {
            return show;
        }
        if self.disabled() || !self.shown() || !self.bad() {
            return false;
        }
        match matches {
            FieldErrorMatch::Key(key) => {
                self.context.options().invalid.is_none() && self.validity().has(key)
            }
            _ => true,
        }
    }

    // GPUI exposes accessible strings directly. Resolve registered part
    // keys against mounted text, preserving declaration order by default.
    fn part_text(&self, slot: &'static str, list: Option<FieldSetList>) -> Vec<SharedString> {
        let texts = self.texts.borrow();
        let entries = self.registered.borrow();
        let mut parts = self.context.parts().all(slot);
        if let Some(list) = list {
            parts.sort_by_key(|part| {
                entries
                    .iter()
                    .position(|entry| entry.list == list && &entry.id == part.key())
                    .unwrap_or(usize::MAX)
            });
        }
        parts
            .into_iter()
            .filter_map(|part| {
                texts
                    .get(&(slot, part.key().clone()))
                    .filter(|text| !text.is_empty())
                    .cloned()
            })
            .collect()
    }

    /// What describes the control: the descriptions, then the errors that show.
    pub(crate) fn description(&self) -> Option<SharedString> {
        let mut said = self.part_text("description", Some(FieldSetList::Descriptions));
        said.extend(self.part_text("error", None));
        (!said.is_empty()).then(|| said.join(". ").into())
    }

    /// What a press on the label does: activates the control.
    pub fn activate(&self, window: &mut Window, cx: &mut App) {
        if let Some(control) = self.primary_control()
            && !self.disabled()
        {
            control.activate(window, cx);
        }
    }

    /// Computes the id of a description in registration order.
    #[must_use]
    #[doc(alias = "descriptionId")]
    pub fn description_id(&self, key: &str) -> String {
        let id = self.id();
        if key.is_empty()
            || self
                .context
                .parts()
                .all("description")
                .first()
                .is_some_and(|part| part.key().as_ref() == key)
        {
            format!("{id}-description")
        } else {
            format!("{id}-description-{key}")
        }
    }

    /// Registers a legend or description by part key. Registering the same key
    /// again moves it to the end. Only the latest subscription can release it.
    pub fn register(
        &self,
        list: FieldSetList,
        id: impl Into<SharedString>,
    ) -> crate::kernel::Subscription {
        let entries = self.registered.clone();
        let item = Rc::new(FieldSetRegistration {
            list,
            id: id.into(),
        });
        {
            let mut entries = entries.borrow_mut();
            entries.retain(|entry| entry != &item);
            entries.push(item.clone());
        }
        crate::kernel::Subscription::new(move || {
            entries
                .borrow_mut()
                .retain(|entry| !Rc::ptr_eq(entry, &item));
        })
    }

    fn remember(&self, slot: &'static str, key: &SharedString, text: SharedString, cx: &mut App) {
        let key = (slot, key.clone());
        let changed = if text.is_empty() {
            self.texts.borrow_mut().remove(&key).is_some()
        } else {
            self.texts.borrow_mut().insert(key, text.clone()) != Some(text)
        };
        // The control may have laid out before this part.
        if changed {
            self.context.notify(cx);
        }
    }
}

fn keep_text<Props>(
    part: &Part<Props>,
    slot: &'static str,
    cx: &mut App,
) -> crate::kernel::Subscription {
    let field = Rc::downgrade(&part.instance);
    let key = part.handle.key().clone();
    let lifetime = cx.new(|cx| {
        cx.on_release(move |_: &mut (), cx| {
            if let Some(field) = field.upgrade()
                && !field
                    .context
                    .parts()
                    .get(slot, &key)
                    .is_some_and(|handle| handle.is_connected())
                && field
                    .texts
                    .borrow_mut()
                    .remove(&(slot, key.clone()))
                    .is_some()
            {
                field.context.notify(cx);
            }
        })
        .detach();
    });
    crate::kernel::Subscription::new(move || drop(lifetime))
}

struct FieldMembership {
    control: Weak<dyn Control>,
    field: Weak<PrimitiveInstance<FieldApi>>,
    form: Weak<PrimitiveInstance<FormApi>>,
    label: Weak<PrimitiveInstance<LabelApi>>,
}

thread_local! {
    static FIELD_MEMBERSHIPS: RefCell<HashMap<*const (), FieldMembership>> = RefCell::default();
}

/// Puts a control in its field and its form, as it renders.
fn join(
    field: Option<&Rc<PrimitiveInstance<FieldApi>>>,
    control: &Rc<dyn Control>,
    form: Option<&Rc<PrimitiveInstance<FormApi>>>,
    label: Option<&Rc<PrimitiveInstance<LabelApi>>>,
    placement: Option<crate::parts::Placement>,
) {
    let key = Rc::as_ptr(control).cast::<()>();
    FIELD_MEMBERSHIPS.with(|memberships| {
        let mut memberships = memberships.borrow_mut();
        memberships.retain(|_, old| old.control.strong_count() != 0);
        let current = FieldMembership {
            control: Rc::downgrade(control),
            field: field.map_or_else(Weak::new, Rc::downgrade),
            form: form.map_or_else(Weak::new, Rc::downgrade),
            label: label.map_or_else(Weak::new, Rc::downgrade),
        };
        let Some(old) = memberships.insert(key, current) else {
            return;
        };
        let current = &memberships[&key];
        if !old.field.ptr_eq(&current.field)
            && let Some(field) = old.field.upgrade()
        {
            field.controls.remove(control);
        }
        if !old.form.ptr_eq(&current.form)
            && let Some(form) = old.form.upgrade()
        {
            form.controls.remove(control);
        }
        if (!old.form.ptr_eq(&current.form) || !old.field.ptr_eq(&current.field))
            && !memberships.values().any(|membership| {
                membership.field.ptr_eq(&old.field) && membership.form.ptr_eq(&old.form)
            })
            && let (Some(form), Some(field)) = (old.form.upgrade(), old.field.upgrade())
        {
            let owner: Rc<dyn Owner> = field;
            form.owners.remove(&owner);
        }
        if !old.label.ptr_eq(&current.label)
            && let Some(label) = old.label.upgrade()
        {
            label.remove_control(control);
        }
    });
    if let Some(field) = field {
        field.controls.join(control);
        if let Some(form) = form {
            let owner: Rc<dyn Owner> = field.clone();
            form.owners.join(&owner);
        }
    }
    if let Some(form) = form {
        form.controls.join_at(control, placement);
    }
}

/// The field around a control. A [`FieldSet`] is not one.
pub(crate) fn field_around(scope: &Scope) -> Option<Rc<PrimitiveInstance<FieldApi>>> {
    scope.find_where(|field: &PrimitiveInstance<FieldApi>| !field.options().set)
}

/// Whether a [`FieldSet`] around a control disables it.
pub(crate) fn set_disables(scope: &Scope) -> bool {
    let set = scope.find_where(|field: &PrimitiveInstance<FieldApi>| field.options().set);
    set.is_some_and(|set| set.disabled())
}

impl Owner for PrimitiveInstance<FieldApi> {
    fn invalid(&self, controls: &[Rc<dyn Control>], cx: &mut App) {
        let own = self.own_controls();
        let mine = controls
            .iter()
            .any(|control| own.iter().any(|own| Rc::ptr_eq(own, control)));
        if mine {
            self.quiet.set(true);
            if self
                .context
                .store()
                .update(vec![()], false, |store| store.revealed = true)
            {
                crate::forms::validity_changed(self, cx);
            } else {
                self.context.notify(cx);
            }
        }
    }

    fn reset(&self, cx: &mut App) {
        if self
            .context
            .store()
            .update(vec![()], false, |store| store.revealed = false)
        {
            crate::forms::validity_changed(self, cx);
        }
    }
}

type Part<Props> = PartContext<FieldApi, Props>;

/// The part behind [`FieldLabel`].
#[derive(Debug)]
pub struct LabelPart;

impl PartSpec for LabelPart {
    fn standalone() -> Option<FieldOptions> {
        Some(FieldOptions::default())
    }
    type Primitive = FieldApi;
    type Props = ();
    type State = FieldState;

    fn slot() -> SlotDefinition<FieldApi, (), FieldState> {
        SlotDefinition::new("label", |_, part: &Part<()>| part.instance.field_state())
            .role(Role::Label)
            .bind_rendered_text()
            .bind_native(|part, _, cx| keep_text(part, "label", cx))
            .on_mouse_down(|part, _, window, cx| {
                if !part.instance.own_controls().is_empty() {
                    // GPUI would otherwise take focus away from the control again.
                    window.prevent_default();
                    part.instance.activate(window, cx);
                }
            })
    }

    fn bind(part: &Part<()>, text: SharedString, _: &mut Window, cx: &mut App) {
        part.instance.remember("label", part.handle.key(), text, cx);
    }
}

/// The text that names the field's control. A press on it activates the
/// control: a checkbox toggles, a text field or a select's trigger takes focus.
pub type FieldLabel = PartElement<LabelPart>;

impl FieldLabel {
    /// Makes a label. Its text names the control.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// The part behind [`FieldDescription`].
#[derive(Debug)]
pub struct DescriptionPart;

impl PartSpec for DescriptionPart {
    fn standalone() -> Option<FieldOptions> {
        Some(FieldOptions::default())
    }
    type Primitive = FieldApi;
    type Props = FieldDescriptionProps;
    type State = FieldState;

    fn key(props: &FieldDescriptionProps, _: &Scope) -> SharedString {
        props.value.clone().unwrap_or_default()
    }
    fn slot() -> SlotDefinition<FieldApi, FieldDescriptionProps, FieldState> {
        SlotDefinition::new("description", |_, part: &Part<FieldDescriptionProps>| {
            part.instance.field_state()
        })
        .bind_rendered_text()
        .bind_native(|part, _, cx| keep_text(part, "description", cx))
    }

    fn bind(part: &Part<FieldDescriptionProps>, text: SharedString, _: &mut Window, cx: &mut App) {
        let key = part
            .props
            .value
            .clone()
            .unwrap_or_else(|| part.handle.key().clone());
        part.instance.remember("description", &key, text, cx);
    }
}

/// Text that describes the field's control, or the whole [`FieldSet`] when it
/// is right inside one.
pub type FieldDescription = PartElement<DescriptionPart>;

impl FieldDescription {
    /// Makes a description. Its text describes the control.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
}

/// The part behind [`FieldError`].
#[derive(Debug)]
pub struct ErrorPart;

impl PartSpec for ErrorPart {
    fn standalone() -> Option<FieldOptions> {
        Some(FieldOptions::default())
    }
    type Primitive = FieldApi;
    type Props = FieldErrorProps;
    type State = FieldErrorState;

    fn key(props: &FieldErrorProps, _: &Scope) -> SharedString {
        props.value.clone().unwrap_or_default()
    }
    fn slot() -> SlotDefinition<FieldApi, FieldErrorProps, FieldErrorState> {
        SlotDefinition::new("error", |_, part: &Part<FieldErrorProps>| {
            let FieldState {
                disabled,
                required,
                focused,
                invalid,
                valid,
            } = part.instance.field_state();
            FieldErrorState {
                disabled,
                required,
                focused,
                invalid,
                valid,
                message: part.instance.validity().message,
            }
        })
        .present(|_, part| part.instance.error_shown(part.props.r#match))
        .bind_rendered_text()
        .bind_native(|part, _, cx| {
            part.handle.accessible_text.take();
            keep_text(part, "error", cx)
        })
    }

    fn bind(part: &Part<FieldErrorProps>, text: SharedString, window: &mut Window, cx: &mut App) {
        let field = &part.instance;
        let handle = &part.handle;
        if !field.error_shown(part.props.r#match) {
            handle.accessible_text.take();
            field.remember("error", handle.key(), SharedString::default(), cx);
            return;
        }
        let text = if text.is_empty() {
            field.validity().message
        } else {
            text
        };
        field.remember("error", handle.key(), text.clone(), cx);

        // An empty edit does not reset what this binding last announced.
        if text.trim().is_empty()
            || handle
                .accessible_text
                .borrow()
                .split_whitespace()
                .eq(text.split_whitespace())
        {
            return;
        }
        let message: SharedString = text.split_whitespace().collect::<Vec<_>>().join(" ").into();
        handle.accessible_text.replace(message.clone());
        if field.quiet.get() {
            return;
        }
        let handle = Rc::downgrade(handle);
        window.defer(cx, move |window, cx| {
            if handle.upgrade().is_some_and(|handle| {
                handle.is_connected() && *handle.accessible_text.borrow() == message
            }) {
                crate::platform::announce(
                    message,
                    crate::platform::AnnounceOptions {
                        window: Some(window.window_handle()),
                        ..Default::default()
                    },
                    cx,
                );
            }
        });
    }

    fn children(_: &Part<FieldErrorProps>, state: &FieldErrorState) -> Option<AnyElement> {
        Some(state.message.clone().into_any_element())
    }
}

/// An error message. It shows while the field shows as invalid, with the
/// control's own message unless it has children.
pub type FieldError = PartElement<ErrorPart>;

impl FieldError {
    /// Makes an error that shows for any problem.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(FieldErrorProps::default())
    }

    /// When the error shows: `true` always, `false` never, or a validity flag
    /// such as [`ValidityKey::ValueMissing`] only for that problem. Upstream
    /// calls it `match`, a Rust keyword.
    #[must_use]
    pub fn r#match(self, matches: impl Into<FieldErrorMatch>) -> Self {
        self.map_props(|props| props.r#match = matches.into())
    }
}

/// The part behind [`FieldSetLegend`].
#[derive(Debug)]
pub struct LegendPart;

impl PartSpec for LegendPart {
    type Primitive = FieldApi;
    type Props = ();
    type State = FieldSetState;

    fn slot() -> SlotDefinition<FieldApi, (), FieldSetState> {
        SlotDefinition::new("legend", |_, part: &Part<()>| FieldSetState {
            disabled: part.instance.disabled(),
        })
        .bind_rendered_text()
        .bind_native(|part, _, cx| keep_text(part, "legend", cx))
    }

    fn bind(part: &Part<()>, text: SharedString, _: &mut Window, cx: &mut App) {
        part.instance
            .remember("legend", part.handle.key(), text, cx);
    }
}

/// The text that names a [`FieldSet`].
pub type FieldSetLegend = PartElement<LegendPart>;

impl FieldSetLegend {
    /// Makes a legend. Its text names the set.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

type Restyle<S> = Box<dyn FnOnce(Div, &S) -> Div>;

macro_rules! root {
    ($(#[$doc:meta])* $name:ident, $state:ty, $set:expr) => {
        $(#[$doc])*
        #[derive(IntoElement)]
        pub struct $name {
            id: ElementId,
            options: FieldOptions,
            host: Div,
            restyle: Option<Restyle<$state>>,
            children: Vec<AnyElement>,
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("id", &self.id)
                    .field("options", &self.options)
                    .finish_non_exhaustive()
            }
        }

        impl $name {
            /// Makes one. GPUI tells them apart by where they are written, and
            /// several made in one place by their order. Give each one an
            /// [`id`](Self::id) when that order can change.
            #[track_caller]
            #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
            pub fn new() -> Self {
                Self {
                    id: ElementId::CodeLocation(*Location::caller()),
                    options: FieldOptions {
                        set: $set,
                        ..FieldOptions::default()
                    },
                    host: div(),
                    restyle: None,
                    children: Vec::new(),
                }
            }

            /// Tells it apart from others made in the same place.
            #[must_use]
            pub fn id(mut self, id: impl Into<ElementId>) -> Self {
                self.id = id.into();
                self
            }

            /// Enables primitive diagnostics.
            #[must_use]
            pub fn debug(mut self,debug:bool)->Self {self.options.debug=debug;self}

            /// Disables every control inside, and marks every part.
            #[must_use]
            pub fn disabled(mut self, disabled: bool) -> Self {
                self.options.disabled = disabled;
                self
            }

            /// Styles it by its state.
            #[must_use]
            pub fn with_state(mut self, restyle: impl FnOnce(Div, &$state) -> Div + 'static) -> Self {
                self.restyle = Some(Box::new(restyle));
                self
            }
        }

        impl Styled for $name {
            fn style(&mut self) -> &mut StyleRefinement {
                self.host.style()
            }
        }

        impl InteractiveElement for $name {
            fn interactivity(&mut self) -> &mut Interactivity {
                self.host.interactivity()
            }
        }

        impl ParentElement for $name {
            fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
                self.children.extend(elements);
            }
        }
    };
}

root! {
    /// Names the control inside it, describes it and shows its errors.
    Field, FieldState, false
}

root! {
    /// Groups fields under a [`FieldSetLegend`], and can disable them all.
    FieldSet, FieldSetState, true
}

/// External reference to a mounted field.
#[derive(Clone, Debug)]
pub struct FieldController(Controller<FieldApi>);

/// Creates an external reference for a field root.
#[must_use]
pub fn create_field_controller() -> FieldController {
    FieldController(create_controller())
}

/// Exposes a mounted field and its visible error messages to a native agent.
#[derive(Debug)]
pub struct FieldAgentBinding {
    label: SharedString,
    controller: FieldController,
}

impl FieldAgentBinding {
    /// Uses the controller configured on the Field root.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: FieldController) -> Self {
        Self {
            label: label.into(),
            controller,
        }
    }
}

impl crate::agent::Control for FieldAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("field", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        let Some(field) = self.controller.0.instance() else {
            return crate::agent::State::default();
        };
        let state = field.field_state();
        crate::agent::State {
            properties: [
                ("disabled".into(), serde_json::json!(state.disabled)),
                ("invalid".into(), serde_json::json!(state.invalid)),
                ("required".into(), serde_json::json!(state.required)),
                (
                    "errors".into(),
                    serde_json::json!(field.part_text("error", None)),
                ),
            ]
            .into(),
            ..Default::default()
        }
    }

    fn apply(
        &mut self,
        _: &str,
        _: &[serde_json::Value],
        _: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        Err("A field exposes validation state only".into())
    }
}

impl Field {
    /// Connects a controller to the field.
    #[must_use]
    pub fn controller(mut self, controller: FieldController) -> Self {
        self.options.controller = Some(controller);
        self
    }

    /// The name the control submits under, when it doesn't set its own.
    #[must_use]
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.options.name = Some(name.into());
        self
    }

    /// Whether the field shows as invalid, when the app decides. `true` shows
    /// its errors now, `false` shows none whatever the control's validation
    /// says. Leave it out to show the control's validation once a submit finds
    /// the field invalid.
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.options.invalid = Some(invalid);
        self
    }
}

fn mount(
    id: ElementId,
    options: FieldOptions,
    window: &mut Window,
    cx: &mut App,
) -> (Rc<PrimitiveInstance<FieldApi>>, Scope, ElementId) {
    let scope = Scope::current();
    let outer = scope.find_where(|field: &PrimitiveInstance<FieldApi>| field.options().set);
    let (field, id) = use_instance::<FieldApi>(id, options, window, cx);
    field
        .outer
        .replace(outer.as_ref().map_or_else(Weak::new, Rc::downgrade));
    (field.clone(), scope.with(field), id)
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (field, scope, id) = mount(self.id, self.options, window, cx);
        // The first draw and invalid submit already expose the description
        // through page load or focus. Keep that whole render quiet.
        if field.quiet.get() {
            let weak = Rc::downgrade(&field);
            cx.defer(move |_| {
                if let Some(field) = weak.upgrade() {
                    field.quiet.set(false);
                }
            });
        }
        // GPUI draws again whenever focus moves.
        let focused = field
            .own_controls()
            .iter()
            .any(|control| control.is_focused(window, cx));
        field
            .context
            .store()
            .update(vec![()], false, |store| store.focused = focused);
        let mut host = self.host;
        if let Some(restyle) = self.restyle {
            host = restyle(host, &field.field_state());
        }
        scope.wrap(host.id(id).children(self.children))
    }
}

impl RenderOnce for FieldSet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (set, scope, id) = mount(self.id, self.options, window, cx);
        let state = FieldSetState {
            disabled: set.disabled(),
        };
        let mut host = self.host;
        if let Some(restyle) = self.restyle {
            host = restyle(host, &state);
        }
        let mut host = host.id(id).role(Role::Group);
        if state.disabled {
            host = host.a11y_synthetic_children(|builder| builder.parent_node().set_disabled());
        }
        if let Some(label) = set.label() {
            host = host.aria_label(label);
        }
        if let Some(description) = set.description() {
            host = host.aria_description(description);
        }
        scope.wrap(host.children(self.children))
    }
}

/// Lays fields out. It has no role and no state.
#[derive(IntoElement)]
pub struct FieldGroup {
    host: Div,
}

impl std::fmt::Debug for FieldGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldGroup").finish_non_exhaustive()
    }
}

impl FieldGroup {
    /// Makes a group.
    #[expect(clippy::new_without_default, reason = "like a div")]
    #[must_use]
    pub fn new() -> Self {
        Self { host: div() }
    }
}

impl Styled for FieldGroup {
    fn style(&mut self) -> &mut StyleRefinement {
        self.host.style()
    }
}

impl ParentElement for FieldGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.host.extend(elements);
    }
}

impl RenderOnce for FieldGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.host
    }
}

/// What a field and labels around a control pass down to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FieldProps {
    /// Explicit application override for controls with their own invalid state.
    pub invalid_override: Option<bool>,
    pub label: Option<SharedString>,
    pub description: Option<SharedString>,
    pub name: Option<SharedString>,
    pub disabled: bool,
    pub invalid: bool,
}

/// What is around a control as it renders: its field, form and labels.
pub(crate) struct Around {
    field: Option<Rc<PrimitiveInstance<FieldApi>>>,
    form: Option<Rc<PrimitiveInstance<FormApi>>>,
    labels: Vec<Rc<PrimitiveInstance<LabelApi>>>,
    label_scope: Option<Rc<PrimitiveInstance<LabelApi>>>,
    id: Option<NamedRoot>,
    set_disabled: bool,
}

impl Around {
    /// Finds them. `form` is the control's own `form` option, `id` its id.
    pub(crate) fn find(scope: &Scope, form: Option<&SharedString>, id: Option<NamedRoot>) -> Self {
        let id = id.or_else(|| scope.find::<NamedRoot>().as_deref().cloned());
        let label_scope = scope.find::<PrimitiveInstance<LabelApi>>();
        Self {
            field: field_around(scope),
            form: form_of(form, scope),
            labels: labels_of(label_scope.clone(), id.as_ref()),
            label_scope,
            id,
            set_disabled: set_disables(scope),
        }
    }

    pub(crate) fn props(&self) -> FieldProps {
        let field = self.field.as_ref();
        let label = crate::label::combined_text(&self.labels);
        FieldProps {
            label: label.or_else(|| field.and_then(|field| field.label())),
            description: field.and_then(|field| field.description()),
            name: field.and_then(|field| field.name()),
            disabled: self.set_disabled || field.is_some_and(|field| field.disabled()),
            invalid: field.is_some_and(|field| field.api().invalid()),
            invalid_override: field.and_then(|field| field.options().invalid),
        }
    }

    /// Puts the control in its field, form and labels.
    pub(crate) fn join(&self, control: Rc<dyn Control>) {
        self.join_at(control, None);
    }

    // A public primitive handle can outlive its GPUI root. Remove the
    // control from its last owners as soon as that root leaves the tree.
    pub(crate) fn join_instance<P: Primitive>(&self, instance: &Rc<PrimitiveInstance<P>>)
    where
        PrimitiveInstance<P>: Control,
    {
        let control: Rc<dyn Control> = instance.clone();
        let key = Rc::as_ptr(&control).cast::<()>();
        if !FIELD_MEMBERSHIPS.with_borrow(|members| members.contains_key(&key)) {
            let weak = Rc::downgrade(&control);
            instance.context().on_destroy(move || {
                if let Some(control) = weak.upgrade() {
                    join(None, &control, None, None, None);
                }
                FIELD_MEMBERSHIPS.with_borrow_mut(|members| members.remove(&key));
            });
        }
        self.join(control);
    }

    pub(crate) fn join_native(
        &self,
        control: Rc<dyn Control>,
    ) -> impl FnOnce(AnyElement) -> AnyElement {
        let placement = self
            .form
            .as_ref()
            .map(|_| crate::parts::Placement::default());
        self.join_at(control, placement.clone());
        move |child| match placement {
            Some(placement) => crate::parts::placed(child, placement),
            None => child,
        }
    }

    fn join_at(&self, control: Rc<dyn Control>, placement: Option<crate::parts::Placement>) {
        join(
            self.field.as_ref(),
            &control,
            self.form.as_ref(),
            self.label_scope.as_ref(),
            placement,
        );
        crate::label::join(self.label_scope.as_ref(), &control, self.id.as_ref());
    }

    /// Associates a non-submitting control with its field and enclosing labels.
    pub(crate) fn join_field_only(&self, control: Rc<dyn Control>) {
        join(
            self.field.as_ref(),
            &control,
            None,
            self.label_scope.as_ref(),
            None,
        );
        crate::label::join(self.label_scope.as_ref(), &control, self.id.as_ref());
    }

    pub(crate) fn names(&self, control: Rc<dyn Control>) -> FieldProps {
        if self.field.as_ref().is_some_and(|field| {
            field
                .primary_control()
                .is_some_and(|primary| Rc::ptr_eq(&primary, &control))
        }) {
            self.props()
        } else {
            FieldProps::default()
        }
    }

    /// The form the control submits with, for Enter.
    pub(crate) fn form(&self) -> Option<Rc<PrimitiveInstance<FormApi>>> {
        self.form.clone()
    }
}

/// State projected onto the field label.
pub type FieldLabelState = FieldState;
/// State projected onto a field description.
pub type FieldDescriptionState = FieldState;
/// State projected onto an explicit control.
pub type FieldControlState = FieldState;
/// State of a legend within a set.
pub type FieldSetLegendState = FieldSetState;
/// State of a description within a set.
pub type FieldSetDescriptionState = FieldSetState;
/// The shared field implementation in set mode.
pub type FieldSetApi = FieldApi;
/// The primitive for a named group of fields.
pub type FieldSetPrimitive = FieldApi;
/// Options of a field set.
pub type FieldSetOptions = FieldOptions;
/// The lists of elements naming and describing a field set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldSetList {
    /// Accessible names.
    Legends,
    /// Additional instructions.
    Descriptions,
}

#[derive(PartialEq)]
struct FieldSetRegistration {
    list: FieldSetList,
    id: SharedString,
}

/// Explicit accessible naming for a control.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct FieldControlProps {
    /// The control's own name.
    pub label: Option<SharedString>,
    /// Additional instructions.
    #[doc(alias = "describedBy")]
    pub described_by: Option<SharedString>,
}
/// Identity of a description among its siblings.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct FieldDescriptionProps {
    /// Optional stable key.
    pub value: Option<SharedString>,
}
/// Identity of a description for a set.
pub type FieldSetDescriptionProps = FieldDescriptionProps;
/// Identity and visibility of an error.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct FieldErrorProps {
    /// Optional stable key.
    pub value: Option<SharedString>,
    /// Which validation result makes this error visible.
    pub r#match: FieldErrorMatch,
}

/// The explicit control part of a field.
#[derive(Debug)]
pub struct ControlPart;
impl PartSpec for ControlPart {
    fn standalone() -> Option<FieldOptions> {
        Some(FieldOptions::default())
    }
    type Primitive = FieldApi;
    type Props = FieldControlProps;
    type State = FieldState;
    fn slot() -> SlotDefinition<FieldApi, Self::Props, Self::State> {
        SlotDefinition::new("control", |_, part: &Part<FieldControlProps>| {
            part.instance.field_state()
        })
        .attrs(|_, part| Attrs {
            label: part
                .props
                .label
                .clone()
                .filter(|label| !label.trim().is_empty())
                .or_else(|| part.instance.label()),
            invalid: part.instance.api().invalid(),
            disabled: part.instance.disabled(),
            description: match (&part.props.described_by, part.instance.description()) {
                (Some(own), Some(field)) => Some(format!("{own}. {field}").into()),
                (own, field) => own.clone().or(field),
            },
            ..Default::default()
        })
    }
}
/// Provides field state and accessibility to an app-supplied control.
pub type FieldControl = PartElement<ControlPart>;
impl FieldControl {
    /// Creates the control part.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Supplies an accessible name.
    #[must_use]
    pub fn label(self, label: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.label = Some(label.into()))
    }
    /// Supplies additional accessible instructions.
    #[must_use]
    #[doc(alias = "describedBy")]
    pub fn described_by(self, text: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.described_by = Some(text.into()))
    }
}

/// The description slot in a field set projects only its disabled state.
#[derive(Debug)]
pub struct SetDescriptionPart;
impl PartSpec for SetDescriptionPart {
    type Primitive = FieldApi;
    type Props = FieldSetDescriptionProps;
    type State = FieldSetDescriptionState;
    fn slot() -> SlotDefinition<FieldApi, Self::Props, Self::State> {
        SlotDefinition::new("description", |_, part: &Part<Self::Props>| FieldSetState {
            disabled: part.instance.disabled(),
        })
        .bind_rendered_text()
        .bind_native(|part, _, cx| keep_text(part, "description", cx))
    }
    fn key(props: &Self::Props, scope: &Scope) -> SharedString {
        DescriptionPart::key(props, scope)
    }
    fn bind(part: &Part<Self::Props>, text: SharedString, window: &mut Window, cx: &mut App) {
        DescriptionPart::bind(part, text, window, cx);
    }
}
/// A description directly under a field set.
pub type FieldSetDescription = PartElement<SetDescriptionPart>;
impl FieldSetDescription {
    /// Describes the group.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Identifies this description across renders.
    #[must_use]
    pub fn value(self, key: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.value = Some(key.into()))
    }
}
impl FieldDescription {
    /// Identifies this description across renders.
    #[must_use]
    pub fn value(self, key: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.value = Some(key.into()))
    }
}
impl FieldError {
    /// Identifies this error across renders.
    #[must_use]
    pub fn value(self, key: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.value = Some(key.into()))
    }
}

/// The parts that may also render without a containing field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOutsideSlot {
    /// A control name.
    #[doc(alias = "label")]
    Label,
    /// Additional instructions.
    #[doc(alias = "description")]
    Description,
    /// A validation message.
    #[doc(alias = "error")]
    Error,
    /// An input.
    #[doc(alias = "control")]
    Control,
}
/// Initial state when no field supplies validation or focus.
#[doc(alias = "fieldOutsideState")]
pub const FIELD_OUTSIDE_STATE: FieldErrorState = FieldErrorState {
    disabled: false,
    focused: false,
    invalid: false,
    required: false,
    valid: false,
    message: SharedString::new_static(""),
};
/// Outside a field the slot name is the only inherited attribute.
#[must_use]
#[doc(alias = "fieldOutsideAttrs")]
pub fn field_outside_attrs(slot: FieldOutsideSlot) -> Attrs {
    let name = match slot {
        FieldOutsideSlot::Control => "field-control",
        FieldOutsideSlot::Description => "field-description",
        FieldOutsideSlot::Error => "field-error",
        FieldOutsideSlot::Label => "field-label",
    };
    Attrs {
        slot: Some(name.into()),
        ..Default::default()
    }
}
/// A standalone error only shows for an explicit true match.
#[must_use]
#[doc(alias = "fieldOutsideErrorShown")]
pub fn field_outside_error_shown(props: &FieldErrorProps) -> bool {
    props.r#match == FieldErrorMatch::Always(true)
}
/// Checks an unassociated native label or unnamed control after attachment.
#[doc(alias = "checkFieldOutside")]
pub fn check_field_outside(slot: FieldOutsideSlot, associated: bool, fix: Option<&str>) {
    if !associated && matches!(slot, FieldOutsideSlot::Control | FieldOutsideSlot::Label) {
        crate::kernel::warn(
            fix.unwrap_or("Give the control an accessible name and associate its label."),
            Some(("field", None)),
        );
    }
}

/// Options for the layout-only field group.
#[derive(Debug, Default)]
pub struct FieldGroupOptions;
/// A group with no validation behavior.
#[derive(Debug)]
pub struct FieldGroupPrimitive;
impl FieldGroupPrimitive {
    /// Groups declare no options.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        Default::default()
    }
    /// The layout slot.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(SlotDefinition::new(
            "group",
            |_, _: &PartContext<Self, ()>| (),
        ))
    }
}
impl Primitive for FieldGroupPrimitive {
    const NAME: &'static str = "field";
    type Options = FieldGroupOptions;
    type State = ();
    type Key = ();
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
    fn state(_: &Self::Options) {}
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "field")))]
mod tests {
    use super::*;

    #[gpui::test]
    fn field_set_registrations_keep_order_and_release_only_the_current_entry(
        cx: &mut gpui::TestAppContext,
    ) {
        let set = crate::kernel::define_primitive::<FieldSetApi>().create(
            "account",
            FieldOptions {
                set: true,
                ..Default::default()
            },
        );
        let _legends = cx.update(|cx| {
            ["identity", "contact", "address"].map(|id| {
                let part = set
                    .part::<_, FieldSetState>(
                        "legend",
                        crate::kernel::BaseSlotProps {
                            id: Some(id.into()),
                        },
                        Rc::new(()),
                        cx,
                    )
                    .unwrap();
                set.remember("legend", part.key(), id.into(), cx);
                crate::kernel::bind(&part)
            })
        });
        let old = set.register(FieldSetList::Legends, "identity");
        let _contact = set.register(FieldSetList::Legends, "contact");
        let _description = set.register(FieldSetList::Descriptions, "identity");
        assert_eq!(set.label().as_deref(), Some("identity contact address"));
        let current = set.register(FieldSetList::Legends, "identity");
        let _address = set.register(FieldSetList::Legends, "address");
        assert_eq!(set.label().as_deref(), Some("contact identity address"));
        drop(old);
        assert_eq!(set.label().as_deref(), Some("contact identity address"));
        drop(current);
        // The mounted legend remains, after the two explicitly ordered keys.
        assert_eq!(set.label().as_deref(), Some("contact address identity"));
    }

    #[gpui::test]
    fn explicit_false_suppresses_validation_until_absent_and_submitted_again(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::{
            form::{Form, FormController},
            input::Input,
        };
        use gpui::{Context, Render};

        struct Page {
            form: FormController,
            field: FieldController,
            invalid: Option<bool>,
        }
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let mut field = Field::new().controller(self.field.clone()).name("email");
                if let Some(invalid) = self.invalid {
                    field = field.invalid(invalid);
                }
                Form::new()
                    .controller(&self.form)
                    .child(field.child(Input::new().required(true)))
            }
        }

        let form = FormController::new();
        let controller = create_field_controller();
        let mut view = crate::testing::mount(cx, |_, _| Page {
            form: form.clone(),
            field: controller.clone(),
            invalid: Some(false),
        });
        let field = controller.0.instance().unwrap();
        let submit = |window: &mut Window, cx: &mut App| {
            form.submit(window, cx);
        };
        view.context().update(submit);
        assert!(!field.field_state().invalid && !field.field_state().valid);
        assert!(!field.error_shown(FieldErrorMatch::Any));
        assert!(field.error_shown(true.into()));
        assert!(!field.error_shown(false.into()));

        view.root().clone().update(view.context(), |page, cx| {
            page.invalid = None;
            cx.notify();
        });
        view.settle();
        assert!(!field.field_state().invalid && !field.field_state().valid);
        view.context().update(submit);
        assert!(field.field_state().invalid && !field.field_state().valid);
        assert!(field.error_shown(ValidityKey::ValueMissing.into()));
    }

    #[gpui::test]
    fn an_invalid_field_projects_control_and_error_state_before_mount(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::kernel::{attrs, define_primitive, part_state, present};
        let options = FieldOptions {
            invalid: Some(true),
            ..Default::default()
        };
        let field = define_primitive::<FieldApi>().create("email", options.clone());
        cx.update(|cx| {
            let root = field
                .part::<_, FieldState>("root", Default::default(), Rc::new(()), cx)
                .unwrap();
            let control = field
                .part::<_, FieldState>(
                    "control",
                    Default::default(),
                    Rc::new(FieldControlProps::default()),
                    cx,
                )
                .unwrap();
            let error = field
                .part::<_, FieldErrorState>(
                    "error",
                    Default::default(),
                    Rc::new(FieldErrorProps::default()),
                    cx,
                )
                .unwrap();
            assert!(present(&error));
            assert!(part_state(&root).invalid && !part_state(&root).valid);
            assert!(attrs(&control).invalid);
            let named = field
                .part::<_, FieldErrorState>(
                    "error",
                    Default::default(),
                    Rc::new(FieldErrorProps {
                        value: Some("required".into()),
                        r#match: ValidityKey::ValueMissing.into(),
                    }),
                    cx,
                )
                .unwrap();
            assert!(!present(&named));
            field.set_options(FieldOptions {
                invalid: Some(false),
                disabled: true,
                ..options
            });
            assert!(!attrs(&control).invalid);
            assert!(attrs(&control).disabled);
            assert!(!present(&error));
            assert!(!part_state(&root).invalid && !part_state(&root).valid);
        });
    }

    #[gpui::test]
    fn mounted_field_control_moves_between_form_registries(cx: &mut gpui::TestAppContext) {
        use crate::{
            form::{Form, FormController},
            input::Input,
        };
        use gpui::{Context, IntoElement, Render, prelude::*};

        type Submissions = Rc<RefCell<Vec<(&'static str, Option<SharedString>)>>>;
        struct Forms {
            controllers: [FormController; 2],
            association: &'static str,
            submitted: Submissions,
        }
        impl Render for Forms {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let result = self.submitted.clone();
                let forms =
                    ["one", "two"]
                        .into_iter()
                        .zip(&self.controllers)
                        .map(|(id, controller)| {
                            let result = result.clone();
                            Form::new().id(id).controller(controller).on_submit(
                                move |data, _, _| {
                                    result.borrow_mut().push((
                                        id,
                                        data.get("project")
                                            .and_then(crate::forms::FormValue::as_text)
                                            .cloned(),
                                    ));
                                },
                            )
                        });
                div().children(forms).child(
                    FieldSet::new()
                        .child(FieldSetLegend::new().child("Project settings"))
                        .child(
                            Field::new()
                                .name("project")
                                .child(FieldLabel::new().child("Project"))
                                .child(
                                    Input::new()
                                        .id("managed-project")
                                        .default_value("Shared project")
                                        .form(self.association),
                                ),
                        ),
                )
            }
        }

        let controllers = std::array::from_fn(|_| FormController::new());
        let submitted = Rc::new(RefCell::new(Vec::new()));
        let mut view = crate::testing::mount(cx, |_, _| Forms {
            controllers: controllers.clone(),
            association: "one",
            submitted: submitted.clone(),
        });
        let submit_both = |window: &mut Window, cx: &mut App| {
            controllers[0].submit(window, cx);
            controllers[1].submit(window, cx);
        };
        view.context().update(submit_both);
        let root = view.root().clone();
        root.update(view.context(), |view, cx| {
            view.association = "two";
            cx.notify();
        });
        view.settle();
        view.context().update(submit_both);
        assert_eq!(
            submitted.borrow().as_slice(),
            &[
                ("one", Some("Shared project".into())),
                ("two", None),
                ("one", None),
                ("two", Some("Shared project".into()))
            ]
        );
    }

    #[gpui::test]
    fn field_set_text_follows_rendered_children_when_disabled_changes(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{Context, IntoElement, Render};
        struct Details(bool);
        impl Render for Details {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                FieldSet::new()
                    .disabled(self.0)
                    .child(
                        FieldSetLegend::new()
                            .child("Account")
                            .with_state(|part, state| {
                                if state.disabled {
                                    part.child(" (locked)")
                                } else {
                                    part
                                }
                            }),
                    )
                    .child(FieldSetDescription::new().with_state(|part, state| {
                        part.child(if state.disabled {
                            "Read only"
                        } else {
                            "Edit details"
                        })
                    }))
                    .child(crate::input::Input::new())
            }
        }
        let mut view = crate::testing::mount(cx, |_, _| Details(false));
        let root = view.root().clone();
        for (disabled, label, hint) in [
            (false, "Account", "Edit details"),
            (true, "Account (locked)", "Read only"),
            (false, "Account", "Edit details"),
        ] {
            root.update(view.context(), |view, cx| {
                view.0 = disabled;
                cx.notify();
            });
            view.settle();
            let tree = view.accessibility_tree().unwrap();
            let group = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "Group")
                .unwrap();
            assert_eq!(group["aria"]["label"], label);
            assert_eq!(group["aria"]["description"], hint);
        }
    }

    #[gpui::test]
    fn field_errors_announce_later_changes_but_stay_quiet_on_mount_rebind_and_submit(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::{
            form::{Form, FormController},
            input::Input,
            platform::prepare_announcements,
        };
        use gpui::{Context, IntoElement, Render};
        use std::time::Duration;

        struct Page {
            form: FormController,
            error: Option<&'static str>,
            forced: bool,
        }
        impl Render for Page {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().child(prepare_announcements(window, cx)).child(
                    Form::new()
                        .controller(&self.form)
                        .children(self.error.map(|message| {
                            let field = Field::new().id("email");
                            let field = if self.forced {
                                field.invalid(true)
                            } else {
                                field
                            };
                            field.child(Input::new().required(true)).child(
                                FieldError::new().with_state(move |part, _| part.child(message)),
                            )
                        })),
                )
            }
        }
        let clock = cx.executor();
        let form = FormController::new();
        let mut view = crate::testing::mount(cx, |_, _| Page {
            form: form.clone(),
            error: Some("Enter your email."),
            forced: true,
        });
        let root = view.root().clone();
        let check = |view: &mut crate::testing::Mounted<Page>, expected: &str| {
            view.settle();
            clock.advance_clock(Duration::from_millis(100));
            view.settle();
            let tree = view.accessibility_tree().unwrap();
            let statuses: Vec<_> = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["aria"]["role"] == "Status")
                .map(|node| node["aria"]["label"].as_str().unwrap_or_default())
                .collect();
            assert_eq!(statuses, [expected]);
        };
        let update = |view: &mut crate::testing::Mounted<Page>, error, forced| {
            root.update(view.context(), |page, cx| {
                page.error = error;
                page.forced = forced;
                cx.notify();
            });
        };
        check(&mut view, "");
        update(&mut view, None, true);
        check(&mut view, "");
        update(&mut view, Some("Enter your email."), true);
        check(&mut view, "");
        update(&mut view, Some("Enter a   valid email."), true);
        check(&mut view, "Enter a valid email.");
        clock.advance_clock(Duration::from_secs(7));
        update(&mut view, Some("Enter a valid email."), true);
        check(&mut view, "");
        update(&mut view, Some("   "), true);
        check(&mut view, "");
        update(&mut view, Some("Enter a valid email."), true);
        check(&mut view, "");
        update(&mut view, Some("Fill out this field."), false);
        check(&mut view, "");
        view.context().update(|window, cx| form.submit(window, cx));
        check(&mut view, "");
        update(&mut view, Some("That email is taken."), false);
        check(&mut view, "That email is taken.");
        clock.advance_clock(Duration::from_secs(7));
        update(&mut view, Some("That email is taken."), false);
        check(&mut view, "");
        update(&mut view, Some("That code has expired."), true);
        check(&mut view, "That code has expired.");
    }

    #[gpui::test]
    fn only_visible_and_mounted_errors_describe_the_control(cx: &mut gpui::TestAppContext) {
        use crate::input::Input;
        use gpui::{Context, IntoElement, Render};

        struct WithError {
            error: Option<bool>,
            details: bool,
        }

        impl Render for WithError {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Field::new()
                    .invalid(true)
                    .children(self.details.then(|| FieldLabel::new().child("Email")))
                    .child(Input::new())
                    .children(
                        self.details
                            .then(|| FieldDescription::new().child("Use your work email")),
                    )
                    .children(self.error.map(|show| {
                        FieldError::with_props(FieldErrorProps {
                            r#match: FieldErrorMatch::Always(show),
                            ..Default::default()
                        })
                        .child("Address already used")
                    }))
            }
        }

        let mut view = crate::testing::mount(cx, |_, _| WithError {
            error: Some(false),
            details: true,
        });
        let root = view.root().clone();
        for (error, description) in [
            (Some(false), "Use your work email"),
            (Some(true), "Use your work email. Address already used"),
            (Some(false), "Use your work email"),
            (Some(true), "Use your work email. Address already used"),
            (None, "Use your work email"),
        ] {
            root.update(view.context(), |view, cx| {
                view.error = error;
                cx.notify();
            });
            view.settle();
            let tree = view.accessibility_tree().unwrap();
            let control = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "TextInput")
                .unwrap();
            assert_eq!(control["aria"]["label"], "Email");
            assert_eq!(
                control["aria"]["description"],
                format!("Invalid. {description}")
            );
        }
        root.update(view.context(), |view, cx| {
            view.details = false;
            cx.notify();
        });
        view.settle();
        let tree = view.accessibility_tree().unwrap();
        let control = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["role"] == "TextInput")
            .unwrap();
        assert!(control["aria"]["label"].is_null());
        assert_eq!(control["aria"]["description"], "Invalid");
    }

    #[test]
    fn standalone_field_parts_have_no_validation_and_only_explicit_errors_show() {
        assert_eq!(FIELD_OUTSIDE_STATE, FieldErrorState::default());
        let mut props = FieldErrorProps::default();
        assert!(!field_outside_error_shown(&props));
        props.r#match = FieldErrorMatch::Always(true);
        assert!(field_outside_error_shown(&props));
        assert_eq!(
            field_outside_attrs(FieldOutsideSlot::Control)
                .slot
                .as_deref(),
            Some("field-control")
        );
    }
}
