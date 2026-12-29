//! Upstream `components/switch/switch.ts`. Compose `Switch::new().child(SwitchThumb::new())`.
//! The GPUI form registry replaces the hidden HTML input.

use crate::{
    field::{Around, FieldProps},
    form::FormApi,
    forms::{CheckboxChangeOptions, checkbox_interaction, toggle_details},
    foundation::forms::{Control, FormData, Missing, Validity},
    kernel::{
        Attrs, Change, ChangeDetails, Controller, EventDetails, Focusable, InputEvent, PartContext,
        Primitive, PrimitiveContext, PrimitiveInstance, Scope, SlotDefinition, create_change,
        create_controller,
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

pub use crate::forms::CheckboxCheckedChangeReason as SwitchCheckedChangeReason;

/// State exposed by the switch and its thumb.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwitchState {
    /// Whether the switch is on.
    pub checked: bool,
    /// Whether interaction is disabled.
    pub disabled: bool,
    /// Whether the switch refuses user changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether submission requires the switch to be on.
    pub required: bool,
}

/// State of the thumb.
pub type SwitchThumbState = SwitchState;

type Interaction = EventDetails<SwitchCheckedChangeReason, InputEvent>;
type OnChange<T> = Rc<
    dyn Fn(&T, &mut ChangeDetails<SwitchCheckedChangeReason, InputEvent>, &mut Window, &mut App),
>;

/// The switch's options.
#[derive(Clone, Default)]
pub struct SwitchOptions {
    /// Controlled checked value.
    pub checked: Option<bool>,
    /// Initial uncontrolled value.
    #[doc(alias = "defaultChecked")]
    pub default_checked: Option<bool>,
    /// Receives each proposed change and may cancel it.
    #[doc(alias = "onCheckedChange")]
    pub on_checked_change: Option<OnChange<bool>>,
    /// Blocks focus and activation.
    pub disabled: bool,
    /// Blocks changes while retaining focus.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Requires a checked value for form submission.
    pub required: bool,
    /// Submission name.
    pub name: Option<SharedString>,
    /// Submitted value when checked, defaulting to on.
    pub value: Option<SharedString>,
    /// Owner form identifier.
    pub form: Option<SharedString>,
    /// External controller.
    pub controller: Option<SwitchController>,
    /// Enables diagnostics.
    pub debug: bool,
    field: FieldProps,
}

impl std::fmt::Debug for SwitchOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwitchOptions")
            .field("checked", &self.checked)
            .field("default_checked", &self.default_checked)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("name", &self.name)
            .field("value", &self.value)
            .field("form", &self.form)
            .field("controller", &self.controller)
            .field("field", &self.field)
            .finish_non_exhaustive()
    }
}

impl SwitchOptions {
    fn value(&self) -> SharedString {
        self.value.clone().unwrap_or_else(|| "on".into())
    }
}

/// What a switch remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SwitchStore {
    checked: bool,
    initial: bool,
}

/// The switch's API, which its parts and controller call.
#[derive(Debug)]
pub struct SwitchApi {
    context: PrimitiveContext<Self>,
    checked: Change<SwitchStore, (), bool>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
}

impl Primitive for SwitchApi {
    fn slots() -> crate::kernel::SlotFactory<Self> {
        SwitchApi::slots()
    }

    const NAME: &'static str = "switch";
    type Options = SwitchOptions;
    type State = SwitchStore;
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

