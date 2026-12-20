//! Upstream: `checkbox` in `@ui-sdk/core`, `packages/core/src/components/checkbox/checkbox.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::checkbox::*;
//! # fn terms() -> impl IntoElement {
//! Checkbox::new().name("terms").default_checked(true).child(CheckboxIndicator::new())
//! # }
//! ```
//!
//! Checkbox: checked, unchecked or indeterminate, and submitted with its form
//! while checked. A [`CheckboxGroup`] holds the values of the checkboxes in it,
//! and a parent checkbox checks or unchecks them all.

use crate::{
    field::{Around, FieldProps},
    form::FormApi,
    foundation::forms::{Control, FormData, Members, Missing, Validity},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance, Scope,
        SlotDefinition, create_change, create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    App, Bounds, ClickEvent, KeyboardButton, Pixels, SharedString, Toggled, Window, accesskit::Role,
};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// Whether a checkbox is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckedState {
    /// Not checked.
    #[default]
    Unchecked,
    /// Checked.
    Checked,
    /// Partly checked, like a parent of a group where only some are. A press
    /// makes it checked.
    Indeterminate,
}

impl From<bool> for CheckedState {
    fn from(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

/// The details a checkbox's or group's change handler receives: why, and the
/// event behind it. `cancel` stops it.
pub type CheckboxDetails = ChangeDetails<ChangeReason, InputEvent>;
type Interaction = EventDetails<ChangeReason, InputEvent>;
type OnChange<T> = Rc<dyn Fn(&T, &mut CheckboxDetails, &mut Window, &mut App)>;

fn how(reason: ChangeReason, event: Option<InputEvent>) -> Interaction {
    ChangeOptions {
        event,
        ..Default::default()
    }
    .resolve(reason)
}

fn imperative() -> Interaction {
    how(ChangeReason::Imperative, None)
}

/// The checkbox's options.
#[derive(Clone, Default)]
pub struct CheckboxOptions {
    checked: Option<CheckedState>,
    default_checked: Option<CheckedState>,
    on_checked_change: Option<OnChange<CheckedState>>,
    disabled: bool,
    read_only: bool,
    required: bool,
    name: Option<SharedString>,
    value: Option<SharedString>,
    form: Option<SharedString>,
    parent: bool,
    controller: Option<CheckboxController>,
    field: FieldProps,
    group: Option<Rc<PrimitiveInstance<CheckboxGroupApi>>>,
}

impl std::fmt::Debug for CheckboxOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckboxOptions")
            .field("checked", &self.checked)
            .field("default_checked", &self.default_checked)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("name", &self.name)
            .field("value", &self.value)
            .field("form", &self.form)
            .field("parent", &self.parent)
            .field("controller", &self.controller)
            .field("field", &self.field)
            .field("group", &self.group)
            .finish_non_exhaustive()
    }
}

impl CheckboxOptions {
    fn value(&self) -> SharedString {
        self.value.clone().unwrap_or_else(|| "on".into())
    }
}

/// What a checkbox remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckboxStore {
    checked: CheckedState,
    initial: CheckedState,
}

/// What a checkbox and its indicator show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckboxState {
    /// Whether it's checked. False while indeterminate.
    pub checked: bool,
    /// Whether it's indeterminate, for a partly checked group.
    pub indeterminate: bool,
    /// Whether it's disabled, by itself, its group or a field.
    pub disabled: bool,
    /// Whether it stays focusable and submitted, but presses don't change it.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether a form won't submit until it's checked.
    pub required: bool,
}

/// The checkbox's API, which its parts and controller call.
#[derive(Debug)]
pub struct CheckboxApi {
    context: PrimitiveContext<Self>,
    checked: Change<CheckboxStore, (), CheckedState>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
}

impl Primitive for CheckboxApi {
    fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(CheckboxPart::slot())
            .slot(IndicatorPart::slot())
    }

    const NAME: &'static str = "checkbox";
    type Options = CheckboxOptions;
    type State = CheckboxStore;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn state(options: &CheckboxOptions) -> CheckboxStore {
        let checked = options
            .checked
            .or(options.default_checked)
            .unwrap_or_default();
        CheckboxStore {
            checked,
            initial: checked,
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let api = Self {
            context: context.clone(),
            checked: create_change(
                context.store().clone(),
                (),
                |state| &state.checked,
                |state, checked| state.checked = checked,
            ),
            form: RefCell::default(),
        };
        api.sync_options();
        api
    }

    fn sync(&self, _: &CheckboxOptions, _: &PrimitiveContext<Self>) {
        self.sync_options();
    }
}

