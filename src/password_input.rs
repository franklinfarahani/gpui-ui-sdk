#![doc(alias = "password-input")]
//! Upstream `components/password-input/password-input.ts`.
//! Compose `PasswordInput::new().child(PasswordInputControl::new())` with a toggle.
//! The native editor retains selection and IME state across visibility changes.
//! Window visibility replaces page hide. GPUI has no browser autofill service.
use crate::{
    field::{Around, FieldProps},
    form::FormApi,
    foundation::forms::{Control, ControlKind, FormData, Missing, Validity},
    input::{InputChangeOptions, input_interaction},
    kernel::{
        Attrs, Cause, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance,
        PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, create_change, create_controller,
    },
    parts::{FieldSurroundings, PartElement, PartSpec, Root, RootPart},
    text::PasswordEditor,
};
use gpui::{
    AnyElement, App, AppContext, Entity, IntoElement, SharedString, Subscription, Window,
    accesskit::{Role, Toggled},
};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// What initiated a password visibility change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordInputVisibleChangeReason {
    /// The user activated the visibility toggle.
    #[doc(alias = "toggle-press")]
    TogglePress,
    /// A form requested masking before submission.
    #[doc(alias = "form-submit")]
    FormSubmit,
    /// A form requested masking while resetting.
    #[doc(alias = "reset")]
    Reset,
    /// The native window was hidden.
    #[doc(alias = "page-hide")]
    PageHide,
    /// Visibility was set programmatically.
    #[doc(alias = "imperative")]
    Imperative,
}

pub use crate::forms::InputValueChangeReason;

type VisibleReason = PasswordInputVisibleChangeReason;
type Listener<T, R> = Rc<dyn Fn(&T, &mut ChangeDetails<R, InputEvent>, &mut Window, &mut App)>;

/// Options for the password field and its reveal button.
#[derive(Default, Clone)]
pub struct PasswordInputOptions {
    /// Controlled text.
    pub value: Option<SharedString>,
    /// Initial text.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Receives and may cancel text changes.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Listener<SharedString, InputValueChangeReason>>,
    /// Controlled visibility.
    pub visible: Option<bool>,
    /// Initial visibility.
    #[doc(alias = "defaultVisible")]
    pub default_visible: bool,
    /// Receives and may cancel visibility changes.
    #[doc(alias = "onVisibleChange")]
    pub on_visible_change: Option<Listener<bool, VisibleReason>>,
    /// Password manager hint.
    #[doc(alias = "autoComplete")]
    pub auto_complete: Option<SharedString>,
    /// Field name.
    pub name: Option<SharedString>,
    /// Named form.
    pub form: Option<SharedString>,
    /// Blocks empty submissions.
    pub required: bool,
    /// Prevents edits and toggles.
    pub disabled: bool,
    /// Prevents edits but allows toggles.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// External handle.
    pub controller: Option<PasswordInputController>,
    /// Enables diagnostics.
    pub debug: bool,
}

macro_rules! redacted {
    ($($name:ident),*)=>{$(
        impl std::fmt::Debug for $name {
            fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }
    )*}
}
redacted!(PasswordInputOptions, PasswordInputStore, PasswordInputApi);
/// State shared by all password parts. The secret is never part of render state.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PasswordInputState {
    /// Text is shown.
    pub visible: bool,
    /// The focused field reports Caps Lock.
    #[doc(alias = "capsLock")]
    pub caps_lock: bool,
    /// The password is nonempty.
    pub filled: bool,
    /// The field or a parent disables interaction.
    pub disabled: bool,
    /// The field allows reading only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// The form requires a value.
    pub required: bool,
}
/// State of the native editor.
pub type PasswordInputControlState = PasswordInputState;
/// State of the visibility button.
pub type PasswordInputToggleState = PasswordInputState;

