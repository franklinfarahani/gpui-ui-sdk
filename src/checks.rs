//! Stateful checkbox, switch, and progress views.

pub use crate::controls::CheckState;
use crate::number::{NumberFormatOptions, NumberStyle};
use gpui::{
    App, ClickEvent, Context, Div, EventEmitter, FocusHandle, Focusable, KeyboardButton, Render,
    Role, SharedString, Stateful, Toggled, Window, div, prelude::*, px, relative, rgb,
};

/// A three-state checkbox. Pressing a mixed checkbox checks it.
pub type Checkbox = Toggle<CheckState>;

/// A binary on/off switch.
pub type Switch = Toggle<bool>;

/// Why a checkbox or switch requested a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckedChangeReason {
    /// Pointer, Space key, or assistive technology activation.
    Press,
    /// A caller requested a new value.
    Imperative,
    /// The owning form reset.
    Reset,
    /// The owning form restored a saved value.
    Restore,
}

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
    pub reason: CheckedChangeReason,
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

/// Shared state and controller API for a [Checkbox] or [Switch].
pub struct Toggle<T> {
    label: SharedString,
    focus: FocusHandle,
    options: ToggleOptions<T>,
    current: T,
    initial: T,
    form_disabled: bool,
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
        self.options.disabled || self.form_disabled
    }

    /// Requests a value as a user would and reports whether it was accepted.
    pub fn set_checked(&mut self, checked: T, cx: &mut Context<Self>) -> bool {
        self.request(checked, CheckedChangeReason::Imperative, cx)
    }

    /// Requests an explicit assignment, including on a disabled or read-only control.
    pub fn write_checked(&mut self, checked: T, cx: &mut Context<Self>) -> bool {
        self.change(checked, CheckedChangeReason::Imperative, cx)
    }

    /// Requests a reset even if the control is disabled or read-only.
    /// A controlled value with no explicit default stays governed by its owner.
    pub fn reset(&mut self, cx: &mut Context<Self>) -> bool {
        if self.options.checked.is_some() && self.options.default_checked.is_none() {
            return false;
        }
        self.change(
            self.options.default_checked.unwrap_or(self.initial),
            CheckedChangeReason::Reset,
            cx,
        )
    }

    /// Requests restoration of a saved value, including on a disabled or read-only control.
    pub fn restore(&mut self, checked: T, cx: &mut Context<Self>) -> bool {
        self.change(checked, CheckedChangeReason::Restore, cx)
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

    fn request(&mut self, checked: T, reason: CheckedChangeReason, cx: &mut Context<Self>) -> bool {
        !self.disabled() && !self.options.read_only && self.change(checked, reason, cx)
    }

    fn change(&mut self, checked: T, reason: CheckedChangeReason, cx: &mut Context<Self>) -> bool {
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
        cause.run(|| self.request(checked, CheckedChangeReason::Press, cx));
    }

    fn root(
        &self,
        id: &'static str,
        role: Role,
        state: Toggled,
        next: fn(T) -> T,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = crate::theme::Palette::get(cx);
        let disabled = self.disabled();
        div()
            .id(id)
            .role(role)
            .aria_label(self.label.clone())
            .aria_toggled(state)
            .flex()
            .items_center()
            .gap_2()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(rgb(palette.accent)))
            .when(disabled, |d| d.opacity(0.5).aria_description("Disabled"))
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
                        this.activate(next(this.checked()), crate::styled_select::click_source(event), cx);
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

impl CheckedValue for CheckState {
    fn is_on(&self) -> bool {
        *self == CheckState::Checked
    }
}

impl<T: 'static> Focusable for Toggle<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Checkbox {
    /// Requests a toggle. A mixed state requests checked.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_checked(self.checked().toggled(), cx)
    }
}

impl Switch {
    /// Requests a toggle.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_checked(!self.checked(), cx)
    }
}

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

impl AgentChecked for CheckState {
    const KIND: &'static str = "checkbox";

    fn to_json(self) -> serde_json::Value {
        match self {
            Self::Mixed => "indeterminate".into(),
            _ => self.is_on().into(),
        }
    }

