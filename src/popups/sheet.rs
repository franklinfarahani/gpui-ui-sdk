//! Native touch driver for a popup that presents as a sheet.

use super::{PopupChangeOptions, PopupController};
use crate::{
    kernel::{ChangeReason, InputEvent},
    motion::{
        SheetEffect, SheetMachine, SheetPhysics, SnapPoint, VelocityOptions, VelocityTracker,
        create_velocity_tracker,
        snap_points::{ResolvedSnapPoint, SnapPointContext, resolve_snap_points},
    },
};
use gpui::{
    App, Bounds, DispatchPhase, Div, Hitbox, HitboxBehavior, Pixels, SharedString, Stateful,
    TouchDragEvent, TouchPhase, Window, canvas, prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use web_time::Instant;

struct Gesture {
    sheet: SheetMachine,
    velocity: VelocityTracker,
    epoch: Instant,
    extent: f64,
    origin: gpui::Point<Pixels>,
}

#[derive(Default)]
struct Surface {
    gesture: RefCell<Option<Gesture>>,
    shift: Cell<Pixels>,
    settle: Cell<u64>,
    points: RefCell<Vec<ResolvedSnapPoint>>,
    resting: RefCell<Option<String>>,
    full_extent: Cell<f64>,
}

impl Surface {
    fn measure(&self, authored: &[SnapPoint], bounds: Bounds<Pixels>, window: &Window) {
        let extent = f64::from(f32::from(bounds.size.height));
        let viewport = f64::from(f32::from(window.viewport_size().height));
        let context = SnapPointContext {
            content: extent,
            container: viewport,
            root_font_size: f64::from(f32::from(window.rem_size())),
        };
        let authored = if authored.is_empty() {
            &[SnapPoint::Content]
        } else {
            authored
        };
        let points = resolve_snap_points(authored, context);
        if self.full_extent.get() == extent && *self.points.borrow() == points {
            return;
        }
        self.full_extent.set(extent);
        self.points.replace(points);
        if self.gesture.borrow().is_none() {
            let next_shift = self.rest_shift();
            if self.shift.replace(next_shift) != next_shift {
                window.on_next_frame(|window, _| window.refresh());
            }
        }
    }

    fn resting_index(&self, points: &[ResolvedSnapPoint]) -> usize {
        self.resting
            .borrow()
            .as_ref()
            .and_then(|id| points.iter().position(|point| point.ids.contains(id)))
            .unwrap_or(0)
    }

    fn rest_shift(&self) -> Pixels {
        let points = self.points.borrow();
        let target = points.get(self.resting_index(&points));
        target.map_or(px(0.), |target| {
            px((self.full_extent.get() - target.extent) as f32)
        })
    }

    fn start(&self, event: &TouchDragEvent, dismissible: bool, window: &Window, cx: &App) {
        let extent = self.full_extent.get();
        let viewport = f64::from(f32::from(window.viewport_size().height));
        let points = self.points.borrow();
        let extents: Vec<_> = points.iter().map(|point| point.extent).collect();
        let Some(mut sheet) = SheetMachine::new(
            &extents,
            Some(self.resting_index(&points)),
            viewport,
            dismissible,
            false,
            SheetPhysics::default(),
        ) else {
            return;
        };
        let x = f64::from(f32::from(event.start_position.x));
        let y = f64::from(f32::from(event.start_position.y));
        sheet.down(0., x, y, false);
        let mut velocity = create_velocity_tracker(VelocityOptions::default());
        velocity.add(0., y);
        self.gesture.replace(Some(Gesture {
            sheet,
            velocity,
            epoch: cx.background_executor().now(),
            extent,
            origin: event.start_position,
        }));
        self.settle.set(self.settle.get().wrapping_add(1));
    }
}

pub(super) fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    el: Stateful<Div>,
    controller: &PopupController<P, R>,
    dismissible: bool,
    snap_points: Vec<SnapPoint>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let key = SharedString::from(format!("popup-sheet-{:p}", Rc::as_ptr(&controller.0)));
    let owner = Rc::downgrade(&controller.0);
    bind_surface(
        el,
        key,
        dismissible,
        snap_points,
        window,
        cx,
        move |event, window, cx| {
            if let Some(popup) = owner.upgrade() {
                PopupController(popup).close(
                    PopupChangeOptions {
                        reason: Some(ChangeReason::Swipe),
                        event: Some(InputEvent::TouchDrag(event.clone())),
                    },
                    None,
                    window,
                    cx,
                );
            }
        },
    )
}

