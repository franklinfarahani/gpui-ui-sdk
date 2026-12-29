// The app retains control of the panel's size. Translation follows its measured
// bounds so the visible extent and the hit-tested layer move together.
use super::*;
use crate::motion::{
    SheetEffect, SheetMachine, SheetScroll, VelocityOptions, VelocityTracker,
    create_velocity_tracker, snap_points::SnapPointContext,
};
use crate::popups::{PopupChangeOptions, PopupController};
use gpui::{
    AnyElement, DispatchPhase, Div, HitboxBehavior, MouseButton, MouseMoveEvent, MouseUpEvent,
    Point, ScrollHandle, Stateful, TouchDragEvent, TouchPhase, anchored, canvas, deferred, div,
    prelude::*, px,
};
use std::rc::Weak;
use web_time::Instant;

pub(super) struct Gesture {
    machine: SheetMachine,
    velocity: VelocityTracker,
    epoch: Instant,
    scroll: Option<ScrollHandle>,
    origin: Point<Pixels>,
    position: Point<Pixels>,
    mouse: bool,
    last_axis: f64,
}

impl Model {
    fn coordinates(&self, at: Point<Pixels>) -> (f64, f64) {
        let x = f64::from(f32::from(at.x));
        let y = f64::from(f32::from(at.y));
        match self.options.borrow().side {
            PhysicalSide::Bottom => (x, y),
            PhysicalSide::Top => (x, -y),
            PhysicalSide::Left => (y, -x),
            PhysicalSide::Right => (y, x),
        }
    }

    fn axis_size(&self, window: &Window) -> f64 {
        let viewport = window.viewport_size();
        self.coordinates(gpui::point(viewport.width, viewport.height))
            .1
            .abs()
    }

    fn start(&self, origin: Point<Pixels>, mouse: bool, window: &Window, cx: &App) {
        self.suppress_click.set(false);
        self.cancel_wheel();
        let sheet = self.options.borrow();
        let handle = self
            .handle
            .get()
            .is_some_and(|bounds| bounds.contains(&origin));
        let scroll = sheet
            .scroll
            .clone()
            .filter(|s| !handle && s.bounds().contains(&origin));
        if mouse && scroll.is_some() {
            return;
        }
        let extents: Vec<_> = self.points.borrow().iter().map(|p| p.extent).collect();
        let Some(mut machine) = SheetMachine::new(
            &extents,
            Some(self.index().unwrap_or(0)),
            self.axis_size(window),
            sheet.dismissible,
            sheet.expand,
            sheet.physics,
        ) else {
            return;
        };
        if !mouse {
            self.cancel_scroll_coast();
        }
        let (x, y) = self.coordinates(origin);
        if self.in_motion() {
            machine.catch_motion(self.extent.get(), x, y, mouse);
            self.interrupt();
        } else {
            machine.down(0., x, y, mouse);
        }
        let mut velocity = create_velocity_tracker(VelocityOptions {
            horizon: sheet.physics.velocity_horizon,
            ..Default::default()
        });
        velocity.add(0., y);
        self.gesture.replace(Some(Gesture {
            machine,
            velocity,
            epoch: cx.background_executor().now(),
            scroll,
            origin,
            position: origin,
            last_axis: y,
            mouse,
        }));
    }