    fn from_json(value: &serde_json::Value) -> Option<Self> {
        match (value.as_bool(), value.as_str()) {
            (Some(true), _) => Some(Self::Checked),
            (Some(false), _) => Some(Self::Unchecked),
            (_, Some("mixed" | "indeterminate")) => Some(Self::Mixed),
            _ => None,
        }
    }

    fn toggled(self) -> Self {
        CheckState::toggled(self)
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
                CheckedChangeReason::Press => ChangeReason::Press,
                CheckedChangeReason::Reset => ChangeReason::Reset,
                CheckedChangeReason::Restore => ChangeReason::Restore,
                CheckedChangeReason::Imperative => ChangeReason::Imperative,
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

impl Render for Checkbox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let checked = self.checked();
        let (toggled, symbol) = match checked {
            CheckState::Checked => (Toggled::True, "✓"),
            CheckState::Unchecked => (Toggled::False, ""),
            CheckState::Mixed => (Toggled::Mixed, "−"),
        };
        self.root("checkbox", Role::CheckBox, toggled, CheckState::toggled, cx)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(17.))
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .text_color(rgb(palette.on_accent))
                    .when(checked != CheckState::Unchecked, |d| {
                        d.bg(rgb(palette.accent))
                    })
                    .child(symbol),
            )
            .child(self.label.clone())
    }
}

impl Render for Switch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let checked = self.checked();
        self.root(
            "switch",
            Role::Switch,
            checked.into(),
            |checked| !checked,
            cx,
        )
        .justify_between()
        .child(self.label.clone())
        .child(
            div()
                .flex()
                .items_center()
                .w(px(36.))
                .h(px(21.))
                .p(px(3.))
                .rounded_full()
                .bg(rgb(if checked {
                    palette.accent
                } else {
                    palette.muted
                }))
                .when(checked, |d| d.justify_end())
                .child(
                    div()
                        .size(px(15.))
                        .rounded_full()
                        .bg(rgb(palette.on_accent)),
                ),
        )
    }
}

/// The current phase of a progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressStatus {
    /// The task has no known reading.
    Indeterminate,
    /// The reading is below the upper bound.
    Progressing,
    /// The reading has reached or exceeded the upper bound.
    Complete,
}

/// The progress reading and its clamped position in the configured range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressState {
    /// The reading in domain units, absent when indeterminate.
    pub value: Option<f64>,
    /// The position from zero to one hundred, absent when indeterminate.
    pub percent: Option<f64>,
    /// The current progress phase.
    pub status: ProgressStatus,
}

/// Context available to a custom accessible value label.
#[derive(Clone, Debug)]
pub struct ProgressLabelDetails {
    /// The visible value text.
    pub formatted: SharedString,
    /// The clamped percentage, absent when indeterminate.
    pub percent: Option<f64>,
    /// The lower bound.
    pub min: f64,
    /// The upper bound.
    pub max: f64,
}

enum ProgressFormatter {
    Number(NumberFormatOptions),
    Custom(Box<dyn Fn(f64) -> SharedString>),
}

impl std::fmt::Debug for ProgressFormatter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(format) => f.debug_tuple("Number").field(format).finish(),
            Self::Custom(_) => f.write_str("Custom(..)"),
        }
    }
}
type ProgressValueLabel = Box<dyn Fn(Option<f64>, ProgressLabelDetails) -> Option<SharedString>>;

/// A read-only progress view with a visible and accessible label.
pub struct Progress {
    label: SharedString,
    value: Option<f64>,
    min: f64,
    max: f64,
    format: ProgressFormatter,
    value_label: Option<ProgressValueLabel>,
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("label", &self.label)
            .field("value", &self.value)
            .field("min", &self.min)
            .field("max", &self.max)
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}

impl Progress {
    /// Creates a bar on the default 0–100 range. Use None for indeterminate progress.
    pub fn new(label: impl Into<SharedString>, value: Option<f64>) -> Self {
        Self {
            label: label.into(),
            value: value.map(|n| finite_or(n, 0.)),
            min: 0.,
            max: 100.,
            format: ProgressFormatter::Number(NumberFormatOptions {
                style: NumberStyle::Percent,
                ..NumberFormatOptions::default()
            }),
            value_label: None,
        }
    }