    fn state(options: &SwitchOptions) -> SwitchStore {
        let checked = options
            .checked
            .or(options.default_checked)
            .unwrap_or_default();
        SwitchStore {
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

    fn sync(&self, _: &SwitchOptions, _: &PrimitiveContext<Self>) {
        self.sync_options();
    }
}

impl SwitchApi {
    /// The option schema used by the primitive.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        crate::kernel::PropSchema::default()
            .with("checked", Boolean)
            .with("defaultChecked", Boolean)
            .with("onCheckedChange", Callback)
            .with("disabled", Boolean)
            .with("readOnly", Boolean)
            .with("required", Boolean)
            .with("name", String)
            .with("value", String)
            .with("form", String)
            .with("controller", Value)
            .with("debug", Boolean)
    }

    /// The native root and thumb slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(SwitchPart::slot())
            .slot(ThumbPart::slot())
    }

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
        options.disabled || options.field.disabled
    }

    fn is_read_only(&self) -> bool {
        self.context.options().read_only
    }

    fn name(&self) -> Option<SharedString> {
        let options = self.context.options();
        options.name.clone().or_else(|| options.field.name.clone())
    }

    /// Whether it's checked.
    #[must_use]
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> bool {
        self.checked.get()
    }

    fn switch_state(&self) -> SwitchState {
        let checked = self.checked.get();
        SwitchState {
            checked,
            disabled: self.is_disabled(),
            read_only: self.is_read_only(),
            required: self.context.options().required,
        }
    }

    /// Sets it, as a user would. Disabled and read-only switches refuse.
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        checked: bool,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_checked_with(checked, checkbox_interaction(options), window, cx)
    }

    fn set_checked_with(
        &self,
        checked: bool,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_disabled() || self.is_read_only() {
            return false;
        }
        self.request(checked, how, window, cx)
    }

    fn request(&self, checked: bool, how: Interaction, window: &mut Window, cx: &mut App) -> bool {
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

    /// Changes the switch to its opposite state.
    pub fn toggle(
        &self,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.toggle_with(checkbox_interaction(options), window, cx)
    }

    fn toggle_with(&self, how: Interaction, window: &mut Window, cx: &mut App) -> bool {
        let next = !self.checked.get();
        self.set_checked_with(next, how, window, cx)
    }

    /// Moves native focus to the root.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.root(cx).focus().focus(window, cx);
    }

    /// The owning native form.
    #[must_use]
    pub fn form(&self) -> Option<Rc<PrimitiveInstance<FormApi>>> {
        self.form.borrow().upgrade()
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

impl Control for PrimitiveInstance<SwitchApi> {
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
        if self.context.options().required && !self.checked.get() {
            Validity::missing(Missing::Checkbox)
        } else {
            Validity::default()
        }
    }

    fn entries(&self, data: &mut FormData) {
        if self.checked.get()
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
            toggle_details(SwitchCheckedChangeReason::Press, None),
            window,
            cx,
        );
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        if options.checked.is_some() && options.default_checked.is_none() {
            return;
        }
        let initial = self.context.store().get().initial;
        self.request(
            initial,
            toggle_details(SwitchCheckedChangeReason::Reset, None),
            window,
            cx,
        );
    }
}

type Part<Props> = PartContext<SwitchApi, Props>;

// GPUI has no `aria-disabled`, `-readonly`, `-required`, `-invalid` or
// `-describedby`, so the description says them, then the field's own.
fn described(api: &SwitchApi) -> Option<SharedString> {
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

/// The part behind [`Switch`].
#[derive(Debug)]
pub struct SwitchPart;

impl PartSpec for SwitchPart {
    type Primitive = SwitchApi;
    type Props = ();
    type State = SwitchState;

    fn slot() -> SlotDefinition<SwitchApi, (), SwitchState> {
        SlotDefinition::new("root", |_, part: &Part<()>| part.instance.switch_state())
            .role(Role::Switch)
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
                toggled: Some(Toggled::from(state.checked)),
                disabled: part.instance.is_disabled(),
                ..Attrs::default()
            })
            .on_key_down(|part, event, window, cx| {
                let stroke = &event.keystroke;
                // Enter submits the form, like on a native switch, and never toggles.
                if stroke.key == "enter" && !stroke.modifiers.modified() {
                    window.prevent_default();
                    if !event.is_held {
                        part.instance.submit_implicitly(window, cx);
                    }
                }
            })
            // GPUI presses on Space as it comes up, like a native switch.
            .press(|part, press, window, cx| {
                if let Some(ClickEvent::Keyboard(click)) = press.event
                    && click.button == KeyboardButton::Enter
                {
                    return;
                }
                let mut how = toggle_details(
                    SwitchCheckedChangeReason::Press,
                    press.event.cloned().map(InputEvent::Click),
                );
                how.source = press.source;
                part.instance.toggle_with(how, window, cx);
            })
    }
}

