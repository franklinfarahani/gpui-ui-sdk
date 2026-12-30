#![doc(alias = "date-input")]
//! Upstream `components/date-input/{date-input,time-input}.ts`.
//! Compose `DateInput::new().child(DateInputSegment::new("day"))`.
//! GPUI uses a native segmented editor and submits through the form registry.

mod editor;
mod locale;

use crate::{
    calendar::DateMatchers,
    field::{Around, FieldProps},
    form::FormApi,
    foundation::forms::{Control, FormData, Validity, ValidityKey},
    kernel::{
        Attrs, ChangeDetails, ChangeOptions, ChangeSource, Controller, EventDetails, Focusable,
        InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance, PropKind,
        PropSchema, Scope, SlotDefinition, SlotFactory, create_controller, dispatch, elements,
    },
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, AppContext, Entity, IntoElement, MouseButton, Role, SharedString,
    Subscription, Window, canvas, prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

pub use editor::{DateInputGranularity, DateInputValueChangeReason, HourCycle};
use editor::{DateInputOptions as EditorOptions, DateInputProblem, Field, SegmentedInput};

/// Precision of a clock without a date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeInputGranularity {
    /// Hours only.
    #[doc(alias = "hour")]
    Hour,
    /// Hours and minutes.
    #[default]
    #[doc(alias = "minute")]
    Minute,
    /// Hours, minutes and seconds.
    #[doc(alias = "second")]
    Second,
}

/// Overrides the cause of a value request.
pub type DateInputChangeOptions = ChangeOptions<DateInputValueChangeReason, InputEvent>;
/// Overrides the cause of a clock value request.
pub type TimeInputChangeOptions = ChangeOptions<DateInputValueChangeReason, InputEvent>;
/// Why a clock value changed.
pub type TimeInputValueChangeReason = DateInputValueChangeReason;

type OnChange =
    Rc<dyn Fn(Option<SharedString>, &mut ChangeDetails<DateInputValueChangeReason, InputEvent>)>;

/// Options for either kind of segmented input.
#[derive(Clone)]
pub struct SegmentedOptions<const DATE: bool, G: SegmentedGranularity> {
    /// Owner-provided value. The inner `None` controls an empty input.
    pub value: Option<Option<SharedString>>,
    /// Initial value for an uncontrolled input and its reset value.
    /// The outer `None` omits the default. The inner `None` supplies an empty default.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Option<SharedString>>,
    /// Called with the proposed ISO value and cancellable details.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<OnChange>,
    /// Smallest visible unit.
    pub granularity: G,
    /// Override the locale's clock.
    #[doc(alias = "hourCycle")]
    pub hour_cycle: Option<HourCycle>,
    /// Earliest allowed ISO value.
    pub min: Option<SharedString>,
    /// Latest allowed ISO value.
    pub max: Option<SharedString>,
    /// Calendar dates to reject.
    pub unavailable: Rc<DateMatchers>,
    /// Language for the date order, separators and default hour cycle.
    pub locale: Option<SharedString>,
    /// Prevents focus and user changes.
    pub disabled: bool,
    /// Prevents user changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Requires a value for form submission.
    pub required: bool,
    /// Name in form data.
    pub name: Option<SharedString>,
    /// Explicit owning form.
    pub form: Option<SharedString>,
    /// External imperative handle.
    pub controller: Option<SegmentedController<DATE, G>>,
    /// Enables primitive diagnostics.
    pub debug: bool,
    field: FieldProps,
}

impl<const DATE: bool, G: SegmentedGranularity> Default for SegmentedOptions<DATE, G> {
    fn default() -> Self {
        Self {
            value: None,
            default_value: None,
            on_value_change: None,
            granularity: G::default(),
            hour_cycle: None,
            min: None,
            max: None,
            unavailable: Rc::default(),
            locale: None,
            disabled: false,
            read_only: false,
            required: false,
            name: None,
            form: None,
            controller: None,
            debug: false,
            field: FieldProps::default(),
        }
    }
}

impl<const DATE: bool, G: SegmentedGranularity + std::fmt::Debug> std::fmt::Debug
    for SegmentedOptions<DATE, G>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentedOptions")
            .field("granularity", &self.granularity)
            .field("locale", &self.locale)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl<const DATE: bool, G: SegmentedGranularity> SegmentedOptions<DATE, G> {
    fn native_options(&self) -> EditorOptions {
        let locale = crate::text::locale_of(self.locale.as_deref(), None);
        let mut settings = EditorOptions::from_intl(locale);
        settings.granularity = Some(self.granularity.precision());
        if let Some(clock) = self.hour_cycle {
            settings.hour_cycle = clock;
        }
        settings.disabled = self.disabled || self.field.disabled;
        settings.read_only = self.read_only;
        settings.required = self.required;
        if DATE && !self.unavailable.is_empty() {
            let unavailable = self.unavailable.clone();
            settings.unavailable = Some(Rc::new(move |date| {
                unavailable.iter().any(|matcher| matcher.matches(date))
            }));
        }

        settings.min = self
            .min
            .as_deref()
            .and_then(SegmentedInput::<DATE>::parse_iso);
        settings.max = self
            .max
            .as_deref()
            .and_then(SegmentedInput::<DATE>::parse_iso);
        settings
    }

    fn detached_editor(&self, value: Option<&str>) -> SegmentedInput<DATE> {
        SegmentedInput::<DATE>::detached(
            self.native_options(),
            value.and_then(SegmentedInput::<DATE>::parse_iso),
        )
    }

    fn projection(&self, value: Option<&str>) -> DateInputState {
        self.detached_editor(value).projection()
    }

    fn initial_value(&self, value: Option<&str>) -> Option<SharedString> {
        self.detached_editor(Some(value?))
            .iso_value()
            .map(Into::into)
    }
}

/// Options for the date input.
pub type DateInputOptions = SegmentedOptions<true, DateInputGranularity>;
/// Options for the time input.
pub type TimeInputOptions = SegmentedOptions<false, TimeInputGranularity>;

/// Shared conversion for the two precision enums.
#[diagnostic::on_unimplemented(
    message = "use DateInputGranularity for a date input or TimeInputGranularity for a time input"
)]
pub trait SegmentedGranularity: Copy + Default + std::fmt::Debug + PartialEq + 'static {
    /// Precision recognized by the native editor.
    fn precision(self) -> DateInputGranularity;
}
impl SegmentedGranularity for DateInputGranularity {
    fn precision(self) -> Self {
        self
    }
}
impl SegmentedGranularity for TimeInputGranularity {
    fn precision(self) -> DateInputGranularity {
        match self {
            Self::Hour => DateInputGranularity::Hour,
            Self::Minute => DateInputGranularity::Minute,
            Self::Second => DateInputGranularity::Second,
        }
    }
}

/// Kind of segment displayed in an input.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DateInputSegmentType {
    /// Year.
    #[doc(alias = "year")]
    Year,
    /// Month.
    #[doc(alias = "month")]
    Month,
    /// Day.
    #[doc(alias = "day")]
    Day,
    /// Hour.
    #[doc(alias = "hour")]
    Hour,
    /// Minute.
    #[doc(alias = "minute")]
    Minute,
    /// Second.
    #[doc(alias = "second")]
    Second,
    /// The before or after noon indicator.
    #[doc(alias = "dayPeriod")]
    DayPeriod,
    /// A separator.
    #[default]
    #[doc(alias = "literal")]
    Literal,
}

/// Kind of clock segment.
pub type TimeInputSegmentType = DateInputSegmentType;

impl From<Field> for DateInputSegmentType {
    fn from(field: Field) -> Self {
        match field {
            Field::Year => Self::Year,
            Field::Month => Self::Month,
            Field::Day => Self::Day,
            Field::Hour => Self::Hour,
            Field::Minute => Self::Minute,
            Field::Second => Self::Second,
            Field::Period => Self::DayPeriod,
        }
    }
}

