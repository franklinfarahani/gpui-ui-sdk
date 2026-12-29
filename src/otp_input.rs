#![doc(alias = "otp-input")]
//! Upstream `components/otp-input/{otp-input,otp-input-api,otp-input-model}.ts`.
//! Compose `OtpInput::new().child(OtpInputControl::new())` with visual slots.
//! One GPUI editor owns native input and selection. Each slot exposes state for
//! the application to draw. Browser autofill and keyboard hints have no GPUI equivalent.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use crate::{
    editors::{OtpEdit, OtpInput as NativeEditor},
    field::{Around, FieldProps},
    form::FormApi,
    foundation::forms::{Control, ControlKind, FormData, Missing, Validity, ValidityKey},
    inputs::OtpInput as Model,
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeSource, CommitDetails, Controller,
        EventDetails, InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance,
        PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, create_change, create_commit,
        create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, AppContext, Bounds, Entity, Focusable, IntoElement, MouseButton, Pixels,
    SharedString, Subscription, Window,
};

pub use crate::inputs::OtpPattern as OTPInputPattern;

/// The type of a software keyboard requested by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtpInputMode {
    /// Numeric keyboard.
    Numeric,
    /// Text keyboard.
    Text,
    /// Decimal keyboard.
    Decimal,
    /// Telephone keyboard.
    Tel,
    /// No software keyboard.
    None,
}

/// Alignment of the input's native text surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OtpInputTextAlign {
    /// Align with the reading direction.
    #[default]
    Start,
    /// Center text.
    Center,
    /// Align at the end of the reading direction.
    End,
}

/// Why the code changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OTPInputValueChangeReason {
    /// Programmatic write.
    #[doc(alias = "imperative")]
    Imperative,
    /// Native input or deletion.
    #[doc(alias = "input-change")]
    InputChange,
    /// Pasted code.
    #[doc(alias = "paste")]
    Paste,
    /// History redo.
    #[doc(alias = "redo")]
    Redo,
    /// Form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Restored value.
    #[doc(alias = "restore")]
    Restore,
    /// History undo.
    #[doc(alias = "undo")]
    Undo,
}

impl OTPInputValueChangeReason {
    fn from_native_edit(edit: OtpEdit) -> Self {
        match edit {
            OtpEdit::Input | OtpEdit::Cut => Self::InputChange,
            OtpEdit::Paste => Self::Paste,
            OtpEdit::SetValue => Self::Imperative,
            #[cfg(all(test, any(not(sdk_focus), sdk_focus = "editors")))]
            OtpEdit::Reset => Self::Reset,
            OtpEdit::Undo => Self::Undo,
            OtpEdit::Redo => Self::Redo,
        }
    }
}

/// Overrides for the reason and event of a code request.
pub type OTPInputChangeOptions = ChangeOptions<OTPInputValueChangeReason>;
type OnChange =
    Rc<dyn Fn(&SharedString, &mut ChangeDetails<OTPInputValueChangeReason, InputEvent>)>;
type OnCommit = Rc<dyn Fn(&SharedString, &CommitDetails<OTPInputValueChangeReason, InputEvent>)>;

/// Options shared by the OTP root and the native control.
#[derive(Clone, Default)]
pub struct OTPInputOptions {
    /// Controlled code.
    pub value: Option<SharedString>,
    /// Initial uncontrolled code.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Cancellable change listener.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<OnChange>,
    /// Runs when an accepted change fills the code.
    #[doc(alias = "onValueCommit")]
    pub on_value_commit: Option<OnCommit>,
    /// Number of slots, defaulting to six.
    #[doc(alias = "maxLength")]
    pub max_length: Option<usize>,
    /// Accepted characters, defaulting to ASCII digits.
    pub pattern: Option<OTPInputPattern>,
    /// Requested software keyboard where supported.
    #[doc(alias = "inputMode")]
    pub input_mode: Option<OtpInputMode>,
    /// Alignment of the text surface where supported.
    #[doc(alias = "textAlign")]
    pub text_align: OtpInputTextAlign,
    /// Autofill hint where supported.
    #[doc(alias = "autoComplete")]
    pub auto_complete: Option<SharedString>,
    /// Prevents focus and user edits.
    pub disabled: bool,
    /// Keeps focus available while refusing user edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Requires a complete code for form submission.
    pub required: bool,
    /// Form submission name.
    pub name: Option<SharedString>,
    /// The id of an external owning form.
    pub form: Option<SharedString>,
    /// External controller.
    pub controller: Option<OTPInputController>,
    /// Enables diagnostics.
    pub debug: bool,
    field: FieldProps,
}

impl std::fmt::Debug for OTPInputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OTPInputOptions")
            .field("max_length", &self.max_length)
            .field("pattern", &self.pattern)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .finish_non_exhaustive()
    }
}

/// The native option type.
pub type OtpInputOptions = OTPInputOptions;

impl OTPInputOptions {
    fn capacity(&self) -> usize {
        self.max_length.filter(|length| *length > 0).unwrap_or(6)
    }
    fn pattern(&self) -> OTPInputPattern {
        self.pattern.clone().unwrap_or(OTPInputPattern::Digits)
    }
    fn clean(&self, value: &str) -> SharedString {
        Model::new(self.capacity(), self.pattern())
            .clean_code(value)
            .into()
    }
}

/// State of an individual slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OTPInputSlotData {
    /// Character displayed in the slot.
    pub r#char: Option<char>,
    /// Whether it is covered by the focused selection.
    pub active: bool,
    /// Whether it displays a caret.
    #[doc(alias = "hasFakeCaret")]
    pub has_fake_caret: bool,
}

/// State reported by the root and non-indexed parts.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OTPInputState {
    /// The current code.
    pub value: SharedString,
    /// Logical states of all slots.
    pub slots: Vec<OTPInputSlotData>,
    /// Whether the input owns focus.
    pub focused: bool,
    /// Whether all slots are filled.
    pub complete: bool,
    /// Whether the input is disabled.
    pub disabled: bool,
}