pub(crate) fn bind_surface(
    el: Stateful<Div>,
    key: SharedString,
    dismissible: bool,
    snap_points: Vec<SnapPoint>,
    window: &mut Window,
    cx: &mut App,
    on_dismiss: impl Fn(&TouchDragEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let surface = window
        .use_keyed_state(key, cx, |_, _| Rc::new(Surface::default()))
        .read(cx)
        .clone();
    let shift = surface.shift.get();
    let on_dismiss = Rc::new(on_dismiss);
    el.relative()
        .top(shift)
        .w(window.viewport_size().width)
        .max_h(window.viewport_size().height)
        .child(
            canvas(
                {
                    let surface = surface.clone();
                    move |bounds, window, _| {
                        surface.measure(&snap_points, bounds, window);
                        window.insert_hitbox(bounds, HitboxBehavior::Normal)
                    }
                },
                move |_, hitbox: Hitbox, window, _| {
                    let on_dismiss = on_dismiss.clone();
                    let surface = surface.clone();
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || window.default_prevented() {
                            return;
                        }
                        if event.phase == TouchPhase::Started {
                            if hitbox.is_hovered_at(event.start_position, window) {
                                surface.start(event, dismissible, window, cx);
                            }
                            return;
                        }
                        let dismiss = update(&surface, event, window, cx);
                        if dismiss {
                            // A refused or controlled close leaves the sheet at its resting extent.
                            surface.shift.set(surface.rest_shift());
                            on_dismiss(event, window, cx);
                            window.refresh();
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
}

fn update(
    surface: &Rc<Surface>,
    event: &TouchDragEvent,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let mut active = surface.gesture.borrow_mut();
    let Some(gesture) = active
        .as_mut()
        .filter(|gesture| gesture.origin == event.start_position)
    else {
        return false;
    };
    let time = cx
        .background_executor()
        .now()
        .saturating_duration_since(gesture.epoch)
        .as_secs_f64()
        * 1_000.;
    let x = f64::from(f32::from(event.position.x));
    let y = f64::from(f32::from(event.position.y));
    gesture.velocity.add(time, y);
    let effects = match event.phase {
        TouchPhase::Moved => gesture.sheet.drag_to(x, y, None),
        TouchPhase::Ended => {
            gesture.sheet.drag_to(x, y, None);
            gesture.sheet.up(time, gesture.velocity.velocity(time))
        }
        TouchPhase::Cancelled => gesture.sheet.cancel(time),
        TouchPhase::Started => return false,
    };
    let mut dismiss = false;
    let mut animating = false;
    for effect in effects {
        match effect {
            SheetEffect::Move { extent } => {
                surface.shift.set(px((gesture.extent - extent) as f32));
                window.prevent_default();
                window.refresh();
            }
            SheetEffect::Settle { .. } => animating = true,
            SheetEffect::Snap { index, .. } => {
                if let Some(point) = surface.points.borrow().get(index) {
                    surface.resting.replace(Some(point.id.clone()));
                }
            }
            SheetEffect::Dismiss { .. } | SheetEffect::AttemptDismiss => dismiss = true,
            _ => {}
        }
    }
    if dismiss {
        active.take();
        return true;
    }
    if animating {
        let surface = surface.clone();
        let token = surface.settle.get();
        window.on_next_frame(move |window, cx| settle(surface, token, time, window, cx));
    } else if event.phase != TouchPhase::Moved {
        active.take();
    }
    false
}

fn settle(surface: Rc<Surface>, token: u64, started: f64, window: &mut Window, cx: &mut App) {
    if surface.settle.get() != token {
        return;
    }
    let mut active = surface.gesture.borrow_mut();
    let Some(gesture) = active.as_mut() else {
        return;
    };
    let now = cx
        .background_executor()
        .now()
        .saturating_duration_since(gesture.epoch)
        .as_secs_f64()
        * 1_000.;
    let (extent, velocity) = gesture.sheet.motion(now);
    let remaining = gesture.extent - extent;
    let target_shift = f64::from(f32::from(surface.rest_shift()));
    if cx.reduce_motion()
        || now - started > 500.
        || ((remaining - target_shift).abs() < 0.25 && velocity.abs() < 0.01)
    {
        active.take();
        surface.shift.set(surface.rest_shift());
    } else {
        surface.shift.set(px(remaining as f32));
        let surface = surface.clone();
        window.on_next_frame(move |window, cx| settle(surface, token, started, window, cx));
    }
    window.refresh();
}