fn field_key(field: Field) -> &'static str {
    match field {
        Field::Year => "year",
        Field::Month => "month",
        Field::Day => "day",
        Field::Hour => "hour",
        Field::Minute => "minute",
        Field::Second => "second",
        Field::Period => "dayPeriod",
    }
}

/// Content and bounds of one segment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DateInputSegmentData {
    /// Stable key of this segment.
    pub key: SharedString,
    /// Kind of segment.
    pub r#type: DateInputSegmentType,
    /// Entered text or the literal separator.
    pub text: SharedString,
    /// Accessible description of the unit.
    pub label: SharedString,
    /// Current number, when filled.
    pub value: Option<i32>,
    /// Inclusive lower bound for editing.
    pub min: Option<i32>,
    /// Inclusive upper bound for editing.
    pub max: Option<i32>,
    /// Whether the segment is empty.
    pub empty: bool,
    /// Whether the segment can hold an entered value.
    pub editable: bool,
}

/// Content and bounds of one clock segment.
pub type TimeInputSegmentData = DateInputSegmentData;

/// State of one rendered segment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DateInputSegmentState {
    /// Stable key of this segment.
    pub key: SharedString,
    /// Kind of segment.
    pub r#type: DateInputSegmentType,
    /// Visible content.
    pub text: SharedString,
    /// Accessible description of the unit.
    pub label: SharedString,
    /// Current number, when filled.
    pub value: Option<i32>,
    /// Inclusive lower bound.
    pub min: Option<i32>,
    /// Inclusive upper bound.
    pub max: Option<i32>,
    /// Whether the segment is empty.
    pub empty: bool,
    /// Whether this is an editable unit.
    pub editable: bool,
    /// Whether the input is disabled.
    pub disabled: bool,
    /// Whether the input is read only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the input fails validation.
    pub invalid: bool,
}

/// State of one rendered clock segment.
pub type TimeInputSegmentState = DateInputSegmentState;

/// Rendered input state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DateInputState {
    /// Canonical ISO value, when complete.
    pub value: Option<SharedString>,
    /// Segments in display order.
    pub segments: Vec<DateInputSegmentData>,
    /// Whether the input is disabled.
    pub disabled: bool,
    /// Whether the input is read only.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the input fails validation.
    pub invalid: bool,
}

/// Rendered clock state.
pub type TimeInputState = DateInputState;

/// Properties of a segment.
#[derive(Clone, Debug, Default)]
pub struct DateInputSegmentProps {
    /// Key of a segment in the root state.
    pub segment: SharedString,
}

/// Properties of a clock segment.
pub type TimeInputSegmentProps = DateInputSegmentProps;

/// Core API shared by date and time inputs.
#[derive(Debug)]
pub struct SegmentedApi<const DATE: bool, G: SegmentedGranularity> {
    context: PrimitiveContext<Self>,
    editor: RefCell<Option<(Entity<SegmentedInput<DATE>>, Subscription)>>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
    problem: Cell<Option<DateInputProblem>>,
    initial: RefCell<Option<SharedString>>,
}

/// API of a date input.
pub type DateInputApi = SegmentedApi<true, DateInputGranularity>;
/// API of a time input.
pub type TimeInputApi = SegmentedApi<false, TimeInputGranularity>;
/// Definition of the date input primitive.
pub type DateInputPrimitive = SegmentedApi<true, DateInputGranularity>;
/// Definition of the time input primitive.
pub type TimeInputPrimitive = SegmentedApi<false, TimeInputGranularity>;

impl<const DATE: bool, G: SegmentedGranularity> Primitive for SegmentedApi<DATE, G> {
    const NAME: &'static str = if DATE { "date-input" } else { "time-input" };
    type Options = SegmentedOptions<DATE, G>;
    type State = DateInputState;
    type Key = ();

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }
    fn state(options: &Self::Options) -> Self::State {
        options.projection(
            options
                .value
                .as_ref()
                .or(options.default_value.as_ref())
                .and_then(Option::as_deref),
        )
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let options = context.options();
        Self {
            context: context.clone(),
            editor: RefCell::default(),
            form: RefCell::default(),
            problem: Cell::default(),
            initial: RefCell::new(
                options.initial_value(options.default_value.as_ref().and_then(Option::as_deref)),
            ),
        }
    }
    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let options = context.options();
        if let Some(initial) = &options.default_value {
            self.initial
                .replace(options.initial_value(initial.as_deref()));
        }
        if self.native().is_some() {
            return;
        }
        let state = context.store().get();
        let value = options.value.as_ref().unwrap_or(&state.value);
        let next = options.projection(value.as_deref());
        context
            .store()
            .update(vec![()], false, |state| *state = next);
    }
}

impl<const DATE: bool, G: SegmentedGranularity> SegmentedApi<DATE, G> {
    /// Schema of the input's options.
    #[must_use]
    pub fn options() -> PropSchema {
        let schema = PropSchema::default()
            .with("min", PropKind::String)
            .with("max", PropKind::String)
            .with("granularity", PropKind::String)
            .with("hourCycle", PropKind::String)
            .with("onValueChange", PropKind::Callback)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
            .with("value", PropKind::String)
            .with("defaultValue", PropKind::String)
            .with("locale", PropKind::String)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean);
        if DATE {
            schema.with("unavailable", PropKind::List)
        } else {
            schema
        }
    }

    /// Slot definitions of the input.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(SegmentedRootPart::<DATE, G>::slot())
            .slot(SegmentedSegmentPart::<DATE, G>::slot())
    }

    /// The complete canonical value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.context.store().get().value
    }

    fn native(&self) -> Option<Entity<SegmentedInput<DATE>>> {
        self.editor
            .borrow()
            .as_ref()
            .map(|(editor, _)| editor.clone())
    }

    /// Requests a new complete value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<&str>,
        options: DateInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        let Some(editor) = self.native() else {
            let current = self.context.store().get();
            let owner = self.context.options();
            let next = owner.projection(value);
            if value.is_some() && next.value.is_none() {
                return false;
            }
            if next.value != current.value
                && let Some(callback) = &owner.on_value_change
            {
                let source = options
                    .event
                    .as_ref()
                    .map_or(ChangeSource::Programmatic, InputEvent::source);
                let details = EventDetails {
                    reason: options
                        .reason
                        .unwrap_or(DateInputValueChangeReason::Imperative),
                    source,
                    event: options.event,
                };
                if dispatch(&next.value, details, |value, details| {
                    callback(value.clone(), details)
                }) {
                    return false;
                }
            }
            if owner.value.is_none() {
                self.context
                    .store()
                    .update(vec![()], false, |state| *state = next);
            }
            return true;
        };
        let accepted = editor.update(cx, |editor, cx| {
            let parsed = match value {
                Some(value) => {
                    let Some(parsed) = SegmentedInput::<DATE>::parse_iso(value) else {
                        return false;
                    };
                    Some(parsed)
                }
                None => None,
            };
            editor.event = options.event;
            let accepted = editor
                .replace_value(
                    parsed,
                    options
                        .reason
                        .unwrap_or(DateInputValueChangeReason::Imperative),
                    false,
                    cx,
                )
                .is_ok();
            editor.event = None;
            accepted
        });
        self.project(&editor, cx);
        accepted
    }

    /// Clears the input.
    pub fn clear(&self, options: DateInputChangeOptions, cx: &mut App) -> bool {
        self.set_value(None, options, cx)
    }

    /// Focuses the requested segment or the first editable segment.
    pub fn focus(&self, segment: Option<&str>, window: &mut Window, cx: &mut App) {
        let Some(editor) = self.native() else { return };
        let editor = editor.read(cx);
        if editor.disabled() {
            return;
        }
        let parts = elements(&self.context, "segment");
        if let Some(part) = parts.iter().find(|part| {
            segment.is_none_or(|segment| part.key().as_str() == segment)
                && editor
                    .layout
                    .iter()
                    .any(|field| field_key(*field) == part.key().as_str())
        }) {
            part.focus().focus(window, cx);
        }
    }

    fn project(&self, editor: &Entity<SegmentedInput<DATE>>, cx: &mut App) {
        let editor = editor.read(cx);
        let projection = editor.projection();
        self.problem.set(if editor.editable() {
            editor.problem()
        } else {
            None
        });
        if self
            .context
            .store()
            .update(vec![()], false, |state| *state = projection)
        {
            self.context.notify(cx);
        }
    }
}