impl std::fmt::Debug for OTPInputState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OTPInputState")
            .field("focused", &self.focused)
            .field("complete", &self.complete)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// State of the root slot.
pub type OtpInputState = OTPInputState;
/// State of the control slot.
pub type OtpInputControlState = OTPInputState;
/// State of the group slot.
pub type OtpInputGroupState = OTPInputState;
/// State of the separator slot.
pub type OtpInputSeparatorState = OTPInputState;

/// Props of an indexed slot.
#[derive(Clone, Copy, Debug, Default)]
pub struct OTPInputSlotProps {
    /// Logical index of the character.
    pub index: usize,
}

/// Props of the native slot.
pub type OtpInputSlotProps = OTPInputSlotProps;

/// State of an indexed slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OTPInputSlotState {
    /// Logical index.
    pub index: usize,
    /// Displayed character.
    pub r#char: Option<char>,
    /// Whether the slot is covered by a focused selection.
    pub active: bool,
    /// Whether the slot displays a caret.
    #[doc(alias = "hasFakeCaret")]
    pub has_fake_caret: bool,
    /// Whether the code editor owns focus.
    pub focused: bool,
    /// Whether the code editor is disabled.
    pub disabled: bool,
}

/// State of the native indexed slot.
pub type OtpInputSlotState = OTPInputSlotState;

/// Storage for the value and native editor projection.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OtpInputStore {
    value: SharedString,
    initial: SharedString,
    native: OTPInputState,
}

impl std::fmt::Debug for OtpInputStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OtpInputStore").finish_non_exhaustive()
    }
}

pub(crate) struct NativeOptions<'a> {
    pub(crate) label: SharedString,
    pub(crate) value: &'a str,
    pub(crate) capacity: usize,
    pub(crate) pattern: OTPInputPattern,
    pub(crate) disabled: bool,
    pub(crate) read_only: bool,
    pub(crate) required: bool,
}

/// The code input API.
#[derive(Debug)]
pub struct OTPInputApi {
    context: PrimitiveContext<Self>,
    value: Change<OtpInputStore, (), SharedString>,
    editor: RefCell<Option<Entity<NativeEditor>>>,
    observe: RefCell<Option<Subscription>>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
}

/// The native primitive API.
pub type OtpInputApi = OTPInputApi;
/// The primitive definition.
pub type OtpInputPrimitive = OTPInputApi;

impl Primitive for OTPInputApi {
    const NAME: &'static str = "otp-input";
    type Options = OTPInputOptions;
    type State = OtpInputStore;
    type Key = ();

    fn slots() -> SlotFactory<Self> {
        OTPInputApi::slots()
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
        let initial = options.clean(options.default_value.as_deref().unwrap_or(""));
        let value = options
            .value
            .as_deref()
            .map_or_else(|| initial.clone(), |value| options.clean(value));
        OtpInputStore {
            initial,
            value,
            native: OTPInputState::default(),
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let api = Self {
            context: context.clone(),
            value: create_change(
                context.store().clone(),
                (),
                |store| &store.value,
                |store, value| store.value = value,
            ),
            editor: RefCell::default(),
            observe: RefCell::default(),
            form: RefCell::default(),
        };
        api.sync(&context.options(), context);
        api
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let options = context.options();
        self.value
            .sync(options.value.as_deref().map(|value| options.clean(value)));
        self.context.store().update(vec![()], false, |store| {
            store.value = options.clean(&store.value);
            if let Some(initial) = &options.default_value {
                store.initial = options.clean(initial);
            }
        });
    }
}

impl OTPInputApi {
    /// The primitive option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::String)
            .with("defaultValue", PropKind::String)
            .with("onValueChange", PropKind::Callback)
            .with("onValueCommit", PropKind::Callback)
            .with("maxLength", PropKind::Number)
            .with("pattern", PropKind::Value)
            .with("inputMode", PropKind::String)
            .with("textAlign", PropKind::String)
            .with("autoComplete", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }

    /// The registered native part slots.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(RootPartSpec::slot())
            .slot(ControlPart::slot())
            .slot(GroupPart::slot())
            .slot(SlotPart::slot())
            .slot(SeparatorPart::slot())
    }

