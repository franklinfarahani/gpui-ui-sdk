#![doc(alias = "segmented-control")]
//! Upstream `components/segmented-control/segmented-control.ts`.
//! Compose `SegmentedControl::new().child(SegmentedControlItem::new("one"))`.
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
pub enum SegmentedControlValueChangeReason {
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

impl From<SegmentedControlValueChangeReason> for ChangeReason {
    fn from(reason: SegmentedControlValueChangeReason) -> Self {
        match reason {
            SegmentedControlValueChangeReason::Imperative => Self::Imperative,
            SegmentedControlValueChangeReason::ItemPress => Self::ItemPress,
            SegmentedControlValueChangeReason::ListNavigation => Self::ListNavigation,
            SegmentedControlValueChangeReason::Reset => Self::Reset,
            SegmentedControlValueChangeReason::Restore => Self::Restore,
        }
    }
}

/// Overrides for the reason and input event of a value request.
pub type SegmentedControlChangeOptions = ChangeOptions<SegmentedControlValueChangeReason>;
type Details = ChangeDetails<SegmentedControlValueChangeReason, InputEvent>;
type Listener = Rc<dyn Fn(&Option<SharedString>, &mut Details)>;

/// Options of the group. An outer `None` leaves its value uncontrolled.
#[derive(Clone, Default)]
pub struct SegmentedControlOptions {
    /// Controlled value, which may be empty.
    pub value: Option<Option<SharedString>>,
    /// Initially selected value.
    /// Use `Some(None)` to clear the reset default explicitly.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Option<SharedString>>,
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
    /// Whether arrows wrap. Defaults to true.
    pub r#loop: Option<bool>,
    /// External group controller.
    pub controller: Option<SegmentedControlController>,
    /// Enables diagnostics.
    pub debug: bool,
    field_disabled: bool,
    toolbar_disabled: bool,
    /// Direction in which the items are laid out.
    pub orientation: SegmentedControlOrientation,
}

impl std::fmt::Debug for SegmentedControlOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentedControlOptions")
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
pub struct SegmentedControlState {
    /// Direction in which the items are laid out.
    pub orientation: SegmentedControlOrientation,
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
pub struct SegmentedControlItemProps {
    /// The radio's value.
    pub value: SharedString,
    /// Excludes the radio from focus and activation.
    pub disabled: bool,
}

/// What an item or indicator shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SegmentedControlItemState {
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SegmentedControlStore {
    value: Option<SharedString>,
    initial: Option<SharedString>,
}

/// The group's API.
pub struct SegmentedControlApi {
    context: PrimitiveContext<Self>,
    selected: Change<SegmentedControlStore, (), Option<SharedString>>,
    changed: Cell<bool>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
    stop: RefCell<Option<SharedString>>,
    direction: Cell<SegmentedControlDirection>,
    hovered: RefCell<Option<SharedString>>,
    indicator: RefCell<Option<crate::selection::indicator::Indicator>>,
    geometry: Cell<Option<Bounds<Pixels>>>,
}

/// The radio group primitive definition.
pub type SegmentedControlPrimitive = SegmentedControlApi;

impl Primitive for SegmentedControlApi {
    const NAME: &'static str = "segmented-control";
    type Options = SegmentedControlOptions;
    type State = SegmentedControlStore;
    type Key = ();

    fn options() -> PropSchema {
        SegmentedControlApi::options()
    }

    fn slots() -> SlotFactory<Self> {
        SegmentedControlApi::slots()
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
        let value = options
            .value
            .clone()
            .unwrap_or_else(|| options.default_value.clone().flatten());
        SegmentedControlStore {
            initial: options
                .default_value
                .clone()
                .unwrap_or_else(|| value.clone()),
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
            direction: Cell::default(),
            hovered: RefCell::default(),
            indicator: RefCell::default(),
            geometry: Cell::default(),
        };
        api.selected.sync(context.options().value.clone());
        api
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        if let Some(default) = context.options().default_value.clone() {
            context
                .store()
                .update(vec![()], true, |state| state.initial = default);
        }
        let previous = self.get_value();
        self.selected.sync(context.options().value.clone());
        self.observe_change(previous);
    }
}

impl SegmentedControlApi {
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
            .with("orientation", PropKind::String)
    }