/// Handle for a date or time input.
#[derive(Clone, Debug)]
pub struct SegmentedController<const DATE: bool, G: SegmentedGranularity>(
    Controller<SegmentedApi<DATE, G>>,
);

/// Handle for a date input.
pub type DateInputController = SegmentedController<true, DateInputGranularity>;
/// Handle for a time input.
pub type TimeInputController = SegmentedController<false, TimeInputGranularity>;

/// Creates a date input controller.
#[must_use]
#[doc(alias = "createDateInputController")]
pub fn create_date_input_controller() -> DateInputController {
    SegmentedController(create_controller())
}

/// Creates a time input controller.
#[must_use]
#[doc(alias = "createTimeInputController")]
pub fn create_time_input_controller() -> TimeInputController {
    SegmentedController(create_controller())
}

impl<const DATE: bool, G: SegmentedGranularity> SegmentedController<DATE, G> {
    /// The current complete value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.0.instance()?.get_value()
    }

    /// Proposes a new value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<&str>,
        options: DateInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setValue")
            .is_some_and(|instance| instance.set_value(value, options, cx))
    }

    /// Empties the input.
    pub fn clear(&self, options: DateInputChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("clear")
            .is_some_and(|instance| instance.clear(options, cx))
    }

    /// Focuses the requested segment or the first one.
    pub fn focus(&self, segment: Option<&str>, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.for_action("focus") {
            instance.api().focus(segment, window, cx);
        }
    }
}

type Part<const DATE: bool, G, P = ()> = PartContext<SegmentedApi<DATE, G>, P>;

/// Native root slot definition.
#[derive(Debug)]
pub struct SegmentedRootPart<const DATE: bool, G>(std::marker::PhantomData<G>);

impl<const DATE: bool, G: SegmentedGranularity> PartSpec for SegmentedRootPart<DATE, G> {
    type Primitive = SegmentedApi<DATE, G>;
    type Props = ();
    type State = DateInputState;
    fn slot() -> SlotDefinition<Self::Primitive, (), Self::State> {
        SlotDefinition::new("root", |state: &DateInputState, _: &Part<DATE, G>| {
            state.clone()
        })
        .attrs(|state, part| {
            let options = part.instance.context.options();
            let field = &options.field;
            let invalid = field
                .invalid_override
                .unwrap_or(state.invalid || field.invalid);
            let description = match (invalid, &field.description) {
                (true, Some(message)) => Some(format!("Invalid value. {message}").into()),
                (true, None) => Some("Invalid value".into()),
                (false, message) => message.clone(),
            };
            Attrs {
                role: Some(Role::Group),
                label: field.label.clone(),
                disabled: state.disabled,
                invalid,
                description,
                ..Default::default()
            }
        })
        .on_mouse_down(|part, event, window, cx| {
            let state = part.instance.context.store().get();
            if state.disabled || state.read_only {
                return;
            }
            let position = event.position;
            let parts = part.instance.context.parts();
            let nearby = state
                .segments
                .iter()
                .filter(|segment| segment.editable)
                .filter_map(|segment| {
                    let handle = parts.get("segment", segment.key.as_str())?;
                    let bounds = handle.bounds()?;
                    let distance = (bounds.left() - position.x)
                        .max(position.x - bounds.right())
                        .max(gpui::px(0.));
                    Some((distance, handle))
                })
                .min_by(|first, second| {
                    first
                        .0
                        .partial_cmp(&second.0)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            if let Some((_, handle)) = nearby {
                handle.focus().focus(window, cx);
            }
        })
        .on_key_down(|part, event, window, cx| {
            if event.keystroke.key != "enter" || window.default_prevented() {
                return;
            }
            let Some(editor) = part.instance.native() else {
                return;
            };
            if editor.read(cx).composition.is_some() || editor.read(cx).disabled() {
                return;
            }
            let form = part.instance.form.borrow().upgrade();
            if let Some(form) = form {
                if !event.is_held && !event.keystroke.modifiers.modified() {
                    part.instance.project(&editor, cx);
                }
                form.submit_on_enter(event, window, cx);
            }
        })
    }
}

impl<const DATE: bool, G: SegmentedGranularity> RootPart for SegmentedRootPart<DATE, G> {
    fn rendered(
        instance: &Rc<PrimitiveInstance<Self::Primitive>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = instance.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        if around.props() != options.field {
            let mut next = (*options).clone();
            next.field = around.props();
            instance.set_options(next);
        }
        instance
            .form
            .replace(around.form().as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join(instance.clone());

        let options = instance.context.options();
        let settings = options.native_options();
        let previous = instance.native();
        let recreate = previous.as_ref().is_none_or(|editor| {
            let old = &editor.read(cx).options;
            old.locale_tag != settings.locale_tag
                || old.granularity != settings.granularity
                || old.format != settings.format
                || old.hour_cycle != settings.hour_cycle
        });
        let editor_settings = settings.clone();
        let editor = if recreate {
            let carried = match previous.as_ref() {
                Some(editor) => editor.read(cx).iso_value().map(Into::into),
                None => instance.get_value(),
            };
            let editor = cx.new(|cx| SegmentedInput::new("", None, settings, window, cx));
            let weak = Rc::downgrade(instance);
            let observe = cx.observe(&editor, move |editor, cx| {
                if let Some(instance) = weak.upgrade() {
                    instance.project(&editor, cx);
                }
            });
            instance.editor.replace(Some((editor.clone(), observe)));
            editor.update(cx, |editor, cx| {
                let initial = instance
                    .initial
                    .borrow()
                    .as_deref()
                    .and_then(SegmentedInput::<DATE>::parse_iso);
                let weak = Rc::downgrade(instance);
                editor.segment_order = Some(Rc::new(move || {
                    weak.upgrade().map_or_else(Vec::new, |instance| {
                        elements(&instance.context, "segment")
                            .iter()
                            .map(|part| part.key().clone())
                            .collect()
                    })
                }));
                let value = carried
                    .as_deref()
                    .and_then(SegmentedInput::<DATE>::parse_iso);
                editor.initialize(initial, value);
                if let Some(previous) = previous.as_ref() {
                    editor.carry_compatible_draft_from(previous.read(cx));
                }
            });
            editor
        } else {
            previous.expect("the existing editor is reusable")
        };
        editor.update(cx, |editor, cx| {
            editor.options = editor_settings;

            if let Some(value) = &options.value {
                let value = value.as_deref().and_then(SegmentedInput::<DATE>::parse_iso);
                editor.set_controlled_value(value, cx);
            } else if editor.controlled {
                editor.release_controlled_value();
            }
            let precision = SegmentedInput::<DATE>::precision(&editor.options);
            let callback = options.on_value_change.clone();
            editor.on_value_change(move |value, details| {
                if let Some(callback) = &callback {
                    callback(value.map(|value| value.iso(precision).into()), details);
                }
            });
        });
        instance.project(&editor, cx);
    }
}

impl<const DATE: bool, G: SegmentedGranularity> Control
    for PrimitiveInstance<SegmentedApi<DATE, G>>
{
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context.parts().get("root", "")
    }
    fn disabled(&self) -> bool {
        self.context.store().get().disabled
    }
    fn required(&self) -> bool {
        self.context.options().required
    }
    fn validity(&self) -> Validity {
        let Some(problem) = self.problem.get() else {
            return Validity::default();
        };
        let flag = match problem {
            DateInputProblem::Partial => ValidityKey::BadInput,
            DateInputProblem::Required => ValidityKey::ValueMissing,
            DateInputProblem::Underflow => ValidityKey::RangeUnderflow,
            DateInputProblem::Overflow => ValidityKey::RangeOverflow,
            DateInputProblem::Unavailable => ValidityKey::CustomError,
        };
        let options = self.context.options();
        Validity {
            flags: vec![flag],
            message: problem.message::<DATE>(options.min.as_deref(), options.max.as_deref()),
        }
    }
    fn entries(&self, data: &mut FormData) {
        let options = self.context.options();
        if let Some(name) = options.name.clone().or_else(|| options.field.name.clone()) {
            data.append(name, self.get_value().unwrap_or_default());
        }
    }
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(None, window, cx);
    }
    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.native().is_some_and(|editor| {
            editor
                .read(cx)
                .focus
                .iter()
                .any(|focus| focus.is_focused(window))
        })
    }
    fn before_submit(&self, _: &mut Window, cx: &mut App) {
        if let Some(editor) = self.native() {
            editor.update(cx, |editor, cx| editor.flush(cx));
            self.project(&editor, cx);
        }
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_none() || options.default_value.is_some() {
            let initial = self.initial.borrow().clone();
            self.set_value(
                initial.as_deref(),
                DateInputChangeOptions {
                    reason: Some(DateInputValueChangeReason::Reset),
                    ..Default::default()
                },
                cx,
            );
        }
    }
}