    /// Configures the range. Nonfinite bounds default to 0 and 100, and max cannot fall below min.
    #[must_use]
    pub fn with_range(mut self, min: f64, max: f64) -> Self {
        self.min = finite_or(min, 0.);
        self.max = finite_or(max, 100.).max(self.min);
        self
    }

    /// Formats the visible determinate reading. The default is the rounded percentage.
    #[must_use]
    pub fn with_format(mut self, format: impl Fn(f64) -> SharedString + 'static) -> Self {
        self.format = ProgressFormatter::Custom(Box::new(format));
        self
    }

    /// Formats progress with a locale and number style. Percent style uses
    /// the share of the range. Other styles use the raw reading.
    #[must_use]
    pub fn with_number_format(mut self, format: NumberFormatOptions) -> Self {
        self.format = ProgressFormatter::Number(format);
        self
    }

    /// Overrides the accessible value text, including for an indeterminate reading.
    #[must_use]
    pub fn with_value_label(
        mut self,
        label: impl Fn(Option<f64>, ProgressLabelDetails) -> Option<SharedString> + 'static,
    ) -> Self {
        self.value_label = Some(Box::new(label));
        self
    }

    /// Updates the task's reading without snapping to a step.
    pub fn set_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        let value = value.map(|n| finite_or(n, 0.));
        if self.value != value {
            self.value = value;
            cx.notify();
        }
    }

    /// Updates both bounds and recomputes the reading's position.
    pub fn set_range(&mut self, min: f64, max: f64, cx: &mut Context<Self>) {
        self.min = finite_or(min, 0.);
        self.max = finite_or(max, 100.).max(self.min);
        cx.notify();
    }

    /// Updates the visible and accessible label.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.label = label.into();
        cx.notify();
    }

    /// Returns the raw reading, clamped percentage, and phase.
    #[must_use]
    pub fn state(&self) -> ProgressState {
        let percent = self.value.map(|value| {
            if value >= self.max {
                100.
            } else if value <= self.min {
                0.
            } else if (self.max - self.min).is_finite() {
                (value - self.min) / (self.max - self.min) * 100.
            } else {
                (value / 2. - self.min / 2.) / (self.max / 2. - self.min / 2.) * 100.
            }
        });
        let status = match self.value {
            None => ProgressStatus::Indeterminate,
            Some(value) if value >= self.max => ProgressStatus::Complete,
            Some(_) => ProgressStatus::Progressing,
        };
        ProgressState {
            value: self.value,
            percent,
            status,
        }
    }

    /// Returns the formatted visible reading. It is empty while indeterminate.
    #[must_use]
    pub fn value_text(&self) -> SharedString {
        let state = self.state();
        let Some(value) = state.value else {
            return SharedString::default();
        };
        match &self.format {
            ProgressFormatter::Custom(format) => format(value),
            ProgressFormatter::Number(format) => {
                let reading = if format.style == NumberStyle::Percent {
                    state.percent.map(|percent| percent / 100.)
                } else {
                    Some(value)
                };
                format.format(reading).into()
            }
        }
    }
}

fn finite_or(number: f64, fallback: f64) -> f64 {
    if number.is_finite() { number } else { fallback }
}