/// Internal state of the password primitive.
#[derive(Clone, PartialEq)]
pub struct PasswordInputStore {
    value: SharedString,
    initial: SharedString,
    visible: bool,
    caps_lock: bool,
}
/// The primitive's value and visibility operations.
pub struct PasswordInputApi {
    context: PrimitiveContext<Self>,
    surroundings: Rc<FieldSurroundings>,
    value: Change<PasswordInputStore, &'static str, SharedString>,
    visible: Change<PasswordInputStore, &'static str, bool>,
    field: RefCell<FieldProps>,
    editor: RefCell<Option<Entity<PasswordEditor>>>,
    listeners: RefCell<Vec<Subscription>>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
}
/// Definition of the password primitive.
pub type PasswordInputPrimitive = PasswordInputApi;
type Part = PartContext<PasswordInputApi, ()>;
type Slot = SlotDefinition<PasswordInputApi, (), PasswordInputState>;
impl Primitive for PasswordInputApi {
    const NAME: &'static str = "password-input";
    const LIVE: &'static [&'static str] = &["value"];
    type State = PasswordInputStore;
    type Options = PasswordInputOptions;
    type Key = &'static str;
    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &Self::Options) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
        visit("visible", o.visible.is_some(), o.default_visible);
    }

    fn state(o: &Self::Options) -> Self::State {
        let value = o
            .value
            .clone()
            .or_else(|| o.default_value.clone())
            .unwrap_or_default();
        PasswordInputStore {
            initial: value.clone(),
            value,
            visible: o.visible.unwrap_or(o.default_visible),
            caps_lock: false,
        }
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        let value = create_change(c.store().clone(), "value", |s| &s.value, |s, v| s.value = v);
        let visible = create_change(
            c.store().clone(),
            "visible",
            |s| &s.visible,
            |s, v| s.visible = v,
        );
        value.sync(c.options().value.clone());
        visible.sync(c.options().visible);
        Self {
            context: c.clone(),
            surroundings: Rc::default(),
            value,
            visible,
            field: Default::default(),
            editor: Default::default(),
            listeners: Default::default(),
            form: Default::default(),
        }
    }
    fn sync(&self, _: &Self::Options, c: &PrimitiveContext<Self>) {
        self.value.sync(c.options().value.clone());
        self.visible.sync(c.options().visible);
    }
}
impl PasswordInputApi {
    /// Option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        use PropKind::*;
        PropSchema::default()
            .with("value", String)
            .with("defaultValue", String)
            .with("onValueChange", Callback)
            .with("visible", Boolean)
            .with("defaultVisible", Boolean)
            .with("onVisibleChange", Callback)
            .with("autoComplete", String)
            .with("name", String)
            .with("form", String)
            .with("required", Boolean)
            .with("disabled", Boolean)
            .with("readOnly", Boolean)
            .with("controller", Value)
    }
    /// Root, control and toggle.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(ControlPart::slot())
            .slot(TogglePart::slot())
    }
    fn public(s: &PasswordInputStore, p: &Part) -> PasswordInputState {
        let o = p.instance.options();
        PasswordInputState {
            visible: s.visible,
            filled: !s.value.is_empty(),
            caps_lock: s.caps_lock,
            disabled: p.instance.disabled(),
            read_only: o.read_only,
            required: o.required,
        }
    }
    fn update_caps_lock(&self, caps_lock: bool, cx: &mut App) {
        if self
            .context
            .store()
            .update(vec!["capsLock"], false, |state| {
                state.caps_lock = caps_lock;
            })
        {
            self.context.notify(cx);
        }
    }

    /// Current password.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.value.get()
    }
    /// Whether the secret is visible.
    #[must_use]
    #[doc(alias = "isVisible")]
    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }
    /// Proposes a new value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        options: InputChangeOptions,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.request(value.into(), input_interaction(options), w, cx)
    }

    fn request(
        &self,
        value: SharedString,
        interaction: EventDetails<InputValueChangeReason, InputEvent>,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        let callback = self.context.options().on_value_change.clone();
        let (reason, source) = (interaction.reason, interaction.source);
        let changed = self.value.request(value, interaction, |v, d| {
            if let Some(f) = callback {
                f(v, d, w, cx)
            }
        });
        if changed && let Some(controller) = &self.context.options().controller {
            controller
                .1
                .report(&controller.0, self, None, reason.into(), source, cx);
        }
        self.context.notify(cx);
        changed
    }
    /// Clears the password.
    pub fn clear(&self, options: InputChangeOptions, w: &mut Window, cx: &mut App) -> bool {
        self.set_value("", options, w, cx)
    }
    /// Proposes showing or hiding the password.
    #[doc(alias = "setVisible")]
    pub fn set_visible(
        &self,
        next: bool,
        options: ChangeOptions<VisibleReason>,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        let reason = options.reason.unwrap_or(VisibleReason::Imperative);
        let change = match reason {
            VisibleReason::TogglePress => ChangeReason::TogglePress,
            VisibleReason::FormSubmit => ChangeReason::FormSubmit,
            VisibleReason::Reset => ChangeReason::Reset,
            VisibleReason::PageHide => ChangeReason::PageHide,
            VisibleReason::Imperative => ChangeReason::Imperative,
        };
        let source = change.source(
            options.event.as_ref().map(InputEvent::source),
            Cause::current(),
        );
        let callback = self.context.options().on_visible_change.clone();
        let changed = self.visible.request(
            next,
            EventDetails {
                reason,
                source,
                event: options.event,
            },
            |v, d| {
                if let Some(f) = callback {
                    f(v, d, w, cx)
                }
            },
        );
        self.context.notify(cx);
        changed
    }
    /// Inverts the current visibility.
    #[doc(alias = "toggleVisible")]
    pub fn toggle_visible(
        &self,
        options: ChangeOptions<VisibleReason>,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_visible(!self.is_visible(), options, w, cx)
    }
    /// Focuses the editor.
    pub fn focus(&self, w: &mut Window, cx: &mut App) {
        if !self.context.options().disabled
            && !self.field.borrow().disabled
            && let Some(editor) = self.editor.borrow().as_ref()
        {
            editor.read(cx).focus().clone().focus(w, cx);
        }
    }
    fn hide(&self, reason: VisibleReason, w: &mut Window, cx: &mut App) {
        if !self.is_visible() {
            return;
        }
        if let Some(editor) = self.editor.borrow().as_ref() {
            editor.update(cx, |e, c| e.set_revealed(false, c));
        }
        self.set_visible(
            false,
            ChangeOptions {
                reason: Some(reason),
                event: None,
            },
            w,
            cx,
        );
    }
}
impl Control for PrimitiveInstance<PasswordInputApi> {
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context().parts().get("control", "")
    }
    fn disabled(&self) -> bool {
        self.options().disabled || self.field.borrow().disabled
    }
    fn kind(&self) -> ControlKind {
        ControlKind::Text
    }
    fn required(&self) -> bool {
        self.options().required
    }
    fn validates(&self) -> bool {
        !self.disabled() && !self.options().read_only
    }
    fn validity(&self) -> Validity {
        if self.required() && self.get_value().is_empty() {
            Validity::missing(Missing::Text)
        } else {
            Default::default()
        }
    }
    fn focus(&self, w: &mut Window, cx: &mut App) {
        self.api().focus(w, cx)
    }
    fn is_focused(&self, w: &Window, cx: &App) -> bool {
        self.editor
            .borrow()
            .as_ref()
            .is_some_and(|e| e.read(cx).focus().is_focused(w))
    }
    fn before_submit(&self, w: &mut Window, cx: &mut App) {
        self.hide(VisibleReason::FormSubmit, w, cx);
    }
    fn entries(&self, data: &mut FormData) {
        if let Some(name) = self
            .options()
            .name
            .clone()
            .or_else(|| self.field.borrow().name.clone())
        {
            data.append(name, self.get_value());
        }
    }
    fn reset(&self, w: &mut Window, cx: &mut App) {
        self.hide(VisibleReason::Reset, w, cx);
        let options = self.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let initial = options
            .default_value
            .clone()
            .unwrap_or_else(|| self.get().initial);
        self.set_value(
            initial,
            ChangeOptions {
                reason: Some(InputValueChangeReason::Reset),
                event: None,
            },
            w,
            cx,
        );
    }
}

