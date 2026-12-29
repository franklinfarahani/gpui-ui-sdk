//! Upstream `components/rating/rating.ts`.
//! Compose `Rating::new().child(RatingRadio::new(1.0))`.
//! Native focus handles and form registrations supply the browser radio behavior.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use crate::{
    field::Around,
    form::FormApi,
    foundation::forms::{Control, FormData, Missing, Validity},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, PartHandle, Primitive, PrimitiveContext,
        PrimitiveInstance, PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, create_change,
        create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{App, Bounds, Pixels, Role, SharedString, Window};

/// The source of a requested group value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatingValueChangeReason {
    /// A direct request.
    #[doc(alias = "imperative")]
    Imperative,
    /// A pressed radio.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Arrow-key navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// Form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Application restore.
    #[doc(alias = "restore")]
    Restore,
}

impl From<RatingValueChangeReason> for ChangeReason {
    fn from(reason: RatingValueChangeReason) -> Self {
        match reason {
            RatingValueChangeReason::Imperative => Self::Imperative,
            RatingValueChangeReason::ItemPress => Self::ItemPress,
            RatingValueChangeReason::ListNavigation => Self::ListNavigation,
            RatingValueChangeReason::Reset => Self::Reset,
            RatingValueChangeReason::Restore => Self::Restore,
        }
    }
}

/// Overrides for the reason and input event of a value request.
pub type RatingChangeOptions = ChangeOptions<RatingValueChangeReason>;
type Details = ChangeDetails<RatingValueChangeReason, InputEvent>;
type Listener = Rc<dyn Fn(&Option<f64>, &mut Details)>;
type Label = Rc<dyn Fn(f64, usize) -> SharedString>;

/// Options of the group. An outer `None` leaves its value uncontrolled.
#[derive(Clone)]
pub struct RatingOptions {
    /// Controlled value, which may be empty.
    pub value: Option<Option<f64>>,
    /// Initially selected value.
    /// Use `Some(None)` to clear the reset default explicitly.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Option<f64>>,
    /// Whether horizontal arrow navigation follows right-to-left layout.
    pub rtl: bool,
    /// Called on a proposed change.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Listener>,
    /// Disables every radio.
    pub disabled: bool,
    /// Keeps navigation available while refusing changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Requires a selection for form submission.
    pub required: bool,
    /// Submission name.
    pub name: Option<SharedString>,
    /// Form identifier when the group is outside the form.
    pub form: Option<SharedString>,
    /// Whether arrows wrap. Defaults to false.
    pub r#loop: Option<bool>,
    /// External group controller.
    pub controller: Option<RatingController>,
    /// Enables diagnostics.
    pub debug: bool,
    field_disabled: bool,
    /// Number of stars.
    pub max: usize,
    /// Smallest rating increment.
    pub step: f64,
    /// Whether pressing the checked radio clears its score.
    pub deselectable: bool,
    /// Whether pointer movement previews a score.
    #[doc(alias = "previewOnHover")]
    pub preview_on_hover: bool,
    /// Supplies an accessible score label.
    #[doc(alias = "getValueLabel")]
    pub get_value_label: Option<Label>,
}

impl std::fmt::Debug for RatingOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RatingOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("r#loop", &self.r#loop)
            .finish_non_exhaustive()
    }
}

/// State exposed to the group slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RatingState {
    /// Score under the pointer.
    pub highlighted: Option<f64>,
    /// Selected value.
    pub value: Option<f64>,
    /// Whether all items are disabled.
    pub disabled: bool,
    /// Whether user changes are blocked.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether form submission requires a selection.
    pub required: bool,
}

/// Props of an individual radio.
#[derive(Clone, Debug)]
pub struct RatingRadioProps {
    /// The radio's value.
    pub value: f64,
    /// Excludes the radio from focus and activation.
    pub disabled: bool,
}