impl CheckboxApi {
    fn sync_options(&self) {
        let options = self.context.options();
        self.checked.sync(options.checked);
        // Like a native default, changing it changes what a reset returns to.
        if let Some(initial) = options.default_checked {
            self.context
                .store()
                .update(vec![()], false, |state| state.initial = initial);
        }
    }

    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.disabled
            || options.field.disabled
            || options
                .group
                .as_ref()
                .is_some_and(|group| group.is_disabled())
    }

    fn is_read_only(&self) -> bool {
        let options = self.context.options();
        options.read_only
            || options
                .group
                .as_ref()
                .is_some_and(|group| group.context.options().read_only)
    }

    fn name(&self) -> Option<SharedString> {
        let options = self.context.options();
        // A parent stands for the others, so it submits nothing.
        if options.parent {
            return None;
        }
        let group = options
            .group
            .as_ref()
            .and_then(|group| group.context.options().name.clone());
        options
            .name
            .clone()
            .or(group)
            .or_else(|| options.field.name.clone())
    }

    /// Whether it's checked.
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> CheckedState {
        self.checked.get()
    }

    fn checkbox_state(&self) -> CheckboxState {
        let checked = self.checked.get();
        CheckboxState {
            checked: checked == CheckedState::Checked,
            indeterminate: checked == CheckedState::Indeterminate,
            disabled: self.is_disabled(),
            read_only: self.is_read_only(),
            required: self.context.options().required,
        }
    }

    /// Sets it, as a user would. Disabled and read-only checkboxes refuse.
    fn set_checked(
        &self,
        checked: CheckedState,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() || self.is_read_only() {
            return false;
        }
        self.write(checked, how, window, cx)
    }

    fn write(
        &self,
        checked: CheckedState,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if let Some(group) = &options.group {
            // The group decides. Its value then decides this checkbox.
            if how.reason == ChangeReason::Restore && options.parent {
                return false;
            }
            let reason = if how.reason == ChangeReason::Press {
                ChangeReason::ItemPress
            } else {
                how.reason
            };
            let for_group = Interaction {
                reason,
                ..how.clone()
            };
            let accepted = if options.parent {
                group.set_all(
                    checked == CheckedState::Checked && !group.all_enabled_checked(),
                    for_group,
                    window,
                    cx,
                )
            } else {
                group.set_child(
                    &options.value(),
                    checked == CheckedState::Checked,
                    for_group,
                    window,
                    cx,
                )
            };
            if !accepted {
                return false;
            }
            let derived = if options.parent {
                group.parent_checked()
            } else {
                group.checked(&options.value()).into()
            };
            return self.request(derived, how, window, cx);
        }
        self.request(checked, how, window, cx)
    }

    fn request(
        &self,
        checked: CheckedState,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let callback = self.context.options().on_checked_change.clone();
        let changed = self.checked.request(checked, how, |checked, details| {
            if let Some(callback) = callback {
                callback(checked, details, window, cx)
            }
        });
        if changed {
            self.context.notify(cx);
        }
        changed
    }

    /// Checks it, or unchecks it. An indeterminate checkbox becomes checked.
    fn toggle(&self, how: Interaction, window: &mut Window, cx: &mut App) -> bool {
        let next = (self.checked.get() != CheckedState::Checked).into();
        self.set_checked(next, how, window, cx)
    }

    fn root(&self, cx: &mut App) -> Rc<crate::kernel::PartHandle> {
        self.context
            .parts()
            .ensure("root", &SharedString::default(), cx)
    }

    fn submit_implicitly(&self, window: &mut Window, cx: &mut App) {
        let form = self.form.borrow().upgrade();
        if let Some(form) = form {
            form.submit_implicitly(window, cx);
        }
    }
}

impl Control for PrimitiveInstance<CheckboxApi> {
    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn required(&self) -> bool {
        self.context.options().required
    }

    fn validity(&self) -> Validity {
        if self.context.options().required && self.checked.get() != CheckedState::Checked {
            Validity::missing(Missing::Checkbox)
        } else {
            Validity::default()
        }
    }