    fn update<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        self: &Rc<Self>,
        popup: &PopupController<P, R>,
        event: InputEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(mut gesture) = self.gesture.take() else {
            return;
        };
        let (at, phase) = match &event {
            InputEvent::MouseMove(e) if gesture.mouse => (e.position, TouchPhase::Moved),
            InputEvent::MouseUp(e) if gesture.mouse && e.button == MouseButton::Left => {
                (e.position, TouchPhase::Ended)
            }
            InputEvent::TouchDrag(e) if !gesture.mouse && e.start_position == gesture.origin => {
                (e.position, e.phase)
            }
            _ => {
                self.gesture.replace(Some(gesture));
                return;
            }
        };
        gesture.position = at;
        let time = cx
            .background_executor()
            .now()
            .saturating_duration_since(gesture.epoch)
            .as_secs_f64()
            * 1000.;
        let (x, y) = self.coordinates(at);
        gesture.velocity.add(time, y);
        {
            let points = self.points.borrow();
            if points.first().is_none_or(|point| point.extent <= 0.) {
                self.dragging.set(false);
                window.refresh();
                return;
            }
            let sheet = self.options.borrow();
            gesture.machine.update_gesture_layout(
                points.iter().map(|point| point.extent),
                self.index(),
                self.axis_size(window),
                sheet.dismissible,
                sheet.physics,
            );
        }
        let scroll = gesture.scroll.as_ref().map(|handle| SheetScroll {
            at_start: handle.offset().y >= px(0.),
            at_end: -handle.offset().y >= handle.max_offset().y,
        });
        let mut effects = if phase == TouchPhase::Cancelled {
            gesture.machine.cancel(time)
        } else {
            gesture.machine.drag_to(x, y, scroll)
        };
        // Once GPUI has given us the touch stream there are no synthesized
        // scroll events. Drive the registered viewport until the sheet takes over.
        if gesture.machine.scrolling_content() && phase == TouchPhase::Moved {
            effects.push(SheetEffect::Scroll {
                delta: gesture.last_axis - y,
            });
        }
        gesture.last_axis = y;
        if phase == TouchPhase::Ended {
            effects.extend(gesture.machine.up(time, gesture.velocity.velocity(time)));
        }
        let mut velocity = 0.;
        let mut dismiss = false;
        let mut snap = None;
        for effect in effects {
            match effect {
                SheetEffect::Move { extent } => {
                    self.extent.set(extent);
                    self.dragging.set(true);
                    self.suppress_click.set(true);
                    window.prevent_default();
                    window.refresh();
                }
                SheetEffect::Scroll { delta } => {
                    if let Some(handle) = &gesture.scroll {
                        let mut offset = handle.offset();
                        offset.y =
                            (offset.y - px(delta as f32)).clamp(-handle.max_offset().y, px(0.));
                        handle.set_offset(offset);
                        window.prevent_default();
                        window.refresh();
                    }
                }
                SheetEffect::FlingScroll { velocity } => {
                    if let Some(handle) = &gesture.scroll {
                        fling(
                            Rc::downgrade(self),
                            self.scroll_coast.get(),
                            handle.clone(),
                            velocity as f32,
                            window,
                        );
                    }
                }
                SheetEffect::Settle { velocity: v, .. } => velocity = v,
                SheetEffect::Snap { index, .. } => snap = Some(index),
                SheetEffect::Dismiss { .. } | SheetEffect::AttemptDismiss => dismiss = true,
            }
        }
        if phase == TouchPhase::Moved {
            self.gesture.replace(Some(gesture));
            return;
        }
        self.dragging.set(false);
        if !gesture.mouse
            && phase == TouchPhase::Ended
            && !self.suppress_click.get()
            && self
                .handle
                .get()
                .is_some_and(|area| area.contains(&gesture.origin) && area.contains(&at))
            && (gesture.origin - at).magnitude() < self.options.borrow().physics.touch_slop
        {
            self.cycle(event, window, cx);
        } else if dismiss {
            popup.close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::Swipe),
                    event: Some(event),
                },
                None,
                window,
                cx,
            );
        } else if let Some(index) = snap {
            self.step(
                index,
                DrawerSnapPointChangeReason::Swipe,
                Some(event),
                window,
                cx,
            );
        }
        if self.open.get() {
            self.to_target(velocity, window, cx);
            window.refresh();
        }
    }
}

impl Model {
    pub(super) fn cancel_scroll_coast(&self) {
        self.scroll_coast
            .set(self.scroll_coast.get().wrapping_add(1));
    }

    pub(super) fn cancel_wheel(&self) {
        self.wheel.set(self.wheel.get().wrapping_add(1));
        self.wheel_active.set(false);
    }