/// Date input root.
pub type DateInput = Root<SegmentedRootPart<true, DateInputGranularity>>;
/// Time input root.
pub type TimeInput = Root<SegmentedRootPart<false, TimeInputGranularity>>;

impl<const DATE: bool, G: SegmentedGranularity> Root<SegmentedRootPart<DATE, G>> {
    /// Creates an unstyled input root.
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    #[track_caller]
    #[must_use]
    pub fn new() -> Self {
        Self::from_options(SegmentedOptions::default())
    }

    /// Controls the value, including when it is empty.
    #[must_use]
    pub fn value(self, value: Option<SharedString>) -> Self {
        self.set(|options| options.value = Some(value))
    }

    /// Initial value for an uncontrolled input.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.default_value = Some(Some(value.into())))
    }

    /// Sets an explicitly empty default, including for a controlled reset.
    #[must_use]
    pub fn clear_default_value(self) -> Self {
        self.set(|options| options.default_value = Some(None))
    }

    /// Smallest visible unit.
    #[must_use]
    pub fn granularity(self, value: G) -> Self {
        self.set(|options| options.granularity = value)
    }

    /// Uses this clock instead of the locale default.
    #[must_use]
    #[doc(alias = "hourCycle")]
    pub fn hour_cycle(self, value: HourCycle) -> Self {
        self.set(|options| options.hour_cycle = Some(value))
    }

    /// Locale for formatting.
    #[must_use]
    pub fn locale(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.locale = Some(value.into()))
    }

    /// Earliest allowed value.
    #[must_use]
    pub fn min(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.min = Some(value.into()))
    }

    /// Latest allowed value.
    #[must_use]
    pub fn max(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.max = Some(value.into()))
    }

    /// Prevents focus and user changes.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|options| options.disabled = value)
    }

    /// Prevents user changes.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(self, value: bool) -> Self {
        self.set(|options| options.read_only = value)
    }

    /// Requires a value for submission.
    #[must_use]
    pub fn required(self, value: bool) -> Self {
        self.set(|options| options.required = value)
    }

    /// Form entry name.
    #[must_use]
    pub fn name(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.name = Some(value.into()))
    }

    /// External form name.
    #[must_use]
    pub fn form(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.form = Some(value.into()))
    }

    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, value: bool) -> Self {
        self.set(|options| options.debug = value)
    }

    /// Attaches an external handle.
    #[must_use]
    pub fn controller(self, value: SegmentedController<DATE, G>) -> Self {
        self.set(|options| options.controller = Some(value))
    }

    /// Installs a cancellable value callback.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        value: impl Fn(Option<SharedString>, &mut ChangeDetails<DateInputValueChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(value)))
    }

    /// Creates an input with these options.
    #[track_caller]
    #[must_use]
    pub fn from_options(options: SegmentedOptions<DATE, G>) -> Self {
        Self::make(options)
    }
}

impl DateInput {
    /// Marks dates that cannot be entered as valid values.
    #[must_use]
    pub fn unavailable(self, value: impl Into<Rc<DateMatchers>>) -> Self {
        self.set(|options| options.unavailable = value.into())
    }
}

/// Native segment slot definition.
#[derive(Debug)]
pub struct SegmentedSegmentPart<const DATE: bool, G>(std::marker::PhantomData<G>);

impl<const DATE: bool, G: SegmentedGranularity> PartSpec for SegmentedSegmentPart<DATE, G> {
    type Primitive = SegmentedApi<DATE, G>;
    type Props = DateInputSegmentProps;
    type State = DateInputSegmentState;

    fn key(props: &Self::Props, _: &Scope) -> SharedString {
        props.segment.clone()
    }

    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State> {
        SlotDefinition::new(
            "segment",
            |state: &DateInputState, part: &Part<DATE, G, DateInputSegmentProps>| {
                let segment = state
                    .segments
                    .iter()
                    .find(|segment| segment.key == part.props.segment)
                    .cloned()
                    .unwrap_or_default();
                DateInputSegmentState {
                    key: segment.key,
                    r#type: segment.r#type,
                    text: segment.text,
                    label: segment.label,
                    value: segment.value,
                    min: segment.min,
                    max: segment.max,
                    empty: segment.empty,
                    editable: segment.editable,
                    disabled: state.disabled,
                    read_only: state.read_only,
                    invalid: state.invalid,
                }
            },
        )
        .attrs(|state, part| {
            let segment = state
                .segments
                .iter()
                .find(|segment| segment.key == part.props.segment);
            let editable = segment.is_some_and(|segment| segment.editable);
            Attrs {
                role: editable.then_some(Role::SpinButton),
                numeric_range: segment.filter(|_| editable).and_then(|segment| {
                    Some((
                        f64::from(segment.min?),
                        f64::from(segment.max?),
                        segment.value.map(f64::from),
                    ))
                }),
                label: segment
                    .filter(|_| editable)
                    .map(|segment| segment.label.clone()),
                value: segment.filter(|_| editable).map(|segment| {
                    if segment.empty {
                        "Empty".into()
                    } else {
                        segment.text.clone()
                    }
                }),
                disabled: editable && state.disabled,
                hidden: !editable,
                description: (editable && state.read_only).then(|| "Read only".into()),
                ..Default::default()
            }
        })
        .focusable(|state, part| {
            if !state.disabled
                && state
                    .segments
                    .iter()
                    .any(|segment| segment.key == part.props.segment && segment.editable)
            {
                Focusable::Tab
            } else {
                Focusable::No
            }
        })
        .on_mouse_down(|part, event, window, cx| {
            if event.button == MouseButton::Left && !part.instance.context.store().get().disabled {
                let Some(editor) = part.instance.native() else {
                    return;
                };
                if editor
                    .read(cx)
                    .layout
                    .iter()
                    .any(|field| field_key(*field) == part.props.segment.as_str())
                {
                    part.handle.focus().focus(window, cx);
                }
            }
        })
        .on_key_down(|part, event, window, cx| {
            let Some(editor) = part.instance.native() else {
                return;
            };
            editor.update(cx, |editor, cx| {
                if let Some(index) = editor
                    .layout
                    .iter()
                    .position(|field| field_key(*field) == part.props.segment.as_str())
                {
                    editor.event = Some(InputEvent::Key(event.clone()));
                    editor.key(index, event, window, cx);
                    editor.event = None;
                }
            });
        })
    }