    /// Reads the current code.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.value.get()
    }

    /// Requests a new code, filtering it to the current pattern and length.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        details: OTPInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        let reason = details
            .reason
            .unwrap_or(OTPInputValueChangeReason::Imperative);
        let source = details.event.as_ref().map_or_else(
            || {
                crate::kernel::ChangeReason::Imperative
                    .source(None, crate::kernel::Cause::current())
            },
            InputEvent::source,
        );
        let value: SharedString = value.into();
        let accepted = self.request_in(
            cx,
            self.context.options().clean(&value),
            EventDetails {
                reason,
                event: details.event,
                source,
            },
        );
        if accepted {
            self.update_editor(cx);
            self.context.notify(cx);
        }
        accepted
    }

    /// Clears the code.
    pub fn clear(&self, details: OTPInputChangeOptions, cx: &mut App) -> bool {
        self.set_value("", details, cx)
    }

    /// Gives the mounted native editor focus.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if !self.disabled()
            && let Some(editor) = self.editor.borrow().clone()
        {
            editor.update(cx, |editor, cx| editor.focus_control(window, cx));
            self.read_editor(self.editor_state(editor.read(cx)), cx);
        }
    }

    fn request_in(
        &self,
        cx: &mut App,
        value: SharedString,
        interaction: EventDetails<OTPInputValueChangeReason, InputEvent>,
    ) -> bool {
        use crate::kernel::ChangeReason;
        let (reason, source) = (interaction.reason, interaction.source);
        let accepted = self.request(value, interaction);
        if accepted && let Some(controller) = &self.context.options().controller {
            let reason = match reason {
                OTPInputValueChangeReason::Imperative => ChangeReason::Imperative,
                OTPInputValueChangeReason::InputChange => ChangeReason::InputChange,
                OTPInputValueChangeReason::Paste => ChangeReason::Paste,
                OTPInputValueChangeReason::Redo => ChangeReason::Redo,
                OTPInputValueChangeReason::Reset => ChangeReason::Reset,
                OTPInputValueChangeReason::Restore => ChangeReason::Restore,
                OTPInputValueChangeReason::Undo => ChangeReason::Undo,
            };
            controller
                .1
                .report(&controller.0, self, None, reason, source, cx);
        }
        accepted
    }

    fn request(
        &self,
        value: SharedString,
        interaction: EventDetails<OTPInputValueChangeReason, InputEvent>,
    ) -> bool {
        let previous = self.get_value();
        let callback = self.context.options().on_value_change.clone();
        let completed = value.chars().count() == self.context.options().capacity();
        let accepted = self
            .value
            .request(value.clone(), interaction.clone(), |value, details| {
                if let Some(callback) = callback {
                    callback(value, details);
                }
            });
        if accepted
            && previous != value
            && completed
            && !matches!(
                interaction.reason,
                OTPInputValueChangeReason::Reset | OTPInputValueChangeReason::Restore
            )
            && let Some(commit) = &self.context.options().on_value_commit
        {
            create_commit(|value, details| commit(value, details))(&value, interaction);
        }
        accepted
    }

    fn disabled(&self) -> bool {
        let options = self.context.options();
        options.disabled || options.field.disabled
    }

    fn projection(&self) -> OTPInputState {
        let state = self.context.store().get();
        let options = self.context.options();
        if state.native.value == state.value && state.native.slots.len() == options.capacity() {
            return OTPInputState {
                disabled: self.disabled(),
                ..state.native
            };
        }
        let mut model = Model::new(options.capacity(), options.pattern());
        model.set_value(&state.value);
        OTPInputState {
            value: state.value,
            slots: model
                .slots()
                .map(|slot| OTPInputSlotData {
                    r#char: slot.character,
                    active: slot.active,
                    has_fake_caret: slot.caret,
                })
                .collect(),
            complete: model.is_complete(),
            focused: state.native.focused,
            disabled: self.disabled(),
        }
    }

    fn editor_state(&self, editor: &NativeEditor) -> OTPInputState {
        OTPInputState {
            value: editor.value().into(),
            slots: editor
                .slots()
                .map(|slot| OTPInputSlotData {
                    r#char: slot.character,
                    active: slot.active,
                    has_fake_caret: slot.caret,
                })
                .collect(),
            focused: editor.has_focus(),
            complete: editor.is_complete(),
            disabled: self.disabled(),
        }
    }

    fn read_editor(&self, projected: OTPInputState, cx: &mut App) {
        if self
            .context
            .store()
            .update(vec![()], true, |store| store.native = projected)
        {
            self.context.notify(cx);
        }
    }

    fn update_editor(&self, cx: &mut App) {
        if let Some(editor) = self.editor.borrow().clone() {
            let options = self.context.options();
            let value = self.get_value();
            let label = options
                .field
                .label
                .clone()
                .unwrap_or_else(|| "Verification code".into());
            let geometry = self
                .context
                .parts()
                .all("slot")
                .into_iter()
                .filter_map(|part| {
                    part.props::<OTPInputSlotProps>()
                        .and_then(|props| part.bounds().map(|bounds| (props.index, bounds)))
                })
                .collect::<Vec<_>>();
            let mut bounds = vec![Bounds::default(); options.capacity()];
            for (index, bound) in geometry {
                if let Some(slot) = bounds.get_mut(index) {
                    *slot = bound;
                }
            }
            editor.update(cx, |editor, cx| {
                editor.configure_control(
                    NativeOptions {
                        label,
                        value: &value,
                        capacity: options.capacity(),
                        pattern: options.pattern(),
                        disabled: self.disabled(),
                        read_only: options.read_only,
                        required: options.required,
                    },
                    cx,
                );
                editor.set_slot_geometry(bounds);
            });
            self.read_editor(self.editor_state(editor.read(cx)), cx);
        }
    }

    fn mount(instance: &Rc<PrimitiveInstance<Self>>, window: &mut Window, cx: &mut App) {
        if instance.editor.borrow().is_none() {
            let options = instance.context.options();
            let weak = Rc::downgrade(instance);
            let editor = cx.new(|cx| {
                NativeEditor::new("", options.capacity(), options.pattern(), window, cx)
                    .with_value(&instance.get_value())
                    .with_change_handler(move |change, cx| {
                        let Some(instance) = weak.upgrade() else {
                            return false;
                        };
                        let reason = OTPInputValueChangeReason::from_native_edit(change.reason);
                        let source = match reason {
                            OTPInputValueChangeReason::Imperative
                            | OTPInputValueChangeReason::Reset => ChangeSource::Programmatic,
                            _ => ChangeSource::Keyboard,
                        };
                        let value = SharedString::from(change.value.clone());
                        // Leave an accepted edit and its caret together until the
                        // next owner render. configure_control reconciles rejected
                        // values without resetting selection on an echoed value.
                        instance.request_in(
                            cx,
                            value,
                            EventDetails {
                                reason,
                                event: None,
                                source,
                            },
                        )
                    })
            });
            let weak = Rc::downgrade(instance);
            let observe = cx.observe(&editor, move |editor, cx| {
                if let Some(instance) = weak.upgrade() {
                    instance.read_editor(instance.editor_state(editor.read(cx)), cx);
                }
            });
            instance.observe.replace(Some(observe));
            instance.editor.replace(Some(editor));
        }
        instance.update_editor(cx);
    }
}