    fn entries(&self, data: &mut FormData) {
        if self.checked.get() == CheckedState::Checked
            && let Some(name) = self.name()
        {
            data.append(name, self.context.options().value());
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.root(cx).focus().focus(window, cx);
    }

    fn is_focused(&self, window: &Window, _: &App) -> bool {
        let root = self.context.parts().get("root", "");
        root.is_some_and(|root| root.focus().is_focused(window))
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.context.parts().get("root", "")?.bounds()
    }

    // A label focuses and toggles it.
    fn activate(&self, window: &mut Window, cx: &mut App) {
        self.focus(window, cx);
        self.toggle(how(ChangeReason::Press, None), window, cx);
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        // A group resets its checkboxes itself.
        if options.group.is_some()
            || (options.checked.is_some() && options.default_checked.is_none())
        {
            return;
        }
        let initial = self.context.store().get().initial;
        self.request(initial, how(ChangeReason::Reset, None), window, cx);
    }
}

type Part<Props> = PartContext<CheckboxApi, Props>;

fn toggled(checked: CheckedState) -> Toggled {
    match checked {
        CheckedState::Checked => Toggled::True,
        CheckedState::Unchecked => Toggled::False,
        CheckedState::Indeterminate => Toggled::Mixed,
    }
}

// GPUI has no `aria-disabled`, `-readonly`, `-required`, `-invalid` or
// `-describedby`, so the description says them, then the field's own.
fn described(api: &CheckboxApi) -> Option<SharedString> {
    let options = api.context.options();
    let flags = [
        api.is_disabled().then_some("Unavailable"),
        api.is_read_only().then_some("Read only"),
        options.required.then_some("Required"),
        options.field.invalid.then_some("Invalid"),
        options.field.description.as_deref(),
    ];
    let said: Vec<&str> = flags.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(". ").into())
}

/// The part behind [`Checkbox`].
#[derive(Debug)]
pub struct CheckboxPart;

impl PartSpec for CheckboxPart {
    type Primitive = CheckboxApi;
    type Props = ();
    type State = CheckboxState;

    fn slot() -> SlotDefinition<CheckboxApi, (), CheckboxState> {
        SlotDefinition::new("root", |_, part: &Part<()>| part.instance.checkbox_state())
            .role(Role::CheckBox)
            .focusable(|_, part| {
                if part.instance.is_disabled() {
                    Focusable::No
                } else {
                    Focusable::Tab
                }
            })
            .attrs(|state, part| Attrs {
                label: part.instance.context.options().field.label.clone(),
                description: described(&part.instance),
                toggled: Some(toggled(state.checked)),
                ..Attrs::default()
            })
            .on_key_down(|part, event, window, cx| {
                let stroke = &event.keystroke;
                // Enter submits the form, like on a native checkbox, and never toggles.
                if stroke.key == "enter" && !stroke.modifiers.modified() {
                    window.prevent_default();
                    if !event.is_held {
                        part.instance.submit_implicitly(window, cx);
                    }
                }
            })
            // GPUI presses on Space as it comes up, like a native checkbox.
            .press(|part, press, window, cx| {
                if let Some(ClickEvent::Keyboard(click)) = press.event
                    && click.button == KeyboardButton::Enter
                {
                    return;
                }
                let mut how = how(
                    ChangeReason::Press,
                    press.event.cloned().map(InputEvent::Click),
                );
                how.source = press.source;
                part.instance.toggle(how, window, cx);
            })
    }
}

impl RootPart for CheckboxPart {
    fn prepare(options: &mut CheckboxOptions, scope: &Scope) {
        let group = scope.find::<PrimitiveInstance<CheckboxGroupApi>>();
        if let Some(group) = &group {
            // Inside a group, the group decides whether it's checked.
            options.checked = Some(if options.parent {
                group.parent_checked()
            } else {
                group.checked(&options.value()).into()
            });
            options.form = options
                .form
                .clone()
                .or_else(|| group.context.options().form.clone());
        }
        options.group = group;
    }

