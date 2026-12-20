use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, HitboxBehavior, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    SharedString, TouchDragEvent, TouchPhase, Window,
    accesskit::{Action, ActionData, Orientation, Role},
    canvas, div, fill, point,
    prelude::*,
    px, relative, rgb, size,
};

use serde_json::{Value, json};

use super::number_key;
use crate::number::{NumberFormatOptions, parse_range};
use crate::{
    agent::{Control, State},
    forms::{FormControl, FormValue, Violation},
    number::{NumberKey, NumberKeys, NumberScale, StepRange, TrackDirection},
};

/// Presentation and interaction options for a multi-thumb range slider.
#[derive(Clone, Debug, Default)]
pub struct RangeSliderOptions {
    /// Numeric distance to keep between neighboring thumbs.
    pub minimum_gap: f64,
    /// Step size for Page Up, Page Down and Shift with an arrow.
    pub large_step: Option<f64>,
    /// Direction in which the value increases.
    pub direction: TrackDirection,
    /// Keep the thumb edges inside the track at the endpoints.
    pub edge_aligned: bool,
    /// Number format for thumb values.
    pub format: NumberFormatOptions,
    /// Disable all interaction.
    pub disabled: bool,
    /// Keep thumbs focusable while preventing changes.
    pub read_only: bool,
}

/// The ordered values after a range change.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeSliderChanged(pub Vec<f64>);

/// The final values after a pointer gesture or a keyboard or accessibility action.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeSliderCommitted(pub Vec<f64>);

#[derive(Debug)]
enum Press {
    Thumb(usize),
    Stack {
        first: usize,
        last: usize,
        value: f64,
    },
}

#[derive(Debug)]
struct Drag {
    touch: bool,
    press: Press,
    start: Vec<f64>,
}

/// A focusable slider whose thumbs move independently within their neighbor bounds.
#[derive(Debug)]
pub struct RangeSlider {
    label: SharedString,
    range: StepRange,
    scale: NumberScale,
    values: Vec<f64>,
    initial: Vec<f64>,
    labels: Vec<SharedString>,
    options: RangeSliderOptions,
    field_disabled: bool,
    focus: Vec<FocusHandle>,
    root_focus: FocusHandle,
    drag: Option<Drag>,
    keyboard_start: Option<Vec<f64>>,
    blur: Vec<gpui::Subscription>,
    activation: Option<gpui::Subscription>,
}

