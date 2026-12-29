//! Upstream `components/radio/{radio,radio-api,radio-parts}.ts`.
//! Compose `RadioGroup::new().child(Radio::new("one"))`.
//! GPUI registers the group directly with its form and moves focus through
//! mounted native handles.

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
pub enum RadioGroupValueChangeReason {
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

impl From<RadioGroupValueChangeReason> for ChangeReason {
    fn from(reason: RadioGroupValueChangeReason) -> Self {
        match reason {
            RadioGroupValueChangeReason::Imperative => Self::Imperative,
            RadioGroupValueChangeReason::ItemPress => Self::ItemPress,
            RadioGroupValueChangeReason::ListNavigation => Self::ListNavigation,
            RadioGroupValueChangeReason::Reset => Self::Reset,
            RadioGroupValueChangeReason::Restore => Self::Restore,
        }
    }
}

/// Overrides for the reason and input event of a value request.
pub type RadioGroupChangeOptions = ChangeOptions<RadioGroupValueChangeReason>;
type Details = ChangeDetails<RadioGroupValueChangeReason, InputEvent>;
type Listener = Rc<dyn Fn(&Option<SharedString>, &mut Details)>;

/// Options of the group. An outer `None` leaves its value uncontrolled.
#[derive(Clone, Default)]
pub struct RadioGroupOptions {
    /// Controlled value, which may be empty.
    pub value: Option<Option<SharedString>>,
    /// Initially selected value.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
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
    /// Whether arrows wrap. Defaults to true.
    pub r#loop: Option<bool>,
    rtl: bool,
    /// External group controller.
    pub controller: Option<RadioGroupController>,
    /// Enables diagnostics.
    pub debug: bool,
    field_disabled: bool,
}

impl std::fmt::Debug for RadioGroupOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RadioGroupOptions")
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RadioGroupState {
    /// Selected value.
    pub value: Option<SharedString>,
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
pub struct RadioProps {
    /// The radio's value.
    pub value: SharedString,
    /// Excludes the radio from focus and activation.
    pub disabled: bool,
}

/// What an item or indicator shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RadioState {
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

/// Indicator slot state.
pub type RadioIndicatorState = RadioState;

/// Props for a radio indicator.
#[derive(Clone, Debug, Default)]
pub struct RadioGroupIndicatorProps {
    /// Explicit item value, inherited from the containing radio when absent.
    pub value: Option<SharedString>,
    /// Keeps the indicator present while its item is unchecked.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// Props for an indicator inside a radio. The radio supplies the value.
#[derive(Clone, Debug, Default)]
pub struct RadioIndicatorProps {
    /// Keeps the indicator present while its item is unchecked.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

impl From<RadioIndicatorProps> for RadioGroupIndicatorProps {
    fn from(props: RadioIndicatorProps) -> Self {
        Self {
            value: None,
            keep_mounted: props.keep_mounted,
        }
    }
}

/// Persistent value of a radio group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RadioStore {
    value: Option<SharedString>,
    initial: Option<SharedString>,
}

/// The group's API.
#[derive(Debug)]
pub struct RadioGroupApi {
    context: PrimitiveContext<Self>,
    selected: Change<RadioStore, (), Option<SharedString>>,
    changed: Cell<bool>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
    stop: RefCell<Option<SharedString>>,
}

/// The radio group primitive definition.
pub type RadioGroupPrimitive = RadioGroupApi;

impl Primitive for RadioGroupApi {
    const NAME: &'static str = "radio";
    type Options = RadioGroupOptions;
    type State = RadioStore;
    type Key = ();

    fn slots() -> SlotFactory<Self> {
        RadioGroupApi::slots()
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
        let value = options
            .value
            .clone()
            .unwrap_or_else(|| options.default_value.clone());
        RadioStore {
            initial: value.clone(),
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
        };
        api.selected.sync(context.options().value.clone());
        api
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let previous = self.get_value();
        self.selected.sync(context.options().value.clone());
        self.observe_change(previous);
    }
}

impl RadioGroupApi {
    /// Public option schema for the native adapter.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::String)
            .with("defaultValue", PropKind::String)
            .with("onValueChange", PropKind::Callback)
            .with("disabled", PropKind::Boolean)
            .with("readOnly", PropKind::Boolean)
            .with("required", PropKind::Boolean)
            .with("name", PropKind::String)
            .with("form", PropKind::String)
            .with("loop", PropKind::Boolean)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }

    /// Slot definitions of the group, each radio, and its indicator.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(GroupPart::slot())
            .slot(RadioPart::slot())
            .slot(RadioIndicatorPart::slot())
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
    pub fn get_value(&self) -> Option<SharedString> {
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
        value: Option<SharedString>,
        details: RadioGroupChangeOptions,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() || self.context.options().read_only {
            return false;
        }
        if value.as_ref().is_some_and(|value| {
            self.context
                .props::<RadioProps>("root", value)
                .is_some_and(|props| props.disabled)
        }) {
            return false;
        }
        let reason = details
            .reason
            .unwrap_or(RadioGroupValueChangeReason::Imperative);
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
        value: Option<SharedString>,
        interaction: EventDetails<RadioGroupValueChangeReason, InputEvent>,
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

    fn observe_change(&self, previous: Option<SharedString>) {
        let value = self.get_value();
        if value != previous {
            self.changed.set(true);
            self.stop.replace(value);
        }
    }

    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.field_disabled || options.disabled
    }

    fn state_for(&self, props: &RadioProps) -> RadioState {
        let options = self.context.options();
        RadioState {
            checked: self.get_value().as_ref() == Some(&props.value),
            disabled: self.is_disabled() || props.disabled,
            read_only: options.read_only,
            required: options.required,
        }
    }

    fn enabled(&self) -> Vec<Rc<PartHandle>> {
        if self.is_disabled() {
            return vec![];
        }
        self.context
            .parts()
            .all("root")
            .into_iter()
            .filter(|part| {
                part.props::<RadioProps>()
                    .is_some_and(|props| !props.disabled)
            })
            .collect()
    }

    fn chosen_stop(&self) -> Option<Rc<PartHandle>> {
        let items = self.enabled();
        let selected = self.get_value();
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
        for part in self.context.parts().all("root") {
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
        let options = self.context.options();
        let direction = match event.keystroke.key.as_str() {
            "left" => {
                if options.rtl {
                    1
                } else {
                    -1
                }
            }
            "right" => {
                if options.rtl {
                    -1
                } else {
                    1
                }
            }
            "up" => -1,
            "down" => 1,
            _ => return,
        };
        let items = self.enabled();
        let Some(current) = items.iter().position(|item| item.key() == from) else {
            return;
        };
        let next = if self.context.options().r#loop.unwrap_or(true) {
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
        self.stop.replace(Some(next.key().clone()));
        next.focus().focus(window, cx);
        self.refresh_stops();
        self.set_value(
            Some(next.key().clone()),
            RadioGroupChangeOptions {
                reason: Some(RadioGroupValueChangeReason::ListNavigation),
                event: Some(InputEvent::Key(event.clone())),
            },
            cx,
        );
    }
}

impl Control for PrimitiveInstance<RadioGroupApi> {
    fn disabled(&self) -> bool {
        self.is_disabled()
    }
    fn required(&self) -> bool {
        self.context.options().required
    }
    fn validity(&self) -> Validity {
        if self.required() && self.get_value().is_none() {
            Validity::missing(Missing::Select)
        } else {
            Validity::default()
        }
    }
    fn entries(&self, data: &mut FormData) {
        if let (Some(name), Some(value)) = (&self.context.options().name, self.get_value()) {
            data.append(name.clone(), value);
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
        self.context.parts().get("group", "")
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        Control::part(self)?.bounds()
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let value = options
            .default_value
            .clone()
            .or_else(|| self.context.store().get().initial);
        let reason = RadioGroupValueChangeReason::Reset;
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
pub struct GroupPart;
impl PartSpec for GroupPart {
    type Primitive = RadioGroupApi;
    type Props = ();
    type State = RadioGroupState;
    fn slot() -> SlotDefinition<RadioGroupApi, (), RadioGroupState> {
        SlotDefinition::new("group", |_, part: &PartContext<RadioGroupApi, ()>| {
            let value = part.instance.get_value();
            let options = part.instance.context.options();
            RadioGroupState {
                value,
                disabled: part.instance.is_disabled(),
                read_only: options.read_only,
                required: options.required,
            }
        })
        .role(Role::RadioGroup)
        // RadioPart handles keydown on the focused radio.
        .keys(&[])
        .attrs(|_, part| Attrs {
            disabled: part.instance.is_disabled(),
            ..Default::default()
        })
    }
}
impl RootPart for GroupPart {
    fn prepare(options: &mut RadioGroupOptions, scope: &Scope) {
        let field = Around::find(scope, options.form.as_ref(), None).props();
        options.field_disabled = field.disabled;
        if options.name.is_none() {
            options.name = field.name;
        }
    }
    fn rendered(
        group: &Rc<PrimitiveInstance<RadioGroupApi>>,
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
pub type RadioGroup = Root<GroupPart>;

impl RadioGroup {
    /// Starts a group with default options.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_options(RadioGroupOptions::default())
    }

    /// Starts a group with supplied options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: RadioGroupOptions) -> Self {
        Self::make(options)
    }

    /// Supplies the controlled selection, including an explicit empty selection.
    #[must_use]
    pub fn value(self, value: Option<impl Into<SharedString>>) -> Self {
        self.set(|options| options.value = Some(value.map(Into::into)))
    }

    /// Selects the first value of an uncontrolled group.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, value: impl Into<SharedString>) -> Self {
        self.set(|options| options.default_value = Some(value.into()))
    }

    /// Registers a cancellable change handler.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        callback: impl Fn(&Option<SharedString>, &mut Details) + 'static,
    ) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(callback)))
    }

    /// Sets whether arrows wrap.
    #[must_use]
    pub fn r#loop(self, enabled: bool) -> Self {
        self.set(|options| options.r#loop = Some(enabled))
    }

    /// Mirrors horizontal arrows for a right-to-left group.
    #[must_use]
    pub fn rtl(self, enabled: bool) -> Self {
        self.set(|options| options.rtl = enabled)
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
    pub fn controller(self, controller: &RadioGroupController) -> Self {
        self.set(|options| options.controller = Some(controller.clone()))
    }
}

/// The radio item slot implementation.
#[derive(Debug)]
pub struct RadioPart;
impl PartSpec for RadioPart {
    type Primitive = RadioGroupApi;
    type Props = RadioProps;
    type State = RadioState;
    fn key(props: &RadioProps, _: &Scope) -> SharedString {
        props.value.clone()
    }
    fn provide(part: &PartContext<RadioGroupApi, RadioProps>) -> Scope {
        part.around.clone().with(part.props.clone())
    }
    fn bind(
        part: &PartContext<RadioGroupApi, RadioProps>,
        _: SharedString,
        _: &mut Window,
        _: &mut App,
    ) {
        part.instance.refresh_stops();
    }
    fn slot() -> SlotDefinition<RadioGroupApi, RadioProps, RadioState> {
        SlotDefinition::new(
            "root",
            |_, part: &PartContext<RadioGroupApi, RadioProps>| part.instance.state_for(&part.props),
        )
        .key(|props| props.value.clone())
        .role(Role::RadioButton)
        .focusable(|_, part| {
            if part.instance.state_for(&part.props).disabled {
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
                toggled: Some(state.checked.into()),
                disabled: state.disabled,
                ..Default::default()
            }
        })
        .press(|part, press, window, cx| {
            if part.instance.state_for(&part.props).disabled {
                return;
            }
            part.handle.focus().focus(window, cx);
            part.instance.stop.replace(Some(part.props.value.clone()));
            part.instance.refresh_stops();
            if part.instance.context.options().read_only {
                return;
            }
            part.instance.request(
                Some(part.props.value.clone()),
                EventDetails {
                    reason: RadioGroupValueChangeReason::ItemPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                cx,
            );
        })
        .on_key_down(|part, event, window, cx| {
            if event.keystroke.key == "enter" {
                if let Some(form) = part.instance.form() {
                    form.submit_on_enter(event, window, cx);
                } else if !event.keystroke.modifiers.modified() {
                    window.prevent_default();
                }
                return;
            }
            part.instance
                .move_focus(&part.props.value, event, window, cx);
        })
    }
}

/// A single radio in the group.
pub type Radio = PartElement<RadioPart>;

impl Radio {
    /// Creates a radio owning the supplied value.
    #[must_use]
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self::with_props(RadioProps {
            value: value.into(),
            disabled: false,
        })
    }

    /// Changes the item's value.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.value = value.into())
    }

    /// Excludes this radio from focus and activation.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|props| props.disabled = disabled)
    }
}

