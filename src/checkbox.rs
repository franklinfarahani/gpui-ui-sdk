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
        SlotDefinition, StatePatch, create_change, create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    App, Bounds, ClickEvent, KeyboardButton, Pixels, SharedString, Toggled, Window, accesskit::Role,
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::{Rc, Weak},
};

mod registration;
use registration::{Children, Registration};

pub use crate::forms::{
    CheckboxChangeOptions, CheckboxCheckedChangeReason, CheckboxState, CheckedState,
};
use crate::forms::{checkbox_interaction, toggle_details};

/// State of the checkbox indicator.
pub type CheckboxIndicatorState = crate::forms::CheckboxState;

/// The checkbox definition.
pub type CheckboxPrimitive = CheckboxApi;
/// The checkbox group definition.
pub type CheckboxGroupPrimitive = CheckboxGroupApi;

/// Why a checkbox-group selection changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckboxGroupValueChangeReason {
    /// A controller or API write.
    #[doc(alias = "imperative")]
    Imperative,
    /// A child or parent press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// A form reset.
    #[doc(alias = "reset")]
    Reset,
    /// An application restore.
    #[doc(alias = "restore")]
    Restore,
}

/// Overrides for a group value request.
pub type CheckboxGroupChangeOptions = ChangeOptions<CheckboxGroupValueChangeReason>;

/// Makes a checkbox controller.
#[must_use]
#[doc(alias = "createCheckboxController")]
pub fn create_checkbox_controller() -> CheckboxController {
    CheckboxController(create_controller())
}

/// Makes a checkbox group controller.
#[must_use]
#[doc(alias = "createCheckboxGroupController")]
pub fn create_checkbox_group_controller() -> CheckboxGroupController {
    CheckboxGroupController(create_controller())
}

type CheckboxInteraction = EventDetails<CheckboxCheckedChangeReason, InputEvent>;
type GroupInteraction = EventDetails<CheckboxGroupValueChangeReason, InputEvent>;
type OnChange<T, R> = Rc<dyn Fn(&T, &mut ChangeDetails<R, InputEvent>, &mut Window, &mut App)>;

impl From<CheckboxGroupValueChangeReason> for ChangeReason {
    fn from(reason: CheckboxGroupValueChangeReason) -> Self {
        match reason {
            CheckboxGroupValueChangeReason::Imperative => Self::Imperative,
            CheckboxGroupValueChangeReason::ItemPress => Self::ItemPress,
            CheckboxGroupValueChangeReason::Reset => Self::Reset,
            CheckboxGroupValueChangeReason::Restore => Self::Restore,
        }
    }
}

fn group_interaction(options: CheckboxGroupChangeOptions) -> GroupInteraction {
    toggle_details(
        options
            .reason
            .unwrap_or(CheckboxGroupValueChangeReason::Imperative),
        options.event,
    )
}

/// The checkbox's options.
#[derive(Clone, Default)]
pub struct CheckboxOptions {
    checked: Option<CheckedState>,
    default_checked: Option<CheckedState>,
    on_checked_change: Option<OnChange<CheckedState, CheckboxCheckedChangeReason>>,
    disabled: bool,
    read_only: bool,
    required: bool,
    name: Option<SharedString>,
    value: Option<SharedString>,
    form: Option<SharedString>,
    parent: bool,
    controller: Option<CheckboxController>,
    debug: bool,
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

/// The checkbox's API, which its parts and controller call.
#[derive(Debug)]
pub struct CheckboxApi {
    context: PrimitiveContext<Self>,
    checked: Change<CheckboxStore, (), CheckedState>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
    changed: Cell<bool>,
    registration: Rc<RefCell<Option<Rc<Registration>>>>,
}

impl Primitive for CheckboxApi {
    fn slots() -> crate::kernel::SlotFactory<Self> {
        CheckboxApi::slots()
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

    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("checked", o.checked.is_some(), o.default_checked.is_some());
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
        let registration = Rc::new(RefCell::new(None));
        context.on_destroy({
            let registration = registration.clone();
            move || drop(registration.take())
        });
        let api = Self {
            registration,
            context: context.clone(),
            checked: create_change(
                context.store().clone(),
                (),
                |state| &state.checked,
                |state, checked| state.checked = checked,
            ),
            form: RefCell::default(),
            changed: Cell::new(false),
        };
        api.sync_options();
        api
    }

    fn sync(&self, previous: &CheckboxOptions, context: &PrimitiveContext<Self>) {
        self.sync_options();
        let registration = self.registration.borrow().clone();
        if let Some(registration) = registration {
            registration.sync(previous, &context.options());
        }
    }
}

impl CheckboxApi {
    /// The primitive option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
            .with("checked", crate::kernel::PropKind::Value)
            .with("defaultChecked", crate::kernel::PropKind::Value)
            .with("onCheckedChange", crate::kernel::PropKind::Callback)
            .with("disabled", crate::kernel::PropKind::Boolean)
            .with("readOnly", crate::kernel::PropKind::Boolean)
            .with("required", crate::kernel::PropKind::Boolean)
            .with("name", crate::kernel::PropKind::String)
            .with("value", crate::kernel::PropKind::String)
            .with("form", crate::kernel::PropKind::String)
            .with("parent", crate::kernel::PropKind::Boolean)
            .with("controller", crate::kernel::PropKind::Value)
            .with("debug", crate::kernel::PropKind::Boolean)
    }