impl RangeSlider {
    /// Builds an ordered range slider. Each value is clamped and snapped to the supplied grid.
    pub fn new(
        label: impl Into<SharedString>,
        range: StepRange,
        values: impl IntoIterator<Item = f64>,
        options: RangeSliderOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        let range = range.bounded();
        let values = normalize(range, values, options.minimum_gap);
        let focus = (0..values.len())
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            label: label.into(),
            range,
            scale: NumberScale::Linear,
            initial: values.clone(),
            values,
            labels: Vec::new(),
            options,
            field_disabled: false,
            focus,
            root_focus: cx.focus_handle(),
            drag: None,
            keyboard_start: None,
            blur: Vec::new(),
            activation: None,
        }
    }

    /// Applies the same scale to the displayed thumb and pointer input.
    #[must_use]
    pub fn with_scale(mut self, scale: NumberScale) -> Self {
        self.scale = scale;
        self
    }

    /// Supplies individual accessible labels in ascending thumb order.
    #[must_use]
    pub fn with_thumb_labels(mut self, labels: impl IntoIterator<Item = SharedString>) -> Self {
        self.labels = labels.into_iter().collect();
        self
    }

    /// Returns the ordered values.
    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Updates the numeric range, keeping thumb values inside the new bounds.
    pub fn set_range(&mut self, range: StepRange, cx: &mut Context<Self>) {
        let range = range.bounded();
        self.range = range;
        let values = normalize(range, self.values.iter().copied(), self.options.minimum_gap);
        self.drag = None;
        self.keyboard_start = None;
        self.replace(values, cx);
        cx.notify();
    }

    /// Replaces the values, clamping, snapping and sorting them.
    pub fn set_values(
        &mut self,
        values: impl IntoIterator<Item = f64>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.locked() {
            return false;
        }
        self.replace_all(normalize(self.range, values, self.options.minimum_gap), cx);
        true
    }

    fn replace_all(&mut self, values: Vec<f64>, cx: &mut Context<Self>) {
        self.focus.truncate(values.len());
        self.focus
            .extend((self.focus.len()..values.len()).map(|_| cx.focus_handle().tab_stop(true)));
        let was_dragging = self.drag.take().is_some();
        let was_stepping = self.keyboard_start.take().is_some();
        self.replace(values, cx);
        if was_dragging || was_stepping {
            cx.notify();
        }
    }

    fn replace(&mut self, values: Vec<f64>, cx: &mut Context<Self>) {
        if self.values != values {
            self.values = values;
            cx.emit(RangeSliderChanged(self.values.clone()));
            cx.notify();
        }
    }

    /// Changes whether the thumbs accept interaction while retaining keyboard focus.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.options.read_only = read_only;
        if read_only {
            self.finish_drag(cx);
            self.finish_keys(cx);
        }
        cx.notify();
    }

    /// Changes whether the thumbs are disabled.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.options.disabled = disabled;
        if !was_disabled && self.is_disabled() {
            self.finish_drag(cx);
            self.finish_keys(cx);
        }
        cx.notify();
    }

    /// Returns the reachable neighbor bounds for a thumb.
    #[must_use]
    pub fn thumb_bounds(&self, index: usize) -> Option<(f64, f64)> {
        self.values.get(index)?;
        let (min, _) = self.range.bounds();
        let max = self.range.max_on_grid();
        let gap = effective_gap(self.range, self.values.len(), self.options.minimum_gap);
        let before = index
            .checked_sub(1)
            .map_or(min, |before| self.values[before]);
        let after = self.values.get(index + 1).copied().unwrap_or(max);
        let lower = index
            .checked_sub(1)
            .map_or(min, |_| self.range.snap(before + gap))
            .min(after);
        let upper = self
            .values
            .get(index + 1)
            .map_or(max, |_| self.range.snap(after - gap))
            .max(lower);
        Some((lower, upper))
    }

    fn is_disabled(&self) -> bool {
        self.options.disabled || self.field_disabled
    }

    fn locked(&self) -> bool {
        self.is_disabled() || self.options.read_only
    }

    /// Moves a thumb between its neighbors, returning whether its value changed.
    pub fn move_thumb(&mut self, index: usize, target: f64, cx: &mut Context<Self>) -> bool {
        if self.locked() {
            return false;
        }
        let Some((min, max)) = self.thumb_bounds(index) else {
            return false;
        };
        let target = self.range.snap(target).clamp(min, max);
        if self.values[index] == target {
            return false;
        }
        self.values[index] = target;
        cx.emit(RangeSliderChanged(self.values.clone()));
        cx.notify();
        true
    }

    fn key(&mut self, index: usize, key: NumberKey, shift: bool, cx: &mut Context<Self>) -> bool {
        let Some((min, max)) = self.thumb_bounds(index) else {
            return false;
        };
        if self.locked() {
            return false;
        }
        let target = match key {
            NumberKey::Home => min,
            NumberKey::End => max,
            _ => {
                let Some(target) = self.range.key_target(
                    self.values[index],
                    key,
                    NumberKeys {
                        direction: self.options.direction,
                        shift,
                        large_step: self.options.large_step,
                        ..Default::default()
                    },
                ) else {
                    return false;
                };
                target
            }
        };
        if self.keyboard_start.is_none() {
            self.keyboard_start = Some(self.values.clone());
        }
        self.move_thumb(index, target, cx);
        true
    }

    fn finish_keys(&mut self, cx: &mut Context<Self>) {
        if let Some(start) = self.keyboard_start.take() {
            if start != self.values {
                cx.emit(RangeSliderCommitted(self.values.clone()));
            }
            cx.notify();
        }
    }

    fn change_and_commit(&mut self, index: usize, target: f64, cx: &mut Context<Self>) {
        if self.move_thumb(index, target, cx) {
            cx.emit(RangeSliderCommitted(self.values.clone()));
        }
    }

    fn vertical(&self) -> bool {
        self.options.direction == TrackDirection::BottomToTop
    }

    fn inset(&self) -> Pixels {
        if self.options.edge_aligned {
            px(7.0)
        } else {
            px(0.0)
        }
    }

    fn fraction(&self, value: f64) -> f32 {
        let fraction = self.range.fraction_of(value, self.scale) as f32;
        if self.options.direction == TrackDirection::LeftToRight {
            fraction
        } else {
            1.0 - fraction
        }
    }

    fn pointer(&self, point: Point<Pixels>, bounds: Bounds<Pixels>) -> f64 {
        let (offset, length) = if self.vertical() {
            (point.y - bounds.top(), bounds.size.height)
        } else {
            (point.x - bounds.left(), bounds.size.width)
        };
        let inset = self.inset().min(length / 2.0);
        let (min, max) = self.range.bounds();
        let continuous = StepRange::new(min, max, 0.0).unwrap_or(self.range);
        continuous.scaled_pointer_target(
            f64::from(offset - inset),
            f64::from(length - inset * 2.0),
            self.options.direction,
            self.scale,
        )
    }

    fn start_press(
        &mut self,
        target: f64,
        touch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.locked()
            || (touch && window.default_prevented())
            || self.drag.as_ref().is_some_and(|drag| drag.touch)
        {
            return false;
        }
        let replacing = self.drag.is_some() || self.keyboard_start.is_some();
        self.finish_drag(cx);
        self.finish_keys(cx);
        if replacing {
            cx.defer_in(window, move |this, window, cx| {
                if !this.locked() && this.drag.is_none() {
                    this.begin_press(target, touch, window, cx);
                }
            });
            return true;
        }
        self.begin_press(target, touch, window, cx)
    }

    fn begin_press(
        &mut self,
        target: f64,
        touch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(press) = thumb_for_press(&self.values, target) else {
            return false;
        };
        let start = self.values.clone();
        if let Press::Thumb(index) = press {
            self.focus[index].focus(window, cx);
            self.move_thumb(index, target, cx);
        }
        self.drag = Some(Drag {
            touch,
            press,
            start,
        });
        cx.notify();
        true
    }

    fn drag_to(&mut self, target: f64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let index = match drag.press {
            Press::Thumb(index) => index,
            Press::Stack { first, last, value } => {
                let index = if target < value {
                    first
                } else if target > value {
                    last
                } else {
                    return;
                };
                drag.press = Press::Thumb(index);
                self.focus[index].focus(window, cx);
                index
            }
        };
        self.move_thumb(index, target, cx);
    }

    fn release_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Drag {
            press: Press::Stack { first, .. },
            ..
        }) = &self.drag
        {
            self.focus[*first].focus(window, cx);
        }
        self.finish_drag(cx);
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            cx.notify();
            if drag.start != self.values {
                cx.emit(RangeSliderCommitted(self.values.clone()));
            }
        }
    }
}