/// What an item or indicator shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RatingRadioState {
    /// Start of the radio's hit area as a fraction of the star's width.
    pub offset: f64,
    /// Width of the radio's hit area as a fraction of the star's width.
    pub width: f64,
    /// Whether this radio is selected.
    pub checked: bool,
    /// Whether this radio is disabled.
    pub disabled: bool,
    /// Whether the group rejects changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the group needs a selection for form submission.
    pub required: bool,
}

/// Persistent value of a radio group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RatingStore {
    value: Option<f64>,
    initial: Option<f64>,
}

/// The group's API.
#[derive(Debug)]
pub struct RatingApi {
    context: PrimitiveContext<Self>,
    selected: Change<RatingStore, (), Option<f64>>,
    changed: Cell<bool>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
    stop: RefCell<Option<SharedString>>,
    highlighted: Cell<Option<f64>>,
}

/// The radio group primitive definition.
pub type RatingPrimitive = RatingApi;

impl Primitive for RatingApi {
    const NAME: &'static str = "rating";
    type Options = RatingOptions;
    type State = RatingStore;
    type Key = ();

    fn options() -> PropSchema {
        RatingApi::options()
    }

    fn slots() -> SlotFactory<Self> {
        RatingApi::slots()
    }

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(options: &Self::Options) -> Self::State {
        let value = options.value.unwrap_or(options.default_value.flatten());
        RatingStore {
            initial: options.default_value.unwrap_or(value),
            value,
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let api = Self {
            context: context.clone(),
            selected: create_change(
                context.store().clone(),
                (),
                |state| &state.value,
                |state, value| state.value = value,
            ),
            changed: Cell::new(false),
            form: RefCell::default(),
            stop: RefCell::default(),
            highlighted: Cell::new(None),
        };
        api.selected.sync(context.options().value);
        api
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        if let Some(default) = context.options().default_value {
            context
                .store()
                .update(vec![()], true, |state| state.initial = default);
        }
        let previous = self.get_value();
        self.selected.sync(context.options().value);
        self.observe_change(previous);
    }
}

impl RatingApi {
    /// Public option schema for the native adapter.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::Number)
            .with("defaultValue", PropKind::Number)
            .with("onValueChange", PropKind::Callback)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("loop", PropKind::Boolean)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
            .with("max", PropKind::Number)
            .with("step", PropKind::Number)
            .with("deselectable", PropKind::Boolean)
            .with("previewOnHover", PropKind::Boolean)
            .with("getValueLabel", PropKind::Value)
    }