    fn rendered(
        checkbox: &Rc<PrimitiveInstance<CheckboxApi>>,
        scope: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
        let options = checkbox.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let props = around.props();
        if props != options.field {
            let mut next = (*options).clone();
            next.field = props;
            checkbox.set_options(next);
        }
        if let Some(group) = &options.group
            && !options.parent
        {
            group.children.join(checkbox);
        }
        let form = around.form();
        checkbox
            .form
            .replace(form.as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join(checkbox.clone());
    }
}

/// A checkbox. It toggles on a click, Space, or a press on its label.
pub type Checkbox = Root<CheckboxPart>;

impl Checkbox {
    /// Makes a checkbox.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(CheckboxOptions::default())
    }

    /// Whether it's checked. Pass it to control the checkbox.
    #[must_use]
    pub fn checked(self, checked: impl Into<CheckedState>) -> Self {
        let checked = checked.into();
        self.set(|options| options.checked = Some(checked))
    }

    /// Whether it's checked at first, when uncontrolled. A form reset returns to it.
    #[doc(alias = "defaultChecked")]
    #[must_use]
    pub fn default_checked(self, checked: impl Into<CheckedState>) -> Self {
        let checked = checked.into();
        self.set(|options| options.default_checked = Some(checked))
    }

    /// Runs when a user or a form reset wants to change it. The details say
    /// why, and `cancel` stops it.
    #[doc(alias = "onCheckedChange")]
    #[must_use]
    pub fn on_checked_change(
        self,
        change: impl Fn(&CheckedState, &mut CheckboxDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| options.on_checked_change = Some(Rc::new(change)))
    }

    /// Disables it like a native control: it can't be focused or changed, and
    /// isn't submitted.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|options| options.disabled = disabled)
    }

    /// Keeps it focusable and submitted, but stops changes.
    #[doc(alias = "readOnly")]
    #[must_use]
    pub fn read_only(self, read_only: bool) -> Self {
        self.set(|options| options.read_only = read_only)
    }

    /// Blocks its form's submission until it's checked.
    #[must_use]
    pub fn required(self, required: bool) -> Self {
        self.set(|options| options.required = required)
    }

    /// The name it submits under. Without one, it submits nothing.
    #[must_use]
    pub fn name(self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        self.set(|options| options.name = Some(name))
    }

    /// What it submits while checked, `"on"` by default. In a group, the value
    /// the group holds for it.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        let value = value.into();
        self.set(|options| options.value = Some(value))
    }

    /// The [`Form`](crate::form::Form) it belongs to, by its id, when it is outside it.
    #[must_use]
    pub fn form(self, form: impl Into<SharedString>) -> Self {
        let form = form.into();
        self.set(|options| options.form = Some(form))
    }

    /// Makes it the parent of its group: it checks or unchecks every checkbox
    /// in the group, and shows checked, unchecked or indeterminate from them.
    #[must_use]
    pub fn parent(self, parent: bool) -> Self {
        self.set(|options| options.parent = parent)
    }

    /// Toggles and reads it from outside.
    #[must_use]
    pub fn controller(self, controller: &CheckboxController) -> Self {
        let controller = controller.clone();
        self.set(|options| options.controller = Some(controller))
    }
}

/// The indicator's props.
#[derive(Debug, Clone, Default)]
pub struct CheckboxIndicatorProps {
    keep_mounted: bool,
}

/// The part behind [`CheckboxIndicator`].
#[derive(Debug)]
pub struct IndicatorPart;

impl PartSpec for IndicatorPart {
    type Primitive = CheckboxApi;
    type Props = CheckboxIndicatorProps;
    type State = CheckboxState;

    fn slot() -> SlotDefinition<CheckboxApi, CheckboxIndicatorProps, CheckboxState> {
        SlotDefinition::new("indicator", |_, part: &Part<CheckboxIndicatorProps>| {
            part.instance.checkbox_state()
        })
        .present(|state, part| part.props.keep_mounted || state.checked != CheckedState::Unchecked)
    }
}

/// What shows while the checkbox is checked or indeterminate.
pub type CheckboxIndicator = PartElement<IndicatorPart>;

impl CheckboxIndicator {
    /// Makes an indicator.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(CheckboxIndicatorProps::default())
    }

    /// Keeps it while unchecked too, so it can be styled in both states.
    #[doc(alias = "keepMounted")]
    #[must_use]
    pub fn keep_mounted(self, keep_mounted: bool) -> Self {
        self.map_props(|props| props.keep_mounted = keep_mounted)
    }
}