    // Only scroll input on a scroll-snap viewport can settle the sheet.
    // Programmatic ScrollHandle changes do not dispatch an input event.
    fn scroll<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        self: &Rc<Self>,
        popup: &PopupController<P, R>,
        event: &gpui::ScrollEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        // The pan handler settles at finger release. GPUI's later momentum
        // deltas belong to the scroller, not a new wheel gesture.
        if event.source == gpui::ScrollSource::Touch
            || !self.open.get()
            || !self.uses_scroll_snap(window.last_input_was_touch())
            || window.default_prevented()
            || self.gesture.borrow().is_some()
        {
            return;
        }
        let delta = event.delta.pixel_delta(window.line_height());
        if delta.x.abs() > delta.y.abs() || delta.y == px(0.) {
            return;
        }
        let Some(max) = self.points.borrow().last().map(|p| p.extent) else {
            return;
        };
        if self.options.borrow().scroll.as_ref().is_some_and(|h| {
            h.bounds().contains(&event.position)
                && (h.offset().y < px(0.) || delta.y < px(0.) && self.extent.get() >= max)
        }) {
            return;
        }
        self.interrupt();
        self.extent
            .set((self.extent.get() - f64::from(delta.y)).clamp(0., max));
        self.wheel_active.set(true);
        let token = self.wheel.get().wrapping_add(1);
        self.wheel.set(token);
        window.prevent_default();
        cx.stop_propagation();
        window.refresh();
        let owner = Rc::downgrade(self);
        let api = popup.clone();
        let timer = cx.background_executor().timer(Duration::from_millis(120));
        window
            .spawn(cx, async move |cx| {
                timer.await;
                _ = cx.update(|window, cx| {
                    let Some(model) = owner.upgrade() else { return };
                    if model.wheel.get() != token
                        || !model.open.get()
                        || !model.wheel_active.replace(false)
                    {
                        return;
                    }
                    let extent = model.extent.get();
                    let index = model
                        .points
                        .borrow()
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| {
                            (a.extent - extent)
                                .abs()
                                .total_cmp(&(b.extent - extent).abs())
                        })
                        .map(|(i, _)| i);
                    crate::kernel::with_source(crate::kernel::ChangeSource::Mouse, || {
                        if extent <= 2. {
                            api.close(
                                PopupChangeOptions {
                                    reason: Some(ChangeReason::Swipe),
                                    event: None,
                                },
                                None,
                                window,
                                cx,
                            );
                        } else if let Some(i) = index {
                            model.step(i, DrawerSnapPointChangeReason::Swipe, None, window, cx);
                        }
                    });
                    if model.open.get() {
                        model.to_target(0., window, cx);
                    }
                    window.refresh();
                });
            })
            .detach();
    }
}

fn fling(model: Weak<Model>, coast: u64, handle: ScrollHandle, velocity: f32, window: &Window) {
    if velocity.abs() < 0.02 {
        return;
    }
    let previous = handle.offset();
    window.on_next_frame(move |window, _| {
        if model
            .upgrade()
            .is_none_or(|model| model.scroll_coast.get() != coast)
            || handle.offset() != previous
        {
            return;
        }
        let y = (previous.y - px(velocity * 16.)).clamp(-handle.max_offset().y, px(0.));
        if previous.y != y {
            handle.set_offset(gpui::point(previous.x, y));
            window.refresh();
            fling(model, coast, handle, velocity * 0.92, window);
        }
    });
}