    /// The native primitive slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(CheckboxPart::slot())
            .slot(IndicatorPart::slot())
    }

    fn sync_options(&self) {
        let options = self.context.options();
        let previous = self.checked.get();
        self.checked.sync(options.checked);
        self.changed
            .set(self.changed.get() || previous != self.checked.get());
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
                .is_some_and(|group| group.read_only())
    }

    fn name(&self) -> Option<SharedString> {
        let options = self.context.options();
        // A parent stands for the others, so it submits nothing.
        if options.parent {
            return None;
        }
        let group = options.group.as_ref().and_then(|group| group.name());
        options
            .name
            .clone()
            .or(group)
            .or_else(|| options.field.name.clone())
    }

    /// Whether it's checked.
    #[doc(alias = "getChecked")]
    #[must_use]
    pub fn get_checked(&self) -> CheckedState {
        let options = self.context.options();
        match &options.group {
            Some(group) if options.parent => group.parent_checked(),
            Some(group) => group.checked(&options.value()).into(),
            None => self.checked.get(),
        }
    }

    fn checkbox_state(&self) -> CheckboxState {
        let checked = self.get_checked();
        CheckboxState {
            checked: checked == CheckedState::Checked,
            indeterminate: checked == CheckedState::Indeterminate,
            disabled: self.is_disabled(),
            read_only: self.is_read_only(),
            required: self.context.options().required,
        }
    }

    /// Requests a change. Disabled and read-only checkboxes reject every reason.
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        checked: CheckedState,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_checked_with(checked, checkbox_interaction(options), window, cx)
    }

    fn set_checked_with(
        &self,
        checked: CheckedState,
        how: CheckboxInteraction,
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
        how: CheckboxInteraction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if let Some(group) = &options.group {
            // The group decides. Its value then decides this checkbox.
            if how.reason == CheckboxCheckedChangeReason::Restore && options.parent {
                return false;
            }
            let for_group = EventDetails {
                reason: match how.reason {
                    CheckboxCheckedChangeReason::Press => CheckboxGroupValueChangeReason::ItemPress,
                    CheckboxCheckedChangeReason::Reset => CheckboxGroupValueChangeReason::Reset,
                    CheckboxCheckedChangeReason::Restore => CheckboxGroupValueChangeReason::Restore,
                    CheckboxCheckedChangeReason::Imperative => {
                        CheckboxGroupValueChangeReason::Imperative
                    }
                },
                event: how.event.clone(),
                source: how.source,
            };
            let accepted = if options.parent {
                group.set_all_with(
                    checked == CheckedState::Checked && !group.all_enabled_checked(),
                    for_group,
                    window,
                    cx,
                )
            } else {
                group.set_child_with(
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
            self.request(derived, how, window, cx);
            return true;
        }
        self.request(checked, how, window, cx)
    }

    fn request(
        &self,
        checked: CheckedState,
        how: CheckboxInteraction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let callback = self.context.options().on_checked_change.clone();
        let previous = self.checked.get();
        let changed = self.checked.request(checked, how, |checked, details| {
            if let Some(callback) = callback {
                callback(checked, details, window, cx)
            }
        });
        if changed {
            self.changed
                .set(self.changed.get() || previous != self.checked.get());
            self.context.notify(cx);
        }
        changed
    }

    /// Checks it, or unchecks it. An indeterminate checkbox becomes checked.
    pub fn toggle(
        &self,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.toggle_with(checkbox_interaction(options), window, cx)
    }

    fn toggle_with(&self, how: CheckboxInteraction, window: &mut Window, cx: &mut App) -> bool {
        let next = (self.get_checked() != CheckedState::Checked).into();
        self.set_checked_with(next, how, window, cx)
    }

    /// Moves native focus to the root.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.root(cx).focus().focus(window, cx);
    }

    /// The form that owns this checkbox.
    #[must_use]
    pub fn form(&self) -> Option<Rc<PrimitiveInstance<FormApi>>> {
        self.form
            .borrow()
            .upgrade()
            .filter(|form| !self.context.is_destroyed() && !form.is_destroyed())
    }

    /// Whether the rendered checked state has changed since construction.
    #[must_use]
    #[doc(alias = "isChanged")]
    pub fn is_changed(&self) -> bool {
        self.changed.get()
    }

    fn root(&self, cx: &mut App) -> Rc<crate::kernel::PartHandle> {
        self.context
            .parts()
            .ensure("root", &SharedString::default(), cx)
    }
}