fn effective_gap(range: StepRange, count: usize, requested: f64) -> f64 {
    if count < 2 || !requested.is_finite() {
        return 0.;
    }
    let step = range.step_size();
    let max = (range.max_on_grid() - range.bounds().0) / (count - 1) as f64;
    if step == 0. {
        return requested.clamp(0., max);
    }
    let ticks = requested.max(0.) / step;
    let needed = if (ticks - ticks.round()).abs() < f64::EPSILON * ticks * 4. {
        ticks.round()
    } else {
        ticks.ceil()
    };
    needed.min((max / step + 1e-10).floor()) * step
}

fn normalize(range: StepRange, values: impl IntoIterator<Item = f64>, requested: f64) -> Vec<f64> {
    let mut values = values
        .into_iter()
        .map(|value| range.snap(value))
        .collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    let gap = effective_gap(range, values.len(), requested);
    let mut upper = range.max_on_grid();
    for i in (0..values.len()).rev() {
        let lower = range.snap(range.bounds().0 + gap * i as f64);
        values[i] = values[i].min(upper).max(lower);
        upper = range.snap(values[i] - gap);
    }
    values
}

fn thumb_for_press(values: &[f64], target: f64) -> Option<Press> {
    let (index, &value) = values
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - target).abs().total_cmp(&(*b - target).abs()))?;
    let first = values.partition_point(|n| *n < value);
    let end = values.partition_point(|n| *n <= value);
    if end - first == 1 {
        return Some(Press::Thumb(index));
    }
    let last = end - 1;
    Some(if target < value {
        Press::Thumb(first)
    } else if target > value {
        Press::Thumb(last)
    } else {
        Press::Stack { first, last, value }
    })
}

