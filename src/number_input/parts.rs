use super::{NumberInputApi, NumberInputController, NumberInputOptions, NumberInputState};
use crate::{
    kernel::{
        Attrs, Controller, PartContext, PrimitiveInstance, Scope, SlotDefinition, SlotFactory,
    },
    number::NumberOrientation,
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Window};
use std::rc::Rc;

/// Props of either step button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NumberInputButtonProps {
    /// Disables this button by itself.
    pub disabled: bool,
}

/// State of either step button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NumberInputButtonState {
    /// Current value of the input.
    pub value: Option<f64>,
    /// User input is locked.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// The field requires a value.
    pub required: bool,
    /// A scrub gesture is active.
    pub scrubbing: bool,
    /// This button cannot advance the value.
    pub disabled: bool,
    /// The value is at the last step in this button's direction.
    #[doc(alias = "atBound")]
    pub at_bound: bool,
}

/// Props of an increment button.
pub type NumberInputIncrementProps = NumberInputButtonProps;
/// Props of a decrement button.
pub type NumberInputDecrementProps = NumberInputButtonProps;
/// State of an increment button.
pub type NumberInputIncrementState = NumberInputButtonState;
/// State of a decrement button.
pub type NumberInputDecrementState = NumberInputButtonState;
/// State of the group.
pub type NumberInputGroupState = NumberInputState;
/// State of the text control.
pub type NumberInputControlState = NumberInputState;
/// State of a scrub area.
pub type NumberInputScrubAreaState = NumberInputState;
/// State of the cursor part.
pub type NumberInputScrubAreaCursorState = NumberInputState;

/// Configuration of a scrub surface.
#[derive(Clone, Debug)]
pub struct NumberInputScrubAreaProps {
    /// Drag direction.
    pub orientation: NumberOrientation,
    /// Pixels of movement per step.
    #[doc(alias = "pixelsPerStep")]
    pub pixels_per_step: f32,
    /// Connects a scrub part outside its root.
    pub controller: Option<NumberInputController>,
}

impl Default for NumberInputScrubAreaProps {
    fn default() -> Self {
        Self {
            orientation: NumberOrientation::Horizontal,
            pixels_per_step: 2.,
            controller: None,
        }
    }
}

/// Root slot of the number input.
#[derive(Debug)]
pub struct NumberInputRootPart;

impl PartSpec for NumberInputRootPart {
    type Primitive = NumberInputApi;
    type Props = ();
    type State = NumberInputState;
    fn slot() -> SlotDefinition<Self::Primitive, (), Self::State> {
        SlotDefinition::new("root", |state, _| *state)
    }
}

impl RootPart for NumberInputRootPart {
    fn rendered(
        instance: &Rc<PrimitiveInstance<NumberInputApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        NumberInputApi::mount(instance, scope, window, cx);
    }
}

/// Number input root.
pub type NumberInput = Root<NumberInputRootPart>;

impl NumberInput {
    /// Creates an empty unstyled root.
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    #[track_caller]
    #[must_use]
    pub fn new() -> Self {
        Self::from_options(NumberInputOptions::default())
    }

    /// Creates a root with the supplied options.
    #[track_caller]
    #[must_use]
    pub fn from_options(options: NumberInputOptions) -> Self {
        Self::make(options)
    }

    /// Controls its numeric value or emptiness.
    #[must_use]
    pub fn value(self, value: Option<f64>) -> Self {
        self.set(|options| options.value = Some(value))
    }

    /// Sets the initial and reset value.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, value: impl Into<Option<f64>>) -> Self {
        self.set(|options| options.default_value = Some(value.into()))
    }

    /// Connects a controller to this input.
    #[must_use]
    pub fn controller(self, controller: NumberInputController) -> Self {
        self.set(|options| options.controller = Some(controller))
    }

    /// Receives value proposals and can veto each one.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        callback: impl Fn(
            Option<f64>,
            &mut crate::kernel::ChangeDetails<
                super::NumberInputValueChangeReason,
                super::NumberInputEvent,
            >,
        ) + 'static,
    ) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(callback)))
    }

    /// Receives changes after their interaction ends.
    #[must_use]
    #[doc(alias = "onValueCommit")]
    pub fn on_value_commit(
        self,
        callback: impl Fn(Option<f64>, &super::Details) + 'static,
    ) -> Self {
        self.set(|options| options.on_value_commit = Some(Rc::new(callback)))
    }
}