/// The indicator slot implementation.
#[derive(Debug)]
pub struct RadioIndicatorPart;

fn indicator_owner(
    part: &PartContext<RadioGroupApi, RadioGroupIndicatorProps>,
) -> Option<RadioProps> {
    let owner = part.around.find::<RadioProps>();
    let value = part
        .props
        .value
        .clone()
        .or_else(|| owner.as_ref().map(|props| props.value.clone()))?;
    let disabled = owner
        .filter(|props| props.value == value)
        .or_else(|| {
            part.instance
                .context
                .parts()
                .get("root", &value)?
                .props::<RadioProps>()
        })
        .is_some_and(|props| props.disabled);
    Some(RadioProps { value, disabled })
}

impl PartSpec for RadioIndicatorPart {
    type Primitive = RadioGroupApi;
    type Props = RadioGroupIndicatorProps;
    type State = RadioIndicatorState;
    fn key(props: &RadioGroupIndicatorProps, scope: &Scope) -> SharedString {
        props
            .value
            .clone()
            .or_else(|| scope.find::<RadioProps>().map(|props| props.value.clone()))
            .unwrap_or_default()
    }
    fn slot() -> SlotDefinition<RadioGroupApi, RadioGroupIndicatorProps, RadioIndicatorState> {
        SlotDefinition::new(
            "indicator",
            |_, part: &PartContext<RadioGroupApi, RadioGroupIndicatorProps>| {
                indicator_owner(part)
                    .map(|owner| part.instance.state_for(&owner))
                    .unwrap_or_default()
            },
        )
        .present(|_, part| {
            part.props.keep_mounted
                || indicator_owner(part)
                    .is_some_and(|owner| part.instance.state_for(&owner).checked)
        })
    }
}

