//! Upstream: `input` in `@ui-sdk/core`, `packages/core/src/components/input/input.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::input::*;
//! # fn email() -> impl IntoElement {
//! Input::new().name("email").placeholder("you@example.com")
//! # }
//! ```
//!
//! Forced adaptations:
//!
//! - `<input>` → this crate's [`TextInput`], drawn bare: GPUI has no text field.
//!
//! Input: a one-line text field that reports why its value changes, takes part
//! in its form, and validates like a native input. [`InputGroup`] puts text and
//! icons around it, and [`InputGroupClear`] empties it.

use crate::{
    field::{Around, FieldProps},
    form::FormApi,
    foundation::forms::{Control, ControlKind, FormData, Missing, Validity, ValidityKey},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance, Scope,
        SlotDefinition, create_change, create_controller,
    },
    parts::{FieldSurroundings, PartElement, PartSpec, Root, RootPart},
    text::TextInput,
};
use gpui::{
    AnyElement, App, AppContext, Bounds, Entity, IntoElement, Pixels, SharedString, Subscription,
    Window,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use crate::forms::InputValueChangeReason;

/// Options for a text value proposal.
///
/// A controller write can carry the event that initiated it.
///
/// ```
/// # use gpui::{App, Window};
/// # use gpui_ui_sdk::{forms::InputValueChangeReason, input::{InputChangeOptions, InputController}, kernel::InputEvent};
/// # fn write(controller: &InputController, event: InputEvent, window: &mut Window, cx: &mut App) {
/// controller.set_value("draft", InputChangeOptions {
///     reason: Some(InputValueChangeReason::Imperative),
///     event: Some(event),
/// }, window, cx);
/// # }
/// ```
///
/// Only reasons for this value channel are accepted.
///
/// ```compile_fail
/// # use gpui::{App, Window};
/// # use gpui_ui_sdk::{input::TextareaController, kernel::{ChangeOptions, ChangeReason}};
/// # fn clear(controller: &TextareaController, window: &mut Window, cx: &mut App) {
/// controller.clear(ChangeOptions {
///     reason: Some(ChangeReason::EscapeKey),
///     event: None,
/// }, window, cx);
/// # }
/// ```
pub type InputChangeOptions = ChangeOptions<InputValueChangeReason>;

/// The details an input's change handler receives: why, and the event behind
/// it. `cancel` stops it.
///
/// ```
/// # use gpui_ui_sdk::{forms::InputValueChangeReason, input::{Input, InputDetails}};
/// let field = Input::new().on_value_change(|_, details: &mut InputDetails, _, _| {
///     if details.reason == InputValueChangeReason::ClearPress {
///         details.cancel();
///     }
/// });
/// ```
pub type InputDetails = ChangeDetails<InputValueChangeReason, InputEvent>;
type Interaction = EventDetails<InputValueChangeReason, InputEvent>;
type OnChange = Rc<dyn Fn(&SharedString, &mut InputDetails, &mut Window, &mut App)>;

pub(crate) fn input_interaction(options: InputChangeOptions) -> Interaction {
    how(
        options.reason.unwrap_or(InputValueChangeReason::Imperative),
        options.event,
    )
}

impl InputValueChangeReason {
    /// The corresponding upstream change reason.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        ChangeReason::from(self).as_str()
    }
}

impl From<InputValueChangeReason> for ChangeReason {
    fn from(reason: InputValueChangeReason) -> Self {
        match reason {
            InputValueChangeReason::InputChange => Self::InputChange,
            InputValueChangeReason::ClearPress => Self::ClearPress,
            InputValueChangeReason::Reset => Self::Reset,
            InputValueChangeReason::Imperative => Self::Imperative,
        }
    }
}

pub(crate) fn editor_interaction(user: bool) -> Interaction {
    EventDetails {
        reason: InputValueChangeReason::InputChange,
        event: None,
        source: if user {
            crate::kernel::ChangeSource::Keyboard
        } else {
            crate::kernel::ChangeSource::Programmatic
        },
    }
}

