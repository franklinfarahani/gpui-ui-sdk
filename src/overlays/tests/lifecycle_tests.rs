use super::*;
use std::cell::RefCell;

#[gpui::test]
fn dialog_action_blocks_dismissal_until_success(cx: &mut TestAppContext) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let executor = cx.background_executor.clone();
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (id, popup, _subscription) = cx.update(|window, cx| {
        let log = events.clone();
        let subscription = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
            log.borrow_mut().push(event.clone());
        });
        let attempts = attempts.clone();
        let (id, popup) = host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Confirm", gpui::Role::AlertDialog, body).on_dismiss_attempt(
                    move |details| {
                        assert!(matches!(details.event, Some(InputEvent::Key(_))));
                        attempts.borrow_mut().push(details.reason);
                    },
                ),
                window,
                cx,
            )
        });
        (id, popup, subscription)
    });
    cx.update(|window, cx| {
        popup.update(cx, |popup, cx| {
            assert!(popup.submit_action(
                Some("confirm".into()),
                |_, cx| {
                    let timer = cx.background_executor().timer(Duration::from_millis(100));
                    cx.background_executor().spawn(async move {
                        timer.await;
                        Ok(())
                    })
                },
                window,
                cx,
            ));
            assert!(popup.action_pending());
            popup.submit(Some("cancel".into()), window, cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    assert_eq!(*attempts.borrow(), [DismissAttemptReason::EscapeKey]);
    executor.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    assert!(!popup.read_with(cx, |popup, _| popup.action_pending()));
    assert_eq!(
        events.borrow().last(),
        Some(&OverlayEvent::Closed {
            id,
            reason: ChangeReason::Action,
            value: Some("confirm".into()),
        }),
    );
}

#[gpui::test]
fn dialog_action_error_can_retry_and_late_action_cannot_close_reopened_dialog(
    cx: &mut TestAppContext,
) {
    let executor = cx.background_executor.clone();
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (id, popup) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Details", gpui::Role::Dialog, body),
                window,
                cx,
            )
        })
    });
    cx.update(|window, cx| {
        popup.update(cx, |popup, cx| {
            popup.submit_action(None, |_, _| Task::ready(Err("Offline".into())), window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    popup.read_with(cx, |popup, _| {
        assert!(!popup.action_pending());
        assert_eq!(
            popup.action_error().map(|error| error.as_str()),
            Some("Offline")
        );
    });
    let (new_id, new_popup) = cx.update(|window, cx| {
        popup.update(cx, |popup, cx| {
            assert!(popup.submit_action(
                None,
                |_, cx| {
                    let timer = cx.background_executor().timer(Duration::from_millis(100));
                    cx.background_executor().spawn(async move {
                        timer.await;
                        Ok(())
                    })
                },
                window,
                cx,
            ));
            assert!(popup.action_error().is_none());
        });
        host.update(cx, |host, cx| {
            assert!(host.close(id, None, window, cx));
            host.open(
                Popup::centered("Details", gpui::Role::Dialog, body),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    executor.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(new_id));
    new_popup.read_with(cx, |popup, _| {
        assert!(!popup.action_pending());
        assert!(popup.action_error().is_none());
    });
}

#[gpui::test]
fn open_popover_updates_payload_and_anchor_atomically(cx: &mut TestAppContext) {
    let first = Bounds::new(point(px(20.), px(20.)), size(px(20.), px(20.)));
    let second = Bounds::new(point(px(20.), px(200.)), first.size);
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (id, popup) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Popover::build("Details", Placement::new(first), body)
                    .with_payload("first")
                    .on_payload_request(|next| next != "refused"),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let anchor = |popup: &Popup, _: &App| {
        let Presentation::Anchored(placement) = popup.presentation else {
            panic!("expected popover")
        };
        (popup.payload().cloned(), placement.anchor)
    };

    for (payload, new_anchor, changed, expected, expected_anchor) in [
        (Some("first"), Some(second), false, "first", first),
        (None, Some(second), false, "first", first),
        (Some("refused"), Some(second), false, "first", first),
        (Some("second"), Some(second), true, "second", second),
        (Some("third"), None, true, "third", second),
    ] {
        cx.update(|_, cx| {
            host.update(cx, |host, cx| {
                assert_eq!(
                    host.update_open_payload(id, payload.map(Into::into), new_anchor, cx),
                    changed
                );
                assert_eq!(host.top(), Some(id));
            })
        });
        cx.run_until_parked();
        assert_eq!(
            popup.read_with(cx, anchor),
            (Some(expected.into()), expected_anchor)
        );
    }
}

#[gpui::test]
fn drawer_retains_extent_when_replacement_has_no_points(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (id, drawer) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Drawer::build("Drawer", Side::Bottom, body).snap_points(
                    [px(180.), px(300.)],
                    1,
                    None,
                ),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(!drawer.update(cx, |drawer, cx| drawer.set_snap_points(
            [],
            None,
            window,
            cx
        )));
    });
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    assert_eq!(
        drawer.read_with(cx, |drawer, _| drawer.snap_index()),
        Some(1)
    );
    assert_eq!(
        drawer.read_with(cx, |drawer, _| {
            drawer
                .mounted
                .as_ref()
                .unwrap()
                .bounds
                .get()
                .unwrap()
                .size
                .height
        }),
        px(300.)
    );
}

#[gpui::test]
fn refused_child_dismissal_keeps_its_parent_open(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (parent, child) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            let (parent, _) = host.open(
                Popup::centered("Parent", gpui::Role::Dialog, body),
                window,
                cx,
            );
            let (child, _) = host
                .open_child(
                    parent,
                    Popup::centered("Child", gpui::Role::Dialog, body).dismissible(false),
                    window,
                    cx,
                )
                .unwrap();
            (parent, child)
        })
    });
    cx.run_until_parked();
    cx.simulate_click(point(px(3.), px(3.)), Modifiers::none());
    cx.simulate_keystrokes("escape");
    assert_eq!(
        host.read_with(cx, |host, _| host.entries().collect::<Vec<_>>()),
        [parent, child]
    );
}

#[gpui::test]
fn dialog_switches_live_modality_and_recovers_focus(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (page_focus, first, id, popup) = cx.update(|window, cx| {
        let page_focus = cx.focus_handle();
        let first = cx.focus_handle().tab_index(0).tab_stop(true);
        let input = first.clone();
        let page = cx.new(|_| Page {
            focus: page_focus.clone(),
            presses: clicks.clone(),
        });
        let (id, popup) = host.update(cx, |host, cx| {
            host.set_page(page, cx);
            host.open(
                Popup::centered("Details", gpui::Role::Dialog, move |_, _| {
                    div()
                        .track_focus(&input)
                        .tab_index(0)
                        .child("Field")
                        .into_any_element()
                })
                .close_on_outside_press(false),
                window,
                cx,
            )
        });
        (page_focus, first, id, popup)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    cx.update(|window, _| assert!(first.is_focused(window)));

    let outside = point(px(5.), px(5.));
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(clicks.get(), 0);
    cx.update(|window, cx| {
        popup.update(cx, |popup, cx| {
            popup.set_modality(Modality::NonModal, window, cx)
        })
    });
    cx.run_until_parked();
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(clicks.get(), 1);
    cx.update(|window, cx| page_focus.focus(window, cx));
    cx.update(|window, _| assert!(page_focus.is_focused(window)));

    cx.update(|window, cx| {
        popup.update(cx, |popup, cx| {
            popup.set_modality(Modality::Modal, window, cx)
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    cx.update(|window, _| assert!(first.is_focused(window)));
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
}

#[gpui::test]
fn dialog_outside_press_refused_then_escape_closes(cx: &mut TestAppContext) {
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let id = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            let attempts = attempts.clone();
            host.open(
                Popup::centered("Details", gpui::Role::Dialog, body)
                    .close_on_outside_press(false)
                    .on_dismiss_attempt(move |details| attempts.borrow_mut().push(details.reason)),
                window,
                cx,
            )
            .0
        })
    });
    cx.run_until_parked();
    cx.simulate_click(point(px(5.), px(5.)), Modifiers::none());
    assert_eq!(*attempts.borrow(), [DismissAttemptReason::OutsidePress]);
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    cx.simulate_keystrokes("escape");
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
}

#[gpui::test]
fn non_dismissible_dialog_refuses_escape_but_allows_close_controls(cx: &mut TestAppContext) {
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (id, popup) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            let attempts = attempts.clone();
            host.open(
                Popup::centered("Details", gpui::Role::Dialog, body)
                    .dismissible(false)
                    .on_dismiss_attempt(move |details| attempts.borrow_mut().push(details.reason)),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert_eq!(*attempts.borrow(), [DismissAttemptReason::EscapeKey]);
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    cx.update(|window, cx| popup.update(cx, |popup, cx| popup.submit(None, window, cx)));
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
}

#[gpui::test]
fn dialog_uses_first_control_when_requested_initial_focus_is_unavailable(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let first = cx.update(|window, cx| {
        let missing = cx.focus_handle();
        let first = cx.focus_handle().tab_index(0).tab_stop(true);
        let child = first.clone();
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Details", gpui::Role::Dialog, move |_, _| {
                    div()
                        .track_focus(&child)
                        .tab_index(0)
                        .child("Field")
                        .into_any_element()
                })
                .focus_targets(Some(missing), None),
                window,
                cx,
            );
        });
        first
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    cx.update(|window, _| assert!(first.is_focused(window)));
}

#[test]
fn popover_hover_bridge_reaches_sideways_and_above_without_reaching_away() {
    let trigger = Bounds::new(point(px(100.), px(0.)), size(px(60.), px(30.)));
    let below = Bounds::new(point(px(50.), px(38.)), size(px(200.), px(162.)));
    assert!(hover_bridge(trigger, below, point(px(85.), px(25.))));
    assert!(!hover_bridge(trigger, below, point(px(40.), px(15.))));
    assert!(!hover_bridge(trigger, below, point(px(130.), px(-10.))));
    let above = Bounds::new(point(px(50.), px(-200.)), size(px(200.), px(192.)));
    assert!(hover_bridge(trigger, above, point(px(130.), px(-4.))));
    assert!(!hover_bridge(trigger, above, point(px(130.), px(40.))));
}

#[gpui::test]
fn closing_popover_releases_its_content(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let content = Rc::new(());
    let weak = Rc::downgrade(&content);
    let id = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Popover::build(
                    "Details",
                    Placement::new(Bounds::new(point(px(20.), px(20.)), size(px(20.), px(20.)))),
                    move |window, cx| {
                        let _content = &content;
                        body(window, cx)
                    },
                ),
                window,
                cx,
            )
            .0
        })
    });
    cx.run_until_parked();
    assert!(weak.upgrade().is_some());
    cx.update(|window, cx| host.update(cx, |host, cx| host.close(id, None, window, cx)));
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
}