/// The indicator slot of the group primitive.
pub type RadioIndicator = PartElement<RadioIndicatorPart>;

impl RadioIndicator {
    /// Creates an indicator for the containing radio.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(RadioIndicatorProps::default().into())
    }

    /// Uses an explicit radio value.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.map_props(|props| props.value = Some(value.into()))
    }

    /// Keeps the indicator in the composition while unchecked.
    #[must_use]
    #[doc(alias = "keepMounted")]
    pub fn keep_mounted(self, keep_mounted: bool) -> Self {
        self.map_props(|props| props.keep_mounted = keep_mounted)
    }
}

/// Access to a mounted radio group.
#[derive(Clone, Debug, Default)]
pub struct RadioGroupController(Controller<RadioGroupApi>);

/// Makes a radio group controller.
#[must_use]
#[doc(alias = "createRadioGroupController")]
pub fn create_radio_group_controller() -> RadioGroupController {
    RadioGroupController(create_controller())
}

impl RadioGroupController {
    /// Reads the selected value of a mounted group.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.0.instance().and_then(|instance| instance.get_value())
    }

    /// Requests a value change on the mounted group.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        details: RadioGroupChangeOptions,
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

/// Agent access to a mounted radio group. Values are stable radio keys.
#[derive(Debug)]
pub struct RadioGroupBinding {
    controller: RadioGroupController,
    label: SharedString,
}