    fn bind(
        part: &Part<DATE, G, DateInputSegmentProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(editor) = part.instance.native() else {
            return;
        };
        editor.update(cx, |editor, cx| {
            if let Some(index) = editor
                .layout
                .iter()
                .position(|field| field_key(*field) == part.props.segment.as_str())
            {
                editor.focus_segment(index, part.handle.focus(), window, cx);
            }
        });
    }

    fn children(
        _: &Part<DATE, G, DateInputSegmentProps>,
        state: &Self::State,
    ) -> Option<AnyElement> {
        Some(segment_display(state).into_any_element())
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let editor = part.instance.native();
        let focus = part.handle.focus().clone();
        let enable_input = editor.as_ref().is_some_and(|editor| {
            let editor = editor.read(cx);
            editor.editable()
                && editor
                    .layout
                    .iter()
                    .any(|field| field_key(*field) == part.props.segment.as_str())
        });
        let segment = mount.build(window, cx);
        let Some(editor) = editor.filter(|_| enable_input) else {
            return segment;
        };
        gpui::div()
            .relative()
            .child(segment)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        window.handle_input(
                            &focus,
                            gpui::ElementInputHandler::new(bounds, editor),
                            cx,
                        );
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }
}

fn segment_display(state: &DateInputSegmentState) -> SharedString {
    if state.editable && state.empty {
        if state.r#type == DateInputSegmentType::Year {
            "––––".into()
        } else {
            "––".into()
        }
    } else {
        state.text.clone()
    }
}

/// One date input segment.
pub type DateInputSegment = PartElement<SegmentedSegmentPart<true, DateInputGranularity>>;
/// One time input segment.
pub type TimeInputSegment = PartElement<SegmentedSegmentPart<false, TimeInputGranularity>>;

impl<const DATE: bool, G: SegmentedGranularity> PartElement<SegmentedSegmentPart<DATE, G>> {
    /// Creates the part corresponding to a key in the root's segment state.
    #[must_use]
    pub fn new(segment: impl Into<SharedString>) -> Self {
        Self::with_props(DateInputSegmentProps {
            segment: segment.into(),
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext};

    struct View(DateInputController);

    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            DateInput::from_options(DateInputOptions {
                controller: Some(self.0.clone()),
                default_value: Some(Some("2024-02-29".into())),
                locale: Some("en-GB".into()),
                on_value_change: Some(Rc::new(|value, details| {
                    if value.as_deref() == Some("2025-03-01") {
                        details.cancel();
                    }
                })),
                ..Default::default()
            })
            .with_state(|root, state| {
                root.children(
                    state
                        .segments
                        .iter()
                        .map(|segment| DateInputSegment::new(segment.key.clone())),
                )
            })
        }
    }