#[gpui::test]
fn dialog_result_resolves_with_value_only_after_close(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (id, _, mut result) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open_with_result(
                Popup::centered("Details", gpui::Role::Dialog, body),
                window,
                cx,
            )
        })
    });
    assert_eq!(result.try_recv().unwrap(), None);
    cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            assert!(host.close(id, Some("saved".into()), window, cx));
            assert!(!host.close(id, Some("stale".into()), window, cx));
        })
    });
    assert_eq!(
        result.try_recv().unwrap(),
        Some(OverlayResult {
            reason: ChangeReason::Imperative,
            value: Some("saved".into()),
        })
    );
}

#[gpui::test]
fn dialog_result_resolves_on_host_release(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (_, _, mut result) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open_with_result(
                Popup::centered("Details", gpui::Role::Dialog, body),
                window,
                cx,
            )
        })
    });
    assert_eq!(result.try_recv().unwrap(), None);
    drop(host);
    cx.update(|window, cx| {
        window.replace_root(cx, |_, cx| Page {
            focus: cx.focus_handle(),
            presses: Rc::new(Cell::new(0)),
        });
    });
    cx.run_until_parked();
    assert_eq!(
        result.try_recv().unwrap(),
        Some(OverlayResult {
            reason: ChangeReason::Unmount,
            value: None,
        })
    );
}

