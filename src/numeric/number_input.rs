use std::{rc::Rc, time::Duration};

use gpui::{
    App, Context, CursorStyle, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    HitboxBehavior, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollDelta, ScrollEvent, SharedString,
    Subscription, Task, TouchDragEvent, TouchPhase, Window,
    accesskit::{Action, ActionData, Role},
    canvas, div,
    prelude::*,
    rgb,
};

use serde_json::{Value, json};

use super::number_key;
use crate::number::{NumberFormatOptions, NumberStyle};
use crate::{
    agent::{Control, State},
    forms::{FormControl, FormValue, Violation},
    motion::{BindRepeatOptions, HoldInput, PressBinding, bind_repeat},
    number::{NumberKey, StepRange},
    text::{TextChanged, TextInput},
};

/// Configuration for a numeric editor.
#[derive(Clone, Debug, Default)]
pub struct NumberInputOptions {
    /// Inclusive minimum and grid origin. With no minimum the grid starts at zero.
    pub min: Option<f64>,
    /// Inclusive maximum.
    pub max: Option<f64>,
    /// Normal step. Defaults to one displayed unit.
    pub step: Option<f64>,
    /// Page and Shift step. Defaults to ten normal steps.
    pub large_step: Option<f64>,
    /// Alt step. Defaults to a tenth of the normal step.
    pub small_step: Option<f64>,
    /// Format used to display and parse text.
    pub format: NumberFormatOptions,
    /// Permit wheel stepping when the editor has focus.
    pub wheel: bool,
    /// Disable the increment button independently of the editor.
    pub increment_disabled: bool,
    /// Disable the decrement button independently of the editor.
    pub decrement_disabled: bool,
    /// Block interaction.
    pub disabled: bool,
    /// Keep the field focusable while preventing edits.
    pub read_only: bool,
}

/// Availability and range state of an increment or decrement button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberButtonState {
    /// The button cannot step because of a lock, a button setting or the current bound.
    pub disabled: bool,
    /// The current value has reached the last normal step in this direction.
    pub at_bound: bool,
}

/// Current value after a live edit, step, or controller update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberInputChanged(pub Option<f64>);

/// Final value when an editing or stepping interaction completes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberInputCommitted(pub Option<f64>);

/// The action that produced a number-input update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberInputReason {
    /// A complete number or empty value was typed.
    InputChange,
    /// Committing text snapped or clamped the value.
    InputCommit,
    /// A step came from the editor keyboard.
    StepKey,
    /// The focused field handled a wheel gesture.
    Wheel,
    /// The increment button stepped the value.
    IncrementPress,
    /// The decrement button stepped the value.
    DecrementPress,
    /// The pointer moved in the scrub area.
    Scrub,
    /// An accessibility action changed the spin button directly.
    Accessibility,
    /// A controller wrote or stepped the value.
    Imperative,
    /// The form was reset.
    Reset,
    /// A saved value was restored.
    Restore,
}

/// A change or commit with the action that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberInputUpdate {
    /// The new numeric value.
    pub value: Option<f64>,
    /// The action behind the update.
    pub reason: NumberInputReason,
    /// True when the interaction has finished.
    pub committed: bool,
}

/// Direction in which a number input's scrub handle increases its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberScrubOrientation {
    /// Drag right to increase.
    #[default]
    Horizontal,
    /// Drag up to increase.
    Vertical,
}

#[derive(Debug)]
struct Scrub {
    touch: bool,
    origin: Point<Pixels>,
    last: Point<Pixels>,
    distance: f32,
    dragged: bool,
}

type ChangeFilter = Box<dyn Fn(&NumberInputUpdate) -> bool>;

/// Numeric text editor with native keyboard, step buttons, and accessibility actions.
pub struct NumberInput {
    label: SharedString,
    options: NumberInputOptions,
    field_disabled: bool,
    format: NumberFormatOptions,
    step: f64,
    small_step: f64,
    large_step: f64,
    editor: Entity<TextInput>,
    focus: FocusHandle,
    value: Option<f64>,
    initial: Option<f64>,
    baseline: Option<f64>,
    pending: Option<NumberInputUpdate>,
    controlled: bool,
    change_filter: Option<ChangeFilter>,
    scrub_area: Option<(NumberScrubOrientation, f32)>,
    scrub: Option<Scrub>,
    buttons: [Entity<PressBinding>; 2],
    pressing: bool,
    displayed: String,
    edited: bool,
    stepping_key: Option<String>,
    wheel_commit: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl std::fmt::Debug for NumberInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NumberInput")
            .field("label", &self.label)
            .field("options", &self.options)
            .field("field_disabled", &self.field_disabled)
            .field("format", &self.format)
            .field("step", &self.step)
            .field("small_step", &self.small_step)
            .field("large_step", &self.large_step)
            .field("editor", &self.editor)
            .field("focus", &self.focus)
            .field("value", &self.value)
            .field("initial", &self.initial)
            .field("baseline", &self.baseline)
            .field("pending", &self.pending)
            .field("controlled", &self.controlled)
            .field("scrub_area", &self.scrub_area)
            .field("scrub", &self.scrub)
            .field("buttons", &self.buttons)
            .field("pressing", &self.pressing)
            .field("displayed", &self.displayed)
            .field("edited", &self.edited)
            .field("stepping_key", &self.stepping_key)
            .field("wheel_commit", &self.wheel_commit)
            .field("_subscriptions", &self._subscriptions)
            .finish_non_exhaustive()
    }
}