macro_rules! option {
    ($(#[$attr:meta])* $name:ident: $type:ty, $doc:literal) => {
        impl NumberInput {
            #[doc = $doc]
            $(#[$attr])*
            #[must_use]
            pub fn $name(self, value: $type) -> Self {
                self.set(|options| options.$name = value)
            }
        }
    };
    ($(#[$attr:meta])* $name:ident: $type:ty => optional, $doc:literal) => {
        impl NumberInput {
            #[doc = $doc]
            $(#[$attr])*
            #[must_use]
            pub fn $name(self, value: impl Into<$type>) -> Self {
                self.set(|options| options.$name = Some(value.into()))
            }
        }
    };
}
option!(min: f64 => optional, "Sets the inclusive minimum.");
option!(max: f64 => optional, "Sets the inclusive maximum.");
option!(step: f64 => optional, "Sets the normal step.");
option!(#[doc(alias = "largeStep")] large_step: f64 => optional, "Sets the Shift and Page step.");
option!(#[doc(alias = "smallStep")] small_step: f64 => optional, "Sets the Alt step.");
option!(format: super::NumberFormatOptions => optional, "Sets the display and parsing format.");
option!(locale: gpui::SharedString => optional, "Sets the format locale.");
option!(name: gpui::SharedString => optional, "Sets the form field name.");
option!(form: gpui::SharedString => optional, "Associates the input with a form.");
option!(wheel: bool, "Allows wheel steps while the input has focus.");
option!(disabled: bool, "Disables the control.");
option!(#[doc(alias = "readOnly")] read_only: bool, "Allows focus while preventing edits.");
option!(required: bool, "Requires a value on form submission.");
option!(debug: bool, "Enables primitive diagnostics.");

macro_rules! element {
    ($name:ident, $spec:ident, $props:ty, $doc:literal) => {
        #[doc = $doc]
        pub type $name = PartElement<$spec>;

        impl PartElement<$spec> {
            #[doc = $doc]
            #[must_use]
            #[expect(clippy::new_without_default, reason = "created inside a number input")]
            pub fn new() -> Self {
                Self::with_props(<$props>::default())
            }
        }
    };
}

element!(
    NumberInputGroup,
    NumberInputGroupPart,
    (),
    "Groups the number input and its buttons."
);
element!(
    NumberInputControl,
    NumberInputControlPart,
    (),
    "Native text control for a number input."
);
element!(
    NumberInputIncrement,
    NumberInputIncrementPart,
    NumberInputButtonProps,
    "Increment button."
);
element!(
    NumberInputDecrement,
    NumberInputDecrementPart,
    NumberInputButtonProps,
    "Decrement button."
);
element!(
    NumberInputScrubArea,
    NumberInputScrubAreaPart,
    NumberInputScrubAreaProps,
    "Scrub surface for adjusting the number."
);
element!(
    NumberInputScrubAreaCursor,
    NumberInputScrubAreaCursorPart,
    (),
    "Optional cursor content while scrubbing."
);

/// Group slot specification.
#[derive(Debug)]
pub struct NumberInputGroupPart;

impl PartSpec for NumberInputGroupPart {
    type Primitive = NumberInputApi;
    type Props = ();
    type State = NumberInputGroupState;
    fn slot() -> SlotDefinition<Self::Primitive, (), Self::State> {
        SlotDefinition::new("group", |state: &NumberInputState, _| *state).attrs(
            |state: &NumberInputState, _| Attrs {
                disabled: state.disabled,
                role: Some(Role::Group),
                ..Default::default()
            },
        )
    }
}

/// Text control slot specification.
#[derive(Debug)]
pub struct NumberInputControlPart;

impl PartSpec for NumberInputControlPart {
    type Primitive = NumberInputApi;
    type Props = ();
    type State = NumberInputControlState;
    fn slot() -> SlotDefinition<Self::Primitive, (), Self::State> {
        SlotDefinition::new("control", |state: &NumberInputState, _| *state).attrs(
            |state: &NumberInputState, _| Attrs {
                disabled: state.disabled,
                ..Default::default()
            },
        )
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let form = part.instance.form.borrow().clone();
        if let Some(native) = part.instance.binding() {
            let label = part.handle.explicit_label.borrow().clone();
            let control = native.update(cx, |native, cx| {
                if let Some(label) = label {
                    native.label(label, cx);
                }
                native.control(window, cx, form)
            });
            mount.child(control).build(window, cx)
        } else {
            mount.build(window, cx)
        }
    }
}

macro_rules! button_part {
    ($part:ident, $name:ident, $slot:literal, $label:literal, $direction:literal, $bound:ident) => {
        #[doc = concat!("Slot specification for the ", $slot, " button.")]
        #[derive(Debug)]
        pub struct $part;

        impl PartSpec for $part {
            type Primitive = NumberInputApi;
            type Props = NumberInputButtonProps;
            type State = NumberInputButtonState;
            fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
                SlotDefinition::new(
                    $slot,
                    |state: &NumberInputState,
                     part: &PartContext<NumberInputApi, NumberInputButtonProps>| {
                        NumberInputButtonState {
                            value: state.value,
                            required: state.required,
                            disabled: part.props.disabled
                                || state.disabled
                                || state.read_only
                                || state.$bound,
                            read_only: state.read_only,
                            scrubbing: state.scrubbing,
                            at_bound: state.$bound,
                        }
                    },
                )
                .attrs(|state, _| Attrs {
                    role: state.disabled.then_some(Role::Button),
                    disabled: state.disabled,
                    ..Default::default()
                })
            }
            fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
                let binding = (!mount.context().props.disabled)
                    .then(|| mount.context().instance.binding())
                    .flatten();
                let label = mount.context().handle.explicit_label.borrow().clone();
                let child = mount.build(window, cx);
                if let Some(binding) = binding {
                    binding
                        .read(cx)
                        .button($direction, $label, label, child, cx)
                } else {
                    child
                }
            }
        }

        impl $name {
            /// Disables this step button.
            #[must_use]
            pub fn disabled(self, disabled: bool) -> Self {
                self.map_props(|props| props.disabled = disabled)
            }
        }
    };
}
button_part!(
    NumberInputIncrementPart,
    NumberInputIncrement,
    "increment",
    "Increase",
    true,
    increment_bound
);
button_part!(
    NumberInputDecrementPart,
    NumberInputDecrement,
    "decrement",
    "Decrease",
    false,
    decrement_bound
);

/// Scrub surface slot specification.
#[derive(Debug)]
pub struct NumberInputScrubAreaPart;
impl PartSpec for NumberInputScrubAreaPart {
    type Primitive = NumberInputApi;
    type Props = NumberInputScrubAreaProps;
    type State = NumberInputScrubAreaState;
    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
        SlotDefinition::new("scrub-area", |state, _| *state)
    }
    fn controller(props: &Self::Props) -> Option<&Controller<Self::Primitive>> {
        props.controller.as_ref().map(|controller| &controller.0)
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let binding = part.instance.binding();
        let orientation = part.props.orientation;
        let pixels = part.props.pixels_per_step;
        let surface = binding.and_then(|native| {
            native.update(cx, |native, cx| {
                native.scrub_surface(orientation, pixels, cx)
            })
        });
        let content = mount.build(window, cx);
        if let Some(surface) = surface {
            surface.child(content).into_any_element()
        } else {
            content
        }
    }
}

impl NumberInputScrubArea {
    /// Sets the axis that changes the value.
    #[must_use]
    pub fn orientation(self, orientation: NumberOrientation) -> Self {
        self.map_props(|props| props.orientation = orientation)
    }

    /// Sets the movement needed for a step.
    #[must_use]
    #[doc(alias = "pixelsPerStep")]
    pub fn pixels_per_step(self, pixels: f32) -> Self {
        self.map_props(|props| props.pixels_per_step = pixels)
    }

    /// Connects an area outside its input root.
    #[must_use]
    pub fn controller(self, controller: NumberInputController) -> Self {
        self.map_props(|props| props.controller = Some(controller))
    }
}

/// Cursor part specification.
#[derive(Debug)]
pub struct NumberInputScrubAreaCursorPart;
impl PartSpec for NumberInputScrubAreaCursorPart {
    type Primitive = NumberInputApi;
    type Props = ();
    type State = NumberInputScrubAreaCursorState;
    fn slot() -> SlotDefinition<Self::Primitive, (), Self::State> {
        SlotDefinition::new("scrub-area-cursor", |state: &NumberInputState, _| *state)
            .present(|state: &NumberInputState, _| state.scrubbing)
    }
}

pub(super) fn slots() -> SlotFactory<NumberInputApi> {
    SlotFactory::default()
        .slot(NumberInputRootPart::slot())
        .slot(NumberInputGroupPart::slot())
        .slot(NumberInputControlPart::slot())
        .slot(NumberInputIncrementPart::slot())
        .slot(NumberInputDecrementPart::slot())
        .slot(NumberInputScrubAreaPart::slot())
        .slot(NumberInputScrubAreaCursorPart::slot())
}
