//! Upstream: `slider` in `@ui-sdk/core`, `packages/core/src/components/slider/slider.ts`.
//!
//! Not ported yet. [`Slider`] is an older GPUI view with one thumb, not
//! upstream's parts.
//!
//! ```
//! # use gpui::AppContext as _;
//! # use gpui_ui_sdk::{Slider, number::StepRange};
//! # let mut cx = gpui::TestAppContext::single();
//! # let range = StepRange { min: 0.0, max: 100.0, step: 1.0 };
//! let volume = cx.new(|cx| Slider::new("Volume", range, 50.0, cx));
//! ```
//!
//! A focusable slider view with one thumb over a stepped or continuous
//! numeric range.

use crate::theme::Palette;
use gpui::prelude::FluentBuilder;
use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, HitboxBehavior, InteractiveElement,
    IntoElement, Keystroke, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, TouchDragEvent,
    TouchPhase, Window,
    accesskit::{Action, ActionData, Orientation, Role},
    canvas, div, fill, point, px, rgb, size,
};

use crate::number::{NumberKey, NumberKeys, NumberScale, StepRange, TrackDirection};
use crate::{
    agent::{Observation, RequestedChange},
    kernel::{ChangeReason, ChangeSource},
};

/// The new snapped value after a slider change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueChanged(pub f64);

/// The final snapped value of a completed slider interaction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueCommitted(pub f64);

#[derive(Debug)]
struct Drag {
    start: f64,
    touch: bool,
}

/// A focusable slider with a stepped or continuous numeric range.
#[derive(Debug)]
pub struct Slider {
    label: SharedString,
    range: StepRange,
    scale: NumberScale,
    direction: TrackDirection,
    value: f64,
    initial: f64,
    focus: FocusHandle,
    field_disabled: bool,
    drag: Option<Drag>,
    keyboard_start: Option<(String, f64)>,
    subscriptions: Option<[Subscription; 2]>,
}

impl Slider {
    /// Creates a slider with its initial value snapped to the range.
    pub fn new(
        label: impl Into<SharedString>,
        range: StepRange,
        value: f64,
        cx: &mut Context<Self>,
    ) -> Self {
        let range = range.bounded();
        Self {
            label: label.into(),
            range,
            scale: NumberScale::Linear,
            direction: TrackDirection::default(),
            value: range.snap(value),
            initial: range.snap(value),
            focus: cx.focus_handle().tab_stop(true),
            field_disabled: false,
            drag: None,
            keyboard_start: None,
            subscriptions: None,
        }
    }

    /// Applies the same scale to the displayed thumb and pointer input.
    #[must_use]
    pub fn with_scale(mut self, scale: NumberScale) -> Self {
        self.scale = scale;
        self
    }

    /// Sets the direction of increasing values for paint, pointer and keyboard interaction.
    #[must_use]
    pub fn with_direction(mut self, direction: TrackDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Returns the current snapped value.
    #[must_use]
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Snaps and sets the value, emitting an event only when it changes.
    pub fn set_value(&mut self, value: f64, cx: &mut Context<Self>) {
        let value = self.range.snap(value);
        if self.value != value {
            let previous = std::mem::replace(&mut self.value, value);
            let (mode, reason, input) = if let Some(drag) = &self.drag {
                (
                    Some(Observation::Live),
                    ChangeReason::Drag,
                    if drag.touch {
                        ChangeSource::Touch
                    } else {
                        ChangeSource::Mouse
                    },
                )
            } else if self.keyboard_start.is_some() {
                (
                    Some(Observation::Live),
                    ChangeReason::StepKey,
                    ChangeSource::Keyboard,
                )
            } else {
                (
                    None,
                    ChangeReason::Imperative,
                    crate::kernel::Cause::current()
                        .source
                        .unwrap_or(ChangeSource::Programmatic),
                )
            };
            cx.emit(RequestedChange {
                mode,
                key: "value",
                previous: previous.into(),
                value: value.into(),
                reason,
                input,
                thumb: Some(0),
            });
            cx.emit(ValueChanged(value));
            cx.notify();
        }
    }

    fn start_drag(
        &mut self,
        position: gpui::Point<Pixels>,
        bounds: Bounds<Pixels>,
        touch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.field_disabled
            || window.default_prevented()
            || self.drag.as_ref().is_some_and(|drag| drag.touch)
        {
            return;
        }
        let replacing = self.drag.is_some() || self.keyboard_start.is_some();
        self.finish_drag(cx);
        self.finish_keys(cx);
        window.prevent_default();
        cx.stop_propagation();
        if replacing {
            cx.defer_in(window, move |this, window, cx| {
                if this.drag.is_none() {
                    this.begin_drag(position, bounds, touch, window, cx);
                }
            });
        } else {
            self.begin_drag(position, bounds, touch, window, cx);
        }
    }

    fn begin_drag(
        &mut self,
        position: gpui::Point<Pixels>,
        bounds: Bounds<Pixels>,
        touch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.field_disabled {
            return;
        }
        self.focus.focus(window, cx);
        self.drag = Some(Drag {
            start: self.value,
            touch,
        });
        self.set_from_pointer(position, bounds, cx);
        cx.notify();
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            self.finish_edit(
                drag.start,
                Some((
                    ChangeReason::Drag,
                    if drag.touch {
                        ChangeSource::Touch
                    } else {
                        ChangeSource::Mouse
                    },
                )),
                cx,
            );
        }
    }