impl NumberInput {
    /// Builds an editor. Invalid bounds are ignored.
    pub fn new(
        label: impl Into<SharedString>,
        value: Option<f64>,
        mut options: NumberInputOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        options.min = options.min.filter(|n| n.is_finite());
        options.max = options
            .max
            .filter(|n| n.is_finite() && options.min.is_none_or(|min| *n >= min));
        let default_step = if options.format.style == NumberStyle::Percent {
            let precision = options
                .format
                .maximum_fraction_digits
                .or(options.format.minimum_fraction_digits)
                .unwrap_or(0)
                .min(300);
            format!("1e-{}", 2 + precision).parse().unwrap_or(0.01)
        } else {
            1.0
        };
        let step = positive(options.step).unwrap_or(default_step);
        let small_step = positive(options.small_step).unwrap_or_else(|| {
            let decimal = format!("{step:e}");
            decimal
                .split_once('e')
                .and_then(|(mantissa, exponent)| {
                    let exponent = exponent.parse::<i32>().ok()?;
                    format!("{mantissa}e{}", exponent - 1).parse().ok()
                })
                .filter(|value| *value > 0.0)
                .unwrap_or(step)
        });
        let large_step = positive(options.large_step).unwrap_or(step * 10.0);
        let format = options
            .format
            .clone()
            .with_step_precision(step)
            .with_step_precision(small_step);
        let label = label.into();
        let value = value.filter(|n| n.is_finite()).map(|n| clamp(&options, n));
        let displayed = format.format(value);
        let editor = cx.new(|cx| {
            let mut editor = TextInput::new(label.clone(), window, cx);
            editor.set_value(displayed.clone(), cx);
            editor
        });
        let focus = editor.read(cx).focus_handle(cx);
        let changes = cx.subscribe_in(&editor, window, |this, entity, _: &TextChanged, _, cx| {
            let text = entity.read(cx).value().to_owned();
            this.edit(&text, cx);
        });
        let blur = cx.on_blur(&focus, window, |this, _, cx| {
            this.stepping_key = None;
            if !this.pressing && this.scrub.is_none() {
                this.commit(cx);
            }
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.finish_scrub(true, window, cx);
                if this.stepping_key.take().is_some() || this.wheel_commit.is_some() {
                    this.wheel_commit = None;
                    this.emit_commit(cx);
                }
            }
        });
        let buttons = [NumberKey::Down, NumberKey::Up].map(|key| {
            let step = cx.weak_entity();
            let end = step.clone();
            let start = step.clone();
            bind_repeat(
                BindRepeatOptions {
                    on_press: Some(Rc::new(move |_, _, cx| {
                        start.upgrade().is_some_and(|view| {
                            let view = view.read(cx);
                            !view.pressing
                                && view.scrub.is_none()
                                && !view.editor.read(cx).is_composing()
                        })
                    })),
                    on_step: Some(Rc::new(move |input, _, _, cx| {
                        let large = match input {
                            HoldInput::Mouse(event) | HoldInput::Tap(event) => {
                                event.modifiers.shift
                            }
                            HoldInput::Keyboard(event) => event.keystroke.modifiers.shift,
                            _ => false,
                        };
                        step.update(cx, |this, cx| {
                            if this.locked()
                                || this.scrub.is_some()
                                || this.editor.read(cx).is_composing()
                            {
                                return false;
                            }
                            let Some(target) = this.button_target(key, large) else {
                                return false;
                            };
                            let reason = if key == NumberKey::Up {
                                NumberInputReason::IncrementPress
                            } else {
                                NumberInputReason::DecrementPress
                            };
                            if !this.change(Some(target), reason, cx) {
                                return false;
                            }
                            this.pressing = true;
                            this.show(cx);
                            this.button_target(key, large).is_some()
                        })
                        .unwrap_or(false)
                    })),
                    on_end: Some(Rc::new(move |details, window, cx| {
                        let _ = end.update(cx, |this, cx| {
                            if std::mem::take(&mut this.pressing) {
                                if details.canceled {
                                    this.pending = None;
                                    cx.notify();
                                } else {
                                    let immediate = matches!(
                                        details.input,
                                        HoldInput::Tap(_)
                                            | HoldInput::Click
                                            | HoldInput::Keyboard(_)
                                    );
                                    this.finish_pending(immediate, cx);
                                    if matches!(details.input, HoldInput::Mouse(_)) {
                                        this.focus.focus(window, cx);
                                    }
                                }
                            }
                        });
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        Self {
            label,
            options,
            field_disabled: false,
            format,
            step,
            small_step,
            large_step,
            editor,
            focus,
            value,
            initial: value,
            baseline: value,
            pending: None,
            controlled: false,
            change_filter: None,
            scrub_area: None,
            scrub: None,
            buttons,
            pressing: false,
            displayed,
            edited: false,
            stepping_key: None,
            wheel_commit: None,
            _subscriptions: [changes, blur, activation],
        }
    }

    /// Adds a scrub handle. Invalid distances use two pixels per step.
    #[must_use]
    pub fn with_scrub_area(
        mut self,
        orientation: NumberScrubOrientation,
        pixels_per_step: f32,
    ) -> Self {
        let distance = if pixels_per_step.is_finite() && pixels_per_step > 0.0 {
            pixels_per_step
        } else {
            2.0
        };
        self.scrub_area = Some((orientation, distance));
        self
    }

    /// Consults the callback before emitting a proposed update. Returning false cancels it.
    #[must_use]
    pub fn with_change_filter(
        mut self,
        accept: impl Fn(&NumberInputUpdate) -> bool + 'static,
    ) -> Self {
        self.change_filter = Some(Box::new(accept));
        self
    }

    /// Requires the owner to apply proposals with [`Self::set_controlled_value`].
    #[must_use]
    pub fn with_controlled_value(mut self) -> Self {
        self.controlled = true;
        self
    }

    /// Applies the owner's value without emitting a proposal or snapping it to a step.
    pub fn set_controlled_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        self.controlled = true;
        if value.is_some_and(|value| !value.is_finite()) {
            return;
        }
        let value = value.map(|value| clamp(&self.options, value));
        if self.value == value {
            return;
        }
        self.value = value;
        let typed = self.format.parse(&self.displayed);
        if !self.edited || typed != value {
            self.refresh_display(cx);
        } else {
            cx.notify();
        }
    }

    /// Returns the current numeric value.
    #[must_use]
    pub fn value(&self) -> Option<f64> {
        self.value
    }

    /// Sets a value on the normal step grid without committing an interaction.
    pub fn set_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        if self.locked() || value.is_some_and(|n| !n.is_finite()) {
            return;
        }
        let value = value.map(|n| self.snap(n));
        self.controller_change(value, cx);
        self.show(cx);
    }

    /// Replaces the displayed number format while retaining the current value.
    pub fn set_format(&mut self, format: NumberFormatOptions, cx: &mut Context<Self>) {
        self.format = format
            .with_step_precision(self.step)
            .with_step_precision(self.small_step);
        self.refresh_display(cx);
    }

    fn is_disabled(&self) -> bool {
        self.options.disabled || self.field_disabled
    }

    fn locked(&self) -> bool {
        self.is_disabled() || self.options.read_only
    }

    fn edit(&mut self, text: &str, cx: &mut Context<Self>) {
        if text == self.displayed {
            return;
        }
        if self.locked() {
            self.show(cx);
            return;
        }
        self.wheel_commit = None;
        self.displayed = text.to_owned();
        self.edited = true;
        if text.trim().is_empty() {
            self.change(None, NumberInputReason::InputChange, cx);
        } else if let Some(value) = self.format.parse(text)
            && clamp(&self.options, value) == value
        {
            self.change(Some(value), NumberInputReason::InputChange, cx);
        }
        cx.notify();
    }

    fn change(
        &mut self,
        value: Option<f64>,
        reason: NumberInputReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if value == self.value {
            return false;
        }
        let update = NumberInputUpdate {
            value,
            reason,
            committed: false,
        };
        if self
            .change_filter
            .as_ref()
            .is_some_and(|accept| !accept(&update))
        {
            return false;
        }
        if self.pending.is_none() {
            self.baseline = self.value;
        }
        self.pending = Some(update);
        if !self.controlled {
            self.value = value;
        }
        cx.emit(NumberInputChanged(value));
        cx.emit(update);
        cx.notify();
        true
    }

    fn controller_change(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        let pending = self.pending;
        self.change(value, NumberInputReason::Imperative, cx);
        self.pending = pending;
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        self.wheel_commit = None;
        self.refresh_display(cx);
    }

    fn refresh_display(&mut self, cx: &mut Context<Self>) {
        self.edited = false;
        self.displayed = self.format.format(self.value);
        let displayed = self.displayed.clone();
        self.editor.update(cx, |editor, cx| {
            if editor.value() != displayed {
                editor.set_value(displayed, cx);
            }
        });
        cx.notify();
    }

    /// Commits pending text, snapping and clamping valid input and restoring invalid input.
    pub fn commit(&mut self, cx: &mut Context<Self>) {
        if self.locked() || self.editor.read(cx).is_composing() {
            return;
        }
        if self.edited {
            let target = if self.displayed.trim().is_empty() {
                None
            } else {
                self.format
                    .parse(&self.displayed)
                    .map(|value| self.snap(value))
                    .or(self.value)
            };
            let changes_value = self.change(target, NumberInputReason::InputCommit, cx);
            self.show(cx);
            if changes_value && self.controlled {
                self.finish_pending(true, cx);
                return;
            }
            if changes_value {
                // Give change subscribers a chance to replace the clamped value.
                let view = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this
                            .pending
                            .is_some_and(|update| update.reason == NumberInputReason::InputCommit)
                        {
                            this.emit_commit(cx);
                        }
                    });
                });
                return;
            }
        }
        self.wheel_commit = None;
        self.emit_commit(cx);
        cx.notify();
    }

    fn emit_commit(&mut self, cx: &mut Context<Self>) {
        self.finish_pending(false, cx);
    }