/// Toggles and reads a checkbox from outside it. Its methods do nothing until
/// the checkbox it is passed to has rendered.
#[derive(Debug, Clone, Default)]
pub struct CheckboxController(Controller<CheckboxApi>);

impl CheckboxController {
    /// Makes a controller to pass to [`Checkbox::controller`].
    #[must_use]
    pub fn new() -> Self {
        Self(create_controller())
    }

    /// Checks it, or unchecks it. An indeterminate checkbox becomes checked.
    pub fn toggle(&self, window: &mut Window, cx: &mut App) -> bool {
        let checkbox = self.0.instance();
        checkbox.is_some_and(|checkbox| checkbox.toggle(imperative(), window, cx))
    }

    /// Whether it's checked.
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> CheckedState {
        let checkbox = self.0.instance();
        checkbox.map_or_else(CheckedState::default, |checkbox| checkbox.get_checked())
    }

    /// Sets whether it's checked, as a user would.
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        checked: impl Into<CheckedState>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let checkbox = self.0.instance();
        checkbox
            .is_some_and(|checkbox| checkbox.set_checked(checked.into(), imperative(), window, cx))
    }

    /// Moves focus to it.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(checkbox) = self.0.instance() {
            checkbox.focus(window, cx);
        }
    }
}

// ---- The group ----

/// The group's options.
#[derive(Clone, Default)]
pub struct CheckboxGroupOptions {
    value: Option<Vec<SharedString>>,
    default_value: Option<Vec<SharedString>>,
    on_value_change: Option<OnChange<Vec<SharedString>>>,
    all_values: Option<Vec<SharedString>>,
    disabled: bool,
    read_only: bool,
    required: bool,
    name: Option<SharedString>,
    form: Option<SharedString>,
    controller: Option<CheckboxGroupController>,
    set_disabled: bool,
}

impl std::fmt::Debug for CheckboxGroupOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckboxGroupOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("all_values", &self.all_values)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("name", &self.name)
            .field("form", &self.form)
            .field("controller", &self.controller)
            .field("set_disabled", &self.set_disabled)
            .finish_non_exhaustive()
    }
}

/// What a group remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckboxGroupStore {
    value: Vec<SharedString>,
    initial: Vec<SharedString>,
}

/// What a group shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckboxGroupState {
    /// The values of the checked checkboxes.
    pub value: Vec<SharedString>,
    /// Whether the group is disabled.
    pub disabled: bool,
    /// Whether the group refuses changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether one must be checked before its form submits.
    pub required: bool,
}

/// The group's API.
#[derive(Debug)]
pub struct CheckboxGroupApi {
    context: PrimitiveContext<Self>,
    value: Change<CheckboxGroupStore, (), Vec<SharedString>>,
    children: Members<PrimitiveInstance<CheckboxApi>>,
}

impl Primitive for CheckboxGroupApi {
    fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(GroupPart::slot())
    }

    const NAME: &'static str = "checkbox";
    type Options = CheckboxGroupOptions;
    type State = CheckboxGroupStore;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn state(options: &CheckboxGroupOptions) -> CheckboxGroupStore {
        let value = options
            .value
            .clone()
            .or_else(|| options.default_value.clone())
            .unwrap_or_default();
        CheckboxGroupStore {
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
            children: Members::default(),
        };
        api.sync_options();
        api
    }

    fn sync(&self, _: &CheckboxGroupOptions, _: &PrimitiveContext<Self>) {
        self.sync_options();
    }
}

// Values in the order of `all`, so forms submit them the same way every time.
fn in_order(value: &[SharedString], all: &[SharedString]) -> Vec<SharedString> {
    let mut ordered: Vec<_> = all
        .iter()
        .filter(|item| value.contains(item))
        .cloned()
        .collect();
    ordered.extend(value.iter().filter(|item| !all.contains(item)).cloned());
    ordered
}

