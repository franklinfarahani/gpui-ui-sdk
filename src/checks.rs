//! Entity adapters for registering and observing checked values with the agent.

use crate::forms::{CheckboxCheckedChangeReason, CheckedState};
use gpui::{
    App, ClickEvent, Context, Div, EventEmitter, FocusHandle, Focusable, KeyboardButton, Render,
    Role, SharedString, Stateful, Toggled, Window, div, prelude::*,
};

/// A three-state checkbox. Pressing a mixed checkbox checks it.
pub type AgentCheckbox = Toggle<CheckedState>;

/// A binary on/off switch.
pub type AgentSwitch = Toggle<bool>;

/// The old and requested checked states and the action that caused the request.
///
/// The control emits this event after accepting a request. Owners of controlled
/// values can subscribe and apply the requested value through [`Toggle::set_options`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckedChange<T> {
    /// The value currently displayed.
    pub previous: T,
    /// The requested value.
    pub checked: T,
    /// The origin of the request.
    pub reason: CheckboxCheckedChangeReason,
}

/// Initial options for a checkbox or switch.
#[derive(Clone, Debug, Default)]
pub struct ToggleOptions<T> {
    /// An owner-controlled value. Requests leave it intact until the owner updates it.
    pub checked: Option<T>,
    /// The uncontrolled initial value and explicit reset target.
    pub default_checked: Option<T>,
    /// Excludes the control from tab and pointer interaction.
    pub disabled: bool,
    /// Allows focus while preventing user changes.
    pub read_only: bool,
    /// Requires a checked value for form validation.
    pub required: bool,
    /// The form submission field name.
    pub name: Option<SharedString>,
    /// The submitted value when checked. Defaults to "on".
    pub value: Option<SharedString>,
}

type ChangeFilter<T> = Box<dyn FnMut(CheckedChange<T>) -> bool>;

/// Shared state and controller API for an [`AgentCheckbox`] or [`AgentSwitch`].
pub struct Toggle<T> {
    label: SharedString,
    focus: FocusHandle,
    options: ToggleOptions<T>,
    current: T,
    initial: T,
    form_disabled: bool,
    fieldset_disabled: bool,
    on_checked_change: Option<ChangeFilter<T>>,
}

impl<T> std::fmt::Debug for Toggle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toggle")
            .field("label", &self.label)
            .field("focus", &self.focus)
            .field("form_disabled", &self.form_disabled)
            .finish_non_exhaustive()
    }
}

struct CheckedRequest<T>(CheckedChange<T>, crate::kernel::ChangeSource);
impl<T: 'static> EventEmitter<CheckedRequest<T>> for Toggle<T> {}
impl<T: 'static> EventEmitter<CheckedChange<T>> for Toggle<T> {}

