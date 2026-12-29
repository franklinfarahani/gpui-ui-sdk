#[cfg(test)]
use crate::forms::{FormValue, Violation};
use std::{rc::Rc, time::Duration};

use gpui::{
    App, Context, CursorStyle, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    HitboxBehavior, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, SharedString,
    Subscription, Task, TouchDragEvent, TouchPhase, Window,
    accesskit::{Action, ActionData, Role},
    canvas, div,
    prelude::*,
};

use serde_json::{Value, json};

use super::{
    ChangeCallback, CommitCallback, Details, NumberInputChangeOptions, NumberInputEvent,
    NumberInputOptions, NumberInputState, NumberInputValueChangeReason,
};
use crate::kernel::{Cause, ChangeReason, ChangeSource, InputEvent, dispatch, with_source};
use crate::number::{NumberFormatOptions, NumberStyle};
use crate::{
    agent::{Control, State},
    direct_manipulation::{
        BindRepeatOptions, HoldEnd, HoldInput, PressBinding, PressEvent, bind_repeat,
    },
    forms::FormControl,
    number::{NumberKey, NumberOrientation, StepRange},
    text::{TextChanged, TextInput},
};

/// Configuration for a numeric editor.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Settings {
    /// Inclusive minimum and grid origin. With no minimum the grid starts at zero.
    pub(super) min: Option<f64>,
    /// Inclusive maximum.
    pub(super) max: Option<f64>,
    /// Normal step. Defaults to one displayed unit.
    pub(super) step: Option<f64>,
    /// Page and Shift step. Defaults to ten normal steps.
    pub(super) large_step: Option<f64>,
    /// Alt step. Defaults to a tenth of the normal step.
    pub(super) small_step: Option<f64>,
    /// Format used to display and parse text.
    pub(super) format: NumberFormatOptions,
    /// Permit wheel stepping when the editor has focus.
    pub(super) wheel: bool,
    /// Disable the increment button independently of the editor.
    pub(super) increment_disabled: bool,
    /// Disable the decrement button independently of the editor.
    pub(super) decrement_disabled: bool,
    /// Block interaction.
    pub(super) disabled: bool,
    /// Keep the field focusable while preventing edits.
    pub(super) read_only: bool,
}

/// Availability and range state of an increment or decrement button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NumberButtonState {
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
struct NumberInputCommitted(pub Option<f64>);

