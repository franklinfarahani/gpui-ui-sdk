use super::*;
use gpui::{InputEvent, TouchEvent, TouchId, TouchPhase};
use std::cell::RefCell;

fn dispatch(phase: TouchPhase, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    window.dispatch_event(
        TouchEvent {
            id: TouchId(1),
            phase,
            position,
            ..Default::default()
        }
        .to_platform_input(),
        cx,
    );
}

fn bounds(drawer: &Entity<Popup>, cx: &App) -> Bounds<Pixels> {
    drawer
        .read(cx)
        .mounted
        .as_ref()
        .unwrap()
        .bounds
        .get()
        .unwrap()
}

#[gpui::test]
fn drawer_native_touch_locks_axis_cancels_and_snaps(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let drawer = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Drawer::build("Drawer", Side::Bottom, body).snap_points(
                    [px(120.), px(240.)],
                    0,
                    Some(0),
                ),
                window,
                cx,
            )
            .1
        })
    });
    cx.run_until_parked();
    let grip = cx.update(|_, cx| {
        let bounds = bounds(&drawer, cx);
        point(bounds.center().x, bounds.top() + px(9.))
    });
    for (phase, offset) in [
        (TouchPhase::Started, point(px(0.), px(0.))),
        (TouchPhase::Moved, point(px(0.), px(4.))),
        (TouchPhase::Ended, point(px(0.), px(4.))),
        (TouchPhase::Started, point(px(0.), px(0.))),
        (TouchPhase::Moved, point(px(40.), px(-2.))),
        (TouchPhase::Moved, point(px(40.), px(-105.))),
        (TouchPhase::Ended, point(px(40.), px(-105.))),
    ] {
        cx.update(|window, cx| dispatch(phase, grip + offset, window, cx));
    }
    assert_eq!(
        drawer.read_with(cx, |drawer, _| drawer.snap_index()),
        Some(0)
    );

    let lifted = grip - point(px(0.), px(100.));
    cx.update(|window, cx| dispatch(TouchPhase::Started, grip, window, cx));
    cx.update(|window, cx| dispatch(TouchPhase::Moved, lifted, window, cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| bounds(&drawer, cx).size.height), px(212.));
    cx.update(|window, cx| dispatch(TouchPhase::Cancelled, lifted, window, cx));
    clock.advance_clock(Duration::from_secs(2));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| bounds(&drawer, cx).size.height), px(120.));

    cx.update(|window, cx| dispatch(TouchPhase::Started, grip, window, cx));
    cx.update(|window, cx| dispatch(TouchPhase::Moved, lifted, window, cx));
    cx.update(|window, cx| dispatch(TouchPhase::Ended, lifted, window, cx));
    assert_eq!(
        drawer.read_with(cx, |drawer, _| drawer.snap_index()),
        Some(1)
    );
    clock.advance_clock(Duration::from_secs(2));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| bounds(&drawer, cx).size.height), px(240.));
    assert_eq!(
        drawer.read_with(cx, |drawer, _| drawer.effective_modality()),
        Modality::Modal
    );

    let grip = grip - point(px(0.), px(120.));
    cx.update(|window, cx| dispatch(TouchPhase::Started, grip, window, cx));
    cx.update(|window, cx| {
        dispatch(
            TouchPhase::Moved,
            grip + point(px(0.), px(235.)),
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        dispatch(
            TouchPhase::Ended,
            grip + point(px(0.), px(235.)),
            window,
            cx,
        )
    });
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
}

#[gpui::test]
fn drawer_native_touch_reports_refusal_and_respects_controlled_close(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let reasons = Rc::new(RefCell::new(Vec::new()));
    for dismissible in [false, true] {
        let (id, drawer) = cx.update(|window, cx| {
            let reasons = reasons.clone();
            host.update(cx, |host, cx| {
                host.open(
                    Drawer::build("Drawer", Side::Right, body)
                        .snap_points([px(120.)], 0, None)
                        .dismissible(dismissible)
                        .controlled()
                        .on_dismiss_attempt(move |details| {
                            assert!(matches!(
                                details.event,
                                Some(crate::kernel::InputEvent::TouchDrag(_))
                            ));
                            reasons.borrow_mut().push(details.reason)
                        }),
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        let grip = cx.update(|_, cx| {
            let bounds = bounds(&drawer, cx);
            point(bounds.center().x, bounds.top() + px(9.))
        });
        let end = grip + point(px(110.), px(0.));
        cx.update(|window, cx| dispatch(TouchPhase::Started, grip, window, cx));
        cx.update(|window, cx| dispatch(TouchPhase::Moved, end, window, cx));
        cx.update(|window, cx| dispatch(TouchPhase::Ended, end, window, cx));
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        clock.advance_clock(Duration::from_secs(2));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| bounds(&drawer, cx).size.width), px(120.));
        if dismissible {
            host.read_with(cx, |host, _| {
                assert_eq!(
                    host.entry(id).unwrap().pending_close,
                    Some((ChangeReason::Swipe, None))
                );
            });
            cx.update(|window, cx| {
                host.update(cx, |host, cx| {
                    assert!(host.apply_controlled_close(id, window, cx));
                })
            });
        } else {
            assert_eq!(reasons.take(), [DismissAttemptReason::Swipe]);
            cx.update(|window, cx| {
                host.update(cx, |host, cx| {
                    assert!(host.request_close(id, ChangeReason::Imperative, None, window, cx));
                    assert!(host.apply_controlled_close(id, window, cx));
                })
            });
        }
    }
}