impl<T: Copy + Default + Eq + 'static> Toggle<T> {
    /// Builds the control with a visible, accessible label.
    pub fn new(
        label: impl Into<SharedString>,
        options: ToggleOptions<T>,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = options
            .checked
            .or(options.default_checked)
            .unwrap_or_default();
        Self {
            label: label.into(),
            focus: cx.focus_handle().tab_stop(true),
            options,
            current,
            initial: current,
            form_disabled: false,
            fieldset_disabled: false,
            on_checked_change: None,
        }
    }

    /// Installs a synchronous change callback. Returning false vetoes the request.
    #[must_use]
    pub fn on_checked_change(
        mut self,
        callback: impl FnMut(CheckedChange<T>) -> bool + 'static,
    ) -> Self {
        self.on_checked_change = Some(Box::new(callback));
        self
    }

    /// Returns the displayed checked value.
    pub fn checked(&self) -> T {
        self.options.checked.unwrap_or(self.current)
    }

    /// Synchronizes owner options without invoking the change callback.
    pub fn set_options(&mut self, options: ToggleOptions<T>, cx: &mut Context<Self>) {
        self.current = self.checked();
        if let Some(default) = options.default_checked {
            self.initial = default;
        }
        self.options = options;
        cx.notify();
    }

    /// Updates the visible and accessible label.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.label = label.into();
        cx.notify();
    }

    /// Updates inherited disability independently of the control's own options.
    pub fn set_form_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.form_disabled = disabled;
        cx.notify();
    }

    /// Returns whether the control is effectively disabled.
    pub fn disabled(&self) -> bool {
        self.options.disabled || self.form_disabled || self.fieldset_disabled
    }

    /// Requests a value as a user would and reports whether it was accepted.
    pub fn set_checked(&mut self, checked: T, cx: &mut Context<Self>) -> bool {
        self.request(checked, CheckboxCheckedChangeReason::Imperative, cx)
    }

    /// Requests an explicit assignment, including on a disabled or read-only control.
    pub fn write_checked(&mut self, checked: T, cx: &mut Context<Self>) -> bool {
        self.change(checked, CheckboxCheckedChangeReason::Imperative, cx)
    }

    /// Requests a reset even if the control is disabled or read-only.
    /// A controlled value with no explicit default stays governed by its owner.
    pub fn reset(&mut self, cx: &mut Context<Self>) -> bool {
        if self.options.checked.is_some() && self.options.default_checked.is_none() {
            return false;
        }
        self.change(
            self.options.default_checked.unwrap_or(self.initial),
            CheckboxCheckedChangeReason::Reset,
            cx,
        )
    }

    /// Requests restoration of a saved value, including on a disabled or read-only control.
    pub fn restore(&mut self, checked: T, cx: &mut Context<Self>) -> bool {
        self.change(checked, CheckboxCheckedChangeReason::Restore, cx)
    }

    /// Returns whether this control satisfies its required constraint.
    pub fn is_valid(&self) -> bool
    where
        T: CheckedValue,
    {
        !self.options.required
            || self.disabled()
            || self.options.read_only
            || self.checked().is_on()
    }

    /// Returns the name and value that an owning native form can submit.
    pub fn form_entry(&self) -> Option<(&SharedString, SharedString)>
    where
        T: CheckedValue,
    {
        if self.disabled() || !self.checked().is_on() {
            return None;
        }
        Some((
            self.options.name.as_ref()?,
            self.options.value.clone().unwrap_or_else(|| "on".into()),
        ))
    }

    fn request(
        &mut self,
        checked: T,
        reason: CheckboxCheckedChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        !self.disabled() && !self.options.read_only && self.change(checked, reason, cx)
    }

    fn change(
        &mut self,
        checked: T,
        reason: CheckboxCheckedChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let previous = self.checked();
        if checked == previous {
            return false;
        }
        let change = CheckedChange {
            previous,
            checked,
            reason,
        };
        if self
            .on_checked_change
            .as_mut()
            .is_some_and(|callback| !callback(change))
        {
            return false;
        }
        if self.options.checked.is_none() {
            self.current = checked;
            cx.notify();
        }
        let input = crate::kernel::Cause::current()
            .source
            .unwrap_or(crate::kernel::ChangeSource::Programmatic);
        cx.emit(CheckedRequest(change, input));
        cx.emit(change);
        true
    }

    fn activate(&mut self, checked: T, input: crate::kernel::ChangeSource, cx: &mut Context<Self>) {
        let cause = crate::kernel::Cause {
            source: Some(input),
            acting_for: None,
        };
        cause.run(|| self.request(checked, CheckboxCheckedChangeReason::Press, cx));
    }

    fn root(
        &mut self,
        id: &'static str,
        role: Role,
        state: Toggled,
        next: fn(T) -> T,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.fieldset_disabled = crate::field::set_disables(&crate::kernel::Scope::current());
        let disabled = self.disabled();
        div()
            .id(id)
            .role(role)
            .aria_label(self.label.clone())
            .aria_toggled(state)
            .when(disabled, |d| d.aria_description("Disabled")
                .a11y_synthetic_children(|tree| tree.parent_node().set_disabled()))
            .when(!disabled, |d| d.track_focus(&self.focus).tab_stop(true))
            .when(!disabled && self.options.read_only, |d| {
                d.aria_description("Read only")
            })
            .when(!disabled && !self.options.read_only, |d| {
                let activate = cx.listener(move |this, _: &(), _, cx| {
                    this.activate(next(this.checked()), crate::kernel::ChangeSource::Virtual, cx);
                });
                d.cursor_pointer()
                    .on_a11y_action(gpui::AccessibleAction::Click, move |_, window, cx| {
                        activate(&(), window, cx);
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if window.default_prevented()
                            || matches!(event, ClickEvent::Keyboard(event) if event.button == KeyboardButton::Enter)
                        {
                            return;
                        }
                        cx.stop_propagation();
                        this.activate(next(this.checked()), crate::kernel::InputEvent::Click(event.clone()).source(), cx);
                    }))
            })
    }
}