impl PartSpec for PasswordInputApi {
    type Primitive = Self;
    type Props = ();
    type State = PasswordInputState;
    fn provide(part: &Part) -> Scope {
        part.around.clone().with(part.instance.surroundings.clone())
    }
    fn slot() -> Slot {
        Slot::new("root", Self::public).press(|p, press, w, cx| {
            if p.instance.surroundings.pressed(&press) && !p.instance.disabled() {
                p.instance.focus(w, cx);
            }
        })
    }
}
impl RootPart for PasswordInputApi {
    fn rendered(api: &Rc<PrimitiveInstance<Self>>, scope: &Scope, w: &mut Window, cx: &mut App) {
        let o = api.options();
        let around = Around::find(scope, o.form.as_ref(), None);
        api.field.replace(around.props());
        api.form
            .replace(around.form().as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join(api.clone());
        if api.editor.borrow().is_none() {
            let editor = cx.new(|cx| PasswordEditor::new("", w, cx).bare());
            let weak = Rc::downgrade(api);
            api.listeners
                .borrow_mut()
                .push(w.observe(&editor, cx, move |editor, w, cx| {
                    if let Some(api) = weak.upgrade()
                        && !editor.read(cx).is_composing()
                    {
                        let value = SharedString::from(editor.read(cx).value().to_owned());
                        if value != api.get_value() {
                            api.request(
                                value,
                                crate::input::editor_interaction(editor.read(cx).user_edit()),
                                w,
                                cx,
                            );
                        }
                    }
                }));
            let weak = Rc::downgrade(api);
            api.listeners
                .borrow_mut()
                .push(w.observe_window_visibility(move |vis, w, cx| {
                    if !vis.is_visible()
                        && let Some(api) = weak.upgrade()
                    {
                        api.hide(VisibleReason::PageHide, w, cx);
                    }
                }));
            let focus = editor.read(cx).focus().clone();
            let weak = Rc::downgrade(api);
            let enter = w.on_focus_in(&focus, cx, move |w, cx| {
                if let Some(api) = weak.upgrade() {
                    api.update_caps_lock(w.capslock().on, cx);
                }
            });
            let weak = Rc::downgrade(api);
            let leave = w.on_focus_out(&focus, cx, move |_, _, cx| {
                if let Some(api) = weak.upgrade() {
                    api.update_caps_lock(false, cx);
                }
            });
            api.listeners.borrow_mut().extend([enter, leave]);
            api.editor.replace(Some(editor));
        }
        let caps_lock = api.is_focused(w, cx) && w.capslock().on;
        api.context()
            .store()
            .update(vec!["capsLock"], false, |s| s.caps_lock = caps_lock);
        if let Some(editor) = api.editor.borrow().as_ref() {
            editor.update(cx, |e, c| {
                if !e.is_composing() && e.value() != api.get_value().as_ref() {
                    e.set_controlled_value(Some(&api.get_value()), c);
                    e.set_controlled_value(None, c);
                }
                e.form = Some(crate::text::FormSubmission(api.form.borrow().clone()));
                e.set_revealed(api.is_visible(), c);
                e.set_required(o.required, c);
                e.set_disabled(api.disabled(), c);
                e.set_read_only(o.read_only, c);
                e.set_described(
                    crate::input::described(
                        api.disabled(),
                        o.read_only,
                        o.required,
                        &api.field.borrow(),
                    ),
                    c,
                );
            });
        }
    }
}
/// Native password editor slot.
#[derive(Debug)]
pub struct ControlPart;
impl PartSpec for ControlPart {
    type Primitive = PasswordInputApi;
    type Props = ();
    type State = PasswordInputState;
    fn provide(part: &Part) -> Scope {
        FieldSurroundings::register(&part.around, &part.handle);
        part.around.clone()
    }
    fn place(mount: crate::parts::Mount<Self>, w: &mut Window, cx: &mut App) -> AnyElement {
        use gpui::InteractiveElement as _;
        let part = mount.context();
        if let Some(editor) = part.instance.editor.borrow().as_ref() {
            let label = part
                .handle
                .explicit_label
                .borrow()
                .clone()
                .or_else(|| part.instance.field.borrow().label.clone())
                .unwrap_or_default();
            editor.update(cx, |e, c| e.set_label(label, c));
        }
        let weak = Rc::downgrade(&mount.context().instance);
        mount
            .style(|part| {
                part.on_modifiers_changed(move |event, window, cx| {
                    if let Some(api) = weak.upgrade()
                        && api.is_focused(window, cx)
                    {
                        api.update_caps_lock(event.capslock.on, cx);
                    }
                })
            })
            .build(w, cx)
    }

