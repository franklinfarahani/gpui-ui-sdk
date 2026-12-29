use super::*;
use crate::agent::Control;
use gpui::{AppContext, Modifiers, TestAppContext, point};
use serde_json::json;
#[gpui::test]
#[cfg(debug_assertions)]
fn a_later_persistent_popup_stays_under_visible_toasts(cx: &mut TestAppContext) {
    use crate::overlays::{OverlayHost, Placement, Popup};

    let toaster_ref = Rc::new(RefCell::new(None));
    let (host, cx) = cx.add_window_view(|window, cx| {
        let toaster = cx.new(|cx| fixture(window, cx));
        *toaster_ref.borrow_mut() = Some(toaster.clone());
        OverlayHost::new(toaster, window, cx)
    });
    let toaster = toaster_ref.borrow_mut().take().unwrap();
    let id = toaster.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
        view.push(toast, cx)
    });
    let popup = Popup::new(
        "Persistent",
        Placement::new(Bounds::new(
            gpui::point(px(0.), px(0.)),
            gpui::size(px(320.), px(1.)),
        )),
        |_, _| {
            div()
                .id("persistent-body")
                .debug_selector(|| "persistent-body".into())
                .w(px(320.))
                .h(px(120.))
                .into_any_element()
        },
    )
    .dismissible(false)
    .auto_focus(false);
    let layer = host.update_in(cx, |host, window, cx| host.open(popup, window, cx).0);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let close = cx.debug_bounds("toast-close").unwrap().center();
    assert!(cx.debug_bounds("persistent-body").unwrap().contains(&close));
    cx.simulate_click(close, Modifiers::default());
    assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(layer));
}
#[gpui::test]
fn toast_dismiss_focus_uses_adjacent_item_before_returning(cx: &mut TestAppContext) {
    struct Page {
        focus: FocusHandle,
        toaster: gpui::Entity<ToastRegion>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(div().id("page-focus").track_focus(&self.focus))
                .child(self.toaster.clone())
        }
    }

    let (page, cx) = cx.add_window_view(|window, cx| Page {
        focus: cx.focus_handle(),
        toaster: cx.new(|cx| fixture(window, cx)),
    });
    let (page_focus, toaster) =
        page.read_with(cx, |page, _| (page.focus.clone(), page.toaster.clone()));
    let (c, b, a) = toaster.update(cx, |view, cx| {
        let c = view.push(ToastOptions::new("C"), cx);
        let b = view.push(ToastOptions::new("B"), cx);
        let a = view.push(ToastOptions::new("A"), cx);
        (c, b, a)
    });
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        page_focus.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes("f6");
    toaster.update_in(cx, |view, window, cx| {
        let focus = |toaster: &ToastRegion, id: &SharedString| {
            toaster
                .items
                .iter()
                .find(|item| &item.id == id)
                .unwrap()
                .focus
                .clone()
        };
        focus(view, &b).focus(window, cx);
        assert!(view.dismiss(&b, window, cx));
        assert!(focus(view, &c).is_focused(window));
        assert!(view.dismiss(&c, window, cx));
        assert!(focus(view, &a).is_focused(window));
        assert!(view.dismiss(&a, window, cx));
        assert!(page_focus.is_focused(window));
    });
}
#[gpui::test]
fn toast_timeout_veto_restarts_original_duration(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (toaster, cx) = cx.add_window_view(fixture);
    cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let observed = attempts.clone();
    let id = toaster.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.set_default_duration(Duration::from_millis(100));
        let mut toast = ToastOptions::new("Timed");
        toast.on_dismiss = Some(ToastDismissHandler::new(move |details| {
            let mut attempts = observed.borrow_mut();
            attempts.push(details.reason);
            if attempts.len() == 1 {
                details.cancel();
            }
        }));
        let id = view.push(toast, cx);
        view.set_default_duration(Duration::from_secs(5));
        id
    });
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(*attempts.borrow(), [ToastDismissReason::Timeout]);
    assert!(toaster.read_with(cx, |view, _| view.contains(&id)));
    clock.advance_clock(Duration::from_millis(99));
    cx.run_until_parked();
    assert_eq!(attempts.borrow().len(), 1);
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(*attempts.borrow(), [ToastDismissReason::Timeout; 2]);
    assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
}
#[gpui::test]
#[cfg(debug_assertions)]
fn toast_swipe_resists_wrong_direction_and_reports_discard(cx: &mut TestAppContext) {
    let (toaster, cx) = cx.add_window_view(fixture);
    let dismissed = Rc::new(Cell::new(None));
    let seen = dismissed.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&toaster, move |_, event: &ToastDismissed, _| {
            seen.set(Some(event.reason));
        })
    });
    let id = toaster.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Swipe me");
        toast.duration = Some(ToastDuration::Persistent);
        view.push(toast, cx)
    });
    cx.update(|window, cx| {
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    let bounds = cx.debug_bounds("toast-item").unwrap();
    let start = gpui::point(bounds.left() + px(20.), bounds.top() + px(16.));
    let wrong = start - gpui::point(px(70.), px(0.));
    let right = start + gpui::point(px(320.), px(0.));
    let left_button = gpui::MouseButton::Left;
    let modifiers = Modifiers::default();
    cx.simulate_mouse_move(start, None, modifiers);
    cx.simulate_mouse_down(start, left_button, modifiers);
    cx.simulate_mouse_move(wrong, left_button, modifiers);
    assert_eq!(
        toaster.read_with(cx, |view, _| view.swipe.as_ref().unwrap().offset),
        0.
    );
    cx.simulate_mouse_move(wrong, left_button, modifiers);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let resisted = -4. * (70_f32 / 4.).ln_1p();
    assert_eq!(
        toaster.read_with(cx, |view, _| view.swipe.as_ref().unwrap().offset),
        resisted
    );
    cx.simulate_mouse_up(wrong, left_button, modifiers);
    assert!(toaster.read_with(cx, |view, _| view.contains(&id)));
    assert_eq!(dismissed.get(), None);
    cx.simulate_mouse_move(start, None, modifiers);
    cx.simulate_mouse_down(start, left_button, modifiers);
    cx.simulate_mouse_move(right, left_button, modifiers);
    assert_eq!(
        toaster.read_with(cx, |view, _| view.swipe.as_ref().unwrap().offset),
        0.
    );
    cx.simulate_mouse_move(right, left_button, modifiers);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(
        toaster.read_with(cx, |view, _| view.swipe.as_ref().unwrap().offset),
        320.
    );
    // A buttonless move is also a release when the host missed mouse-up.
    cx.simulate_mouse_move(right, None, modifiers);
    assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
    assert_eq!(dismissed.get(), Some(ToastDismissReason::Swipe));

    let id = toaster.update(cx, |view, cx| {
        view.push(ToastOptions::new("Still clickable"), cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let close = cx.debug_bounds("toast-close").unwrap().center();
    let upward = close - gpui::point(px(0.), px(20.));
    cx.simulate_mouse_move(close, None, modifiers);
    cx.simulate_mouse_down(close, left_button, modifiers);
    cx.simulate_mouse_move(upward, left_button, modifiers);
    cx.simulate_mouse_move(close, left_button, modifiers);
    cx.simulate_mouse_up(close, left_button, modifiers);
    assert!(toaster.read_with(cx, |view, _| view.contains(&id)));
    cx.simulate_click(close, modifiers);
    assert_eq!(dismissed.get(), Some(ToastDismissReason::ClosePress));
}
#[gpui::test]
#[cfg(debug_assertions)]
fn toast_progress_freezes_while_paused_and_resumes(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (toaster, cx) = cx.add_window_view(fixture);
    toaster.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = ToastOptions::new("Timed");
        toast.duration = Some(ToastDuration::Timed(Duration::from_secs(4)));
        toast.data = Some(Rc::new(true));
        view.push(toast, cx);
    });
    cx.run_until_parked();
    cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let full = cx.debug_bounds("progress-indicator").unwrap().size.width;
    clock.advance_clock(Duration::from_secs(1));
    toaster.update(cx, |view, cx| view.set_paused(true, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let paused = cx.debug_bounds("progress-indicator").unwrap().size.width;
    assert!(paused < full);
    clock.advance_clock(Duration::from_secs(2));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        cx.debug_bounds("progress-indicator").unwrap().size.width,
        paused
    );
    toaster.update(cx, |view, cx| view.set_paused(false, cx));
    clock.advance_clock(Duration::from_secs(1));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("progress-indicator").unwrap().size.width < paused);
}
#[gpui::test]
fn toast_queue_resumes_remaining_time_after_focus_leaves(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (toaster, cx) = cx.add_window_view(fixture);
    let duration = Duration::from_millis(100);
    let (old, new) = toaster.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.update_options(|options| options.max_visible = 1, cx);
        view.set_default_duration(duration);
        let old = view.push(ToastOptions::new("Old"), cx);
        let new = view.push(ToastOptions::new("New"), cx);
        (old, new)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
    clock.advance_clock(Duration::from_millis(40));
    cx.simulate_keystrokes("f6");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(toaster.read_with(cx, |view, _| view.contains(&new)));
    cx.simulate_keystrokes("f6");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    assert!(!toaster.read_with(cx, |view, _| view.contains(&new)));
    assert!(toaster.read_with(cx, |view, _| view.contains(&old)));
    clock.advance_clock(duration);
    cx.run_until_parked();
    assert!(!toaster.read_with(cx, |view, _| view.contains(&old)));
}
#[gpui::test]
fn toast_exit_freezes_progress_and_holds_timers_under_pointer(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (toaster, cx) = cx.add_window_view(fixture);
    let outside = gpui::point(px(350.), px(120.));
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    let (other, closing) = toaster.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.set_default_duration(Duration::from_millis(100));
        let other = view.push(ToastOptions::new("Saved"), cx);
        let mut toast = ToastOptions::new("Deleted");
        toast.data = Some(Rc::new(true));
        (other, view.push(toast, cx))
    });
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(40));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let pointer = cx.debug_bounds("progress-indicator").unwrap().center();
    cx.simulate_mouse_move(pointer, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let frozen = cx.debug_bounds("progress-indicator").unwrap().size.width;
    toaster.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&closing, window, cx))
    });
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    clock.advance_clock(TOAST_EXIT_DURATION - Duration::from_millis(1));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        cx.debug_bounds("progress-indicator").unwrap().size.width,
        frozen
    );
    assert!(toaster.read_with(cx, |view, _| view.contains(&other)));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("progress-indicator").is_none());
    clock.advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    assert!(!toaster.read_with(cx, |view, _| view.contains(&other)));
}
#[gpui::test]
fn pending_toast_action_holds_only_its_own_countdown(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (toaster, cx) = cx.add_window_view(fixture);
    let outside = gpui::point(px(350.), px(120.));
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    let (other, acted) = toaster.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.set_default_duration(Duration::from_millis(100));
        let other = view.push(ToastOptions::new("Saved"), cx);
        let mut toast = ToastOptions::new("Deleted");
        let mut action = ToastAction::new("Undo", |_, _, _, cx| {
            let timer = cx.background_executor().timer(Duration::from_millis(200));
            cx.background_executor().spawn(async move {
                timer.await;
                Ok::<_, SharedString>(())
            })
        });
        action.dismiss = Some(false);
        toast.action = Some(action);
        (other, view.push(toast, cx))
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let action = cx.debug_bounds("toast-action").unwrap().center();
    cx.simulate_click(action, Modifiers::default());
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(!toaster.read_with(cx, |view, _| view.contains(&other)));
    assert!(toaster.read_with(cx, |view, _| view.contains(&acted)));
    clock.advance_clock(Duration::from_millis(199));
    cx.run_until_parked();
    assert!(toaster.read_with(cx, |view, _| view.contains(&acted)));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(!toaster.read_with(cx, |view, _| view.contains(&acted)));
}
#[gpui::test]
fn toast_action_failure_follows_the_queued_toast(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (toaster, cx) = cx.add_window_view(fixture);
    let acted = toaster.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.update_options(|options| options.max_visible = 1, cx);
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
        toast.action = Some(ToastAction::new("Undo", |_, _, _, cx| {
            let timer = cx.background_executor().timer(Duration::from_millis(200));
            cx.background_executor().spawn(async move {
                timer.await;
                Err(SharedString::from("offline"))
            })
        }));
        view.push(toast, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let action = cx.debug_bounds("toast-action").unwrap().center();
    cx.simulate_click(action, Modifiers::default());
    let newer = toaster.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Newer");
        toast.duration = Some(ToastDuration::Persistent);
        view.push(toast, cx)
    });
    clock.advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("toast-error").is_none());
    toaster.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&newer, window, cx))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("toast-error").is_some());
    toaster.read_with(cx, |view, _| {
        let item = view.items.iter().find(|item| item.id == acted).unwrap();
        assert_eq!(
            item.buttons[ToastButton::Action.index()].error.as_deref(),
            Some("offline")
        );
        assert!(item.buttons.iter().all(|button| button.task.is_none()));
    });
    toaster.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&acted, window, cx))
    });
    clock.advance_clock(TOAST_EXIT_DURATION);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("toast-error").is_none());
}
#[gpui::test]
fn keyboard_action_runs_and_dismisses_toast(cx: &mut TestAppContext) {
    let (toaster, cx) = cx.add_window_view(fixture);
    let called = Rc::new(Cell::new(false));
    let seen = called.clone();
    let dismissal = Rc::new(Cell::new(None));
    let dismissed = dismissal.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&toaster, move |_, event: &ToastButtonDismissed, _| {
            dismissed.set(Some((event.dismissal.reason, event.source)));
        })
    });
    let id = toaster.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Deleted");
        toast.action = Some(ToastAction::new("Undo", move |_, details, _, _| {
            assert_eq!(details.source, ChangeSource::Keyboard);
            seen.set(true);
            Task::ready(Ok::<_, SharedString>(()))
        }));
        view.push(toast, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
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
    assert!(called.get());
    assert_eq!(
        dismissal.get(),
        Some((ToastDismissReason::Action, ChangeSource::Keyboard))
    );
    assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
}
#[gpui::test]
fn toast_update_and_dismiss_all_preserve_queue_identity(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let received = reasons.clone();
    let _sub = cx.update(|_, cx| {
        cx.subscribe(&region, move |_, event: &ToastDismissed, _| {
            received.borrow_mut().push((event.id.clone(), event.reason));
        })
    });
    let (older, newer) = region.update_in(cx, |view, window, cx| {
        let older = view.push(ToastOptions::new("Saving"), cx);
        let newer = view.push(ToastOptions::new("Newer"), cx);
        let mut replacement = ToastOptions::new("Saved");
        replacement.r#type = Some(ToastType::Success);
        replacement.duration = Some(ToastDuration::Timed(Duration::from_secs(2)));
        assert!(view.update(&older, replacement, cx));
        assert_eq!(view.items.len(), 2);
        assert_eq!(view.items[0].id, newer);
        assert_eq!(view.items[1].toast.title.as_deref().unwrap(), "Saved");
        assert_eq!(view.items[1].toast.r#type, ToastType::Success);
        assert_eq!(view.items[1].lifetime, Some(Duration::from_secs(2)));
        assert!(view.dismiss(&older, window, cx));
        assert!(!view.update(&older, ToastOptions::new("Again"), cx));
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
    let (region, cx) = cx.add_window_view(fixture);
    let finished = Rc::new(std::cell::Cell::new(false));
    let (saved, failed, discarded) = region.update_in(cx, |view, window, cx| {
        view.update_options(|options| options.max_visible = 1, cx);
        let saved = view.track_task(
            ToastOptions::new("Saving"),
            Task::ready(Ok::<_, ()>("report.pdf")),
            |name| ToastOptions::new(format!("Saved {name}")),
            |_| unreachable!(),
            cx,
        );
        assert!(view.items[0].lifetime.is_none());
        assert_eq!(view.items[0].toast.r#type, ToastType::Loading);
        let failed = view.track_task(
            ToastOptions::new("Saving"),
            Task::ready(Err::<(), _>("offline")),
            |_| unreachable!(),
            |error| {
                let mut toast = ToastOptions::new("Failed");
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
            ToastOptions::new("Saving"),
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
        assert_eq!(saved.toast.title.as_deref().unwrap(), "Saved report.pdf");
        assert_eq!(saved.toast.r#type, ToastType::Success);
        assert!(!saved.visible);
        assert_eq!(saved.remaining, Some(Duration::from_secs(5)));
        let failed = view.items.iter().find(|item| item.id == failed).unwrap();
        assert_eq!(failed.toast.r#type, ToastType::Error);
        assert!(failed.visible);
        assert_eq!(failed.toast.description.as_deref(), Some("offline"));
        assert!(finished.get());
        assert!(!view.contains(&discarded));
    });
    region.update_in(cx, |view, window, cx| {
        assert!(view.dismiss(&failed, window, cx))
    });
    region.read_with(cx, |view, _| {
        let saved = view.items.iter().find(|item| item.id == saved).unwrap();
        assert!(saved.visible);
        assert_eq!(saved.remaining, Some(Duration::from_secs(5)));
    });
}
#[gpui::test]
fn toast_task_cannot_replace_a_new_queue_entry_reusing_its_id(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    let toaster = region.read_with(cx, |region, _| region.toaster().clone());
    let replacement = ToastOptions {
        id: Some("save".into()),
        ..ToastOptions::new("New save")
    };
    let (send, receive) = futures_channel::oneshot::channel();
    let settled = Rc::new(std::cell::Cell::new(0));
    cx.update(|_, cx| {
        let queue = toaster.clone();
        let replacement = replacement.clone();
        let settled = settled.clone();
        let pending = cx.spawn(async move |_| receive.await.map_err(|_| ()));
        assert_eq!(
            toaster.promise(
                pending,
                ToastPromiseMessages {
                    loading: ToastOptions {
                        id: Some("save".into()),
                        ..ToastOptions::new("Old save")
                    },
                    success: Some(Box::new(move |()| {
                        settled.set(settled.get() + 1);
                        queue.dismiss(Some("save"));
                        queue.show(replacement);
                        ToastOptions::new("Old save completed")
                    })),
                    error: None,
                },
                cx,
            ),
            "save"
        );
    });
    send.send(()).unwrap();
    crate::testing::settle(cx);
    let toasts = toaster.toasts();
    assert_eq!(settled.get(), 1);
    assert_eq!(toasts.len(), 1);
    assert_eq!(toasts[0].id, "save");
    assert_eq!(toasts[0].title.as_deref(), Some("New save"));
    assert_ne!(toasts[0].r#type, ToastType::Success);
}

#[gpui::test]
fn toast_pause_reasons_release_independently(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(fixture);
    cx.simulate_mouse_move(point(px(350.), px(120.)), None, gpui::Modifiers::default());
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.set_default_duration(Duration::from_millis(200));
        view.push(ToastOptions::new("Saved"), cx)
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
async fn toast_action_and_async_close_retain_activation_source(cx: &mut TestAppContext) {
    use crate::agent::Control;
    use serde_json::json;

    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(fixture);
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
        ToastAction::new(label, move |event, details, _, cx| {
            if details.source == ChangeSource::Agent {
                assert!(event.is_none());
            } else {
                assert!(matches!(
                    event,
                    Some(InputEvent::Click(gpui::ClickEvent::Keyboard(_)))
                ));
            }
            calls.borrow_mut().push(details.source);
            let delay = cx.background_executor().timer(Duration::from_millis(100));
            cx.background_executor().spawn(async move {
                delay.await;
                Ok::<_, SharedString>(())
            })
        })
    };
    region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = ToastOptions::new("Deleted");
        toast.duration = Some(ToastDuration::Persistent);
        toast.action = Some(action("Undo", calls.clone()));
        view.push(toast, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let pending = region.update_in(cx, |view, window, cx| {
        view.apply_in("press", &[json!("Undo")], window, cx)
            .unwrap()
            .unwrap()
    });
    assert_eq!(*calls.borrow(), [ChangeSource::Agent]);
    assert!(dismissals.borrow().is_empty());
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(pending.await, Ok(()));
    let id = region.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
        toast.data = Some(Rc::new(TestCloseAction(
            action("Dismiss", calls.clone()).on_action.unwrap(),
        )));
        view.push(toast, cx)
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
        [ChangeSource::Agent, ChangeSource::Keyboard]
    );
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(
        *dismissals.borrow(),
        [
            (ToastDismissReason::Action, ChangeSource::Agent),
            (ToastDismissReason::ClosePress, ChangeSource::Keyboard),
        ]
    );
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
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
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
    let (region, cx) = cx.add_window_view(fixture);
    let mut swipe = |moves: &[(u64, f32)], release_delay: u64| {
        let id = region.update_in(cx, |view, window, cx| {
            window.activate_window();
            let mut toast = ToastOptions::new("Saved");
            toast.duration = Some(ToastDuration::Persistent);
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
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update(cx, |view, cx| view.push(ToastOptions::new("Saved"), cx));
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
    let (region, cx) = cx.add_window_view(fixture);
    let mut toast = ToastOptions::new("Uploading");
    toast.data = Some(Rc::new(true));
    toast.duration = Some(ToastDuration::Timed(Duration::from_millis(400)));
    let veto_first = Cell::new(true);
    toast.on_dismiss = Some(ToastDismissHandler::new(move |details| {
        if veto_first.replace(false) {
            details.cancel();
        }
    }));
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
    let mut replacement = ToastOptions::new("Saved");
    replacement.data = Some(Rc::new(true));
    replacement.duration = Some(ToastDuration::Timed(Duration::from_millis(200)));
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
        region: gpui::Entity<ToastRegion>,
        mounted: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.mounted.then(|| self.region.clone()))
        }
    }

    let (page, cx) = cx.add_window_view(|window, cx| Page {
        region: cx.new(|cx| fixture(window, cx)),
        mounted: true,
    });
    let region = page.read_with(cx, |page, _| page.region.clone());
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
        view.push(toast, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let initial = cx.debug_bounds("toast-item").unwrap();
    let origin = initial.origin + point(px(20.), px(8.));
    toast_touch(cx, 1, TouchPhase::Started, origin);
    toast_touch(cx, 1, TouchPhase::Moved, origin + point(px(0.), px(10.)));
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
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.push(ToastOptions::new("Saved"), cx)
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
    let (region, cx) = cx.add_window_view(fixture);
    cx.simulate_mouse_move(point(px(350.), px(120.)), None, gpui::Modifiers::default());
    let duration = Duration::from_secs(4);
    let timed = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.update_options(|options| options.max_visible = 1, cx);
        view.set_default_duration(duration);
        let mut toast = ToastOptions::new("Timed");
        toast.data = Some(Rc::new(true));
        view.push(toast, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let full = cx.debug_bounds("progress-indicator").unwrap().size.width;
    clock.advance_clock(Duration::from_millis(1500));
    let persistent = region.update(cx, |view, cx| {
        let mut persistent = ToastOptions::new("Persistent");
        persistent.duration = Some(ToastDuration::Persistent);
        persistent.data = Some(Rc::new(true));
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
fn toast_stack_expands_on_hover_and_keyboard_and_keeps_exiting_slot(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (region, cx) = cx.add_window_view(fixture);
    let outside = point(px(350.), px(150.));
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    let (old, middle, newest) = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let old = view.push(ToastOptions::new("Saved"), cx);
        let mut toast = ToastOptions::new("Deleted");
        toast.description = Some("report.pdf".into());
        let middle = view.push(toast, cx);
        let newest = view.push(ToastOptions::new("New"), cx);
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
    let (region, cx) = cx.add_window_view(fixture);
    let calls = Rc::new(Cell::new(0));
    let push = |cx: &mut gpui::VisualTestContext| {
        let calls = calls.clone();
        region.update_in(cx, |view, window, cx| {
            window.activate_window();
            let mut toast = ToastOptions::new("Saved");
            toast.action = Some(ToastAction::new("Undo", move |_, details, _, _| {
                assert_eq!(details.source, ChangeSource::Touch);
                calls.set(calls.get() + 1);
                Task::ready(Ok::<_, SharedString>(()))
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
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let mut toast = ToastOptions::new("Saving");
        toast.duration = Some(ToastDuration::Timed(Duration::from_secs(4)));
        view.push(toast, cx)
    });
    clock.advance_clock(Duration::from_secs(1));
    region.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Timed(Duration::from_secs(2)));
        assert!(view.update(&id, toast, cx));
        assert_eq!(view.items[0].lifetime, Some(Duration::from_secs(2)));
        assert_eq!(view.items[0].remaining, Some(Duration::from_secs(2)));
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
        assert!(view.update(&id, toast, cx));
        assert!(view.items[0].lifetime.is_none());
        assert!(view.items[0].countdown.is_none());
    });
    clock.advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert!(region.read_with(cx, |view, _| view.contains(&id)));

    cx.simulate_mouse_move(point(px(350.), px(120.)), None, Modifiers::default());
    region.update(cx, |view, cx| {
        assert!(view.update(
            &id,
            ToastOptions {
                duration: Some(ToastDuration::Timed(Duration::from_millis(400))),
                ..ToastOptions::new("Saved after all")
            },
            cx
        ));
        assert_eq!(view.items[0].remaining, Some(Duration::from_millis(400)));
        assert!(view.items[0].countdown.is_some());
    });
    clock.advance_clock(Duration::from_millis(399));
    cx.run_until_parked();
    assert!(region.read_with(cx, |view, _| view.contains(&id)));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}
#[gpui::test]
#[cfg(debug_assertions)]
fn toast_keyboard_focus_restored_from_popup_expands_stack(cx: &mut TestAppContext) {
    use crate::overlays::{OverlayHost, Popup};

    let view = Rc::new(RefCell::new(None));
    let (host, cx) = cx.add_window_view(|window, cx| {
        let region = cx.new(|cx| fixture(window, cx));
        *view.borrow_mut() = Some(region.clone());
        OverlayHost::new(region, window, cx)
    });
    let region = view.borrow_mut().take().unwrap();
    let restore = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.push(ToastOptions::new("Saved"), cx);
        view.push(ToastOptions::new("Deleted"), cx);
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
            Popup::centered("Confirmation", gpui::Role::Dialog, |_, _| {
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
    let (region, cx) = cx.add_window_view(fixture);
    let old = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        let old = view.push(ToastOptions::new("Old"), cx);
        view.push(ToastOptions::new("New"), cx);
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
#[gpui::test]
async fn toast_agent_presses_action_and_close_by_label_and_waits(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    let clock = cx.background_executor.clone();
    let dismissals = Rc::new(RefCell::new(Vec::new()));
    let seen = dismissals.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&region, move |_, event: &ToastDismissed, _| {
            seen.borrow_mut().push(event.reason);
        })
    });
    let id = region.update(cx, |view, cx| {
        let mut toast = ToastOptions::new("Saved");
        toast.duration = Some(ToastDuration::Persistent);
        toast.cancel = Some(ToastCancel {
            label: "Discard".into(),
            on_cancel: None,
        });
        toast.action = Some(ToastAction::new("Undo", |_, details, _, cx| {
            assert_eq!(details.source, ChangeSource::Agent);
            let timer = cx.background_executor().timer(Duration::from_millis(100));
            cx.background_executor().spawn(async move {
                timer.await;
                Err(SharedString::from("offline"))
            })
        }));
        view.push(toast, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let pending = region.update_in(cx, |view, window, cx| {
        let state = view.inspect();
        assert_eq!(state.properties["buttons"], json!(["Undo", "Discard"]));
        assert_eq!(state.actions, ["pause", "press"]);
        let task = view
            .apply_in("press", &[json!("Undo")], window, cx)
            .unwrap()
            .unwrap();
        assert!(
            view.apply_in("press", &[json!("Undo")], window, cx)
                .is_err()
        );
        assert_eq!(view.inspect().properties["buttons"], json!(["Discard"]));
        task
    });
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(pending.await, Err("offline".to_owned()));
    region.update_in(cx, |view, window, cx| {
        assert!(view.contains(&id));
        assert!(
            view.apply_in("press", &[json!("Discard")], window, cx)
                .unwrap()
                .is_none()
        );
        assert!(!view.contains(&id));
    });
    assert_eq!(*dismissals.borrow(), [ToastDismissReason::ClosePress]);
}
struct TestCloseAction(ToastActionHandler);

fn fixture(window: &mut Window, cx: &mut Context<ToastRegion>) -> ToastRegion {
    let queue = create_toaster(ToasterOptions {
        overlays: crate::page::create_overlays(),
        ..Default::default()
    });
    ToastRegion::new(
        ToastRegionOptions {
            toaster: Some(queue),
            ..Default::default()
        },
        window,
        cx,
    )
    .render_with(|parts, _, _| {
        let state = parts.state();
        let count = state.toasts.iter().filter(|item| !item.leaving).count();
        let layers = if state.expanded {
            0
        } else {
            count.saturating_sub(1)
        };
        let list = div()
            .flex()
            .flex_col()
            .gap_2()
            .pb(px(8.) * layers as f32)
            .children(state.toasts.iter().map(|item| {
                let toast = &item.toast;
                let id = &toast.id;
                let error = parts.action_state(id).error.or(parts.close_state(id).error);
                let content = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .children(
                        toast
                            .title
                            .clone()
                            .map(|title| parts.title(id, div().child(title))),
                    )
                    .children(
                        toast
                            .description
                            .clone()
                            .map(|text| parts.description(id, div().child(text))),
                    )
                    .children(
                        (toast
                            .data
                            .as_ref()
                            .and_then(|data| data.downcast_ref::<bool>())
                            == Some(&true))
                        .then(|| {
                            parts.progress(id, |value, _| {
                                div().relative().w_full().h(px(4.)).child(
                                    div()
                                        .id("progress-indicator")
                                        .debug_selector(|| "progress-indicator".into())
                                        .w(gpui::relative(value))
                                        .h_full(),
                                )
                            })
                        }),
                    )
                    .children(error.filter(|_| !item.leaving).map(|error| {
                        div()
                            .id("toast-error")
                            .role(Role::Alert)
                            .debug_selector(|| "toast-error".into())
                            .child(error)
                    }))
                    .children(toast.action.as_ref().map(|action| {
                        parts.action(
                            id,
                            ToastActionProps::default(),
                            div().child(action.label.clone()),
                        )
                    }))
                    .child(
                        parts.close(
                            id,
                            ToastCloseProps {
                                action: toast
                                    .data
                                    .as_ref()
                                    .and_then(|data| data.downcast_ref::<TestCloseAction>())
                                    .map(|action| action.0.clone()),
                            },
                            div().child(toast.cancel.as_ref().map_or_else(
                                || SharedString::from("Dismiss"),
                                |cancel| cancel.label.clone(),
                            )),
                        ),
                    );
                let collapsed = !state.expanded && item.index > 0 && !item.leaving;
                let root = parts.root(
                    id,
                    content.when(collapsed, |el| el.h_0().p_0().overflow_hidden().opacity(0.)),
                );
                if collapsed {
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h_0()
                        .overflow_hidden()
                        .child(root)
                        .into_any_element()
                } else {
                    root
                }
            }));
        parts
            .region(div().w(px(320.)).child(list))
            .into_any_element()
    })
}

impl ToastRegion {
    fn push(&mut self, toast: ToastOptions, cx: &mut Context<Self>) -> SharedString {
        let id = self.toaster().show(toast);
        self.refresh(None, cx);
        id
    }

    fn contains(&self, id: &str) -> bool {
        self.toaster()
            .toasts()
            .iter()
            .any(|toast| toast.id.as_ref() == id)
    }

    fn dismiss(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.close(id, ToastDismissReason::Imperative, None, Some(window), cx)
    }

    fn dismiss_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for toast in self.toaster().toasts().iter() {
            self.dismiss(&toast.id, window, cx);
        }
    }

    fn set_default_duration(&mut self, duration: Duration) {
        self.toaster().set_default_duration(duration);
    }

    fn update(&mut self, id: &str, toast: ToastOptions, cx: &mut Context<Self>) -> bool {
        let result = self.toaster().update(id, toast);
        self.refresh(None, cx);
        result
    }

    fn track_task<T: 'static, E: 'static>(
        &mut self,
        loading: ToastOptions,
        task: Task<Result<T, E>>,
        success: impl FnOnce(T) -> ToastOptions + 'static,
        failure: impl FnOnce(E) -> ToastOptions + 'static,
        cx: &mut Context<Self>,
    ) -> SharedString {
        let id = self.toaster().promise(
            task,
            ToastPromiseMessages {
                loading,
                success: Some(Box::new(success)),
                error: Some(Box::new(failure)),
            },
            cx,
        );
        self.refresh(None, cx);
        id
    }

    fn pause_for(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.pause_reasons
            .insert(ToastPauseReason::Custom(reason.to_owned().into()));
        self.sync_timers(cx);
    }

    fn resume_for(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.pause_reasons
            .remove(&ToastPauseReason::Custom(reason.to_owned().into()));
        self.sync_timers(cx);
    }
}

#[test]
fn queue_defaults_id_reuse_and_dismissal_veto_preserve_snapshots() {
    let registry = crate::page::create_overlays();
    let queue = create_toaster(ToasterOptions {
        duration: ToastDuration::Timed(Duration::from_secs(4)),
        overlays: registry,
    });
    let notifications = Rc::new(Cell::new(0));
    let unsubscribe = queue.subscribe({
        let notifications = notifications.clone();
        move || notifications.set(notifications.get() + 1)
    });
    let first = queue.show("First");
    let second = queue.error(ToastOptions {
        id: Some("second".into()),
        description: Some("Offline".into()),
        ..ToastOptions::new("Error")
    });
    let loading = queue.loading("Loading");
    let snapshot = queue.toasts();
    assert!(Rc::ptr_eq(&snapshot, &queue.toasts()));
    assert_eq!(
        snapshot
            .iter()
            .map(|toast| toast.id.clone())
            .collect::<Vec<_>>(),
        [loading.clone(), second, first.clone()]
    );
    assert_eq!(snapshot[0].duration, ToastDuration::Persistent);
    assert_eq!(snapshot[1].priority, ToastPriority::Assertive);
    assert_eq!(
        snapshot[2].duration,
        ToastDuration::Timed(Duration::from_secs(4))
    );
    assert_eq!(snapshot[2].priority, ToastPriority::Polite);
    assert_eq!(queue.info("Info"), queue.toasts()[0].id);
    assert_eq!(queue.toasts()[0].r#type, ToastType::Info);
    assert_eq!(queue.warning("Warning"), queue.toasts()[0].id);
    assert_eq!(queue.toasts()[0].r#type, ToastType::Warning);
    assert_eq!(queue.success("Success"), queue.toasts()[0].id);
    assert_eq!(queue.toasts()[0].r#type, ToastType::Success);
    let updated = queue.show(ToastOptions {
        id: Some("second".into()),
        on_dismiss: Some(ToastDismissHandler::new(|details| details.cancel())),
        ..ToastOptions::new("Still offline")
    });
    assert_eq!(queue.toasts().len(), 6);
    let current = queue.toasts();
    let toast = current.iter().find(|toast| toast.id == updated).unwrap();
    assert_eq!(toast.title.as_deref(), Some("Still offline"));
    assert_eq!(toast.version, 2);
    assert_eq!(toast.order, snapshot[1].order);
    assert_eq!(toast.description.as_deref(), Some("Offline"));
    assert_eq!(notifications.get(), 7);
    queue.dismiss(None);
    assert_eq!(queue.toasts().len(), 1);
    assert_eq!(queue.toasts()[0].id, updated);
    assert!(!queue.update(&first, "Closed"));
    unsubscribe();
    queue.show("No observer");
    assert_eq!(notifications.get(), 12);
    assert_eq!(snapshot.len(), 3);
}

#[test]
fn first_toast_registers_its_host_unless_an_app_region_is_placed() {
    let registry = crate::page::create_overlays();
    let queue = create_toaster(ToasterOptions {
        overlays: registry.clone(),
        ..Default::default()
    });
    assert!(registry.entries().is_empty());
    let internals = toaster_internals(&queue);
    let placed = internals.attach_region(true);
    queue.show("Shown in app");
    assert!(internals.has_placed_region());
    assert!(registry.entries().is_empty());
    drop(placed);
    assert!(!internals.has_placed_region());
    assert!(registry.entries().is_empty());
    queue.update(&queue.toasts()[0].id, "Updated in place");
    assert!(registry.entries().is_empty());
    queue.show("First new item after release");
    let entries = registry.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].r#type, "toaster");
    let mounted = entries[0]
        .data
        .downcast_ref::<HostedToaster>()
        .unwrap()
        .toaster()
        .unwrap();
    assert!(Rc::ptr_eq(&mounted.toasts(), &queue.toasts()));
    queue.show("Same region");
    assert_eq!(entries[0].id, registry.entries()[0].id);
    queue.dismiss(None);
    assert_eq!(
        registry.entries().len(),
        1,
        "the host can still finish exits"
    );
    let explicit = internals.attach_region(true);
    assert!(Rc::ptr_eq(&entries, &registry.entries()));
    drop(explicit);
    assert!(Rc::ptr_eq(&entries, &registry.entries()));
}

#[test]
fn first_toast_publishes_its_host_before_notifying_subscribers() {
    for place_in_callback in [false, true] {
        let registry = crate::page::create_overlays();
        let queue = create_toaster(ToasterOptions {
            overlays: registry.clone(),
            ..Default::default()
        });
        let attachment = Rc::new(RefCell::new(None));
        let snapshots = Rc::new(RefCell::new(Vec::new()));
        let first = Cell::new(true);
        let stop = registry.subscribe({
            let queue = queue.clone();
            let snapshots = snapshots.clone();
            let attachment = attachment.clone();
            let registry = registry.clone();
            move || {
                snapshots.borrow_mut().push(registry.entries().len());
                if first.replace(false) {
                    queue.show("Added during host notification");
                    if place_in_callback {
                        let region = toaster_internals(&queue).attach_region(true);
                        *attachment.borrow_mut() = Some(region);
                    }
                }
            }
        });

        queue.show("First toast");
        assert_eq!(queue.toasts().len(), 2);
        stop();
        assert_eq!(*snapshots.borrow(), [1]);
        let entries = registry.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            toaster_internals(&queue).has_placed_region(),
            place_in_callback
        );
        drop(attachment.borrow_mut().take());
        assert!(Rc::ptr_eq(&entries, &registry.entries()));
        drop(queue);
        assert!(registry.entries().is_empty());
    }
}

#[gpui::test]
fn toast_swipe_direction_follows_placement_and_writing_direction(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    region.update(cx, |region, cx| {
        assert_eq!(
            region.swipe_directions,
            [ToastSwipeDirection::Down, ToastSwipeDirection::Right]
        );
        region.update_options(
            |options| {
                options.side = ToastSide::Top;
                options.align = ToastAlign::Start;
            },
            cx,
        );
        assert_eq!(
            region.swipe_directions,
            [ToastSwipeDirection::Up, ToastSwipeDirection::Left]
        );
        region.set_rtl(true);
        assert_eq!(
            region.swipe_directions,
            [ToastSwipeDirection::Up, ToastSwipeDirection::Right]
        );
        region.update_options(
            |options| {
                options.side = ToastSide::Bottom;
                options.align = ToastAlign::Center;
            },
            cx,
        );
        assert_eq!(region.swipe_directions, [ToastSwipeDirection::Down]);
        let axis = region.swipe_directions[0].axis();
        assert_eq!(axis, SwipeAxis::Vertical);
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn late_toast_progress_uses_elapsed_time_and_pause_applies_only_to_timed_items(
    cx: &mut TestAppContext,
) {
    let clock = cx.background_executor.clone();
    let progress = Rc::new(Cell::new(false));
    let fractions = Rc::new(RefCell::new(Vec::new()));
    let (region, cx) = cx.add_window_view(|window, cx| {
        window.activate_window();
        ToastRegion::new(
            ToastRegionOptions {
                toaster: Some(create_toaster(ToasterOptions {
                    overlays: crate::page::create_overlays(),
                    ..Default::default()
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .render_with({
            let progress = progress.clone();
            let fractions = fractions.clone();
            move |parts, _, _| {
                let content = div().children(parts.state().toasts.iter().map(|item| {
                    let id = &item.toast.id;
                    let state = parts.root_state(id);
                    let bar = progress.get().then(|| {
                        parts.progress(id, |fraction, bar| {
                            fractions
                                .borrow_mut()
                                .push((fraction, bar.paused, state.paused));
                            div().h(px(2.))
                        })
                    });
                    parts.root(id, div().child("Report").children(bar))
                }));
                parts.region(content)
            }
        })
    });
    let timed = region.update(cx, |view, cx| {
        view.push(
            ToastOptions {
                duration: Some(ToastDuration::Timed(Duration::from_secs(4))),
                ..ToastOptions::new("Timed")
            },
            cx,
        )
    });
    region.update(cx, |view, cx| {
        view.push(
            ToastOptions {
                duration: Some(ToastDuration::Persistent),
                ..ToastOptions::new("Persistent")
            },
            cx,
        );
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(Duration::from_secs(1));
    assert!(fractions.borrow().is_empty());
    progress.set(true);
    cx.update(|window, cx| {
        region.update(cx, |_, cx| cx.notify());
        window.draw(cx).clear(cx);
    });
    assert_eq!(fractions.borrow().last(), Some(&(0.75, false, false)));
    let api = ToastRegion::api(&region);
    cx.update(|window, cx| {
        api.pause(ToastPauseReason::Custom("reading".into()), cx);
        window.draw(cx).clear(cx);
    });
    assert_eq!(fractions.borrow().last(), Some(&(0.75, true, true)));
    region.update_in(cx, |view, window, cx| {
        for item in &view.items {
            if item.id != timed {
                assert!(item.lifetime.is_none());
            }
        }
        assert!(view.dismiss(&timed, window, cx));
    });
}

#[gpui::test]
fn never_mounted_toast_waits_with_its_entire_lifetime(cx: &mut TestAppContext) {
    struct Host {
        region: gpui::Entity<ToastRegion>,
        mounted: bool,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.mounted.then(|| self.region.clone()))
        }
    }
    let clock = cx.background_executor.clone();
    let (host, cx) = cx.add_window_view(|window, cx| Host {
        region: cx.new(|cx| fixture(window, cx)),
        mounted: false,
    });
    let region = host.read_with(cx, |view, _| view.region.clone());
    let id = region.update(cx, |region, cx| {
        region.push(
            ToastOptions {
                duration: Some(ToastDuration::Timed(Duration::from_millis(100))),
                ..ToastOptions::new("Waiting")
            },
            cx,
        )
    });
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    region.read_with(cx, |region, _| {
        assert!(region.contains(&id));
        assert!(region.items[0].bounds.get().is_none());
        assert!(region.items[0].countdown.is_none());
    });
    host.update_in(cx, |host, window, cx| {
        window.activate_window();
        host.mounted = true;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_arrives_over_an_open_or_exiting_popup_and_does_not_dismiss_it(cx: &mut TestAppContext) {
    use crate::overlays::{OverlayHost, Placement, Popup};

    for (close, persistent) in [
        (None, false),
        (None, true),
        (Some(false), false),
        (Some(true), false),
    ] {
        let toaster_ref = Rc::new(RefCell::new(None));
        let (host, cx) = cx.add_window_view(|window, cx| {
            let toaster = cx.new(|cx| fixture(window, cx));
            toaster_ref.replace(Some(toaster.clone()));
            OverlayHost::new(toaster, window, cx)
        });
        let toaster = toaster_ref.take().unwrap();
        let popup = Popup::new(
            "Popup",
            Placement::new(Bounds::new(
                point(px(0.), px(0.)),
                gpui::size(px(320.), px(1.)),
            )),
            |_, _| {
                div()
                    .id("popup-overlap")
                    .debug_selector(|| "popup-overlap".into())
                    .w(px(320.))
                    .h(px(120.))
                    .into_any_element()
            },
        )
        .auto_focus(false)
        .dismissible(!persistent)
        .close_on_outside_press(false);
        let popup = if close == Some(true) {
            popup.transition(crate::motion::PresenceMotion {
                duration: Duration::from_secs(1),
                ..Default::default()
            })
        } else {
            popup
        };
        let layer = host.update_in(cx, |host, window, cx| host.open(popup, window, cx).0);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("popup-overlap").is_some());
        assert!(cx.debug_bounds("toast-close").is_none());
        if close.is_some() {
            host.update_in(cx, |host, window, cx| {
                assert!(host.close(layer, None, window, cx))
            });
        }
        let id = toaster.update(cx, |region, cx| {
            region.push(
                ToastOptions {
                    duration: Some(ToastDuration::Persistent),
                    ..ToastOptions::new("Saved")
                },
                cx,
            )
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let button = cx.debug_bounds("toast-close").unwrap().center();
        if close.is_none() {
            assert!(cx.debug_bounds("popup-overlap").unwrap().contains(&button));
        }
        cx.simulate_click(button, Modifiers::default());
        assert!(!toaster.read_with(cx, |region, _| region.contains(&id)));
        assert_eq!(
            host.read_with(cx, |host, _| host.top()),
            close.is_none().then_some(layer)
        );
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn mounted_toast_regions_use_independent_timers_and_live_messages(cx: &mut TestAppContext) {
    struct Page(gpui::Entity<ToastRegion>, gpui::Entity<ToastRegion>);

    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(crate::platform::prepare_announcements(window, cx))
                .child(self.0.clone())
                .child(self.1.clone())
        }
    }

    let (page, cx) = cx.add_window_view(|window, cx| {
        Page(
            cx.new(|cx| fixture(window, cx)),
            cx.new(|cx| fixture(window, cx)),
        )
    });
    let (left, right) = page.read_with(cx, |page, _| (page.0.clone(), page.1.clone()));
    cx.update(|window, _| window.activate_window());
    cx.simulate_mouse_move(point(px(350.), px(120.)), None, Modifiers::default());
    let pause = ToastPauseReason::Custom("waiting for user".into());
    cx.update(|_, cx| ToastRegion::api(&left).pause(pause.clone(), cx));
    let push = |region: &gpui::Entity<ToastRegion>,
                title: &'static str,
                kind,
                cx: &mut gpui::VisualTestContext| {
        region.update(cx, |view, cx| {
            view.options.debug = true;
            view.push(
                ToastOptions {
                    id: Some("shared-id".into()),
                    r#type: Some(kind),
                    duration: Some(ToastDuration::Timed(Duration::from_millis(300))),
                    ..ToastOptions::new(title)
                },
                cx,
            )
        })
    };
    let left_id = push(&left, "First region error", ToastType::Error, cx);
    let right_id = push(&right, "Second region update", ToastType::Info, cx);
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        crate::testing::settle(cx);
        cx.executor().advance_clock(Duration::from_millis(100));
    }
    crate::testing::settle(cx);
    cx.update(|window, _| {
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        for (role, label) in [
            ("Alert", "First region error"),
            ("Status", "Second region update"),
        ] {
            assert!(
                nodes
                    .values()
                    .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == label)
            );
        }
    });

    let executor = cx.executor().clone();
    executor.advance_clock(Duration::from_millis(500));
    crate::testing::settle(cx);
    assert!(left.read_with(cx, |view, _| view.contains(&left_id)));
    assert!(!right.read_with(cx, |view, _| view.contains(&right_id)));

    cx.update(|_, cx| ToastRegion::api(&left).resume(&pause, cx));
    executor.advance_clock(Duration::from_millis(500));
    crate::testing::settle(cx);
    assert!(!left.read_with(cx, |view, _| view.contains(&left_id)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_has_native_live_messages_pending_and_explicit_cancel(cx: &mut TestAppContext) {
    let executor = cx.background_executor.clone();
    struct Page(gpui::Entity<ToastRegion>);
    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(crate::platform::prepare_announcements(window, cx))
                .child(self.0.clone())
        }
    }
    let (page, cx) = cx.add_window_view(|window, cx| Page(cx.new(|cx| fixture(window, cx))));
    let region = page.read_with(cx, |page, _| page.0.clone());
    let error = region.update(cx, |region, cx| {
        region.options.debug = true;
        region.push(
            ToastOptions {
                r#type: Some(ToastType::Error),
                duration: Some(ToastDuration::Persistent),
                description: Some("Offline".into()),
                dismissible: Some(false),
                action: Some(ToastAction::new("Retry", |_, _, _, cx| {
                    let wait = cx.background_executor().timer(Duration::from_secs(2));
                    cx.background_executor().spawn(async move {
                        wait.await;
                        Err(SharedString::from("Still offline"))
                    })
                })),
                cancel: Some(ToastCancel {
                    label: "Got It".into(),
                    on_cancel: None,
                }),
                ..ToastOptions::new("Upload failed!")
            }
            .with_data(42_u64),
            cx,
        )
    });
    let statuses = |cx: &mut gpui::VisualTestContext| -> Vec<(String, String)> {
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(|node| {
                    let role = node["aria"]["role"].as_str()?;
                    matches!(role, "Alert" | "Status")
                        .then_some((role.to_owned(), node["aria"]["label"].as_str()?.to_owned()))
                })
                .collect()
        })
    };
    for _ in 0..2 {
        crate::testing::settle(cx);
        executor.advance_clock(Duration::from_millis(100));
    }
    assert!(statuses(cx).contains(&("Alert".into(), "Upload failed! Offline".into())));
    assert_eq!(
        region.read_with(cx, |view, _| view.toaster().toasts()[0]
            .data_as::<u64>()
            .copied()),
        Some(42)
    );
    cx.simulate_keystrokes("f6 escape");
    assert!(region.read_with(cx, |view, _| view.contains(&error)));
    let button = cx.debug_bounds("toast-action").unwrap().center();
    crate::kernel::dev::events::take("toast");
    cx.simulate_click(button, Modifiers::default());
    assert!(!statuses(cx).iter().any(|(_, label)| label == "Loading"));
    executor.advance_clock(Duration::from_secs(1));
    assert!(statuses(cx).contains(&("Status".into(), "Loading".into())));
    executor.advance_clock(Duration::from_secs(1));
    assert!(!statuses(cx).iter().any(|(_, label)| label == "Loading"));
    region.read_with(cx, |view, _| {
        assert_eq!(
            view.items[0].buttons[ToastButton::Action.index()]
                .error
                .as_deref(),
            Some("Still offline")
        );
    });
    if crate::kernel::dev::enabled() {
        let events = crate::kernel::dev::events::take("toast");
        assert_eq!(events.len(), 3);
        for (event, (key, value)) in events.iter().zip([
            ("pending", json!(true)),
            ("pending", json!(false)),
            ("error", json!("Still offline")),
        ]) {
            assert_eq!(event["type"], "change");
            assert_eq!(event["id"], region.entity_id().to_string());
            assert_eq!(event["key"], key);
            assert_eq!(event["value"], value);
            assert_eq!(event["reason"], "action");
            assert_eq!(event["source"], "mouse");
        }
    }
    let cancel = cx.debug_bounds("toast-close").unwrap().center();
    cx.simulate_click(cancel, Modifiers::default());
    assert!(!region.read_with(cx, |view, _| view.contains(&error)));
}

#[gpui::test]
fn toast_agent_opens_a_link_by_its_label(cx: &mut TestAppContext) {
    let (region, window) = cx.add_window_view(fixture);
    let url = "https://example.invalid/activity";
    let id = region.update(window, |view, cx| {
        view.push(
            ToastOptions {
                action: Some(ToastAction {
                    label: "View Activity".into(),
                    href: Some(url.into()),
                    on_action: None,
                    dismiss: Some(false),
                }),
                duration: Some(ToastDuration::Persistent),
                ..ToastOptions::new("Uploaded")
            },
            cx,
        )
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    region.update_in(window, |view, window, cx| {
        assert_eq!(view.inspect().properties["buttons"][0], "View Activity");
        assert!(
            view.apply_in("press", &[json!("Activity")], window, cx)
                .unwrap()
                .is_none()
        );
        assert!(view.contains(&id));
    });
    assert_eq!(cx.opened_url().as_deref(), Some(url));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_swipe_locks_only_an_allowed_axis_after_slop(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.update_options(
            |options| {
                options.side = ToastSide::Top;
                options.align = ToastAlign::Center;
            },
            cx,
        );
        view.push(
            ToastOptions {
                duration: Some(ToastDuration::Persistent),
                ..ToastOptions::new("Swipe vertically")
            },
            cx,
        )
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let bounds = cx.debug_bounds("toast-item").unwrap();
    let start = point(bounds.left() + px(20.), bounds.top() + px(16.));
    let button = gpui::MouseButton::Left;
    let modifiers = Modifiers::default();
    cx.simulate_mouse_move(start, None, modifiers);
    cx.simulate_mouse_down(start, button, modifiers);
    cx.simulate_mouse_move(start + point(px(2.), -px(3.)), button, modifiers);
    assert_eq!(
        region.read_with(cx, |view, _| view.swipe.as_ref().unwrap().axis),
        None
    );
    let across = start + point(px(20.), px(0.));
    cx.simulate_mouse_move(across, button, modifiers);
    assert!(region.read_with(cx, |view, _| view.swipe.is_none()));
    cx.simulate_mouse_up(across, button, modifiers);
    assert!(region.read_with(cx, |view, _| view.contains(&id)));

    cx.simulate_mouse_move(start, None, modifiers);
    cx.simulate_mouse_down(start, button, modifiers);
    cx.simulate_mouse_move(start + point(px(1.), -px(14.)), button, modifiers);
    cx.simulate_mouse_move(start + point(px(88.), -px(25.)), button, modifiers);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(
        region.read_with(cx, |view, _| {
            let swipe = view.swipe.as_ref().unwrap();
            (swipe.axis, swipe.offset)
        }),
        (Some(SwipeAxis::Vertical), -25.)
    );
    cx.simulate_mouse_up(start + point(px(0.), -px(45.)), button, modifiers);
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[test]
fn shared_toast_and_its_internal_handle_use_the_same_queue() {
    let direct = toast("Shared");
    let queue = shared_toaster();
    let snapshot = queue.toasts();
    assert!(Rc::ptr_eq(&snapshot, &shared_toaster().toasts()));
    assert_eq!(snapshot.first().unwrap().id, direct);
    assert!(toaster_internals(&shared_toaster()).close(
        &direct,
        ToastDismissReason::Imperative,
        None,
        ChangeSource::Programmatic,
    ));
    assert!(!queue.toasts().iter().any(|toast| toast.id == direct));
    let independent = create_toaster(ToasterOptions {
        overlays: crate::page::create_overlays(),
        ..Default::default()
    });
    let internal = toaster_internals(&independent);
    let _placed = internal.attach_region(true);
    assert!(internal.has_placed_region());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn touch_can_press_the_explicit_close_on_a_nondismissible_toast(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update(cx, |view, cx| {
        view.push(
            ToastOptions {
                dismissible: Some(false),
                duration: Some(ToastDuration::Persistent),
                cancel: Some(ToastCancel {
                    label: "Discard".into(),
                    on_cancel: Some(ToastActionHandler::new(|event, details, _, _| {
                        assert_eq!(details.source, ChangeSource::Touch);
                        assert_eq!(event.unwrap().source(), ChangeSource::Touch);
                    })),
                }),
                ..ToastOptions::new("Saved")
            },
            cx,
        )
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let close = cx.debug_bounds("toast-close").unwrap().center();
    toast_touch(cx, 1, TouchPhase::Started, close);
    toast_touch(cx, 1, TouchPhase::Ended, close);
    assert!(!region.read_with(cx, |view, _| view.contains(&id)));
}

#[gpui::test]
fn toast_agent_cannot_press_parts_the_app_did_not_mount(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(|window, cx| {
        fixture(window, cx).render_with(|parts, _, _| {
            parts.region(
                div().child(
                    parts.list(
                        div().children(
                            parts
                                .state()
                                .toasts
                                .iter()
                                .map(|item| parts.root(&item.toast.id, div().child("Saved"))),
                        ),
                    ),
                ),
            )
        })
    });
    let id = region.update(cx, |view, cx| {
        view.push(
            ToastOptions {
                action: Some(ToastAction::new("Undo", |_, _, _, _| -> () {
                    panic!("unmounted action should never run");
                })),
                ..ToastOptions::new("Saved")
            },
            cx,
        )
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    region.update_in(cx, |view, window, cx| {
        assert_eq!(view.inspect().properties["buttons"], json!([]));
        assert!(
            view.apply_in("press", &[json!("Undo")], window, cx)
                .is_err()
        );
        assert!(
            view.apply_in("press", &[json!("Dismiss")], window, cx)
                .is_err()
        );
        assert!(view.contains(&id));
    });
}

#[gpui::test]
fn a_pending_toast_action_keeps_the_independent_close_button_usable(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    let id = region.update(cx, |view, cx| {
        view.push(
            ToastOptions {
                action: Some(ToastAction::new("Undo", |_, _, _, cx| {
                    let timer = cx.background_executor().timer(Duration::from_secs(3));
                    cx.background_executor().spawn(async move {
                        timer.await;
                        Ok::<_, SharedString>(())
                    })
                })),
                cancel: Some(ToastCancel {
                    label: "Discard".into(),
                    on_cancel: None,
                }),
                ..ToastOptions::new("Saved")
            },
            cx,
        )
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    region.update_in(cx, |view, window, cx| {
        assert!(
            view.apply_in("press", &[json!("Undo")], window, cx)
                .unwrap()
                .is_some()
        );
        assert!(
            view.apply_in("press", &[json!("Undo")], window, cx)
                .is_err()
        );
        assert!(
            view.apply_in("press", &[json!("Discard")], window, cx)
                .unwrap()
                .is_none()
        );
        assert!(!view.contains(&id));
    });
}

#[gpui::test]
fn placed_regions_take_over_a_hosted_queue_until_the_last_release(cx: &mut TestAppContext) {
    struct Page {
        hosted: gpui::Entity<ToastRegion>,
        placed: Vec<gpui::Entity<ToastRegion>>,
    }
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(self.hosted.clone())
                .children(self.placed.clone())
        }
    }
    let registry = crate::page::create_overlays();
    let queue = create_toaster(ToasterOptions {
        overlays: registry.clone(),
        ..Default::default()
    });
    queue.show("Live");
    let entries = registry.entries();
    let options = ToastRegionOptions {
        toaster: Some(queue.clone()),
        ..Default::default()
    };
    let (page, cx) = cx.add_window_view(|window, cx| Page {
        hosted: cx.new(|cx| ToastRegion::hosted(options.clone(), window, cx)),
        placed: Vec::new(),
    });
    cx.update(|w, _| w.activate_window());
    let hosted = page.read_with(cx, |page, _| page.hosted.clone());
    let changes = Rc::new(RefCell::new(Vec::new()));
    let stop = queue.subscribe({
        let changes = changes.clone();
        let internal = toaster_internals(&queue);
        move || changes.borrow_mut().push(internal.has_placed_region())
    });
    for n in [0, 1, 2, 1, 0] {
        page.update_in(cx, |page, window, cx| {
            page.placed.resize_with(n, || {
                cx.new(|cx| ToastRegion::new(options.clone(), window, cx))
            });
            cx.notify();
        });
        crate::testing::settle(cx);
        assert!(Rc::ptr_eq(&entries, &registry.entries()));
        hosted.read_with(cx, |host, _| {
            assert_eq!(host.mounted, n == 0);
            assert_eq!(
                host.items.iter().any(|item| item.countdown.is_some()),
                n == 0
            );
        });
        page.read_with(cx, |page, cx| {
            for region in &page.placed {
                let region = region.read(cx);
                assert!(region.mounted);
                assert_eq!(region.items[0].toast.title.as_deref(), Some("Live"));
            }
        });
    }
    stop();
    assert_eq!(*changes.borrow(), [true, true, true, false]);
}

#[gpui::test]
fn toast_announcements_batch_visible_versions_by_priority_and_bound_the_wait(
    cx: &mut TestAppContext,
) {
    let clock = cx.background_executor.clone();
    let mut mount = crate::testing::mount(cx, fixture);
    let queue = mount
        .root()
        .read_with(cx, |region, _| region.toaster().clone());
    let advance = |mount: &mut crate::testing::Mounted<ToastRegion>, ms| {
        mount.context().run_until_parked();
        clock.advance_clock(Duration::from_millis(ms));
        mount.context().run_until_parked();
    };
    let first = queue.show("One");
    queue.error("Failed");
    queue.show("Two…");
    advance(&mut mount, 99);
    assert!(mount.announced().is_empty());
    advance(&mut mount, 1);
    assert_eq!(mount.announced(), ["Failed", "Two… One"]);
    let newest = queue.show("Three");
    advance(&mut mount, 100);
    queue.dismiss(Some(&newest));
    advance(&mut mount, 100);
    assert_eq!(mount.announced(), ["Failed", "Two… One", "Three"]);
    for i in 0..5 {
        assert!(queue.update(&first, format!("Edit {i}")));
        advance(&mut mount, 80);
    }
    assert_eq!(mount.announced(), ["Failed", "Two… One", "Three", "Edit 4"]);
    queue.show("Gone");
    queue.dismiss(None);
    advance(&mut mount, 100);
    assert_eq!(mount.announced().len(), 4);
}

#[gpui::test]
fn toast_region_switches_live_queue_and_options_without_retaining_the_old_owner(
    cx: &mut TestAppContext,
) {
    let (region, cx) = cx.add_window_view(fixture);
    let old = region.read_with(cx, |region, _| region.toaster().clone());
    let next = create_toaster(ToasterOptions {
        overlays: crate::page::create_overlays(),
        ..Default::default()
    });
    for (queue, title) in [(&old, "Before"), (&next, "After")] {
        queue.show(ToastOptions {
            id: Some("same".into()),
            ..ToastOptions::new(title)
        });
    }
    crate::testing::settle(cx);
    assert!(toaster_internals(&old).has_placed_region());
    let options = region.update(cx, |region, cx| {
        region.update_options(
            |options| {
                options.toaster = next.clone();
                options.label = "Alerts".into();
                options.side = ToastSide::Top;
                options.align = ToastAlign::Center;
                options.shortcut = None;
                options.expanded = true;
                options.pending_announcement = "Saving".into();
            },
            cx,
        );
        region.options.clone()
    });
    assert!(!toaster_internals(&old).has_placed_region());
    assert!(toaster_internals(&next).has_placed_region());
    old.show("No longer followed");
    next.show("New");
    crate::testing::settle(cx);
    let fresh = cx.update(|window, cx| cx.new(|cx| ToastRegion::with_options(options, window, cx)));
    fresh.update(cx, |view, cx| view.refresh(None, cx));
    let snapshot = |view: &ToastRegion, _: &App| {
        (
            view.name().1.to_owned(),
            view.expanded(),
            view.swipe_directions.clone(),
            view.options.shortcut.clone(),
            view.options.pending_announcement.clone(),
            view.items
                .iter()
                .filter(|item| item.visible)
                .map(|item| item.toast.title.clone())
                .collect::<Vec<_>>(),
        )
    };
    let state = region.read_with(cx, snapshot);
    assert_eq!(state, fresh.read_with(cx, snapshot));
    assert_eq!(state.5, [Some("New".into()), Some("After".into())]);
}

#[gpui::test]
#[cfg(debug_assertions)]
fn toast_promise_warns_once_only_if_neither_host_nor_placement_renders_it(cx: &mut TestAppContext) {
    if !crate::kernel::dev::enabled() {
        return;
    }
    crate::kernel::dev::events::take("toaster");
    let mut queues = Vec::new();
    let mut release = None;
    let mut placed = None;
    let mut expected = String::new();
    for case in ["host", "placed", "removed", "missing"] {
        let overlays = crate::page::create_overlays();
        let queue = create_toaster(ToasterOptions {
            overlays: overlays.clone(),
            ..Default::default()
        });
        for _ in 0..2 {
            cx.update(|cx| {
                queue.promise(
                    Task::ready(Ok::<_, ()>(())),
                    ToastPromiseMessages {
                        loading: "Saving".into(),
                        success: Some(Box::new(|()| "Saved".into())),
                        error: None,
                    },
                    cx,
                )
            });
        }
        let id = overlays.entries()[0].id.clone();
        match case {
            "host" => release = Some(overlays.attach_host()),
            "placed" => placed = Some(toaster_internals(&queue).attach_region(true)),
            "removed" => overlays.unmount(&id),
            _ => expected = id,
        }
        queues.push(queue);
    }
    cx.background_executor
        .advance_clock(Duration::from_millis(999));
    cx.run_until_parked();
    assert!(crate::kernel::dev::events::take("toaster").is_empty());
    cx.background_executor
        .advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    let warnings = crate::kernel::dev::events::take("toaster");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["id"], expected);
    assert_eq!(warnings[0]["type"], "warn");
    release.unwrap()();
    drop(placed);
}

#[gpui::test]
fn a_replaced_toast_does_not_inherit_a_gesture_or_stale_close(cx: &mut TestAppContext) {
    let (region, cx) = cx.add_window_view(fixture);
    region.update_in(cx, |view, window, cx| {
        let message = ToastOptions {
            id: Some("repeat".into()),
            ..ToastOptions::new("Original")
        };
        let id = view.push(message.clone(), cx);
        assert!(view.begin_swipe(&id, Point::default(), ToastSwipeInput::Mouse, window, cx));
        let queue = view.toaster().clone();
        queue.update(&id, "Restarted");
        assert!(!view.close(&id, ToastDismissReason::Timeout, None, Some(window), cx));
        queue.dismiss(Some(&id));
        queue.show(message);
        assert!(!view.close(&id, ToastDismissReason::Swipe, None, Some(window), cx));
        view.refresh(Some(window), cx);
        assert!(view.swipe.is_none());
        assert!(view.contains(&id));
    });
}