    /// Slot definitions of the group, each radio, and its indicator.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(RatingRootPart::slot())
            .slot(RatingRadioPart::slot())
            .slot(RatingItemPart::slot())
    }

    /// The instance identifier.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    /// The owning native form.
    #[must_use]
    pub fn form(&self) -> Option<Rc<PrimitiveInstance<FormApi>>> {
        self.form.borrow().upgrade()
    }

    /// Reads the selected value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<f64> {
        self.selected.get()
    }

    /// Whether the selection has changed since construction.
    #[must_use]
    #[doc(alias = "isChanged")]
    pub fn is_changed(&self) -> bool {
        self.changed.get()
    }

    /// Requests a value change, respecting disabled, read-only and cancellation.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<f64>,
        details: RatingChangeOptions,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() || self.context.options().read_only {
            return false;
        }
        let value = if let Some(value) = value {
            let Some(score) = self.aligned_score(value) else {
                return false;
            };
            Some(score)
        } else {
            None
        };
        if value.as_ref().is_some_and(|value| {
            self.context
                .props::<RatingRadioProps>("radio", &score_key(*value))
                .is_some_and(|props| props.disabled)
        }) {
            return false;
        }
        let reason = details
            .reason
            .unwrap_or(RatingValueChangeReason::Imperative);
        let source = ChangeOptions {
            reason: Some(reason.into()),
            event: details.event.clone(),
        }
        .resolve(ChangeReason::Imperative)
        .source;
        self.request(
            value,
            EventDetails {
                reason,
                event: details.event,
                source,
            },
            cx,
        )
    }

    fn request(
        &self,
        value: Option<f64>,
        interaction: EventDetails<RatingValueChangeReason, InputEvent>,
        cx: &mut App,
    ) -> bool {
        let previous = self.get_value();
        let callback = self.context.options().on_value_change.clone();
        let accepted = self.selected.request(value, interaction, |value, details| {
            if let Some(callback) = callback {
                callback(value, details);
            }
        });
        self.observe_change(previous);
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }

    fn observe_change(&self, previous: Option<f64>) {
        let value = self.get_value();
        if value != previous {
            self.changed.set(true);

            self.stop.replace(value.map(score_key));
        }
    }

    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.field_disabled || options.disabled
    }

    fn state_for(&self, props: &RatingRadioProps) -> RatingRadioState {
        let options = self.context.options();
        let parts = parts_per_star(options.step) as f64;
        let part = ((props.value - props.value.ceil() + 1.) * parts).round();
        RatingRadioState {
            offset: (part - 1.) / parts,
            width: 1. / parts,
            checked: self.get_value().as_ref() == Some(&props.value),
            disabled: self.is_disabled() || props.disabled,
            read_only: options.read_only,
            required: options.required,
        }
    }

    fn enabled(&self) -> Vec<Rc<PartHandle>> {
        if self.is_disabled() || self.context.options().read_only {
            return vec![];
        }
        self.context
            .parts()
            .all("radio")
            .into_iter()
            .filter(|part| {
                part.props::<RatingRadioProps>()
                    .is_some_and(|props| !props.disabled)
            })
            .collect()
    }

    fn chosen_stop(&self) -> Option<Rc<PartHandle>> {
        let items = self.enabled();
        let selected = self.get_value().map(score_key);
        let stop = self.stop.borrow();
        items
            .iter()
            .find(|item| stop.as_ref() == Some(item.key()))
            .or_else(|| {
                items
                    .iter()
                    .find(|item| selected.as_ref() == Some(item.key()))
            })
            .or_else(|| items.first())
            .cloned()
    }

    fn refresh_stops(&self) {
        let stop = self.chosen_stop();
        for part in self.context.parts().all("radio") {
            part.focus()
                .clone()
                .tab_stop(stop.as_ref().is_some_and(|item| item.key() == part.key()));
        }
    }

    /// Moves focus to the group's tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(stop) = self.chosen_stop() {
            stop.focus().focus(window, cx);
        }
    }

    fn move_focus(
        &self,
        from: &SharedString,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        if event.keystroke.modifiers.modified() || window.default_prevented() {
            return;
        }
        let rtl = self.context.options().rtl;
        let direction = match event.keystroke.key.as_str() {
            "left" if rtl => 1,
            "right" if rtl => -1,
            "left" | "up" => -1,
            "right" | "down" => 1,
            _ => return,
        };
        let items = self.enabled();
        let Some(current) = items.iter().position(|item| item.key() == from) else {
            return;
        };
        let next = if self.context.options().r#loop.unwrap_or(false) {
            (current as isize + direction).rem_euclid(items.len() as isize) as usize
        } else {
            current
                .saturating_add_signed(direction)
                .min(items.len() - 1)
        };
        window.prevent_default();
        cx.stop_propagation();
        if next == current {
            return;
        }
        let next = &items[next];
        let Some(props) = next.props::<RatingRadioProps>() else {
            return;
        };
        self.stop.replace(Some(next.key().clone()));
        next.focus().focus(window, cx);
        self.refresh_stops();
        self.set_value(
            Some(props.value),
            RatingChangeOptions {
                reason: Some(RatingValueChangeReason::ListNavigation),
                event: Some(InputEvent::Key(event.clone())),
            },
            cx,
        );
    }
}