    fn slot() -> Slot {
        Slot::new("control", PasswordInputApi::public)
            .attrs(|_, part| Attrs {
                disabled: part.instance.disabled(),
                ..Default::default()
            })
            .on_key_down(|p, event, w, cx| {
                if event.keystroke.key == "enter"
                    && !p.instance.disabled()
                    && !p
                        .instance
                        .editor
                        .borrow()
                        .as_ref()
                        .is_some_and(|editor| editor.read(cx).is_composing())
                    && let Some(form) = p.instance.form.borrow().upgrade()
                {
                    form.submit_on_enter(event, w, cx);
                }
            })
    }
    fn children(p: &Part, _: &PasswordInputState) -> Option<AnyElement> {
        p.instance
            .editor
            .borrow()
            .clone()
            .map(IntoElement::into_any_element)
    }
}
/// Visibility button slot.
#[derive(Debug)]
pub struct TogglePart;
impl PartSpec for TogglePart {
    type Primitive = PasswordInputApi;
    type Props = ();
    type State = PasswordInputState;
    fn slot() -> Slot {
        Slot::new("toggle", PasswordInputApi::public)
            .role(Role::Button)
            .focusable(|_, p| {
                if p.instance.disabled() {
                    Focusable::No
                } else {
                    Focusable::Tab
                }
            })
            .attrs(|s, part| Attrs {
                disabled: part.instance.disabled(),
                toggled: Some(if s.visible {
                    Toggled::True
                } else {
                    Toggled::False
                }),
                ..Default::default()
            })
            .on_mouse_down(|part, _, w, cx| {
                // GPUI sends both halves of a tap together. Keep focus on
                // the editor and recognize the release despite this veto.
                if w.last_input_was_touch() && !part.instance.disabled() {
                    part.instance.focus(w, cx);
                }
                w.prevent_default();
            })
            .press_after_touch_down(|part, w, cx| part.instance.is_focused(w, cx))
            .press(|p, press, w, cx| {
                if p.instance.disabled() {
                    return;
                }
                let pointer = matches!(
                    press.event,
                    Some(gpui::ClickEvent::Mouse(_) | gpui::ClickEvent::Touch(_))
                );
                p.instance.toggle_visible(
                    ChangeOptions {
                        reason: Some(VisibleReason::TogglePress),
                        event: press.event.cloned().map(InputEvent::Click),
                    },
                    w,
                    cx,
                );
                if pointer && !p.instance.is_focused(w, cx) {
                    p.instance.focus(w, cx);
                }
            })
    }
}
/// Password root.
pub type PasswordInput = Root<PasswordInputApi>;
/// Input that holds the secret.
pub type PasswordInputControl = PartElement<ControlPart>;
/// Button that changes visibility without moving the caret.
pub type PasswordInputToggle = PartElement<TogglePart>;
impl PasswordInput {
    /// Names this control for form submission.
    #[must_use]
    pub fn name(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.name = Some(value.into()))
    }
    /// Associates this control with a form by id.
    #[must_use]
    pub fn form(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.form = Some(value.into()))
    }
    /// Sets a controlled password.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.value = Some(value.into()))
    }
    /// Sets the initial password.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.default_value = Some(value.into()))
    }
    /// Supplies an autofill hint to the host.
    #[must_use]
    #[doc(alias = "autoComplete")]
    pub fn auto_complete(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.auto_complete = Some(value.into()))
    }
    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, value: bool) -> Self {
        self.set(|o| o.debug = value)
    }
    /// Disables the control.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|o| o.disabled = value)
    }
    /// Requires a value for submission.
    #[must_use]
    pub fn required(self, value: bool) -> Self {
        self.set(|o| o.required = value)
    }
    /// Prevents edits while preserving focus and selection.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(self, value: bool) -> Self {
        self.set(|o| o.read_only = value)
    }
    /// Sets controlled password visibility.
    #[must_use]
    pub fn visible(self, value: bool) -> Self {
        self.set(|o| o.visible = Some(value))
    }
    /// Sets initial password visibility.
    #[must_use]
    #[doc(alias = "defaultVisible")]
    pub fn default_visible(self, value: bool) -> Self {
        self.set(|o| o.default_visible = value)
    }
    /// Observes or cancels a proposed change.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        listener: impl Fn(
            &SharedString,
            &mut ChangeDetails<InputValueChangeReason, InputEvent>,
            &mut Window,
            &mut App,
        ) + 'static,
    ) -> Self {
        self.set(|o| o.on_value_change = Some(Rc::new(listener)))
    }
    /// Observes or cancels a proposed change.
    #[must_use]
    #[doc(alias = "onVisibleChange")]
    pub fn on_visible_change(
        self,
        listener: impl Fn(
            &bool,
            &mut ChangeDetails<PasswordInputVisibleChangeReason, InputEvent>,
            &mut Window,
            &mut App,
        ) + 'static,
    ) -> Self {
        self.set(|o| o.on_visible_change = Some(Rc::new(listener)))
    }
    /// Starts with a masked, empty field.
    #[track_caller]
    #[must_use]
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
    /// Applies the primitive's options.
    #[must_use]
    pub fn with_options(self, o: PasswordInputOptions) -> Self {
        self.set(|current| *current = o)
    }
    /// Connects an external handle.
    #[must_use]
    pub fn controller(self, c: &PasswordInputController) -> Self {
        self.set(|o| o.controller = Some(c.clone()))
    }
}
impl PasswordInputControl {
    /// Renders the native field.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "a part needs its root")]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
impl PasswordInputToggle {
    /// Renders the visibility toggle.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "a part needs its root")]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
/// Handle for reading and changing a mounted password field.
#[derive(Debug, Clone, Default)]
pub struct PasswordInputController(
    Controller<PasswordInputApi>,
    pub(crate) crate::input::TextRequests,
);
/// Creates an external password handle.
#[must_use]
#[doc(alias = "createPasswordInputController")]
pub fn create_password_input_controller() -> PasswordInputController {
    PasswordInputController(create_controller(), Default::default())
}
impl PasswordInputController {
    pub(crate) fn agent_state(&self) -> Option<crate::input::InputState> {
        let api = self.0.instance()?;
        let options = api.options();
        Some(crate::input::InputState {
            filled: !api.get_value().is_empty(),
            disabled: api.disabled(),
            read_only: options.read_only,
            required: options.required,
        })
    }