#[gpui::test]
fn dialog_abort_resolves_and_cannot_affect_another_opening(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (abort, signal) = oneshot::channel();
    abort.send(()).unwrap();
    cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            let opened = host.open_with_abort(
                Popup::centered("Details", gpui::Role::Dialog, body),
                signal,
                window,
                cx,
            );
            assert!(matches!(
                opened,
                Err(OverlayResult {
                    reason: ChangeReason::Imperative,
                    value: None
                })
            ));
            assert_eq!(host.top(), None);
        })
    });

    let (abort, signal) = oneshot::channel();
    let (id, _, mut result) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open_with_abort(
                Popup::centered("Details", gpui::Role::Dialog, body),
                signal,
                window,
                cx,
            )
            .unwrap()
        })
    });
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    abort.send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    assert_eq!(
        result.try_recv().unwrap().unwrap().reason,
        ChangeReason::Imperative
    );

    let (stale_abort, signal) = oneshot::channel();
    let (replacement, mut new_result) = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            let (id, _, mut result) = host
                .open_with_abort(
                    Popup::centered("Details", gpui::Role::Dialog, body),
                    signal,
                    window,
                    cx,
                )
                .unwrap();
            assert!(host.close(id, Some("saved".into()), window, cx));
            assert_eq!(
                result.try_recv().unwrap().unwrap().value,
                Some("saved".into())
            );
            let (replacement, _, new_result) = host.open_with_result(
                Popup::centered("Details", gpui::Role::Dialog, body),
                window,
                cx,
            );
            (replacement, new_result)
        })
    });
    let _ = stale_abort.send(());
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(replacement));
    assert_eq!(new_result.try_recv().unwrap(), None);
}