/// A change or commit with the action that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct NumberInputUpdate {
    /// The new numeric value.
    pub value: Option<f64>,
    /// The action behind the update.
    pub reason: NumberInputValueChangeReason,
    /// True when the interaction has finished.
    pub committed: bool,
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
pub struct NumberInputBinding {
    label: SharedString,
    description: Option<SharedString>,
    options: Settings,
    field_disabled: bool,
    on_change: Option<ChangeCallback>,
    on_commit: Option<CommitCallback>,
    pending_details: Option<Details>,
    explicit_default: bool,
    required: bool,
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
    scrub_area: Option<(NumberOrientation, f32)>,
    scrub: Option<Scrub>,
    buttons: [Entity<PressBinding>; 2],
    pressing: bool,
    displayed: String,
    edited: bool,
    stepping_key: Option<String>,
    wheel_commit: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl std::fmt::Debug for NumberInputBinding {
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

impl NumberInputBinding {
    /// Builds an editor. Invalid bounds are ignored.
    pub(super) fn new(
        label: impl Into<SharedString>,
        value: Option<f64>,
        options: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (options, format, step, small_step, large_step) = normalize(options);
        let label = label.into();
        let value = value.filter(|n| n.is_finite());
        let displayed = format.format(value);
        let editor = cx.new(|cx| {
            let mut editor = TextInput::new(label.clone(), window, cx).bare();
            editor.set_value(displayed.clone(), cx);
            editor.set_disabled(options.disabled, cx);
            editor.set_read_only(options.read_only, cx);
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
                    on_step: Some(Rc::new(move |details, _, cx| {
                        let input = details;

                        let large = match input.event {
                            PressEvent::Mouse(event) | PressEvent::Tap(event) => {
                                event.modifiers.shift
                            }
                            PressEvent::Keyboard(event) => event.keystroke.modifiers.shift,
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
                                NumberInputValueChangeReason::IncrementPress
                            } else {
                                NumberInputValueChangeReason::DecrementPress
                            };
                            if !this.change_in(Some(target), reason, press_event(input.event), cx) {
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
                                // Canceling a repeat stops future steps. Steps already
                                // accepted still commit, without reclaiming lost focus.
                                // GPUI sends a tap as a mouse pair at touch release.
                                // A long press gave the owner time to accept the step.
                                let immediate = matches!(
                                    (details.input, details.event),
                                    (HoldInput::Touch, HoldEnd::MouseUp(_))
                                        | (HoldInput::Click, HoldEnd::Click)
                                        | (HoldInput::Keyboard, HoldEnd::KeyUp(_))
                                );
                                if let Some(pending) = &mut this.pending_details
                                    && let Some(event) = press_end(details.event)
                                {
                                    pending.event = Some(event);
                                }
                                this.finish_pending(immediate, cx);
                                if !details.canceled && matches!(details.input, HoldInput::Mouse) {
                                    this.focus.focus(window, cx);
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
            description: None,
            options,
            field_disabled: false,
            on_change: None,
            on_commit: None,
            pending_details: None,
            explicit_default: false,
            required: false,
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
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn with_scrub_area(mut self, orientation: NumberOrientation, pixels_per_step: f32) -> Self {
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
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn with_change_filter(mut self, accept: impl Fn(&NumberInputUpdate) -> bool + 'static) -> Self {
        self.change_filter = Some(Box::new(accept));
        self
    }

    /// Requires the owner to apply proposals with [`Self::set_controlled_value`].
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn with_controlled_value(mut self) -> Self {
        self.controlled = true;
        self
    }

    /// Applies the owner's value without emitting a proposal or snapping it to a step.
    pub fn set_controlled_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        self.controlled = true;
        if value.is_some_and(|value| !value.is_finite()) {
            return;
        }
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
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn set_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        if self.locked() || value.is_some_and(|n| !n.is_finite()) {
            return;
        }
        let value = value.map(|n| self.snap(n));
        self.controller_change(value, NumberInputValueChangeReason::Imperative, cx);
        self.show(cx);
    }

    /// Replaces the displayed number format while retaining the current value.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn set_format(&mut self, format: NumberFormatOptions, cx: &mut Context<Self>) {
        self.format = format.with_step_precision(precise_step(self.step, self.small_step));
        self.refresh_display(cx);
    }

    pub(super) fn is_disabled(&self) -> bool {
        self.options.disabled || self.field_disabled
    }

    pub(super) fn locked(&self) -> bool {
        self.is_disabled() || self.options.read_only
    }

    pub(super) fn sync(
        &mut self,
        options: &NumberInputOptions,
        label: SharedString,
        field_disabled: bool,
        cx: &mut Context<Self>,
    ) {
        let (settings, format, step, small_step, large_step) = normalize(options.native());
        let was_disabled = self.is_disabled();
        let was_locked = self.locked();
        let label_changed = label != self.label;
        let format_changed = format != self.format;
        self.label = label;
        self.options = settings;
        self.step = step;
        self.small_step = small_step;
        self.large_step = large_step;
        self.format = format;
        self.on_change.clone_from(&options.on_value_change);
        self.on_commit.clone_from(&options.on_value_commit);
        self.explicit_default = options.default_value.is_some();
        self.required = options.required;
        if let Some(initial) = options.default_value {
            self.initial = initial;
        }
        self.field_disabled = field_disabled;
        let disabled = self.is_disabled();
        let read_only = self.options.read_only;
        if label_changed || was_disabled != disabled || was_locked != self.locked() {
            let label = self.label.clone();
            self.editor.update(cx, |editor, cx| {
                editor.set_label(label, cx);
                editor.set_disabled(disabled, cx);
                editor.set_read_only(read_only, cx);
            });
        }
        if !was_locked && self.locked() {
            for button in &self.buttons {
                button.update(cx, PressBinding::clear);
            }
            self.pressing = false;
            self.scrub = None;
            self.stepping_key = None;
            self.pending = None;
            self.pending_details = None;
            self.show(cx);
        }
        self.controlled = options.value.is_some();
        if let Some(value) = options.value {
            self.set_controlled_value(value, cx);
        }
        if format_changed && !self.edited {
            self.refresh_display(cx);
        }
        let format = self.format.clone();
        let allow_negative = self.options.min.is_none_or(|min| min < 0.);
        self.editor.update(cx, |editor, _| {
            editor.on_value_change(move |value, details| {
                if details.reason == crate::text::TextChangeReason::InputChange
                    && !crate::number::is_partial_number(value, None, Some(&format), allow_negative)
                {
                    details.cancel();
                }
            });
        });
    }

    pub(super) fn label(&mut self, label: SharedString, cx: &mut Context<Self>) {
        if self.label != label {
            self.label = label.clone();
            self.editor
                .update(cx, |editor, cx| editor.set_label(label, cx));
        }
    }

    pub(super) fn describe(&mut self, description: Option<SharedString>, cx: &mut Context<Self>) {
        if self.description != description {
            self.description.clone_from(&description);
            self.editor
                .update(cx, |editor, cx| editor.set_described(description, cx));
        }
    }

    pub(super) fn projection(&self, required: bool) -> NumberInputState {
        NumberInputState {
            value: self.value,
            disabled: self.is_disabled(),
            read_only: self.options.read_only,
            required,
            scrubbing: self.scrub.is_some(),
            increment_bound: self.at_bound(true, self.step),
            decrement_bound: self.at_bound(false, self.step),
        }
    }

    pub(super) fn set_from_code(
        &mut self,
        value: Option<f64>,
        options: NumberInputChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        if value.is_some_and(|value| !value.is_finite()) {
            return false;
        }
        let next = value.map(|value| self.snap(value));
        let previous = self.value;
        let changed = self.code_change(next, options, cx);
        if self.value != previous {
            self.refresh_display(cx);
        }
        changed
    }

    pub(super) fn step_from_code(
        &mut self,
        increment: bool,
        large: bool,
        options: NumberInputChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = if increment {
            NumberKey::Up
        } else {
            NumberKey::Down
        };
        let Some(value) = self.key_target(key, large, false) else {
            return false;
        };
        let changed = self.code_change(Some(value), options, cx);
        self.refresh_display(cx);
        changed
    }

    fn code_change(
        &mut self,
        value: Option<f64>,
        options: NumberInputChangeOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        let pending = self.pending;
        let baseline = self.baseline;
        let details = self.pending_details.clone();
        let changed = self.change_in(
            value,
            options
                .reason
                .unwrap_or(NumberInputValueChangeReason::Imperative),
            options.event,
            cx,
        );
        self.pending = pending;
        self.baseline = baseline;
        self.pending_details = details;
        changed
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
            self.change(None, NumberInputValueChangeReason::InputChange, cx);
        } else if let Some(value) = self.format.parse(text)
            && clamp(&self.options, value) == value
        {
            self.change(Some(value), NumberInputValueChangeReason::InputChange, cx);
        }
        cx.notify();
    }

    fn change(
        &mut self,
        value: Option<f64>,
        reason: NumberInputValueChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        self.change_in(value, reason, None, cx)
    }

    fn change_in(
        &mut self,
        value: Option<f64>,
        reason: NumberInputValueChangeReason,
        event: Option<NumberInputEvent>,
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
        let source = event.as_ref().map_or_else(
            || match reason {
                NumberInputValueChangeReason::InputChange
                | NumberInputValueChangeReason::InputCommit
                | NumberInputValueChangeReason::StepKey => ChangeSource::Keyboard,
                NumberInputValueChangeReason::IncrementPress
                | NumberInputValueChangeReason::DecrementPress
                | NumberInputValueChangeReason::Wheel
                | NumberInputValueChangeReason::Scrub => ChangeSource::Mouse,
                _ => ChangeSource::Programmatic,
            },
            NumberInputEvent::source,
        );
        let details = Details {
            reason,
            event,
            source: ChangeReason::from(reason).source(Some(source), Cause::current()),
        };
        if self.on_change.as_ref().is_some_and(|callback| {
            dispatch(&value, details.clone(), |value, details| {
                callback(*value, details)
            })
        }) {
            return false;
        }
        self.pending_details = Some(details);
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

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn controller_change(
        &mut self,
        value: Option<f64>,
        reason: NumberInputValueChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let pending = self.pending;
        let baseline = self.baseline;
        let accepted = self.change(value, reason, cx);
        self.pending = pending;
        self.baseline = baseline;
        accepted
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
    pub(super) fn commit(&mut self, cx: &mut Context<Self>) {
        self.commit_in(None, cx);
    }

    fn commit_in(&mut self, event: Option<NumberInputEvent>, cx: &mut Context<Self>) {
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
            let changes_value =
                self.change_in(target, NumberInputValueChangeReason::InputCommit, event, cx);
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
                        if this.pending.is_some_and(|update| {
                            update.reason == NumberInputValueChangeReason::InputCommit
                        }) {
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
        let details = self.pending_details.take();
        if let Some(mut update) = self.pending.take() {
            if update.reason == NumberInputValueChangeReason::StepKey {
                self.stepping_key = None;
            }
            if !commit_proposal || !self.controlled {
                update.value = self.value;
            }
            if self.baseline != update.value {
                update.committed = true;
                if let Some(callback) = &self.on_commit
                    && let Some(details) = details
                {
                    with_source(details.source, || callback(update.value, &details));
                }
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
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
    fn step(&mut self, increment: bool, large: bool, cx: &mut Context<Self>) {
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
            self.controller_change(Some(value), NumberInputValueChangeReason::Imperative, cx);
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
    pub(super) fn button_state(&self, increment: bool) -> NumberButtonState {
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
        event: InputEvent,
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
            NumberOrientation::Horizontal => f32::from(delta.x),
            NumberOrientation::Vertical => -f32::from(delta.y),
        };
        let steps = (scrub.distance / pixels_per_step).trunc() as i32;
        if steps != 0 {
            scrub.distance %= pixels_per_step;
            if let Some(target) = self.scrub_target(steps, modifiers.shift, modifiers.alt) {
                self.change_in(
                    Some(target),
                    NumberInputValueChangeReason::Scrub,
                    Some(NumberInputEvent::Input(event)),
                    cx,
                );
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

    pub(super) fn scrub_surface(
        &self,
        orientation: NumberOrientation,
        pixels_per_step: f32,
        cx: &Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        if self.locked() {
            return None;
        }
        let pixels_per_step = if pixels_per_step.is_finite() && pixels_per_step > 0. {
            pixels_per_step
        } else {
            2.
        };
        let settings = (orientation, pixels_per_step);
        let vertical = orientation == NumberOrientation::Vertical;
        let movement = cx.listener(|this, event: &MouseMoveEvent, window, cx| {
            if !this.scrub.as_ref().is_some_and(|scrub| !scrub.touch) {
                return;
            }
            if event.pressed_button == Some(MouseButton::Left) {
                this.move_scrub(
                    event.position,
                    event.modifiers,
                    InputEvent::MouseMove(event.clone()),
                    cx,
                );
                cx.stop_propagation();
            } else {
                this.finish_scrub(true, window, cx);
            }
        });
        let release = cx.listener(|this, event: &MouseUpEvent, window, cx| {
            if event.button == MouseButton::Left
                && this.scrub.as_ref().is_some_and(|scrub| !scrub.touch)
            {
                if let Some(details) = &mut this.pending_details {
                    details.event =
                        Some(NumberInputEvent::Input(InputEvent::MouseUp(event.clone())));
                }
                this.finish_scrub(false, window, cx);
                cx.stop_propagation();
            }
        });
        let touch =
            cx.listener(
                move |this, event: &TouchDragEvent, window, cx| match event.phase {
                    TouchPhase::Started => {
                        if !this.scrub.as_ref().is_some_and(|scrub| scrub.touch) {
                            this.scrub_area = Some(settings);
                            this.start_scrub(event.start_position, true, window, cx);
                        }
                    }
                    _ if !this.scrub.as_ref().is_some_and(|scrub| scrub.touch) => {}
                    TouchPhase::Moved => this.move_scrub(
                        event.position,
                        window.modifiers(),
                        InputEvent::TouchDrag(event.clone()),
                        cx,
                    ),
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if let Some(details) = &mut this.pending_details {
                            details.event = Some(NumberInputEvent::Input(InputEvent::TouchDrag(
                                event.clone(),
                            )));
                        }
                        this.finish_scrub(event.phase == TouchPhase::Cancelled, window, cx);
                    }
                },
            );
        Some(
            div()
                .id("number-scrub-area")
                .debug_selector(|| "number-scrub-area".into())
                .relative()
                .cursor(if vertical {
                    CursorStyle::ResizeUpDown
                } else {
                    CursorStyle::ResizeLeftRight
                })
                .aria_label("Scrub value")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if !window.last_input_was_touch() {
                            this.scrub_area = Some(settings);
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
        self.change(Some(target), NumberInputValueChangeReason::Imperative, cx);
        self.show(cx);
        self.commit(cx);
    }
}

fn positive(value: Option<f64>) -> Option<f64> {
    value.filter(|n| n.is_finite() && *n > 0.0)
}

fn clamp(options: &Settings, value: f64) -> f64 {
    value
        .max(options.min.unwrap_or(f64::NEG_INFINITY))
        .min(options.max.unwrap_or(f64::INFINITY))
}

impl Focusable for NumberInputBinding {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FormControl for NumberInputBinding {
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

    #[cfg(test)]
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

    #[cfg(test)]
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
        if !self.controlled || self.explicit_default {
            self.change(self.initial, NumberInputValueChangeReason::Reset, cx);
        }
        self.pending = None;
        self.show(cx);
    }
}

impl Control for NumberInputBinding {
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
        state
            .properties
            .insert("disabled".into(), self.locked().into());
        state
            .properties
            .insert("readOnly".into(), self.options.read_only.into());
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
            if !self.change(value, NumberInputValueChangeReason::Restore, cx) {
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
        let target = self.agent_target(action, args, cx)?;
        self.apply_target(action, target, cx)
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let target = self.agent_target(action, args, cx)?;
        match self.apply_target(action, target, cx) {
            Ok(()) => Ok(None),
            Err(error) if matches!(action, "increment" | "decrement") && target.is_some() => {
                // A controlled owner or a veto followed by an owner write can fulfill
                // the request once the agent and editor no longer hold mutable borrows.
                let (send, receive) = futures_channel::oneshot::channel();
                let mut send = Some(send);
                let observe = cx.observe_self(move |input, _| {
                    if input.value == target
                        && let Some(send) = send.take()
                    {
                        _ = send.send(());
                    }
                });
                let delay = cx.background_executor().timer(Duration::from_secs(1));
                Ok(Some(cx.spawn(async move |_, _| {
                    use std::{future::Future, task::Poll};
                    let mut receive = std::pin::pin!(receive);
                    let mut delay = std::pin::pin!(delay);
                    let result = std::future::poll_fn(|cx| match receive.as_mut().poll(cx) {
                        Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
                        Poll::Ready(Err(_)) => Poll::Ready(Err("Number input was removed".into())),
                        Poll::Pending => delay.as_mut().poll(cx).map(|()| Err(error.clone())),
                    })
                    .await;
                    drop(observe);
                    result
                })))
            }
            Err(error) => Err(error),
        }
    }
}

impl NumberInputBinding {
    fn agent_target(&self, action: &str, args: &[Value], cx: &App) -> Result<Option<f64>, String> {
        if self.locked() || self.editor.read(cx).is_composing() {
            return Err("Number input is not editable".into());
        }
        Ok(match (action, args) {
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
        })
    }

    fn apply_target(
        &mut self,
        action: &str,
        target: Option<f64>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if action == "setValue" && target == self.value {
            return Ok(());
        }
        let previous = self.value;
        let pending = self.pending.take();
        let baseline = self.baseline;
        let details = self.pending_details.take();
        let accepted = (action == "setValue" || target.is_some())
            && self.change(target, NumberInputValueChangeReason::Imperative, cx);
        if accepted && (self.value != previous || self.controlled && action == "setValue") {
            self.finish_pending(true, cx);
        }
        self.pending = pending;
        self.baseline = baseline;
        self.pending_details = details;
        if accepted && self.controlled && action == "setValue" {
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
        Ok(())
    }
}

impl EventEmitter<NumberInputChanged> for NumberInputBinding {}
impl EventEmitter<NumberInputCommitted> for NumberInputBinding {}
impl EventEmitter<NumberInputUpdate> for NumberInputBinding {}

impl NumberInputBinding {
    pub(super) fn control(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        form: std::rc::Weak<crate::kernel::PrimitiveInstance<crate::form::FormApi>>,
    ) -> gpui::Stateful<gpui::Div> {
        if self.is_disabled() && self.focus.is_focused(window) {
            window.blur(cx);
        }
        let mut control = div()
            .id("number-input")
            .role(Role::SpinButton)
            .aria_label(self.label.clone())
            .aria_value(self.displayed.clone())
            .aria_numeric_value_step(self.step)
            .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if !this.focus.is_focused(window)
                    || this.pressing
                    || this.scrub.is_some()
                    || this.locked()
                    || this.editor.read(cx).is_composing()
                {
                    return;
                }
                let key = &event.keystroke;
                if key.key == "enter" {
                    if key.modifiers.modified() || window.default_prevented() {
                        #[cfg(target_family = "wasm")]
                        if form.strong_count() > 0 {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    cx.stop_propagation();
                    if event.is_held {
                        return;
                    }
                    this.commit_in(
                        Some(NumberInputEvent::Input(InputEvent::Key(event.clone()))),
                        cx,
                    );
                    if let Some(form) = form.upgrade() {
                        window.defer(cx, move |window, cx| form.submit_implicitly(window, cx));
                    }
                } else if let Some(target) = number_key(key).and_then(|number| {
                    this.key_target(number, key.modifiers.shift, key.modifiers.alt)
                }) {
                    this.change_in(
                        Some(target),
                        NumberInputValueChangeReason::StepKey,
                        Some(NumberInputEvent::Input(InputEvent::Key(event.clone()))),
                        cx,
                    );
                    this.show(cx);
                    this.stepping_key = Some(key.key.clone());
                    cx.stop_propagation();
                }
            }))
            .capture_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if this.stepping_key.as_ref() == Some(&event.keystroke.key) {
                    this.stepping_key = None;
                    if this.pending.is_some_and(|update| {
                        update.reason == NumberInputValueChangeReason::StepKey
                    }) {
                        if let Some(details) = &mut this.pending_details {
                            details.event = Some(NumberInputEvent::KeyUp(event.clone()));
                        }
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
                {
                    this.change_in(
                        Some(target),
                        NumberInputValueChangeReason::Wheel,
                        Some(NumberInputEvent::Wheel(event.clone())),
                        cx,
                    );
                    this.show(cx);
                }
                if let Some(details) = &mut this.pending_details
                    && details.reason == NumberInputValueChangeReason::Wheel
                {
                    details.event = Some(NumberInputEvent::Wheel(event.clone()));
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
        if let Some(description) = &self.description {
            control = control.aria_description(description.clone());
        }
        let (disabled, read_only, required) =
            (self.is_disabled(), self.options.read_only, self.required);
        if disabled || read_only || required {
            control = control.a11y_synthetic_children(move |tree| {
                let node = tree.parent_node();
                if disabled {
                    node.set_disabled();
                }
                if read_only {
                    node.set_read_only();
                }
                if required {
                    node.set_required();
                }
            });
        }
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
        control.child(self.editor.clone())
    }

    pub(super) fn button(
        &self,
        increment: bool,
        name: &'static str,
        label: Option<SharedString>,
        child: impl IntoElement,
        cx: &App,
    ) -> gpui::AnyElement {
        let binding = &self.buttons[usize::from(increment)];
        if !self.button_state(increment).disabled || binding.read(cx).holding() {
            PressBinding::element_tab_stop(
                binding,
                name,
                child,
                false,
                Some(label.unwrap_or_else(|| name.into())),
                cx,
            )
        } else {
            child.into_any_element()
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
impl gpui::Render for NumberInputBinding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let control = self
            .control(window, cx, std::rc::Weak::new())
            .w(gpui::px(120.))
            .h(gpui::px(28.))
            .debug_selector(|| "number-test-control".into());
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(
                self.scrub_area
                    .and_then(|(orientation, pixels)| self.scrub_surface(orientation, pixels, cx))
                    .map(|part| part.child("Scrub")),
            )
            .child(
                self.button(
                    false,
                    "Decrease",
                    None,
                    div()
                        .debug_selector(|| "Decrease".into())
                        .size(gpui::px(24.))
                        .child("−"),
                    cx,
                ),
            )
            .child(control)
            .child(
                self.button(
                    true,
                    "Increase",
                    None,
                    div()
                        .debug_selector(|| "Increase".into())
                        .size(gpui::px(24.))
                        .child("+"),
                    cx,
                ),
            )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number_input")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn mounted_number_rejects_non_numeric_input_and_has_one_tab_stop(cx: &mut TestAppContext) {
        use super::super::{
            NumberInput, NumberInputControl, NumberInputController, NumberInputDecrement,
            NumberInputIncrement, create_number_input_controller,
        };
        struct View(NumberInputController, FocusHandle);
        impl gpui::Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(
                        NumberInput::new()
                            .controller(self.0.clone())
                            .min(0.)
                            .child(NumberInputDecrement::new().child("−"))
                            .child(NumberInputControl::new().aria_label("Value"))
                            .child(NumberInputIncrement::new().child("+")),
                    )
                    .child(div().id("after-number").track_focus(&self.1).child("After"))
            }
        }
        let controller = create_number_input_controller();
        let (view, cx) =
            cx.add_window_view(|_, cx| View(controller.clone(), cx.focus_handle().tab_stop(true)));
        cx.run_until_parked();
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_input("a-");
        let binding = controller.binding().expect("number is mounted");
        assert_eq!(
            binding.read_with(cx, |native, _| native.displayed.clone()),
            ""
        );
        cx.simulate_input("12");
        assert_eq!(controller.get_value(), Some(12.));
        cx.update(|window, cx| {
            window.focus_next(cx);
            assert!(view.read(cx).1.is_focused(window));
            window.focus_prev(cx);
            assert!(binding.read(cx).focus_handle(cx).is_focused(window));
        });
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn controlled_stepper_touch_commits_before_the_owner_returns_its_value(
        cx: &mut TestAppContext,
    ) {
        use gpui::{TouchEvent, TouchId};
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new("Quantity", Some(4.0), Settings::default(), window, cx)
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
            [(Some(5.0), NumberInputValueChangeReason::IncrementPress)]
        );
        view.update(cx, |view, cx| view.set_controlled_value(Some(5.0), cx));
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(5.0));
        assert_eq!(commits.borrow().len(), 1);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn controlled_stepper_hold_commits_only_a_value_the_owner_accepted(app: &mut TestAppContext) {
        use gpui::{TouchEvent, TouchId};

        for end in [TouchPhase::Cancelled, TouchPhase::Ended] {
            for accept in [false, true] {
                let clock = app.executor();
                let (view, cx) = app.add_window_view(|window, cx| {
                    NumberInputBinding::new("Quantity", Some(4.), Settings::default(), window, cx)
                        .with_controlled_value()
                });
                let events = Rc::new(std::cell::RefCell::new(Vec::new()));
                let seen = events.clone();
                let _observe = cx.update(|_, cx| {
                    cx.subscribe(&view, move |_, update: &NumberInputUpdate, _| {
                        seen.borrow_mut().push((update.value, update.committed));
                    })
                });
                let position = cx.debug_bounds("Increase").unwrap().center();
                let touch = |phase| TouchEvent {
                    id: TouchId(1),
                    phase,
                    position,
                    ..Default::default()
                };
                cx.simulate_event(touch(TouchPhase::Started));
                cx.run_until_parked();
                clock.advance_clock(Duration::from_millis(500));
                cx.run_until_parked();
                assert_eq!(*events.borrow(), [(Some(5.), false)]);
                if accept {
                    view.update(cx, |view, cx| view.set_controlled_value(Some(5.), cx));
                }
                cx.simulate_event(touch(end));
                clock.advance_clock(Duration::from_secs(1));
                cx.run_until_parked();
                if accept {
                    assert_eq!(*events.borrow(), [(Some(5.), false), (Some(5.), true)]);
                } else {
                    assert_eq!(*events.borrow(), [(Some(5.), false)], "{end:?}");
                }
            }
        }
    }

    #[gpui::test]
    fn formatted_numbers_submit_as_raw_values_and_can_change_format(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Amount",
                Some(1234.5),
                Settings {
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
            NumberInputBinding::new("Amount", Some(19.99), Settings::default(), window, cx)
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
                NumberInputBinding::new(
                    "Amount",
                    value,
                    Settings {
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
                let state = view.inspect();
                assert_eq!(state.properties["disabled"], disabled || read_only);
                assert_eq!(state.properties["readOnly"], read_only);
                assert_eq!(state.actions.is_empty(), disabled || read_only);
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
                NumberInputBinding::new(
                    "Share",
                    None,
                    Settings {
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
            NumberInputBinding::new(
                "Amount",
                Some(3.0),
                Settings {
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
            NumberInputBinding::new(
                "Amount",
                Some(1.0),
                Settings {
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
                NumberInputBinding::new(
                    "Amount",
                    None,
                    Settings {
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
            NumberInputBinding::new("Quantity", Some(4.0), Settings::default(), window, cx)
                .with_scrub_area(NumberOrientation::Vertical, 2.0)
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
            NumberInputBinding::new(
                "Amount",
                Some(3.0),
                Settings {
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
    fn imperative_noop_or_veto_keeps_the_number_draft(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Amount",
                Some(3.0),
                Settings {
                    max: Some(10.0),
                    ..Default::default()
                },
                window,
                cx,
            )
            .with_change_filter(|_| false)
        });
        let editor = view.read_with(cx, |view, _| view.editor.clone());
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| editor.set_value("70", cx));
        view.update(cx, |input, cx| {
            assert!(input.edited);
            assert!(!input.set_from_code(Some(3.0), Default::default(), cx));
            assert!(!input.set_from_code(Some(6.0), Default::default(), cx));
            assert!(input.edited);
        });
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.value().to_owned()),
            "70"
        );
    }

    #[gpui::test]
    fn a_change_listener_that_commits_the_editor_keeps_the_stepped_value(cx: &mut TestAppContext) {
        for (text, expected) in [("-", 5.0), ("", 1.0), ("4", 5.0)] {
            let (view, cx) = cx.add_window_view(|window, cx| {
                NumberInputBinding::new(
                    "Amount",
                    Some(4.0),
                    Settings {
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
                    if event.reason == NumberInputValueChangeReason::StepKey && !event.committed {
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
            NumberInputBinding::new("Quantity", Some(4.0), Settings::default(), window, cx)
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
            [(Some(6.0), NumberInputValueChangeReason::InputChange); 2]
        );
    }

    #[gpui::test]
    fn form_reset_and_registered_actions_share_the_editor_value(cx: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Quantity",
                Some(2.0),
                Settings {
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
        let step = AgentStep {
            r#ref: target,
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
            NumberInputBinding::new("Quantity", Some(2.0), Settings::default(), window, cx)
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
                reason: NumberInputValueChangeReason::IncrementPress,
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
            child: Entity<NumberInputBinding>,
            cancel: Rc<Cell<bool>>,
        }

        impl gpui::Render for WheelParent {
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
                NumberInputBinding::new(
                    "Quantity",
                    Some(5.0),
                    Settings {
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
        let position = cx.debug_bounds("number-test-control").unwrap().center();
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
                reason: NumberInputValueChangeReason::Wheel,
                committed: false
            }]
        );
        view.update(cx, |input, cx| {
            input.set_format(NumberFormatOptions::new("de"), cx)
        });
        view.update(cx, |input, cx| {
            assert!(!input.set_from_code(Some(6.0), Default::default(), cx));
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(300));
        while clock.tick() {}
        assert_eq!(
            updates.borrow().last(),
            Some(&NumberInputUpdate {
                value: Some(6.0),
                reason: NumberInputValueChangeReason::Wheel,
                committed: true
            })
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn scrub_accumulates_distance_and_commits_on_release_outside(cx: &mut TestAppContext) {
        use gpui::{Modifiers, point, px};

        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new("Quantity", Some(2.0), Settings::default(), window, cx)
                .with_scrub_area(NumberOrientation::Horizontal, 2.0)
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
                (Some(4.0), NumberInputValueChangeReason::Scrub, false),
                (Some(4.1), NumberInputValueChangeReason::Scrub, false),
                (Some(14.0), NumberInputValueChangeReason::Scrub, false)
            ]
        );
        cx.simulate_mouse_up(outside, MouseButton::Left, shift);
        assert_eq!(
            updates.borrow().last(),
            Some(&(Some(14.0), NumberInputValueChangeReason::Scrub, true))
        );
        assert!(!view.read_with(cx, |view, _| view.inspect().editing));
        assert!(!cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
    }

    #[gpui::test]
    fn controlled_enter_commits_clamped_proposal_before_owner_update(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Quantity",
                Some(4.0),
                Settings {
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
                (Some(12.0), NumberInputValueChangeReason::InputCommit),
                (Some(1.0), NumberInputValueChangeReason::InputCommit),
            ]
        );
    }

    #[gpui::test]
    fn controlled_button_activation_commits_before_owner_update(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Quantity",
                Some(4.0),
                Settings {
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
            [(Some(5.0), NumberInputValueChangeReason::IncrementPress)]
        );
        assert_eq!(view.read_with(cx, |view, _| view.value()), Some(4.0));
        view.update(cx, |view, cx| view.set_controlled_value(Some(5.0), cx));
        decrement.update_in(cx, |button, window, cx| button.activate(window, cx));
        assert_eq!(
            *commits.borrow(),
            [
                (Some(5.0), NumberInputValueChangeReason::IncrementPress),
                (Some(4.0), NumberInputValueChangeReason::DecrementPress)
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
            NumberInputBinding::new(
                "Price",
                Some(5.0),
                Settings {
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
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Price",
                Some(10.0),
                Settings {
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
        let step = |action: &str| AgentStep {
            r#ref: target.clone(),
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
            NumberInputBinding::new("Quantity", Some(2.0), Settings::default(), window, cx)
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
            NumberInputBinding::new(
                "Quantity",
                Some(5.0),
                Settings {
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
                    reason: NumberInputValueChangeReason::InputChange,
                    committed: false
                },
                NumberInputUpdate {
                    value: Some(10.0),
                    reason: NumberInputValueChangeReason::InputCommit,
                    committed: false
                },
                NumberInputUpdate {
                    value: Some(10.0),
                    reason: NumberInputValueChangeReason::InputCommit,
                    committed: true
                },
            ]
        );
    }

    #[gpui::test]
    fn text_commit_uses_a_replacement_written_by_a_change_listener(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Quantity",
                Some(4.0),
                Settings {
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
            NumberInputBinding::new("Quantity", None, Settings::default(), window, cx)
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
                reason: NumberInputValueChangeReason::Imperative,
                committed: false
            }]
        );
    }

    #[gpui::test]
    fn currency_name_field_can_edit_its_formatted_value(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            NumberInputBinding::new(
                "Amount",
                Some(1.5),
                Settings {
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
        assert_eq!(shown, "1,5 японской иены");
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
            NumberInputBinding::new(
                "Rate",
                Some(0.12),
                Settings {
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
            NumberInputBinding::new("Quantity", Some(3.0), Settings::default(), window, cx)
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

fn number_key(key: &gpui::Keystroke) -> Option<NumberKey> {
    if key.modifiers.control || key.modifiers.platform || key.modifiers.function {
        return None;
    }
    crate::number::read_key(&key.key)
}

fn precise_step(step: f64, small_step: f64) -> f64 {
    use crate::number::decimals_of;
    if decimals_of(small_step) > decimals_of(step) {
        small_step
    } else {
        step
    }
}

fn normalize(mut options: Settings) -> (Settings, NumberFormatOptions, f64, f64, f64) {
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
        .with_step_precision(precise_step(step, small_step));

    (options, format, step, small_step, large_step)
}

fn press_event(event: &PressEvent) -> Option<NumberInputEvent> {
    match event {
        PressEvent::Mouse(event) => Some(NumberInputEvent::Input(InputEvent::MouseDown(
            event.clone(),
        ))),
        PressEvent::Tap(event) => Some(NumberInputEvent::Tap(event.clone())),
        PressEvent::Touch(event) => Some(NumberInputEvent::LongPress(event.clone())),
        PressEvent::Keyboard(event) => {
            Some(NumberInputEvent::Input(InputEvent::Key(event.clone())))
        }
        PressEvent::Click => None,
    }
}

fn press_end(event: &HoldEnd) -> Option<NumberInputEvent> {
    match event {
        HoldEnd::MouseMove(event) => Some(NumberInputEvent::Input(InputEvent::MouseMove(
            event.clone(),
        ))),
        HoldEnd::MouseUp(event) => {
            Some(NumberInputEvent::Input(InputEvent::MouseUp(event.clone())))
        }
        HoldEnd::Touch(event) => Some(NumberInputEvent::LongPress(event.clone())),
        HoldEnd::KeyUp(event) => Some(NumberInputEvent::KeyUp(event.clone())),
        _ => None,
    }
}
