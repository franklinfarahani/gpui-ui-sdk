//! Touch dismissal for a bottom sheet with one content snap point.

use super::core::{SelectApi, how};
use crate::{
    kernel::{ChangeReason, InputEvent},
    motion::{SHEET_PHYSICS, VelocityTracker, choose_snap_target, create_velocity_tracker},
};
use gpui::{
    AnyElement, App, Bounds, DispatchPhase, HitboxBehavior, Pixels, Point, ScrollEvent,
    ScrollSource, TouchDragEvent, TouchPhase, Window, canvas, div, prelude::*, px,
};
use std::rc::Rc;
use web_time::Instant;

pub(super) struct SwipeGesture {
    origin: Point<Pixels>,
    position: Point<Pixels>,
    started: Instant,
    velocity: VelocityTracker,
    extent: Pixels,
    dragging: bool,
}

impl SwipeGesture {
    fn displacement(&self) -> Pixels {
        self.position.y - self.origin.y
    }
}

/// Install the gesture target on the measured content, inside the full-window viewport.
pub(super) fn bind_sheet_swipe(
    content: AnyElement,
    owner: &Rc<crate::kernel::PrimitiveInstance<SelectApi>>,
) -> AnyElement {
    let offset = owner
        .sheet_swipe
        .borrow()
        .as_ref()
        .filter(|gesture| gesture.dragging)
        .map_or(px(0.), |gesture| gesture.displacement().max(px(0.)));
    let owner = Rc::downgrade(owner);
    div()
        .relative()
        .top(offset)
        .child(content)
        .child(
            canvas(
                |bounds, window, _| (bounds, window.insert_hitbox(bounds, HitboxBehavior::Normal)),
                move |_, (bounds, hitbox), window, _| {
                    let drag_owner = owner.clone();
                    let drag_hitbox = hitbox.clone();
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || window.default_prevented() {
                            return;
                        }
                        if let Some(owner) = drag_owner.upgrade() {
                            if event.phase == TouchPhase::Started {
                                if drag_hitbox.is_hovered_at(event.start_position, window) {
                                    start(&owner, event.start_position, bounds, cx);
                                }
                            } else {
                                update(&owner, event, window, cx);
                            }
                        }
                    });
                    let pan_owner = owner.clone();
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.source != ScrollSource::Touch
                            || window.default_prevented()
                        {
                            return;
                        }
                        let Some(owner) = pan_owner.upgrade() else {
                            return;
                        };
                        if event.touch_phase == TouchPhase::Started
                            && hitbox.is_hovered_at(event.position, window)
                        {
                            start(&owner, event.position, bounds, cx);
                        }
                        let position = owner
                            .sheet_swipe
                            .borrow()
                            .as_ref()
                            .filter(|gesture| gesture.origin == event.position)
                            .map(|gesture| {
                                gesture.position + event.delta.pixel_delta(window.line_height())
                            });
                        if let Some(position) = position {
                            update(
                                &owner,
                                &TouchDragEvent {
                                    start_position: event.position,
                                    position,
                                    phase: if event.touch_phase == TouchPhase::Started {
                                        TouchPhase::Moved
                                    } else {
                                        event.touch_phase
                                    },
                                },
                                window,
                                cx,
                            );
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

fn start(owner: &SelectApi, origin: Point<Pixels>, bounds: Bounds<Pixels>, cx: &App) {
    if !owner.is_open() || !owner.sheet.get() || owner.sheet_swipe.borrow().is_some() {
        return;
    }
    if owner.scroller().is_some_and(|part| {
        part.scroll().bounds().contains(&origin) && part.scroll().offset().y < px(0.)
    }) {
        return;
    }
    let mut velocity = create_velocity_tracker(Default::default());
    velocity.add(0., f64::from(f32::from(origin.y)));
    owner.sheet_swipe.replace(Some(SwipeGesture {
        origin,
        position: origin,
        started: cx.background_executor().now(),
        velocity,
        extent: bounds.size.height,
        dragging: false,
    }));
}

fn update(owner: &SelectApi, event: &TouchDragEvent, window: &mut Window, cx: &mut App) {
    let Some(mut gesture) = owner.sheet_swipe.take() else {
        return;
    };
    if !owner.is_open() || !owner.sheet.get() {
        return;
    }
    if gesture.origin != event.start_position {
        owner.sheet_swipe.replace(Some(gesture));
        return;
    }

    let physics = SHEET_PHYSICS.ios;
    gesture.position = event.position;
    let down = f64::from(f32::from(gesture.displacement()));
    let across = f64::from(f32::from(event.position.x - gesture.origin.x)).abs();
    let time = cx
        .background_executor()
        .now()
        .saturating_duration_since(gesture.started)
        .as_secs_f64()
        * 1000.;
    if event.phase == TouchPhase::Moved {
        if !gesture.dragging {
            if down.abs().max(across) < physics.touch_slop {
                owner.sheet_swipe.replace(Some(gesture));
                return;
            }
            if down < across {
                return;
            }
            gesture.dragging = true;
        }
        gesture
            .velocity
            .add(time, f64::from(f32::from(event.position.y)));
        owner.sheet_swipe.replace(Some(gesture));
    } else if !gesture.dragging {
        return;
    } else if event.phase == TouchPhase::Ended {
        let extent = f64::from(f32::from(gesture.extent));
        let rest = choose_snap_target(
            (extent - down).clamp(0., extent),
            -gesture.velocity.velocity(time),
            &[0., extent],
            physics.projection_rate,
            physics.min_fling_velocity,
            physics.skip_snap_points,
        );
        if extent > 0. && rest == Some(0) {
            owner.hide(
                how(
                    ChangeReason::Swipe,
                    Some(InputEvent::TouchDrag(event.clone())),
                ),
                true,
                window,
                cx,
            );
        }
    }
    owner.context.notify(cx);
    window.prevent_default();
    cx.stop_propagation();
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "select")))]
mod tests {
    use super::*;
    use crate::select::{
        Select, SelectContent, SelectController, SelectPresentation, SelectTrigger,
    };
    use gpui::{Context, Render, TestAppContext, TouchEvent, TouchId, point};
    use std::cell::RefCell;