impl crate::agent::Control for Progress {
    fn name(&self) -> (&str, &str) {
        ("progress", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        crate::agent::State {
            value: serde_json::json!(self.value),
            properties: [
                ("min".into(), serde_json::json!(self.min)),
                ("max".into(), serde_json::json!(self.max)),
            ]
            .into(),
            ..Default::default()
        }
    }

    fn apply(
        &mut self,
        _: &str,
        _: &[serde_json::Value],
        _: &mut Context<Self>,
    ) -> Result<(), String> {
        Err("Progress is a reading".into())
    }
}

impl Render for Progress {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let state = self.state();
        let formatted = self.value_text();
        let value_text = match &self.value_label {
            Some(label) => label(
                state.value,
                ProgressLabelDetails {
                    formatted: formatted.clone(),
                    percent: state.percent,
                    min: self.min,
                    max: self.max,
                },
            ),
            None => (!formatted.is_empty()).then(|| formatted.clone()),
        };
        let indicator = div().h_full().rounded_full().bg(rgb(palette.accent));
        let track = div()
            .w_full()
            .h(px(6.))
            .bg(rgb(palette.track))
            .rounded_full()
            .overflow_hidden()
            .child(match state.percent {
                Some(percent) => indicator
                    .w(relative((percent / 100.) as f32))
                    .into_any_element(),
                None => indicator
                    .w(relative(0.3))
                    .ml(relative(0.35))
                    .into_any_element(),
            });
        div()
            .id("progress")
            .role(Role::ProgressIndicator)
            .aria_label(self.label.clone())
            .aria_min_numeric_value(self.min)
            .aria_max_numeric_value(self.max)
            .when_some(state.value, |d, value| {
                d.aria_numeric_value(value.clamp(self.min, self.max))
            })
            .when_some(value_text, |d, text| d.aria_value(text))
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(self.label.clone())
                    .child(formatted),
            )
            .child(track)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "checks")))]
mod tests {
    use super::*;
    use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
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
            Checkbox::new(
                "Select",
                ToggleOptions {
                    default_checked: Some(CheckState::Mixed),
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
            CheckState::Mixed
        );
        press_key(cx, "space");
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckState::Checked
        );
        press_key(cx, "space");
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckState::Unchecked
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
            Switch::new("Notifications", options.clone(), cx).on_checked_change(move |change| {
                observed.borrow_mut().push(change);
                change.checked
            })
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
        let (switch, cx) = cx.add_window_view(|_, cx| Switch::new("Notifications", options, cx));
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
    fn switch_veto_and_form_reset_report_distinct_reasons(cx: &mut TestAppContext) {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (switch, cx) = cx.add_window_view(|_, cx| {
            Switch::new(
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
                    change.reason != CheckedChangeReason::Press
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
                    reason: CheckedChangeReason::Press
                },
                CheckedChange {
                    previous: true,
                    checked: false,
                    reason: CheckedChangeReason::Imperative
                },
                CheckedChange {
                    previous: false,
                    checked: true,
                    reason: CheckedChangeReason::Reset
                },
            ]
        );
    }