impl FormControl for RangeSlider {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.field_disabled = disabled;
        let effective = self.is_disabled();
        if effective == was_disabled {
            return;
        }
        if effective {
            self.finish_drag(cx);
            self.finish_keys(cx);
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
        let value = self
            .values
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join("/");
        vec![FormValue::Text(value.into())]
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.replace_all(
            normalize(
                self.range,
                self.initial.iter().copied(),
                self.options.minimum_gap,
            ),
            cx,
        );
    }
}

impl Control for RangeSlider {
    fn name(&self) -> (&str, &str) {
        ("slider", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State::writable(json!(self.values));
        let (min, max) = self.range.bounds();
        state.properties.insert("min".into(), json!(min));
        state.properties.insert("max".into(), json!(max));
        if self.locked() {
            state.actions.clear();
        }
        state.editing = self.drag.is_some() || self.keyboard_start.is_some();
        state
    }

    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        if self.field_disabled {
            return Err("Slider is not editable".into());
        }
        let values = match value {
            Value::String(text) => parse_range(text),
            Value::Array(values) => values.iter().map(Value::as_f64).collect(),
            Value::Number(value) => value.as_f64().map(|value| vec![value]),
            _ => None,
        }
        .filter(|values: &Vec<f64>| !values.is_empty())
        .ok_or("Expected saved slider values")?;
        self.keyboard_start = None;
        self.replace_all(normalize(self.range, values, self.options.minimum_gap), cx);
        Ok(())
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [Value::Array(values)]) = (action, args) else {
            return Err("Expected setValue with an array of numbers".into());
        };
        let values = values
            .iter()
            .map(Value::as_f64)
            .collect::<Option<Vec<_>>>()
            .ok_or("Expected an array of numbers")?;
        let (min, max) = self.range.bounds();
        if values.iter().any(|value| !(min..=max).contains(value)) {
            return Err("Slider value is out of range".into());
        }
        if !self.set_values(values, cx) {
            return Err("Slider is not editable".into());
        }
        Ok(())
    }
}

impl Focusable for RangeSlider {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.first().unwrap_or(&self.root_focus).clone()
    }
}

impl EventEmitter<RangeSliderChanged> for RangeSlider {}
impl EventEmitter<RangeSliderCommitted> for RangeSlider {}