impl RadioGroupBinding {
    /// Connects a field label and the controller used by the radio group.
    pub fn new(label: impl Into<SharedString>, controller: &RadioGroupController) -> Self {
        Self {
            label: label.into(),
            controller: controller.clone(),
        }
    }
}

impl crate::agent::Control for RadioGroupBinding {
    fn name(&self) -> (&str, &str) {
        ("radio-group", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        let Some(group) = self.controller.0.instance() else {
            return Default::default();
        };
        let mut state = crate::agent::State {
            value: serde_json::json!(group.get_value().as_deref()),
            ..Default::default()
        };
        let disabled = group.is_disabled();
        state.properties.insert("disabled".into(), disabled.into());
        if !disabled && !group.context.options().read_only {
            state.actions.push("setValue");
        }
        let mut disabled = Vec::new();
        for radio in group.context.parts().all("root") {
            let key = radio.key().to_string();
            if radio
                .props::<RadioProps>()
                .is_some_and(|props| props.disabled)
            {
                disabled.push(key.clone());
            }
            state.items.push(key);
        }
        state.choice_labels = Some(
            state
                .items
                .iter()
                .map(|key| (serde_json::json!(key), key.clone()))
                .collect(),
        );
        state
            .properties
            .insert("disabledItems".into(), serde_json::json!(disabled));
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [serde_json::Value::String(key)]) = (action, args) else {
            return Err("Expected a radio value".into());
        };
        let group = self
            .controller
            .0
            .instance()
            .ok_or("Radio group is not mounted")?;
        let radio = group
            .context
            .parts()
            .get("root", key)
            .ok_or("Unknown radio value")?;
        if group.is_disabled()
            || group.context.options().read_only
            || radio.props::<RadioProps>().is_none_or(|p| p.disabled)
        {
            return Err("Radio is unavailable".into());
        }
        if group.get_value().as_ref() != Some(radio.key())
            && !group.set_value(
                Some(radio.key().clone()),
                RadioGroupChangeOptions::default(),
                cx,
            )
        {
            return Err("Radio selection canceled".into());
        }
        cx.notify();
        Ok(())
    }

    fn restore(
        &mut self,
        value: &serde_json::Value,
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let value = match value {
            serde_json::Value::Null => None,
            serde_json::Value::String(key) => Some(SharedString::from(key.clone())),
            _ => return Err("Expected a saved radio selection".into()),
        };
        let group = self
            .controller
            .0
            .instance()
            .ok_or("Radio group is not mounted")?;
        if group.get_value() != value
            && !group.request(
                value,
                EventDetails {
                    reason: RadioGroupValueChangeReason::Restore,
                    event: None,
                    source: ChangeOptions::default()
                        .resolve(ChangeReason::Restore)
                        .source,
                },
                cx,
            )
        {
            return Err("Radio restoration was canceled".into());
        }
        cx.notify();
        Ok(())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "radio")))]
