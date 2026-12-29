//! Upstream `components/number-input/number-input.ts`.
//! Compose `NumberInput::new().child(NumberInputControl::new())`.
//! The control uses GPUI's native text editor. Native forms register the value
//! directly, and scrubbing uses window pointer events without browser pointer lock.

mod binding;
mod parts;

pub use binding::{NumberInputBinding, NumberInputChanged};
pub use parts::*;

use crate::{
    field::Around,
    foundation::forms::{Control, ControlKind, FormData, Validity, ValidityKey},
    kernel::{
        ChangeDetails, ChangeOptions, ChangeReason, ChangeSource, CommitDetails, Controller,
        EventDetails, InputEvent, Primitive, PrimitiveContext, PrimitiveInstance, PropKind,
        PropSchema, SlotFactory, create_controller,
    },
    number::NumberFormatOptions,
};
use gpui::{App, AppContext, Entity, ScrollEvent, SharedString, Subscription, Window};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// What initiated a numeric change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberInputValueChangeReason {
    /// Typing produced a parsed or empty value.
    #[doc(alias = "input-change")]
    InputChange,
    /// Leaving or submitting the editor normalized the text.
    #[doc(alias = "input-commit")]
    InputCommit,
    /// A keyboard step.
    #[doc(alias = "step-key")]
    StepKey,
    /// A focused wheel step.
    #[doc(alias = "wheel")]
    Wheel,
    /// The increment button.
    #[doc(alias = "increment-press")]
    IncrementPress,
    /// The decrement button.
    #[doc(alias = "decrement-press")]
    DecrementPress,
    /// Dragging a scrub area.
    #[doc(alias = "scrub")]
    Scrub,
    /// A controller action.
    #[doc(alias = "imperative")]
    Imperative,
    /// A form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Restoring a saved value.
    #[doc(alias = "restore")]
    Restore,
}

impl From<NumberInputValueChangeReason> for ChangeReason {
    fn from(reason: NumberInputValueChangeReason) -> Self {
        use NumberInputValueChangeReason as Reason;
        match reason {
            Reason::InputChange => Self::InputChange,
            Reason::InputCommit => Self::InputCommit,
            Reason::StepKey => Self::StepKey,
            Reason::Wheel => Self::Wheel,
            Reason::IncrementPress => Self::IncrementPress,
            Reason::DecrementPress => Self::DecrementPress,
            Reason::Scrub => Self::Scrub,
            Reason::Imperative => Self::Imperative,
            Reason::Reset => Self::Reset,
            Reason::Restore => Self::Restore,
        }
    }
}

/// Native event behind a number input change or commit.
#[derive(Clone, Debug)]
pub enum NumberInputEvent {
    /// Keyboard, mouse, or touch input.
    Input(InputEvent),
    /// A wheel gesture.
    Wheel(ScrollEvent),
    /// The key release ending a step.
    KeyUp(gpui::KeyUpEvent),
    /// Native tap represented by GPUI as a primary button event.
    Tap(gpui::MouseDownEvent),
    /// Direct long-press gesture.
    LongPress(gpui::LongPressEvent),
}

impl NumberInputEvent {
    fn source(&self) -> ChangeSource {
        match self {
            Self::Input(event) => event.source(),
            Self::Wheel(_) => ChangeSource::Mouse,
            Self::KeyUp(_) => ChangeSource::Keyboard,
            Self::Tap(_) | Self::LongPress(_) => ChangeSource::Touch,
        }
    }
}

/// Optional reason and native event for an API action.
pub type NumberInputChangeOptions = ChangeOptions<NumberInputValueChangeReason, NumberInputEvent>;

type Details = EventDetails<NumberInputValueChangeReason, NumberInputEvent>;
type ChangeCallback =
    Rc<dyn Fn(Option<f64>, &mut ChangeDetails<NumberInputValueChangeReason, NumberInputEvent>)>;
type CommitCallback =
    Rc<dyn Fn(Option<f64>, &CommitDetails<NumberInputValueChangeReason, NumberInputEvent>)>;