fn how(reason: InputValueChangeReason, event: Option<InputEvent>) -> Interaction {
    let source = ChangeReason::from(reason).source(
        event.as_ref().map(InputEvent::source),
        crate::kernel::Cause::default(),
    );
    EventDetails {
        reason,
        event,
        source,
    }
}

/// What kind of text the input takes, as a native input's `type`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum InputType {
    /// Any text.
    #[default]
    Text,
    /// An email address.
    Email,
    /// An absolute URL.
    Url,
    /// A search.
    Search,
    /// A phone number.
    Tel,
}

/// The input's options.
#[derive(Clone, Default)]
pub struct InputOptions {
    /// Native root properties.
    pub props: InputProps,
    /// Enable diagnostics.
    pub debug: bool,
    value: Option<SharedString>,
    default_value: Option<SharedString>,
    on_value_change: Option<OnChange>,
    controller: Option<InputController>,
    name: Option<SharedString>,
    form: Option<SharedString>,
    placeholder: Option<SharedString>,
    auto_complete: Option<SharedString>,
    r#type: InputType,
    field: FieldProps,
    embedded: bool,
    native_editor: Option<Entity<TextInput>>,
}

impl std::fmt::Debug for InputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("controller", &self.controller)
            .field("disabled", &self.props.disabled)
            .field("read_only", &self.props.read_only)
            .field("required", &self.props.required)
            .field("name", &self.name)
            .field("form", &self.form)
            .field("placeholder", &self.placeholder)
            .field("auto_complete", &self.auto_complete)
            .field("type", &self.r#type)
            .field("field", &self.field)
            .finish_non_exhaustive()
    }
}

/// What an input remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputStore {
    value: SharedString,
    initial: SharedString,
}

/// What an input shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputState {
    /// Whether the field holds any text.
    pub filled: bool,
    /// Whether the field is disabled.
    pub disabled: bool,
    /// Whether the field is read-only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the field is required.
    pub required: bool,
}

/// The input's API.
#[derive(Debug)]
pub struct InputApi {
    context: PrimitiveContext<Self>,
    value: Change<InputStore, (), SharedString>,
    observed_edit: Cell<u64>,
    text: RefCell<Option<(Entity<TextInput>, Subscription)>>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
}

/// Core definition of Input.
pub type InputPrimitive = InputApi;
impl InputApi {
    /// Declared option types.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
            .with("value", crate::kernel::PropKind::String)
            .with("defaultValue", crate::kernel::PropKind::String)
            .with("onValueChange", crate::kernel::PropKind::Callback)
            .with("controller", crate::kernel::PropKind::Value)
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(InputPart::slot())
    }
}
impl Primitive for InputApi {
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }

    const NAME: &'static str = "input";
    type Options = InputOptions;
    type State = InputStore;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(options: &InputOptions) -> InputStore {
        let value = options
            .value
            .clone()
            .or_else(|| options.default_value.clone())
            .unwrap_or_default();
        InputStore {
            initial: value.clone(),
            value,
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let api = Self {
            context: context.clone(),
            value: create_change(
                context.store().clone(),
                (),
                |state| &state.value,
                |state, value| state.value = value,
            ),
            observed_edit: Cell::default(),
            text: RefCell::default(),
            form: RefCell::default(),
        };
        api.sync_options();
        api
    }

    fn sync(&self, _: &InputOptions, _: &PrimitiveContext<Self>) {
        self.sync_options();
    }
}