impl Control for PrimitiveInstance<RatingApi> {
    fn disabled(&self) -> bool {
        self.is_disabled()
    }
    fn required(&self) -> bool {
        self.context.options().required
    }
    fn validity(&self) -> Validity {
        if self.required() && self.submitted_value().is_none() {
            Validity::missing(Missing::Select)
        } else {
            Validity::default()
        }
    }
    fn entries(&self, data: &mut FormData) {
        if let (Some(name), Some(value)) = (&self.context.options().name, self.submitted_value()) {
            data.append(name.clone(), score_key(value));
        }
    }
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }
    fn is_focused(&self, window: &Window, _: &App) -> bool {
        self.enabled()
            .iter()
            .any(|part| part.focus().is_focused(window))
    }
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context.parts().get("root", "")
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        Control::part(self)?.bounds()
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let value = self.context.store().get().initial;
        let reason = RatingValueChangeReason::Reset;
        self.request(
            value,
            EventDetails {
                reason,
                event: None,
                source: ChangeOptions::default().resolve(ChangeReason::Reset).source,
            },
            cx,
        );
    }
}

/// The group slot implementation.
#[derive(Debug)]
pub struct RatingRootPart;
impl PartSpec for RatingRootPart {
    type Primitive = RatingApi;
    type Props = ();
    type State = RatingState;
    fn slot() -> SlotDefinition<RatingApi, (), RatingState> {
        SlotDefinition::new("root", |_, part: &PartContext<RatingApi, ()>| {
            let value = part.instance.get_value();
            let options = part.instance.context.options();
            RatingState {
                value,
                disabled: part.instance.is_disabled(),
                read_only: options.read_only,
                required: options.required,
                highlighted: part.instance.highlighted.get(),
            }
        })
        .roles(&[Role::Image, Role::RadioGroup])
        // RatingRadioPart handles keyboard navigation between the radios.
        .keys(&[])
        .attrs(|_, part| Attrs {
            disabled: part.instance.is_disabled(),
            role: Some(if part.instance.context.options().read_only {
                Role::Image
            } else {
                Role::RadioGroup
            }),
            label: part
                .instance
                .context
                .options()
                .read_only
                .then(|| part.instance.label(part.instance.get_value().unwrap_or(0.))),
            ..Default::default()
        })
    }
}
impl RootPart for RatingRootPart {
    fn extra(instance: &Rc<PrimitiveInstance<RatingApi>>) -> Option<gpui::AnyElement> {
        use gpui::IntoElement as _;
        let instance = Rc::downgrade(instance);
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    window.on_mouse_event(
                        move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                            if phase == gpui::DispatchPhase::Capture
                                && !window.last_input_was_touch()
                                && let Some(instance) = instance.upgrade()
                            {
                                instance.update_hover(event.position, cx);
                            }
                        },
                    );
                },
            )
            .into_any_element(),
        )
    }

    fn prepare(options: &mut RatingOptions, scope: &Scope) {
        let field = Around::find(scope, options.form.as_ref(), None).props();
        options.field_disabled |= field.disabled;
        if options.name.is_none() {
            options.name = field.name;
        }
    }
    fn rendered(
        group: &Rc<PrimitiveInstance<RatingApi>>,
        scope: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
        let options = group.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        group
            .form
            .replace(around.form().as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join(group.clone());
    }
}

/// The container for a set of radio items.
pub type Rating = Root<RatingRootPart>;