impl Control for PrimitiveInstance<CheckboxApi> {
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context().parts().all("root").into_iter().next()
    }

    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn required(&self) -> bool {
        self.context.options().required
    }

    fn validity(&self) -> Validity {
        if self.context.options().required && self.get_checked() != CheckedState::Checked {
            Validity::missing(Missing::Checkbox)
        } else {
            Validity::default()
        }
    }

    fn entries(&self, data: &mut FormData) {
        if self.get_checked() == CheckedState::Checked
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
        self.toggle_with(
            toggle_details(CheckboxCheckedChangeReason::Press, None),
            window,
            cx,
        );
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
        self.request(
            initial,
            toggle_details(CheckboxCheckedChangeReason::Reset, None),
            window,
            cx,
        );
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
            .attrs(|_, part| Attrs {
                label: part.instance.context.options().field.label.clone(),
                description: described(&part.instance),
                toggled: Some(toggled(part.instance.get_checked())),
                disabled: part.instance.is_disabled(),
                ..Attrs::default()
            })
            .on_key_down(|part, event, window, cx| {
                let stroke = &event.keystroke;
                // Enter submits the form, like on a native checkbox, and never toggles.
                if stroke.key == "enter" && !stroke.modifiers.modified() {
                    window.prevent_default();
                    if let Some(form) = part.instance.api().form() {
                        // GPUI Web otherwise dispatches another Enter from
                        // beforeinput, including on held-key repeats.
                        #[cfg(target_family = "wasm")]
                        cx.stop_propagation();
                        if !event.is_held {
                            form.submit_implicitly(window, cx);
                        }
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
                let mut how = toggle_details(
                    CheckboxCheckedChangeReason::Press,
                    press.event.cloned().map(InputEvent::Click),
                );
                how.source = press.source;
                part.instance.toggle_with(how, window, cx);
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
            options.form = options.form.clone().or_else(|| group.form());
        }
        options.group = group;
    }

    fn rendered(
        checkbox: &Rc<PrimitiveInstance<CheckboxApi>>,
        scope: &Scope,
        _: &mut Window,
        cx: &mut App,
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
            group.children.render(checkbox, cx);
        } else {
            drop(checkbox.registration.take());
        }
        let form = around.form();
        checkbox
            .form
            .replace(form.as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join_instance(checkbox);
    }
}

/// A checkbox. It toggles on a click, Space, or a press on its label.
pub type Checkbox = Root<CheckboxPart>;

impl Checkbox {
    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, enabled: bool) -> Self {
        self.set(|options| options.debug = enabled)
    }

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
        change: impl Fn(
            &CheckedState,
            &mut ChangeDetails<CheckboxCheckedChangeReason, InputEvent>,
            &mut Window,
            &mut App,
        ) + 'static,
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
        .present(|_, part| {
            part.props.keep_mounted || part.instance.get_checked() != CheckedState::Unchecked
        })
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
    /// Checks it, or unchecks it. An indeterminate checkbox becomes checked.
    pub fn toggle(
        &self,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let checkbox = self.0.instance();
        checkbox.is_some_and(|checkbox| checkbox.toggle(options, window, cx))
    }

    /// Whether it's checked.
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> CheckedState {
        let checkbox = self.0.instance();
        checkbox.map_or_else(CheckedState::default, |checkbox| checkbox.get_checked())
    }

    /// Sets whether it's checked, as a user would.
    ///
    /// A group reason belongs to the group's value writer.
    ///
    /// ```compile_fail
    /// use gpui_ui_sdk::{checkbox::{CheckboxController, CheckboxGroupValueChangeReason}, kernel::ChangeOptions};
    /// fn wrong_reason(controller: &CheckboxController, window: &mut gpui::Window, cx: &mut gpui::App) {
    ///     controller.set_checked(true, ChangeOptions {
    ///         reason: Some(CheckboxGroupValueChangeReason::ItemPress),
    ///         event: None,
    ///     }, window, cx);
    /// }
    /// ```
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        checked: impl Into<CheckedState>,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let checkbox = self.0.instance();
        checkbox.is_some_and(|checkbox| checkbox.set_checked(checked.into(), options, window, cx))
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
    on_value_change: Option<OnChange<Vec<SharedString>, CheckboxGroupValueChangeReason>>,
    all_values: Option<Vec<SharedString>>,
    disabled: bool,
    read_only: bool,
    required: bool,
    name: Option<SharedString>,
    form: Option<SharedString>,
    controller: Option<CheckboxGroupController>,
    debug: bool,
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
    all_values: Option<Vec<SharedString>>,
    disabled: bool,
    read_only: bool,
    required: bool,
    name: Option<SharedString>,
    form: Option<SharedString>,
    form_disabled: bool,
    children: Vec<SharedString>,
    enabled: Vec<SharedString>,
    ids: SharedString,
}

type GroupPatch = StatePatch<CheckboxGroupStore, &'static str>;

impl CheckboxGroupStore {
    fn all(&self) -> &[SharedString] {
        self.all_values.as_deref().unwrap_or(&self.children)
    }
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
    value: Rc<Change<CheckboxGroupStore, &'static str, Vec<SharedString>>>,
    children: Rc<Children>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
}

impl Primitive for CheckboxGroupApi {
    fn slots() -> crate::kernel::SlotFactory<Self> {
        CheckboxGroupApi::slots()
    }

    const NAME: &'static str = "checkbox-group";
    type Options = CheckboxGroupOptions;
    type State = CheckboxGroupStore;
    type Key = &'static str;
    const LIVE: &'static [Self::Key] = &["ids"];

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

    fn state(options: &CheckboxGroupOptions) -> CheckboxGroupStore {
        let value = options
            .value
            .clone()
            .or_else(|| options.default_value.clone())
            .unwrap_or_default();
        CheckboxGroupStore {
            initial: value.clone(),
            form_disabled: options.set_disabled,
            value,
            ..Default::default()
        }
    }

    fn project(options: &CheckboxGroupOptions, _: &CheckboxGroupStore) -> GroupPatch {
        let mut patch = GroupPatch::default();
        patch.set(
            "allValues",
            |s| &mut s.all_values,
            options.all_values.clone(),
        );
        patch.set("disabled", |s| &mut s.disabled, options.disabled);
        patch.set("readOnly", |s| &mut s.read_only, options.read_only);
        patch.set("required", |s| &mut s.required, options.required);
        patch.set("name", |s| &mut s.name, options.name.clone());
        patch.set("form", |s| &mut s.form, options.form.clone());
        if let Some(initial) = &options.default_value {
            patch.set("initial", |s| &mut s.initial, initial.clone());
        }
        if let Some(value) = &options.value {
            patch.set("value", |s| &mut s.value, value.clone());
        }
        patch
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let value = Rc::new(create_change(
            context.store().clone(),
            "value",
            |state| &state.value,
            |state, value| state.value = value,
        ));
        value.sync_projected(context.options().value.clone());
        context.on_options({
            let value = value.clone();
            move |options, next| {
                value.sync_projected(
                    options
                        .value
                        .as_ref()
                        .map(|v| next.map_or(v, |s| &s.value).clone()),
                )
            }
        });
        context.derive_state(true, |state| {
            let mut patch = GroupPatch::default();
            let ordered = in_order(&state.value, state.all());
            if ordered != state.value {
                patch.set("value", |s| &mut s.value, ordered);
            }
            patch
        });
        Self {
            context: context.clone(),
            value,
            children: Children::new(context),
            form: RefCell::default(),
        }
    }

    fn sync(&self, previous: &CheckboxGroupOptions, context: &PrimitiveContext<Self>) {
        let options = context.options();
        // The native fieldset supplies this independently of the group props.
        if previous.set_disabled != options.set_disabled {
            context.store().update(vec!["formDisabled"], false, |s| {
                s.form_disabled = options.set_disabled
            });
        }
        if (previous.disabled || previous.set_disabled)
            != (options.disabled || options.set_disabled)
        {
            self.children.refresh();
        }
    }
}

// collection.ts uses the last rank of a repeated key. Sorting the selection
// preserves repeated selections and the relative order of unknown values.
fn in_order(value: &[SharedString], all: &[SharedString]) -> Vec<SharedString> {
    let rank: HashMap<_, _> = all.iter().enumerate().map(|(i, key)| (key, i)).collect();
    let mut ordered = value.to_vec();
    ordered.sort_by_key(|key| rank.get(key).copied().unwrap_or(usize::MAX));
    ordered
}

impl CheckboxGroupApi {
    /// The primitive option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
            .with("value", crate::kernel::PropKind::List)
            .with("defaultValue", crate::kernel::PropKind::List)
            .with("onValueChange", crate::kernel::PropKind::Callback)
            .with("allValues", crate::kernel::PropKind::List)
            .with("disabled", crate::kernel::PropKind::Boolean)
            .with("readOnly", crate::kernel::PropKind::Boolean)
            .with("required", crate::kernel::PropKind::Boolean)
            .with("name", crate::kernel::PropKind::String)
            .with("form", crate::kernel::PropKind::String)
            .with("controller", crate::kernel::PropKind::Value)
            .with("debug", crate::kernel::PropKind::Boolean)
    }

    /// The native primitive slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(GroupPart::slot())
    }

    fn is_disabled(&self) -> bool {
        let state = self.context.store().get();
        state.disabled || state.form_disabled
    }

    /// The instance identifier used by the adapter.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    /// Submission name inherited by group members.
    #[must_use]
    pub fn name(&self) -> Option<SharedString> {
        self.context.store().get().name
    }

    /// Explicit form identifier.
    #[must_use]
    pub fn form(&self) -> Option<SharedString> {
        self.context.store().get().form
    }

    /// The owning native form.
    #[must_use]
    #[doc(alias = "formOwner")]
    pub fn form_owner(&self) -> Option<Rc<PrimitiveInstance<FormApi>>> {
        self.form
            .borrow()
            .upgrade()
            .filter(|form| !self.context.is_destroyed() && !form.is_destroyed())
    }

    /// Whether the group or its surrounding fieldset is disabled.
    #[must_use]
    pub fn disabled(&self) -> bool {
        self.is_disabled()
    }

    /// Whether the group permits navigation and submission but blocks changes.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(&self) -> bool {
        self.context.store().get().read_only
    }

    /// Space-separated ids of the registered checkboxes in traversal order.
    #[must_use]
    #[doc(alias = "childIds")]
    pub fn child_ids(&self) -> SharedString {
        self.context.store().get().ids
    }

    /// Watches committed writes. The listener receives whether only live keys
    /// changed, whether the renderer delivered the write, and the changed keys.
    pub fn subscribe(
        &self,
        listener: impl Fn(bool, bool, &[&'static str]) + 'static,
    ) -> crate::kernel::Subscription {
        self.context
            .store()
            .subscribe(move |update| listener(update.live_only, update.delivered, &update.changed))
    }

    /// Moves native focus to the first enabled child.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(checkbox) = self.first_enabled() {
            checkbox.focus(window, cx);
        }
    }

    fn all(&self) -> Vec<SharedString> {
        let state = self.context.store().get();
        state.all_values.unwrap_or(state.children)
    }

    fn locked(&self) -> HashSet<SharedString> {
        self.children
            .live()
            .into_iter()
            .filter(|child| child.is_disabled())
            .map(|child| child.context.options().value())
            .collect()
    }

    /// The values of the checked checkboxes.
    #[doc(alias = "getValue")]
    #[must_use]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.value.get()
    }

    /// Reports whether a child value is checked.
    #[must_use]
    pub fn checked(&self, value: &SharedString) -> bool {
        self.value.get().contains(value)
    }

    /// A parent's state: checked when all are, indeterminate when some are.
    #[must_use]
    #[doc(alias = "parentChecked")]
    pub fn parent_checked(&self) -> CheckedState {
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
    /// Reports whether every enabled child is checked.
    #[must_use]
    #[doc(alias = "allEnabledChecked")]
    pub fn all_enabled_checked(&self) -> bool {
        let value = self.value.get();
        let locked = self.locked();
        self.all()
            .iter()
            .all(|item| locked.contains(item) || value.contains(item))
    }

    fn change(
        &self,
        value: Vec<SharedString>,
        how: GroupInteraction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if value == self.value.get() {
            return true;
        }
        let value = in_order(&value, &self.all());
        let options = self.context.options();
        #[cfg(debug_assertions)]
        let mut diagnostic = None;
        let changed = self.value.request(value, how, |value, details| {
            #[cfg(debug_assertions)]
            if crate::kernel::dev::enabled() {
                let write = crate::kernel::dev::events::Write {
                    component: Self::NAME,
                    id: self.id(),
                    key: "value",
                    reason: details.reason.into(),
                    source: details.source,
                };
                let payload =
                    serde_json::Value::Array(value.iter().map(|v| v.as_ref().into()).collect());
                write.trace(options.debug, &payload);
                diagnostic = Some((write, payload));
            }
            if let Some(callback) = &options.on_value_change {
                callback(value, details, window, cx)
            }
        });
        #[cfg(debug_assertions)]
        if let Some((write, payload)) = diagnostic {
            write.change(payload, !changed, options.value.is_some());
        }
        if changed {
            self.context.notify(cx);
        }
        changed
    }

    /// Changes the membership of one child value.
    #[doc(alias = "setChild")]
    pub fn set_child(
        &self,
        value: &SharedString,
        checked: bool,
        reason: CheckboxGroupValueChangeReason,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_child_with(value, checked, toggle_details(reason, event), window, cx)
    }

    fn set_child_with(
        &self,
        value: &SharedString,
        checked: bool,
        how: GroupInteraction,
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
    #[doc(alias = "setAll")]
    pub fn set_all(
        &self,
        checked: bool,
        options: CheckboxGroupChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_all_with(checked, group_interaction(options), window, cx)
    }

    fn set_all_with(
        &self,
        checked: bool,
        how: GroupInteraction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() {
            return false;
        }
        let locked = self.locked();
        let mut next: Vec<_> = self
            .value
            .get()
            .into_iter()
            .filter(|item| locked.contains(item))
            .collect();
        if checked {
            next.extend(self.all().into_iter().filter(|item| !locked.contains(item)));
        }
        self.change(next, how, window, cx)
    }

    /// Requests a new group selection.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Vec<SharedString>,
        options: CheckboxGroupChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        !self.is_disabled() && self.change(value, group_interaction(options), window, cx)
    }

    // What the form gets: the checked ones that aren't disabled.
    fn submitted(&self) -> Vec<SharedString> {
        let state = self.context.store().get();
        state
            .enabled
            .into_iter()
            .filter(|item| state.value.contains(item))
            .collect()
    }

    fn first_enabled(&self) -> Option<Rc<PrimitiveInstance<CheckboxApi>>> {
        self.children
            .live()
            .into_iter()
            .find(|child| !child.is_disabled())
    }
}