    #[gpui::test]
    fn date_segment_placeholders_stay_out_of_the_agent_snapshot(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            SegmentedInput::<true>::new("Due", None, EditorOptions::default(), window, cx)
        });
        cx.update(|_, cx| {
            let agent = cx.new(|_| crate::agent::Agent::default());
            agent.update(cx, |agent, cx| {
                agent.track(&editor, crate::agent::Access::default(), cx);
            });
            let components = agent.read(cx).snapshot(cx);
            let due = components
                .iter()
                .find(|component| component.label == "Due")
                .unwrap();
            assert_eq!(due.state.value, serde_json::Value::Null);
            assert!(!due.state.properties.contains_key("placeholder"));

            let state = editor.read(cx).projection();
            for (key, placeholder) in [("day", "––"), ("year", "––––")] {
                let segment = state
                    .segments
                    .iter()
                    .find(|segment| segment.key == key)
                    .unwrap();
                assert!(segment.text.is_empty());
                let part = DateInputSegmentState {
                    r#type: segment.r#type,
                    empty: segment.empty,
                    editable: segment.editable,
                    text: segment.text.clone(),
                    ..Default::default()
                };
                assert_eq!(segment_display(&part), placeholder);
            }
        });
    }

    #[test]
    fn intl_layouts_use_localized_labels_literals_clock_and_gregorian_year() {
        let clock = TimeInputOptions {
            locale: Some("zh-Hant-TW".into()),
            ..Default::default()
        };
        let state = clock.projection(Some("14:05"));
        let first = &state.segments[0];
        assert_eq!(first.key, "dayPeriod");
        assert_eq!(first.text, "下午");

        let clock = TimeInputOptions {
            locale: Some("fr-CA-u-hc-h23".into()),
            ..Default::default()
        };
        let state = clock.projection(Some("14:05"));
        assert_eq!(state.segments[0].text, "14");
        assert_eq!(state.segments[0].label, "heure");
        assert_eq!(state.segments[1].key, "literal-0");
        assert_eq!(state.segments[1].text, " h ");
        assert!(
            state
                .segments
                .iter()
                .all(|segment| segment.key != "dayPeriod")
        );

        let date = DateInputOptions {
            locale: Some("th-TH-u-ca-buddhist".into()),
            ..Default::default()
        };
        let state = date.projection(Some("2024-02-29"));
        let year = state
            .segments
            .iter()
            .find(|segment| segment.key == "year")
            .expect("year");
        assert_eq!(year.text, "2024");
        assert!(
            date.projection(None)
                .segments
                .iter()
                .filter(|segment| segment.editable)
                .all(|segment| segment.empty && segment.text.is_empty())
        );
    }

    #[gpui::test]
    fn time_primitive_normalizes_before_any_segments_are_mounted(cx: &mut TestAppContext) {
        let instance = crate::kernel::define_primitive::<TimeInputApi>().create(
            "time",
            TimeInputOptions {
                granularity: TimeInputGranularity::Second,
                default_value: Some(Some("14:25".into())),
                hour_cycle: Some(HourCycle::H12),
                ..Default::default()
            },
        );
        assert_eq!(instance.get_value().as_deref(), Some("14:25:00"));
        let state = instance.context.store().get();
        assert!(
            state
                .segments
                .iter()
                .any(|segment| segment.key == "dayPeriod")
        );
        cx.update(|cx| {
            assert!(!instance.set_value(Some("2:30 pm"), Default::default(), cx));
            assert!(instance.set_value(Some("09:08:07.123"), Default::default(), cx));
            assert_eq!(instance.get_value().as_deref(), Some("09:08:07"));
        });
    }

    #[gpui::test]
    fn segmented_field_suppression_preserves_descriptions_and_validity(cx: &mut TestAppContext) {
        use crate::field::{Field as FormField, FieldDescription};

        type Projection = [(bool, Option<SharedString>); 2];
        const DESCRIPTIONS: [&str; 2] = ["Use a future date", "Use business hours"];

        struct Schedule {
            invalid: Option<bool>,
            date: DateInputController,
            time: TimeInputController,
            projected: Rc<RefCell<Projection>>,
        }

        impl Render for Schedule {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let field = |description| {
                    let field = FormField::new().child(FieldDescription::new().child(description));
                    match self.invalid {
                        Some(value) => field.invalid(value),
                        None => field,
                    }
                };
                let capture = |index| {
                    let projected = self.projected.clone();
                    move |mut props: crate::kernel::PartProps,
                          _: &DateInputState,
                          _: &mut Window,
                          _: &mut App| {
                        let attrs = props.attrs_mut();
                        projected.borrow_mut()[index] = (attrs.invalid, attrs.description.clone());
                        props.apply(gpui::div())
                    }
                };
                gpui::div()
                    .child(
                        field(DESCRIPTIONS[0]).child(
                            DateInput::new()
                                .controller(self.date.clone())
                                .default_value("2026-10-16")
                                .min("2026-10-17")
                                .child(DateInputSegment::new("day"))
                                .render(capture(0)),
                        ),
                    )
                    .child(
                        field(DESCRIPTIONS[1]).child(
                            TimeInput::new()
                                .controller(self.time.clone())
                                .default_value("18:00")
                                .max("17:00")
                                .child(TimeInputSegment::new("hour"))
                                .render(capture(1)),
                        ),
                    )
            }
        }

        let date = create_date_input_controller();
        let time = create_time_input_controller();
        let projected = Rc::default();
        let mut page = crate::testing::mount(cx, |_, _| Schedule {
            invalid: None,
            date: date.clone(),
            time: time.clone(),
            projected: Rc::clone(&projected),
        });
        let root = page.root().clone();
        for (override_value, invalid) in [(None, true), (Some(false), false), (None, true)] {
            root.update(page.context(), |state, cx| {
                state.invalid = override_value;
                cx.notify();
            });
            page.settle();
            assert_eq!(
                *projected.borrow(),
                DESCRIPTIONS.map(|description| {
                    let text = if invalid {
                        format!("Invalid value. {description}").into()
                    } else {
                        description.into()
                    };
                    (invalid, Some(text))
                }),
            );
            assert_eq!(
                date.0.instance().unwrap().validity().flags,
                [ValidityKey::RangeUnderflow]
            );
            assert_eq!(
                time.0.instance().unwrap().validity().flags,
                [ValidityKey::RangeOverflow]
            );
        }
    }

    struct FormView {
        controller: crate::form::FormController,
        clock: TimeInputController,
        submitted: Rc<RefCell<Vec<SharedString>>>,
    }

    impl Render for FormView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let submitted = self.submitted.clone();
            crate::form::Form::new()
                .controller(&self.controller)
                .on_submit(move |data, _, _| {
                    submitted.borrow_mut().extend(
                        data.get("start")
                            .and_then(crate::forms::FormValue::as_text)
                            .cloned(),
                    );
                })
                .child(
                    TimeInput::new()
                        .controller(self.clock.clone())
                        .name("start")
                        .required(true)
                        .default_value("09:15")
                        .with_state(|root, state| {
                            root.children(
                                state
                                    .segments
                                    .iter()
                                    .map(|segment| TimeInputSegment::new(segment.key.clone())),
                            )
                        }),
                )
        }
    }

    #[gpui::test]
    fn mounted_time_parts_validate_submit_and_reset_without_a_hidden_input(
        cx: &mut TestAppContext,
    ) {
        let submitted = Rc::new(RefCell::new(Vec::new()));
        let controller = crate::form::FormController::new();
        let clock = create_time_input_controller();
        let (_, cx) = cx.add_window_view(|_, _| FormView {
            controller: controller.clone(),
            clock: clock.clone(),
            submitted: submitted.clone(),
        });
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            controller.submit(window, cx);
            assert_eq!(&*submitted.borrow(), &[SharedString::from("09:15")]);
            assert!(clock.clear(Default::default(), cx));
            assert_eq!(clock.get_value(), None);
            controller.submit(window, cx);
            assert_eq!(submitted.borrow().len(), 1);
            controller.reset(window, cx);
            assert_eq!(clock.get_value().as_deref(), Some("09:15"));
        });
    }

    #[gpui::test]
    fn time_enter_submits_the_buffered_digit_once(cx: &mut TestAppContext) {
        let submitted = Rc::new(RefCell::new(Vec::new()));
        let clock = create_time_input_controller();
        let mut page = crate::testing::mount(cx, |_, _| FormView {
            controller: crate::form::FormController::new(),
            clock: clock.clone(),
            submitted: submitted.clone(),
        });
        page.context()
            .update(|window, cx| clock.focus(Some("minute"), window, cx));
        page.keys("4");
        assert_eq!(clock.get_value().as_deref(), Some("09:15"));
        page.keys("enter");
        assert_eq!(submitted.borrow().as_slice(), [SharedString::from("09:04")]);
        page.context().simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
        assert_eq!(submitted.borrow().as_slice(), [SharedString::from("09:04")]);
    }

    #[gpui::test]
    fn controlled_time_input_distinguishes_omitted_and_erased_form_defaults(
        cx: &mut TestAppContext,
    ) {
        use crate::form::{Form, FormController};

        type Values = Rc<RefCell<Vec<(Option<SharedString>, DateInputValueChangeReason)>>>;

        struct Clock {
            form: FormController,
            time: TimeInputController,
            owner: Option<SharedString>,
            default: Option<Option<SharedString>>,
            values: Values,
        }

        impl Render for Clock {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let values = self.values.clone();
                Form::new().controller(&self.form).child(
                    TimeInput::from_options(TimeInputOptions {
                        controller: Some(self.time.clone()),
                        value: Some(self.owner.clone()),
                        default_value: self.default.clone(),
                        granularity: TimeInputGranularity::Second,
                        locale: Some("zh-Hant-TW".into()),
                        on_value_change: Some(Rc::new(move |value, details| {
                            values.borrow_mut().push((value, details.reason));
                        })),
                        ..Default::default()
                    })
                    .with_state(|root, state| {
                        root.children(
                            state
                                .segments
                                .iter()
                                .map(|segment| TimeInputSegment::new(segment.key.clone())),
                        )
                    }),
                )
            }
        }

        let mut page = crate::testing::mount(cx, |_, _| Clock {
            form: FormController::new(),
            time: create_time_input_controller(),
            owner: None,
            default: Some(Some("12:05:30".into())),
            values: Rc::default(),
        });
        let (form, time, values) =
            page.read(|clock, _, _| (clock.form.clone(), clock.time.clone(), clock.values.clone()));
        assert_eq!(time.get_value(), None);
        page.context().update(|window, cx| form.reset(window, cx));
        assert_eq!(time.get_value(), None);
        assert_eq!(
            values.borrow().as_slice(),
            [(
                Some(SharedString::from("12:05:30")),
                DateInputValueChangeReason::Reset
            )]
        );

        page.root().clone().update(page.context(), |clock, cx| {
            clock.owner = Some("12:05:30".into());
            clock.default = None;
            cx.notify();
        });
        page.settle();
        page.context().update(|window, cx| form.reset(window, cx));
        assert_eq!(time.get_value().as_deref(), Some("12:05:30"));
        assert_eq!(values.borrow().len(), 1);

        page.root().clone().update(page.context(), |clock, cx| {
            clock.default = Some(None);
            cx.notify();
        });
        page.settle();
        page.context().update(|window, cx| form.reset(window, cx));
        assert_eq!(time.get_value().as_deref(), Some("12:05:30"));
        assert_eq!(
            values.borrow()[1],
            (None, DateInputValueChangeReason::Reset)
        );
        page.root().clone().update(page.context(), |clock, cx| {
            clock.owner = None;
            cx.notify();
        });
        page.settle();
        assert_eq!(time.get_value(), None);
    }

    #[gpui::test]
    fn date_input_reset_keeps_the_captured_default_precision(cx: &mut TestAppContext) {
        use crate::form::{Form, FormController};

        struct Booking {
            form: FormController,
            date: DateInputController,
            precision: DateInputGranularity,
            default: Option<Option<SharedString>>,
        }

        impl Render for Booking {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Form::new()
                    .controller(&self.form)
                    .child(DateInput::from_options(DateInputOptions {
                        controller: Some(self.date.clone()),
                        granularity: self.precision,
                        default_value: self.default.clone(),
                        ..Default::default()
                    }))
            }
        }

        let form = FormController::new();
        let date = create_date_input_controller();
        let mut page = crate::testing::mount(cx, |_, _| Booking {
            form: form.clone(),
            date: date.clone(),
            precision: DateInputGranularity::Day,
            default: Some(Some("2026-11-02T14:30:15".into())),
        });
        page.settle();
        assert_eq!(date.get_value().as_deref(), Some("2026-11-02"));
        page.root().clone().update(page.context(), |view, cx| {
            view.precision = DateInputGranularity::Minute;
            view.default = None;
            cx.notify();
        });
        page.settle();
        page.context().update(|window, cx| {
            assert!(date.set_value(Some("2026-12-02T09:15"), Default::default(), cx));
            form.reset(window, cx);
        });
        assert_eq!(date.get_value().as_deref(), Some("2026-11-02T00:00"));
    }

    #[gpui::test]
    fn date_fields_clear_component_errors_even_while_disabled(cx: &mut TestAppContext) {
        use crate::{
            calendar::DateMatcher,
            field::{Field as DateField, FieldError, FieldLabel},
            form::{Form, FormController},
        };
        struct Booking {
            form: FormController,
            date: DateInputController,
            unavailable: bool,
            disabled: bool,
            server_error: Option<&'static str>,
            submissions: Rc<RefCell<Vec<Option<SharedString>>>>,
        }
        impl Render for Booking {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let submissions = self.submissions.clone();
                let blocked = self.unavailable;
                let mut field = DateField::new().name("due");
                if !blocked && self.server_error.is_some() {
                    field = field.invalid(true);
                }
                Form::new()
                    .controller(&self.form)
                    .on_submit(move |data, _, _| {
                        submissions.borrow_mut().push(
                            data.get("due")
                                .and_then(crate::forms::FormValue::as_text)
                                .cloned(),
                        );
                    })
                    .child(
                        field
                            .child(FieldLabel::new().child("Due date"))
                            .child(
                                DateInput::new()
                                    .controller(self.date.clone())
                                    .default_value("2026-10-16")
                                    .disabled(self.disabled)
                                    .unavailable(vec![DateMatcher::Predicate(Box::new(
                                        move |_| blocked,
                                    ))])
                                    .child(DateInputSegment::new("day"))
                                    .child(DateInputSegment::new("month"))
                                    .child(DateInputSegment::new("year")),
                            )
                            .children(self.server_error.map(|message| {
                                FieldError::new()
                                    .value("server")
                                    .r#match(true)
                                    .child(message)
                            }))
                            .child(
                                FieldError::new()
                                    .r#match(ValidityKey::CustomError)
                                    .with_state(|error, state| {
                                        error.child(
                                            gpui::div()
                                                .debug_selector(|| "date-error".into())
                                                .child(state.message.clone()),
                                        )
                                    }),
                            ),
                    )
            }
        }
        fn assert_description(page: &mut crate::testing::Mounted<Booking>, expected: &str) {
            let tree = page.accessibility_tree().unwrap();
            let date = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "Group" && node["aria"]["label"] == "Due date")
                .expect("mounted date input group");
            assert_eq!(
                date["aria"]["description"].as_str().unwrap_or_default(),
                expected
            );
        }

        for clear_disabled in [false, true] {
            let form = FormController::new();
            let date = create_date_input_controller();
            let submissions = Rc::new(RefCell::new(Vec::new()));
            let mut page = crate::testing::mount(cx, |_, _| Booking {
                form: form.clone(),
                date: date.clone(),
                unavailable: !clear_disabled,
                disabled: false,
                server_error: clear_disabled.then_some("Taken by the server."),
                submissions: submissions.clone(),
            });
            page.settle();
            let root = page.root().clone();
            if clear_disabled {
                assert_description(&mut page, "Invalid value. Taken by the server.");
                root.update(page.context(), |host, cx| {
                    host.unavailable = true;
                    cx.notify();
                });
                page.settle();
            }
            assert!(page.context().debug_bounds("date-error").is_none());
            page.context().update(|window, cx| form.submit(window, cx));
            page.settle();
            assert!(submissions.borrow().is_empty());
            assert!(page.context().debug_bounds("date-error").is_some());
            let instance = date.0.instance().unwrap();
            page.read(|_, window, _| {
                assert!(
                    instance
                        .context
                        .parts()
                        .get("segment", "day")
                        .unwrap()
                        .focus()
                        .is_focused(window)
                )
            });
            let problem = instance.validity();
            assert_eq!(problem.flags, [ValidityKey::CustomError]);
            assert_eq!(problem.message, "This date isn't available.");
            if clear_disabled {
                root.update(page.context(), |host, cx| {
                    host.disabled = true;
                    cx.notify();
                });
                page.settle();
                assert!(page.context().debug_bounds("date-error").is_none());
                page.context().update(|window, cx| form.submit(window, cx));
                assert_eq!(submissions.take(), [None]);
            }
            root.update(page.context(), |host, cx| {
                host.unavailable = false;
                cx.notify();
            });
            page.settle();
            if clear_disabled {
                root.update(page.context(), |host, cx| {
                    host.disabled = false;
                    cx.notify();
                });
                page.settle();
            }
            assert!(Rc::ptr_eq(&instance, &date.0.instance().unwrap()));
            assert!(instance.validity().is_valid());
            assert!(page.context().debug_bounds("date-error").is_none());
            if clear_disabled {
                assert_description(&mut page, "Invalid value. Taken by the server.");
                root.update(page.context(), |host, cx| {
                    host.server_error = None;
                    cx.notify();
                });
                page.settle();
                assert_description(&mut page, "");
            }
            page.context().update(|window, cx| form.submit(window, cx));
            assert_eq!(submissions.take(), [Some("2026-10-16".into())]);
        }
    }

    #[gpui::test]
    fn segmented_form_messages_name_the_kind_and_exact_bound(cx: &mut TestAppContext) {
        struct Schedule(DateInputController, TimeInputController);
        impl Render for Schedule {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                gpui::div()
                    .child(
                        DateInput::new()
                            .controller(self.0.clone())
                            .required(true)
                            .min("2026-10-16")
                            .child(DateInputSegment::new("day")),
                    )
                    .child(
                        TimeInput::new()
                            .controller(self.1.clone())
                            .locale("en-GB")
                            .max("12:30")
                            .child(TimeInputSegment::new("hour")),
                    )
            }
        }
        let date = create_date_input_controller();
        let time = create_time_input_controller();
        let mut page = crate::testing::mount(cx, |_, _| Schedule(date.clone(), time.clone()));
        page.settle();
        let day = date.0.instance().unwrap();
        let clock = time.0.instance().unwrap();
        assert_eq!(day.validity().flags, [ValidityKey::ValueMissing]);
        assert_eq!(day.validity().message, "Please fill out this field.");
        page.context()
            .update(|window, cx| date.focus(Some("day"), window, cx));
        page.keys("1 6");
        assert_eq!(day.validity().flags, [ValidityKey::BadInput]);
        assert_eq!(day.validity().message, "Enter a valid date.");
        page.context()
            .update(|window, cx| time.focus(Some("hour"), window, cx));
        page.keys("1 0");
        assert_eq!(clock.validity().flags, [ValidityKey::BadInput]);
        assert_eq!(clock.validity().message, "Enter a valid time.");
        page.context().update(|_, cx| {
            assert!(date.set_value(Some("2026-10-15"), Default::default(), cx));
            assert!(time.set_value(Some("12:31"), Default::default(), cx));
        });
        assert_eq!(day.validity().flags, [ValidityKey::RangeUnderflow]);
        assert_eq!(day.validity().message, "Value must be 2026-10-16 or later.");
        assert_eq!(clock.validity().flags, [ValidityKey::RangeOverflow]);
        assert_eq!(clock.validity().message, "Value must be 12:30 or earlier.");
    }

    #[gpui::test]
    fn date_input_outside_its_named_form_participates_in_validation_and_reset(
        cx: &mut TestAppContext,
    ) {
        use crate::form::{Form, FormController};

        struct NamedDate {
            form: FormController,
            date: DateInputController,
            min: Option<SharedString>,
            submissions: Rc<RefCell<Vec<SharedString>>>,
        }

        impl Render for NamedDate {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let submissions = self.submissions.clone();
                gpui::div()
                    .child(Form::new().id("outside").controller(&self.form).on_submit(
                        move |data, _, _| {
                            submissions.borrow_mut().push(
                                data.get("due")
                                    .and_then(|value| value.as_text())
                                    .unwrap()
                                    .clone(),
                            );
                        },
                    ))
                    .child(
                        DateInput::from_options(DateInputOptions {
                            controller: Some(self.date.clone()),
                            form: Some("outside".into()),
                            name: Some("due".into()),
                            min: self.min.clone(),
                            required: true,
                            ..Default::default()
                        })
                        .with_state(|root, state| {
                            root.children(
                                state
                                    .segments
                                    .iter()
                                    .map(|segment| DateInputSegment::new(segment.key.clone())),
                            )
                        }),
                    )
            }
        }

        let mut page = crate::testing::mount(cx, |_, _| NamedDate {
            form: FormController::new(),
            date: create_date_input_controller(),
            min: None,
            submissions: Rc::default(),
        });
        let (form, date, submissions) = page.read(|host, _, _| {
            (
                host.form.clone(),
                host.date.clone(),
                host.submissions.clone(),
            )
        });
        page.context().update(|window, cx| form.submit(window, cx));
        page.settle();
        assert!(submissions.borrow().is_empty());
        page.read(|_, window, cx| {
            let instance = date.0.instance().unwrap();
            assert!(crate::foundation::forms::Control::is_focused(
                instance.as_ref(),
                window,
                cx
            ));
        });

        page.context().update(|_, cx| {
            assert!(date.set_value(Some("2026-11-02"), Default::default(), cx));
        });
        page.root().clone().update(page.context(), |host, cx| {
            host.min = Some("2026-11-05".into());
            cx.notify();
        });
        page.settle();
        page.context().update(|window, cx| form.submit(window, cx));
        assert!(submissions.borrow().is_empty());

        page.context().update(|window, cx| {
            assert!(date.set_value(Some("2026-11-06"), Default::default(), cx));
            date.focus(Some("day"), window, cx);
        });
        page.keys("enter");
        assert_eq!(
            submissions.borrow().as_slice(),
            [SharedString::from("2026-11-06")]
        );
        page.context().update(|window, cx| form.reset(window, cx));
        assert_eq!(date.get_value(), None);
    }

    #[gpui::test]
    fn date_input_locale_change_preserves_the_live_partial_segments(cx: &mut TestAppContext) {
        struct LocalDate {
            controller: DateInputController,
            locale: &'static str,
        }

        impl Render for LocalDate {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                DateInput::from_options(DateInputOptions {
                    controller: Some(self.controller.clone()),
                    locale: Some(self.locale.into()),
                    ..Default::default()
                })
                .with_state(|root, state| {
                    root.children(
                        state
                            .segments
                            .iter()
                            .map(|segment| DateInputSegment::new(segment.key.clone())),
                    )
                })
            }
        }

        let date = create_date_input_controller();
        let mut page = crate::testing::mount(cx, |_, _| LocalDate {
            controller: date.clone(),
            locale: "en-US",
        });
        page.context()
            .update(|window, cx| date.focus(Some("month"), window, cx));
        page.settle();
        page.keys("0 2");
        assert_eq!(date.get_value(), None);
        let assert_segment = |window: &Window, first: &str| {
            let instance = date.0.instance().unwrap();
            let state = instance.context.store().get();
            let month = state
                .segments
                .iter()
                .find(|segment| segment.key == "month")
                .unwrap();
            assert_eq!(month.text.as_ref(), "02", "month draft with {first} first");
            assert_eq!(state.segments[0].key.as_ref(), first);
            assert!(
                instance
                    .context
                    .parts()
                    .get("segment", "day")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        };
        page.read(|_, window, _| assert_segment(window, "month"));
        page.root().clone().update(page.context(), |host, cx| {
            host.locale = "de-DE";
            cx.notify();
        });
        page.settle();
        page.read(|_, window, _| assert_segment(window, "day"));
        assert_eq!(date.get_value(), None);
    }

    #[gpui::test]
    fn mounted_segments_share_the_controller_value_and_cancel_rejected_changes(
        cx: &mut TestAppContext,
    ) {
        let controller = create_date_input_controller();
        let (_, cx) = cx.add_window_view(|_, _| View(controller.clone()));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert_eq!(controller.get_value().as_deref(), Some("2024-02-29"));
            assert!(!controller.set_value(Some("2025-02-29"), Default::default(), cx));
            assert!(!controller.set_value(Some("2025-03-01"), Default::default(), cx));
            assert!(controller.set_value(Some("2025-03-02"), Default::default(), cx));
            assert_eq!(controller.get_value().as_deref(), Some("2025-03-02"));
            let instance = controller.0.instance().expect("date input mounted");
            let state = instance.context.store().get();
            let day = state
                .segments
                .iter()
                .find(|segment| segment.key == "day")
                .expect("day segment");
            assert_eq!(day.value, Some(2));
            assert_eq!(day.text, "02");
            controller.focus(Some("day"), window, cx);
            let segment = instance
                .context
                .parts()
                .get("segment", "day")
                .expect("day part");
            assert!(segment.focus().is_focused(window));
            assert!(controller.clear(Default::default(), cx));
            assert_eq!(controller.get_value(), None);
        });
    }
    #[gpui::test]
    fn segment_focus_follows_the_mounted_order(cx: &mut TestAppContext) {
        struct Partial(DateInputController);
        impl Render for Partial {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                DateInput::new()
                    .controller(self.0.clone())
                    .child(DateInputSegment::new("day"))
                    .child(DateInputSegment::new("year"))
            }
        }
        let controller = create_date_input_controller();
        let (_, visual) = cx.add_window_view(|_, _| Partial(controller.clone()));
        let assert_focused = |expected, window: &Window| {
            let instance = controller.0.instance().unwrap();
            let part = instance.context.parts().get("segment", expected).unwrap();
            assert!(part.focus().is_focused(window));
        };
        visual.update(|window, cx| {
            controller.focus(None, window, cx);
            assert_focused("day", window);
        });
        visual.simulate_keystrokes("right");
        visual.update(|window, _| assert_focused("year", window));
        visual.simulate_keystrokes("left 1 5");
        visual.update(|window, _| assert_focused("year", window));
    }

    #[gpui::test]
    fn controlled_time_reset_can_explicitly_request_an_empty_value(cx: &mut TestAppContext) {
        type Requests = Rc<RefCell<Vec<(Option<SharedString>, DateInputValueChangeReason)>>>;
        struct Controlled(crate::form::FormController, Requests);
        impl Render for Controlled {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let requests = self.1.clone();
                crate::form::Form::new().controller(&self.0).child(
                    TimeInput::new()
                        .value(Some("09:15".into()))
                        .clear_default_value()
                        .on_value_change(move |value, details| {
                            requests.borrow_mut().push((value, details.reason))
                        })
                        .child(TimeInputSegment::new("hour")),
                )
            }
        }
        let form = crate::form::FormController::new();
        let requests = Requests::default();
        let (_, visual) = cx.add_window_view(|_, _| Controlled(form.clone(), requests.clone()));
        visual.update(|window, cx| form.reset(window, cx));
        assert_eq!(
            *requests.borrow(),
            [(None, DateInputValueChangeReason::Reset)]
        );
    }
}