// The browser's own checks of a typed value.
fn type_mismatch(kind: InputType, value: &str) -> Option<&'static str> {
    let valid = match kind {
        InputType::Email => {
            let (local, domain) = value.split_once('@').unwrap_or(("", ""));
            let local_ok = !local.is_empty()
                && local
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c));
            let domain_ok = !domain.is_empty()
                && domain.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                });
            local_ok && domain_ok
        }
        InputType::Url => value.split_once(':').is_some_and(|(scheme, rest)| {
            scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
                && !rest.is_empty()
                && !value.contains(char::is_whitespace)
        }),
        _ => true,
    };
    // The messages Firefox shows in English.
    (!valid).then_some(match kind {
        InputType::Email => "Please enter an email address.",
        _ => "Please enter a URL.",
    })
}

impl InputApi {
    fn sync_options(&self) {
        let options = self.context.options();
        self.value.sync(options.value.clone());
        // Like a native default, changing it changes what a reset returns to.
        if let Some(initial) = &options.default_value {
            self.context
                .store()
                .update(vec![()], false, |state| state.initial = initial.clone());
        }
    }

    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.props.disabled || options.field.disabled
    }

    /// The current value.
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.value.get()
    }

    fn input_state(&self) -> InputState {
        let options = self.context.options();
        InputState {
            filled: !self.value.get().is_empty(),
            disabled: self.is_disabled(),
            read_only: options.props.read_only,
            required: options.props.required,
        }
    }

    /// Proposes a value. Returns false when nothing changed or it was canceled.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        options: InputChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.request(value.into(), input_interaction(options), window, cx)
    }

    fn request(
        &self,
        value: SharedString,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let callback = self.context.options().on_value_change.clone();
        let previous = self.value.get();
        let (reason, source) = (how.reason, how.source);
        let changed = self.value.request(value.clone(), how, |value, details| {
            if let Some(callback) = callback {
                callback(value, details, window, cx)
            }
        });
        if changed && let Some(controller) = &self.context.options().controller {
            controller.1.report(
                &controller.0,
                self,
                Some((&previous, &value)),
                reason.into(),
                source,
                cx,
            );
        }
        // The text goes back when the change was refused or the app controls it.
        self.context.notify(cx);
        changed
    }

    fn editable(&self) -> bool {
        !self.is_disabled() && !self.context.options().props.read_only
    }

    fn text(&self) -> Option<Entity<TextInput>> {
        self.text.borrow().as_ref().map(|(text, _)| text.clone())
    }

    /// Makes the text field the first time, and keeps it showing the value.
    fn join_text(
        this: &Rc<PrimitiveInstance<Self>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<TextInput> {
        if this.text.borrow().is_none() {
            let input = this
                .context
                .options()
                .native_editor
                .clone()
                .unwrap_or_else(|| cx.new(|cx| TextInput::new("", window, cx).bare()));
            // Combobox supplies its own editor to filter on marked text. A
            // standalone field only reports the committed input.
            let live_composition = this.context.options().native_editor.is_some();
            this.observed_edit.set(input.read(cx).edit_revision());
            let api = Rc::downgrade(this);
            let changes = window.observe(&input, cx, move |input, window, cx| {
                let Some(api) = api.upgrade() else {
                    return;
                };
                let editor = input.read(cx);
                api.observed_edit.set(editor.edit_revision());
                if editor.has_preview() || (editor.is_composing() && !live_composition) {
                    return;
                }
                let text = SharedString::from(editor.value().to_owned());
                if text != api.value.get() {
                    api.request(text, editor_interaction(editor.user_edit()), window, cx);
                }
            });
            this.text.replace(Some((input, changes)));
        }
        let input = this.text().expect("made above");
        let options = this.context.options();
        let value = this.value.get();
        let editable = this.editable();
        let disabled = this.is_disabled();
        let label = options.field.label.clone().unwrap_or_default();
        let described = described(
            disabled,
            options.props.read_only,
            options.props.required,
            &options.field,
        );
        input.update(cx, |input, cx| {
            // GPUI can draw between key-down and key-up, before the editor
            // observer delivers the edit to the value channel.
            if this.observed_edit.get() == input.edit_revision()
                && !input.is_composing()
                && input.committed_value() != value.as_ref()
                && !(input.has_preview() && input.value() == value.as_ref())
            {
                input.set_controlled_value(Some(value.as_ref()), cx);
                input.set_controlled_value(None, cx);
            }
            input.form = Some(crate::text::FormSubmission(this.form.borrow().clone()));
            input.set_placeholder(options.placeholder.clone().unwrap_or_default(), cx);
            input.set_disabled(disabled, cx);
            input.set_read_only(!editable && !disabled, cx);
            input.set_required(options.props.required, cx);
            input.set_history_enabled(matches!(
                options.r#type,
                InputType::Text | InputType::Search | InputType::Url | InputType::Tel
            ));
            input.set_label(label, cx);
            input.set_described(described, cx);
        });
        input
    }

    /// Requests an empty value.
    pub fn clear(&self, options: InputChangeOptions, window: &mut Window, cx: &mut App) -> bool {
        self.set_value(SharedString::default(), options, window, cx)
    }

    /// Moves focus to the native field.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(text) = self.text() {
            let focus = text.read(cx).focus().clone();
            focus.focus(window, cx);
        }
    }
}