impl Rating {
    /// Starts a group with default options.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_options(RatingOptions::default())
    }

    /// Starts a group with supplied options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: RatingOptions) -> Self {
        Self::make(options)
    }

    /// Supplies the controlled selection, including an explicit empty selection.
    #[must_use]
    pub fn value(self, value: Option<f64>) -> Self {
        self.set(|options| options.value = Some(value))
    }

    /// Selects the first value of an uncontrolled group.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, value: f64) -> Self {
        self.set(|options| options.default_value = Some(Some(value)))
    }

    /// Sets an explicit empty default for form reset.
    #[must_use]
    pub fn clear_default_value(self) -> Self {
        self.set(|options| options.default_value = Some(None))
    }

    /// Reverses horizontal arrow navigation for a right-to-left layout.
    #[must_use]
    pub fn rtl(self, enabled: bool) -> Self {
        self.set(|options| options.rtl = enabled)
    }

    /// Registers a cancellable change handler.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(self, callback: impl Fn(&Option<f64>, &mut Details) + 'static) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(callback)))
    }

    /// Sets whether arrows wrap.
    #[must_use]
    pub fn r#loop(self, enabled: bool) -> Self {
        self.set(|options| options.r#loop = Some(enabled))
    }

    /// Disables the radios.
    #[must_use]
    pub fn disabled(self, enabled: bool) -> Self {
        self.set(|options| options.disabled = enabled)
    }

    /// Prevents selection while retaining focus navigation.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(self, enabled: bool) -> Self {
        self.set(|options| options.read_only = enabled)
    }

    /// Requires a submitted selection.
    #[must_use]
    pub fn required(self, enabled: bool) -> Self {
        self.set(|options| options.required = enabled)
    }

    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, enabled: bool) -> Self {
        self.set(|options| options.debug = enabled)
    }

    /// Sets the form submission name.
    #[must_use]
    pub fn name(self, id: impl Into<SharedString>) -> Self {
        self.set(|options| options.name = Some(id.into()))
    }

    /// Identifies a form outside the group.
    #[must_use]
    pub fn form(self, id: impl Into<SharedString>) -> Self {
        self.set(|options| options.form = Some(id.into()))
    }

    /// Supplies an external controller.
    #[must_use]
    pub fn controller(self, controller: &RatingController) -> Self {
        self.set(|options| options.controller = Some(controller.clone()))
    }
}

/// The radio item slot implementation.
#[derive(Debug)]
pub struct RatingRadioPart;
impl PartSpec for RatingRadioPart {
    type Primitive = RatingApi;
    type Props = RatingRadioProps;
    type State = RatingRadioState;
    fn key(props: &RatingRadioProps, _: &Scope) -> SharedString {
        score_key(props.value)
    }
    fn provide(part: &PartContext<RatingApi, RatingRadioProps>) -> Scope {
        part.around.clone().with(part.props.clone())
    }
    fn bind(
        part: &PartContext<RatingApi, RatingRadioProps>,
        _: SharedString,
        _: &mut Window,
        _: &mut App,
    ) {
        part.instance.refresh_stops();
    }
    fn slot() -> SlotDefinition<RatingApi, RatingRadioProps, RatingRadioState> {
        SlotDefinition::new(
            "radio",
            |_, part: &PartContext<RatingApi, RatingRadioProps>| {
                part.instance.state_for(&part.props)
            },
        )
        .key(|props| score_key(props.value))
        .props(
            PropSchema::default()
                .with("value", PropKind::Number)
                .with("disabled", PropKind::Boolean),
        )
        .focusable(|_, part| {
            if part.instance.state_for(&part.props).disabled
                || part.instance.context.options().read_only
            {
                Focusable::No
            } else {
                let stop = part.instance.chosen_stop();
                if stop
                    .as_ref()
                    .is_some_and(|stop| stop.key() == part.handle.key())
                {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            }
        })
        .attrs(|_, part| {
            let state = part.instance.state_for(&part.props);
            Attrs {
                role: (!state.read_only).then_some(Role::RadioButton),
                toggled: (!state.read_only).then_some(state.checked.into()),
                disabled: state.disabled,
                label: (!state.read_only).then(|| part.instance.label(part.props.value)),
                hidden: state.read_only,
                ..Default::default()
            }
        })
        .press(|part, press, window, cx| {
            if part.instance.state_for(&part.props).disabled
                || part.instance.context.options().read_only
            {
                return;
            }
            part.handle.focus().focus(window, cx);
            part.instance.stop.replace(Some(part.handle.key().clone()));
            part.instance.refresh_stops();
            if part.instance.context.options().read_only {
                return;
            }
            part.instance.request(
                if part.instance.get_value() == Some(part.props.value)
                    && part.instance.context.options().deselectable
                {
                    None
                } else {
                    Some(part.props.value)
                },
                EventDetails {
                    reason: RatingValueChangeReason::ItemPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                cx,
            );
        })
        .on_key_down(|part, event, window, cx| {
            if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                window.prevent_default();
                if !event.is_held
                    && let Some(form) = part.instance.form()
                {
                    form.submit_implicitly(window, cx);
                }
                return;
            }
            part.instance
                .move_focus(part.handle.key(), event, window, cx);
        })
    }
}

/// A single radio in the group.
pub type RatingRadio = PartElement<RatingRadioPart>;

impl RatingRadio {
    /// Creates a part owning the supplied value.
    #[must_use]
    pub fn new(value: f64) -> Self {
        Self::with_props(RatingRadioProps {
            value,
            disabled: false,
        })
    }