impl Render for RangeSlider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.is_disabled()
            && (self.root_focus.is_focused(window)
                || self.focus.iter().any(|f| f.is_focused(window)))
        {
            window.blur(cx);
        }
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.finish_drag(cx);
                    this.finish_keys(cx);
                }
            }));
        }
        self.blur.truncate(self.focus.len());
        for focus in &self.focus[self.blur.len()..] {
            self.blur
                .push(cx.on_blur(focus, window, |this, _, cx| this.finish_keys(cx)));
        }
        let vertical = self.vertical();
        let inset = self.inset();
        let (min, _) = self.range.bounds();
        let step = self.range.step_size();
        let formatter = self.options.format.clone().with_step_precision(step);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let layout_bounds = bounds.clone();
        let move_bounds = bounds.clone();
        let motion = cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
            if !this.drag.as_ref().is_some_and(|drag| !drag.touch) {
                return;
            }
            if event.pressed_button == Some(MouseButton::Left) {
                this.drag_to(this.pointer(event.position, move_bounds.get()), window, cx);
                cx.stop_propagation();
            } else {
                this.finish_drag(cx);
            }
        });
        let release = cx.listener(|this, event: &MouseUpEvent, window, cx| {
            if event.button == MouseButton::Left
                && this.drag.as_ref().is_some_and(|drag| !drag.touch)
            {
                this.release_drag(window, cx);
            }
        });
        let touch_bounds = bounds.clone();
        let touch =
            cx.listener(
                move |this, event: &TouchDragEvent, window, cx| match event.phase {
                    TouchPhase::Started => {
                        let target = this.pointer(event.start_position, touch_bounds.get());
                        if this.start_press(target, true, window, cx) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                    _ if !this.drag.as_ref().is_some_and(|drag| drag.touch) => {}
                    TouchPhase::Moved => {
                        this.drag_to(this.pointer(event.position, touch_bounds.get()), window, cx);
                        cx.stop_propagation();
                    }
                    TouchPhase::Ended => this.release_drag(window, cx),
                    TouchPhase::Cancelled => this.finish_drag(cx),
                },
            );
        let (start, end) = match (self.values.first(), self.values.last()) {
            (Some(first), Some(last)) => {
                let a = self.fraction(if self.values.len() == 1 { min } else { *first });
                let b = self.fraction(*last);
                (a.min(b), a.max(b))
            }
            _ => (0.0, 0.0),
        };
        let track = canvas(
            move |bounds, window, _| {
                layout_bounds.set(bounds);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if event.phase == TouchPhase::Started {
                        if phase.bubble() && hitbox.is_hovered_at(event.start_position, window) {
                            touch(event, window, cx);
                        }
                    } else if phase.capture() {
                        touch(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        motion(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
                let center = bounds.center();
                let length = if vertical {
                    bounds.size.height
                } else {
                    bounds.size.width
                };
                let length = (length - inset * 2.0).max(px(0.0));
                let rail = |start, end| {
                    if vertical {
                        Bounds::new(
                            point(center.x - px(2.0), bounds.top() + inset + length * start),
                            size(px(4.0), length * (end - start)),
                        )
                    } else {
                        Bounds::new(
                            point(bounds.left() + inset + length * start, center.y - px(2.0)),
                            size(length * (end - start), px(4.0)),
                        )
                    }
                };
                window.paint_quad(fill(rail(0.0, 1.0), rgb(palette.track)).corner_radii(px(2.0)));
                window
                    .paint_quad(fill(rail(start, end), rgb(palette.accent)).corner_radii(px(2.0)));
            },
        )
        .absolute()
        .size_full();
        let mut area = div()
            .id("range-slider-track")
            .debug_selector(|| "range-slider-track".to_owned())
            .relative()
            .child(track)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if !window.last_input_was_touch()
                        && this.start_press(
                            this.pointer(event.position, bounds.get()),
                            false,
                            window,
                            cx,
                        )
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }),
            );
        if vertical {
            area = area.w(px(30.0)).h(px(160.0));
        } else {
            area = area.w_full().h(px(30.0));
        }
        if !self.locked() {
            area = area.cursor_pointer();
        }
        let thumbs_inset = div().absolute();
        let mut thumbs = if vertical {
            thumbs_inset.top(inset).bottom(inset).left_0().right_0()
        } else {
            thumbs_inset.left(inset).right(inset).top_0().bottom_0()
        };
        for (index, &value) in self.values.iter().enumerate() {
            let (min, max) = self.thumb_bounds(index).unwrap_or(self.range.bounds());
            let label = self.labels.get(index).cloned().unwrap_or_else(|| {
                if self.values.len() == 1 {
                    self.label.clone()
                } else {
                    format!("{} {}", self.label, index + 1).into()
                }
            });
            let focus = &self.focus[index];
            let fraction = relative(self.fraction(value));
            let mut thumb = div()
                .id(("range-thumb", index))
                .role(Role::Slider)
                .aria_label(label)
                .aria_orientation(if vertical {
                    Orientation::Vertical
                } else {
                    Orientation::Horizontal
                })
                .aria_min_numeric_value(min)
                .aria_max_numeric_value(max)
                .aria_numeric_value(value)
                .aria_value(formatter.format(Some(value)))
                .absolute()
                .size(px(14.0))
                .rounded_full()
                .bg(rgb(palette.accent))
                .mt(px(-7.0))
                .ml(px(-7.0));
            if !self.is_disabled() {
                thumb = thumb.track_focus(focus).tab_stop(true);
            }
            if vertical {
                thumb = thumb.top(fraction).left(relative(0.5));
            } else {
                thumb = thumb.left(fraction).top(relative(0.5));
            }
            if focus.is_focused(window) {
                thumb = thumb.border_2().border_color(rgb(palette.text));
            }
            if !self.locked() {
                thumb = thumb
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape"
                            && let Some(drag) = this.drag.take()
                        {
                            this.replace(drag.start, cx);
                            cx.notify();
                            cx.stop_propagation();
                            return;
                        }
                        if this.drag.is_none()
                            && !event.keystroke.modifiers.alt
                            && let Some(key) = number_key(&event.keystroke)
                            && this.key(index, key, event.keystroke.modifiers.shift, cx)
                        {
                            cx.stop_propagation();
                        }
                    }))
                    .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                        if number_key(&event.keystroke).is_some() {
                            this.finish_keys(cx);
                        }
                    }));
                for (action, key) in [
                    (Action::Increment, NumberKey::Up),
                    (Action::Decrement, NumberKey::Down),
                ] {
                    let entity = cx.weak_entity();
                    thumb = thumb.on_a11y_action(action, move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            this.key(index, key, false, cx);
                            this.finish_keys(cx)
                        });
                    });
                }
                let entity = cx.weak_entity();
                thumb = thumb.on_a11y_action(Action::SetValue, move |data, _, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        let target = match data {
                            Some(ActionData::NumericValue(value)) if value.is_finite() => {
                                Some(*value)
                            }
                            Some(ActionData::Value(text)) => this.options.format.parse(text),
                            _ => None,
                        };
                        if let Some(target) = target {
                            this.change_and_commit(index, target, cx);
                        }
                    });
                });
            }
            thumbs = thumbs.child(thumb);
        }
        let summary = match (self.values.first(), self.values.last()) {
            (Some(start), Some(end)) if self.values.len() > 1 => {
                formatter.format_range(*start, *end)
            }
            (Some(value), _) => formatter.format(Some(*value)),
            _ => String::new(),
        };
        div()
            .id("range-slider")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(self.label.clone())
                    .child(summary),
            )
            .child(area.child(thumbs))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "numeric")))]