// GPUI has no `aria-required`, `-invalid` or `-describedby`, so the
// description says them, then the field's own.
pub(crate) fn described(
    disabled: bool,
    read_only: bool,
    required: bool,
    field: &FieldProps,
) -> Option<SharedString> {
    let flags = [
        disabled.then_some("Unavailable"),
        (read_only && !disabled).then_some("Read only"),
        required.then_some("Required"),
        field.invalid.then_some("Invalid"),
        field.description.as_deref(),
    ];
    let said: Vec<&str> = flags.into_iter().flatten().collect();
    Some(said.join(". ").into())
}

impl Control for PrimitiveInstance<InputApi> {
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context().parts().all("root").into_iter().next()
    }

    fn kind(&self) -> ControlKind {
        ControlKind::Text
    }

    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn required(&self) -> bool {
        self.context.options().props.required
    }

    // A read-only field doesn't validate, as a native one.
    fn validates(&self) -> bool {
        self.editable()
    }

    fn validity(&self) -> Validity {
        let options = self.context.options();
        let value = self.value.get();
        if value.is_empty() {
            return if options.props.required {
                Validity::missing(Missing::Text)
            } else {
                Validity::default()
            };
        }
        match type_mismatch(options.r#type, &value) {
            Some(message) => Validity {
                flags: vec![ValidityKey::TypeMismatch],
                message: message.into(),
            },
            None => Validity::default(),
        }
    }

    fn entries(&self, data: &mut FormData) {
        let options = self.context.options();
        if let Some(name) = options.name.clone().or_else(|| options.field.name.clone()) {
            data.append(name, self.value.get());
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.text()
            .is_some_and(|text| text.read(cx).focus().is_focused(window))
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.context.parts().get("root", "")?.bounds()
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let initial = self.context.store().get().initial;
        self.request(
            initial.clone(),
            how(InputValueChangeReason::Reset, None),
            window,
            cx,
        );
        // An unchanged default can be a recalled entry. Only discard the
        // draft if the reset actually left the editor at its default.
        if options.value.is_none()
            && self.get_value() == initial
            && let Some(editor) = self.text()
        {
            editor.update(cx, |editor, _| editor.reset_recall());
        }
    }
}

type Part = PartContext<InputApi, ()>;

/// The part behind [`Input`].
#[derive(Debug)]
pub struct InputPart;

impl PartSpec for InputPart {
    type Primitive = InputApi;
    type Props = ();
    type State = InputState;

    fn provide(part: &Part) -> Scope {
        FieldSurroundings::register(&part.around, &part.handle);
        part.around.clone()
    }