/// Options for the number input root.
#[derive(Clone, Default)]
pub struct NumberInputOptions {
    /// Controlled value, including a controlled empty value.
    pub value: Option<Option<f64>>,
    /// Initial and reset value.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Option<f64>>,
    /// Inclusive lower limit and step origin, when supplied.
    pub min: Option<f64>,
    /// Inclusive upper limit, when supplied.
    pub max: Option<f64>,
    /// Default step.
    pub step: Option<f64>,
    /// Shift and Page step.
    #[doc(alias = "largeStep")]
    pub large_step: Option<f64>,
    /// Alt step.
    #[doc(alias = "smallStep")]
    pub small_step: Option<f64>,
    /// Number format used for display and parsing.
    pub format: Option<NumberFormatOptions>,
    /// Locale used for display and parsing.
    pub locale: Option<SharedString>,
    /// Enables stepping with the wheel while focused.
    pub wheel: bool,
    /// Prevents focus and editing.
    pub disabled: bool,
    /// Prevents editing while allowing focus.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether an empty value is invalid.
    pub required: bool,
    /// Submitted field name.
    pub name: Option<SharedString>,
    /// Form ID for a control outside the form.
    pub form: Option<SharedString>,
    /// Makes the mounted API available to an owner.
    pub controller: Option<NumberInputController>,
    /// Receives vetoable proposals.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<ChangeCallback>,
    /// Receives completed edits.
    #[doc(alias = "onValueCommit")]
    pub on_value_commit: Option<CommitCallback>,
    /// Enables primitive diagnostics.
    pub debug: bool,
}

impl std::fmt::Debug for NumberInputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NumberInputOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("min", &self.min)
            .field("max", &self.max)
            .field("step", &self.step)
            .field("large_step", &self.large_step)
            .field("small_step", &self.small_step)
            .field("format", &self.format)
            .field("locale", &self.locale)
            .field("wheel", &self.wheel)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("name", &self.name)
            .field("form", &self.form)
            .field("controller", &self.controller)
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}

impl NumberInputOptions {
    fn native(&self) -> binding::Settings {
        let mut format = self.format.clone().unwrap_or_default();
        if let Some(locale) = &self.locale {
            format.locale = locale.to_string();
        }
        binding::Settings {
            min: self.min,
            max: self.max,
            step: self.step,
            large_step: self.large_step,
            small_step: self.small_step,
            format,
            wheel: self.wheel,
            disabled: self.disabled,
            read_only: self.read_only,
            ..Default::default()
        }
    }
}

/// State read by the number input parts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NumberInputState {
    /// The current numeric value.
    pub value: Option<f64>,
    /// Interaction and focus are disabled.
    pub disabled: bool,
    /// User edits are disallowed.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// The field requires a value.
    pub required: bool,
    /// A scrub gesture is active.
    pub scrubbing: bool,
    increment_bound: bool,
    decrement_bound: bool,
}

/// Number input primitive and mounted API.
#[derive(Debug)]
pub struct NumberInputApi {
    context: PrimitiveContext<Self>,
    native: RefCell<Option<(Entity<NumberInputBinding>, Subscription)>>,
    form: RefCell<Weak<PrimitiveInstance<crate::form::FormApi>>>,
    label: RefCell<SharedString>,
    submit_name: RefCell<Option<SharedString>>,
}

/// Definition of the number input primitive.
pub type NumberInputPrimitive = NumberInputApi;

impl Primitive for NumberInputApi {
    const NAME: &'static str = "number-input";
    type Options = NumberInputOptions;
    type State = NumberInputState;
    type Key = ();

    fn options() -> PropSchema {
        Self::options()
    }

    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(options: &Self::Options) -> Self::State {
        NumberInputState {
            value: options.value.or(options.default_value).flatten(),
            disabled: options.disabled,
            read_only: options.read_only,
            required: options.required,
            scrubbing: false,
            increment_bound: false,
            decrement_bound: false,
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            native: RefCell::default(),
            form: RefCell::default(),
            label: RefCell::default(),
            submit_name: RefCell::default(),
        }
    }

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }
}

