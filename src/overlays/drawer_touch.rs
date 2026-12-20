use super::{ChangeReason, DrawerState, OverlayHost, Popup, Presentation, Side};
use crate::motion::{
    SheetEffect, SheetMachine, SheetPhysics, SheetSnapReason, VelocityOptions, VelocityTracker,
    create_velocity_tracker, solve_spring,
};
use gpui::{
    App, Context, HitboxBehavior, IntoElement, Pixels, Point, Styled, TouchDragEvent, TouchPhase,
    Window, canvas, px,
};
use web_time::Instant;

#[derive(Debug)]
pub(super) struct DrawerTouch {
    sheet: SheetMachine,
    epoch: Instant,
    velocity: Option<VelocityTracker>,
    settle_end: Option<f64>,
}

impl DrawerTouch {
    fn time(&self, cx: &App) -> f64 {
        (cx.background_executor().now() - self.epoch).as_secs_f64() * 1000.
    }

    fn finish_settle(&mut self, time: f64) {
        if self.settle_end.is_some_and(|end| time >= end) {
            self.sheet.settled();
            self.settle_end = None;
        }
    }

    fn apply(&mut self, effects: &[SheetEffect], time: f64, reduced_motion: bool) {
        for &effect in effects {
            if let SheetEffect::Settle {
                from,
                to,
                velocity,
                response,
                damping_ratio,
            } = effect
            {
                self.settle_end = Some(if reduced_motion {
                    time
                } else {
                    time + f64::from(
                        solve_spring(response, damping_ratio, from - to, velocity).settle_time(),
                    )
                });
            }
        }
    }
}

impl Side {
    fn touch_axes(self, position: Point<Pixels>) -> (f64, f64) {
        let (x, y) = (f64::from(position.x), f64::from(position.y));
        match self {
            Side::Bottom => (x, y),
            Side::Top => (x, -y),
            Side::Right => (y, x),
            Side::Left => (y, -x),
        }
    }
}

impl DrawerState {
    pub(super) fn extent(&mut self, window: &Window, cx: &App) -> Pixels {
        let Some(touch) = &mut self.touch else {
            return self.points[self.index] + self.travel;
        };
        let time = touch.time(cx);
        touch.finish_settle(time);
        if touch.settle_end.is_some() {
            window.request_animation_frame();
        } else if touch.velocity.is_none() {
            self.touch = None;
            return self.points[self.index];
        }
        px(touch.sheet.motion(time).0 as f32)
    }
}

impl Popup {
    pub(super) fn drawer_touch_grip(cx: &Context<Self>) -> impl IntoElement {
        let popup = cx.weak_entity();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.phase == TouchPhase::Started
                        && hitbox.is_hovered(window)
                        && !window.default_prevented()
                        && popup
                            .update(cx, |popup, cx| popup.start_drawer_touch(event, window, cx))
                            .unwrap_or(false)
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn start_drawer_touch(
        &mut self,
        event: &TouchDragEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Presentation::Drawer(side), Some(drawer)) = (self.presentation, &mut self.drawer)
        else {
            return false;
        };
        if drawer.gesture_start.is_some()
            || drawer
                .touch
                .as_ref()
                .is_some_and(|touch| touch.velocity.is_some())
            || !self.mounted.as_ref().is_some_and(|mounted| mounted.active)
        {
            return false;
        }
        let touch = if let Some(touch) = &mut drawer.touch {
            touch
        } else {
            let viewport = window.viewport_size();
            let dimension = match side {
                Side::Top | Side::Bottom => viewport.height,
                Side::Left | Side::Right => viewport.width,
            };
            let points: Vec<_> = drawer.points.iter().copied().map(f64::from).collect();
            let Some(sheet) = SheetMachine::new(
                &points,
                Some(drawer.index),
                f64::from(dimension),
                self.dismissible,
                false,
                SheetPhysics::default(),
            ) else {
                return false;
            };
            drawer.touch.insert(DrawerTouch {
                sheet,
                epoch: cx.background_executor().now(),
                velocity: None,
                settle_end: None,
            })
        };
        let (x, y) = side.touch_axes(event.start_position);
        let time = touch.time(cx);
        touch.finish_settle(time);
        touch.settle_end = None;
        touch.sheet.down(time, x, y, false);
        touch
            .velocity
            .insert(create_velocity_tracker(VelocityOptions::default()))
            .add(time, y);
        cx.notify();
        true
    }
}

impl OverlayHost {
    pub(super) fn continue_drawer_touch(
        &mut self,
        event: &TouchDragEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.entries.iter().rev().find(|entry| {
            entry
                .popup
                .read(cx)
                .drawer
                .as_ref()
                .and_then(|drawer| drawer.touch.as_ref())
                .is_some_and(|touch| touch.velocity.is_some())
        }) else {
            return;
        };
        let (id, popup) = (entry.id, entry.popup.clone());
        let (dismiss, attempt) = popup.update(cx, |popup, cx| {
            let previous_modality = popup.effective_modality();
            let Presentation::Drawer(side) = popup.presentation else {
                unreachable!()
            };
            let drawer = popup.drawer.as_mut().unwrap();
            let touch = drawer.touch.as_mut().unwrap();
            let time = touch.time(cx);
            let (x, y) = side.touch_axes(event.position);
            let effects = match event.phase {
                TouchPhase::Moved => {
                    touch.velocity.as_mut().unwrap().add(time, y);
                    touch.sheet.drag_to(x, y, None)
                }
                TouchPhase::Ended => {
                    touch.sheet.drag_to(x, y, None);
                    touch
                        .sheet
                        .up(time, touch.velocity.take().unwrap().velocity(time))
                }
                TouchPhase::Cancelled => {
                    touch.velocity = None;
                    touch.sheet.cancel(time)
                }
                TouchPhase::Started => unreachable!(),
            };
            let mut dismiss = false;
            let mut attempt = false;
            for effect in &effects {
                match *effect {
                    SheetEffect::Snap { index, .. } => drawer.index = index,
                    SheetEffect::Settle { to, .. } => {
                        if let Some(index) = drawer
                            .points
                            .iter()
                            .position(|point| f64::from(*point) == to)
                        {
                            drawer.index = index;
                        }
                    }
                    SheetEffect::Dismiss { .. } => dismiss = true,
                    SheetEffect::AttemptDismiss => attempt = true,
                    _ => {}
                }
            }
            touch.apply(&effects, time, cx.reduce_motion());
            popup.modality_changed(previous_modality, window, cx);
            (dismiss, attempt)
        });
        if dismiss || attempt {
            self.request_close_from(
                id,
                ChangeReason::Swipe,
                None,
                Some(crate::kernel::InputEvent::TouchDrag(event.clone())),
                window,
                cx,
            );
        }
        if dismiss && self.entry(id).is_some() {
            popup.update(cx, |popup, cx| {
                let drawer = popup.drawer.as_mut().unwrap();
                let touch = drawer.touch.as_mut().unwrap();
                let time = touch.time(cx);
                let effects = touch
                    .sheet
                    .snap_to(drawer.index, time, SheetSnapReason::Imperative);
                touch.apply(&effects, time, cx.reduce_motion());
                cx.notify();
            });
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}