    struct Fixture {
        select: SelectController,
        dismissible: bool,
        changes: Rc<RefCell<Vec<ChangeReason>>>,
        attempts: Rc<RefCell<Vec<ChangeReason>>>,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changes = self.changes.clone();
            let attempts = self.attempts.clone();
            Select::new()
                .controller(&self.select)
                .presentation(SelectPresentation::Sheet)
                .default_open(true)
                .dismissible(self.dismissible)
                .on_open_change(move |next, details, _, _| {
                    assert!(!next);
                    assert!(matches!(details.event, Some(InputEvent::TouchDrag(_))));
                    changes.borrow_mut().push(details.reason);
                })
                .on_dismiss_attempt(move |details, _, _| {
                    assert!(matches!(details.event, Some(InputEvent::TouchDrag(_))));
                    attempts.borrow_mut().push(details.reason);
                })
                .child(SelectTrigger::new().child("Choose"))
                .child(SelectContent::new().h(px(160.)).child("Sheet"))
        }
    }

    #[gpui::test]
    fn select_sheet_touch_drag_dismisses_or_reports_refusal(cx: &mut TestAppContext) {
        for dismissible in [false, true] {
            let changes = Rc::new(RefCell::new(Vec::new()));
            let attempts = Rc::new(RefCell::new(Vec::new()));
            let select = SelectController::new();
            let mut view = crate::testing::mount(cx, |_, _| Fixture {
                select: select.clone(),
                dismissible,
                changes: changes.clone(),
                attempts: attempts.clone(),
            });
            let before = view.context().debug_bounds("select-content").unwrap();
            let start = point(before.center().x, before.top() + px(12.));
            let drag = |phase, position| TouchEvent {
                id: TouchId(1),
                phase,
                position,
                ..Default::default()
            };
            for completion in [TouchPhase::Cancelled, TouchPhase::Ended] {
                let end = start + point(px(0.), px(120.));
                let context = view.context();
                context.simulate_event(drag(TouchPhase::Started, start));
                context.simulate_event(drag(TouchPhase::Moved, end));
                context.run_until_parked();
                let moved = context.debug_bounds("select-content").unwrap();
                assert!(moved.top() > before.top());
                context.simulate_event(drag(completion, end));
                context.run_until_parked();
                if completion == TouchPhase::Cancelled {
                    assert_eq!(context.debug_bounds("select-content"), Some(before));
                    assert!(changes.borrow().is_empty());
                    assert!(attempts.borrow().is_empty());
                }
            }
            let still_open = select.0.instance().unwrap().is_open();
            assert_eq!(still_open, !dismissible);
            if dismissible {
                assert_eq!(*changes.borrow(), [ChangeReason::Swipe]);
                assert!(attempts.borrow().is_empty());
            } else {
                assert!(changes.borrow().is_empty());
                assert_eq!(*attempts.borrow(), [ChangeReason::Swipe]);
                assert_eq!(view.context().debug_bounds("select-content"), Some(before));
            }
        }
    }
}