    fn finish_pending(&mut self, commit_proposal: bool, cx: &mut Context<Self>) {
        if let Some(mut update) = self.pending.take() {
            if update.reason == NumberInputReason::StepKey {
                self.stepping_key = None;
            }
            if !commit_proposal || !self.controlled {
                update.value = self.value;
            }
            if self.baseline != update.value {
                update.committed = true;
                cx.emit(NumberInputCommitted(update.value));
                cx.emit(update);
            }
        }
        cx.notify();
    }

    fn grid(&self, at: f64, step: f64) -> Option<(StepRange, f64)> {
        let (origin, sign) = self
            .options
            .min
            .map_or((0.0, if at < 0.0 { -1.0 } else { 1.0 }), |min| (min, 1.0));
        let upper = if sign == 1.0 { self.options.max } else { None };
        let extent = at.abs().max(step) * 2.0;
        let end = upper.unwrap_or_else(|| origin + extent.max(origin.abs() * 2.0));
        StepRange::new(origin, end.max(origin), step).map(|grid| (grid, sign))
    }

    fn snap(&self, value: f64) -> f64 {
        self.snap_on_grid(value, self.step)
    }

    fn snap_on_grid(&self, value: f64, step: f64) -> f64 {
        let value = clamp(&self.options, value);
        let snapped = self
            .grid(value, step)
            .map_or(value, |(grid, sign)| sign * grid.snap(value * sign));
        if let Some(max) = self.options.max
            && snapped > max
            && max < 0.0
            && self.options.min.is_none()
            && let Some((grid, _)) = self.grid(max, step)
        {
            return -grid.step_by(-max, 1);
        }
        clamp(&self.options, snapped)
    }

    fn key_target(&self, key: NumberKey, shift: bool, alt: bool) -> Option<f64> {
        if self.locked()
            || matches!(key, NumberKey::Left | NumberKey::Right)
            || (alt && !matches!(key, NumberKey::Up | NumberKey::Down))
        {
            return None;
        }
        match key {
            NumberKey::Home => return self.options.min,
            NumberKey::End => return self.options.max.map(|max| self.snap(max)),
            _ => {}
        }
        let positive_move = matches!(key, NumberKey::Up | NumberKey::PageUp);
        let direction = if positive_move { 1 } else { -1 };
        let fine = alt && !shift;
        let step = if fine { self.small_step } else { self.step };
        let draft = self
            .edited
            .then(|| self.format.parse(&self.displayed))
            .flatten();
        if self.at_bound(positive_move, step) {
            return None;
        }
        let current = draft.or(self.value).unwrap_or(0.0);
        if current != clamp(&self.options, current) {
            let dir = if matches!(key, NumberKey::Up | NumberKey::PageUp) {
                1.
            } else {
                -1.
            };
            let step = if shift || matches!(key, NumberKey::PageUp | NumberKey::PageDown) {
                self.large_step
            } else if alt {
                self.small_step
            } else {
                self.step
            };
            let grid_step = if fine { self.small_step } else { self.step };
            return Some(self.snap_on_grid(current + dir * step, grid_step));
        }
        let large = shift || matches!(key, NumberKey::PageUp | NumberKey::PageDown);
        let target = if self.value.is_none() && clamp(&self.options, 0.0) != 0.0 {
            self.snap(0.0)
        } else if large {
            self.snap(current + f64::from(direction) * self.large_step)
        } else if current == 0.0 && direction < 0 && self.options.min.is_none() {
            -step
        } else {
            let (grid, sign) = self.grid(current, step)?;
            sign * grid.step_by(current * sign, direction * sign as i32)
        };
        Some(clamp(&self.options, target))
    }

    /// Steps the value programmatically, without emitting a commit event.
    pub fn step(&mut self, increment: bool, large: bool, cx: &mut Context<Self>) {
        if !self.editor.read(cx).is_composing()
            && let Some(value) = self.key_target(
                if increment {
                    NumberKey::Up
                } else {
                    NumberKey::Down
                },
                large,
                false,
            )
        {
            self.controller_change(Some(value), cx);
            self.show(cx);
        }
    }

    fn at_bound(&self, increment: bool, step: f64) -> bool {
        self.value.is_some_and(|value| {
            if increment {
                self.options
                    .max
                    .is_some_and(|max| value >= self.snap_on_grid(max, step))
            } else {
                self.options.min.is_some_and(|min| value <= min)
            }
        })
    }

    /// Reads the increment (true) or decrement (false) button independently of the field.
    #[must_use]
    pub fn button_state(&self, increment: bool) -> NumberButtonState {
        let at_bound = self.at_bound(increment, self.step);
        let disabled = if increment {
            self.options.increment_disabled
        } else {
            self.options.decrement_disabled
        };
        NumberButtonState {
            disabled: disabled || self.locked() || at_bound,
            at_bound,
        }
    }

    fn button_target(&self, key: NumberKey, large: bool) -> Option<f64> {
        if self.button_state(key == NumberKey::Up).disabled {
            return None;
        }
        self.key_target(key, large, false)
            .filter(|target| Some(*target) != self.value)
    }

    fn scrub_target(&self, steps: i32, shift: bool, alt: bool) -> Option<f64> {
        let step = if alt && !shift {
            self.small_step
        } else {
            self.step
        };
        if let Some(value) = self.value
            && (steps > 0
                && self
                    .options
                    .max
                    .is_some_and(|max| value >= self.snap_on_grid(max, step))
                || steps < 0 && self.options.min.is_some_and(|min| value <= min))
        {
            return None;
        }
        let current = if self.edited {
            self.format.parse(&self.displayed).or(self.value)
        } else {
            self.value
        }
        .unwrap_or(0.0);
        if shift {
            return Some(self.snap(current + f64::from(steps) * self.large_step));
        }
        let tentative = current + f64::from(steps) * step;
        if self.options.min.is_none() && (current == 0.0 || tentative.signum() != current.signum())
        {
            let position = current / step;
            let nearest = position.round();
            let start =
                if (position - nearest).abs() <= f64::EPSILON * position.abs().max(1.0) * 4.0 {
                    nearest
                } else if steps > 0 {
                    position.floor()
                } else {
                    position.ceil()
                };
            return Some(self.snap_on_grid((start + f64::from(steps)) * step, step));
        }
        let extent = current.abs().max(tentative.abs()).copysign(current);
        if let Some((grid, sign)) = self.grid(extent, step) {
            let target = sign * grid.step_by(current * sign, steps.saturating_mul(sign as i32));
            Some(self.snap_on_grid(target, step))
        } else {
            Some(self.snap_on_grid(tentative, step))
        }
    }

    fn start_scrub(
        &mut self,
        position: Point<Pixels>,
        touch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented()
            || self.locked()
            || self.pressing
            || self.editor.read(cx).is_composing()
            || self.scrub.as_ref().is_some_and(|scrub| scrub.touch)
        {
            return;
        }
        self.finish_scrub(true, window, cx);
        self.scrub = Some(Scrub {
            touch,
            origin: position,
            last: position,
            distance: 0.0,
            dragged: false,
        });
        self.wheel_commit = None;
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn move_scrub(
        &mut self,
        position: Point<Pixels>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let (orientation, pixels_per_step) = self.scrub_area.unwrap();
        let Some(scrub) = &mut self.scrub else {
            return;
        };
        let offset = position - scrub.origin;
        scrub.dragged |= f32::from(offset.x).abs() >= 3.0 || f32::from(offset.y).abs() >= 3.0;
        let delta = position - scrub.last;
        scrub.last = position;
        scrub.distance += match orientation {
            NumberScrubOrientation::Horizontal => f32::from(delta.x),
            NumberScrubOrientation::Vertical => -f32::from(delta.y),
        };
        let steps = (scrub.distance / pixels_per_step).trunc() as i32;
        if steps != 0 {
            scrub.distance %= pixels_per_step;
            if let Some(target) = self.scrub_target(steps, modifiers.shift, modifiers.alt) {
                self.change(Some(target), NumberInputReason::Scrub, cx);
                self.show(cx);
            }
        }
    }

    fn finish_scrub(&mut self, canceled: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scrub) = self.scrub.take() else {
            return;
        };
        self.emit_commit(cx);
        if !scrub.dragged && !canceled {
            self.focus.focus(window, cx);
            self.editor.update(cx, |editor, cx| {
                let end = editor.value().encode_utf16().count();
                editor.set_selected_text_range(0..end, window, cx);
            });
        }
    }