impl RootPart for SwitchPart {
    fn rendered(
        switch: &Rc<PrimitiveInstance<SwitchApi>>,
        scope: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
        let options = switch.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let props = around.props();
        if props != options.field {
            let mut next = (*options).clone();
            next.field = props;
            switch.set_options(next);
        }
        let form = around.form();
        switch
            .form
            .replace(form.as_ref().map_or_else(Weak::new, Rc::downgrade));
        around.join(switch.clone());
    }
}

/// A switch. It toggles on a click, Space, or a press on its label.
pub type Switch = Root<SwitchPart>;

impl Switch {
    /// Creates a switch from full options.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: SwitchOptions) -> Self {
        Self::make(options)
    }

    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, enabled: bool) -> Self {
        self.set(|options| options.debug = enabled)
    }

    /// Creates an unchecked switch.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(SwitchOptions::default())
    }

    /// Whether it's checked. Pass it to control the switch.
    #[must_use]
    pub fn checked(self, checked: bool) -> Self {
        self.set(|options| options.checked = Some(checked))
    }

    /// Whether it's checked at first, when uncontrolled. A form reset returns to it.
    #[doc(alias = "defaultChecked")]
    #[must_use]
    pub fn default_checked(self, checked: bool) -> Self {
        self.set(|options| options.default_checked = Some(checked))
    }

    /// Runs when a user or a form reset wants to change it. The details say
    /// why, and `cancel` stops it.
    #[doc(alias = "onCheckedChange")]
    #[must_use]
    pub fn on_checked_change(
        self,
        change: impl Fn(
            &bool,
            &mut ChangeDetails<SwitchCheckedChangeReason, InputEvent>,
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

    /// What it submits while checked, `"on"` by default.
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

    /// Toggles and reads it from outside.
    #[must_use]
    pub fn controller(self, controller: &SwitchController) -> Self {
        let controller = controller.clone();
        self.set(|options| options.controller = Some(controller))
    }
}

/// The implementation of the switch thumb slot.
#[derive(Debug)]
pub struct ThumbPart;
impl PartSpec for ThumbPart {
    type Primitive = SwitchApi;
    type Props = ();
    type State = SwitchThumbState;
    fn slot() -> SlotDefinition<SwitchApi, (), SwitchThumbState> {
        SlotDefinition::new("thumb", |_, part: &Part<()>| part.instance.switch_state())
    }
}

/// The thumb of a switch.
pub type SwitchThumb = PartElement<ThumbPart>;

impl SwitchThumb {
    /// Makes a thumb.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// The switch root and primitive entry point.
pub type SwitchPrimitive = SwitchApi;
/// Switch primitive API.
pub type SwitchPrimitiveApi = SwitchApi;
/// Switch primitive options.
pub type SwitchPrimitiveOptions = SwitchOptions;
/// Switch primitive controller.
pub type SwitchPrimitiveController = SwitchController;

/// Makes an external switch controller.
#[must_use]
#[doc(alias = "createSwitchController")]
pub fn create_switch_controller() -> SwitchController {
    SwitchController(create_controller())
}

/// Toggles and reads a switch from outside it. Its methods do nothing until
/// the switch it is passed to has rendered.
#[derive(Debug, Clone, Default)]
pub struct SwitchController(Controller<SwitchApi>);

impl SwitchController {
    /// Changes the switch to its opposite state.
    pub fn toggle(
        &self,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let switch = self.0.instance();
        switch.is_some_and(|switch| switch.toggle(options, window, cx))
    }

    /// Whether it's checked.
    #[must_use]
    #[doc(alias = "getChecked")]
    pub fn get_checked(&self) -> bool {
        let switch = self.0.instance();
        switch.map_or_else(bool::default, |switch| switch.get_checked())
    }

    /// Sets whether it's on, as a user would.
    ///
    /// A popup dismissal reason cannot be passed to a switch writer.
    ///
    /// ```compile_fail
    /// use gpui_ui_sdk::{checkbox::CheckboxGroupValueChangeReason, kernel::ChangeOptions, switch::SwitchController};
    /// fn wrong_reason(controller: &SwitchController, window: &mut gpui::Window, cx: &mut gpui::App) {
    ///     controller.set_checked(true, ChangeOptions {
    ///         reason: Some(CheckboxGroupValueChangeReason::ItemPress),
    ///         event: None,
    ///     }, window, cx);
    /// }
    /// ```
    #[doc(alias = "setChecked")]
    pub fn set_checked(
        &self,
        checked: bool,
        options: CheckboxChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let switch = self.0.instance();
        switch.is_some_and(|switch| switch.set_checked(checked, options, window, cx))
    }

    /// Moves focus to it.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(switch) = self.0.instance() {
            switch.focus(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "switch")))]