impl Control for PrimitiveInstance<OTPInputApi> {
    fn kind(&self) -> ControlKind {
        if self.part().is_some() {
            ControlKind::Text
        } else {
            ControlKind::Value
        }
    }

    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context.parts().get("control", "")
    }
    fn disabled(&self) -> bool {
        self.api().disabled()
    }
    fn required(&self) -> bool {
        self.context.options().required
    }
    fn validity(&self) -> Validity {
        let options = self.context.options();
        let len = self.get_value().chars().count();
        if options.read_only || self.api().disabled() {
            return Validity::default();
        }
        if len == 0 && options.required {
            return Validity::missing(Missing::Text);
        }
        if len > 0 && len < options.capacity() {
            return Validity {
                flags: vec![ValidityKey::TooShort],
                message: "Enter the complete verification code".into(),
            };
        }
        Validity::default()
    }
    fn entries(&self, data: &mut FormData) {
        let options = self.context.options();
        if let Some(name) = options.name.clone().or_else(|| options.field.name.clone()) {
            data.append(name, self.get_value());
        }
    }
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }
    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.editor
            .borrow()
            .as_ref()
            .is_some_and(|editor| editor.read(cx).focus_handle(cx).is_focused(window))
    }
    fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.part()?.bounds()
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        if let Some(editor) = self.editor.borrow().clone() {
            editor.update(cx, |editor, cx| editor.cancel_composition(cx));
        }
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        self.set_value(
            self.context.store().get().initial,
            OTPInputChangeOptions {
                reason: Some(OTPInputValueChangeReason::Reset),
                ..Default::default()
            },
            cx,
        );
    }
}

type Part<Props = ()> = PartContext<OTPInputApi, Props>;

/// The root part definition.
#[derive(Debug)]
pub struct RootPartSpec;
impl PartSpec for RootPartSpec {
    type Primitive = OTPInputApi;
    type Props = ();
    type State = OTPInputState;
    fn slot() -> SlotDefinition<OTPInputApi, (), OTPInputState> {
        SlotDefinition::new("root", |_, part: &Part| part.instance.projection()).on_key_down(
            |part, event, window, cx| {
                if event.keystroke.key == "enter"
                    && !part.instance.disabled()
                    && !part
                        .instance
                        .editor
                        .borrow()
                        .as_ref()
                        .is_some_and(|editor| editor.read(cx).is_composing())
                    && let Some(form) = part.instance.form.borrow().upgrade()
                {
                    form.submit_on_enter(event, window, cx);
                }
            },
        )
    }
}
impl RootPart for RootPartSpec {
    fn rendered(
        instance: &Rc<PrimitiveInstance<OTPInputApi>>,
        scope: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
        let options = instance.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let field = around.props();
        if field != options.field {
            let mut next = (*options).clone();
            next.field = field;
            instance.set_options(next);
        }
        instance
            .form
            .replace(around.form().as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join(instance.clone());
    }
}

/// The composition root for a one-time code.
pub type OtpInput = Root<RootPartSpec>;

impl OtpInput {
    /// Creates an empty input with six digit slots.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    pub fn new() -> Self {
        Self::with_options(OTPInputOptions::default())
    }

    /// Creates an input with explicit options.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: OTPInputOptions) -> Self {
        Self::make(options)
    }

    /// Supplies a cancellable change callback.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        callback: impl Fn(&SharedString, &mut ChangeDetails<OTPInputValueChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(callback)))
    }

    /// Supplies a callback for accepted changes that fill the code.
    #[must_use]
    #[doc(alias = "onValueCommit")]
    pub fn on_value_commit(
        self,
        callback: impl Fn(&SharedString, &CommitDetails<OTPInputValueChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.set(|options| options.on_value_commit = Some(Rc::new(callback)))
    }

    /// Connects an external controller.
    #[must_use]
    pub fn controller(self, controller: &OTPInputController) -> Self {
        self.set(|options| options.controller = Some(controller.clone()))
    }

    /// Chooses the accepted character pattern.
    #[must_use]
    pub fn pattern(self, pattern: OTPInputPattern) -> Self {
        self.set(|options| options.pattern = Some(pattern))
    }

    /// Chooses the number of slots.
    #[must_use]
    #[doc(alias = "maxLength")]
    pub fn max_length(self, max_length: usize) -> Self {
        self.set(|options| options.max_length = Some(max_length))
    }

    /// Provides a software keyboard hint.
    #[must_use]
    #[doc(alias = "inputMode")]
    pub fn input_mode(self, mode: OtpInputMode) -> Self {
        self.set(|options| options.input_mode = Some(mode))
    }

    /// Configures text alignment for the native editing surface.
    #[must_use]
    #[doc(alias = "textAlign")]
    pub fn text_align(self, align: OtpInputTextAlign) -> Self {
        self.set(|options| options.text_align = align)
    }
}