    fn scrub_handle(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (orientation, _) = self.scrub_area.filter(|_| !self.locked())?;
        let vertical = orientation == NumberScrubOrientation::Vertical;
        let movement = cx.listener(|this, event: &MouseMoveEvent, window, cx| {
            if !this.scrub.as_ref().is_some_and(|scrub| !scrub.touch) {
                return;
            }
            if event.pressed_button == Some(MouseButton::Left) {
                this.move_scrub(event.position, event.modifiers, cx);
                cx.stop_propagation();
            } else {
                this.finish_scrub(true, window, cx);
            }
        });
        let release = cx.listener(|this, event: &MouseUpEvent, window, cx| {
            if event.button == MouseButton::Left
                && this.scrub.as_ref().is_some_and(|scrub| !scrub.touch)
            {
                this.finish_scrub(false, window, cx);
                cx.stop_propagation();
            }
        });
        let touch = cx.listener(
            |this, event: &TouchDragEvent, window, cx| match event.phase {
                TouchPhase::Started => this.start_scrub(event.start_position, true, window, cx),
                _ if !this.scrub.as_ref().is_some_and(|scrub| scrub.touch) => {}
                TouchPhase::Moved => this.move_scrub(event.position, window.modifiers(), cx),
                TouchPhase::Ended => this.finish_scrub(false, window, cx),
                TouchPhase::Cancelled => this.finish_scrub(true, window, cx),
            },
        );
        Some(
            div()
                .id("number-scrub-area")
                .debug_selector(|| "number-scrub-area".into())
                .relative()
                .px_2()
                .cursor(if vertical {
                    CursorStyle::ResizeUpDown
                } else {
                    CursorStyle::ResizeLeftRight
                })
                .aria_label("Scrub value")
                .child(if vertical { "↕" } else { "↔" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        if !window.last_input_was_touch() {
                            this.start_scrub(event.position, false, window, cx);
                        }
                    }),
                )
                .child(
                    canvas(
                        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                        move |_, hitbox, window, _| {
                            window.on_mouse_event(
                                move |event: &TouchDragEvent, phase, window, cx| {
                                    if event.phase == TouchPhase::Started {
                                        if phase.bubble()
                                            && hitbox.is_hovered_at(event.start_position, window)
                                        {
                                            touch(event, window, cx);
                                        }
                                    } else if phase.capture() {
                                        touch(event, window, cx);
                                    }
                                },
                            );
                            window.on_mouse_event(move |event, phase, window, cx| {
                                if phase.capture() {
                                    movement(event, window, cx);
                                }
                            });
                            window.on_mouse_event(move |event, phase, window, cx| {
                                if phase.capture() {
                                    release(event, window, cx);
                                }
                            });
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                ),
        )
    }

    fn interact(&mut self, target: f64, cx: &mut Context<Self>) {
        self.change(Some(target), NumberInputReason::Accessibility, cx);
        self.show(cx);
        self.commit(cx);
    }
}

fn positive(value: Option<f64>) -> Option<f64> {
    value.filter(|n| n.is_finite() && *n > 0.0)
}

fn clamp(options: &NumberInputOptions, value: f64) -> f64 {
    value
        .max(options.min.unwrap_or(f64::NEG_INFINITY))
        .min(options.max.unwrap_or(f64::INFINITY))
}

impl Focusable for NumberInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FormControl for NumberInput {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.field_disabled = disabled;
        let effective = self.is_disabled();
        if effective == was_disabled {
            return;
        }
        self.editor
            .update(cx, |editor, cx| editor.set_disabled(effective, cx));
        if effective {
            for button in &self.buttons {
                button.update(cx, PressBinding::clear);
            }
            self.pressing = false;
            self.stepping_key = None;
            self.scrub = None;
            self.pending = None;
            self.baseline = self.value;
            self.show(cx);
        }
        cx.notify();
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_disabled() {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.is_disabled() {
            return Vec::new();
        }
        vec![FormValue::Text(
            self.value
                .map_or_else(String::new, |n| n.to_string())
                .into(),
        )]
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn on_submit(&mut self, cx: &mut Context<Self>) {
        if !self.editor.read(cx).is_composing() {
            self.commit(cx);
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        for button in &self.buttons {
            button.update(cx, PressBinding::clear);
        }
        self.pressing = false;
        self.stepping_key = None;
        self.scrub = None;
        if !self.controlled {
            self.change(self.initial, NumberInputReason::Reset, cx);
        }
        self.pending = None;
        self.show(cx);
    }
}

impl Control for NumberInput {
    fn name(&self) -> (&str, &str) {
        ("number-input", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State::writable(json!(self.value));
        state
            .properties
            .insert("min".into(), json!(self.options.min));
        state
            .properties
            .insert("max".into(), json!(self.options.max));
        state.properties.insert("step".into(), json!(self.step));
        if self.locked() {
            state.actions.clear();
        } else {
            if !self.options.increment_disabled {
                state.actions.push("increment");
            }
            if !self.options.decrement_disabled {
                state.actions.push("decrement");
            }
        }
        state.editing = self.edited
            || self.pressing
            || self.scrub.is_some()
            || self.stepping_key.is_some()
            || self.wheel_commit.is_some();
        state
    }

    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        if self.controlled {
            return Err("Use Agent::seek_in to restore a controlled number".into());
        }
        self.request_restore(value, cx)
    }

    fn request_restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        if self.locked() || self.editor.read(cx).is_composing() {
            return Err("Number input is not editable".into());
        }
        let value = match value {
            Value::Null => None,
            _ => Some(
                value
                    .as_f64()
                    .filter(|v| v.is_finite() && clamp(&self.options, *v) == *v)
                    .ok_or("Saved number is out of bounds")?,
            ),
        };
        if value != self.value {
            if !self.change(value, NumberInputReason::Restore, cx) {
                return Err("Number restoration was refused".into());
            }
            self.finish_pending(true, cx);
            self.show(cx);
        }
        Ok(())
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.locked() || self.editor.read(cx).is_composing() {
            return Err("Number input is not editable".into());
        }
        let target = match (action, args) {
            ("setValue", [Value::Null]) => None,
            ("setValue", [value]) => {
                Some(self.snap(value.as_f64().ok_or("Expected a number or null")?))
            }
            ("increment" | "decrement", args)
                if (action == "increment" && !self.options.increment_disabled)
                    || (action == "decrement" && !self.options.decrement_disabled) =>
            {
                let large = match args {
                    [] => false,
                    [Value::Object(options)] if options.is_empty() => false,
                    [Value::Object(options)] if options.len() == 1 => options
                        .get("large")
                        .and_then(Value::as_bool)
                        .ok_or("Expected a boolean large option")?,
                    _ => return Err("Expected optional step options".into()),
                };
                let key = if action == "increment" {
                    NumberKey::Up
                } else {
                    NumberKey::Down
                };
                self.key_target(key, large, false)
            }
            _ => return Err("Invalid number input action or arguments".into()),
        };
        if action == "setValue" && target == self.value {
            return Ok(());
        }
        let previous = self.value;
        let pending = self.pending;
        let baseline = self.baseline;
        let accepted = (action == "setValue" || target.is_some())
            && self.change(target, NumberInputReason::Imperative, cx);
        self.pending = pending;
        self.baseline = baseline;
        if accepted && self.controlled && action == "setValue" {
            cx.emit(NumberInputCommitted(target));
            cx.emit(NumberInputUpdate {
                value: target,
                reason: NumberInputReason::Imperative,
                committed: true,
            });
            return Ok(());
        }
        if !accepted || self.value == previous {
            let shown = self
                .value
                .map_or_else(|| "null".into(), |value| value.to_string());
            return Err(format!(
                "{action} on {} changed nothing: it is still {shown}.",
                self.label
            ));
        }
        self.refresh_display(cx);
        cx.emit(NumberInputCommitted(self.value));
        cx.emit(NumberInputUpdate {
            value: self.value,
            reason: NumberInputReason::Imperative,
            committed: true,
        });
        Ok(())
    }
}

impl EventEmitter<NumberInputChanged> for NumberInput {}
impl EventEmitter<NumberInputCommitted> for NumberInput {}
impl EventEmitter<NumberInputUpdate> for NumberInput {}

impl Render for NumberInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.is_disabled() && self.focus.is_focused(window) {
            window.blur(cx);
        }
        let mut control = div()
            .id("number-input")
            .role(Role::SpinButton)
            .aria_label(self.label.clone())
            .aria_value(self.displayed.clone())
            .aria_numeric_value_step(self.step)
            .flex()
            .items_center()
            .gap_2()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.focus.is_focused(window)
                    || this.pressing
                    || this.scrub.is_some()
                    || this.locked()
                    || this.editor.read(cx).is_composing()
                {
                    return;
                }
                let key = &event.keystroke;
                if key.key == "enter" && !key.modifiers.modified() {
                    this.commit(cx);
                    cx.stop_propagation();
                } else if let Some(target) = number_key(key).and_then(|number| {
                    this.key_target(number, key.modifiers.shift, key.modifiers.alt)
                }) {
                    this.change(Some(target), NumberInputReason::StepKey, cx);
                    this.show(cx);
                    this.stepping_key = Some(key.key.clone());
                    cx.stop_propagation();
                }
            }))
            .capture_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if this.stepping_key.as_ref() == Some(&event.keystroke.key) {
                    this.stepping_key = None;
                    if this
                        .pending
                        .is_some_and(|update| update.reason == NumberInputReason::StepKey)
                    {
                        this.commit(cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                if !this.options.wheel
                    || this.pressing
                    || this.scrub.is_some()
                    || this.locked()
                    || !this.focus.is_focused(window)
                    || this.editor.read(cx).is_composing()
                    || event.modifiers.control
                    || window.default_prevented()
                {
                    return;
                }
                let (x, delta) = match event.delta {
                    ScrollDelta::Pixels(point) => (f32::from(point.x), f32::from(point.y)),
                    ScrollDelta::Lines(point) => (point.x, point.y),
                };
                if delta == 0.0 || x.abs() > delta.abs() {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                let key = if delta > 0.0 {
                    NumberKey::Up
                } else {
                    NumberKey::Down
                };
                if let Some(target) =
                    this.key_target(key, event.modifiers.shift, event.modifiers.alt)
                    && this.change(Some(target), NumberInputReason::Wheel, cx)
                {
                    this.show(cx);
                    let delay = cx.background_executor().timer(Duration::from_millis(300));
                    this.wheel_commit = Some(cx.spawn(async move |view, cx| {
                        delay.await;
                        let _ = view.update(cx, |this, cx| {
                            this.wheel_commit = None;
                            this.emit_commit(cx);
                            cx.notify();
                        });
                    }));
                }
            }));
        if let Some(value) = self.value {
            control = control.aria_numeric_value(value);
        }
        if let Some(min) = self.options.min {
            control = control.aria_min_numeric_value(min);
        }
        if let Some(max) = self.options.max {
            control = control.aria_max_numeric_value(self.snap(max));
        }
        if !self.locked() {
            for (action, key) in [
                (Action::Increment, NumberKey::Up),
                (Action::Decrement, NumberKey::Down),
            ] {
                let entity = cx.weak_entity();
                control = control.on_a11y_action(action, move |_, _, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        if !this.editor.read(cx).is_composing()
                            && let Some(target) = this.key_target(key, false, false)
                        {
                            this.interact(target, cx);
                        }
                    });
                });
            }
            let entity = cx.weak_entity();
            control = control.on_a11y_action(Action::SetValue, move |data, _, cx| {
                let _ = entity.update(cx, |this, cx| {
                    if this.locked() || this.editor.read(cx).is_composing() {
                        return;
                    }
                    let value = match data {
                        Some(ActionData::NumericValue(value)) if value.is_finite() => Some(*value),
                        Some(ActionData::Value(text)) => this.format.parse(text),
                        _ => None,
                    };
                    if let Some(value) = value {
                        this.interact(this.snap(value), cx);
                    }
                });
            });
        }
        let button = |symbol, name: &'static str, key, binding: &Entity<PressBinding>| {
            let available = self.button_target(key, false).is_some();
            let holding = binding.read(cx).holding();
            let element = div()
                .debug_selector(move || name.to_owned())
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(if available {
                    palette.track
                } else {
                    palette.background
                }))
                .child(symbol);
            if available || holding {
                PressBinding::element(
                    binding,
                    name,
                    element.id("label").cursor_pointer().aria_label(name),
                    cx,
                )
            } else {
                element
                    .id(name)
                    .role(Role::Button)
                    .aria_label(name)
                    .into_any_element()
            }
        };
        let editor = if self.locked() {
            let mut text = div().id("locked-number-text").child(self.displayed.clone());
            if !self.is_disabled() {
                text = text.track_focus(&self.focus).tab_stop(true);
            }
            text.into_any_element()
        } else {
            self.editor.clone().into_any_element()
        };
        control
            .children(self.scrub_handle(cx))
            .child(button("−", "Decrease", NumberKey::Down, &self.buttons[0]))
            .child(div().flex_1().min_w_0().child(editor))
            .child(button("+", "Increase", NumberKey::Up, &self.buttons[1]))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "numeric")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn controlled_stepper_touch_commits_before_the_owner_returns_its_value(
        cx: &mut TestAppContext,
    ) {
        use gpui::{TouchEvent, TouchId};
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(4.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
            .with_controlled_value()
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                if event.committed {
                    observed.borrow_mut().push((event.value, event.reason));
                }
            })
        });
        let position = cx.debug_bounds("Increase").unwrap().center();
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            cx.simulate_event(TouchEvent {
                id: TouchId(1),
                phase,
                position,
                ..Default::default()
            });
        }
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
        assert_eq!(
            *commits.borrow(),
            [(Some(5.0), NumberInputReason::IncrementPress)]
        );
        view.update(cx, |view, cx| view.set_controlled_value(Some(5.0), cx));
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(5.0));
        assert_eq!(commits.borrow().len(), 1);
    }

    #[gpui::test]
    fn formatted_numbers_submit_as_raw_values_and_can_change_format(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Amount",
                Some(1234.5),
                NumberInputOptions {
                    format: NumberFormatOptions {
                        style: NumberStyle::Currency("USD".into()),
                        ..NumberFormatOptions::new("en-US")
                    },
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            assert_eq!(view.editor.read(cx).value(), "$1,234.50");
            assert_eq!(view.form_values(), [FormValue::Text("1234.5".into())]);
            view.set_format(NumberFormatOptions::new("en-US"), cx);
            assert_eq!(view.editor.read(cx).value(), "1,234.5");
        });
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Amount",
                Some(19.99),
                NumberInputOptions::default(),
                window,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            assert_eq!(view.editor.read(cx).value(), "19.99");
            view.set_format(
                NumberFormatOptions {
                    style: NumberStyle::Currency("USD".into()),
                    ..NumberFormatOptions::new("en-US")
                },
                cx,
            );
            assert_eq!(view.editor.read(cx).value(), "$19.99");
        });
    }

    #[gpui::test]
    fn step_buttons_distinguish_field_locks_and_grid_bounds(cx: &mut TestAppContext) {
        for (value, disabled, read_only, increment_disabled, blocked, at_bound) in [
            (Some(9.), false, false, false, true, true),
            (Some(6.), true, false, false, true, false),
            (Some(6.), false, false, true, true, false),
            (Some(6.), false, true, true, true, false),
            (None, false, false, false, false, false),
        ] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                NumberInput::new(
                    "Amount",
                    value,
                    NumberInputOptions {
                        min: Some(0.),
                        max: Some(10.),
                        step: Some(3.),
                        disabled,
                        read_only,
                        increment_disabled,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            view.read_with(cx, |view, _| {
                assert_eq!(
                    view.button_state(true),
                    NumberButtonState {
                        disabled: blocked,
                        at_bound
                    }
                );
                assert_eq!(
                    view.button_state(false),
                    NumberButtonState {
                        disabled: disabled || read_only,
                        at_bound: false
                    }
                );
            });
        }
    }

    #[gpui::test]
    fn percent_input_keeps_display_precision_and_steps_in_display_units(cx: &mut TestAppContext) {
        for (digits, text, value) in [(None, "25%", 0.25), (Some(2), "3.75%", 0.0375)] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                NumberInput::new(
                    "Share",
                    None,
                    NumberInputOptions {
                        format: NumberFormatOptions {
                            style: NumberStyle::Percent,
                            minimum_fraction_digits: digits,
                            ..NumberFormatOptions::new("en-US")
                        },
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let editor = view.read_with(cx, |view, _| view.editor.clone());
            cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
            editor.update(cx, |editor, cx| editor.set_value(text, cx));
            cx.simulate_keystrokes("enter");
            view.read_with(cx, |view, app| {
                assert_eq!(view.value(), Some(value));
                assert_eq!(view.editor.read(app).value(), text);
            });
            if digits.is_none() {
                cx.simulate_keystrokes("up");
                view.update(cx, |view, cx| {
                    assert_eq!(view.value(), Some(0.26));
                    view.step(false, false, cx);
                    view.step(false, false, cx);
                    assert_eq!(view.value(), Some(0.24));
                });
                cx.simulate_keystrokes("pageup");
                view.read_with(cx, |view, app| {
                    assert_eq!(view.value(), Some(0.34));
                    assert_eq!(view.editor.read(app).value(), "34%");
                });
            }
        }
    }

    #[gpui::test]
    fn step_grid_handles_end_fine_steps_and_empty_values(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Amount",
                Some(3.0),
                NumberInputOptions {
                    min: Some(0.0),
                    max: Some(10.0),
                    step: Some(3.0),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("end");
        view.read_with(cx, |view, _| {
            assert_eq!(view.value(), Some(9.0));
            assert_eq!(view.button_target(NumberKey::Up, false), None);
        });
        cx.simulate_keystrokes("alt-up");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(9.3));

        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Amount",
                Some(1.0),
                NumberInputOptions {
                    step: Some(0.7),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("alt-up");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(1.05));

        for (min, up, expected) in [(Some(5.0), true, 5.0), (None, false, -1.0)] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                NumberInput::new(
                    "Amount",
                    None,
                    NumberInputOptions {
                        min,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            view.update(cx, |view, cx| {
                view.step(up, false, cx);
                assert_eq!(view.value(), Some(expected));
            });
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn touch_scrub_tracks_only_the_first_finger_and_commits_on_cancel(cx: &mut TestAppContext) {
        use gpui::{TouchEvent, TouchId, point, px};
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(4.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
            .with_scrub_area(NumberScrubOrientation::Vertical, 2.0)
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputCommitted, _| {
                observed.borrow_mut().push(event.0);
            })
        });
        let start = cx.debug_bounds("number-scrub-area").unwrap().center();
        let moved = point(start.x, start.y - px(8.0));
        for (id, phase, position) in [
            (1, TouchPhase::Started, start),
            (2, TouchPhase::Started, start),
            (2, TouchPhase::Moved, moved),
            (2, TouchPhase::Ended, moved),
        ] {
            cx.simulate_event(TouchEvent {
                id: TouchId(id),
                phase,
                position,
                ..Default::default()
            });
        }
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
        assert!(view.read_with(cx, |view, _| view.inspect().editing));
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase: TouchPhase::Moved,
            position: moved,
            ..Default::default()
        });
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(8.0));
        assert!(commits.borrow().is_empty());
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase: TouchPhase::Cancelled,
            position: moved,
            ..Default::default()
        });
        assert_eq!(*commits.borrow(), [Some(8.0)]);
        assert!(!view.read_with(cx, |view, _| view.inspect().editing));
        assert!(!cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
    }

    #[gpui::test]
    fn stepping_from_an_out_of_range_draft_reaches_the_highest_grid_value(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Amount",
                Some(3.0),
                NumberInputOptions {
                    min: Some(0.0),
                    max: Some(10.0),
                    step: Some(3.0),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| editor.set_value("70", cx));
        cx.simulate_keystrokes("up");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(9.0));
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.value().to_owned()),
            "9"
        );
    }

    #[gpui::test]
    fn a_change_listener_that_commits_the_editor_keeps_the_stepped_value(cx: &mut TestAppContext) {
        for (text, expected) in [("-", 5.0), ("", 1.0), ("4", 5.0)] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                NumberInput::new(
                    "Amount",
                    Some(4.0),
                    NumberInputOptions {
                        min: Some(-10.0),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let edited = view.clone();
            let _subscription = cx.update(|_, cx| {
                cx.subscribe(&view, move |_, event: &NumberInputUpdate, cx| {
                    if event.reason == NumberInputReason::StepKey && !event.committed {
                        edited.update(cx, |edited, cx| edited.commit(cx));
                    }
                })
            });
            let editor = view.read_with(cx, |view, _| view.editor.clone());
            cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
            editor.update(cx, |editor, cx| editor.set_value(text, cx));
            cx.simulate_keystrokes("up");
            assert_eq!(view.read_with(cx, |view, _| view.value()), Some(expected));
            assert!(!view.read_with(cx, |view, _| view.inspect().editing));
        }
    }

    #[gpui::test]
    fn an_external_value_can_be_edited_back_to_a_previously_committed_value(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(4.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                if event.committed {
                    observed.borrow_mut().push((event.value, event.reason));
                }
            })
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| editor.set_value("6", cx));
        cx.simulate_keystrokes("enter");
        view.update(cx, |view, cx| view.set_value(Some(4.0), cx));
        editor.update(cx, |editor, cx| editor.set_value("6", cx));
        cx.simulate_keystrokes("enter");
        assert_eq!(
            *commits.borrow(),
            [(Some(6.0), NumberInputReason::InputChange); 2]
        );
    }

    #[gpui::test]
    fn form_reset_and_registered_actions_share_the_editor_value(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(2.0),
                NumberInputOptions {
                    decrement_disabled: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let (agent, target) = cx.update(|_, cx| {
            let agent = cx.new(|_| Agent::new(4));
            let target = agent.update(cx, |agent, cx| agent.track(&view, Access::Interactive, cx));
            (agent, target)
        });
        let step = Step {
            target,
            action: "increment".into(),
            args: Vec::new(),
        };
        assert!(agent.update(cx, |agent, cx| agent.act(&[step], cx)).is_ok());
        view.update(cx, |view, cx| {
            assert!(!view.inspect().actions.contains(&"decrement"));
            assert!(view.apply("decrement", &[], cx).is_err());
            assert!(view.apply("setValue", &[json!("invalid")], cx).is_err());
            assert_eq!(view.form_values(), vec![FormValue::Text("3".into())]);
            view.reset(cx);
            assert_eq!(view.form_values(), vec![FormValue::Text("2".into())]);
        });
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn held_step_button_repeats_and_commits_on_release(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let clock = cx.background_executor.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(2.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                if event.committed {
                    observed.borrow_mut().push(*event);
                }
            })
        });
        let point = cx.debug_bounds("Increase").unwrap().center();
        let mods = Modifiers::default();
        cx.simulate_mouse_move(point, None, mods);
        cx.simulate_mouse_down(point, MouseButton::Left, mods);
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(3.0));
        assert!(view.read_with(cx, |view, _| view.inspect().editing));
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(400));
        while clock.tick() {}
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
        assert!(commits.borrow().is_empty());
        cx.simulate_mouse_up(point, MouseButton::Left, mods);
        assert_eq!(
            *commits.borrow(),
            [NumberInputUpdate {
                value: Some(4.0),
                reason: NumberInputReason::IncrementPress,
                committed: true
            }]
        );
        assert!(!view.read_with(cx, |view, _| view.inspect().editing));
        clock.advance_clock(Duration::from_millis(400));
        while clock.tick() {}
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
    }

    #[gpui::test]
    fn focused_wheel_respects_capture_cancellation_and_commits_after_idle(cx: &mut TestAppContext) {
        use gpui::{Modifiers, ScrollSource, TouchPhase, canvas, point};
        use std::cell::{Cell, RefCell};

        struct WheelParent {
            child: Entity<NumberInput>,
            cancel: Rc<Cell<bool>>,
        }

        impl Render for WheelParent {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let cancel = self.cancel.clone();
                div().child(self.child.clone()).child(canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        window.on_mouse_event(move |_: &ScrollEvent, phase, window, _| {
                            if phase.capture() && cancel.get() {
                                window.prevent_default();
                            }
                        });
                    },
                ))
            }
        }

        let clock = cx.background_executor.clone();
        let cancel = Rc::new(Cell::new(false));
        let (parent, cx) = cx.add_window_view(|window, cx| WheelParent {
            child: cx.new(|cx| {
                NumberInput::new(
                    "Quantity",
                    Some(5.0),
                    NumberInputOptions {
                        wheel: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            }),
            cancel: cancel.clone(),
        });
        let view = parent.read_with(cx, |parent, _| parent.child.clone());
        let updates = Rc::new(RefCell::new(Vec::new()));
        let observed = updates.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                observed.borrow_mut().push(*event);
            })
        });
        let position = point(gpui::px(10.0), gpui::px(10.0));
        let event = ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0.0, 1.0)),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        };
        cx.simulate_mouse_move(position, None, Modifiers::default());
        cx.simulate_event(event.clone());
        assert!(updates.borrow().is_empty());
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_event(event.clone());
        cancel.set(true);
        cx.simulate_event(event);
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(6.0));
        assert_eq!(
            *updates.borrow(),
            [NumberInputUpdate {
                value: Some(6.0),
                reason: NumberInputReason::Wheel,
                committed: false
            }]
        );
        view.update(cx, |input, cx| {
            input.set_format(NumberFormatOptions::new("de"), cx)
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(300));
        while clock.tick() {}
        assert_eq!(
            updates.borrow().last(),
            Some(&NumberInputUpdate {
                value: Some(6.0),
                reason: NumberInputReason::Wheel,
                committed: true
            })
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn scrub_accumulates_distance_and_commits_on_release_outside(cx: &mut TestAppContext) {
        use gpui::{Modifiers, point, px};

        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(2.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
            .with_scrub_area(NumberScrubOrientation::Horizontal, 2.0)
        });
        let updates = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = updates.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, update: &NumberInputUpdate, _| {
                observed
                    .borrow_mut()
                    .push((update.value, update.reason, update.committed));
            })
        });
        let start = cx.debug_bounds("number-scrub-area").unwrap().center();
        let normal = Modifiers::default();
        let alt = Modifiers {
            alt: true,
            ..normal
        };
        let shift = Modifiers {
            shift: true,
            ..normal
        };
        cx.simulate_mouse_move(start, None, normal);
        cx.simulate_mouse_down(start, MouseButton::Left, normal);
        assert!(view.read_with(cx, |view, _| view.inspect().editing));
        assert!(!cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
        cx.simulate_mouse_move(
            start + point(px(1.), px(0.)),
            Some(MouseButton::Left),
            normal,
        );
        assert!(updates.borrow().is_empty());
        cx.simulate_mouse_move(
            start + point(px(5.), px(0.)),
            Some(MouseButton::Left),
            normal,
        );
        cx.simulate_mouse_move(start + point(px(6.), px(0.)), Some(MouseButton::Left), alt);
        let outside = start + point(px(8.), px(80.));
        cx.simulate_mouse_move(outside, Some(MouseButton::Left), shift);
        assert_eq!(
            *updates.borrow(),
            [
                (Some(4.0), NumberInputReason::Scrub, false),
                (Some(4.1), NumberInputReason::Scrub, false),
                (Some(14.0), NumberInputReason::Scrub, false)
            ]
        );
        cx.simulate_mouse_up(outside, MouseButton::Left, shift);
        assert_eq!(
            updates.borrow().last(),
            Some(&(Some(14.0), NumberInputReason::Scrub, true))
        );
        assert!(!view.read_with(cx, |view, _| view.inspect().editing));
        assert!(!cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
    }

    #[gpui::test]
    fn controlled_enter_commits_clamped_proposal_before_owner_update(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(4.0),
                NumberInputOptions {
                    min: Some(1.0),
                    max: Some(12.0),
                    ..Default::default()
                },
                window,
                cx,
            )
            .with_controlled_value()
        });
        let updates = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = updates.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, update: &NumberInputUpdate, _| {
                if update.committed {
                    observed.borrow_mut().push((update.value, update.reason));
                }
            })
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        editor.update(cx, |editor, cx| editor.set_value("2", cx));
        view.update(cx, |view, cx| view.set_controlled_value(Some(2.0), cx));
        editor.update(cx, |editor, cx| editor.set_value("20", cx));
        assert!(updates.borrow().is_empty());
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(2.0));
        view.update(cx, |view, cx| view.set_controlled_value(Some(12.0), cx));
        editor.update(cx, |editor, cx| editor.set_value("0", cx));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(12.0));
        assert_eq!(
            *updates.borrow(),
            [
                (Some(12.0), NumberInputReason::InputCommit),
                (Some(1.0), NumberInputReason::InputCommit),
            ]
        );
    }

    #[gpui::test]
    fn controlled_button_activation_commits_before_owner_update(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(4.0),
                NumberInputOptions {
                    max: Some(5.0),
                    ..Default::default()
                },
                window,
                cx,
            )
            .with_controlled_value()
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, update: &NumberInputUpdate, _| {
                if update.committed {
                    observed.borrow_mut().push((update.value, update.reason));
                }
            })
        });
        let [decrement, increment] = view.read_with(cx, |view, _| view.buttons.clone());
        increment.update_in(cx, |button, window, cx| button.activate(window, cx));
        assert_eq!(
            *commits.borrow(),
            [(Some(5.0), NumberInputReason::IncrementPress)]
        );
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
        view.update(cx, |view, cx| view.set_controlled_value(Some(5.0), cx));
        decrement.update_in(cx, |button, window, cx| button.activate(window, cx));
        assert_eq!(
            *commits.borrow(),
            [
                (Some(5.0), NumberInputReason::IncrementPress),
                (Some(4.0), NumberInputReason::DecrementPress)
            ]
        );
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(5.0));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn refused_button_steps_leave_no_commit(cx: &mut TestAppContext) {
        let proposals = Rc::new(std::cell::Cell::new(0));
        let observed_proposals = proposals.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Price",
                Some(5.0),
                NumberInputOptions {
                    max: Some(5.0),
                    ..Default::default()
                },
                window,
                cx,
            )
            .with_controlled_value()
            .with_change_filter(move |_| {
                observed_proposals.set(observed_proposals.get() + 1);
                false
            })
        });
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                observed.borrow_mut().push(*event)
            })
        });
        for button in ["Increase", "Decrease"] {
            let point = cx.debug_bounds(button).unwrap().center();
            cx.simulate_mouse_move(point, None, Default::default());
            cx.simulate_mouse_down(point, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(point, MouseButton::Left, Default::default());
        }
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(5.0));
        assert!(events.borrow().is_empty());
        assert_eq!(proposals.get(), 1);
    }

    #[gpui::test]
    fn agent_increment_at_bound_fails_and_decrement_commits(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Price",
                Some(10.0),
                NumberInputOptions {
                    max: Some(10.0),
                    ..Default::default()
                },
                window,
                cx,
            )
            .with_change_filter(|update| update.value != Some(8.0))
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, commit: &NumberInputCommitted, _| {
                observed.borrow_mut().push(commit.0)
            })
        });
        let agent = cx.update(|_, cx| cx.new(|_| Agent::new(4)));
        let target = agent.update(cx, |agent, cx| agent.track(&view, Access::Interactive, cx));
        let step = |action: &str| Step {
            target: target.clone(),
            action: action.into(),
            args: vec![],
        };
        let error = agent
            .update(cx, |agent, cx| agent.act(&[step("increment")], cx))
            .unwrap_err();
        assert_eq!(
            error.message,
            "increment on Price changed nothing: it is still 10."
        );
        assert!(commits.borrow().is_empty());
        assert!(
            agent
                .update(cx, |agent, cx| agent.act(&[step("decrement")], cx))
                .is_ok()
        );
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(9.0));
        assert_eq!(*commits.borrow(), [Some(9.0)]);
        let error = agent
            .update(cx, |agent, cx| agent.act(&[step("decrement")], cx))
            .unwrap_err();
        assert_eq!(
            error.message,
            "decrement on Price changed nothing: it is still 9."
        );
        assert_eq!(*commits.borrow(), [Some(9.0)]);
    }

    #[gpui::test]
    fn numeric_shortcuts_leave_marked_text_to_the_input_method(cx: &mut TestAppContext) {
        use gpui::EntityInputHandler;
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(2.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        editor.update_in(cx, |editor, window, cx| {
            editor.replace_and_mark_text_in_range(Some(0..1), "3", None, window, cx);
        });
        cx.simulate_keystrokes("up enter");
        assert!(editor.read_with(cx, |editor, _| editor.is_composing()));
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(3.0));
        editor.update_in(cx, |editor, window, cx| editor.unmark_text(window, cx));
        cx.simulate_keystrokes("up");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
    }

    #[gpui::test]
    fn locale_editor_live_value_then_commit(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(5.0),
                NumberInputOptions {
                    min: Some(1.0),
                    max: Some(10.0),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let updates = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = updates.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                observed.borrow_mut().push(*event);
            })
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        editor.update(cx, |editor, cx| editor.set_value("7", cx));
        editor.update(cx, |editor, cx| editor.set_value("70", cx));
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(7.0));
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(10.0));
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.value().to_owned()),
            "10"
        );
        assert_eq!(
            *updates.borrow(),
            [
                NumberInputUpdate {
                    value: Some(7.0),
                    reason: NumberInputReason::InputChange,
                    committed: false
                },
                NumberInputUpdate {
                    value: Some(10.0),
                    reason: NumberInputReason::InputCommit,
                    committed: false
                },
                NumberInputUpdate {
                    value: Some(10.0),
                    reason: NumberInputReason::InputCommit,
                    committed: true
                },
            ]
        );
    }

    #[gpui::test]
    fn text_commit_uses_a_replacement_written_by_a_change_listener(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(4.0),
                NumberInputOptions {
                    min: Some(1.0),
                    max: Some(12.0),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscriptions = cx.update(|_, cx| {
            [
                cx.subscribe(&view, |view, event: &NumberInputChanged, cx| {
                    if event.0 == Some(12.0) {
                        view.update(cx, |view, cx| view.set_value(Some(10.0), cx));
                    }
                }),
                cx.subscribe(&view, move |_, event: &NumberInputCommitted, _| {
                    observed.borrow_mut().push(event.0);
                }),
            ]
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        editor.update(cx, |editor, cx| editor.set_value("20", cx));
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(10.0));
        assert_eq!(*commits.borrow(), [Some(10.0)]);
    }

    #[gpui::test]
    fn controller_large_step_from_empty_does_not_commit(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new("Quantity", None, NumberInputOptions::default(), window, cx)
        });
        let updates = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = updates.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &NumberInputUpdate, _| {
                observed.borrow_mut().push(*event);
            })
        });
        view.update(cx, |view, cx| {
            assert!(
                view.apply("increment", &[json!({"large": "yes"})], cx)
                    .is_err()
            );
            view.step(true, true, cx);
            view.commit(cx);
        });
        assert_eq!(
            *updates.borrow(),
            [NumberInputUpdate {
                value: Some(10.0),
                reason: NumberInputReason::Imperative,
                committed: false
            }]
        );
    }

    #[gpui::test]
    fn currency_name_field_can_edit_its_formatted_value(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Amount",
                Some(1.5),
                NumberInputOptions {
                    step: Some(0.01),
                    format: NumberFormatOptions {
                        style: NumberStyle::CurrencyName("JPY".into()),
                        ..NumberFormatOptions::new("ru")
                    },
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let (editor, shown) =
            view.read_with(cx, |view, _| (view.editor.clone(), view.displayed.clone()));
        assert_eq!(shown, "1,5 японские иены");
        editor.update(cx, |editor, cx| {
            editor.set_value(shown.replace("1,5", "2,5"), cx)
        });
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(2.5));
        view.update(cx, |view, cx| view.commit(cx));
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(2.5));
    }

    #[gpui::test]
    fn percent_steps_and_displays_a_fine_increment(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Rate",
                Some(0.12),
                NumberInputOptions {
                    format: NumberFormatOptions {
                        style: NumberStyle::Percent,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("ctrl-up alt-up alt-up");
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(0.122));
        assert_eq!(
            view.read_with(cx, |view, _| view.displayed.clone()),
            "12.2%"
        );
    }

    #[gpui::test]
    fn field_disabled_number_input_blocks_focus_agent_and_submission(cx: &mut TestAppContext) {
        let (control, cx) = cx.add_window_view(|window, cx| {
            NumberInput::new(
                "Quantity",
                Some(3.0),
                NumberInputOptions::default(),
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            control.update(cx, |control, cx| control.on_label_press(window, cx))
        });
        cx.update(|window, cx| assert!(control.read(cx).focus_handle(cx).is_focused(window)));
        control.update(cx, |control, cx| {
            control.edit("invalid", cx);
            assert!(control.inspect().editing);
            control.set_field_disabled(true, cx);
            assert!(control.inspect().actions.is_empty());
            assert!(!control.inspect().editing);
            assert!(control.restore(&json!(4.0), cx).is_err());
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
        });
        cx.simulate_keystrokes("tab right");
        cx.update(|window, cx| {
            control.update(cx, |control, cx| {
                control.on_label_press(window, cx);
                assert!(!control.focus_handle(cx).is_focused(window));
                control.set_field_disabled(false, cx);
                assert_eq!(control.form_values(), [FormValue::Text("3".into())]);
            })
        });
    }
}