/// Checked values that can contribute a form entry.
pub trait CheckedValue {
    /// Reports whether the value is checked.
    fn is_on(&self) -> bool;
}

impl CheckedValue for bool {
    fn is_on(&self) -> bool {
        *self
    }
}

impl CheckedValue for CheckedState {
    fn is_on(&self) -> bool {
        *self == CheckedState::Checked
    }
}

impl<T: 'static> Focusable for Toggle<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AgentCheckbox {
    /// Requests a toggle. A mixed state requests checked.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_checked(self.checked().toggled(), cx)
    }
}

impl AgentSwitch {
    /// Requests a toggle.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_checked(!self.checked(), cx)
    }
}

#[cfg(test)]
impl<T: CheckedValue + Copy + Default + Eq + 'static> crate::forms::FormControl for Toggle<T> {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.form_disabled == disabled {
            return;
        }
        self.set_form_disabled(disabled, cx);
        if disabled {
            crate::text::blur_disabled_control(&self.focus, Self::disabled, cx);
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled() {
            self.focus.focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        if self.disabled() || !self.checked().is_on() {
            return Vec::new();
        }
        vec![crate::forms::FormValue::Text(
            self.options.value.clone().unwrap_or_else(|| "on".into()),
        )]
    }

    fn violations(&self) -> Vec<crate::forms::Violation> {
        if self.is_valid() {
            Vec::new()
        } else {
            vec![crate::forms::Violation::new(
                "valueMissing",
                "Check this box.",
            )]
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        Toggle::reset(self, cx);
    }
}

trait AgentChecked: CheckedValue + Copy + Default + Eq {
    const KIND: &'static str;
    fn to_json(self) -> serde_json::Value;
    fn from_json(value: &serde_json::Value) -> Option<Self>;
    fn toggled(self) -> Self;
}

impl AgentChecked for CheckedState {
    const KIND: &'static str = "checkbox";

    fn to_json(self) -> serde_json::Value {
        match self {
            Self::Indeterminate => "indeterminate".into(),
            _ => self.is_on().into(),
        }
    }

    fn from_json(value: &serde_json::Value) -> Option<Self> {
        match (value.as_bool(), value.as_str()) {
            (Some(true), _) => Some(Self::Checked),
            (Some(false), _) => Some(Self::Unchecked),
            (_, Some("mixed" | "indeterminate")) => Some(Self::Indeterminate),
            _ => None,
        }
    }

    fn toggled(self) -> Self {
        Self::from(self != Self::Checked)
    }
}

impl AgentChecked for bool {
    const KIND: &'static str = "switch";

    fn to_json(self) -> serde_json::Value {
        self.into()
    }

    fn from_json(value: &serde_json::Value) -> Option<Self> {
        value.as_bool()
    }

    fn toggled(self) -> Self {
        !self
    }
}

impl<T: AgentChecked + 'static> crate::agent::Control for Toggle<T> {
    fn name(&self) -> (&str, &str) {
        (T::KIND, &self.label)
    }

    fn observe_requests(
        view: &gpui::Entity<Self>,
        mut notify: impl FnMut(crate::agent::RequestedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Option<gpui::Subscription> {
        use crate::kernel::ChangeReason;
        Some(cx.subscribe(view, move |_, event: &CheckedRequest<T>, cx| {
            let change = event.0;
            let reason = match change.reason {
                CheckboxCheckedChangeReason::Press => ChangeReason::Press,
                CheckboxCheckedChangeReason::Reset => ChangeReason::Reset,
                CheckboxCheckedChangeReason::Restore => ChangeReason::Restore,
                CheckboxCheckedChangeReason::Imperative => ChangeReason::Imperative,
            };
            notify(
                crate::agent::RequestedChange {
                    mode: None,
                    key: "checked",
                    previous: change.previous.to_json(),
                    value: change.checked.to_json(),
                    input: event.1,
                    reason,
                    thumb: None,
                },
                cx,
            );
        }))
    }

    fn inspect(&self) -> crate::agent::State {
        let value = self.checked().to_json();
        let mut state = crate::agent::State {
            value: value.clone(),
            ..Default::default()
        };
        state.properties.insert("checked".into(), value);
        if let Some(value) = self
            .options
            .value
            .as_ref()
            .filter(|value| value.as_ref() != "on")
        {
            state
                .properties
                .insert("value".into(), serde_json::json!(value));
        }
        state
            .properties
            .insert("disabled".into(), self.disabled().into());
        state
            .properties
            .insert("readOnly".into(), self.options.read_only.into());
        if !self.disabled() && !self.options.read_only {
            state.actions = vec!["setChecked", "toggle"];
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.disabled() || self.options.read_only {
            return Err("The control is disabled or read only".into());
        }
        let checked = match (action, args) {
            ("setChecked", [value]) => T::from_json(value).ok_or("Invalid checked state")?,
            ("toggle", []) => self.checked().toggled(),
            _ => return Err("Expected setChecked with one value or toggle".into()),
        };
        if checked == self.checked() || self.set_checked(checked, cx) {
            Ok(())
        } else {
            Err("Checked change was canceled".into())
        }
    }
}

impl Render for AgentCheckbox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toggled = match self.checked() {
            CheckedState::Checked => Toggled::True,
            CheckedState::Unchecked => Toggled::False,
            CheckedState::Indeterminate => Toggled::Mixed,
        };
        self.root(
            "checkbox",
            Role::CheckBox,
            toggled,
            AgentChecked::toggled,
            cx,
        )
        .child(self.label.clone())
    }
}

impl Render for AgentSwitch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.root(
            "switch",
            Role::Switch,
            self.checked().into(),
            |checked| !checked,
            cx,
        )
        .child(self.label.clone())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "checks")))]
