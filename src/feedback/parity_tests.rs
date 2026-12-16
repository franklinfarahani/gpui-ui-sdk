use super::*;
use gpui::{Modifiers, TestAppContext, point};

#[gpui::test]
fn toast_update_and_dismiss_all_preserve_queue_identity(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(Toaster::new);
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let received = reasons.clone();
    let _sub = cx.update(|_, cx| {
        cx.subscribe(&region, move |_, event: &ToastDismissed, _| {
            received.borrow_mut().push((event.id.clone(), event.reason));
        })
    });
    let (older, newer) = region.update_in(cx, |view, window, cx| {
        let older = view.push(Toast::new("Saving"), cx);
        let newer = view.push(Toast::new("Newer"), cx);
        let mut replacement = Toast::new("Saved");
        replacement.kind = ToastKind::Success;
        replacement.duration = ToastDuration::Timed(Duration::from_secs(2));
        assert!(view.update(&older, replacement, cx));
        assert_eq!(view.items.len(), 2);
        assert_eq!(view.items[0].id, newer);
        assert_eq!(view.items[1].toast.title.as_ref(), "Saved");
        assert_eq!(view.items[1].toast.kind, ToastKind::Success);
        assert_eq!(view.items[1].lifetime, Some(Duration::from_secs(2)));
        assert!(view.dismiss(&older, window, cx));
        assert!(!view.update(&older, Toast::new("Again"), cx));
        view.dismiss_all(window, cx);
        assert!(!view.contains(&newer));
        (older, newer)
    });
    assert_eq!(
        *reasons.borrow(),
        [
            (older, ToastDismissReason::Imperative),
            (newer, ToastDismissReason::Imperative)
        ]
    );
}