impl Control for PrimitiveInstance<CheckboxGroupApi> {
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context().parts().all("group").into_iter().next()
    }

    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn required(&self) -> bool {
        self.get().required
    }

    fn validity(&self) -> Validity {
        if self.get().required && self.submitted().is_empty() {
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
        self.children
            .live()
            .iter()
            .any(|child| child.is_focused(window, cx))
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let initial = in_order(&self.context.store().get().initial, &self.all());
        self.change(
            initial,
            toggle_details(CheckboxGroupValueChangeReason::Reset, None),
            window,
            cx,
        );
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
                CheckboxGroupState {
                    value: state.value.clone(),
                    disabled: part.instance.is_disabled(),
                    read_only: state.read_only,
                    required: state.required,
                }
            },
        )
        .role(Role::Group)
        .attrs(|_, part| Attrs {
            disabled: part.instance.is_disabled(),
            description: part.instance.is_disabled().then(|| "Unavailable".into()),
            ..Attrs::default()
        })
    }
}

impl RootPart for GroupPart {
    fn prepare(options: &mut CheckboxGroupOptions, scope: &Scope) {
        options.set_disabled = Around::find(scope, options.form.as_ref(), None)
            .props()
            .disabled;
    }

    fn rendered(
        group: &Rc<PrimitiveInstance<CheckboxGroupApi>>,
        scope: &Scope,
        _: &mut Window,
        cx: &mut App,
    ) {
        group.children.queue(cx);
        let options = group.context.options();
        // Its checkboxes join the field; the group joins the form for `required`.
        let around = Around::find(scope, options.form.as_ref(), None);
        group
            .form
            .replace(around.form().as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join_instance(group);
    }
}

/// Holds the values of the checkboxes inside it.
pub type CheckboxGroup = Root<GroupPart>;

impl CheckboxGroup {
    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, enabled: bool) -> Self {
        self.set(|options| options.debug = enabled)
    }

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
        change: impl Fn(
            &Vec<SharedString>,
            &mut ChangeDetails<CheckboxGroupValueChangeReason, InputEvent>,
            &mut Window,
            &mut App,
        ) + 'static,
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
        options: CheckboxGroupChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let value = value.into_iter().map(Into::into).collect();
        let group = self.0.instance();
        group.is_some_and(|group| group.set_value(value, options, window, cx))
    }

    /// Moves focus to the first enabled checkbox.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(group) = self.0.instance() {
            group.focus(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "checkbox", sdk_focus = "forms")))]