mod tests {
    use super::*;
    use crate::kernel::{BaseSlotProps, define_primitive, part_state};
    use gpui::TestAppContext;

    struct View;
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
    fn checkbox_and_switch_custom_parts_each_have_one_enabled_native_tab_stop(
        cx: &mut TestAppContext,
    ) {
        use crate::{button::Button, checkbox::Checkbox};
        use gpui::ParentElement as _;

        struct Fixture {
            disabled: bool,
        }
        impl gpui::Render for Fixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                gpui::div()
                    .child(
                        Checkbox::new()
                            .disabled(self.disabled)
                            .aria_label("Terms")
                            .render(|props, _, _, _| props.apply(gpui::div().child("Terms"))),
                    )
                    .child(
                        Switch::new()
                            .disabled(self.disabled)
                            .aria_label("Wi-Fi")
                            .render(|props, _, _, _| props.apply(gpui::div().child("Wi-Fi"))),
                    )
                    .child(Button::new().aria_label("Next").child("Next"))
            }
        }
        let mut view = crate::testing::mount(cx, |_, _| Fixture { disabled: false });
        let tree = view.accessibility_tree().unwrap();
        assert_eq!(tree["frame"]["tab_stop_count"], 3);
        for (label, role) in [
            ("Terms", "CheckBox"),
            ("Wi-Fi", "Switch"),
            ("Next", "Button"),
        ] {
            view.context().update(|window, cx| window.focus_next(cx));
            let tree = view.accessibility_tree().unwrap();
            let focus = tree["gpui_focus"].as_str().unwrap();
            assert_eq!(tree["nodes"][focus]["aria"]["label"], label);
            assert_eq!(tree["nodes"][focus]["aria"]["role"], role);
        }
        let root = view.root().clone();
        root.update(view.context(), |fixture, cx| {
            fixture.disabled = true;
            cx.notify();
        });
        view.settle();
        assert_eq!(
            view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
            1
        );
    }

    #[gpui::test]
    fn switch_thumb_reflects_binary_state(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let instance = define_primitive::<SwitchApi>().create(
                "s",
                SwitchOptions {
                    checked: Some(true),
                    disabled: true,
                    read_only: true,
                    required: true,
                    ..Default::default()
                },
            );
            let thumb = instance
                .part::<_, SwitchThumbState>("thumb", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(
                part_state(&thumb),
                SwitchThumbState {
                    checked: true,
                    disabled: true,
                    read_only: true,
                    required: true
                }
            );
        });
    }

    #[gpui::test]
    fn locked_switches_ignore_changes(cx: &mut TestAppContext) {
        for (disabled, read_only) in [(true, false), (false, true)] {
            let controller = create_switch_controller();
            let instance = define_primitive::<SwitchApi>().create(
                "s",
                SwitchOptions {
                    disabled,
                    read_only,
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
            );
            let (_, cx) = cx.add_window_view(|_, _| View);
            cx.update(|window, cx| {
                assert!(!controller.set_checked(true, Default::default(), window, cx));
                assert!(!instance.get_checked());
            });
        }
    }

    #[gpui::test]
    fn public_switch_restore_respects_guards_and_form_reset_keeps_its_own_path(
        cx: &mut TestAppContext,
    ) {
        use crate::{
            field::FieldSet,
            form::{Form, FormController},
        };
        use gpui::ParentElement as _;

        struct GuardedSwitch {
            switch: SwitchController,
            form: FormController,
            guard: &'static str,
            locked: bool,
            reasons: Rc<RefCell<Vec<SwitchCheckedChangeReason>>>,
        }

        impl gpui::Render for GuardedSwitch {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                let reasons = self.reasons.clone();
                Form::new()
                    .id("switch-restore")
                    .controller(&self.form)
                    .child(
                        FieldSet::new()
                            .disabled(self.locked && self.guard == "fieldset")
                            .child(
                                Switch::new()
                                    .controller(&self.switch)
                                    .default_checked(true)
                                    .disabled(self.locked && self.guard == "disabled")
                                    .read_only(self.locked && self.guard == "read-only")
                                    .on_checked_change(move |_, details, _, _| {
                                        reasons.borrow_mut().push(details.reason)
                                    }),
                            ),
                    )
            }
        }

        for guard in ["disabled", "read-only", "fieldset"] {
            let switch = create_switch_controller();
            let form = FormController::new();
            let reasons = Rc::new(RefCell::new(Vec::new()));
            let (view, cx) = cx.add_window_view(|_, _| GuardedSwitch {
                switch: switch.clone(),
                form: form.clone(),
                guard,
                locked: false,
                reasons: reasons.clone(),
            });
            let restore = CheckboxChangeOptions {
                reason: Some(SwitchCheckedChangeReason::Restore),
                ..Default::default()
            };

            cx.update(|window, cx| {
                assert!(switch.get_checked(), "{guard}");
                assert!(
                    switch.set_checked(false, restore.clone(), window, cx),
                    "{guard}"
                );
            });
            view.update(cx, |view, cx| {
                view.locked = true;
                cx.notify();
            });
            crate::testing::settle(cx);

            cx.update(|window, cx| {
                let instance = switch.0.instance().expect("the public switch is mounted");
                assert_eq!(instance.is_disabled(), guard != "read-only", "{guard}");
                assert_eq!(instance.is_read_only(), guard == "read-only", "{guard}");
                assert!(instance.form().is_some(), "{guard}");
                assert!(!switch.set_checked(true, restore, window, cx), "{guard}");
                assert!(!switch.get_checked(), "{guard}");
                assert_eq!(
                    reasons.borrow().as_slice(),
                    &[SwitchCheckedChangeReason::Restore]
                );

                form.reset(window, cx);
                assert!(switch.get_checked(), "{guard}");
                assert_eq!(
                    reasons.borrow().as_slice(),
                    &[
                        SwitchCheckedChangeReason::Restore,
                        SwitchCheckedChangeReason::Reset
                    ],
                    "{guard}",
                );
            });
        }
    }

    #[gpui::test]
    fn canceled_switch_press_leaves_state_until_controller_writes(cx: &mut TestAppContext) {
        let controller = create_switch_controller();
        let instance = define_primitive::<SwitchApi>().create(
            "s",
            SwitchOptions {
                controller: Some(controller.clone()),
                on_checked_change: Some(Rc::new(|_, details, _, _| {
                    if details.reason == SwitchCheckedChangeReason::Press {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            assert!(!instance.toggle_with(
                toggle_details(SwitchCheckedChangeReason::Press, None),
                window,
                cx
            ));
            assert!(!instance.get_checked());
            assert!(controller.set_checked(true, Default::default(), window, cx));
            assert!(instance.get_checked());
        });
    }

    #[gpui::test]
    fn switch_controller_preserves_initiating_key_for_set_and_toggle(cx: &mut TestAppContext) {
        let controller = create_switch_controller();
        let calls = Rc::new(std::cell::Cell::new(0));
        let _instance = define_primitive::<SwitchApi>().create(
            "s",
            SwitchOptions {
                controller: Some(controller.clone()),
                on_checked_change: Some(Rc::new({
                    let calls = calls.clone();
                    move |_, details, _, _| {
                        assert_eq!(details.reason, SwitchCheckedChangeReason::Press);
                        assert!(matches!(&details.event, Some(InputEvent::Key(key)) if key.keystroke.key == "space"));
                        assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                        calls.set(calls.get() + 1);
                    }
                })),
                ..Default::default()
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            let options = CheckboxChangeOptions {
                reason: Some(SwitchCheckedChangeReason::Press),
                event: Some(InputEvent::Key(gpui::KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("space").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                })),
            };
            assert!(controller.set_checked(true, options.clone(), window, cx));
            assert!(controller.get_checked());
            assert!(controller.toggle(options, window, cx));
            assert!(!controller.get_checked());
        });
        assert_eq!(calls.get(), 2);
    }

    #[gpui::test]
    fn composed_switch_distinguishes_false_options_from_omission(cx: &mut TestAppContext) {
        let controller = create_switch_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let mut options = SwitchOptions {
            controller: Some(controller.clone()),
            checked: Some(false),
            default_checked: Some(true),
            on_checked_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |checked, details, _, _| {
                    proposals.borrow_mut().push((*checked, details.reason));
                }
            })),
            ..Default::default()
        };
        let instance = define_primitive::<SwitchApi>().create("switch", options.clone());
        let (_, cx) = cx.add_window_view(|_, _| View);

        cx.update(|window, cx| {
            assert!(!controller.get_checked());
            instance.reset(window, cx);
            assert!(!controller.get_checked());

            options.checked = Some(true);
            options.default_checked = Some(false);
            instance.set_options(options.clone());
            assert!(controller.get_checked());
            instance.reset(window, cx);
            assert!(controller.get_checked());

            options.default_checked = None;
            instance.set_options(options.clone());
            instance.reset(window, cx);
            assert!(controller.get_checked());
            assert_eq!(
                *proposals.borrow(),
                [
                    (true, SwitchCheckedChangeReason::Reset),
                    (false, SwitchCheckedChangeReason::Reset),
                ]
            );

            options.checked = None;
            instance.set_options(options);
            instance.reset(window, cx);
            assert!(!controller.get_checked());
            assert_eq!(
                proposals.borrow().last(),
                Some(&(false, SwitchCheckedChangeReason::Reset))
            );
            assert_eq!(proposals.borrow().len(), 3);
        });
    }

    #[gpui::test]
    fn reset_restores_default_checked_and_reports_reset(cx: &mut TestAppContext) {
        let controller = create_switch_controller();
        let reasons = Rc::new(std::cell::RefCell::new(Vec::new()));
        let instance = define_primitive::<SwitchApi>().create(
            "s",
            SwitchOptions {
                controller: Some(controller.clone()),
                default_checked: Some(true),
                on_checked_change: Some({
                    let reasons = reasons.clone();
                    Rc::new(move |_, details, _, _| reasons.borrow_mut().push(details.reason))
                }),
                ..Default::default()
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.update(|window, cx| {
            assert!(controller.set_checked(false, Default::default(), window, cx));
            instance.reset(window, cx);
            assert!(instance.get_checked());
            assert_eq!(
                &*reasons.borrow(),
                &[
                    SwitchCheckedChangeReason::Imperative,
                    SwitchCheckedChangeReason::Reset
                ]
            );
        });
    }
}