impl NumberInputApi {
    /// Schema of number input options.
    #[must_use]
    pub fn options() -> PropSchema {
        let schema = PropSchema::default()
            .with("value", PropKind::Number)
            .with("defaultValue", PropKind::Number)
            .with("format", PropKind::Value)
            .with("controller", PropKind::Value)
            .with("onValueChange", PropKind::Callback)
            .with("onValueCommit", PropKind::Callback);
        let schema = ["min", "max", "step", "largeStep", "smallStep"]
            .into_iter()
            .fold(schema, |schema, key| schema.with(key, PropKind::Number));
        let schema = ["locale", "name", "form"]
            .into_iter()
            .fold(schema, |schema, key| schema.with(key, PropKind::String));
        ["wheel", "disabled", "readOnly", "required", "debug"]
            .into_iter()
            .fold(schema, |schema, key| schema.with(key, PropKind::Boolean))
    }

    /// Definitions of the native slots.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        slots()
    }

    /// Entity that implements native agent and form operations.
    #[must_use]
    fn binding(&self) -> Option<Entity<NumberInputBinding>> {
        self.native
            .borrow()
            .as_ref()
            .map(|(entity, _)| entity.clone())
    }

    /// Current value of the field.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<f64> {
        self.context.store().get().value
    }

    /// Writes a value on the normal step grid.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<f64>,
        options: NumberInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.update(cx, |native, cx| native.set_from_code(value, options, cx))
    }

    /// Steps up without committing an interaction.
    pub fn increment(&self, large: bool, options: NumberInputChangeOptions, cx: &mut App) -> bool {
        self.update(cx, |native, cx| {
            native.step_from_code(true, large, options, cx)
        })
    }

    /// Steps down without committing an interaction.
    pub fn decrement(&self, large: bool, options: NumberInputChangeOptions, cx: &mut App) -> bool {
        self.update(cx, |native, cx| {
            native.step_from_code(false, large, options, cx)
        })
    }

    /// Focuses the control when enabled.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(native) = self.binding() {
            native.update(cx, |native, cx| {
                crate::forms::FormControl::on_label_press(native, window, cx)
            });
        }
    }

    fn update(
        &self,
        cx: &mut App,
        update: impl FnOnce(&mut NumberInputBinding, &mut gpui::Context<NumberInputBinding>) -> bool,
    ) -> bool {
        self.binding().is_some_and(|native| {
            let changed = native.update(cx, update);
            self.project(&native, cx);
            changed
        })
    }

    fn project(&self, native: &Entity<NumberInputBinding>, cx: &mut App) {
        let next = native.read(cx).projection(self.context.options().required);
        if self
            .context
            .store()
            .update(vec![()], false, |state| *state = next)
        {
            self.context.notify(cx);
        }
    }

    fn mount(
        instance: &Rc<PrimitiveInstance<Self>>,
        scope: &crate::kernel::Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = instance.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let field = around.props();
        instance
            .form
            .replace(around.form().as_ref().map_or_else(Weak::new, Rc::downgrade));
        instance
            .submit_name
            .replace(options.name.clone().or(field.name));
        around.join(instance.clone());

        let label = field
            .label
            .or_else(|| {
                instance
                    .context
                    .parts()
                    .get("control", "")
                    .and_then(|part| part.explicit_label.borrow().clone())
            })
            .unwrap_or_default();
        let native = instance.binding().unwrap_or_else(|| {
            let native = cx.new(|cx| {
                NumberInputBinding::new(
                    label.clone(),
                    instance.get_value(),
                    options.native(),
                    window,
                    cx,
                )
            });
            let instance_ref = Rc::downgrade(instance);
            let observe = cx.observe(&native, move |native, cx| {
                if let Some(instance) = instance_ref.upgrade() {
                    instance.project(&native, cx);
                }
            });
            instance.native.replace(Some((native.clone(), observe)));
            native
        });
        instance.label.replace(label.clone());
        native.update(cx, |native, cx| {
            native.sync(&options, label, field.disabled, cx);
            native.describe(field.description, cx);
        });
        instance.project(&native, cx);
    }
}