    fn finish_keys(&mut self, cx: &mut Context<Self>) {
        if let Some((_, start)) = self.keyboard_start.take() {
            self.finish_edit(
                start,
                Some((ChangeReason::StepKey, ChangeSource::Keyboard)),
                cx,
            );
        }
    }

    fn finish_edit(
        &self,
        start: f64,
        details: Option<(ChangeReason, ChangeSource)>,
        cx: &mut Context<Self>,
    ) {
        if start != self.value {
            if let Some((reason, input)) = details {
                cx.emit(RequestedChange {
                    mode: Some(Observation::Committed),
                    key: "value",
                    previous: start.into(),
                    value: self.value.into(),
                    reason,
                    input,
                    thumb: Some(0),
                });
            }
            cx.emit(ValueCommitted(self.value));
        }
        cx.notify();
    }

    fn set_and_commit(&mut self, value: f64, cx: &mut Context<Self>) {
        if self.field_disabled {
            return;
        }
        let start = self.value;
        self.set_value(value, cx);
        self.finish_edit(start, None, cx);
    }

    fn set_from_pointer(
        &mut self,
        position: gpui::Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let (offset, extent) = if self.direction == TrackDirection::BottomToTop {
            (position.y - bounds.top(), bounds.size.height)
        } else {
            (position.x - bounds.left(), bounds.size.width)
        };
        let value = self.range.scaled_pointer_target(
            f64::from(offset),
            f64::from(extent),
            self.direction,
            self.scale,
        );
        self.set_value(value, cx);
    }

    fn key_target(&self, keystroke: &Keystroke) -> Option<f64> {
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return None;
        }
        let key = match keystroke.key.as_str() {
            "left" => NumberKey::Left,
            "right" => NumberKey::Right,
            "up" => NumberKey::Up,
            "down" => NumberKey::Down,
            "home" => NumberKey::Home,
            "end" => NumberKey::End,
            "pageup" => NumberKey::PageUp,
            "pagedown" => NumberKey::PageDown,
            _ => return None,
        };
        self.range.key_target(
            self.value,
            key,
            NumberKeys {
                direction: self.direction,
                shift: modifiers.shift,
                ..NumberKeys::default()
            },
        )
    }
}