#[gpui::test]
fn dialog_presets_expose_native_role_and_title(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let dialog = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Ordinary dialog", gpui::Role::Dialog, body),
                window,
                cx,
            )
            .0
        })
    });
    cx.simulate_accessibility_activation();
    for (title, role) in [
        ("Ordinary dialog", "Dialog"),
        ("Confirm deletion", "AlertDialog"),
    ] {
        if role == "AlertDialog" {
            cx.update(|window, cx| {
                host.update(cx, |host, cx| {
                    host.open_child(
                        dialog,
                        Popup::centered(title, gpui::Role::AlertDialog, body),
                        window,
                        cx,
                    )
                    .unwrap();
                })
            });
            cx.run_until_parked();
        }
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        assert!(
            nodes
                .values()
                .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == title),
            "missing {role} named {title} in {nodes:?}",
        );
    }
}

#[gpui::test]
fn pointer_modality_consumes_the_gesture_and_restores_focus(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let page_focus = cx.update(|window, cx| {
        let page_focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let page = cx.new(|_| Page {
            focus: page_focus.clone(),
            presses: clicks.clone(),
        });
        host.update(cx, |host, cx| {
            host.set_page(page, cx);
            page_focus.focus(window, cx);
            host.open(
                Popover::build(
                    "Details",
                    Placement::new(Bounds::new(
                        point(px(160.), px(20.)),
                        size(px(20.), px(20.)),
                    )),
                    body,
                )
                .modality(Modality::Pointer),
                window,
                cx,
            );
        });
        page_focus
    });
    cx.run_until_parked();
    let outside = point(px(5.), px(5.));
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(clicks.get(), 0);
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    cx.update(|window, _| assert!(page_focus.is_focused(window)));
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(clicks.get(), 1);
}