mod tests {
    use super::*;
    #[cfg(debug_assertions)]
    use gpui::Modifiers;
    use gpui::TestAppContext;

    #[gpui::test]
    fn range_slider_normalizes_invalid_domains_on_create_and_update(cx: &mut TestAppContext) {
        let inverted = StepRange {
            min: 10.,
            max: 0.,
            step: 0.,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Price",
                inverted,
                [2., 8.],
                RangeSliderOptions::default(),
                cx,
            )
        });
        cx.update(|_, cx| {
            slider.update(cx, |slider, cx| {
                assert_eq!(slider.values(), [10., 10.]);
                slider.set_range(
                    StepRange {
                        min: f64::NAN,
                        max: f64::INFINITY,
                        step: -1.,
                    },
                    cx,
                );
                assert_eq!(
                    slider.range,
                    StepRange {
                        min: 0.,
                        max: 100.,
                        step: 1.
                    }
                );
                slider.set_values([3., 9.], cx);
                slider.set_range(inverted, cx);
                assert_eq!(slider.values(), [10., 10.]);
            });
        });
    }

    #[gpui::test]
    fn range_controller_normalizes_values_and_honors_locks(cx: &mut TestAppContext) {
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Price",
                StepRange::new(0.0, 100.0, 1.0).unwrap(),
                [10.0, 20.0],
                RangeSliderOptions::default(),
                cx,
            )
        });
        cx.update(|_, cx| {
            slider.update(cx, |slider, cx| {
                assert!(slider.set_values([120.0, 90.4], cx));
                assert_eq!(slider.values(), [90.0, 100.0]);
                slider.set_values([20.0, 80.0], cx);
                slider.set_range(StepRange::new(30.0, 60.0, 1.0).unwrap(), cx);
                assert_eq!(slider.values(), [30.0, 60.0]);
                slider.set_disabled(true, cx);
                assert!(!slider.set_values([50.0, 60.0], cx));
                slider.set_disabled(false, cx);
                slider.set_read_only(true, cx);
                assert!(!slider.set_values([50.0, 60.0], cx));
                assert_eq!(slider.values(), [30.0, 60.0]);
            })
        });
    }

    #[gpui::test]
    fn thumb_accessible_value_text_preserves_small_steps_and_locale(cx: &mut TestAppContext) {
        for (range, value, format, expected) in [
            (
                StepRange::new(0.0, 0.01, 0.0001).unwrap(),
                0.0004,
                NumberFormatOptions::new("en-US"),
                "0.0004",
            ),
            (
                StepRange::new(0.0, 1.0, 0.001).unwrap(),
                0.005,
                NumberFormatOptions {
                    style: crate::number::NumberStyle::Percent,
                    ..NumberFormatOptions::new("en-US")
                },
                "0.5%",
            ),
            (
                StepRange::new(0.0, 5000.0, 1.0).unwrap(),
                1500.0,
                NumberFormatOptions {
                    style: crate::number::NumberStyle::Currency("EUR".into()),
                    ..NumberFormatOptions::new("de-DE")
                },
                "1.500,00 €",
            ),
        ] {
            let (_, cx) = cx.add_window_view(|_, cx| {
                RangeSlider::new(
                    "Value",
                    range,
                    [value],
                    RangeSliderOptions {
                        format,
                        ..Default::default()
                    },
                    cx,
                )
            });
            cx.simulate_accessibility_activation();
            let tree = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            assert!(tree.contains(expected), "{tree}");
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn interrupted_range_drag_commits_before_starting_a_replacement(cx: &mut TestAppContext) {
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Volume",
                StepRange::new(0.0, 100.0, 1.0).unwrap(),
                [0.0],
                RangeSliderOptions::default(),
                cx,
            )
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let locked = slider.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&slider, move |_, event: &RangeSliderCommitted, cx| {
                observed.borrow_mut().push(event.0.clone());
                locked.update(cx, |slider, cx| slider.set_disabled(true, cx));
            })
        });
        let track = cx.debug_bounds("range-slider-track").unwrap();
        let mid = track.center();
        let right = point(track.right() - px(2.0), mid.y);
        cx.simulate_mouse_down(mid, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_down(right, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(right, MouseButton::Left, Modifiers::default());
        assert_eq!(*commits.borrow(), [vec![50.0]]);
        assert_eq!(
            slider.read_with(cx, |slider, _| slider.values().to_vec()),
            [50.0]
        );
        assert!(!slider.read_with(cx, |slider, _| slider.inspect().editing));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn making_a_range_read_only_commits_and_stops_the_drag(cx: &mut TestAppContext) {
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Volume",
                StepRange::new(0.0, 100.0, 1.0).unwrap(),
                [0.0],
                RangeSliderOptions::default(),
                cx,
            )
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&slider, move |_, event: &RangeSliderCommitted, _| {
                observed.borrow_mut().push(event.0.clone());
            })
        });
        let track = cx.debug_bounds("range-slider-track").unwrap();
        let mid = track.center();
        let right = point(track.right() - px(2.0), mid.y);
        cx.simulate_mouse_down(mid, MouseButton::Left, Modifiers::default());
        slider.update(cx, |slider, cx| slider.set_read_only(true, cx));
        cx.simulate_mouse_move(right, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(right, MouseButton::Left, Modifiers::default());
        assert_eq!(*commits.borrow(), [vec![50.0]]);
        assert_eq!(
            slider.read_with(cx, |slider, _| slider.values().to_vec()),
            [50.0]
        );
        assert!(!slider.read_with(cx, |slider, _| slider.inspect().editing));
    }

    #[gpui::test]
    fn submitted_range_restores_on_the_slider_grid(cx: &mut TestAppContext) {
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Price",
                StepRange::new(0.0, 100.0, 1.0).unwrap(),
                [20.0, 80.0],
                RangeSliderOptions {
                    disabled: true,
                    ..Default::default()
                },
                cx,
            )
        });
        assert_eq!(parse_range("20/80"), Some(vec![20.0, 80.0]));
        assert_eq!(parse_range("20/x"), None);
        assert_eq!(parse_range("42"), Some(vec![42.0]));
        assert_eq!(parse_range("1/ "), None);
        assert_eq!(parse_range("1/inf"), None);
        slider.update(cx, |slider, cx| {
            assert!(slider.restore(&json!("20/x"), cx).is_err());
            assert_eq!(slider.values(), &[20.0, 80.0]);
            assert!(slider.restore(&json!("110/42.2"), cx).is_ok());
            assert_eq!(slider.values(), &[42.0, 100.0]);
        });
    }

    #[test]
    fn press_resolves_distance_and_stacks() {
        assert!(matches!(
            thumb_for_press(&[20.0, 80.0], 30.0),
            Some(Press::Thumb(0))
        ));
        assert!(matches!(
            thumb_for_press(&[50.0, 50.0], 40.0),
            Some(Press::Thumb(0))
        ));
        assert!(matches!(
            thumb_for_press(&[50.0, 50.0], 60.0),
            Some(Press::Thumb(1))
        ));
        assert!(matches!(
            thumb_for_press(&[50.0, 50.0], 50.0),
            Some(Press::Stack {
                first: 0,
                last: 1,
                value: 50.0
            })
        ));
    }

    #[gpui::test]
    fn slider_validates_agent_values_and_restores_thumbs_on_the_current_grid(
        cx: &mut TestAppContext,
    ) {
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Price",
                StepRange::new(0.0, 100.0, 1.0).unwrap(),
                [10.0, 90.0],
                RangeSliderOptions::default(),
                cx,
            )
        });
        slider.update(cx, |slider, cx| {
            assert!(slider.apply("setValue", &[json!([20, "bad"])], cx).is_err());
            assert_eq!(slider.inspect().value, json!([10.0, 90.0]));
            assert!(slider.apply("setValue", &[json!([40])], cx).is_ok());
            slider.set_range(StepRange::new(20.0, 80.0, 5.0).unwrap(), cx);
            slider.reset(cx);
            assert_eq!(slider.inspect().value, json!([20.0, 80.0]));
            assert_eq!(slider.form_values(), vec![FormValue::Text("20/80".into())]);
        });
    }

    #[gpui::test]
    fn neighboring_bounds_limit_keyboard_and_are_accessible(cx: &mut TestAppContext) {
        let range = StepRange::new(0.0, 100.0, 1.0).unwrap();
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Price",
                range,
                [80.0, 20.0],
                RangeSliderOptions {
                    minimum_gap: 5.0,
                    ..Default::default()
                },
                cx,
            )
        });
        cx.update(|window, cx| slider.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("end");
        assert_eq!(
            slider.read_with(cx, |slider, _| slider.values().to_vec()),
            [75.0, 80.0]
        );
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert_eq!(tree.matches("\"Slider\"").count(), 2, "{tree}");
        assert!(
            tree.contains("Price 1") && tree.contains("Price 2"),
            "{tree}"
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn an_exact_stack_press_waits_for_drag_direction(cx: &mut TestAppContext) {
        let range = StepRange::new(0.0, 100.0, 1.0).unwrap();
        let (slider, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Price",
                range,
                [50.0, 50.0],
                RangeSliderOptions::default(),
                cx,
            )
        });
        let track = cx.debug_bounds("range-slider-track").unwrap();
        let center = track.center();
        let right = point(track.right() + px(10.0), center.y);
        cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
        assert_eq!(
            slider.read_with(cx, |slider, _| slider.values().to_vec()),
            [50.0, 50.0]
        );
        cx.simulate_mouse_move(right, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(right, MouseButton::Left, Modifiers::default());
        assert_eq!(
            slider.read_with(cx, |slider, _| slider.values().to_vec()),
            [50.0, 100.0]
        );
    }

    #[gpui::test]
    fn field_disabled_range_slider_blocks_focus_agent_and_submission(cx: &mut TestAppContext) {
        let (control, cx) = cx.add_window_view(|_, cx| {
            RangeSlider::new(
                "Range",
                StepRange::new(0.0, 10.0, 1.0).unwrap(),
                [3.0],
                RangeSliderOptions::default(),
                cx,
            )
        });
        cx.update(|window, cx| {
            control.update(cx, |control, cx| control.on_label_press(window, cx))
        });
        cx.update(|window, cx| assert!(control.read(cx).focus_handle(cx).is_focused(window)));
        control.update(cx, |control, cx| {
            control.set_field_disabled(true, cx);
            assert!(control.inspect().actions.is_empty());
            assert!(!control.inspect().editing);
            assert!(control.restore(&serde_json::json!([4.0]), cx).is_err());
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
            control.set_disabled(true, cx);
            control.set_field_disabled(false, cx);
            assert!(control.form_values().is_empty());
            control.set_disabled(false, cx);
            control.set_field_disabled(true, cx);
            control.set_disabled(true, cx);
            control.set_disabled(false, cx);
            assert!(control.form_values().is_empty());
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