    /// Slot definitions of the group, each radio, and its indicator.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(SegmentedControlRootPart::slot())
            .slot(SegmentedControlItemPart::slot())
            .slot(SegmentedControlIndicatorPart::slot())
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
        details: SegmentedControlChangeOptions,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() || self.context.options().read_only {
            return false;
        }
        if value.as_ref().is_some_and(|value| {
            self.context
                .props::<SegmentedControlItemProps>("item", value)
                .is_some_and(|props| props.disabled)
        }) {
            return false;
        }

        let reason = details
            .reason
            .unwrap_or(SegmentedControlValueChangeReason::Imperative);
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
        interaction: EventDetails<SegmentedControlValueChangeReason, InputEvent>,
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
            self.update_direction(previous.as_ref(), value.as_ref());
            self.stop.replace(value);
        }
    }

    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.field_disabled || options.disabled || options.toolbar_disabled
    }

    fn submitted_value(&self) -> Option<SharedString> {
        let key = self.get_value()?;
        self.context
            .parts()
            .get("item", &key)?
            .props::<SegmentedControlItemProps>()
            .filter(|props| !props.disabled)
            .map(|_| key)
    }

    fn state_for(&self, props: &SegmentedControlItemProps) -> SegmentedControlItemState {
        let options = self.context.options();
        SegmentedControlItemState {
            checked: self.get_value().as_ref() == Some(&props.value),
            disabled: self.is_disabled() || props.disabled,
            read_only: options.read_only,
            required: options.required && !options.toolbar_disabled,
        }
    }

    fn enabled(&self) -> Vec<Rc<PartHandle>> {
        let options = self.context.options();
        if options.disabled || options.field_disabled {
            return vec![];
        }
        self.context
            .parts()
            .all("item")
            .into_iter()
            .filter(|part| {
                part.props::<SegmentedControlItemProps>()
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
        for part in self.context.parts().all("item") {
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
            SegmentedControlChangeOptions {
                reason: Some(SegmentedControlValueChangeReason::ListNavigation),
                event: Some(InputEvent::Key(event.clone())),
            },
            cx,
        );
    }
}

impl Control for PrimitiveInstance<SegmentedControlApi> {
    fn disabled(&self) -> bool {
        self.is_disabled()
    }
    fn required(&self) -> bool {
        let options = self.context.options();
        options.required && !options.toolbar_disabled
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
        let reason = SegmentedControlValueChangeReason::Reset;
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
pub struct SegmentedControlRootPart;
impl PartSpec for SegmentedControlRootPart {
    type Primitive = SegmentedControlApi;
    type Props = ();
    type State = SegmentedControlState;
    fn slot() -> SlotDefinition<SegmentedControlApi, (), SegmentedControlState> {
        SlotDefinition::new("root", |_, part: &PartContext<SegmentedControlApi, ()>| {
            let value = part.instance.get_value();
            let options = part.instance.context.options();
            SegmentedControlState {
                value,
                disabled: part.instance.is_disabled(),
                read_only: options.read_only,
                required: options.required && !options.toolbar_disabled,
                orientation: options.orientation,
            }
        })
        .attrs(|_, part| Attrs {
            disabled: part.instance.is_disabled(),
            role: Some(Role::RadioGroup),
            orientation: Some(match part.instance.context.options().orientation {
                SegmentedControlOrientation::Horizontal => gpui::Orientation::Horizontal,
                SegmentedControlOrientation::Vertical => gpui::Orientation::Vertical,
            }),
            ..Default::default()
        })
    }
}
impl RootPart for SegmentedControlRootPart {
    fn extra(instance: &Rc<PrimitiveInstance<SegmentedControlApi>>) -> Option<gpui::AnyElement> {
        use gpui::IntoElement as _;
        let instance = Rc::downgrade(instance);
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    if let Some(instance) = instance.upgrade() {
                        Self::measure(&instance, cx);
                    }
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

    fn prepare(options: &mut SegmentedControlOptions, scope: &Scope) {
        if let Some(toolbar) = scope.find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>() {
            options.toolbar_disabled = crate::toolbar::segmented_disabled(&toolbar, scope);
        }
        let field = Around::find(scope, options.form.as_ref(), None).props();
        options.field_disabled |= field.disabled;
        if options.name.is_none() {
            options.name = field.name;
        }
    }
    fn rendered(
        group: &Rc<PrimitiveInstance<SegmentedControlApi>>,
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
pub type SegmentedControl = Root<SegmentedControlRootPart>;

impl SegmentedControl {
    /// Starts a group with default options.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_options(SegmentedControlOptions::default())
    }

    /// Starts a group with supplied options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: SegmentedControlOptions) -> Self {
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
        self.set(|options| options.default_value = Some(Some(value.into())))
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
    pub fn controller(self, controller: &SegmentedControlController) -> Self {
        self.set(|options| options.controller = Some(controller.clone()))
    }
}

/// The radio item slot implementation.
#[derive(Debug)]
pub struct SegmentedControlItemPart;
impl PartSpec for SegmentedControlItemPart {
    type Primitive = SegmentedControlApi;
    type Props = SegmentedControlItemProps;
    type State = SegmentedControlItemState;
    fn key(props: &SegmentedControlItemProps, _: &Scope) -> SharedString {
        props.value.clone()
    }
    fn provide(part: &PartContext<SegmentedControlApi, SegmentedControlItemProps>) -> Scope {
        part.around.clone().with(part.props.clone())
    }
    fn bind(
        part: &PartContext<SegmentedControlApi, SegmentedControlItemProps>,
        _: SharedString,
        _: &mut Window,
        _: &mut App,
    ) {
        if let Some(toolbar) = part
            .around
            .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
        {
            let options = part.instance.context.options();
            crate::toolbar::update_segment(
                &toolbar,
                segment_key(part),
                part.instance.state_for(&part.props).disabled,
                !(part.props.disabled || options.disabled || options.field_disabled),
            );
        } else {
            part.instance.refresh_stops();
        }
    }
    fn slot()
    -> SlotDefinition<SegmentedControlApi, SegmentedControlItemProps, SegmentedControlItemState>
    {
        SlotDefinition::new(
            "item",
            |_, part: &PartContext<SegmentedControlApi, SegmentedControlItemProps>| {
                part.instance.state_for(&part.props)
            },
        )
        .key(|props| props.value.clone())
        .props(
            PropSchema::default()
                .with("value", PropKind::String)
                .with("disabled", PropKind::Boolean),
        )
        .role(Role::RadioButton)
        .focusable(|_, part| {
            if let Some(toolbar) = part
                .around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
            {
                let options = part.instance.context.options();
                return if part.props.disabled || options.disabled || options.field_disabled {
                    Focusable::No
                } else if crate::toolbar::segment_tab_stop(
                    &toolbar,
                    segment_key(part),
                    part.handle.clone(),
                ) {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                };
            }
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
        .bind_native(|part, window, cx| {
            part.around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
                .map_or_else(
                    || crate::kernel::Subscription::new(|| {}),
                    |toolbar| {
                        crate::toolbar::bind_segment(
                            &toolbar,
                            segment_key(part),
                            part.handle.clone(),
                            window,
                            cx,
                        )
                    },
                )
        })
        .press(|part, press, window, cx| {
            if part.instance.state_for(&part.props).disabled {
                let options = part.instance.context.options();
                if options.toolbar_disabled
                    && !(options.disabled || options.field_disabled || part.props.disabled)
                {
                    part.handle.focus().focus(window, cx);
                }
                return;
            }
            part.handle.focus().focus(window, cx);
            if part
                .around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
                .is_none()
            {
                part.instance.stop.replace(Some(part.handle.key().clone()));
                part.instance.refresh_stops();
            }
            if part.instance.context.options().read_only {
                return;
            }
            part.instance.request(
                Some(part.props.value.clone()),
                EventDetails {
                    reason: SegmentedControlValueChangeReason::ItemPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                cx,
            );
        })
        .on_key_down(|part, event, window, cx| {
            if window.default_prevented() {
                return;
            }
            if let Some(toolbar) = part
                .around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
            {
                if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                    window.prevent_default();
                    cx.stop_propagation();
                    if !event.is_held {
                        part.instance.set_value(
                            Some(part.props.value.clone()),
                            SegmentedControlChangeOptions {
                                reason: Some(SegmentedControlValueChangeReason::ItemPress),
                                event: Some(InputEvent::Key(event.clone())),
                            },
                            cx,
                        );
                    }
                } else {
                    crate::toolbar::segment_keydown(&toolbar, &part.handle, event, window, cx);
                }
                return;
            }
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

fn segment_key(part: &PartContext<SegmentedControlApi, SegmentedControlItemProps>) -> SharedString {
    format!(
        "segmented-control:{:p}:{}",
        Rc::as_ptr(&part.instance),
        part.handle.key()
    )
    .into()
}

/// A single radio in the group.
pub type SegmentedControlItem = PartElement<SegmentedControlItemPart>;

impl SegmentedControlItem {
    /// Creates a part owning the supplied value.
    #[must_use]
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self::with_props(SegmentedControlItemProps {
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

/// Access to a mounted radio group.
#[derive(Clone, Debug, Default)]
pub struct SegmentedControlController(Controller<SegmentedControlApi>);

/// Makes a radio group controller.
#[must_use]
#[doc(alias = "createSegmentedControlController")]
pub fn create_segmented_control_controller() -> SegmentedControlController {
    SegmentedControlController(create_controller())
}

impl SegmentedControlController {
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
        details: SegmentedControlChangeOptions,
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

impl std::fmt::Debug for SegmentedControlApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentedControlApi")
            .field("context", &self.context)
            .finish_non_exhaustive()
    }
}

/// Which way the items run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentedControlOrientation {
    /// Items run on the horizontal axis.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Items run on the vertical axis.
    #[doc(alias = "vertical")]
    Vertical,
}

/// Which way the selected item last moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentedControlDirection {
    /// No movement.
    #[default]
    #[doc(alias = "none")]
    None,
    /// Toward the start of the vertical axis.
    #[doc(alias = "up")]
    Up,
    /// Toward the end of the vertical axis.
    #[doc(alias = "down")]
    Down,
    /// Toward the start of the horizontal axis.
    #[doc(alias = "left")]
    Left,
    /// Toward the end of the horizontal axis.
    #[doc(alias = "right")]
    Right,
}

/// Input for the selection indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SegmentedControlIndicatorProps {
    /// Whether the indicator follows the hovered item.
    #[doc(alias = "followHover")]
    pub follow_hover: bool,
}

/// State for the indicator's position and movement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SegmentedControlIndicatorState {
    /// Selected value, even when hovering over another item.
    pub value: Option<SharedString>,
    /// Direction in which the items are laid out.
    pub orientation: SegmentedControlOrientation,
    /// Which way the selected item last moved.
    pub direction: SegmentedControlDirection,
    /// Measured item bounds relative to the root. `None` means no target.
    pub bounds: Option<Bounds<Pixels>>,
}

impl SegmentedControlApi {
    fn update_direction(&self, previous: Option<&SharedString>, current: Option<&SharedString>) {
        use crate::selection::indicator::{Direction, Orientation, direction_between};
        let point = |key: &SharedString| {
            self.context
                .parts()
                .get("item", key)?
                .bounds()
                .map(|bounds| bounds.origin)
        };
        let orientation = match self.context.options().orientation {
            SegmentedControlOrientation::Horizontal => Orientation::Horizontal,
            SegmentedControlOrientation::Vertical => Orientation::Vertical,
        };
        self.direction.set(
            match direction_between(
                previous.and_then(point),
                current.and_then(point),
                orientation,
            ) {
                Some(Direction::Up) => SegmentedControlDirection::Up,
                Some(Direction::Down) => SegmentedControlDirection::Down,
                Some(Direction::Left) => SegmentedControlDirection::Left,
                Some(Direction::Right) => SegmentedControlDirection::Right,
                None => SegmentedControlDirection::None,
            },
        );
    }

    fn update_hover(&self, point: gpui::Point<Pixels>, cx: &mut App) {
        let follow = self
            .context
            .parts()
            .get("indicator", "")
            .and_then(|part| part.props::<SegmentedControlIndicatorProps>())
            .is_some_and(|props| props.follow_hover);
        let over = follow
            .then(|| {
                self.enabled()
                    .iter()
                    .rev()
                    .find(|part| part.bounds().is_some_and(|bounds| bounds.contains(&point)))
                    .map(|part| part.key().clone())
            })
            .flatten();
        let over = over.or_else(|| {
            self.context
                .parts()
                .get("root", "")?
                .bounds()?
                .contains(&point)
                .then(|| self.hovered.borrow().clone())
                .flatten()
        });
        if over != *self.hovered.borrow() {
            self.hovered.replace(over);
            if let Some(binding) = self.indicator.borrow().as_ref() {
                binding.remeasure(cx);
            }
        }
    }
}

impl SegmentedControlRootPart {
    fn measure(instance: &Rc<PrimitiveInstance<SegmentedControlApi>>, cx: &mut App) {
        use crate::selection::indicator::{ListGeometry, Measurement, bind_indicator};
        if instance.context.parts().get("indicator", "").is_none() {
            instance.indicator.take();
            instance.geometry.set(None);
            return;
        }
        if let Some(binding) = instance.indicator.borrow().as_ref() {
            binding.remeasure(cx);
            return;
        }
        let read = Rc::downgrade(instance);
        let write = read.clone();
        let binding = bind_indicator(
            move |_| {
                let Some(instance) = read.upgrade() else {
                    return Measurement::Empty;
                };
                let Some(root) = instance
                    .context
                    .parts()
                    .get("root", "")
                    .and_then(|root| root.bounds())
                else {
                    return Measurement::Hidden;
                };
                let follow = instance
                    .context
                    .parts()
                    .get("indicator", "")
                    .and_then(|part| part.props::<SegmentedControlIndicatorProps>())
                    .is_some_and(|props| props.follow_hover);
                let hovered = follow.then(|| instance.hovered.borrow().clone()).flatten();
                let target = hovered.or_else(|| instance.get_value());
                let Some(item) = target
                    .and_then(|target| instance.context.parts().get("item", &target)?.bounds())
                else {
                    return Measurement::Empty;
                };
                Measurement::Item {
                    list: ListGeometry {
                        origin: root.origin,
                        area: root.size,
                    },
                    item,
                }
            },
            move |measurement, cx| {
                if let Some(instance) = write.upgrade() {
                    let bounds = measurement.map(|measurement| measurement.bounds);
                    if instance.geometry.replace(bounds) != bounds {
                        instance.context.notify(cx);
                    }
                }
            },
            cx,
        );
        instance.indicator.replace(Some(binding));
    }
}

/// Native definition of the indicator slot.
#[derive(Debug)]
pub struct SegmentedControlIndicatorPart;

impl PartSpec for SegmentedControlIndicatorPart {
    type Primitive = SegmentedControlApi;
    type Props = SegmentedControlIndicatorProps;
    type State = SegmentedControlIndicatorState;

    fn slot() -> SlotDefinition<SegmentedControlApi, Self::Props, Self::State> {
        SlotDefinition::new(
            "indicator",
            |_, part: &PartContext<SegmentedControlApi, Self::Props>| {
                SegmentedControlIndicatorState {
                    value: part.instance.get_value(),
                    orientation: part.instance.context.options().orientation,
                    direction: part.instance.direction.get(),
                    bounds: part.instance.geometry.get(),
                }
            },
        )
        .props(PropSchema::default().with("followHover", PropKind::Boolean))
        .attrs(|_, _| Attrs {
            hidden: true,
            ..Default::default()
        })
    }
}

/// Unstyled indicator that tracks the selected segment.
pub type SegmentedControlIndicator = PartElement<SegmentedControlIndicatorPart>;

impl SegmentedControlIndicator {
    /// Creates an indicator for the current control.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(SegmentedControlIndicatorProps::default())
    }

    /// Whether the indicator follows the pointer.
    #[must_use]
    #[doc(alias = "followHover")]
    pub fn follow_hover(self, enabled: bool) -> Self {
        self.map_props(|props| props.follow_hover = enabled)
    }
}

impl SegmentedControl {
    /// Sets the axis for accessibility and indicator movement.
    #[must_use]
    pub fn orientation(self, orientation: SegmentedControlOrientation) -> Self {
        self.set(|options| options.orientation = orientation)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "segmented_control")))]
mod tests;