macro_rules! options {
    ($($(#[$attr:meta])* $name:ident: $typ:ty => $value:expr),* $(,)?) => {$(
        impl OtpInput {
            $(#[$attr])*
            #[doc = concat!("Sets the `", stringify!($name), "` option.")]
            #[must_use]
            pub fn $name(self, value: $typ) -> Self {
                self.set(|options| options.$name = ($value)(value.into()))
            }
        }
    )*};
}
options! {
    value: impl Into<SharedString> => |value: SharedString| Some(value),
    #[doc(alias = "defaultValue")]
    default_value: impl Into<SharedString> => |value: SharedString| Some(value),
    name: impl Into<SharedString> => |value: SharedString| Some(value),
    form: impl Into<SharedString> => |value: SharedString| Some(value),
    #[doc(alias = "autoComplete")]
    auto_complete: impl Into<SharedString> => |value: SharedString| Some(value),
    disabled: bool => |value: bool| value,
    #[doc(alias = "readOnly")]
    read_only: bool => |value: bool| value,
    required: bool => |value: bool| value,
    debug: bool => |value: bool| value,
}

macro_rules! part {
    ($spec:ident, $part:ident, $slot:literal, $hidden:expr, $doc:literal) => {
        #[doc = concat!($doc, " slot definition.")]
        #[derive(Debug)]
        pub struct $spec;
        impl PartSpec for $spec {
            type Primitive = OTPInputApi;
            type Props = ();
            type State = OTPInputState;
            fn slot() -> SlotDefinition<OTPInputApi, (), OTPInputState> {
                SlotDefinition::new($slot, |_, part: &Part| part.instance.projection()).attrs(
                    |_, _| Attrs {
                        hidden: $hidden,
                        ..Default::default()
                    },
                )
            }
        }

        #[doc = $doc]
        pub type $part = PartElement<$spec>;
        impl $part {
            /// Creates the part.
            #[expect(clippy::new_without_default, reason = "a part is always a child")]
            #[must_use]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
    };
}
part!(
    GroupPart,
    OtpInputGroup,
    "group",
    true,
    "A visual group of code slots."
);
part!(
    SeparatorPart,
    OtpInputSeparator,
    "separator",
    true,
    "A visual separator between groups."
);

/// The control part definition.
#[derive(Debug)]
pub struct ControlPart;
impl PartSpec for ControlPart {
    type Primitive = OTPInputApi;
    type Props = ();
    type State = OTPInputState;
    fn slot() -> SlotDefinition<OTPInputApi, (), OTPInputState> {
        SlotDefinition::new("control", |_, part: &Part| part.instance.projection()).attrs(
            |_, part| Attrs {
                disabled: part.instance.disabled(),
                ..Default::default()
            },
        )
    }

    fn bind(part: &Part, _: SharedString, window: &mut Window, cx: &mut App) {
        OTPInputApi::mount(&part.instance, window, cx);
    }

    fn children(part: &Part, _: &OTPInputState) -> Option<AnyElement> {
        part.instance
            .editor
            .borrow()
            .clone()
            .map(IntoElement::into_any_element)
    }
}

/// The single native editor that owns the code and keyboard focus.
pub type OtpInputControl = PartElement<ControlPart>;
impl OtpInputControl {
    /// Creates the native control.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// The indexed visual slot definition.
#[derive(Debug)]
pub struct SlotPart;
impl PartSpec for SlotPart {
    type Primitive = OTPInputApi;
    type Props = OTPInputSlotProps;
    type State = OTPInputSlotState;
    fn key(props: &OTPInputSlotProps, _: &Scope) -> SharedString {
        props.index.to_string().into()
    }
    fn slot() -> SlotDefinition<OTPInputApi, OTPInputSlotProps, OTPInputSlotState> {
        SlotDefinition::new("slot", |_, part: &Part<OTPInputSlotProps>| {
            let state = part.instance.projection();
            let slot = state
                .slots
                .get(part.props.index)
                .copied()
                .unwrap_or_default();
            OTPInputSlotState {
                index: part.props.index,
                r#char: slot.r#char,
                active: slot.active,
                has_fake_caret: slot.has_fake_caret,
                focused: state.focused,
                disabled: state.disabled,
            }
        })
        .key(|props| props.index.to_string().into())
        .attrs(|_, _| Attrs {
            hidden: true,
            ..Default::default()
        })
        .on_mouse_down(|part, event, window, cx| {
            if event.button == MouseButton::Left
                && !part.instance.disabled()
                && let Some(editor) = part.instance.editor.borrow().clone()
            {
                editor.update(cx, |editor, cx| editor.press(part.props.index, window, cx));
            }
        })
    }
}

/// Displays the state of one indexed code slot.
pub type OtpInputSlot = PartElement<SlotPart>;
impl OtpInputSlot {
    /// Creates a slot at the specified index.
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self::with_props(OTPInputSlotProps { index })
    }

    /// Selects the slot index.
    #[must_use]
    pub fn index(self, index: usize) -> Self {
        self.map_props(|props| props.index = index)
    }
}

/// Access to the mounted native OTP input.
#[derive(Clone, Debug, Default)]
pub struct OTPInputController(
    Controller<OTPInputApi>,
    pub(crate) crate::input::TextRequests,
);
/// The native OTP controller type.
pub type OtpInputController = OTPInputController;

/// Creates an OTP controller.
#[must_use]
#[doc(alias = "createOTPInputController")]
pub fn create_otp_input_controller() -> OTPInputController {
    OTPInputController(create_controller(), Default::default())
}

impl OTPInputController {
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

    /// Reads the current code.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.0
            .instance()
            .map_or_else(SharedString::default, |instance| instance.get_value())
    }

    /// Proposes a code change.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        details: OTPInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.set_value(value, details, cx))
    }

    /// Clears the current code.
    pub fn clear(&self, details: OTPInputChangeOptions, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.clear(details, cx))
    }

    /// Moves focus to the native code editor.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.instance() {
            instance.focus(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "otp_input")))]
mod tests {
    use super::*;
    use crate::kernel::{BaseSlotProps, define_primitive, part_state};
    use gpui::{TestAppContext, prelude::*};

    #[gpui::test]
    fn otp_enter_submits_only_after_the_composition_commits(cx: &mut TestAppContext) {
        use gpui::EntityInputHandler;

        struct CodeForm {
            code: OtpInputController,
            submissions: Rc<RefCell<Vec<SharedString>>>,
        }

        impl gpui::Render for CodeForm {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let submissions = self.submissions.clone();
                crate::form::Form::new()
                    // Validation must not hide a submit of the incomplete code.
                    .no_validate(true)
                    .on_submit(move |data, _, _| {
                        let code = data.get("code").and_then(|value| value.as_text()).unwrap();
                        submissions.borrow_mut().push(code.clone());
                    })
                    .child(
                        OtpInput::new()
                            .controller(&self.code)
                            .name("code")
                            .child(OtpInputControl::new()),
                    )
            }
        }