mod tests {
    use super::*;
    use crate::kernel::{BaseSlotProps, define_primitive};
    use gpui::{TestAppContext, prelude::*};

    struct Options {
        group: RadioGroupOptions,
        field_disabled: bool,
    }
    impl gpui::Render for Options {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            crate::field::Field::new()
                .name("fruit")
                .disabled(self.field_disabled)
                .child(
                    RadioGroup::with_options(self.group.clone()).children(
                        ["Apple", "Banana", "Cherry"]
                            .map(|key| Radio::new(key).disabled(key == "Banana").child(key)),
                    ),
                )
        }
    }

    fn mount_group(
        cx: &mut TestAppContext,
        mut group: RadioGroupOptions,
    ) -> (
        RadioGroupController,
        gpui::Entity<Options>,
        &mut gpui::VisualTestContext,
    ) {
        let controller = create_radio_group_controller();
        group.controller = Some(controller.clone());
        let (view, cx) = cx.add_window_view(|_, _| Options {
            group,
            field_disabled: false,
        });
        crate::testing::settle(cx);
        (controller, view, cx)
    }

    #[gpui::test]
    fn mounted_radio_group_disabling_guards_both_radios_and_agent(app: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            field::FieldSet,
            page::AgentStep,
        };
        use gpui::{Modifiers, px};
        use serde_json::json;

        struct Sizes {
            controller: RadioGroupController,
            disabled: bool,
            inherited: bool,
        }

        impl gpui::Render for Sizes {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let disabled = self.disabled;
                FieldSet::new().disabled(disabled && self.inherited).child(
                    RadioGroup::with_options(RadioGroupOptions {
                        controller: Some(self.controller.clone()),
                        default_value: Some("s".into()),
                        disabled: disabled && !self.inherited,
                        ..Default::default()
                    })
                    .children([("s", "Small"), ("m", "Medium")].map(
                        |(key, label)| {
                            Radio::new(key).render(move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled, "{label}");
                                assert_eq!(props.attrs_mut().disabled, disabled, "{label}");
                                props.apply(gpui::div().w(px(60.)).h(px(24.)).child(label))
                            })
                        },
                    )),
                )
            }
        }

        for inherited in [false, true] {
            let controller = create_radio_group_controller();
            let (view, cx) = app.add_window_view(|_, _| Sizes {
                controller: controller.clone(),
                disabled: true,
                inherited,
            });
            cx.update(|window, _| window.activate_window());
            crate::testing::settle(cx);
            let binding = cx.new(|_| RadioGroupBinding::new("Size", &controller));
            let agent = cx.new(|cx| {
                let mut agent = Agent::default();
                agent.track(&binding, Access::Interactive, cx);
                agent
            });
            let select = |key: &str| AgentStep {
                r#ref: "Size".into(),
                action: "setValue".into(),
                args: vec![json!(key)],
            };

            for disabled in [true, false, true] {
                view.update(cx, |view, cx| {
                    view.disabled = disabled;
                    cx.notify();
                });
                crate::testing::settle(cx);
                let group = controller.0.instance().unwrap();
                for key in ["m", "s"] {
                    let part = group.context.parts().get("root", key).unwrap();
                    cx.simulate_click(part.bounds().unwrap().center(), Modifiers::none());
                    crate::testing::settle(cx);
                    assert_eq!(
                        controller.get_value().as_deref(),
                        Some(if disabled { "s" } else { key })
                    );
                }

                agent.update(cx, |agent, cx| {
                    let snapshot = agent.snapshot(cx);
                    assert_eq!(snapshot.len(), 1);
                    let state = &snapshot[0].state;
                    assert_eq!(state.properties.get("disabled"), Some(&json!(disabled)));
                    assert_eq!(state.value, json!("s"));
                    if disabled {
                        assert!(state.actions.is_empty());
                        assert!(agent.act(&[select("m")], cx).is_err());
                        assert_eq!(controller.get_value().as_deref(), Some("s"));
                    } else {
                        assert_eq!(state.actions, ["setValue"]);
                        agent.act(&[select("m")], cx).unwrap();
                        assert_eq!(controller.get_value().as_deref(), Some("m"));
                        agent.act(&[select("s")], cx).unwrap();
                        assert_eq!(controller.get_value().as_deref(), Some("s"));
                    }
                });
            }
        }
    }

    #[gpui::test]
    fn radio_group_guards_public_restore_and_accepts_saved_state(cx: &mut TestAppContext) {
        use crate::agent::Control as _;

        for (disabled, read_only, field_disabled) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            let (controller, view, cx) = mount_group(
                cx,
                RadioGroupOptions {
                    disabled,
                    read_only,
                    ..Default::default()
                },
            );
            if field_disabled {
                view.update(cx, |view, cx| {
                    view.field_disabled = true;
                    cx.notify();
                });
                crate::testing::settle(cx);
            }
            let binding = cx.new(|_| RadioGroupBinding::new("Fruit", &controller));
            cx.update(|_, cx| {
                assert!(!controller.set_value(
                    Some("Cherry".into()),
                    RadioGroupChangeOptions {
                        reason: Some(RadioGroupValueChangeReason::Restore),
                        event: None,
                    },
                    cx,
                ));
                assert_eq!(controller.get_value(), None);
                binding.update(cx, |binding, cx| {
                    binding.restore(&serde_json::json!("Cherry"), cx).unwrap()
                });
            });
            assert_eq!(controller.get_value().as_deref(), Some("Cherry"));
        }
    }

    #[gpui::test]
    fn radio_public_restore_rejects_a_disabled_item(cx: &mut TestAppContext) {
        let (controller, _, cx) = mount_group(cx, RadioGroupOptions::default());
        let restore = RadioGroupChangeOptions {
            reason: Some(RadioGroupValueChangeReason::Restore),
            event: None,
        };
        cx.update(|_, cx| {
            assert!(!controller.set_value(Some("Banana".into()), restore.clone(), cx));
            assert_eq!(controller.get_value(), None);
            assert!(controller.set_value(Some("Cherry".into()), restore, cx));
        });
        assert_eq!(controller.get_value().as_deref(), Some("Cherry"));
    }

    #[gpui::test]
    fn mounted_radio_group_submits_one_value_without_a_hidden_input(cx: &mut TestAppContext) {
        use crate::form::Form;
        use gpui::{InteractiveElement as _, KeyDownEvent, Keystroke};
        use std::cell::Cell;

        struct Fixture {
            radio: RadioGroupController,
            cancel_enter: Rc<Cell<bool>>,
            bubbled_enters: Rc<Cell<usize>>,
            submissions: Rc<std::cell::RefCell<Vec<Vec<String>>>>,
        }
        impl gpui::Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let submissions = self.submissions.clone();
                let cancel_enter = self.cancel_enter.clone();
                let bubbled_enters = self.bubbled_enters.clone();
                let form = Form::new()
                    .on_submit(move |data, _, _| {
                        submissions.borrow_mut().push(
                            data.iter()
                                .map(|(name, value)| format!("{name}={value}"))
                                .collect(),
                        );
                    })
                    .child(
                        RadioGroup::with_options(RadioGroupOptions {
                            name: Some("fruit".into()),
                            default_value: Some("apple".into()),
                            controller: Some(self.radio.clone()),
                            ..Default::default()
                        })
                        .child(
                            Radio::new("apple").child("Apple").child(
                                RadioIndicator::new().child(
                                    gpui::div()
                                        .id("apple-mark")
                                        .debug_selector(|| "apple-mark".into())
                                        .child("Selected apple"),
                                ),
                            ),
                        )
                        .child(Radio::new("banana").disabled(true).child("Banana"))
                        .child(
                            Radio::new("cherry").child("Cherry").child(
                                RadioIndicator::new().child(
                                    gpui::div()
                                        .id("cherry-mark")
                                        .debug_selector(|| "cherry-mark".into())
                                        .child("Selected cherry"),
                                ),
                            ),
                        ),
                    );
                gpui::div()
                    .capture_key_down(move |event, window, _| {
                        if event.keystroke.key == "enter" && cancel_enter.get() {
                            window.prevent_default();
                        }
                    })
                    .on_key_down(move |event, window, _| {
                        if event.keystroke.key == "enter" {
                            assert_eq!(
                                window.default_prevented(),
                                !event.keystroke.modifiers.modified()
                            );
                            bubbled_enters.set(bubbled_enters.get() + 1);
                        }
                    })
                    .child(form)
            }
        }
        let radio = create_radio_group_controller();
        let cancel_enter = Rc::new(Cell::new(false));
        let bubbled_enters = Rc::new(Cell::new(0));
        let submissions = Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut view = crate::testing::mount(cx, |_, _| Fixture {
            radio: radio.clone(),
            cancel_enter: cancel_enter.clone(),
            bubbled_enters: bubbled_enters.clone(),
            submissions: submissions.clone(),
        });
        #[cfg(debug_assertions)]
        {
            assert!(view.part("apple-mark").is_some());
            assert!(view.part("cherry-mark").is_none());
        }
        view.context().update(|window, cx| radio.focus(window, cx));
        view.keys("down");
        view.settle();
        assert_eq!(radio.get_value().as_deref(), Some("cherry"));
        #[cfg(debug_assertions)]
        {
            assert!(view.part("apple-mark").is_none());
            assert!(view.part("cherry-mark").is_some());
        }
        view.keys("enter");
        view.context().simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
        view.keys("shift-enter");
        cancel_enter.set(true);
        view.keys("enter");
        view.settle();
        assert_eq!(*submissions.borrow(), [vec!["fruit=cherry".to_owned()]]);
        assert_eq!(bubbled_enters.get(), 4);
        assert_eq!(radio.get_value().as_deref(), Some("cherry"));
    }

    #[gpui::test]
    fn radio_rtl_only_mirrors_horizontal_arrows(cx: &mut TestAppContext) {
        let (controller, _, cx) = mount_group(
            cx,
            RadioGroupOptions {
                default_value: Some("Apple".into()),
                rtl: true,
                r#loop: Some(false),
                ..Default::default()
            },
        );
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        assert_eq!(controller.get_value().as_deref(), Some("Cherry"));
        cx.simulate_keystrokes("up");
        assert_eq!(controller.get_value().as_deref(), Some("Apple"));
        cx.simulate_keystrokes("left");
        assert_eq!(controller.get_value().as_deref(), Some("Cherry"));
        cx.simulate_keystrokes("right");
        assert_eq!(controller.get_value().as_deref(), Some("Apple"));
    }

    #[gpui::test]
    fn choice_field_disable_preserves_owner_state(cx: &mut TestAppContext) {
        use crate::agent::Control as _;
        let (controller, view, cx) = mount_group(
            cx,
            RadioGroupOptions {
                default_value: Some("Apple".into()),
                ..Default::default()
            },
        );
        let binding = cx.new(|_| RadioGroupBinding::new("Fruit", &controller));
        for (field, owner) in [
            (true, false),
            (true, true),
            (false, true),
            (true, false),
            (false, false),
        ] {
            view.update(cx, |v, cx| {
                v.group.disabled = owner;
                v.field_disabled = field;
                cx.notify();
            });
            crate::testing::settle(cx);
            let disabled = field || owner;
            assert_eq!(controller.0.instance().unwrap().is_disabled(), disabled);
            binding.update(cx, |b, cx| {
                assert_eq!(b.inspect().actions.is_empty(), disabled);
                assert_eq!(
                    b.apply("setValue", &["Cherry".into()], cx).is_err(),
                    disabled
                );
            });
            assert_eq!(
                controller.get_value().as_deref(),
                Some(if disabled { "Apple" } else { "Cherry" })
            );
        }
    }

    #[gpui::test]
    fn radio_controller_cannot_check_disabled_items_and_reset_restores_default(
        cx: &mut TestAppContext,
    ) {
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = changes.clone();
        let (controller, _, cx) = mount_group(
            cx,
            RadioGroupOptions {
                default_value: Some("Apple".into()),
                on_value_change: Some(Rc::new(move |v, d| {
                    observed
                        .borrow_mut()
                        .push((v.clone(), d.interaction.reason))
                })),
                ..Default::default()
            },
        );
        cx.update(|window, cx| {
            assert!(controller.set_value(None, Default::default(), cx));
            changes.borrow_mut().clear();
            assert!(!controller.set_value(Some("Banana".into()), Default::default(), cx));
            assert_eq!(controller.get_value(), None);
            assert!(changes.borrow().is_empty());
            assert!(controller.set_value(Some("Cherry".into()), Default::default(), cx));
            let instance = controller.0.instance().unwrap();
            Control::reset(&*instance, window, cx);
            assert_eq!(controller.get_value().as_deref(), Some("Apple"));
            assert_eq!(
                &*changes.borrow(),
                &[
                    (
                        Some("Cherry".into()),
                        RadioGroupValueChangeReason::Imperative
                    ),
                    (Some("Apple".into()), RadioGroupValueChangeReason::Reset)
                ]
            );
        });
    }

    #[gpui::test]
    fn controlled_choice_callbacks_only_run_for_proposed_input(cx: &mut TestAppContext) {
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = changes.clone();
        let (controller, view, cx) = mount_group(
            cx,
            RadioGroupOptions {
                value: Some(Some("Apple".into())),
                on_value_change: Some(Rc::new(move |v, d| {
                    observed
                        .borrow_mut()
                        .push((v.clone(), d.interaction.reason))
                })),
                ..Default::default()
            },
        );
        cx.update(|w, cx| controller.focus(w, cx));
        cx.simulate_keystrokes("right");
        assert_eq!(controller.get_value().as_deref(), Some("Apple"));
        for key in [Some("Cherry"), None] {
            view.update(cx, |v, cx| {
                v.group.value = Some(key.map(Into::into));
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(controller.get_value().as_deref(), key);
            assert_eq!(
                &*changes.borrow(),
                &[(
                    Some("Cherry".into()),
                    RadioGroupValueChangeReason::ListNavigation
                )]
            );
        }
    }

    #[gpui::test]
    fn rejects_disabled_radio_before_binding(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let group =
                define_primitive::<RadioGroupApi>().create("r", RadioGroupOptions::default());
            for (value, disabled) in [("a", true), ("b", false)] {
                let _ = group
                    .part::<_, RadioState>(
                        "root",
                        BaseSlotProps::default(),
                        Rc::new(RadioProps {
                            value: value.into(),
                            disabled,
                        }),
                        cx,
                    )
                    .unwrap();
            }
            assert!(!group.set_value(Some("a".into()), RadioGroupChangeOptions::default(), cx));
            assert_eq!(group.get_value(), None);
            assert!(group.set_value(Some("b".into()), RadioGroupChangeOptions::default(), cx));
            assert_eq!(group.get_value().as_deref(), Some("b"));
        });
    }

    #[gpui::test]
    fn radio_pattern_checks_selection_and_focus_across_mounted_choices(cx: &mut TestAppContext) {
        use crate::testing::{Pattern, PatternNode, PatternSnapshot, check_pattern, mount};
        struct Sizes {
            controller: RadioGroupController,
            read_only: bool,
            disable_medium: bool,
        }
        impl gpui::Render for Sizes {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                RadioGroup::new()
                    .controller(&self.controller)
                    .aria_label("Size")
                    .default_value(if self.disable_medium {
                        "Small"
                    } else {
                        "Medium"
                    })
                    .read_only(self.read_only)
                    .child(Radio::new("Small").child("Small"))
                    .child(
                        Radio::new("Medium")
                            .disabled(self.disable_medium)
                            .child("Medium"),
                    )
                    .child(Radio::new("Large").child("Large"))
            }
        }
        for (read_only, disable_medium) in [(false, false), (true, false), (false, true)] {
            let controller = create_radio_group_controller();
            let mut view = mount(cx, |_, _| Sizes {
                controller: controller.clone(),
                read_only,
                disable_medium,
            });
            let initial = if disable_medium { "Small" } else { "Medium" };
            view.keys("tab");
            let focus = view.read(|_, window, cx| window.focused(cx)).unwrap();
            check_pattern(&mut view, Pattern::RadioGroup, |_, _, _| {
                let instance = controller.0.instance().unwrap();
                let api = instance.api();
                let mut group = PatternNode::new("size", gpui::Role::RadioGroup);
                group.name = "Size".into();
                group.read_only = instance.options().read_only;
                let mut nodes = vec![group];
                for part in api.context.parts().all("root") {
                    let props = part.props::<RadioProps>().unwrap();
                    let state = api.state_for(&props);
                    let mut node =
                        PatternNode::new(props.value.to_string(), gpui::Role::RadioButton);
                    node.name = props.value.to_string();
                    node.parent = Some("size".into());
                    node.toggled = Some(state.checked.into());
                    node.disabled = state.disabled;
                    node.focus = Some(part.focus().clone());
                    node.tab_stop = api
                        .chosen_stop()
                        .is_some_and(|stop| stop.key() == part.key());
                    nodes.push(node);
                }
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            })
            .unwrap();
            assert_eq!(controller.get_value().as_deref(), Some(initial));
            assert!(view.read(|_, window, _| focus.is_focused(window)));
        }
    }

    #[gpui::test]
    fn arrows_skip_disabled_radios_and_respect_loop(cx: &mut TestAppContext) {
        struct View(RadioGroupController, Option<bool>);
        impl gpui::Render for View {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                RadioGroup::with_options(RadioGroupOptions {
                    r#loop: self.1,
                    ..Default::default()
                })
                .controller(&self.0)
                .default_value("a")
                .child(Radio::new("a").child("A"))
                .child(Radio::new("b").disabled(true).child("B"))
                .child(Radio::new("c").child("C"))
            }
        }
        for looping in [None, Some(false), Some(true)] {
            let controller = create_radio_group_controller();
            let (_, cx) = cx.add_window_view(|_, _| View(controller.clone(), looping));
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("right");
            assert_eq!(controller.get_value().as_deref(), Some("c"));
            cx.simulate_keystrokes("right");
            let expected = if looping == Some(false) { "c" } else { "a" };
            assert_eq!(controller.get_value().as_deref(), Some(expected));
        }
    }
}