#[gpui::test]
fn pending_non_modal_dialog_leaves_page_clicks_to_the_page(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let id = cx.update(|window, cx| {
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
            presses: clicks.clone(),
        });
        let (id, popup) = host.update(cx, |host, cx| {
            host.set_page(page, cx);
            let attempts = attempts.clone();
            host.open(
                Popup::centered("Pending", gpui::Role::Dialog, body)
                    .modality(Modality::NonModal)
                    .close_on_outside_press(true)
                    .on_dismiss_attempt(move |details| attempts.borrow_mut().push(details.reason)),
                window,
                cx,
            )
        });
        popup.update(cx, |popup, cx| {
            assert!(popup.submit_action(
                None,
                |_, cx| {
                    let timer = cx.background_executor().timer(Duration::from_secs(1));
                    cx.background_executor().spawn(async move {
                        timer.await;
                        Ok(())
                    })
                },
                window,
                cx,
            ));
        });
        id
    });
    cx.run_until_parked();
    let page = point(px(3.), px(3.));
    cx.simulate_mouse_down(page, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(page, MouseButton::Left, Modifiers::default());
    assert_eq!(clicks.get(), 1);
    assert!(attempts.borrow().is_empty());
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
}

#[gpui::test]
fn keyboard_focus_opens_preview_and_tab_enters_it(cx: &mut TestAppContext) {
    struct FocusPage([FocusHandle; 3]);
    impl Render for FocusPage {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .children(self.0.iter().enumerate().map(|(index, focus)| {
                    div()
                        .size(px(20.))
                        .id(index)
                        .track_focus(focus)
                        .tab_index(index as isize)
                        .when(index == 1, |element| element.role(Role::Link))
                        .when(index == 0, |element| {
                            element.on_key_down(|event, window, cx| {
                                if OverlayHost::is_tab(event) {
                                    window.focus_next(cx);
                                    cx.stop_propagation();
                                }
                            })
                        })
                }))
        }
    }

    let events = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let ([before, trigger, after], content, _binding, _events) = cx.update(|window, cx| {
        let handles =
            std::array::from_fn(|index| cx.focus_handle().tab_index(index as isize).tab_stop(true));
        let page = cx.new(|_| FocusPage(handles.clone()));
        host.update(cx, |host, cx| host.set_page(page, cx));
        let log = events.clone();
        let events = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
            log.borrow_mut().push(event.clone());
        });
        let content = cx.focus_handle().tab_index(0).tab_stop(true);
        let inner = content.clone();
        let binding =
            Popover::focus_trigger(&handles[1], "preview", &host, window, cx, move |_| {
                let inner = inner.clone();
                Some(Popover::build(
                    "Preview",
                    Placement::new(Bounds::default()),
                    move |_, _| {
                        div()
                            .size(px(40.))
                            .track_focus(&inner)
                            .tab_index(0)
                            .into_any_element()
                    },
                ))
            });
        (handles, content, binding, events)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.update(|window, cx| {
        before.focus(window, cx);
        window.draw(cx).clear(cx);
        assert!(before.is_focused(window) && trigger.is_rendered(window));
    });
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(trigger.is_focused(window), "Tab did not focus the trigger");
        assert!(
            window.is_window_active(),
            "Focus listeners require an active window"
        );
        assert!(
            window.last_input_was_keyboard(),
            "Tab did not set keyboard modality"
        );
    });
    cx.run_until_parked();
    let (id, popup) = host.read_with(cx, |host, _| {
        let entry = host.entries.last().unwrap();
        (entry.id, entry.popup.clone())
    });
    assert_eq!(
        popup.read_with(cx, |popup, _| popup.open_reason()),
        OpenReason::TriggerFocus
    );
    cx.update(|window, _| assert!(trigger.is_focused(window)));
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, _| assert!(content.is_focused(window)));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|window, _| assert!(trigger.is_focused(window)));
    assert_eq!(
        *events.borrow(),
        [
            OverlayEvent::Opened(id),
            OverlayEvent::Closed {
                id,
                reason: ChangeReason::EscapeKey,
                value: None
            },
        ]
    );

    cx.update(|window, cx| {
        before.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    let id = host.read_with(cx, |host, _| host.top().unwrap());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    cx.update(|window, _| assert!(content.is_focused(window)));
    cx.update(|window, cx| {
        after.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    assert_eq!(
        events.borrow().last(),
        Some(&OverlayEvent::Closed {
            id,
            reason: ChangeReason::FocusOut,
            value: None
        })
    );
}

#[gpui::test]
fn initial_popup_preserves_focus_and_refused_request_restores_payload(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let page_focus = cx.update(|window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let log = changes.clone();
        host.update(cx, |host, cx| {
            let (id, popup) = host.open_initial(
                Popup::centered("Details", gpui::Role::Dialog, body)
                    .with_payload("Ada")
                    .shared_trigger_group("details"),
                window,
                cx,
            );
            assert_eq!(popup.read(cx).open_reason(), OpenReason::Initial);
            assert!(focus.is_focused(window));
            assert!(host.close(id, None, window, cx));
            assert!(
                host.request_open(
                    Popup::centered("Details", gpui::Role::Dialog, body)
                        .shared_trigger_group("details")
                        .with_payload("Grace")
                        .on_open_request(|payload| {
                            assert_eq!(payload, Some("Grace"));
                            false
                        })
                        .on_payload_change(move |payload, reason| {
                            log.borrow_mut().push((payload.map(str::to_owned), reason));
                        }),
                    window,
                    cx,
                )
                .is_none()
            );
            assert_eq!(host.top(), None);
        });
        focus
    });
    cx.run_until_parked();
    cx.update(|window, _| assert!(page_focus.is_focused(window)));
    assert_eq!(
        *changes.borrow(),
        [
            (Some("Grace".into()), OpenReason::Programmatic),
            (Some("Ada".into()), OpenReason::Programmatic)
        ]
    );
}

#[gpui::test]
fn shared_hover_reanchors_the_mounted_preview_and_passes_payload(cx: &mut TestAppContext) {
    type Changes = Rc<RefCell<Vec<(Option<String>, OpenReason)>>>;
    struct HoverPage {
        host: WeakEntity<OverlayHost>,
        bounds: [Bounds<Pixels>; 2],
        page_focus: FocusHandle,
        changes: Changes,
        rendered: Rc<RefCell<Vec<String>>>,
    }

    impl Render for HoverPage {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let host = self.host.upgrade().unwrap();
            div().size_full().track_focus(&self.page_focus).children(
                self.bounds
                    .into_iter()
                    .zip(["Popups", "Focus"])
                    .map(|(bounds, key)| {
                        let changes = self.changes.clone();
                        let rendered = self.rendered.clone();
                        Popover::hover_trigger(
                            div()
                                .id(key)
                                .absolute()
                                .left(bounds.left())
                                .top(bounds.top())
                                .w(bounds.size.width)
                                .h(bounds.size.height),
                            key,
                            &host,
                            Duration::ZERO,
                            Duration::from_secs(1),
                            move || {
                                let changes = changes.clone();
                                let rendered = rendered.clone();
                                Some(
                                    Popover::build("Preview", Placement::new(bounds), body)
                                        .with_payload(key)
                                        .shared_trigger_group("preview")
                                        .on_payload_change(move |payload, reason| {
                                            changes
                                                .borrow_mut()
                                                .push((payload.map(str::to_owned), reason));
                                        })
                                        .payload_content(move |payload, window, cx| {
                                            rendered
                                                .borrow_mut()
                                                .push(payload.unwrap().to_string());
                                            body(window, cx)
                                        }),
                                )
                            },
                        )
                    }),
            )
        }
    }

    let bounds =
        [px(20.), px(150.)].map(|x| Bounds::new(point(x, px(20.)), size(px(40.), px(20.))));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let rendered = Rc::new(RefCell::new(Vec::new()));
    let events = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (page_focus, _subscription) = cx.update(|window, cx| {
        let page_focus = cx.focus_handle();
        page_focus.focus(window, cx);
        let log = events.clone();
        let subscription = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
            log.borrow_mut().push(event.clone())
        });
        let page = cx.new(|_| HoverPage {
            host: host.downgrade(),
            bounds,
            page_focus: page_focus.clone(),
            changes: changes.clone(),
            rendered: rendered.clone(),
        });
        host.update(cx, |host, cx| host.set_page(page, cx));
        (page_focus, subscription)
    });
    cx.run_until_parked();
    let mut first = None;
    for (key, bounds) in ["Popups", "Focus"].into_iter().zip(bounds) {
        cx.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        cx.run_until_parked();
        let id = host.read_with(cx, |host, cx| {
            let entry = host.entries.last().unwrap();
            let popup = entry.popup.read(cx);
            assert_eq!(popup.active_trigger(), Some(&ElementId::from(key)));
            assert_eq!(popup.open_reason(), OpenReason::TriggerHover);
            assert!(matches!(popup.presentation, Presentation::Anchored(placement) if placement.anchor == bounds));
            entry.id
        });
        assert_eq!(*first.get_or_insert(id), id);
        assert_eq!(rendered.borrow().last().map(String::as_str), Some(key));
    }
    assert_eq!(*events.borrow(), [OverlayEvent::Opened(first.unwrap())]);
    assert_eq!(
        *changes.borrow(),
        [
            (Some("Popups".into()), OpenReason::TriggerHover),
            (Some("Focus".into()), OpenReason::TriggerHover),
        ]
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, _| assert!(page_focus.is_focused(window)));
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);

    let outside = point(px(5.), px(5.));
    cx.simulate_mouse_move(outside, None, Modifiers::none());
    cx.simulate_mouse_move(bounds[0].center(), None, Modifiers::none());
    cx.run_until_parked();
    let id = host.read_with(cx, |host, _| host.top().unwrap());
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    assert_eq!(
        &events.borrow()[2..],
        [
            OverlayEvent::Opened(id),
            OverlayEvent::Closed {
                id,
                reason: ChangeReason::OutsidePress,
                value: None
            },
        ]
    );
}