impl Control for PrimitiveInstance<NumberInputApi> {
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
        self.context.store().get().disabled
    }

    fn required(&self) -> bool {
        self.context.options().required
    }

    fn validates(&self) -> bool {
        let state = self.context.store().get();
        !state.disabled && !state.read_only
    }

    fn validity(&self) -> Validity {
        if self.validates() && self.required() && self.get_value().is_none() {
            Validity {
                flags: vec![ValidityKey::ValueMissing],
                message: "Enter a value.".into(),
            }
        } else {
            Validity::default()
        }
    }

    fn entries(&self, data: &mut FormData) {
        if !self.disabled()
            && let Some(name) = self.submit_name.borrow().clone()
        {
            data.append(
                name,
                self.get_value()
                    .map_or_else(String::new, |value| value.to_string()),
            );
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        use gpui::Focusable as _;
        self.binding()
            .is_some_and(|native| native.read(cx).focus_handle(cx).is_focused(window))
    }

    fn before_submit(&self, _: &mut Window, cx: &mut App) {
        self.update(cx, |native, cx| {
            native.commit(cx);
            true
        });
    }

    fn reset(&self, _: &mut Window, cx: &mut App) {
        self.update(cx, |native, cx| {
            crate::forms::FormControl::reset(native, cx);
            true
        });
    }
}

/// Controller for a number input root.
#[derive(Clone, Debug)]
pub struct NumberInputController(pub(crate) Controller<NumberInputApi>);

/// Creates a controller to connect a root or a remote scrub area.
#[must_use]
#[doc(alias = "createNumberInputController")]
pub fn create_number_input_controller() -> NumberInputController {
    NumberInputController(create_controller())
}