impl Focusable for Slider {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<ValueChanged> for Slider {}
impl EventEmitter<ValueCommitted> for Slider {}
impl EventEmitter<RequestedChange> for Slider {}

impl Render for Slider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        if self.field_disabled && self.focus.is_focused(window) {
            window.blur(cx);
        }
        if self.subscriptions.is_none() {
            self.subscriptions = Some([
                cx.on_blur(&self.focus, window, |this, _, cx| this.finish_keys(cx)),
                cx.observe_window_activation(window, |this, window, cx| {
                    if !window.is_window_active() {
                        this.finish_drag(cx);
                        this.finish_keys(cx);
                    }
                }),
            ]);
        }
        let (min, _) = self.range.bounds();
        let value_text = self.value.to_string();
        let fraction = self.range.fraction_of(self.value, self.scale) as f32;
        let focused = self.focus.is_focused(window);
        let direction = self.direction;
        let vertical = direction == TrackDirection::BottomToTop;
        let accent = rgb(palette.accent);
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let track_bounds = bounds.clone();
        let move_listener = cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if this.drag.as_ref().is_some_and(|drag| !drag.touch) {
                if event.pressed_button == Some(MouseButton::Left) {
                    this.set_from_pointer(event.position, track_bounds.get(), cx);
                    cx.stop_propagation();
                } else {
                    this.finish_drag(cx);
                }
            }
        });
        let release = cx.listener(|this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left
                && this.drag.as_ref().is_some_and(|drag| !drag.touch)
            {
                this.finish_drag(cx);
            }
        });
        let touch_bounds = bounds.clone();
        let touch =
            cx.listener(
                move |this, event: &TouchDragEvent, window, cx| match event.phase {
                    TouchPhase::Started => {
                        this.start_drag(event.start_position, touch_bounds.get(), true, window, cx)
                    }
                    _ if !this.drag.as_ref().is_some_and(|drag| drag.touch) => {}
                    TouchPhase::Moved => {
                        this.set_from_pointer(event.position, touch_bounds.get(), cx);
                        cx.stop_propagation();
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => this.finish_drag(cx),
                },
            );
        let track_bounds = bounds.clone();
        let track = canvas(
            move |bounds, window, _| {
                track_bounds.set(bounds);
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
                // Capture moves and releases across the window while the pointer is held.
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        move_listener(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });

                let center = bounds.center();
                let (rail, filled, thumb_center) = if vertical {
                    let rail = Bounds::new(
                        point(center.x - px(2.), bounds.top()),
                        size(px(4.), bounds.size.height),
                    );
                    let height = rail.size.height * fraction;
                    let top = rail.bottom() - height;
                    (
                        rail,
                        Bounds::new(point(rail.left(), top), size(rail.size.width, height)),
                        point(center.x, top),
                    )
                } else {
                    let rail = Bounds::new(
                        point(bounds.left(), center.y - px(2.)),
                        size(bounds.size.width, px(4.)),
                    );
                    let width = rail.size.width * fraction;
                    let rtl = direction == TrackDirection::RightToLeft;
                    let start = if rtl {
                        rail.right() - width
                    } else {
                        rail.left()
                    };
                    let thumb_x = if rtl { start } else { start + width };
                    (
                        rail,
                        Bounds::new(point(start, rail.top()), size(width, rail.size.height)),
                        point(thumb_x, center.y),
                    )
                };
                window.paint_quad(fill(rail, rgb(palette.track)).corner_radii(px(2.0)));
                window.paint_quad(fill(filled, accent).corner_radii(px(2.0)));
                let thumb =
                    Bounds::new(thumb_center - point(px(6.), px(6.)), size(px(12.), px(12.)));
                window.paint_quad(fill(thumb, accent).corner_radii(px(6.0)));
            },
        )
        .w_full()
        .h(if vertical { px(160.) } else { px(24.) });

        div()
            .id("slider")
            .when(!self.field_disabled, |element| {
                element.track_focus(&self.focus).tab_stop(true)
            })
            .role(Role::Slider)
            .aria_label(self.label.clone())
            .aria_orientation(if vertical {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            })
            .aria_min_numeric_value(min)
            .aria_max_numeric_value(self.range.max_on_grid())
            .aria_numeric_value(self.value)
            .when(!self.field_disabled, |element| {
                element
                    .on_a11y_action(Action::Increment, {
                        let slider = cx.weak_entity();
                        move |_, _, cx| {
                            let _ = slider.update(cx, |this, cx| {
                                this.set_and_commit(this.range.step_by(this.value, 1), cx);
                            });
                        }
                    })
                    .on_a11y_action(Action::Decrement, {
                        let slider = cx.weak_entity();
                        move |_, _, cx| {
                            let _ = slider.update(cx, |this, cx| {
                                this.set_and_commit(this.range.step_by(this.value, -1), cx);
                            });
                        }
                    })
                    .on_a11y_action(Action::SetValue, {
                        let slider = cx.weak_entity();
                        move |data, _, cx| {
                            let _ = slider.update(cx, |this, cx| {
                                let value = match data {
                                    Some(ActionData::NumericValue(value)) => Some(*value),
                                    Some(ActionData::Value(text)) => {
                                        this.range.commit_text(text, None)
                                    }
                                    _ => None,
                                };
                                if let Some(value) = value {
                                    this.set_and_commit(value, cx);
                                }
                            });
                        }
                    })
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape"
                            && let Some(drag) = &this.drag
                        {
                            this.set_value(drag.start, cx);
                            this.drag = None;
                            cx.notify();
                            cx.stop_propagation();
                            return;
                        }
                        if !this.field_disabled
                            && this.drag.is_none()
                            && let Some(value) = this.key_target(&event.keystroke)
                        {
                            let (key, _) = this
                                .keyboard_start
                                .get_or_insert_with(|| (event.keystroke.key.clone(), this.value));
                            key.clone_from(&event.keystroke.key);
                            this.set_value(value, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                        if this
                            .keyboard_start
                            .as_ref()
                            .is_some_and(|(key, _)| *key == event.keystroke.key)
                        {
                            this.finish_keys(cx);
                        }
                    }))
            })
            .w_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.surface))
            .text_color(rgb(palette.text))
            .border_1()
            .border_color(if focused {
                accent
            } else {
                rgb(palette.surface)
            })
            .rounded_md()
            .px_2()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(self.label.clone())
                    .child(value_text),
            )
            .child(
                div()
                    .when(vertical, |el| el.w(px(24.)).mx_auto())
                    .when(!vertical, |el| el.w_full())
                    .when(!self.field_disabled, |element| element.cursor_pointer())
                    .debug_selector(|| "slider-track".to_string())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if !window.last_input_was_touch() {
                                this.start_drag(event.position, bounds.get(), false, window, cx);
                            }
                        }),
                    )
                    .child(track),
            )
    }
}