        let code = create_otp_input_controller();
        let submissions = Rc::new(RefCell::new(Vec::new()));
        let mut page = crate::testing::mount(cx, |_, _| CodeForm {
            code: code.clone(),
            submissions: submissions.clone(),
        });
        page.context().update(|window, cx| code.focus(window, cx));
        page.context().simulate_input("12");
        let instance = code.0.instance().unwrap();
        let editor = instance.editor.borrow().clone().unwrap();
        editor.update_in(page.context(), |editor, window, cx| {
            editor.replace_and_mark_text_in_range(None, "３", None, window, cx);
        });
        page.settle();
        assert!(editor.read_with(page.context(), |editor, _| editor.is_composing()));
        assert_eq!(code.get_value().as_ref(), "12");
        page.keys("enter");
        assert!(submissions.borrow().is_empty());
        editor.update_in(page.context(), |editor, window, cx| {
            editor.replace_text_in_range(None, "３", window, cx);
        });
        page.settle();
        page.keys("enter");
        assert_eq!(submissions.borrow().as_slice(), [SharedString::from("123")]);
    }

    #[gpui::test]
    fn form_reset_uses_the_default_code_without_committing(cx: &mut TestAppContext) {
        use crate::form::{Form, FormController};
        use gpui::EntityInputHandler;

        struct ResetFixture {
            form: FormController,
            code: OtpInputController,
            options: OTPInputOptions,
        }

        impl gpui::Render for ResetFixture {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                Form::new().controller(&self.form).child(
                    OtpInput::with_options(self.options.clone())
                        .controller(&self.code)
                        .name("code")
                        .child(OtpInputControl::new()),
                )
            }
        }

        for (controlled, default, proposal, remaining) in [
            (None, Some("123456"), Some("123456"), "123456"),
            (Some("654321"), None, None, "654321"),
            (Some("654321"), Some("123456"), Some("123456"), "654321"),
        ] {
            let proposals = Rc::new(RefCell::new(Vec::new()));
            let commits = Rc::new(RefCell::new(Vec::new()));
            let code = create_otp_input_controller();
            let form = FormController::new();
            let mut page = crate::testing::mount(cx, |_, _| ResetFixture {
                code: code.clone(),
                form: form.clone(),
                options: OTPInputOptions {
                    value: controlled.map(Into::into),
                    default_value: default.map(Into::into),
                    on_value_change: Some({
                        let proposals = proposals.clone();
                        Rc::new(move |value, details| {
                            proposals.borrow_mut().push((value.clone(), details.reason))
                        })
                    }),
                    on_value_commit: Some({
                        let commits = commits.clone();
                        Rc::new(move |_, details| commits.borrow_mut().push(details.reason))
                    }),
                    ..Default::default()
                },
            });
            page.context().update(|window, cx| {
                if controlled.is_none() {
                    assert!(code.set_value("654321", Default::default(), cx));
                }
                proposals.borrow_mut().clear();
                commits.borrow_mut().clear();
                form.reset(window, cx);
            });
            page.settle();
            let expected: Vec<_> = proposal
                .map(|value| (SharedString::from(value), OTPInputValueChangeReason::Reset))
                .into_iter()
                .collect();
            assert_eq!(*proposals.borrow(), expected);
            assert!(commits.borrow().is_empty());
            assert_eq!(code.get_value().as_ref(), remaining);
            let editor = code.0.instance().unwrap().editor.borrow().clone().unwrap();
            editor.update_in(page.context(), |editor, window, cx| {
                editor.replace_and_mark_text_in_range(Some(0..1), "９", None, window, cx);
                assert!(editor.is_composing());
            });
            page.context().update(|window, cx| form.reset(window, cx));
            page.settle();
            editor.read_with(page.context(), |editor, _| {
                assert!(!editor.is_composing());
                assert_eq!(editor.value(), remaining);
            });
        }
    }

    #[gpui::test]
    fn controller_cleans_code_and_commits_full_changes(cx: &mut TestAppContext) {
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let commits = Rc::new(RefCell::new(Vec::new()));
        let controller = create_otp_input_controller();
        let instance = define_primitive::<OTPInputApi>().create(
            "otp",
            OTPInputOptions {
                controller: Some(controller.clone()),
                max_length: Some(4),
                default_value: Some("a12".into()),
                on_value_change: Some({
                    let reasons = reasons.clone();
                    Rc::new(move |_, details| reasons.borrow_mut().push(details.reason))
                }),
                on_value_commit: Some({
                    let commits = commits.clone();
                    Rc::new(move |value, details| {
                        commits.borrow_mut().push((value.clone(), details.reason))
                    })
                }),
                ..Default::default()
            },
        );
        cx.update(|cx| {
            assert_eq!(controller.get_value().as_ref(), "12");
            assert!(controller.set_value("1a2345", OTPInputChangeOptions::default(), cx));
            assert_eq!(controller.get_value().as_ref(), "1234");
            let slot = instance
                .part::<_, OTPInputSlotState>(
                    "slot",
                    BaseSlotProps::default(),
                    Rc::new(OTPInputSlotProps { index: 3 }),
                    cx,
                )
                .unwrap();
            assert_eq!(part_state(&slot).r#char, Some('4'));
            assert_eq!(*reasons.borrow(), [OTPInputValueChangeReason::Imperative]);
            assert_eq!(
                *commits.borrow(),
                [(
                    SharedString::from("1234"),
                    OTPInputValueChangeReason::Imperative
                )]
            );
        });
    }

    #[gpui::test]
    fn controlled_rejection_preserves_displayed_code(cx: &mut TestAppContext) {
        let instance = define_primitive::<OTPInputApi>().create(
            "otp",
            OTPInputOptions {
                value: Some("12".into()),
                on_value_change: Some(Rc::new(|value, details| {
                    if value.as_ref() == "9999" {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
        );
        cx.update(|cx| {
            assert!(!instance.set_value("9999", OTPInputChangeOptions::default(), cx));
            assert!(instance.set_value("1234", OTPInputChangeOptions::default(), cx));
            assert_eq!(instance.get_value().as_ref(), "12");
            let mut options = (*instance.context.options()).clone();
            options.value = Some("1234".into());
            instance.set_options(options);
            assert_eq!(instance.get_value().as_ref(), "1234");
        });
    }

    #[gpui::test]
    fn controller_delivers_its_event_and_native_source(cx: &mut TestAppContext) {
        let heard = Rc::new(RefCell::new(None));
        let instance = define_primitive::<OTPInputApi>().create(
            "otp",
            OTPInputOptions {
                on_value_change: Some({
                    let heard = heard.clone();
                    Rc::new(move |_, details| {
                        heard.replace(Some((
                            details.reason,
                            details.source,
                            matches!(details.event, Some(InputEvent::Key(_))),
                        )));
                    })
                }),
                ..Default::default()
            },
        );
        cx.update(|cx| {
            assert!(instance.set_value(
                "12",
                OTPInputChangeOptions {
                    reason: Some(OTPInputValueChangeReason::Imperative),
                    event: Some(InputEvent::Key(gpui::KeyDownEvent {
                        keystroke: gpui::Keystroke::parse("space").unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    })),
                },
                cx
            ));
            assert_eq!(
                *heard.borrow(),
                Some((
                    OTPInputValueChangeReason::Imperative,
                    ChangeSource::Keyboard,
                    true
                ))
            );
        });
    }

    #[test]
    fn an_echoed_code_commits_once_and_cancellation_still_holds() {
        for canceled in [false, true] {
            let instance = define_primitive::<OTPInputApi>().create(
                "otp",
                OTPInputOptions {
                    max_length: Some(4),
                    ..Default::default()
                },
            );
            let commits = Rc::new(std::cell::Cell::new(0));
            let weak = Rc::downgrade(&instance);
            let make_details = || EventDetails {
                reason: OTPInputValueChangeReason::Imperative,
                event: None,
                source: ChangeSource::Programmatic,
            };
            let mut options = (*instance.context.options()).clone();
            options.on_value_change = Some(Rc::new(move |value, details| {
                assert!(
                    !weak
                        .upgrade()
                        .unwrap()
                        .request(value.clone(), make_details())
                );
                if canceled {
                    details.cancel();
                }
            }));
            options.on_value_commit = Some({
                let commits = commits.clone();
                Rc::new(move |_, _| commits.set(commits.get() + 1))
            });
            instance.set_options(options);
            assert_eq!(instance.request("1234".into(), make_details()), !canceled);
            assert_eq!(commits.get(), usize::from(!canceled));
            assert_eq!(
                instance.get_value().as_ref(),
                if canceled { "" } else { "1234" }
            );
        }
    }

    #[gpui::test]
    fn otp_controller_reports_only_distinct_writes(cx: &mut TestAppContext) {
        let controller = create_otp_input_controller();
        let instance = define_primitive::<OTPInputApi>().create(
            "code",
            OTPInputOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
        );
        cx.update(|cx| {
            assert!(controller.set_value("12", Default::default(), cx));
            assert!(!controller.set_value("12", Default::default(), cx));
            assert!(controller.clear(Default::default(), cx));
            assert!(!controller.clear(Default::default(), cx));
            assert!(instance.get_value().is_empty());
        });
    }

    #[gpui::test]
    fn unacknowledged_controlled_otp_is_replaced_by_the_next_owner_frame(cx: &mut TestAppContext) {
        struct Owner(OTPInputController, Rc<RefCell<Vec<SharedString>>>);
        impl gpui::Render for Owner {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let heard = self.1.clone();
                OtpInput::new()
                    .controller(&self.0)
                    .value("12")
                    .max_length(4)
                    .on_value_change(move |value, _| heard.borrow_mut().push(value.clone()))
                    .child(OtpInputControl::new().w(gpui::px(100.)).h(gpui::px(32.)))
            }
        }
        let controller = create_otp_input_controller();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let (owner, cx) = cx.add_window_view(|_, _| Owner(controller.clone(), heard.clone()));
        cx.update(|window, cx| controller.focus(window, cx));
        for digit in ["3", "4"] {
            cx.simulate_keystrokes("end");
            cx.simulate_input(digit);
            owner.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            assert_eq!(controller.get_value().as_ref(), "12");
            let state = controller.0.instance().unwrap().projection();
            assert_eq!(state.slots[2].r#char, None);
            assert!(!state.complete);
        }
        assert_eq!(*heard.borrow(), ["123", "124"]);
    }

    #[gpui::test]
    fn native_typing_projects_the_composed_slots(cx: &mut TestAppContext) {
        struct View(OtpInputController, Rc<std::cell::Cell<usize>>);
        impl gpui::Render for View {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let parent_keys = self.1.clone();
                gpui::div()
                    .on_key_down(move |event, _, _| {
                        if event.keystroke.key == "up" {
                            parent_keys.set(parent_keys.get() + 1);
                        }
                    })
                    .child(
                        OtpInput::new()
                            .controller(&self.0)
                            .max_length(4)
                            .child(OtpInputControl::new().w(gpui::px(100.)).h(gpui::px(32.)))
                            .child(OtpInputGroup::new().child(OtpInputSlot::new(0)))
                            .child(OtpInputSeparator::new().child("-")),
                    )
            }
        }
        let controller = create_otp_input_controller();
        let parent_keys = Rc::new(std::cell::Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| View(controller.clone(), parent_keys.clone()));
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_input("12");
        let instance = controller.0.instance().unwrap();
        let partial = instance.projection();
        assert_eq!(
            partial
                .slots
                .iter()
                .map(|slot| (slot.r#char, slot.active, slot.has_fake_caret))
                .collect::<Vec<_>>(),
            [
                (Some('1'), false, false),
                (Some('2'), false, false),
                (None, true, true),
                (None, false, false)
            ],
        );
        cx.simulate_input("34");
        assert_eq!(controller.get_value().as_ref(), "1234");
        let state = instance.projection();
        assert_eq!(state.slots[0].r#char, Some('1'));
        assert!(state.complete);
        assert!(state.focused);
        cx.simulate_keystrokes("home right");
        let slots = instance.projection().slots;
        assert!(slots[1].active);
        cx.simulate_keystrokes("up");
        assert_eq!(slots, instance.projection().slots);
        assert_eq!(parent_keys.get(), 1);
        cx.simulate_input("9");
        assert_eq!(controller.get_value().as_ref(), "1934");
    }
    #[gpui::test]
    fn mounted_otp_control_and_slot_follow_live_disabled_state(cx: &mut TestAppContext) {
        use crate::field::FieldSet;
        use gpui::{div, px};
        use std::cell::Cell;

        struct Code {
            controller: OtpInputController,
            direct: bool,
            inherited: bool,
            changes: Rc<RefCell<Vec<SharedString>>>,
            commits: Rc<Cell<usize>>,
        }

        impl gpui::Render for Code {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let disabled = self.direct || self.inherited;
                let changes = self.changes.clone();
                let commits = self.commits.clone();
                FieldSet::new().disabled(self.inherited).child(
                    OtpInput::new()
                        .disabled(self.direct)
                        .max_length(3)
                        .controller(&self.controller)
                        .on_value_change(move |value, _| changes.borrow_mut().push(value.clone()))
                        .on_value_commit(move |_, _| commits.set(commits.get() + 1))
                        .child(OtpInputControl::new().aria_label("Code").render(
                            move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled);
                                assert_eq!(props.attrs_mut().disabled, disabled);
                                props.apply(div().w(px(100.)).h(px(32.)))
                            },
                        ))
                        .child(OtpInputSlot::new(0).w(px(32.)).h(px(32.))),
                )
            }
        }

        let controller = create_otp_input_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let commits = Rc::new(Cell::new(0));
        let mut page = crate::testing::mount(cx, |_, _| Code {
            controller: controller.clone(),
            direct: false,
            inherited: false,
            changes: changes.clone(),
            commits: commits.clone(),
        });
        let root = page.root().clone();
        let instance = controller.0.instance().unwrap();
        let editor = instance.editor.borrow().clone().unwrap();
        for (direct, inherited, digit, value, change_count) in [
            (false, false, "1", "1", 1),
            (true, false, "9", "1", 1),
            (false, false, "2", "12", 2),
            (false, true, "9", "12", 2),
            (false, false, "3", "123", 3),
        ] {
            let disabled = direct || inherited;
            root.update(page.context(), |view, cx| {
                view.direct = direct;
                view.inherited = inherited;
                cx.notify();
            });
            page.settle();
            if disabled {
                page.read(|_, window, cx| {
                    assert!(!editor.read(cx).focus_handle(cx).is_focused(window));
                });
            }
            for (part, key) in [("control", None), ("slot", Some("0"))] {
                let center = instance
                    .context()
                    .element(part, key)
                    .unwrap()
                    .bounds()
                    .unwrap()
                    .center();
                page.click(center, Default::default());
                if disabled || part == "slot" {
                    page.read(|_, window, cx| {
                        assert_eq!(
                            editor.read(cx).focus_handle(cx).is_focused(window),
                            !disabled
                        );
                    });
                }
            }
            page.keys("end");
            page.type_text(digit);
            assert_eq!(controller.get_value().as_ref(), value);
            assert_eq!(changes.borrow().len(), change_count);
            assert_eq!(commits.get(), usize::from(value == "123"));
        }
        assert_eq!(*changes.borrow(), ["1", "12", "123"]);
    }

    #[gpui::test]
    fn otp_control_replacement_keeps_the_editor_selection_after_ime_commit(
        cx: &mut TestAppContext,
    ) {
        use gpui::EntityInputHandler;

        struct View(OTPInputController, bool);
        impl gpui::Render for View {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                OtpInput::new()
                    .controller(&self.0)
                    .max_length(4)
                    .child(
                        OtpInputControl::new()
                            .id(if self.1 {
                                "replacement-code"
                            } else {
                                "initial-code"
                            })
                            .w(gpui::px(100.))
                            .h(gpui::px(32.)),
                    )
                    .child(OtpInputGroup::new().children((0..4).map(OtpInputSlot::new)))
            }
        }

        let controller = create_otp_input_controller();
        let mut page = crate::testing::mount(cx, |_, _| View(controller.clone(), false));
        page.context()
            .update(|window, cx| controller.focus(window, cx));
        page.context().simulate_input("12");
        let instance = controller.0.instance().unwrap();
        let editor = instance.editor.borrow().clone().unwrap();

        editor.update_in(page.context(), |editor, window, cx| {
            editor.replace_and_mark_text_in_range(None, "３", None, window, cx);
            assert_eq!(editor.marked_text_range(window, cx), Some(2..3));
        });
        assert_eq!(controller.get_value().as_ref(), "12");
        editor.update_in(page.context(), |editor, window, cx| {
            editor.replace_text_in_range(None, "３", window, cx);
        });
        page.settle();
        assert_eq!(controller.get_value().as_ref(), "123");
        page.keys("home right");
        assert!(instance.projection().slots[1].active);

        let root = page.root().clone();
        root.update(page.context(), |view, cx| {
            view.1 = true;
            cx.notify();
        });
        page.settle();
        assert_eq!(
            instance.editor.borrow().as_ref().unwrap().entity_id(),
            editor.entity_id(),
        );
        let projected = instance.projection();
        assert!(projected.focused);
        assert!(projected.slots[1].active);
        assert!(!projected.slots[1].has_fake_caret);
        page.context().simulate_input("9");
        page.settle();
        assert_eq!(controller.get_value().as_ref(), "193");
    }

    #[gpui::test]
    fn otp_length_is_validated_separately_from_pattern_and_visual_slots(cx: &mut TestAppContext) {
        let api = define_primitive::<OTPInputApi>().create(
            "otp",
            OTPInputOptions {
                name: Some("code".into()),
                pattern: Some(OTPInputPattern::Alphanumeric),
                default_value: Some("a1".into()),
                required: true,
                max_length: Some(4),
                ..Default::default()
            },
        );
        cx.update(|cx| {
            assert!(api.required());
            assert!(api.validity().has(ValidityKey::TooShort));
            let slot = api
                .part::<_, OTPInputSlotState>(
                    "slot",
                    BaseSlotProps::default(),
                    Rc::new(OTPInputSlotProps { index: 0 }),
                    cx,
                )
                .unwrap();
            assert!(crate::kernel::part_attrs(&slot).hidden);
            let mut data = FormData::default();
            api.entries(&mut data);
            assert_eq!(
                data.get("code")
                    .and_then(crate::forms::FormValue::as_text)
                    .map(AsRef::<str>::as_ref),
                Some("a1")
            );
        });
    }
}