mod tests {
    use super::*;

    #[test]
    fn checking_does_not_leave_the_control_mixed() {
        assert_eq!(CheckedState::Indeterminate.toggled(), CheckedState::Checked);
        assert_eq!(CheckedState::Checked.toggled(), CheckedState::Unchecked);
        assert_eq!(CheckedState::Unchecked.toggled(), CheckedState::Checked);
    }

    use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, px};
    use std::{cell::RefCell, rc::Rc};

    fn press_key(cx: &mut VisualTestContext, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
    }

    #[gpui::test]
    fn checkbox_space_checks_mixed_and_enter_does_not_toggle(cx: &mut TestAppContext) {
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            AgentCheckbox::new(
                "Select",
                ToggleOptions {
                    default_checked: Some(CheckedState::Indeterminate),
                    ..Default::default()
                },
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("CheckBox") && tree.contains("Mixed"),
            "{tree}"
        );
        cx.update(|window, cx| checkbox.read(cx).focus_handle(cx).focus(window, cx));
        press_key(cx, "enter");
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckedState::Indeterminate
        );
        press_key(cx, "space");
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckedState::Checked
        );
        press_key(cx, "space");
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckedState::Unchecked
        );
    }

    #[gpui::test]
    fn controlled_switch_requests_and_can_veto(cx: &mut TestAppContext) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let observed = events.clone();
        let options = ToggleOptions {
            checked: Some(false),
            name: Some("notifications".into()),
            ..Default::default()
        };
        let (switch, cx) = cx.add_window_view(|_, cx| {
            AgentSwitch::new("Notifications", options.clone(), cx).on_checked_change(
                move |change| {
                    observed.borrow_mut().push(change);
                    change.checked
                },
            )
        });
        switch.update(cx, |view, cx| {
            assert!(view.toggle(cx));
            assert!(!view.checked());
            assert!(view.form_entry().is_none());
            assert!(!view.reset(cx));
            view.set_options(
                ToggleOptions {
                    checked: Some(true),
                    ..options
                },
                cx,
            );
            assert!(view.checked());
            assert_eq!(view.form_entry().unwrap().1.as_ref(), "on");
            assert!(!view.toggle(cx));
            assert!(view.checked());
        });
        assert_eq!(
            events
                .borrow()
                .iter()
                .map(|event| event.checked)
                .collect::<Vec<_>>(),
            [true, false]
        );
    }

    #[gpui::test]
    fn restore_and_reset_work_while_user_changes_are_blocked(cx: &mut TestAppContext) {
        let options = ToggleOptions {
            read_only: true,
            ..Default::default()
        };
        let (switch, cx) =
            cx.add_window_view(|_, cx| AgentSwitch::new("Notifications", options, cx));
        switch.update(cx, |view, cx| {
            assert!(!view.set_checked(true, cx));
            assert!(view.restore(true, cx));
            view.set_form_disabled(true, cx);
            assert!(!view.toggle(cx));
            assert!(view.reset(cx));
            assert!(!view.checked());
        });
    }

    #[gpui::test]
    fn switch_distinguishes_false_checked_and_default_from_omitted(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let controlled = cx.new(|cx| {
                AgentSwitch::new(
                    "Controlled",
                    ToggleOptions {
                        checked: Some(false),
                        default_checked: Some(true),
                        ..Default::default()
                    },
                    cx,
                )
            });
            controlled.update(cx, |view, cx| {
                assert!(!view.checked());
                assert!(view.set_checked(true, cx));
                assert!(!view.checked());
            });
            let uncontrolled = cx.new(|cx| {
                AgentSwitch::new(
                    "Uncontrolled",
                    ToggleOptions {
                        default_checked: Some(true),
                        ..Default::default()
                    },
                    cx,
                )
            });
            assert!(uncontrolled.read(cx).checked());

            for default_checked in [None, Some(false)] {
                controlled.update(cx, |view, cx| {
                    view.set_options(
                        ToggleOptions {
                            checked: Some(true),
                            default_checked,
                            ..Default::default()
                        },
                        cx,
                    );
                    assert_eq!(view.reset(cx), default_checked.is_some());
                    assert!(view.checked());
                });
            }
        });
    }

    #[gpui::test]
    fn switch_owner_can_write_while_user_actions_are_blocked(cx: &mut TestAppContext) {
        for (disabled, read_only) in [(true, false), (false, true)] {
            let changes = Rc::new(RefCell::new(Vec::new()));
            let recorded = changes.clone();
            let switch = cx.new(|cx| {
                AgentSwitch::new(
                    "Notifications",
                    ToggleOptions {
                        disabled,
                        read_only,
                        ..Default::default()
                    },
                    cx,
                )
                .on_checked_change(move |change| {
                    recorded.borrow_mut().push(change);
                    true
                })
            });
            switch.update(cx, |view, cx| {
                assert!(!view.set_checked(true, cx));
                assert!(!view.toggle(cx));
                assert!(view.write_checked(true, cx));
                assert!(view.checked());
            });
            assert_eq!(
                changes.borrow().as_slice(),
                [CheckedChange {
                    previous: false,
                    checked: true,
                    reason: CheckboxCheckedChangeReason::Imperative,
                }]
            );
        }
    }

    #[gpui::test]
    fn switch_veto_and_form_reset_report_distinct_reasons(cx: &mut TestAppContext) {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (switch, cx) = cx.add_window_view(|_, cx| {
            AgentSwitch::new(
                "Notifications",
                ToggleOptions {
                    default_checked: Some(true),
                    ..Default::default()
                },
                cx,
            )
            .on_checked_change({
                let changes = changes.clone();
                move |change| {
                    changes.borrow_mut().push(change);
                    change.reason != CheckboxCheckedChangeReason::Press
                }
            })
        });
        cx.update(|window, cx| switch.read(cx).focus_handle(cx).focus(window, cx));
        press_key(cx, "space");
        assert!(switch.read_with(cx, |view, _| view.checked()));
        switch.update(cx, |view, cx| {
            assert!(view.set_checked(false, cx));
            assert!(!view.checked());
            assert!(view.reset(cx));
            assert!(view.checked());
        });
        assert_eq!(
            *changes.borrow(),
            [
                CheckedChange {
                    previous: true,
                    checked: false,
                    reason: CheckboxCheckedChangeReason::Press
                },
                CheckedChange {
                    previous: true,
                    checked: false,
                    reason: CheckboxCheckedChangeReason::Imperative
                },
                CheckedChange {
                    previous: false,
                    checked: true,
                    reason: CheckboxCheckedChangeReason::Reset
                },
            ]
        );
    }

    #[gpui::test]
    fn checkbox_pointer_and_space_emit_only_accepted_changes(cx: &mut TestAppContext) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            AgentCheckbox::new("Accept", ToggleOptions::default(), cx)
                .on_checked_change(|change| change.checked != CheckedState::Unchecked)
        });
        cx.update(|_, app| {
            let events = events.clone();
            app.subscribe(
                &checkbox,
                move |_, change: &CheckedChange<CheckedState>, _| {
                    events.borrow_mut().push(*change);
                },
            )
            .detach();
        });
        cx.simulate_accessibility_activation();
        cx.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
        press_key(cx, "space");
        assert_eq!(
            *events.borrow(),
            [CheckedChange {
                previous: CheckedState::Unchecked,
                checked: CheckedState::Checked,
                reason: CheckboxCheckedChangeReason::Press,
            }]
        );
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckedState::Checked
        );
    }

    #[gpui::test]
    fn checkbox_controlled_request_and_current_reset_default(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            let requests = requests.clone();
            AgentCheckbox::new(
                "Terms",
                ToggleOptions {
                    checked: Some(CheckedState::Unchecked),
                    ..Default::default()
                },
                cx,
            )
            .on_checked_change(move |change| {
                requests.borrow_mut().push(change);
                true
            })
        });
        checkbox.update(cx, |view, cx| {
            assert!(view.toggle(cx));
            assert_eq!(view.checked(), CheckedState::Unchecked);
            view.set_options(
                ToggleOptions {
                    checked: Some(CheckedState::Checked),
                    ..Default::default()
                },
                cx,
            );
            assert_eq!(view.checked(), CheckedState::Checked);
            view.set_options(
                ToggleOptions {
                    default_checked: Some(CheckedState::Unchecked),
                    required: true,
                    name: Some("terms".into()),
                    value: Some("yes".into()),
                    ..Default::default()
                },
                cx,
            );
            assert!(view.reset(cx));
            assert_eq!(view.checked(), CheckedState::Unchecked);
            assert!(!view.is_valid());
            assert!(view.form_entry().is_none());
            view.set_options(
                ToggleOptions {
                    default_checked: Some(CheckedState::Checked),
                    ..view.options.clone()
                },
                cx,
            );
            assert!(view.reset(cx));
            assert!(view.is_valid());
            let (name, value) = view.form_entry().unwrap();
            assert_eq!((name.as_ref(), value.as_ref()), ("terms", "yes"));
        });
        assert_eq!(requests.borrow()[0].checked, CheckedState::Checked);
        assert_eq!(
            requests.borrow()[0].reason,
            CheckboxCheckedChangeReason::Imperative
        );
    }

    #[gpui::test]
    fn checkbox_imperative_toggle_reports_both_mixed_transitions(cx: &mut TestAppContext) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let checkbox = cx.new(|cx| {
            let events = events.clone();
            AgentCheckbox::new(
                "Terms",
                ToggleOptions {
                    default_checked: Some(CheckedState::Indeterminate),
                    ..Default::default()
                },
                cx,
            )
            .on_checked_change(move |change| {
                events.borrow_mut().push((change.checked, change.reason));
                true
            })
        });
        checkbox.update(cx, |view, cx| {
            assert!(view.toggle(cx));
            assert_eq!(view.checked(), CheckedState::Checked);
            assert!(view.toggle(cx));
            assert_eq!(view.checked(), CheckedState::Unchecked);
        });
        assert_eq!(
            *events.borrow(),
            [
                (
                    CheckedState::Checked,
                    CheckboxCheckedChangeReason::Imperative
                ),
                (
                    CheckedState::Unchecked,
                    CheckboxCheckedChangeReason::Imperative
                ),
            ]
        );
    }

    #[gpui::test]
    fn checkbox_remembers_synced_default_after_options_omit_it(cx: &mut TestAppContext) {
        let options = ToggleOptions {
            checked: Some(CheckedState::Checked),
            default_checked: Some(CheckedState::Unchecked),
            ..Default::default()
        };
        let checkbox = cx.new(|cx| AgentCheckbox::new("Terms", options.clone(), cx));
        checkbox.update(cx, |view, cx| {
            view.set_options(options, cx);
            view.set_options(ToggleOptions::default(), cx);
            assert!(view.reset(cx));
            assert_eq!(view.checked(), CheckedState::Unchecked);
        });
    }

    #[gpui::test]
    fn disabled_and_read_only_checkbox_reject_activation(cx: &mut TestAppContext) {
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            AgentCheckbox::new(
                "Accept",
                ToggleOptions {
                    read_only: true,
                    ..Default::default()
                },
                cx,
            )
            .on_checked_change(|_| panic!("blocked activation reached the callback"))
        });
        cx.update(|window, app| checkbox.read(app).focus_handle(app).focus(window, app));
        press_key(cx, "space");
        cx.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
        checkbox.update(cx, |view, cx| {
            assert!(!view.toggle(cx));
            assert_eq!(view.checked(), CheckedState::Unchecked);
            view.set_options(
                ToggleOptions {
                    disabled: true,
                    ..Default::default()
                },
                cx,
            );
            assert!(!view.toggle(cx));
        });
        cx.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckedState::Unchecked
        );
    }

    #[gpui::test]
    fn switch_reports_toggled_accessibility_state_after_space(cx: &mut TestAppContext) {
        let (switch, cx) =
            cx.add_window_view(|_, cx| AgentSwitch::new("Wi-Fi", ToggleOptions::default(), cx));
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("Switch") && tree.contains("Wi-Fi") && tree.contains("False"),
            "{tree}"
        );
        cx.update(|window, app| switch.read(app).focus_handle(app).focus(window, app));
        press_key(cx, "enter");
        assert!(!switch.read_with(cx, |view, _| view.checked()));
        press_key(cx, "space");
        assert!(switch.read_with(cx, |view, _| view.checked()));
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Switch") && tree.contains("True"), "{tree}");
        press_key(cx, "space");
        assert!(!switch.read_with(cx, |view, _| view.checked()));
    }

    #[gpui::test]
    fn read_only_switch_keeps_focus_and_state(cx: &mut TestAppContext) {
        let (switch, cx) = cx.add_window_view(|_, cx| {
            AgentSwitch::new(
                "Wi-Fi",
                ToggleOptions {
                    read_only: true,
                    default_checked: Some(true),
                    ..Default::default()
                },
                cx,
            )
        });
        cx.update(|window, app| switch.read(app).focus_handle(app).focus(window, app));
        press_key(cx, "space");
        cx.update(|window, app| {
            assert!(switch.read(app).focus_handle(app).is_focused(window));
            assert!(switch.read(app).checked());
        });
    }

    #[gpui::test]
    fn form_and_agent_share_checked_state_and_constraints(cx: &mut gpui::TestAppContext) {
        use crate::{
            agent::Control,
            forms::{FormControl, FormValue},
        };

        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            AgentCheckbox::new(
                "Accept",
                ToggleOptions {
                    required: true,
                    value: Some("yes".into()),
                    ..Default::default()
                },
                cx,
            )
            .on_checked_change(|change| change.checked != CheckedState::Indeterminate)
        });
        checkbox.update(cx, |checkbox, cx| {
            assert_eq!(checkbox.violations()[0].code.as_ref(), "valueMissing");
            assert!(checkbox.apply("setChecked", &["mixed".into()], cx).is_err());
            checkbox.apply("toggle", &[], cx).unwrap();
            assert_eq!(checkbox.form_values(), vec![FormValue::Text("yes".into())]);
            FormControl::reset(checkbox, cx);
            assert!(checkbox.form_values().is_empty());
            checkbox.set_field_disabled(true, cx);
            let mut options = checkbox.options.clone();
            options.disabled = true;
            options.checked = Some(CheckedState::Checked);
            checkbox.set_options(options, cx);
            checkbox.set_field_disabled(false, cx);
            assert_eq!(checkbox.checked(), CheckedState::Checked);
            assert!(checkbox.form_values().is_empty());
            let mut options = checkbox.options.clone();
            options.disabled = false;
            checkbox.set_field_disabled(true, cx);
            checkbox.set_options(options, cx);
            assert!(checkbox.violations().is_empty());
            assert!(checkbox.inspect().actions.is_empty());
            assert!(checkbox.apply("toggle", &[], cx).is_err());
            checkbox.set_field_disabled(false, cx);
            assert_eq!(checkbox.form_values(), vec![FormValue::Text("yes".into())]);
        });
    }
}