impl crate::agent::Control for Slider {
    fn name(&self) -> (&str, &str) {
        ("slider", &self.label)
    }
    fn observe_requests(
        view: &gpui::Entity<Self>,
        mut notify: impl FnMut(RequestedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Option<Subscription> {
        Some(cx.subscribe(view, move |_, event: &RequestedChange, cx| {
            notify(event.clone(), cx)
        }))
    }

    fn inspect(&self) -> crate::agent::State {
        let mut state = crate::agent::State::writable(self.value);
        state.editing = self.drag.is_some() || self.keyboard_start.is_some();
        state
            .properties
            .insert("min".into(), self.range.bounds().0.into());
        state
            .properties
            .insert("max".into(), self.range.max_on_grid().into());
        if self.field_disabled {
            state.actions.clear();
        } else {
            state.actions.extend(["increment", "decrement"]);
        }
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.field_disabled {
            return Err("Slider is not editable".into());
        }
        let to = match (action, args) {
            ("setValue", [v]) => v.as_f64().ok_or("Expected a number")?,
            ("increment", []) => self.range.step_by(self.value, 1),
            ("decrement", []) => self.range.step_by(self.value, -1),
            _ => return Err("Invalid slider action".into()),
        };
        if !(self.range.bounds().0..=self.range.max_on_grid()).contains(&to) {
            return Err("Slider value is out of range".into());
        }
        if action != "setValue" && self.value == to {
            return Err("Slider is at its limit".into());
        }
        self.set_value(to, cx);
        Ok(())
    }
}

impl crate::forms::FormControl for Slider {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.field_disabled == disabled {
            return;
        }
        self.field_disabled = disabled;
        if disabled {
            self.finish_drag(cx);
            self.finish_keys(cx);
        }
        cx.notify();
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.field_disabled {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        if self.field_disabled {
            return Vec::new();
        }
        vec![crate::forms::FormValue::Text(self.value.to_string().into())]
    }
    fn violations(&self) -> Vec<crate::forms::Violation> {
        vec![]
    }
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.keyboard_start = None;
        self.set_value(self.initial, cx)
    }
}
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "slider")))]
mod tests {
    use super::*;
    #[cfg(debug_assertions)]
    use gpui::Modifiers;
    use gpui::TestAppContext;
    use std::cell::RefCell;

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn removing_the_slider_mid_drag_discards_its_commit(cx: &mut TestAppContext) {
        struct Empty;
        impl Render for Empty {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }

        let (slider, cx) = cx.add_window_view(|_, cx| {
            Slider::new(
                "Volume",
                StepRange {
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                },
                0.0,
                cx,
            )
        });
        let commits = Rc::new(RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&slider, move |_, event: &ValueCommitted, _| {
                observed.borrow_mut().push(event.0);
            })
        });
        let track = cx.debug_bounds("slider-track").unwrap();
        let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);
        cx.simulate_mouse_down(at(0.1), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(0.6), MouseButton::Left, Modifiers::default());
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 60.0);
        drop(slider);
        cx.update(|window, cx| {
            window.replace_root(cx, |_, _| Empty);
            window.simulate_next_frame(cx);
        });
        cx.simulate_mouse_up(at(0.6), MouseButton::Left, Modifiers::default());
        assert!(commits.borrow().is_empty());
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn reversed_slider_directions_use_the_same_geometry_for_pointer_and_keys(
        cx: &mut TestAppContext,
    ) {
        for direction in [TrackDirection::RightToLeft, TrackDirection::BottomToTop] {
            let (slider, cx) = cx.add_window_view(|_, cx| {
                Slider::new(
                    "Gain",
                    StepRange {
                        min: 0.,
                        max: 100.,
                        step: 1.,
                    },
                    0.,
                    cx,
                )
                .with_direction(direction)
            });
            let track = cx.debug_bounds("slider-track").unwrap();
            let vertical = direction == TrackDirection::BottomToTop;
            let at = if vertical {
                point(track.center().x, track.top() + track.size.height * 0.25)
            } else {
                point(track.left() + track.size.width * 0.25, track.center().y)
            };
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            assert_eq!(slider.read_with(cx, |s, _| s.value()), 75.);
            cx.simulate_keystrokes(if vertical { "up" } else { "left" });
            assert_eq!(slider.read_with(cx, |s, _| s.value()), 76.);
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn replacement_slider_press_commits_each_pointer_session_once(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 0.0,
            max: 100.0,
            step: 1.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 0.0, cx));
        let commits = Rc::new(RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&slider, move |_, event: &ValueCommitted, _| {
                observed.borrow_mut().push(event.0);
            })
        });
        let track = cx.debug_bounds("slider-track").unwrap();
        let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);
        cx.simulate_mouse_down(at(0.1), MouseButton::Left, Modifiers::default());
        assert!(commits.borrow().is_empty());
        cx.simulate_mouse_down(at(0.8), MouseButton::Left, Modifiers::default());
        assert_eq!(*commits.borrow(), [10.0]);
        cx.simulate_mouse_up(at(0.8), MouseButton::Left, Modifiers::default());
        assert_eq!(*commits.borrow(), [10.0, 80.0]);
        cx.simulate_mouse_down(at(0.3), MouseButton::Left, Modifiers::default());
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(at(0.3), MouseButton::Left, Modifiers::default());
        assert_eq!(slider.read_with(cx, |s, _| s.value()), 80.);
        assert_eq!(*commits.borrow(), [10.0, 80.0]);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn slider_touch_ignores_a_second_finger_and_commits_on_cancel(cx: &mut TestAppContext) {
        use gpui::{TouchEvent, TouchId};
        let range = StepRange {
            min: 0.0,
            max: 100.0,
            step: 1.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 0.0, cx));
        let commits = Rc::new(RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&slider, move |_, event: &ValueCommitted, _| {
                observed.borrow_mut().push(event.0);
            })
        });
        let track = cx.debug_bounds("slider-track").unwrap();
        let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);
        for (id, phase, position) in [
            (1, TouchPhase::Started, at(0.1)),
            (2, TouchPhase::Started, at(0.8)),
            (2, TouchPhase::Moved, at(0.9)),
            (2, TouchPhase::Ended, at(0.9)),
        ] {
            cx.simulate_event(TouchEvent {
                id: TouchId(id),
                phase,
                position,
                ..Default::default()
            });
        }
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 10.0);
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase: TouchPhase::Moved,
            position: at(0.4),
            ..Default::default()
        });
        assert!(commits.borrow().is_empty());
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase: TouchPhase::Cancelled,
            position: at(0.4),
            ..Default::default()
        });
        assert_eq!(*commits.borrow(), [40.0]);
        assert!(!slider.read_with(cx, |slider, _| slider.drag.is_some()));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn logarithmic_pointer_midpoint_uses_the_geometric_mean(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 1.,
            max: 10000.,
            step: 1.,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| {
            Slider::new("Frequency", range, 1., cx).with_scale(NumberScale::Log)
        });
        let center = cx.debug_bounds("slider-track").unwrap().center();
        cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(center, MouseButton::Left, Modifiers::default());
        assert_eq!(slider.read_with(cx, |s, _| s.value()), 100.);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn press_drag_outside_and_release(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 0.0,
            max: 100.0,
            step: 10.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 0.0, cx));
        let track = cx
            .debug_bounds("slider-track")
            .expect("slider track is laid out");
        let mid = track.center();
        let outside = point(track.right() + px(30.0), track.bottom() + px(30.0));
        let outside_left = point(track.left() - px(20.0), track.bottom() + px(30.0));
        let modifiers = Modifiers::default();

        cx.simulate_mouse_down(mid, MouseButton::Left, modifiers);
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 50.0);
        cx.simulate_mouse_move(outside, MouseButton::Left, modifiers);
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 100.0);
        cx.simulate_mouse_move(outside_left, MouseButton::Left, modifiers);
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 0.0);
        cx.simulate_mouse_up(outside_left, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(mid, MouseButton::Left, modifiers);
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 0.0);
    }

    #[gpui::test]
    fn end_keeps_the_slider_inside_its_decimal_range(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 0.,
            max: 0.29999999999999993,
            step: 0.1,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 0., cx));
        cx.update(|window, cx| slider.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("end");
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), range.max);
    }

    #[gpui::test]
    fn keyboard_respects_focus_range_and_shortcuts(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 0.0,
            max: 39.0,
            step: 2.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 4.0, cx));
        cx.update(|window, cx| slider.read(cx).focus_handle(cx).focus(window, cx));

        cx.simulate_keystrokes("right up");
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 8.0);
        cx.simulate_keystrokes("ctrl-right alt-up cmd-left a");
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 8.0);
        cx.simulate_keystrokes("pageup");
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 28.0);
        cx.simulate_keystrokes("end");
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 38.0);
        cx.simulate_keystrokes("home");
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 0.0);
    }

    #[gpui::test]
    fn publishes_slider_range_and_value_to_accesskit(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 2.0,
            max: 19.0,
            step: 2.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 4.0, cx));
        cx.simulate_accessibility_activation();
        slider.update(cx, |slider, cx| slider.set_value(8.0, cx));

        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("accessibility tree is available");
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(tree.contains(r#""role":"Slider""#), "{tree}");
        assert!(tree.contains(r#""label":"Volume""#), "{tree}");
        assert!(tree.contains(r#""min_numeric_value":2.0"#), "{tree}");
        assert!(tree.contains(r#""max_numeric_value":18.0"#), "{tree}");
        assert!(tree.contains(r#""numeric_value":8.0"#), "{tree}");
    }

    #[gpui::test]
    fn emits_once_per_snapped_value_change(cx: &mut TestAppContext) {
        let range = StepRange {
            min: 0.0,
            max: 10.0,
            step: 2.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 3.0, cx));
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 4.0);
        let events = Rc::new(RefCell::new(Vec::new()));
        let observed = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&slider, move |_, event: &ValueChanged, _| {
                observed.borrow_mut().push(event.0);
            })
        });

        slider.update(cx, |slider, cx| slider.set_value(4.4, cx));
        slider.update(cx, |slider, cx| slider.set_value(100.0, cx));
        slider.update(cx, |slider, cx| slider.set_value(9.9, cx));
        assert_eq!(&*events.borrow(), &[10.0]);
    }

    #[gpui::test]
    fn field_disabled_slider_blocks_focus_agent_and_submission(cx: &mut TestAppContext) {
        use crate::{
            agent::Control,
            forms::{FormControl, FormValue},
        };
        let (control, cx) = cx.add_window_view(|_, cx| {
            Slider::new(
                "Volume",
                StepRange {
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                },
                3.0,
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
            assert!(control.restore(&serde_json::json!(4.0), cx).is_err());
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

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn disabling_the_field_ends_the_slider_drag_and_ignores_pointer_input(cx: &mut TestAppContext) {
        use crate::forms::{Field, Form};
        use gpui::AppContext;

        let range = StepRange {
            min: 0.0,
            max: 100.0,
            step: 10.0,
        };
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Volume", range, 0.0, cx));
        let field =
            cx.update(|_, cx| cx.new(|cx| Field::new("volume", "Volume", slider.clone(), cx)));
        let mut form = Form::new();
        form.register(field.clone());
        let track = cx.debug_bounds("slider-track").unwrap();
        let mid = track.center();
        let end = point(track.right() - px(1.0), mid.y);
        let modifiers = Modifiers::default();

        cx.simulate_mouse_down(mid, MouseButton::Left, modifiers);
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 50.0);
        field.update(cx, |field, cx| field.set_disabled(true, cx));
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_down(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        cx.update(|_, cx| assert!(form.values(cx).is_empty()));
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 50.0);

        field.update(cx, |field, cx| field.set_disabled(false, cx));
        cx.simulate_mouse_down(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        assert_eq!(slider.read_with(cx, |slider, _| slider.value()), 100.0);
    }
}