impl CheckboxGroupApi {
    fn sync_options(&self) {
        let options = self.context.options();
        self.value.sync(options.value.clone());
        if let Some(initial) = &options.default_value {
            self.context
                .store()
                .update(vec![()], false, |state| state.initial = initial.clone());
        }
    }

    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.disabled || options.set_disabled
    }

    fn child_list(&self) -> Vec<Rc<PrimitiveInstance<CheckboxApi>>> {
        self.children.live()
    }

    fn all(&self) -> Vec<SharedString> {
        let options = self.context.options();
        options.all_values.clone().unwrap_or_else(|| {
            self.child_list()
                .iter()
                .map(|child| child.context.options().value())
                .collect()
        })
    }

    fn locked(&self, value: &SharedString) -> bool {
        self.child_list()
            .iter()
            .find(|child| child.context.options().value() == *value)
            .is_some_and(|child| child.is_disabled())
    }

    /// The values of the checked checkboxes.
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.value.get()
    }

    fn checked(&self, value: &SharedString) -> bool {
        self.value.get().contains(value)
    }

    /// A parent's state: checked when all are, indeterminate when some are.
    fn parent_checked(&self) -> CheckedState {
        let all = self.all();
        let value = self.value.get();
        let count = all.iter().filter(|item| value.contains(item)).count();
        match count {
            0 => CheckedState::Unchecked,
            count if count == all.len() => CheckedState::Checked,
            _ => CheckedState::Indeterminate,
        }
    }

    // Whether every enabled checkbox is checked, so a parent's press can only uncheck.
    fn all_enabled_checked(&self) -> bool {
        let value = self.value.get();
        self.all()
            .iter()
            .all(|item| self.locked(item) || value.contains(item))
    }

    fn change(
        &self,
        value: Vec<SharedString>,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if value == self.value.get() {
            return true;
        }
        let value = in_order(&value, &self.all());
        let callback = self.context.options().on_value_change.clone();
        let changed = self.value.request(value, how, |value, details| {
            if let Some(callback) = callback {
                callback(value, details, window, cx)
            }
        });
        if changed {
            self.context.notify(cx);
        }
        changed
    }

    fn set_child(
        &self,
        value: &SharedString,
        checked: bool,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() {
            return false;
        }
        let mut next: Vec<_> = self
            .value
            .get()
            .into_iter()
            .filter(|item| item != value)
            .collect();
        if checked {
            next.push(value.clone());
        }
        self.change(next, how, window, cx)
    }

    /// Checks or unchecks every enabled checkbox. Disabled ones keep their state.
    fn set_all(&self, checked: bool, how: Interaction, window: &mut Window, cx: &mut App) -> bool {
        if self.is_disabled() {
            return false;
        }
        let mut next: Vec<_> = self
            .value
            .get()
            .into_iter()
            .filter(|item| self.locked(item))
            .collect();
        if checked {
            next.extend(self.all().into_iter().filter(|item| !self.locked(item)));
        }
        self.change(next, how, window, cx)
    }

    fn set_value(
        &self,
        value: Vec<SharedString>,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        !self.is_disabled() && self.change(value, how, window, cx)
    }

    // What the form gets: the checked ones that aren't disabled.
    fn submitted(&self) -> Vec<SharedString> {
        let value = self.value.get();
        self.child_list()
            .iter()
            .filter(|child| !child.is_disabled())
            .map(|child| child.context.options().value())
            .filter(|item| value.contains(item))
            .collect()
    }

    fn first_enabled(&self) -> Option<Rc<PrimitiveInstance<CheckboxApi>>> {
        self.child_list()
            .into_iter()
            .find(|child| !child.is_disabled())
    }
}

impl Control for PrimitiveInstance<CheckboxGroupApi> {
    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn required(&self) -> bool {
        self.context.options().required
    }