#[path = "checkbox/legacy_tests.rs"]
mod legacy_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "checkbox")))]
mod group_lifecycle_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "checkbox")))]
mod tests {
    use super::*;
    use crate::kernel::{ChangeSource, define_primitive};
    use gpui::TestAppContext;

    pub(super) struct View;
    impl gpui::Render for View {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
        }
    }

    #[gpui::test]
    fn read_only_checkbox_group_refuses_native_child_press_but_accepts_owner_writes(
        cx: &mut TestAppContext,
    ) {
        use gpui::ParentElement as _;

        struct GroupFixture(CheckboxGroupController, Rc<Cell<usize>>, Rc<Cell<usize>>);
        impl gpui::Render for GroupFixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                let group_events = self.1.clone();
                let child_events = self.2.clone();
                CheckboxGroup::new()
                    .controller(&self.0)
                    .read_only(true)
                    .on_value_change(move |_, _, _, _| group_events.set(group_events.get() + 1))
                    .child(
                        Checkbox::new()
                            .value("a")
                            .on_checked_change(move |_, _, _, _| {
                                child_events.set(child_events.get() + 1);
                            })
                            .child("Apple"),
                    )
            }
        }
        let group = create_checkbox_group_controller();
        let group_events = Rc::new(Cell::new(0));
        let child_events = Rc::new(Cell::new(0));
        let mut view = crate::testing::mount(cx, |_, _| {
            GroupFixture(group.clone(), group_events.clone(), child_events.clone())
        });
        view.context().update(|window, cx| window.focus_next(cx));
        view.keys("space");
        assert!(group.get_value().is_empty());
        assert_eq!(group_events.get(), 0);
        assert_eq!(child_events.get(), 0);
        view.context().update(|window, cx| {
            assert!(group.set_value(["a"], Default::default(), window, cx));
        });
        assert_eq!(group.get_value(), [SharedString::from("a")]);
        assert_eq!(group_events.get(), 1);
        assert_eq!(child_events.get(), 0);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn equal_checkbox_group_values_warn_once_per_mounted_collision(cx: &mut TestAppContext) {
        use gpui::{ParentElement as _, prelude::FluentBuilder as _};

        struct GroupFixture(CheckboxGroupController, bool);
        impl gpui::Render for GroupFixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                CheckboxGroup::new()
                    .id("duplicate-values")
                    .controller(&self.0)
                    .default_value(["on"])
                    .child(Checkbox::new().id("first").child("First"))
                    .when(self.1, |group| {
                        group.child(Checkbox::new().id("second").child("Second"))
                    })
            }
        }
        let group = create_checkbox_group_controller();
        let (root, cx) = cx.add_window_view(|_, _| GroupFixture(group.clone(), false));
        let warnings = || {
            crate::kernel::dev::events::take("checkbox-group")
                .into_iter()
                .filter(|event| event["type"] == "warn")
                .collect::<Vec<_>>()
        };
        assert!(warnings().is_empty());
        root.update(cx, |root, cx| {
            root.1 = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        let emitted = warnings();
        assert_eq!(emitted.len(), 1);
        assert!(
            emitted[0]["message"]
                .as_str()
                .unwrap()
                .contains("share the value \"on\"")
        );
        assert_eq!(
            group.0.instance().unwrap().submitted(),
            [SharedString::from("on")]
        );
        root.update(cx, |_, cx| cx.notify());
        crate::testing::settle(cx);
        assert!(warnings().is_empty());
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn mounted_checkbox_indicator_tracks_unchecked_checked_mixed_and_kept_states(
        cx: &mut TestAppContext,
    ) {
        use gpui::{InteractiveElement as _, ParentElement as _, Styled as _};

        struct IndicatorFixture(CheckboxController, bool);
        impl gpui::Render for IndicatorFixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                Checkbox::new().controller(&self.0).child(
                    CheckboxIndicator::new().keep_mounted(self.1).child(
                        gpui::div()
                            .id("indicator-drawn")
                            .debug_selector(|| "checkbox-indicator-drawn".into())
                            .size(gpui::px(12.)),
                    ),
                )
            }
        }
        for keep_mounted in [false, true] {
            let checkbox = create_checkbox_controller();
            let mut view =
                crate::testing::mount(cx, |_, _| IndicatorFixture(checkbox.clone(), keep_mounted));
            assert_eq!(
                view.part("checkbox-indicator-drawn").is_some(),
                keep_mounted
            );
            for state in [
                CheckedState::Checked,
                CheckedState::Indeterminate,
                CheckedState::Unchecked,
            ] {
                view.context().update(|window, cx| {
                    assert!(checkbox.set_checked(state, Default::default(), window, cx));
                });
                view.settle();
                assert_eq!(
                    view.part("checkbox-indicator-drawn").is_some(),
                    keep_mounted || state != CheckedState::Unchecked
                );
            }
        }
    }

    #[gpui::test]
    fn public_checkbox_restore_cannot_bypass_owner_or_inherited_guards(cx: &mut TestAppContext) {
        use crate::field::FieldSet;
        use gpui::ParentElement as _;

        struct GuardedFixture {
            checkbox: CheckboxController,
            guard: &'static str,
            locked: bool,
            proposals: Rc<Cell<usize>>,
        }
        impl gpui::Render for GuardedFixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                let proposals = self.proposals.clone();
                FieldSet::new()
                    .disabled(self.locked && self.guard == "fieldset")
                    .child(
                        Checkbox::new()
                            .controller(&self.checkbox)
                            .disabled(self.locked && self.guard == "disabled")
                            .read_only(self.locked && self.guard == "read-only")
                            .on_checked_change(move |_, _, _, _| {
                                proposals.set(proposals.get() + 1);
                            })
                            .child("Terms"),
                    )
            }
        }
        for guard in ["disabled", "read-only", "fieldset"] {
            let checkbox = create_checkbox_controller();
            let proposals = Rc::new(Cell::new(0));
            let (view, cx) = cx.add_window_view(|_, _| GuardedFixture {
                checkbox: checkbox.clone(),
                guard,
                locked: true,
                proposals: proposals.clone(),
            });
            let restore = CheckboxChangeOptions {
                reason: Some(CheckboxCheckedChangeReason::Restore),
                ..Default::default()
            };
            cx.update(|window, cx| {
                assert!(
                    !checkbox.set_checked(true, restore.clone(), window, cx),
                    "{guard}"
                );
            });
            assert_eq!(checkbox.get_checked(), CheckedState::Unchecked);
            assert_eq!(proposals.get(), 0);
            view.update(cx, |view, cx| {
                view.locked = false;
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                assert!(checkbox.set_checked(true, restore, window, cx), "{guard}");
            });
            assert_eq!(checkbox.get_checked(), CheckedState::Checked);
            assert_eq!(proposals.get(), 1);
        }
    }

    #[gpui::test]
    fn checkbox_false_and_mixed_defaults_survive_omission(cx: &mut TestAppContext) {
        use CheckedState::{Checked, Indeterminate, Unchecked};

        let controller = create_checkbox_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let mut options = CheckboxOptions {
            controller: Some(controller.clone()),
            checked: Some(Unchecked),
            default_checked: Some(Indeterminate),
            on_checked_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |checked, details, _, _| {
                    proposals.borrow_mut().push((*checked, details.reason));
                }
            })),
            ..Default::default()
        };
        let instance = define_primitive::<CheckboxApi>().create("checkbox", options.clone());
        let (_, cx) = cx.add_window_view(|_, _| View);

        cx.update(|window, cx| {
            assert_eq!(controller.get_checked(), Unchecked);
            instance.reset(window, cx);
            assert_eq!(controller.get_checked(), Unchecked);

            options.checked = Some(Checked);
            options.default_checked = Some(Unchecked);
            instance.set_options(options.clone());
            assert_eq!(controller.get_checked(), Checked);
            instance.reset(window, cx);
            assert_eq!(controller.get_checked(), Checked);

            options.default_checked = None;
            instance.set_options(options.clone());
            instance.reset(window, cx);
            assert_eq!(controller.get_checked(), Checked);
            assert_eq!(
                *proposals.borrow(),
                [
                    (Indeterminate, CheckboxCheckedChangeReason::Reset),
                    (Unchecked, CheckboxCheckedChangeReason::Reset),
                ]
            );

            options.checked = None;
            instance.set_options(options);
            instance.reset(window, cx);
            assert_eq!(controller.get_checked(), Unchecked);
            assert_eq!(
                proposals.borrow().last(),
                Some(&(Unchecked, CheckboxCheckedChangeReason::Reset))
            );
            assert_eq!(proposals.borrow().len(), 3);
        });
    }

    #[gpui::test]
    fn group_api_subscriptions_release_independently(cx: &mut TestAppContext) {
        let group = define_primitive::<CheckboxGroupApi>().create("group", Default::default());
        let calls = Rc::new(RefCell::new(Vec::new()));
        let listen = |name| {
            let calls = calls.clone();
            group.api().subscribe(move |live, delivered, keys| {
                assert_eq!((live, delivered, keys), (false, false, &["value"][..]));
                calls.borrow_mut().push(name);
            })
        };
        let first = listen("first");
        let second = listen("second");
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            assert!(group.set_all(false, Default::default(), window, cx));
            assert!(calls.borrow().is_empty());
            let mut set = |checked| {
                group.set_child(
                    &"one".into(),
                    checked,
                    CheckboxGroupValueChangeReason::Imperative,
                    None,
                    window,
                    cx,
                )
            };
            assert!(set(true));
            drop(first);
            assert!(set(false));
            drop(second);
            assert!(set(true));
        });
        assert_eq!(*calls.borrow(), ["first", "second", "second"]);
    }

    #[gpui::test]
    fn checkbox_and_group_controller_writes_report_originating_key(cx: &mut TestAppContext) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let record = |reason: ChangeReason, source, event: &Option<InputEvent>| {
            assert!(matches!(event, Some(InputEvent::Key(key)) if key.keystroke.key == "space"));
            assert_eq!(
                source,
                if reason == ChangeReason::Restore {
                    ChangeSource::Programmatic
                } else {
                    ChangeSource::Keyboard
                }
            );
            reason
        };
        let group = create_checkbox_group_controller();
        let checkbox = create_checkbox_controller();
        let group_instance = define_primitive::<CheckboxGroupApi>().create(
            "group",
            CheckboxGroupOptions {
                controller: Some(group.clone()),
                on_value_change: Some(Rc::new({
                    let seen = seen.clone();
                    move |_, details, _, _| {
                        seen.borrow_mut().push((
                            "group",
                            record(details.reason.into(), details.source, &details.event),
                        ))
                    }
                })),
                ..Default::default()
            },
        );
        let item = define_primitive::<CheckboxApi>().create(
            "item",
            CheckboxOptions {
                controller: Some(checkbox.clone()),
                group: Some(group_instance.clone()),
                value: Some("item".into()),
                on_checked_change: Some(Rc::new({
                    let seen = seen.clone();
                    move |_, details, _, _| {
                        seen.borrow_mut().push((
                            "checkbox",
                            record(details.reason.into(), details.source, &details.event),
                        ))
                    }
                })),
                ..Default::default()
            },
        );
        let _binding = group_instance.register(&item);
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            let event = Some(InputEvent::Key(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse("space").unwrap(),
                is_held: false,
                prefer_character_input: false,
            }));
            assert!(checkbox.toggle(
                CheckboxChangeOptions {
                    reason: Some(CheckboxCheckedChangeReason::Press),
                    event: event.clone(),
                },
                window,
                cx
            ));
            assert_eq!(checkbox.get_checked(), CheckedState::Checked);
            assert!(checkbox.set_checked(
                false,
                CheckboxChangeOptions {
                    reason: Some(CheckboxCheckedChangeReason::Press),
                    event: event.clone(),
                },
                window,
                cx
            ));
            assert!(group.set_value(
                ["item"],
                CheckboxGroupChangeOptions {
                    reason: Some(CheckboxGroupValueChangeReason::Restore),
                    event,
                },
                window,
                cx
            ));
        });
        assert_eq!(
            *seen.borrow(),
            [
                ("group", ChangeReason::ItemPress),
                ("checkbox", ChangeReason::Press),
                ("group", ChangeReason::ItemPress),
                ("checkbox", ChangeReason::Press),
                ("group", ChangeReason::Restore),
            ]
        );
    }

    #[gpui::test]
    fn child_press_notifies_the_group_before_its_checkbox(cx: &mut TestAppContext) {
        let signals = Rc::new(RefCell::new(Vec::new()));
        let group = define_primitive::<CheckboxGroupApi>().create(
            "group",
            CheckboxGroupOptions {
                on_value_change: Some({
                    let signals = signals.clone();
                    Rc::new(move |_, details, _, _| {
                        signals
                            .borrow_mut()
                            .push(ChangeReason::from(details.reason))
                    })
                }),
                ..Default::default()
            },
        );
        let item = define_primitive::<CheckboxApi>().create(
            "item",
            CheckboxOptions {
                value: Some("one".into()),
                group: Some(group.clone()),
                on_checked_change: Some({
                    let signals = signals.clone();
                    Rc::new(move |_, details, _, _| {
                        signals
                            .borrow_mut()
                            .push(ChangeReason::from(details.reason))
                    })
                }),
                ..Default::default()
            },
        );
        let _binding = group.register(&item);
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            assert!(item.toggle_with(
                toggle_details(CheckboxCheckedChangeReason::Press, None),
                window,
                cx
            ));
            assert!(group.checked(&"one".into()));
            assert_eq!(
                *signals.borrow(),
                [ChangeReason::ItemPress, ChangeReason::Press]
            );
        });
    }

    #[gpui::test]
    fn required_group_counts_only_enabled_registered_children(cx: &mut TestAppContext) {
        let group = define_primitive::<CheckboxGroupApi>().create(
            "group",
            CheckboxGroupOptions {
                required: true,
                default_value: Some(vec!["disabled".into(), "missing".into()]),
                ..Default::default()
            },
        );
        let disabled = define_primitive::<CheckboxApi>().create(
            "disabled",
            CheckboxOptions {
                disabled: true,
                group: Some(group.clone()),
                value: Some("disabled".into()),
                ..Default::default()
            },
        );
        let _binding = group.register(&disabled);
        assert!(group.submitted().is_empty());
        let live = define_primitive::<CheckboxApi>().create(
            "live",
            CheckboxOptions {
                group: Some(group.clone()),
                value: Some("missing".into()),
                ..Default::default()
            },
        );
        let _binding = group.register(&live);
        assert_eq!(group.submitted(), vec![SharedString::from("missing")]);
        cx.update(|_| drop(live));
        assert!(group.submitted().is_empty());
    }

    #[gpui::test]
    fn parent_restore_leaves_group_alone_and_check_all_keeps_disabled(cx: &mut TestAppContext) {
        let group = define_primitive::<CheckboxGroupApi>().create(
            "group",
            CheckboxGroupOptions {
                default_value: Some(vec!["locked".into(), "stray".into()]),
                all_values: Some(vec!["one".into(), "locked".into()]),
                ..Default::default()
            },
        );
        let disabled = define_primitive::<CheckboxApi>().create(
            "locked",
            CheckboxOptions {
                group: Some(group.clone()),
                disabled: true,
                value: Some("locked".into()),
                ..Default::default()
            },
        );
        let _binding = group.register(&disabled);
        let parent = define_primitive::<CheckboxApi>().create(
            "parent",
            CheckboxOptions {
                group: Some(group.clone()),
                parent: true,
                ..Default::default()
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            assert!(!parent.set_checked(
                CheckedState::Checked,
                CheckboxChangeOptions {
                    reason: Some(CheckboxCheckedChangeReason::Restore),
                    event: None,
                },
                window,
                cx
            ));
            assert_eq!(
                group.get_value(),
                [SharedString::from("locked"), "stray".into()]
            );
            assert!(group.set_all(true, Default::default(), window, cx));
            assert_eq!(
                group.get_value(),
                [SharedString::from("one"), "locked".into()]
            );
            assert!(group.set_all(false, Default::default(), window, cx));
            assert_eq!(group.get_value(), [SharedString::from("locked")]);
            // A direct group write is distinct from pressing a disabled child.
            assert!(!disabled.toggle(Default::default(), window, cx));
            assert!(group.set_child(
                &"locked".into(),
                false,
                CheckboxGroupValueChangeReason::Imperative,
                None,
                window,
                cx,
            ));
            assert!(group.get_value().is_empty());
        });
    }

    #[test]
    fn a_registered_child_changes_which_value_it_submits() {
        let group = define_primitive::<CheckboxGroupApi>().create(
            "group",
            CheckboxGroupOptions {
                default_value: Some(vec!["old".into(), "new".into()]),
                ..Default::default()
            },
        );
        let child = define_primitive::<CheckboxApi>().create(
            "child",
            CheckboxOptions {
                group: Some(group.clone()),
                value: Some("old".into()),
                ..Default::default()
            },
        );
        let _binding = group.register(&child);
        assert_eq!(group.submitted(), [SharedString::from("old")]);
        let mut options = (*child.context.options()).clone();
        options.value = Some("new".into());
        child.set_options(options);
        assert_eq!(group.submitted(), [SharedString::from("new")]);
    }

    #[gpui::test]
    fn checkbox_group_has_its_own_diagnostic_name(cx: &mut TestAppContext) {
        let group = define_primitive::<CheckboxGroupApi>().create(
            "g",
            CheckboxGroupOptions {
                debug: true,
                ..Default::default()
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            assert!(group.set_value(vec!["a".into()], Default::default(), window, cx));
            assert!(group.set_value(vec!["a".into()], Default::default(), window, cx));
        });
        assert_eq!(CheckboxGroupApi::NAME, "checkbox-group");
        #[cfg(debug_assertions)]
        {
            let changes: Vec<_> = crate::kernel::dev::events::take("checkbox-group")
                .into_iter()
                .filter(|event| event["type"] == "change")
                .collect();
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0]["id"], "g");
            assert_eq!(changes[0]["key"], "value");
            assert_eq!(changes[0]["value"], serde_json::json!(["a"]));
            assert_eq!(changes[0]["reason"], "imperative");
        }
    }
}