    /// Changes the item's value.
    #[must_use]
    pub fn value(self, value: f64) -> Self {
        self.map_props(|props| props.value = value)
    }

    /// Excludes this radio from focus and activation.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|props| props.disabled = disabled)
    }
}

/// Access to a mounted radio group.
#[derive(Clone, Debug, Default)]
pub struct RatingController(Controller<RatingApi>);

/// Makes a radio group controller.
#[must_use]
#[doc(alias = "createRatingController")]
pub fn create_rating_controller() -> RatingController {
    RatingController(create_controller())
}

impl RatingController {
    /// Reads the selected value of a mounted group.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<f64> {
        self.0.instance().and_then(|instance| instance.get_value())
    }

    /// Requests a value change on the mounted group.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<f64>,
        details: RatingChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|instance| instance.set_value(value, details, cx))
    }

    /// Moves focus to the group's active tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.instance() {
            instance.api().focus(window, cx);
        }
    }
}

impl Default for RatingOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: None,
            rtl: false,
            on_value_change: None,
            disabled: false,
            read_only: false,
            required: false,
            name: None,
            form: None,
            r#loop: None,
            controller: None,
            debug: false,
            field_disabled: false,
            max: 5,
            step: 1.,
            deselectable: false,
            preview_on_hover: true,
            get_value_label: None,
        }
    }
}

impl Rating {
    /// Number of stars.
    #[must_use]
    pub fn max(self, max: usize) -> Self {
        self.set(|options| options.max = max)
    }

    /// Smallest change as a fraction of a star.
    #[must_use]
    pub fn step(self, step: f64) -> Self {
        self.set(|options| options.step = step)
    }

    /// Allows pressing the checked radio to clear it.
    #[must_use]
    pub fn deselectable(self, enabled: bool) -> Self {
        self.set(|options| options.deselectable = enabled)
    }

    /// Toggles pointer previews.
    #[must_use]
    #[doc(alias = "previewOnHover")]
    pub fn preview_on_hover(self, enabled: bool) -> Self {
        self.set(|options| options.preview_on_hover = enabled)
    }

    /// Sets the accessible score label.
    #[must_use]
    #[doc(alias = "getValueLabel")]
    pub fn get_value_label(self, label: impl Fn(f64, usize) -> SharedString + 'static) -> Self {
        self.set(|options| options.get_value_label = Some(Rc::new(label)))
    }
}

fn parts_per_star(step: f64) -> usize {
    if !step.is_finite() || step <= 0. {
        return 1;
    }
    ((1. / step).round() as usize).clamp(1, 10_000)
}

fn round_score(score: f64) -> f64 {
    (score * 10_000.).round() / 10_000.
}

fn score_key(score: f64) -> SharedString {
    if score == 0. {
        "0".into()
    } else {
        score.to_string().into()
    }
}

/// Lists the radio scores inside star `index`, lowest first.
///
/// Scores use four decimal places, with at most 10,000 distinct radios per star.
#[must_use]
#[doc(alias = "ratingItemValues")]
pub fn rating_item_values(index: usize, step: f64) -> Vec<f64> {
    let parts = parts_per_star(step);
    (1..=parts)
        .map(|part| round_score(index as f64 - 1. + part as f64 / parts as f64))
        .collect()
}