pub(crate) fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    model: Rc<Model>,
    panel: Stateful<Div>,
    popup: &PopupController<P, R>,
    window: &Window,
) -> Stateful<Div> {
    let measure = model.clone();
    let api = popup.clone();
    let down = model.clone();
    let wheel = model.clone();
    let wheel_api = api.clone();
    panel
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let on_handle = down
                .handle
                .get()
                .is_some_and(|area| area.contains(&event.position));
            if (!window.default_prevented() || on_handle)
                && window.captured_hitbox().is_none()
                && !window.last_input_was_touch()
            {
                down.start(event.position, true, window, cx);
            }
        })
        .on_scroll(move |event, window, cx| wheel.scroll(&wheel_api, event, window, cx))
        .flex_none()
        .max_w(window.viewport_size().width)
        .max_h(window.viewport_size().height)
        .child(
            canvas(
                move |bounds, window, cx| {
                    let size = window.viewport_size();
                    let vertical = matches!(
                        measure.options.borrow().side,
                        PhysicalSide::Bottom | PhysicalSide::Top
                    );
                    let axis = |size: gpui::Size<Pixels>| {
                        f64::from(f32::from(if vertical { size.height } else { size.width }))
                    };
                    measure.measure(
                        SnapPointContext {
                            content: axis(bounds.size),
                            container: axis(size),
                            root_font_size: f64::from(f32::from(window.rem_size())),
                        },
                        window,
                        cx,
                    );
                    window.insert_hitbox(bounds, HitboxBehavior::Normal)
                },
                move |_, hitbox, window, _| {
                    let touch = model.clone();
                    let touch_hitbox = hitbox.clone();
                    let owner = api.clone();
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || window.default_prevented() {
                            return;
                        }
                        if event.phase == TouchPhase::Started {
                            if touch
                                .handle
                                .get()
                                .is_some_and(|area| area.contains(&event.start_position))
                                && touch_hitbox.is_hovered_at(event.start_position, window)
                            {
                                touch.start(event.start_position, false, window, cx);
                                if touch.gesture.borrow().is_some() {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                            }
                        } else {
                            touch.update(&owner, InputEvent::TouchDrag(event.clone()), window, cx);
                        }
                    });
                    // Let GPUI recognize taps, long presses and child drags on the
                    // panel. Its pan stream keeps the original point and reports
                    // incremental movement, including when crossing the panel edge.
                    let pan = model.clone();
                    let owner = api.clone();
                    window.on_mouse_event(move |event: &gpui::ScrollEvent, phase, window, cx| {
                        if !phase.bubble()
                            || event.source != gpui::ScrollSource::Touch
                            || window.default_prevented()
                        {
                            return;
                        }
                        let origin = event.position;
                        let delta = event.delta.pixel_delta(window.line_height());
                        if event.touch_phase == TouchPhase::Started
                            && hitbox.is_hovered_at(origin, window)
                        {
                            let (cross, along) = pan.coordinates(delta);
                            if cross.abs() > along.abs() {
                                return;
                            }
                            pan.start(origin, false, window, cx);
                        }
                        let position = pan
                            .gesture
                            .borrow()
                            .as_ref()
                            .filter(|g| !g.mouse && g.origin == origin)
                            .map(|g| g.position + delta);
                        if let Some(position) = position {
                            pan.update(
                                &owner,
                                InputEvent::TouchDrag(TouchDragEvent {
                                    start_position: origin,
                                    position,
                                    phase: if event.touch_phase == TouchPhase::Started {
                                        TouchPhase::Moved
                                    } else {
                                        event.touch_phase
                                    },
                                }),
                                window,
                                cx,
                            );
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                    let moving = model.clone();
                    let owner = api.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture
                            && event.pressed_button == Some(MouseButton::Left)
                        {
                            moving.update(&owner, InputEvent::MouseMove(event.clone()), window, cx);
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture {
                            model.update(&api, InputEvent::MouseUp(event.clone()), window, cx);
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
}

pub(crate) fn place(
    id: SharedString,
    model: &Model,
    layer: impl IntoElement,
    window: &Window,
) -> AnyElement {
    let size = window.viewport_size();
    let shift = px((model.size.get() - model.extent.get()) as f32);
    // The size is measured in prepaint, after the position for this frame
    // was computed. Avoid flashing a fully expanded sheet on that first draw.
    let opacity = if model.size.get() == 0. {
        0.
    } else {
        model.opacity.get()
    };
    let viewport = div()
        .opacity(opacity)
        .w(size.width)
        .h(size.height)
        .flex()
        .overflow_hidden();
    let viewport = match model.options.borrow().side {
        PhysicalSide::Bottom => viewport.flex_col().justify_end().top(shift),
        PhysicalSide::Top => viewport.flex_col().top(-shift),
        PhysicalSide::Right => viewport.justify_end().left(shift),
        PhysicalSide::Left => viewport.left(-shift),
    };
    let surface = anchored()
        .position(Point::default())
        .child(viewport.child(layer));
    div().id(id).child(deferred(surface)).into_any_element()
}