impl NumberInputController {
    /// Current value, when attached.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<f64> {
        self.0.instance().and_then(|instance| instance.get_value())
    }

    /// Attached native binding, for registering the control with an agent.
    #[must_use]
    pub fn binding(&self) -> Option<Entity<NumberInputBinding>> {
        self.0.instance().and_then(|instance| instance.binding())
    }

    /// Writes a value on the normal step grid.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<f64>,
        options: NumberInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setValue")
            .is_some_and(|instance| instance.set_value(value, options, cx))
    }

    /// Steps up without committing an interaction.
    pub fn increment(&self, large: bool, options: NumberInputChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("increment")
            .is_some_and(|instance| instance.increment(large, options, cx))
    }

    /// Steps down without committing an interaction.
    pub fn decrement(&self, large: bool, options: NumberInputChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("decrement")
            .is_some_and(|instance| instance.decrement(large, options, cx))
    }

    /// Focuses the attached control.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.for_action("focus") {
            instance.api().focus(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
mod tests {
    use super::*;
    use gpui::{Context, ParentElement, Render, TestAppContext};
    use std::cell::Cell;

    struct NumberForm {
        controller: NumberInputController,
        form: crate::form::FormController,
        submitted: Rc<RefCell<Option<SharedString>>>,
        commits: Rc<Cell<usize>>,
    }

    impl Render for NumberForm {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            let submitted = self.submitted.clone();
            let commits = self.commits.clone();
            crate::form::Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.replace(
                        data.get("amount")
                            .and_then(crate::forms::FormValue::as_text)
                            .cloned(),
                    );
                })
                .child(
                    NumberInput::new()
                        .name("amount")
                        .default_value(1.25)
                        .min(0.)
                        .max(6.)
                        .step(0.25)
                        .controller(self.controller.clone())
                        .on_value_change(|value, details| {
                            if value == Some(5.) {
                                details.cancel();
                            }
                        })
                        .on_value_commit(move |_, _| commits.set(commits.get() + 1))
                        .child(
                            NumberInputGroup::new()
                                .child(NumberInputDecrement::new().disabled(true))
                                .child(NumberInputControl::new().aria_label("Amount"))
                                .child(NumberInputIncrement::new()),
                        ),
                )
        }
    }

    #[gpui::test]
    fn mounted_number_input_guards_editor_steppers_and_agent_when_disabled(
        app: &mut TestAppContext,
    ) {
        use crate::{
            agent::{Access, Agent},
            field::FieldSet,
            page::AgentStep,
        };
        use gpui::{AppContext, Focusable, Styled, div, px};
        use serde_json::json;

        struct Quantity {
            controller: NumberInputController,
            direct: bool,
            inherited: bool,
            changes: Rc<Cell<usize>>,
        }

        impl Render for Quantity {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                let disabled = self.direct || self.inherited;
                let changes = self.changes.clone();
                FieldSet::new().disabled(self.inherited).child(
                    NumberInput::new()
                        .controller(self.controller.clone())
                        .default_value(3.)
                        .disabled(self.direct)
                        .on_value_change(move |_, _| changes.set(changes.get() + 1))
                        .child(
                            NumberInputGroup::new()
                                .child(NumberInputDecrement::new().render(
                                    move |mut props, state, _, _| {
                                        assert_eq!(state.disabled, disabled);
                                        assert_eq!(props.attrs_mut().disabled, disabled);
                                        props.apply(div().w(px(64.)).h(px(32.)).child("Less"))
                                    },
                                ))
                                .child(NumberInputControl::new().aria_label("Quantity").render(
                                    move |mut props, state, _, _| {
                                        assert_eq!(state.disabled, disabled);
                                        assert_eq!(props.attrs_mut().disabled, disabled);
                                        props.apply(div().w(px(64.)).h(px(32.)))
                                    },
                                ))
                                .child(NumberInputIncrement::new().render(
                                    move |mut props, state, _, _| {
                                        assert_eq!(state.disabled, disabled);
                                        assert_eq!(props.attrs_mut().disabled, disabled);
                                        props.apply(div().w(px(64.)).h(px(32.)).child("More"))
                                    },
                                )),
                        ),
                )
            }
        }

        let controller = create_number_input_controller();
        let changes = Rc::new(Cell::new(0));
        let (view, cx) = app.add_window_view(|_, _| Quantity {
            controller: controller.clone(),
            direct: false,
            inherited: false,
            changes: changes.clone(),
        });
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        let binding = controller.binding().unwrap();
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(8);
            agent.track(&binding, Access::Interactive, cx);
            agent
        });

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
            for (slot, enabled_value) in [("control", 3.), ("increment", 4.), ("decrement", 3.)] {
                let instance = controller.0.instance().unwrap();
                let bounds = instance
                    .context()
                    .element(slot, None)
                    .unwrap()
                    .bounds()
                    .unwrap();
                cx.simulate_click(bounds.center(), Default::default());
                crate::testing::settle(cx);
                assert_eq!(
                    controller.get_value(),
                    Some(if disabled { 3. } else { enabled_value })
                );
                if slot == "control" {
                    cx.update(|window, cx| {
                        assert_eq!(
                            binding.read(cx).focus_handle(cx).is_focused(window),
                            !disabled
                        )
                    });
                }
            }
            assert_eq!(changes.get(), before + 2 * usize::from(!disabled));

            for (action, enabled_value) in [("increment", 4.), ("decrement", 3.)] {
                let expected = if disabled { 3. } else { enabled_value };
                agent.update(cx, |agent, cx| {
                    let snapshot = agent.snapshot(cx);
                    assert_eq!(snapshot.len(), 1);
                    let state = &snapshot[0].state;
                    assert_eq!(state.value, json!(controller.get_value()));
                    assert_eq!(state.properties.get("disabled"), Some(&json!(disabled)));
                    assert_eq!(state.actions.is_empty(), disabled);
                    let result = agent.act(
                        &[AgentStep {
                            r#ref: snapshot[0].id.clone(),
                            action: action.into(),
                            args: vec![],
                        }],
                        cx,
                    );
                    assert_eq!(result.is_err(), disabled, "{result:?}");
                    assert_eq!(agent.snapshot(cx)[0].state.value, json!(expected));
                });
                // GPUI delivers the binding observer after the entity update.
                assert_eq!(controller.get_value(), Some(expected));
            }
            assert_eq!(changes.get(), before + 4 * usize::from(!disabled));
        }
    }

    #[gpui::test]
    fn enter_submits_the_committed_number_once(cx: &mut TestAppContext) {
        let controller = create_number_input_controller();
        let submitted = Rc::new(RefCell::new(None));
        let commits = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| NumberForm {
            controller: controller.clone(),
            form: crate::form::FormController::new(),
            submitted: submitted.clone(),
            commits: commits.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("ctrl-a 9 enter");
        cx.run_until_parked();
        assert_eq!(submitted.take().as_deref(), Some("6"));
        assert_eq!(commits.get(), 1);
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
        cx.run_until_parked();
        assert!(submitted.borrow().is_none());
        assert_eq!(commits.get(), 1);
    }

    #[gpui::test]
    fn composed_number_input_registers_with_form_and_vetoes_controller_proposals(
        cx: &mut TestAppContext,
    ) {
        let controller = create_number_input_controller();
        let form = crate::form::FormController::new();
        let submitted = Rc::new(RefCell::new(None));
        let commits = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| NumberForm {
            controller: controller.clone(),
            form: form.clone(),
            submitted: submitted.clone(),
            commits: commits.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(controller.get_value(), Some(1.25));
            assert!(!controller.set_value(Some(5.), Default::default(), cx));
            assert!(controller.increment(false, Default::default(), cx));
            assert_eq!(controller.get_value(), Some(1.5));
            assert_eq!(commits.get(), 0);
            form.submit(window, cx);
            assert_eq!(submitted.borrow().as_deref(), Some("1.5"));
            form.reset(window, cx);
            assert_eq!(controller.get_value(), Some(1.25));
        });
        assert_eq!(commits.get(), 0);
    }

    #[gpui::test]
    async fn number_agent_increment_waits_for_the_owner_to_apply_a_vetoed_step(
        cx: &mut TestAppContext,
    ) {
        use crate::agent::{Access, Agent};
        use serde_json::json;
        use std::time::Duration;

        struct DeferredNumber(NumberInputController, Rc<Cell<Option<f64>>>);
        impl Render for DeferredNumber {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                let proposal = self.1.clone();
                NumberInput::new()
                    .controller(self.0.clone())
                    .default_value(5.)
                    .on_value_change(move |value, details| {
                        if details.source == ChangeSource::Agent {
                            proposal.set(value);
                            details.cancel();
                        }
                    })
                    .child(NumberInputControl::new().aria_label("Price"))
            }
        }

        let clock = cx.executor();
        let proposal = Rc::new(Cell::new(None));
        let controller = create_number_input_controller();
        let (_, cx) =
            cx.add_window_view(|_, _| DeferredNumber(controller.clone(), proposal.clone()));
        cx.run_until_parked();
        let binding = controller.binding().unwrap();
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(5);
            agent.track(&binding, Access::Interactive, cx);
            agent
        });
        let action = cx.update(|window, cx| {
            agent.update(cx, |agent, cx| {
                agent.call_in(
                    "act",
                    &json!({"steps": [{"ref": "Price", "action": "increment", "args": []}]}),
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        assert_eq!(controller.get_value(), Some(5.));
        assert_eq!(proposal.get(), Some(6.));
        clock.advance_clock(Duration::from_millis(50));
        cx.update(|_, cx| assert!(controller.set_value(proposal.take(), Default::default(), cx)));
        cx.run_until_parked();
        assert_eq!(action.await["ok"], true);
        assert_eq!(controller.get_value(), Some(6.));
    }

    #[gpui::test]
    fn number_input_uses_the_field_label_and_description(cx: &mut TestAppContext) {
        use crate::{
            agent::Control,
            field::{Field, FieldDescription, FieldLabel},
        };
        struct LabeledNumber(NumberInputController);
        impl Render for LabeledNumber {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                Field::new()
                    .child(FieldLabel::new().child("Tickets"))
                    .child(
                        NumberInput::new()
                            .controller(self.0.clone())
                            .child(NumberInputDecrement::new().aria_label("Stepping button"))
                            .child(NumberInputControl::new()),
                    )
                    .child(FieldDescription::new().child("One ticket per person"))
            }
        }
        let controller = create_number_input_controller();
        let mut view = crate::testing::mount(cx, |_, _| LabeledNumber(controller.clone()));
        let tree = view.accessibility_tree().unwrap();
        let field = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|node| &node["aria"])
            .find(|aria| aria["role"] == "SpinButton")
            .unwrap();
        assert_eq!(field["label"], "Tickets");
        assert_eq!(field["description"], "One ticket per person");
        let entity = controller.binding().unwrap();
        view.context()
            .update(|_, cx| assert_eq!(entity.read(cx).name(), ("number-input", "Tickets")));
    }

    #[gpui::test]
    fn number_input_decimal_step_reports_keyboard_press_and_release(cx: &mut TestAppContext) {
        type Sample = (
            Option<f64>,
            NumberInputValueChangeReason,
            ChangeSource,
            &'static str,
        );
        fn sample(value: Option<f64>, details: &Details) -> Sample {
            let phase = match &details.event {
                Some(NumberInputEvent::Input(InputEvent::Key(event)))
                    if event.keystroke.key == "up" =>
                {
                    "down"
                }
                Some(NumberInputEvent::KeyUp(event)) if event.keystroke.key == "up" => "up",
                _ => "other",
            };
            (value, details.reason, details.source, phase)
        }

        struct DecimalNumber {
            controller: NumberInputController,
            changes: Rc<RefCell<Vec<Sample>>>,
            commits: Rc<RefCell<Vec<Sample>>>,
        }
        impl Render for DecimalNumber {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                let changes = self.changes.clone();
                let commits = self.commits.clone();
                NumberInput::new()
                    .controller(self.controller.clone())
                    .default_value(10.1)
                    .min(10.)
                    .max(10.25)
                    .step(0.1)
                    .on_value_change(move |value, details| {
                        changes
                            .borrow_mut()
                            .push(sample(value, &details.interaction));
                    })
                    .on_value_commit(move |value, details| {
                        commits.borrow_mut().push(sample(value, details));
                    })
                    .child(NumberInputControl::new().aria_label("Quantity"))
            }
        }

        let controller = create_number_input_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let commits = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, _| DecimalNumber {
            controller: controller.clone(),
            changes: changes.clone(),
            commits: commits.clone(),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(window, cx));
        crate::testing::settle(cx);
        cx.simulate_keystrokes("up");
        assert_eq!(controller.get_value(), Some(10.2));
        assert_eq!(
            &*changes.borrow(),
            &[(
                Some(10.2),
                NumberInputValueChangeReason::StepKey,
                ChangeSource::Keyboard,
                "down"
            )]
        );
        assert!(commits.borrow().is_empty());

        let release = gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("up").unwrap(),
        };
        cx.simulate_event(release.clone());
        assert_eq!(
            &*commits.borrow(),
            &[(
                Some(10.2),
                NumberInputValueChangeReason::StepKey,
                ChangeSource::Keyboard,
                "up"
            )]
        );
        cx.simulate_keystrokes("up");
        cx.simulate_event(release);
        assert_eq!(controller.get_value(), Some(10.2));
        assert_eq!(changes.borrow().len(), 1);
        assert_eq!(commits.borrow().len(), 1);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn repeated_stepper_down_waits_for_the_original_press_to_commit(app: &mut TestAppContext) {
        use crate::field::FieldSet;
        use gpui::{MouseButton, div, prelude::*, px};
        use std::time::Duration;

        struct Quantity {
            controller: NumberInputController,
            commits: Rc<RefCell<Vec<&'static str>>>,
        }
        impl Render for Quantity {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                let commits = self.commits.clone();
                let disabled = !commits.borrow().is_empty();
                FieldSet::new().disabled(disabled).child(
                    NumberInput::new()
                        .controller(self.controller.clone())
                        .default_value(0.)
                        .on_value_commit(move |value, details| {
                            assert_eq!(value, Some(1.));
                            assert_eq!(
                                details.reason,
                                NumberInputValueChangeReason::IncrementPress
                            );
                            assert_eq!(details.source, ChangeSource::Mouse);
                            commits.borrow_mut().push(match &details.event {
                                Some(NumberInputEvent::Input(InputEvent::MouseUp(_))) => "up",
                                Some(NumberInputEvent::Input(InputEvent::MouseDown(_))) => "down",
                                Some(NumberInputEvent::Input(InputEvent::MouseMove(_))) => "move",
                                _ => "other",
                            });
                        })
                        .child(NumberInputControl::new().aria_label("Quantity"))
                        .child(
                            NumberInputIncrement::new()
                                .w(px(40.))
                                .h(px(28.))
                                .child(div().debug_selector(|| "more".into()).child("More")),
                        ),
                )
            }
        }

        for (end, event) in [
            ("release", "up"),
            ("escape", "down"),
            ("blur", "down"),
            ("move", "move"),
        ] {
            let controller = create_number_input_controller();
            let commits = Rc::new(RefCell::new(Vec::new()));
            let clock = app.executor();
            let (view, cx) = app.add_window_view(|_, _| Quantity {
                controller: controller.clone(),
                commits: commits.clone(),
            });
            cx.update(|window, _| window.activate_window());
            crate::testing::settle(cx);
            let hit = cx.debug_bounds("more").unwrap().center();
            cx.simulate_mouse_move(hit, None, Default::default());
            for _ in 0..2 {
                cx.simulate_mouse_down(hit, MouseButton::Left, Default::default());
                assert_eq!(controller.get_value(), Some(1.));
                assert!(commits.borrow().is_empty());
            }
            // GPUI observes focus changes between painted frames.
            crate::testing::settle(cx);
            match end {
                "release" => cx.simulate_mouse_up(hit, MouseButton::Left, Default::default()),
                "escape" => cx.simulate_keystrokes("escape"),
                "blur" => cx.update(|window, cx| window.blur(cx)),
                _ => cx.simulate_mouse_move(hit, None, Default::default()),
            }
            crate::testing::settle(cx);
            assert_eq!(&*commits.borrow(), &[event], "{end}");
            view.update(cx, |_, cx| cx.notify());
            crate::testing::settle(cx);
            assert!(
                controller
                    .binding()
                    .unwrap()
                    .read_with(cx, |binding, _| binding.is_disabled())
            );
            cx.simulate_mouse_up(hit, MouseButton::Left, Default::default());
            cx.simulate_mouse_down(hit, MouseButton::Left, Default::default());
            clock.advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            cx.simulate_mouse_up(hit, MouseButton::Left, Default::default());
            assert_eq!(controller.get_value(), Some(1.));
            assert_eq!(&*commits.borrow(), &[event], "{end}");
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn number_input_held_stepper_stops_on_unmount_without_commit(cx: &mut TestAppContext) {
        use gpui::{MouseButton, div, prelude::*, px};
        use std::time::Duration;

        struct Removable {
            show: bool,
            controller: NumberInputController,
            commits: Rc<Cell<usize>>,
        }
        impl Render for Removable {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
                let commits = self.commits.clone();
                div().when(self.show, |host| {
                    host.child(
                        NumberInput::new()
                            .default_value(0.)
                            .controller(self.controller.clone())
                            .on_value_commit(move |_, _| commits.set(commits.get() + 1))
                            .child(NumberInputControl::new().aria_label("Quantity"))
                            .child(
                                NumberInputIncrement::new().w(px(40.)).h(px(28.)).child(
                                    div()
                                        .debug_selector(|| "held-increment".into())
                                        .child("More"),
                                ),
                            ),
                    )
                })
            }
        }
        for held in [false, true] {
            let controller = create_number_input_controller();
            let commits = Rc::new(Cell::new(0));
            let clock = cx.executor();
            let (view, cx) = cx.add_window_view(|_, _| Removable {
                show: true,
                controller: controller.clone(),
                commits: commits.clone(),
            });
            cx.run_until_parked();
            let binding = controller.binding().unwrap();
            let hit = cx.debug_bounds("held-increment").unwrap().center();
            cx.simulate_mouse_move(hit, None, Default::default());
            cx.simulate_mouse_down(hit, MouseButton::Left, Default::default());
            assert_eq!(controller.get_value(), Some(1.));
            if held {
                clock.advance_clock(Duration::from_secs(1));
                cx.run_until_parked();
                assert!(controller.get_value().unwrap() > 1.);
            }
            let current = controller.get_value();
            view.update(cx, |view, cx| {
                view.show = false;
                cx.notify();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
            cx.simulate_mouse_up(hit, MouseButton::Left, Default::default());
            clock.advance_clock(Duration::from_secs(2));
            cx.run_until_parked();
            assert_eq!(binding.read_with(cx, |binding, _| binding.value()), current);
            assert_eq!(commits.get(), 0);
        }
    }
}