    fn slot() -> SlotDefinition<InputApi, (), InputState> {
        SlotDefinition::new("root", |_, part: &Part| part.instance.input_state()).on_key_down(
            |part, event, window, cx| {
                let stroke = &event.keystroke;
                // Enter submits the form the field is in.
                if stroke.key == "enter"
                    && !stroke.modifiers.modified()
                    && !event.is_held
                    && !window.default_prevented()
                {
                    let form = part.instance.form.borrow().upgrade();
                    if let Some(form) = form {
                        window.prevent_default();
                        // GPUI Web cancels the DOM keydown only when propagation
                        // stops. Otherwise beforeinput dispatches a second Enter.
                        #[cfg(target_family = "wasm")]
                        cx.stop_propagation();
                        form.submit_implicitly(window, cx);
                    }
                }
            },
        )
    }

    fn children(part: &Part, _: &InputState) -> Option<AnyElement> {
        part.instance.text().map(IntoElement::into_any_element)
    }
}

impl RootPart for InputPart {
    fn rendered(
        input: &Rc<PrimitiveInstance<InputApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = input.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let mut props = around.props();
        if let Some(label) = scope.find::<crate::parts::RootLabel>() {
            props.label = Some(label.0.clone());
        }
        if props != options.field {
            let mut next = (*options).clone();
            next.field = props;
            input.set_options(next);
        }
        let form = if options.embedded {
            None
        } else {
            around.form()
        };
        input
            .form
            .replace(form.as_ref().map_or_else(Weak::new, Rc::downgrade));
        if !options.embedded {
            around.join(input.clone());
        }
        if let Some(group) = scope.find::<PrimitiveInstance<InputGroupApi>>() {
            group.input.replace(Rc::downgrade(input));
        }
        InputApi::join_text(input, window, cx);
    }
}

/// A one-line text field.
pub type Input = Root<InputPart>;

impl Input {
    pub(crate) fn native_editor(self, editor: Entity<TextInput>) -> Self {
        self.set(|options| options.native_editor = Some(editor))
    }

    pub(crate) fn embedded(self) -> Self {
        self.set(|options| options.embedded = true)
    }

    /// Enables primitive diagnostics.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }

    /// Makes an input.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(InputOptions::default())
    }

    /// The value. Pass it to control the field.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        let value = value.into();
        self.set(|options| options.value = Some(value))
    }

    /// The value at first, when uncontrolled. A form reset returns to it.
    #[doc(alias = "defaultValue")]
    #[must_use]
    pub fn default_value(self, value: impl Into<SharedString>) -> Self {
        let value = value.into();
        self.set(|options| options.default_value = Some(value))
    }

    /// Runs when typing, a clear press, a form reset or a controller wants to
    /// change the value. The details say why, and `cancel` stops it.
    #[doc(alias = "onValueChange")]
    #[must_use]
    pub fn on_value_change(
        self,
        change: impl Fn(&SharedString, &mut InputDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(change)))
    }

    /// Reads and writes the field from outside.
    #[must_use]
    pub fn controller(self, controller: &InputController) -> Self {
        let controller = controller.clone();
        self.set(|options| options.controller = Some(controller))
    }

    /// Disables the field.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|options| options.props.disabled = disabled)
    }

    /// Makes the field read-only.
    #[doc(alias = "readOnly")]
    #[must_use]
    pub fn read_only(self, read_only: bool) -> Self {
        self.set(|options| options.props.read_only = read_only)
    }

    /// Blocks its form's submission while it's empty.
    #[must_use]
    pub fn required(self, required: bool) -> Self {
        self.set(|options| options.props.required = required)
    }

    /// The name it submits under. Without one, a field's name.
    #[must_use]
    pub fn name(self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        self.set(|options| options.name = Some(name))
    }

    /// The [`Form`](crate::form::Form) it belongs to, by its id, when it is outside it.
    #[must_use]
    pub fn form(self, form: impl Into<SharedString>) -> Self {
        let form = form.into();
        self.set(|options| options.form = Some(form))
    }

    /// What shows while it's empty.
    #[must_use]
    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        let placeholder = placeholder.into();
        self.set(|options| options.placeholder = Some(placeholder))
    }

    /// The kind of value, such as `username`, for autofill. GPUI has no
    /// autofill, so it is kept and not used.
    #[must_use]
    pub fn auto_complete(self, auto_complete: impl Into<SharedString>) -> Self {
        let auto_complete = auto_complete.into();
        self.set(|options| options.auto_complete = Some(auto_complete))
    }

    /// What kind of text it takes, which its validation checks. Upstream
    /// calls it `type`, a Rust keyword.
    #[must_use]
    pub fn r#type(self, kind: InputType) -> Self {
        self.set(|options| options.r#type = kind)
    }
}

