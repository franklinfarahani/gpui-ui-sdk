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
    kernel::{PartContext, Primitive, PrimitiveContext, PrimitiveInstance, Scope, SlotDefinition},
    label::{LabelApi, html_id, labels_of},
    parts::{PartElement, PartSpec, Provide, use_instance},
};
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, Interactivity, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, StyleRefinement, Styled, Window,
    accesskit::Role, div,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    panic::Location,
    rc::{Rc, Weak},
};

pub use crate::foundation::forms::ValidityKey;

/// The field's options.
#[derive(Debug, Clone, Default)]
pub struct FieldOptions {
    name: Option<SharedString>,
    disabled: bool,
    invalid: Option<bool>,
    set: bool,
}

/// What the field remembers between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldStore {
    label: Option<SharedString>,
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
    /// The field's state.
    pub field: FieldState,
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
    texts: RefCell<HashMap<(&'static str, SharedString), SharedString>>,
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

impl Primitive for FieldApi {
    fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(LabelPart::slot())
            .slot(DescriptionPart::slot())
            .slot(ErrorPart::slot())
            .slot(LegendPart::slot())
    }

    const NAME: &'static str = "field";
    type Options = FieldOptions;
    type State = FieldStore;
    type Key = ();

    fn state(_: &FieldOptions) -> FieldStore {
        FieldStore::default()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            controls: Members::default(),
            outer: RefCell::default(),
            texts: RefCell::default(),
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
    fn own_controls(&self) -> Vec<Rc<dyn Control>> {
        self.controls.live()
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
    fn shown(&self) -> bool {
        let store = self.context.store().get();
        self.context.options().invalid.unwrap_or(store.revealed)
    }

    fn bad(&self) -> bool {
        let invalid = self.context.options().invalid;
        invalid.unwrap_or_else(|| !self.validity().is_valid())
    }

    /// The name the control submits under, when it has none of its own.
    pub fn name(&self) -> Option<SharedString> {
        self.context.options().name.clone()
    }

    /// What the field's label says.
    pub fn label(&self) -> Option<SharedString> {
        self.context.store().get().label
    }

    /// Whether the field disables its control, by itself or by a [`FieldSet`].
    pub fn is_disabled(&self) -> bool {
        let outer = self.outer.borrow().upgrade();
        self.context.options().disabled || outer.is_some_and(|outer| outer.is_disabled())
    }

    /// Whether the field shows its control's value as invalid.
    pub fn is_invalid(&self) -> bool {
        self.shown() && self.bad()
    }

    /// The field's state, as its parts show it.
    pub fn field_state(&self) -> FieldState {
        let store = self.context.store().get();
        let (shown, bad) = (self.shown(), self.bad());
        FieldState {
            disabled: self.is_disabled(),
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
        if self.is_disabled() || !self.shown() || !self.bad() {
            return false;
        }
        match matches {
            FieldErrorMatch::Key(key) => {
                self.context.options().invalid.is_none() && self.validity().has(key)
            }
            _ => true,
        }
    }

    /// What describes the control: the descriptions, then the errors that show.
    pub(crate) fn description(&self) -> Option<SharedString> {
        let texts = self.texts.borrow();
        let parts = self.context.parts();
        let mut said: Vec<SharedString> = Vec::new();
        for slot in ["description", "error"] {
            for part in parts.all(slot) {
                if let Some(text) = texts.get(&(slot, part.key().clone()))
                    && !text.is_empty()
                {
                    said.push(text.clone());
                }
            }
        }
        (!said.is_empty()).then(|| said.join(". ").into())
    }

    /// What a press on the label does: activates the control.
    pub(crate) fn activate(&self, window: &mut Window, cx: &mut App) {
        if let Some(control) = self.own_controls().first()
            && !self.is_disabled()
        {
            control.activate(window, cx);
        }
    }

    fn remember(&self, slot: &'static str, key: &SharedString, text: SharedString, cx: &mut App) {
        let old = self
            .texts
            .borrow_mut()
            .insert((slot, key.clone()), text.clone());
        // The control may have laid out before this part.
        if old != Some(text) {
            self.context.notify(cx);
        }
    }
}

/// Puts a control in its field and its form, as it renders.
pub(crate) fn join(
    field: Option<&Rc<PrimitiveInstance<FieldApi>>>,
    control: &Rc<dyn Control>,
    form: Option<&Rc<PrimitiveInstance<FormApi>>>,
) {
    if let Some(field) = field {
        field.controls.join(control);
        if let Some(form) = form {
            let owner: Rc<dyn Owner> = field.clone();
            form.owners.join(&owner);
        }
    }
    if let Some(form) = form {
        form.controls.join(control);
    }
}

/// The field around a control. A [`FieldSet`] is not one.
pub(crate) fn field_around(scope: &Scope) -> Option<Rc<PrimitiveInstance<FieldApi>>> {
    scope.find_where(|field: &PrimitiveInstance<FieldApi>| !field.options().set)
}

/// Whether a [`FieldSet`] around a control disables it.
pub(crate) fn set_disables(scope: &Scope) -> bool {
    let set = scope.find_where(|field: &PrimitiveInstance<FieldApi>| field.options().set);
    set.is_some_and(|set| set.is_disabled())
}

impl Owner for PrimitiveInstance<FieldApi> {
    fn invalid(&self, controls: &[Rc<dyn Control>], cx: &mut App) {
        let own = self.own_controls();
        let mine = controls
            .iter()
            .any(|control| own.iter().any(|own| Rc::ptr_eq(own, control)));
        if mine
            && self
                .context
                .store()
                .update(vec![()], false, |store| store.revealed = true)
        {
            crate::forms::validity_changed(self, cx);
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
    type Primitive = FieldApi;
    type Props = ();
    type State = FieldState;

    fn slot() -> SlotDefinition<FieldApi, (), FieldState> {
        SlotDefinition::new("label", |_, part: &Part<()>| part.instance.field_state())
            .role(Role::Label)
            .on_mouse_down(|part, _, window, cx| {
                if !part.instance.own_controls().is_empty() {
                    // GPUI would otherwise take focus away from the control again.
                    window.prevent_default();
                    part.instance.activate(window, cx);
                }
            })
    }

    fn bind(part: &Part<()>, text: SharedString, _: &mut Window, cx: &mut App) {
        let context = part.instance.context();
        let named = context.store().update(vec![()], false, |store| {
            store.label = (!text.is_empty()).then_some(text)
        });
        // The control may have laid out before its label.
        if named {
            context.notify(cx);
        }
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
    type Primitive = FieldApi;
    type Props = ();
    type State = FieldState;

    fn slot() -> SlotDefinition<FieldApi, (), FieldState> {
        SlotDefinition::new("description", |_, part: &Part<()>| {
            part.instance.field_state()
        })
    }

    fn bind(part: &Part<()>, text: SharedString, _: &mut Window, cx: &mut App) {
        let key = part.handle.key().clone();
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
        Self::with_props(())
    }
}

/// The part behind [`FieldError`].
#[derive(Debug)]
pub struct ErrorPart;

impl PartSpec for ErrorPart {
    type Primitive = FieldApi;
    type Props = FieldErrorMatch;
    type State = FieldErrorState;

    fn slot() -> SlotDefinition<FieldApi, FieldErrorMatch, FieldErrorState> {
        SlotDefinition::new("error", |_, part: &Part<FieldErrorMatch>| FieldErrorState {
            field: part.instance.field_state(),
            message: part.instance.validity().message,
        })
        // GPUI has no announcer. A status node is a polite live region, so a
        // screen reader reads an error that changes while it shows.
        .role(Role::Status)
        .present(|_, part| part.instance.error_shown(*part.props))
    }

    fn bind(part: &Part<FieldErrorMatch>, text: SharedString, _: &mut Window, cx: &mut App) {
        let text = if text.is_empty() {
            part.instance.validity().message
        } else {
            text
        };
        let key = part.handle.key().clone();
        part.instance.remember("error", &key, text, cx);
    }

    fn children(_: &Part<FieldErrorMatch>, state: &FieldErrorState) -> Option<AnyElement> {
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
        Self::with_props(FieldErrorMatch::Any)
    }

    /// When the error shows: `true` always, `false` never, or a validity flag
    /// such as [`ValidityKey::ValueMissing`] only for that problem. Upstream
    /// calls it `match`, a Rust keyword.
    #[must_use]
    pub fn matches(self, matches: impl Into<FieldErrorMatch>) -> Self {
        self.map_props(|props| *props = matches.into())
    }
}

/// The part behind [`FieldLegend`].
#[derive(Debug)]
pub struct LegendPart;

impl PartSpec for LegendPart {
    type Primitive = FieldApi;
    type Props = ();
    type State = FieldSetState;

    fn slot() -> SlotDefinition<FieldApi, (), FieldSetState> {
        SlotDefinition::new("legend", |_, part: &Part<()>| FieldSetState {
            disabled: part.instance.is_disabled(),
        })
    }

    fn bind(part: &Part<()>, text: SharedString, window: &mut Window, cx: &mut App) {
        LabelPart::bind(part, text, window, cx);
    }
}

/// The text that names a [`FieldSet`].
pub type FieldLegend = PartElement<LegendPart>;

impl FieldLegend {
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
    /// Groups fields under a [`FieldLegend`], and can disable them all.
    FieldSet, FieldSetState, true
}

impl Field {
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
            disabled: set.is_disabled(),
        };
        let mut host = self.host;
        if let Some(restyle) = self.restyle {
            host = restyle(host, &state);
        }
        let mut host = host.id(id).role(Role::Group);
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
    id: Option<SharedString>,
    set_disabled: bool,
}

impl Around {
    /// Finds them. `form` is the control's own `form` option, `id` its id.
    pub(crate) fn find(scope: &Scope, form: Option<&SharedString>, id: Option<&ElementId>) -> Self {
        let id = id.and_then(html_id);
        Self {
            field: field_around(scope),
            form: form_of(form, scope),
            labels: labels_of(scope.find::<PrimitiveInstance<LabelApi>>(), id.as_ref()),
            id,
            set_disabled: set_disables(scope),
        }
    }

    pub(crate) fn props(&self) -> FieldProps {
        let field = self.field.as_ref();
        let label = self.labels.iter().find_map(|label| label.text());
        FieldProps {
            label: label.or_else(|| field.and_then(|field| field.label())),
            description: field.and_then(|field| field.description()),
            name: field.and_then(|field| field.name()),
            disabled: self.set_disabled || field.is_some_and(|field| field.is_disabled()),
            invalid: field.is_some_and(|field| field.is_invalid()),
        }
    }

    /// Puts the control in its field, form and labels.
    pub(crate) fn join(&self, control: Rc<dyn Control>) {
        join(self.field.as_ref(), &control, self.form.as_ref());
        crate::label::join(&self.labels, &control, self.id.as_ref());
    }

    /// The form the control submits with, for Enter.
    pub(crate) fn form(&self) -> Option<Rc<PrimitiveInstance<FormApi>>> {
        self.form.clone()
    }
}