    /// Current value, empty before attachment.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.0.instance().map(|a| a.get_value()).unwrap_or_default()
    }
    /// Whether the secret is shown.
    #[must_use]
    #[doc(alias = "isVisible")]
    pub fn is_visible(&self) -> bool {
        self.0.instance().is_some_and(|a| a.is_visible())
    }
    /// Sets the password.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        v: impl Into<SharedString>,
        o: InputChangeOptions,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|a| a.set_value(v, o, w, cx))
    }
    /// Clears the password.
    ///
    /// Visibility reasons belong to the visibility channel.
    ///
    /// ```compile_fail
    /// # use gpui::{App, Window};
    /// # use gpui_ui_sdk::{kernel::ChangeOptions, password_input::{PasswordInputController, PasswordInputVisibleChangeReason}};
    /// # fn clear(controller: &PasswordInputController, window: &mut Window, cx: &mut App) {
    /// controller.clear(ChangeOptions {
    ///     reason: Some(PasswordInputVisibleChangeReason::TogglePress),
    ///     event: None,
    /// }, window, cx);
    /// # }
    /// ```
    pub fn clear(&self, options: InputChangeOptions, w: &mut Window, cx: &mut App) -> bool {
        self.set_value("", options, w, cx)
    }
    /// Sets the visibility.
    #[doc(alias = "setVisible")]
    pub fn set_visible(
        &self,
        v: bool,
        o: ChangeOptions<VisibleReason>,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|a| a.set_visible(v, o, w, cx))
    }
    /// Toggles the visibility.
    #[doc(alias = "toggleVisible")]
    pub fn toggle_visible(
        &self,
        o: ChangeOptions<VisibleReason>,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|a| a.toggle_visible(o, w, cx))
    }
    /// Moves focus into the control.
    pub fn focus(&self, w: &mut Window, cx: &mut App) {
        if let Some(a) = self.0.instance() {
            a.focus(w, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "password_input")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, div, prelude::*};

    #[gpui::test]
    fn password_control_and_toggle_stop_responding_when_disabled(cx: &mut TestAppContext) {
        use crate::field::FieldSet;
        use gpui::{Modifiers, px};

        #[derive(Default)]
        struct Host {
            password: PasswordInputController,
            disabled: bool,
            fieldset_disabled: bool,
            changes: Rc<RefCell<Vec<&'static str>>>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let disabled = self.disabled || self.fieldset_disabled;
                let values = self.changes.clone();
                let visibility = self.changes.clone();
                FieldSet::new().disabled(self.fieldset_disabled).child(
                    PasswordInput::new()
                        .flex()
                        .flex_col()
                        .controller(&self.password)
                        .disabled(self.disabled)
                        .on_value_change(move |_, _, _, _| values.borrow_mut().push("value"))
                        .on_visible_change(move |_, _, _, _| {
                            visibility.borrow_mut().push("visibility")
                        })
                        .child(PasswordInputControl::new().w(px(120.)).h(px(28.)).render(
                            move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled, "control");
                                assert_eq!(props.attrs_mut().disabled, disabled);
                                props.apply(gpui::div().w(px(120.)).h(px(28.)))
                            },
                        ))
                        .child(PasswordInputToggle::new().size(px(28.)).with_state(
                            move |part, state| {
                                assert_eq!(state.disabled, disabled, "toggle");
                                part.child("Show")
                            },
                        )),
                )
            }
        }

        let mut page = crate::testing::mount(cx, |_, _| Host {
            disabled: true,
            ..Host::default()
        });
        let root = page.root().clone();
        let (password, changes) =
            page.read(|host, _, _| (host.password.clone(), host.changes.clone()));
        page.context().update(|window, _| window.activate_window());
        for (disabled, fieldset_disabled) in [(true, false), (false, true)] {
            root.update(page.context(), |host, cx| {
                host.disabled = disabled;
                host.fieldset_disabled = fieldset_disabled;
                cx.notify();
            });
            page.settle();

            page.context()
                .update(|window, cx| password.focus(window, cx));
            assert!(page.read(|_, window, app| window.focused(app).is_none()));
            for selector in ["password-input-control", "password-input-toggle"] {
                let part = page.part(selector).expect(selector);
                page.click(part, Modifiers::default());
                assert!(
                    page.read(|_, window, app| window.focused(app).is_none()),
                    "{selector}"
                );
            }
            page.type_text("x");
            assert!(password.get_value().is_empty());
            assert!(!password.is_visible());
            assert!(changes.borrow().is_empty());
        }

        root.update(page.context(), |host, cx| {
            host.fieldset_disabled = false;
            cx.notify();
        });
        page.settle();
        let control = page.part("password-input-control").unwrap();
        page.click(control, Modifiers::default());
        page.type_text("x");
        assert_eq!(password.get_value().as_str(), "x");

        let toggle = page.part("password-input-toggle").unwrap();
        page.click(toggle, Modifiers::default());
        page.settle();
        assert!(password.is_visible());
        page.click(control, Modifiers::default());
        assert!(page.read(|_, window, app| window.focused(app).is_some()));
        root.update(page.context(), |host, cx| {
            host.fieldset_disabled = true;
            cx.notify();
        });
        page.settle();
        assert!(page.read(|_, window, app| window.focused(app).is_none()));
        page.type_text("y");
        assert_eq!(password.get_value().as_str(), "x");
        assert_eq!(changes.borrow().as_slice(), ["value", "visibility"]);
    }

    #[gpui::test]
    fn masked_password_describes_live_field_errors_without_exposing_its_value(
        cx: &mut TestAppContext,
    ) {
        use crate::field::{Field, FieldDescription, FieldError, FieldLabel};

        struct Host(bool);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                Field::new()
                    .invalid(self.0)
                    .child(FieldLabel::new().child("Password"))
                    .child(
                        PasswordInput::new()
                            .default_value("secret")
                            .read_only(!self.0)
                            .required(self.0)
                            .child(PasswordInputControl::new()),
                    )
                    .child(FieldDescription::new().child("Use a passphrase"))
                    .child(
                        FieldError::new()
                            .r#match(self.0)
                            .child("Password is too short"),
                    )
            }
        }
        let mut page = crate::testing::mount(cx, |_, _| Host(true));
        let root = page.root().clone();
        for invalid in [true, false, true] {
            root.update(page.context(), |host, cx| {
                host.0 = invalid;
                cx.notify();
            });
            page.settle();
            let tree = page.accessibility_tree().unwrap();
            let control = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "PasswordInput")
                .unwrap();
            assert_eq!(control["aria"]["label"], "Password");
            assert!(!control.to_string().contains("secret"));
            assert_eq!(
                control["aria"]["description"],
                if invalid {
                    "Required. Invalid. Use a passphrase. Password is too short"
                } else {
                    "Read only. Use a passphrase"
                }
            );
        }
    }

    #[gpui::test]
    fn password_caps_lock_clears_when_the_focused_control_is_removed(cx: &mut TestAppContext) {
        struct Host {
            controller: PasswordInputController,
            show_control: bool,
            other: gpui::FocusHandle,
        }
        impl gpui::Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                div()
                    .child(
                        PasswordInput::new()
                            .controller(&self.controller)
                            .default_visible(true)
                            .children(self.show_control.then(PasswordInputControl::new)),
                    )
                    .child(div().id("other").track_focus(&self.other).tab_stop(true))
            }
        }

        let controller = create_password_input_controller();
        let (host, cx) = cx.add_window_view(|_, cx| Host {
            controller: controller.clone(),
            show_control: true,
            other: cx.focus_handle(),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_capslock_change(true);
        crate::testing::settle(cx);
        assert!(controller.0.instance().unwrap().get().caps_lock);

        host.update(cx, |host, cx| {
            host.show_control = false;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            let other = host.read(cx).other.clone();
            other.focus(window, cx);
        });
        crate::testing::settle(cx);
        assert!(!controller.0.instance().unwrap().get().caps_lock);
        assert!(controller.is_visible());
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "password_input")))]
#[path = "password_input/parity_tests.rs"]
mod parity_tests;