/// Reads and writes an input from outside it.
#[derive(Debug, Clone, Default)]
pub struct InputController(Controller<InputApi>, TextRequests);

impl InputController {
    /// Makes a controller to pass to [`Input::controller`].
    #[must_use]
    pub fn new() -> Self {
        Self(create_controller(), Default::default())
    }

    /// The current value.
    #[doc(alias = "getValue")]
    #[must_use]
    pub fn get_value(&self) -> SharedString {
        self.0
            .instance()
            .map(|input| input.get_value())
            .unwrap_or_default()
    }

    /// Sets the value as if the user typed it. Returns false when the change
    /// was canceled or nothing changed.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        options: InputChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|input| input.set_value(value, options, window, cx))
    }

    /// Empties the field, as if the user deleted the text.
    pub fn clear(&self, options: InputChangeOptions, window: &mut Window, cx: &mut App) -> bool {
        self.set_value("", options, window, cx)
    }

    pub(crate) fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.0
            .instance()
            .is_some_and(|input| input.is_focused(window, cx))
    }

    /// The mounted GPUI editor, for native selection, focus and IME operations.
    /// Resolve it again after the input is remounted.
    #[must_use]
    pub fn editor(&self) -> Option<Entity<TextInput>> {
        self.0.instance().and_then(|input| input.text())
    }

    /// Moves focus to the field.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(input) = self.0.instance() {
            input.focus(window, cx);
        }
    }
}

// ---- The group ----

/// What an input group and its clear button show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputGroupState {
    /// Whether the field in the group holds any text.
    pub filled: bool,
    /// Whether the field in the group is disabled.
    pub disabled: bool,
    /// Whether the field in the group is read-only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
}

/// The input group's API.
#[derive(Debug)]
pub struct InputGroupApi {
    context: PrimitiveContext<Self>,
    surroundings: Rc<FieldSurroundings>,
    input: RefCell<Weak<PrimitiveInstance<InputApi>>>,
}

/// Core definition of [`InputGroup`].
pub type InputGroupPrimitive = InputGroupApi;
impl InputGroupApi {
    /// Declared option types.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(GroupPart::slot())
            .slot(ClearPart::slot())
    }
}
impl Primitive for InputGroupApi {
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }

    const NAME: &'static str = "input";
    type Options = InputGroupOptions;
    type State = ();
    type Key = ();

    fn state(_: &InputGroupOptions) {}

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            surroundings: Rc::default(),
            input: RefCell::default(),
        }
    }
}

impl InputGroupApi {
    /// The mounted control.
    #[must_use]
    pub fn control(&self) -> Option<Rc<PrimitiveInstance<InputApi>>> {
        self.input.borrow().upgrade()
    }

    fn group_state(&self) -> InputGroupState {
        self.control()
            .map_or_else(InputGroupState::default, |input| {
                let state = input.input_state();
                InputGroupState {
                    filled: state.filled,
                    disabled: state.disabled,
                    read_only: state.read_only,
                }
            })
    }