    fn validity(&self) -> Validity {
        if self.context.options().required && self.submitted().is_empty() {
            Validity::missing(Missing::Checkbox)
        } else {
            Validity::default()
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(child) = self.first_enabled() {
            child.focus(window, cx);
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.child_list()
            .iter()
            .any(|child| child.is_focused(window, cx))
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let initial = in_order(&self.context.store().get().initial, &self.all());
        self.change(initial, how(ChangeReason::Reset, None), window, cx);
    }
}

/// The part behind [`CheckboxGroup`].
#[derive(Debug)]
pub struct GroupPart;

impl PartSpec for GroupPart {
    type Primitive = CheckboxGroupApi;
    type Props = ();
    type State = CheckboxGroupState;

    fn slot() -> SlotDefinition<CheckboxGroupApi, (), CheckboxGroupState> {
        SlotDefinition::new(
            "group",
            |state: &CheckboxGroupStore, part: &PartContext<CheckboxGroupApi, ()>| {
                let options = part.instance.context.options();
                CheckboxGroupState {
                    value: state.value.clone(),
                    disabled: part.instance.is_disabled(),
                    read_only: options.read_only,
                    required: options.required,
                }
            },
        )
        .role(Role::Group)
        .attrs(|_, part| Attrs {
            description: part.instance.is_disabled().then(|| "Unavailable".into()),
            ..Attrs::default()
        })
    }
}

impl RootPart for GroupPart {
    fn prepare(options: &mut CheckboxGroupOptions, scope: &Scope) {
        options.set_disabled = crate::field::set_disables(scope);
    }

    fn rendered(
        group: &Rc<PrimitiveInstance<CheckboxGroupApi>>,
        scope: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
        let options = group.context.options();
        // Its checkboxes join the field; the group joins the form for `required`.
        let around = Around::find(scope, options.form.as_ref(), None);
        around.join(group.clone());
    }
}

/// Holds the values of the checkboxes inside it.
pub type CheckboxGroup = Root<GroupPart>;

impl CheckboxGroup {
    /// Makes a group.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(CheckboxGroupOptions::default())
    }

    /// The values of the checked checkboxes. Pass it to control the group.
    #[must_use]
    pub fn value<V: Into<SharedString>>(self, value: impl IntoIterator<Item = V>) -> Self {
        let value = value.into_iter().map(Into::into).collect();
        self.set(|options| options.value = Some(value))
    }

    /// The values checked at first, when uncontrolled. A form reset returns to them.
    #[doc(alias = "defaultValue")]
    #[must_use]
    pub fn default_value<V: Into<SharedString>>(self, value: impl IntoIterator<Item = V>) -> Self {
        let value = value.into_iter().map(Into::into).collect();
        self.set(|options| options.default_value = Some(value))
    }

    /// Runs when a user, a parent checkbox or a form reset wants to change the
    /// value. The details say why, and `cancel` stops it.
    #[doc(alias = "onValueChange")]
    #[must_use]
    pub fn on_value_change(
        self,
        change: impl Fn(&Vec<SharedString>, &mut CheckboxDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|options| options.on_value_change = Some(Rc::new(change)))
    }

    /// Every value a parent checkbox checks, when not all are rendered.
    #[doc(alias = "allValues")]
    #[must_use]
    pub fn all_values<V: Into<SharedString>>(self, values: impl IntoIterator<Item = V>) -> Self {
        let values = values.into_iter().map(Into::into).collect();
        self.set(|options| options.all_values = Some(values))
    }

    /// Disables every checkbox in it.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|options| options.disabled = disabled)
    }

    /// Keeps the checkboxes focusable and submitted, but stops changes.
    #[doc(alias = "readOnly")]
    #[must_use]
    pub fn read_only(self, read_only: bool) -> Self {
        self.set(|options| options.read_only = read_only)
    }

    /// Blocks its form's submission until one is checked.
    #[must_use]
    pub fn required(self, required: bool) -> Self {
        self.set(|options| options.required = required)
    }

    /// The name its checkboxes submit under, when they have none of their own.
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

    /// Reads and sets the group from outside.
    #[must_use]
    pub fn controller(self, controller: &CheckboxGroupController) -> Self {
        let controller = controller.clone();
        self.set(|options| options.controller = Some(controller))
    }
}

/// Reads and sets a group from outside it.
#[derive(Debug, Clone, Default)]
pub struct CheckboxGroupController(Controller<CheckboxGroupApi>);

impl CheckboxGroupController {
    /// Makes a controller to pass to [`CheckboxGroup::controller`].
    #[must_use]
    pub fn new() -> Self {
        Self(create_controller())
    }

    /// The values of the checked checkboxes.
    #[doc(alias = "getValue")]
    #[must_use]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map(|group| group.get_value())
            .unwrap_or_default()
    }

    /// Sets the checked values.
    #[doc(alias = "setValue")]
    pub fn set_value<V: Into<SharedString>>(
        &self,
        value: impl IntoIterator<Item = V>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let value = value.into_iter().map(Into::into).collect();
        let group = self.0.instance();
        group.is_some_and(|group| group.set_value(value, imperative(), window, cx))
    }

    /// Moves focus to the first enabled checkbox.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(group) = self.0.instance() {
            group.focus(window, cx);
        }
    }
}