impl RatingApi {
    fn aligned_score(&self, value: f64) -> Option<f64> {
        let options = self.context.options();
        let parts = parts_per_star(options.step) as f64;
        let score = round_score((value * parts).round() / parts);
        ((score - value).abs() < 1e-4 && (0. ..=options.max as f64).contains(&score))
            .then_some(score)
    }

    fn submitted_value(&self) -> Option<f64> {
        let score = self.get_value()?;
        self.context
            .parts()
            .get("radio", &score_key(score))
            .and_then(|part| part.props::<RatingRadioProps>())
            .filter(|props| !props.disabled)
            .map(|_| score)
    }

    fn label(&self, value: f64) -> SharedString {
        let options = self.context.options();
        options.get_value_label.as_ref().map_or_else(
            || {
                if value == 1. {
                    "1 star".into()
                } else {
                    format!("{value} stars").into()
                }
            },
            |label| label(value, options.max),
        )
    }

    fn update_hover(&self, point: gpui::Point<Pixels>, cx: &mut App) {
        let options = self.context.options();
        let over = if self.is_disabled() || options.read_only || !options.preview_on_hover {
            None
        } else {
            let items = self.context.parts().all("radio");
            items
                .iter()
                .rev()
                .find_map(|part| {
                    let props = part.props::<RatingRadioProps>()?;
                    (!props.disabled && part.bounds()?.contains(&point)).then_some(props.value)
                })
                .or_else(|| {
                    self.context
                        .parts()
                        .get("root", "")?
                        .bounds()?
                        .contains(&point)
                        .then(|| self.highlighted.get())
                        .flatten()
                })
        };
        if self.highlighted.replace(over) != over {
            self.context.notify(cx);
        }
    }

    fn item_state(&self, index: usize) -> RatingItemState {
        let options = self.context.options();
        let value = self.get_value();
        let highlighted = self.highlighted.get();
        let shown = highlighted.or(value).unwrap_or(0.);
        RatingItemState {
            index,
            fill: round_score(shown - (index as f64 - 1.)).clamp(0., 1.),
            checked: value.is_some_and(|value| value.ceil() == index as f64),
            highlighted: highlighted.is_some_and(|score| index as f64 <= score.ceil()),
            disabled: self.is_disabled(),
            read_only: options.read_only,
        }
    }
}

/// Identifies a star within the rating.
#[derive(Clone, Copy, Debug)]
pub struct RatingItemProps {
    /// Star index, starting at one.
    pub index: usize,
}

/// A star's displayed fill and interaction state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatingItemState {
    /// Star index, starting at one.
    pub index: usize,
    /// Portion of the star filled by the displayed value.
    pub fill: f64,
    /// Whether the picked score ends within the star.
    pub checked: bool,
    /// Whether the pointer preview reaches this star.
    pub highlighted: bool,
    /// Whether selection is unavailable.
    pub disabled: bool,
    /// Whether the score is displayed as an image.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
}

/// Definition of the star wrapper slot.
#[derive(Debug)]
pub struct RatingItemPart;

impl PartSpec for RatingItemPart {
    type Primitive = RatingApi;
    type Props = RatingItemProps;
    type State = RatingItemState;

    fn slot() -> SlotDefinition<RatingApi, RatingItemProps, RatingItemState> {
        SlotDefinition::new(
            "item",
            |_, part: &PartContext<RatingApi, RatingItemProps>| {
                part.instance.item_state(part.props.index)
            },
        )
        .key(|props| props.index.to_string().into())
        .props(PropSchema::default().with("index", PropKind::Number))
    }

    fn key(props: &RatingItemProps, _: &Scope) -> SharedString {
        props.index.to_string().into()
    }
}

/// Unstyled wrapper for the app's star content and radio parts.
pub type RatingItem = PartElement<RatingItemPart>;

impl RatingItem {
    /// Creates a star wrapper.
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self::with_props(RatingItemProps { index })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "rating")))]
mod tests;