    // Empties the field the way typing would, then returns focus to it.
    /// Empties the field and restores its focus.
    pub fn clear(&self, event: Option<InputEvent>, window: &mut Window, cx: &mut App) {
        let state = self.group_state();
        if let Some(input) = self.control()
            && !state.disabled
            && !state.read_only
        {
            input.clear(
                InputChangeOptions {
                    reason: Some(InputValueChangeReason::ClearPress),
                    event,
                },
                window,
                cx,
            );
            input.focus(window, cx);
        }
    }
}

type GroupContext<Props> = PartContext<InputGroupApi, Props>;

/// The part behind [`InputGroup`].
#[derive(Debug)]
pub struct GroupPart;

impl PartSpec for GroupPart {
    type Primitive = InputGroupApi;
    type Props = ();
    type State = InputGroupState;

    fn provide(part: &GroupContext<()>) -> Scope {
        part.around.clone().with(part.instance.surroundings.clone())
    }

    fn slot() -> SlotDefinition<InputGroupApi, (), InputGroupState> {
        SlotDefinition::new("group", |_, part: &GroupContext<()>| {
            part.instance.group_state()
        })
        // Presses on the group's own text and icons focus the field, like a label would.
        .press(|part, press, window, cx| {
            let Some(input) = part.instance.control() else {
                return;
            };
            if part.instance.surroundings.pressed(&press) && !input.is_disabled() {
                input.focus(window, cx);
            }
        })
        // Escape empties a filled field that has a clear button, like a
        // native search field.
        .on_key_down(|part, event, window, cx| {
            let state = part.instance.group_state();
            if event.keystroke.key == "escape"
                && !window.default_prevented()
                && part.instance.context.parts().get("clear", "").is_some()
                && state.filled
                && !state.disabled
                && !state.read_only
            {
                window.prevent_default();
                let event = InputEvent::Key(event.clone());
                part.instance.clear(Some(event), window, cx);
            }
        })
    }
}

impl RootPart for GroupPart {}

/// Puts text and icons around an [`Input`]. A press on them focuses it.
pub type InputGroup = Root<GroupPart>;

impl InputGroup {
    /// Enables primitive diagnostics.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }

    /// Makes a group.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(InputGroupOptions::default())
    }
}

/// The part behind [`InputGroupClear`].
#[derive(Debug)]
pub struct ClearPart;

impl PartSpec for ClearPart {
    type Primitive = InputGroupApi;
    type Props = ();
    type State = InputGroupState;

    fn slot() -> SlotDefinition<InputGroupApi, (), InputGroupState> {
        SlotDefinition::new("clear", |_, part: &GroupContext<()>| {
            part.instance.group_state()
        })
        .role(gpui::accesskit::Role::Button)
        .press_after_touch_focus()
        .focusable(|_, _| crate::kernel::Focusable::Tab)
        .present(|_, part| {
            let state = part.instance.group_state();
            state.filled && !state.disabled && !state.read_only
        })
        .attrs(|_, _| Attrs::default())
        .press(|part, press, window, cx| {
            let event = press.event.cloned().map(InputEvent::Click);
            part.instance.clear(event, window, cx);
        })
    }
}

/// A button that empties the field. It shows while the field has text it can clear.
pub type InputGroupClear = PartElement<ClearPart>;

impl InputGroupClear {
    /// Makes a clear button.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// Creates an external input controller.
#[must_use]
#[doc(alias = "createInputController")]
pub fn create_input_controller() -> InputController {
    InputController::new()
}
/// Native properties of the input root.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputProps {
    /// Disables interaction.
    pub disabled: bool,
    /// Prevents editing.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Requires a nonempty value.
    pub required: bool,
}

/// Options for the group surrounding an input.
#[derive(Debug, Default, Clone)]
pub struct InputGroupOptions {
    /// Enable diagnostics.
    pub debug: bool,
}
/// State shown by the clear button.
pub type InputGroupClearState = InputGroupState;

mod agent;
pub mod editor;
pub use agent::TextAgentBinding;
pub(crate) use agent::TextRequests;

mod textarea;
pub use textarea::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "input")))]
mod tests;