#[gpui::test]
fn shared_press_takeover_tracks_the_current_triggers_keyboard_input(cx: &mut TestAppContext) {
    struct PressPage {
        host: WeakEntity<OverlayHost>,
        bounds: [Bounds<Pixels>; 2],
        focus: [FocusHandle; 2],
        changes: Rc<RefCell<Vec<(String, OpenReason)>>>,
    }

    impl Render for PressPage {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let host = self.host.upgrade().unwrap();
            let bounds = self.bounds;
            div()
                .size_full()
                .children(bounds.into_iter().zip(["A", "B"]).zip(&self.focus).map(
                    |((anchor, label), focus)| {
                        let changes = self.changes.clone();
                        Popup::press_trigger(
                            div()
                                .id(label)
                                .track_focus(focus)
                                .tab_index(0)
                                .absolute()
                                .left(anchor.left())
                                .top(anchor.top())
                                .w(anchor.size.width)
                                .h(anchor.size.height),
                            &host,
                            move || {
                                let changes = changes.clone();
                                Some(
                                    Popover::build("Preview", Placement::new(anchor), body)
                                        .auto_focus(false)
                                        .shared_trigger_group("preview")
                                        .shared_trigger_bounds(bounds)
                                        .with_payload(label)
                                        .on_payload_request(|payload| payload != "refused")
                                        .on_payload_change(move |payload, reason| {
                                            changes
                                                .borrow_mut()
                                                .push((payload.unwrap().into(), reason));
                                        }),
                                )
                            },
                        )
                    },
                ))
        }
    }

    let bounds =
        [px(20.), px(150.)].map(|x| Bounds::new(point(x, px(20.)), size(px(40.), px(20.))));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let events = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (focus, _subscription) = cx.update(|window, cx| {
        window.activate_window();
        let focus = [cx.focus_handle(), cx.focus_handle()];
        let log = events.clone();
        let subscription = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
            log.borrow_mut().push(event.clone())
        });
        let page = cx.new(|_| PressPage {
            host: host.downgrade(),
            bounds,
            focus: focus.clone(),
            changes: changes.clone(),
        });
        host.update(cx, |host, cx| host.set_page(page, cx));
        (focus, subscription)
    });
    cx.run_until_parked();
    cx.simulate_click(bounds[0].center(), Modifiers::none());
    let (id, popup) = host.read_with(cx, |host, _| {
        let entry = host.entries.last().unwrap();
        (entry.id, entry.popup.clone())
    });
    assert_eq!(
        popup.read_with(cx, |popup, _| popup.trigger_modality()),
        Some(TriggerModality::Pointer)
    );
    cx.simulate_click(bounds[1].center(), Modifiers::none());
    assert_eq!(
        host.read_with(cx, |host, _| host.entries().collect::<Vec<_>>()),
        [id]
    );
    popup.read_with(cx, |popup, _| {
        assert_eq!(popup.active_trigger(), Some(&ElementId::from("B")));
        assert_eq!(popup.payload().map(SharedString::as_str), Some("B"));
        assert_eq!(popup.trigger_modality(), Some(TriggerModality::Pointer));
    });
    cx.update(|window, cx| focus[0].focus(window, cx));
    cx.simulate_keystrokes("f2");
    assert_eq!(
        popup.read_with(cx, |popup, _| popup.trigger_modality()),
        Some(TriggerModality::Pointer)
    );
    cx.update(|window, cx| focus[1].focus(window, cx));
    cx.simulate_keystrokes("f2");
    assert_eq!(
        popup.read_with(cx, |popup, _| popup.trigger_modality()),
        Some(TriggerModality::Keyboard)
    );
    assert_eq!(*events.borrow(), [OverlayEvent::Opened(id)]);
    assert_eq!(
        *changes.borrow(),
        [
            ("A".into(), OpenReason::TriggerPress),
            ("B".into(), OpenReason::TriggerPress),
        ]
    );
    cx.update(|_, cx| {
        host.update(cx, |host, cx| {
            assert!(host.update_open_payload(id, Some("controller".into()), None, cx));
            assert!(!host.update_open_payload(id, Some("refused".into()), None, cx));
        })
    });
    popup.read_with(cx, |popup, _| {
        assert_eq!(popup.active_trigger(), Some(&ElementId::from("B")));
        assert_eq!(
            popup.payload().map(SharedString::as_str),
            Some("controller")
        );
    });
    assert_eq!(
        changes.borrow().last(),
        Some(&("controller".into(), OpenReason::Programmatic))
    );
}

#[gpui::test]
fn host_dialog_and_platform_layer_dismiss_in_open_order(cx: &mut TestAppContext) {
    use crate::platform::{BindLayerOptions, LayerDismissReason, bind_layer};
    struct PageLayer(Rc<RefCell<Vec<LayerDismissReason>>>);
    impl Render for PageLayer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.0.clone();
            bind_layer(
                div().size_4(),
                BindLayerOptions::new(move |reason, _, _| events.borrow_mut().push(reason)),
            )
        }
    }
    let log = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(|w, cx| {
        let page = cx.new(|_| PageLayer(log.clone()));
        OverlayHost::new(page, w, cx)
    });
    settle_dialog(cx);
    cx.update(|w, app| {
        host.update(app, |h, cx| {
            h.open(Popup::centered("Details", gpui::Role::Dialog, body), w, cx);
        })
    });
    settle_dialog(cx);
    cx.simulate_keystrokes("escape");
    assert!(host.read_with(cx, |h, _| h.top().is_none()));
    assert!(log.borrow().is_empty());
    cx.simulate_keystrokes("escape");
    assert_eq!(*log.borrow(), [LayerDismissReason::EscapeKey]);
}