#[gpui::test]
fn tracked_toast_replaces_loading_with_success_or_error(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(Toaster::new);
    let finished = Rc::new(std::cell::Cell::new(false));
    let (saved, failed, discarded) = region.update_in(cx, |view, window, cx| {
        let saved = view.track_task(
            Toast::new("Saving"),
            Task::ready(Ok::<_, ()>("report.pdf")),
            |name| Toast::new(format!("Saved {name}")),
            |_| unreachable!(),
            cx,
        );
        assert!(view.items[0].lifetime.is_none());
        assert_eq!(view.items[0].toast.kind, ToastKind::Loading);
        let failed = view.track_task(
            Toast::new("Saving"),
            Task::ready(Err::<(), _>("offline")),
            |_| unreachable!(),
            |error| {
                let mut toast = Toast::new("Failed");
                toast.description = Some(error.into());
                toast
            },
            cx,
        );
        let ran = finished.clone();
        let task = cx.spawn(async move |_, _| {
            ran.set(true);
            Ok::<_, ()>(())
        });
        let discarded = view.track_task(
            Toast::new("Saving"),
            task,
            |()| panic!("dismissed toast must not be replaced"),
            |_| unreachable!(),
            cx,
        );
        assert!(view.dismiss(&discarded, window, cx));
        (saved, failed, discarded)
    });
    cx.run_until_parked();
    region.read_with(cx, |view, _| {
        let saved = view.items.iter().find(|item| item.id == saved).unwrap();
        assert_eq!(saved.toast.title.as_ref(), "Saved report.pdf");
        assert_eq!(saved.toast.kind, ToastKind::Success);
        assert_eq!(saved.remaining, Some(Duration::from_secs(5)));
        let failed = view.items.iter().find(|item| item.id == failed).unwrap();
        assert_eq!(failed.toast.kind, ToastKind::Error);
        assert_eq!(failed.toast.description.as_deref(), Some("offline"));
        assert!(finished.get());
        assert!(!view.contains(&discarded));
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_leave_cancels_pending_open_and_disabling_open_tooltip_allows_leave(
    cx: &mut TestAppContext,
) {
    let clock = cx.background_executor.clone();
    let (tooltip, cx) = cx.add_window_view(|window, cx| {
        Tooltip::new(
            "Tooltip",
            |_, _| {
                div()
                    .debug_selector(|| "hover-parity-trigger".into())
                    .size(px(40.))
                    .into_any_element()
            },
            HoverOptions {
                delay: Duration::from_millis(100),
                ..HoverOptions::default()
            },
            window,
            cx,
        )
    });
    let inside = cx.debug_bounds("hover-parity-trigger").unwrap().center();
    let outside = point(px(100.), px(100.));
    cx.simulate_mouse_move(inside, None, gpui::Modifiers::default());
    cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(!tooltip.read_with(cx, |view, _| view.is_open()));
    cx.simulate_mouse_move(inside, None, gpui::Modifiers::default());
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(tooltip.read_with(cx, |view, _| view.is_open()));
    tooltip.update(cx, |view, _| view.set_disabled(true));
    assert!(tooltip.read_with(cx, |view, _| view.is_open()));
    cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!tooltip.read_with(cx, |view, _| view.is_open()));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn three_nested_tooltips_resume_in_order_or_skip_inactive_triggers(cx: &mut TestAppContext) {
    let nested = Rc::new(RefCell::new(None));
    let handles = nested.clone();
    let options = HoverOptions {
        delay: Duration::ZERO,
        ..HoverOptions::default()
    };
    let (outer, cx) = cx.add_window_view(|window, cx| {
        let inner = cx.new(|cx| {
            Tooltip::new(
                "Inner",
                |_, _| {
                    div()
                        .debug_selector(|| "inner-parity".into())
                        .size(px(25.))
                        .into_any_element()
                },
                options,
                window,
                cx,
            )
        });
        let middle = cx.new(|cx| {
            let inner = inner.clone();
            Tooltip::new(
                "Middle",
                move |_, _| {
                    div()
                        .debug_selector(|| "middle-parity".into())
                        .size(px(145.))
                        .p_8()
                        .child(inner.clone())
                        .into_any_element()
                },
                options,
                window,
                cx,
            )
        });
        *handles.borrow_mut() = Some((middle.clone(), inner));
        Tooltip::new(
            "Outer",
            move |_, _| {
                div()
                    .debug_selector(|| "outer-parity".into())
                    .size(px(230.))
                    .p_4()
                    .child(middle.clone())
                    .into_any_element()
            },
            options,
            window,
            cx,
        )
    });
    let (middle, inner) = nested.borrow_mut().take().unwrap();
    let outer_point = cx.debug_bounds("outer-parity").unwrap().center() + point(px(90.), px(90.));
    let middle_point = cx.debug_bounds("middle-parity").unwrap().center() + point(px(55.), px(55.));
    let inner_point = cx.debug_bounds("inner-parity").unwrap().center();
    for (step, (position, expected)) in [
        (outer_point, [true, false, false]),
        (middle_point, [false, true, false]),
        (inner_point, [false, false, true]),
        (middle_point, [false, true, false]),
        (outer_point, [true, false, false]),
        (middle_point, [false, true, false]),
        (inner_point, [false, false, true]),
        (outer_point, [true, false, false]),
    ]
    .into_iter()
    .enumerate()
    {
        cx.simulate_mouse_move(position, None, gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            [&outer, &middle, &inner].map(|view| view.read_with(cx, |view, _| view.is_open())),
            expected,
            "pointer step {step} at {position:?}"
        );
    }
    cx.simulate_mouse_move(middle_point, None, gpui::Modifiers::default());
    cx.simulate_mouse_move(inner_point, None, gpui::Modifiers::default());
    outer.update(cx, |view, _| view.set_disabled(true));
    cx.simulate_mouse_move(outer_point, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!outer.read_with(cx, |view, _| view.is_open()));
    assert!(!inner.read_with(cx, |view, _| view.is_open()));
}

#[gpui::test]
fn toast_pause_reasons_release_independently(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    cx.simulate_mouse_move(point(px(350.), px(120.)), None, gpui::Modifiers::default());
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.set_default_duration(Duration::from_millis(200));
        view.push(Toast::new("Saved"), cx)
    });
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(70));
    region.update(cx, |view, cx| {
        view.pause_for("reading", cx);
        view.pause_for("editing", cx);
        view.resume_for("reading", cx);
    });
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    region.update(cx, |view, cx| view.resume_for("editing", cx));
    clock.advance_clock(Duration::from_millis(129));
    cx.run_until_parked();
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_trigger_takes_over_a_controller_anchor(cx: &mut TestAppContext) {
    let (tooltip, cx) = cx.add_window_view(|window, cx| {
        Tooltip::with_payload(
            "Tooltip",
            |_, _| {
                div()
                    .debug_selector(|| "anchor-takeover".into())
                    .size(px(40.))
                    .into_any_element()
            },
            |_, _, _| div().into_any_element(),
            HoverOptions::default(),
            window,
            cx,
        )
        .with_trigger_payload(2)
    });
    cx.simulate_mouse_move(point(px(150.), px(150.)), None, gpui::Modifiers::default());
    let controller = Tooltip::controller(&tooltip);
    let anchor = Bounds::new(point(px(80.), px(80.)), gpui::size(px(20.), px(20.)));
    cx.update(|_, cx| assert!(controller.open(None, Some(anchor), cx)));
    assert_eq!(tooltip.read_with(cx, |tip, _| tip.anchor), Some(anchor));
    let inside = cx.debug_bounds("anchor-takeover").unwrap().center();
    cx.simulate_mouse_move(inside, None, gpui::Modifiers::default());
    assert_eq!(
        tooltip.read_with(cx, |tip, _| (tip.anchor, tip.payload)),
        (None, Some(2))
    );
}

#[gpui::test]
async fn toast_action_and_async_close_retain_activation_source(cx: &mut TestAppContext) {
    use crate::agent::Control;
    use serde_json::json;

    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let dismissals = Rc::new(RefCell::new(Vec::new()));
    let seen = dismissals.clone();
    let _sub = cx.update(|_, cx| {
        cx.subscribe(&region, move |_, event: &ToastButtonDismissed, _| {
            seen.borrow_mut()
                .push((event.dismissal.reason, event.source));
        })
    });
    let action = |label, calls: Rc<RefCell<Vec<_>>>| {
        ToastAction::with_source(label, move |source, _, cx| {
            calls.borrow_mut().push(source);
            let delay = cx.background_executor().timer(Duration::from_millis(100));
            cx.background_executor().spawn(async move {
                delay.await;
                Ok(())
            })
        })
    };
    let pending = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = Toast::new("Deleted");
        toast.duration = ToastDuration::Persistent;
        toast.action = Some(action("Undo", calls.clone()));
        view.push(toast, cx);
        view.apply_in("press", &[json!("Undo")], window, cx)
            .unwrap()
            .unwrap()
    });
    assert_eq!(*calls.borrow(), [ToastActivation::Agent]);
    assert!(dismissals.borrow().is_empty());
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(pending.await, Ok(()));
    let id = region.update(cx, |view, cx| {
        let mut toast = Toast::new("Saved");
        toast.duration = ToastDuration::Persistent;
        let id = view.push(toast, cx);
        assert!(view.set_close_action(&id, action("Dismiss", calls.clone()), cx));
        id
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("f6");
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.focus_next(cx);
        window.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(
        *calls.borrow(),
        [ToastActivation::Agent, ToastActivation::Keyboard]
    );
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(
        *dismissals.borrow(),
        [
            (ToastDismissReason::Action, ToastActivation::Agent),
            (ToastDismissReason::ClosePress, ToastActivation::Keyboard),
        ]
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn disabling_hovered_card_defers_close_until_pointer_leaves(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (card, cx) = cx.add_window_view(|window, cx| {
        HoverCard::new(
            |_, _| {
                div()
                    .debug_selector(|| "card-parity-trigger".into())
                    .size(px(40.))
                    .into_any_element()
            },
            |_, _| div().child("Profile preview").into_any_element(),
            HoverOptions {
                delay: Duration::ZERO,
                ..HoverOptions::hover_card()
            },
            window,
            cx,
        )
    });
    let outside = point(px(200.), px(200.));
    cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
    clock.advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert!(!card.read_with(cx, |card, _| card.is_open()));
    let inside = cx.debug_bounds("card-parity-trigger").unwrap().center();
    cx.simulate_mouse_move(inside, None, gpui::Modifiers::default());
    assert!(card.read_with(cx, |card, _| card.is_open()));
    card.update(cx, |card, _| card.set_disabled(true));
    clock.advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert!(card.read_with(cx, |card, _| card.is_open()));
    cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
    clock.advance_clock(Duration::from_millis(299));
    cx.run_until_parked();
    assert!(card.read_with(cx, |card, _| card.is_open()));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(!card.read_with(cx, |card, _| card.is_open()));
}

#[cfg(debug_assertions)]
fn toast_touch(
    cx: &mut gpui::VisualTestContext,
    id: u64,
    phase: TouchPhase,
    position: Point<Pixels>,
) {
    cx.simulate_event(gpui::TouchEvent {
        id: gpui::TouchId(id),
        phase,
        position,
        ..Default::default()
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn second_finger_does_not_move_or_release_swiped_toast(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(Toaster::new);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = Toast::new("Saved");
        toast.duration = ToastDuration::Persistent;
        view.push(toast, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let initial = cx.debug_bounds("toast-item").unwrap();
    let origin = initial.origin + point(px(20.), px(8.));
    let at = |y| origin + point(px(0.), px(y));
    toast_touch(cx, 1, TouchPhase::Started, origin);
    toast_touch(cx, 1, TouchPhase::Moved, at(20.));
    toast_touch(cx, 1, TouchPhase::Moved, at(30.));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let swiped = cx.debug_bounds("toast-item").unwrap();
    assert_eq!(swiped.top(), initial.top() + px(30.));
    let second = origin + point(px(0.), px(30.));
    toast_touch(cx, 2, TouchPhase::Started, second);
    toast_touch(cx, 2, TouchPhase::Moved, at(60.));
    toast_touch(cx, 2, TouchPhase::Moved, at(90.));
    toast_touch(cx, 2, TouchPhase::Ended, at(90.));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.debug_bounds("toast-item").unwrap(), swiped);
    assert!(region.read_with(cx, |view, _| view.contains(&id)));

    toast_touch(cx, 1, TouchPhase::Cancelled, at(70.));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.debug_bounds("toast-item").unwrap(), initial);
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    toast_touch(cx, 3, TouchPhase::Started, origin);
    toast_touch(cx, 3, TouchPhase::Moved, at(70.));
    toast_touch(cx, 3, TouchPhase::Ended, at(70.));
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_toast_flick_counts_activation_move_and_expires_stale_velocity(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    let mut swipe = |moves: &[(u64, f32)], release_delay: u64| {
        let id = region.update_in(cx, |view, window, cx| {
            window.activate_window();
            let mut toast = Toast::new("Saved");
            toast.duration = ToastDuration::Persistent;
            view.push(toast, cx)
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds("toast-item").unwrap();
        let at = |y| bounds.origin + point(px(20.), px(8. + y));
        toast_touch(cx, 1, TouchPhase::Started, at(0.));
        for &(delay, y) in moves {
            clock.advance_clock(Duration::from_millis(delay));
            toast_touch(cx, 1, TouchPhase::Moved, at(y));
        }
        clock.advance_clock(Duration::from_millis(release_delay));
        toast_touch(cx, 1, TouchPhase::Ended, at(moves.last().unwrap().1));
        let remains = region.read_with(cx, |view, _| view.contains(&id));
        if remains {
            region.update_in(cx, |view, window, cx| {
                assert!(view.dismiss(&id, window, cx))
            });
        }
        clock.advance_clock(TOAST_EXIT_DURATION);
        cx.run_until_parked();
        remains
    };
    let short = [(16, 7.), (16, 14.), (16, 21.)];
    assert!(swipe(&short, 1000));
    assert!(!swipe(&short, 8));
    assert!(!swipe(&[(60, 4.), (16, 16.), (16, 32.)], 4));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn touch_tap_still_presses_the_toast_close_control(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(Toaster::new);
    let id = region.update(cx, |view, cx| view.push(Toast::new("Saved"), cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let close = cx.debug_bounds("toast-close").unwrap().center();
    toast_touch(cx, 1, TouchPhase::Started, close);
    toast_touch(cx, 1, TouchPhase::Ended, close);
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn canceled_toast_timeout_restarts_progress_and_update_changes_duration(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    let mut toast = Toast::new("Uploading");
    toast.show_progress = true;
    toast.duration = ToastDuration::Timed(Duration::from_millis(400));
    toast.on_dismiss = Some(Box::new(|_| false));
    cx.simulate_mouse_move(point(px(350.), px(120.)), None, gpui::Modifiers::default());
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.push(toast, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let width = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("progress-indicator").unwrap().size.width
    };
    let full = width(cx);
    clock.advance_clock(Duration::from_millis(150));
    assert!(width(cx) < full);
    clock.advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    assert_eq!(width(cx), full);

    clock.advance_clock(Duration::from_millis(150));
    assert!(width(cx) < full);
    let mut replacement = Toast::new("Saved");
    replacement.show_progress = true;
    replacement.duration = ToastDuration::Timed(Duration::from_millis(200));
    region.update(cx, |view, cx| assert!(view.update(&id, replacement, cx)));
    cx.run_until_parked();
    assert_eq!(width(cx), full);
    clock.advance_clock(Duration::from_millis(199));
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn unmounting_a_live_toast_region_releases_the_swipe(cx: &mut TestAppContext) {
    struct Page {
        region: gpui::Entity<Toaster>,
        mounted: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.mounted.then(|| self.region.clone()))
        }
    }

    let (page, cx) = cx.add_window_view(|window, cx| Page {
        region: cx.new(|cx| Toaster::new(window, cx)),
        mounted: true,
    });
    let region = page.read_with(cx, |page, _| page.region.clone());
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = Toast::new("Saved");
        toast.duration = ToastDuration::Persistent;
        view.push(toast, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let initial = cx.debug_bounds("toast-item").unwrap();
    let origin = initial.origin + point(px(20.), px(8.));
    toast_touch(cx, 1, TouchPhase::Started, origin);
    toast_touch(cx, 1, TouchPhase::Moved, origin + point(px(0.), px(20.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        cx.debug_bounds("toast-item").unwrap().top(),
        initial.top() + px(20.)
    );
    page.update(cx, |page, cx| {
        page.mounted = false;
        cx.notify();
    });
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.simulate_next_frame(cx);
    });
    assert!(region.read_with(cx, |view, _| view.swipe.is_none()));
    toast_touch(cx, 1, TouchPhase::Moved, origin + point(px(0.), px(80.)));
    page.update(cx, |page, cx| {
        page.mounted = true;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.debug_bounds("toast-item").unwrap(), initial);
    toast_touch(cx, 1, TouchPhase::Ended, origin + point(px(0.), px(80.)));
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
fn toast_focus_shortcut_takes_keyboard_attention_after_pointer_input(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(Toaster::new);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.push(Toast::new("Saved"), cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(350.), px(120.)), Modifiers::default());
    assert!(!region.read_with(cx, |view, _| view.expanded()));
    cx.simulate_keystrokes("f6");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    region.read_with(cx, |view, _| {
        assert!(view.expanded());
        assert!(view.contains(&id));
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn timed_toast_duration_survives_queueing_and_persistent_toast_has_no_progress(
    cx: &mut TestAppContext,
) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    cx.simulate_mouse_move(point(px(350.), px(120.)), None, gpui::Modifiers::default());
    let duration = Duration::from_secs(4);
    let timed = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.set_max_visible(1, cx);
        view.set_default_duration(duration);
        let mut toast = Toast::new("Timed");
        toast.show_progress = true;
        view.push(toast, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let full = cx.debug_bounds("progress-indicator").unwrap().size.width;
    clock.advance_clock(Duration::from_millis(1500));
    let persistent = region.update(cx, |view, cx| {
        let mut persistent = Toast::new("Persistent");
        persistent.duration = ToastDuration::Persistent;
        persistent.show_progress = true;
        view.push(persistent, cx)
    });
    clock.advance_clock(Duration::from_secs(1000));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("progress-indicator").is_none());
    assert!(region.read_with(cx, |view, _| view.contains(&persistent)));

    region.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&persistent, window, cx))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        cx.debug_bounds("progress-indicator").unwrap().size.width,
        full * 0.625
    );
    region.read_with(cx, |view, _| {
        let timed = view.items.iter().find(|item| item.id == timed).unwrap();
        assert_eq!(timed.lifetime, Some(duration));
        assert_eq!(timed.remaining, Some(Duration::from_millis(2500)));
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_hover_delay_cancels_on_leave_and_ignores_touch_tap(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (tooltip, cx) = cx.add_window_view(|window, cx| {
        Tooltip::new(
            "Help",
            |_, _| {
                div()
                    .w(px(120.))
                    .h(px(25.))
                    .child("Trigger")
                    .into_any_element()
            },
            HoverOptions::default(),
            window,
            cx,
        )
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let origin = cx.debug_bounds("hover-trigger").unwrap().center();
    let outside = point(px(350.), px(120.));
    cx.simulate_mouse_move(origin, None, gpui::Modifiers::default());
    clock.advance_clock(Duration::from_millis(1));
    cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!tooltip.read_with(cx, |view, _| view.is_open()));
    toast_touch(cx, 1, TouchPhase::Started, origin);
    toast_touch(cx, 1, TouchPhase::Ended, origin);
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!tooltip.read_with(cx, |view, _| view.is_open()));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_stack_expands_on_hover_and_keyboard_and_keeps_exiting_slot(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    let outside = point(px(350.), px(150.));
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    let (old, middle, newest) = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let old = view.push(Toast::new("Saved"), cx);
        let mut toast = Toast::new("Deleted");
        toast.description = Some("report.pdf".into());
        let middle = view.push(toast, cx);
        let newest = view.push(Toast::new("New"), cx);
        (old, middle, newest)
    });
    let bounds = |id: &str, cx: &mut gpui::VisualTestContext| {
        region.read_with(cx, |view, _| {
            view.items
                .iter()
                .find(|item| item.id.as_ref() == id)
                .and_then(|item| item.bounds.get())
        })
    };
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let front = bounds(&newest, cx).unwrap();
    assert!(bounds(&old, cx).is_none());
    assert_eq!(
        cx.debug_bounds("toast-region").unwrap().size.height,
        front.size.height + px(16.)
    );

    cx.simulate_event(gpui::MouseDownEvent {
        position: outside,
        button: gpui::MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    region.update_in(cx, |view, window, cx| view.items[0].focus.focus(window, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(bounds(&old, cx).is_none());
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let second = bounds(&middle, cx).unwrap();
    let third = bounds(&old, cx).unwrap();
    assert_eq!(second.top(), front.bottom() + px(8.));
    assert_eq!(third.top(), second.bottom() + px(8.));
    cx.simulate_keystrokes("f6");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(bounds(&old, cx).is_none());

    cx.simulate_mouse_move(front.center(), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_move(second.center(), None, Modifiers::default());
    region.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&middle, window, cx))
    });
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(bounds(&middle, cx), Some(second));
    assert_eq!(bounds(&old, cx).unwrap().top(), second.top());
    region.read_with(cx, |view, _| {
        assert!(view.expanded());
        assert!(view.items.iter().all(|item| item.countdown.is_none()));
    });
    clock.advance_clock(TOAST_EXIT_DURATION);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(bounds(&old, cx).is_none());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_touch_action_tap_clicks_but_drag_dismisses(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(Toaster::new);
    let calls = Rc::new(Cell::new(0));
    let push = |cx: &mut gpui::VisualTestContext| {
        let calls = calls.clone();
        region.update_in(cx, |view, window, cx| {
            window.activate_window();
            let mut toast = Toast::new("Saved");
            toast.action = Some(ToastAction::with_source("Undo", move |source, _, _| {
                assert_eq!(source, ToastActivation::Touch);
                calls.set(calls.get() + 1);
                Task::ready(Ok(()))
            }));
            view.push(toast, cx)
        })
    };
    let tap = push(cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let action = cx.debug_bounds("toast-action").unwrap().center();
    toast_touch(cx, 1, TouchPhase::Started, action);
    toast_touch(cx, 1, TouchPhase::Ended, action);
    cx.run_until_parked();
    assert_eq!(calls.get(), 1);
    region.update_in(cx, |view, window, cx| {
        view.dismiss(&tap, window, cx);
    });

    let swipe = push(cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let action = cx.debug_bounds("toast-action").unwrap().center();
    let far = action + point(px(0.), px(60.));
    toast_touch(cx, 2, TouchPhase::Started, action);
    toast_touch(cx, 2, TouchPhase::Moved, far);
    toast_touch(cx, 2, TouchPhase::Ended, far);
    assert!(!region.read_with(cx, |view, _| view.contains(&swipe)));
    assert_eq!(calls.get(), 1);
}

#[gpui::test]
fn toast_updates_replace_duration_and_persistent_updates_clear_it(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = Toast::new("Saving");
        toast.duration = ToastDuration::Timed(Duration::from_secs(4));
        view.push(toast, cx)
    });
    clock.advance_clock(Duration::from_secs(1));
    region.update(cx, |view, cx| {
        let mut toast = Toast::new("Saved");
        toast.duration = ToastDuration::Timed(Duration::from_secs(2));
        assert!(view.update(&id, toast, cx));
        assert_eq!(view.items[0].lifetime, Some(Duration::from_secs(2)));
        assert_eq!(view.items[0].remaining, Some(Duration::from_secs(2)));
        let mut toast = Toast::new("Saved");
        toast.duration = ToastDuration::Persistent;
        assert!(view.update(&id, toast, cx));
        assert!(view.items[0].lifetime.is_none());
        assert!(view.items[0].countdown.is_none());
    });
    clock.advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_keyboard_focus_restored_from_popup_expands_stack(cx: &mut TestAppContext) {
    use crate::overlays::{Dialog, OverlayHost};

    let view = Rc::new(RefCell::new(None));
    let (host, cx) = cx.add_window_view(|window, cx| {
        let region = cx.new(|cx| Toaster::new(window, cx));
        *view.borrow_mut() = Some(region.clone());
        OverlayHost::new(region, window, cx)
    });
    let region = view.borrow_mut().take().unwrap();
    let restore = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.push(Toast::new("Saved"), cx);
        view.push(Toast::new("Deleted"), cx);
        view.items[1].focus.clone()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("f6");
    cx.update(|window, cx| {
        restore.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    host.update_in(cx, |host, window, cx| {
        host.open(
            Dialog::build("Confirmation", |_, _| {
                div().child("Continue?").into_any_element()
            }),
            window,
            cx,
        );
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!region.read_with(cx, |view, _| view.expanded()));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(restore.is_focused(window));
    });
    region.read_with(cx, |view, _| {
        assert!(view.expanded());
        assert!(view.items[1].bounds.get().is_some());
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn shrinking_stack_releases_hover_without_pointer_motion(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(Toaster::new);
    let old = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let old = view.push(Toast::new("Old"), cx);
        view.push(Toast::new("New"), cx);
        old
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let center = cx.debug_bounds("toast-region").unwrap().center();
    cx.simulate_mouse_move(center, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let bottom = region.read_with(cx, |view, _| {
        view.items
            .iter()
            .find(|i| i.id == old)
            .unwrap()
            .bounds
            .get()
            .unwrap()
            .center()
    });
    cx.simulate_mouse_move(bottom, None, Modifiers::default());
    region.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&old, window, cx))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(TOAST_EXIT_DURATION);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    region.read_with(cx, |view, _| {
        assert!(!view.expanded());
        assert!(view.items[0].countdown.is_some());
    });
}