    #[gpui::test]
    fn progress_exposes_indeterminate_and_clamped_readings(cx: &mut TestAppContext) {
        let (progress, cx) = cx.add_window_view(|_, _| {
            Progress::new("Upload", None)
                .with_range(20., 60.)
                .with_value_label(|value, details| {
                    Some(value.map_or_else(|| "Waiting".into(), |_| details.formatted))
                })
        });
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("ProgressIndicator") && tree.contains("Waiting"),
            "{tree}"
        );
        assert!(
            !tree.lines().any(|line| line.contains("\"numeric_value\"")),
            "{tree}"
        );
        progress.update(cx, |view, cx| {
            assert_eq!(view.state().status, ProgressStatus::Indeterminate);
            view.set_value(Some(40.), cx);
            assert_eq!(view.state().status, ProgressStatus::Progressing);
            assert_eq!(view.state().percent, Some(50.));
            assert_eq!(view.value_text().as_ref(), "50%");
            view.set_value(Some(80.), cx);
            assert_eq!(
                view.state(),
                ProgressState {
                    value: Some(80.),
                    percent: Some(100.),
                    status: ProgressStatus::Complete
                }
            );
        });
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(tree.contains(r#""numeric_value":60.0"#), "{tree}");
        assert!(tree.contains("100%"), "{tree}");
    }

    #[gpui::test]
    fn checkbox_pointer_and_space_emit_only_accepted_changes(cx: &mut TestAppContext) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            Checkbox::new("Accept", ToggleOptions::default(), cx)
                .on_checked_change(|change| change.checked != CheckState::Unchecked)
        });
        cx.update(|_, app| {
            let events = events.clone();
            app.subscribe(
                &checkbox,
                move |_, change: &CheckedChange<CheckState>, _| {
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
                previous: CheckState::Unchecked,
                checked: CheckState::Checked,
                reason: CheckedChangeReason::Press,
            }]
        );
        assert_eq!(
            checkbox.read_with(cx, |view, _| view.checked()),
            CheckState::Checked
        );
    }

    #[gpui::test]
    fn checkbox_controlled_request_and_current_reset_default(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            let requests = requests.clone();
            Checkbox::new(
                "Terms",
                ToggleOptions {
                    checked: Some(CheckState::Unchecked),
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
            assert_eq!(view.checked(), CheckState::Unchecked);
            view.set_options(
                ToggleOptions {
                    checked: Some(CheckState::Checked),
                    ..Default::default()
                },
                cx,
            );
            assert_eq!(view.checked(), CheckState::Checked);
            view.set_options(
                ToggleOptions {
                    default_checked: Some(CheckState::Unchecked),
                    required: true,
                    name: Some("terms".into()),
                    value: Some("yes".into()),
                    ..Default::default()
                },
                cx,
            );
            assert!(view.reset(cx));
            assert_eq!(view.checked(), CheckState::Unchecked);
            assert!(!view.is_valid());
            assert!(view.form_entry().is_none());
            view.set_options(
                ToggleOptions {
                    default_checked: Some(CheckState::Checked),
                    ..view.options.clone()
                },
                cx,
            );
            assert!(view.reset(cx));
            assert!(view.is_valid());
            let (name, value) = view.form_entry().unwrap();
            assert_eq!((name.as_ref(), value.as_ref()), ("terms", "yes"));
        });
        assert_eq!(requests.borrow()[0].checked, CheckState::Checked);
        assert_eq!(requests.borrow()[0].reason, CheckedChangeReason::Imperative);
    }

    #[gpui::test]
    fn checkbox_imperative_toggle_reports_both_mixed_transitions(cx: &mut TestAppContext) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let checkbox = cx.new(|cx| {
            let events = events.clone();
            Checkbox::new(
                "Terms",
                ToggleOptions {
                    default_checked: Some(CheckState::Mixed),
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
            assert_eq!(view.checked(), CheckState::Checked);
            assert!(view.toggle(cx));
            assert_eq!(view.checked(), CheckState::Unchecked);
        });
        assert_eq!(
            *events.borrow(),
            [
                (CheckState::Checked, CheckedChangeReason::Imperative),
                (CheckState::Unchecked, CheckedChangeReason::Imperative),
            ]
        );
    }

    #[gpui::test]
    fn checkbox_remembers_synced_default_after_options_omit_it(cx: &mut TestAppContext) {
        let options = ToggleOptions {
            checked: Some(CheckState::Checked),
            default_checked: Some(CheckState::Unchecked),
            ..Default::default()
        };
        let checkbox = cx.new(|cx| Checkbox::new("Terms", options.clone(), cx));
        checkbox.update(cx, |view, cx| {
            view.set_options(options, cx);
            view.set_options(ToggleOptions::default(), cx);
            assert!(view.reset(cx));
            assert_eq!(view.checked(), CheckState::Unchecked);
        });
    }

    #[gpui::test]
    fn disabled_and_read_only_checkbox_reject_activation(cx: &mut TestAppContext) {
        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            Checkbox::new(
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
            assert_eq!(view.checked(), CheckState::Unchecked);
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
            CheckState::Unchecked
        );
    }

    #[gpui::test]
    fn switch_reports_toggled_accessibility_state_after_space(cx: &mut TestAppContext) {
        let (switch, cx) =
            cx.add_window_view(|_, cx| Switch::new("Wi-Fi", ToggleOptions::default(), cx));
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
            Switch::new(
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

    #[test]
    fn progress_formats_bounds_locale_units_and_callbacks() {
        for (value, min, max, expected) in [
            (30., 0., 60., 50.),
            (-5., 0., 100., 0.),
            (150., 0., 100., 100.),
            (5., 5., 5., 100.),
        ] {
            let progress = Progress::new("Upload", Some(value)).with_range(min, max);
            assert_eq!(progress.state().percent, Some(expected));
        }
        let progress = Progress::new("Upload", Some(10.)).with_range(10., 5.);
        assert_eq!((progress.min, progress.max), (10., 10.));
        let progress = Progress::new("Upload", Some(0.5))
            .with_range(0., 1.)
            .with_number_format(NumberFormatOptions {
                style: NumberStyle::Percent,
                ..NumberFormatOptions::new("de-DE")
            });
        let text = progress.value_text();
        let whitespace = text.strip_prefix("50").unwrap().strip_suffix('%').unwrap();
        assert_eq!(whitespace.chars().count(), 1);
        assert!(whitespace.chars().all(char::is_whitespace));
        let progress = Progress::new("Upload", Some(128.))
            .with_range(0., 512.)
            .with_number_format(NumberFormatOptions {
                style: NumberStyle::Unit("gigabyte".into()),
                ..NumberFormatOptions::default()
            });
        assert_eq!(progress.value_text().as_ref(), "128 GB");
        let progress =
            Progress::new("Upload", Some(3.)).with_format(|value| format!("{value} of 12").into());
        assert_eq!(progress.value_text().as_ref(), "3 of 12");
    }

    #[gpui::test]
    fn progress_reads_its_range_and_value(cx: &mut TestAppContext) {
        let (progress, cx) = cx.add_window_view(|_, _| Progress::new("Upload", Some(40.)));
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        for expected in [
            "ProgressIndicator",
            r#""min_numeric_value":0.0"#,
            r#""max_numeric_value":100.0"#,
            r#""numeric_value":40.0"#,
            r#""value":"40%""#,
        ] {
            assert!(tree.contains(expected), "{tree}");
        }
        progress.update(cx, |view, cx| {
            assert_eq!(view.state().percent, Some(40.));
            assert_eq!(view.state().status, ProgressStatus::Progressing);
            view.set_value(Some(100.), cx);
            assert_eq!(view.state().status, ProgressStatus::Complete);
        });
    }

    #[gpui::test]
    fn progress_exposes_value_label_once_and_omits_unknown_value(cx: &mut TestAppContext) {
        let (progress, cx) = cx.add_window_view(|_, _| Progress::new("Unknown upload", None));
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Unknown upload"), "{tree}");
        assert!(!tree.contains(r#""numeric_value""#), "{tree}");
        assert!(!tree.contains(r#""value""#), "{tree}");
        progress.update(cx, |view, cx| {
            *view = Progress::new("Upload", Some(3.))
                .with_range(0., 12.)
                .with_value_label(|value, details| {
                    Some(format!("{} of 12 files ({})", value.unwrap(), details.formatted).into())
                });
            cx.notify();
        });
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert_eq!(tree.matches("25%").count(), 1, "{tree}");
        assert!(tree.contains("3 of 12 files (25%)"), "{tree}");
    }

    #[gpui::test]
    fn agent_progress_snapshot_and_expect_use_the_reading(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};
        use serde_json::json;

        let progress = cx.new(|_| Progress::new("Upload", Some(2.)).with_range(0., 4.));
        let agent = cx.new(|_| Agent::new(0));
        agent.update(cx, |agent, cx| {
            let target = agent.track(&progress, Access::Interactive, cx);
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot[0].label, "Upload");
            assert_eq!(snapshot[0].state.value, json!(2.));
            assert_eq!(snapshot[0].state.properties["max"], json!(4.));
            assert!(snapshot[0].state.actions.is_empty());
            let mut step = Step {
                target,
                action: "expect".into(),
                args: vec![json!(2.)],
            };
            assert!(agent.act(&[step.clone()], cx).is_ok());
            step.args = vec![json!(3.)];
            assert!(agent.act(&[step], cx).is_err());
        });
    }

    #[gpui::test]
    fn form_and_agent_share_checked_state_and_constraints(cx: &mut gpui::TestAppContext) {
        use crate::{
            agent::Control,
            forms::{FormControl, FormValue},
        };

        let (checkbox, cx) = cx.add_window_view(|_, cx| {
            Checkbox::new(
                "Accept",
                ToggleOptions {
                    required: true,
                    value: Some("yes".into()),
                    ..Default::default()
                },
                cx,
            )
            .on_checked_change(|change| change.checked != CheckState::Mixed)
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
            options.checked = Some(CheckState::Checked);
            checkbox.set_options(options, cx);
            checkbox.set_field_disabled(false, cx);
            assert_eq!(checkbox.checked(), CheckState::Checked);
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
