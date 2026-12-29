use super::*;
use crate::kernel::DismissAttemptReason;
use gpui::{Context, Render, TestAppContext, div};

struct Empty;

#[cfg(debug_assertions)]
#[gpui::test]
fn popup_control_warnings_distinguish_defaults_late_owners_and_release(cx: &mut TestAppContext) {
    use crate::kernel::dev::{enabled, events};
    if !enabled() {
        return;
    }
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    events::take("popover");
    let warnings = || {
        events::take("popover")
            .into_iter()
            .filter(|e| e["type"] == "warn")
            .map(|e| e["message"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    cx.update(|window, cx| {
        let popup = create_popup::<(), ()>(POPOVER_PRESET, Some(false), Some(false));
        assert_eq!(warnings(), ["got `open` and `defaultOpen`. Pass one."]);
        for open in [None, Some(true), None] {
            popup.configure(
                PopupOptions {
                    open,
                    ..Default::default()
                },
                window,
                cx,
            );
        }
        assert!(popup.is_open());
        let released = warnings();
        assert_eq!(released.len(), 1);
        assert!(released[0].contains("stopped controlling `open`"));

        let root = crate::popover::Popover::<(), ()>::new(
            crate::popover::PopoverOptions {
                controller: Some(crate::popover::create_popover_controller()),
                default_open: true,
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(root.api().is_open());
        root.configure(
            crate::popover::PopoverOptions {
                open: Some(false),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(!root.api().is_open());
        assert!(warnings().is_empty());
        root.configure(Default::default(), window, cx);
        assert_eq!(warnings().len(), 1);
    });
}

#[gpui::test]
fn a_mounted_panel_updates_its_return_route_when_the_trigger_changes(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|_, cx| {
        let controller = create_popup::<(), ()>(POPOVER_PRESET, None, None);
        let panel = cx.focus_handle();
        let trigger = cx.focus_handle();
        controller.bind_return_route(&panel, cx);
        controller.0.borrow_mut().trigger_focus = Some(trigger.clone());
        controller.bind_return_route(&panel, cx);
        let routes = &cx.global::<ReturnRoutes>().0;
        let active: Vec<_> = routes.iter().filter_map(std::rc::Weak::upgrade).collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].trigger.as_ref(), Some(&trigger));
    });
}

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
    }
}

#[gpui::test]
async fn controller_payload_survives_close_and_all_waiters_receive_result(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<u8, u8>(POPOVER_PRESET, None, None);
    let (first, second) = cx.update(|window, cx| {
        let first = controller.open(
            PopupOpenOptions {
                payload: Some(4),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        );
        let second = controller.open(
            PopupOpenOptions {
                payload: Some(9),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        );
        assert!(controller.is_open());
        assert_eq!(controller.get_payload(), Some(9));
        assert!(controller.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::ClosePress),
                event: None
            },
            Some(7),
            window,
            cx
        ));
        assert!(!controller.is_open());
        assert_eq!(controller.get_payload(), Some(9));
        (first, second)
    });
    for result in [first.await, second.await] {
        assert_eq!(result.reason, ChangeReason::ClosePress);
        assert_eq!(result.return_value, Some(7));
    }
}

#[gpui::test]
async fn controller_reports_aborted_open_and_unmount(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<(), String>(DIALOG_PRESET, None, None);
    let (send, receive) = oneshot::channel();
    send.send(()).unwrap();
    let result = cx.update(|window, cx| {
        controller.open(
            PopupOpenOptions {
                signal: Some(receive),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        )
    });
    assert_eq!(result.await.reason, ChangeReason::Imperative);
    assert!(!controller.is_open());

    let result = cx.update(|window, cx| controller.open(PopupOpenOptions::default(), window, cx));
    drop(controller);
    assert_eq!(result.await.reason, ChangeReason::Unmount);
}

#[test]
fn popup_state_prefers_controlled_open_over_default() {
    let state = popup_state::<()>(Some(false), Some(true));
    assert!(!state.open);
    assert!(!state.mounted);
}

#[test]
fn auto_sheet_requires_small_width_and_coarse_pointer() {
    assert!(matches_sheet(gpui::px(640.), true));
    assert!(!matches_sheet(gpui::px(640.01), true));
    assert!(!matches_sheet(gpui::px(480.), false));
}

#[gpui::test]
async fn controlled_popup_keeps_the_accepted_close_result(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<(), String>(POPOVER_PRESET, Some(false), None);
    let result = cx.update(|window, cx| {
        let result = controller.open(PopupOpenOptions::default(), window, cx);
        assert!(!controller.is_open());
        controller.configure(
            PopupOptions {
                open: Some(true),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        assert!(controller.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::EscapeKey),
                event: None
            },
            Some("kept".into()),
            window,
            cx
        ));
        assert!(controller.is_open());
        controller.configure(
            PopupOptions {
                open: Some(true),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        controller.configure(
            PopupOptions {
                open: Some(false),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        result
    });
    let result = result.await;
    assert_eq!(result.source, ChangeSource::Programmatic);
    assert_eq!(result.reason, ChangeReason::EscapeKey);
    assert_eq!(result.return_value.as_deref(), Some("kept"));
}

#[gpui::test]
async fn canceled_controlled_close_does_not_supply_later_provenance(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    for supersede in [false, true] {
        let controller = create_popup::<(), String>(POPOVER_PRESET, Some(false), None);
        let result = cx.update(|window, cx| {
            let configure = |open| PopupOptions {
                open: Some(open),
                on_open_change: Some(Rc::new(|open, details| {
                    if !open && details.reason == ChangeReason::EscapeKey {
                        details.cancel();
                    }
                })),
                ..PopupOptions::default()
            };
            controller.configure(configure(false), window, cx);
            let result = controller.open(PopupOpenOptions::default(), window, cx);
            controller.configure(configure(true), window, cx);
            if supersede {
                assert!(controller.close(
                    PopupChangeOptions {
                        reason: Some(ChangeReason::ClosePress),
                        event: None,
                    },
                    Some("superseded".into()),
                    window,
                    cx,
                ));
            }
            assert!(!controller.close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::EscapeKey),
                    event: None
                },
                Some("rejected".into()),
                window,
                cx
            ));
            controller.configure(configure(false), window, cx);
            result
        });
        let result = result.await;
        assert_eq!(result.reason, ChangeReason::Imperative);
        assert_eq!(result.return_value, None);
    }
}

#[gpui::test]
fn nondismissible_dialog_reports_attempt_and_remains_open(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<(), String>(DIALOG_PRESET, None, Some(true));
    let attempt = Rc::new(std::cell::Cell::new(None));
    let observed = attempt.clone();
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                dismissible: Some(false),
                on_dismiss_attempt: Some(Rc::new(move |details| {
                    observed.set(Some(details.reason))
                })),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        assert!(!controller.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::OutsidePress),
                event: None
            },
            None,
            window,
            cx
        ));
        assert!(controller.is_open());
        assert_eq!(attempt.get(), Some(DismissAttemptReason::OutsidePress));
        assert!(controller.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::ClosePress),
                event: None
            },
            None,
            window,
            cx
        ));
    });
}

struct MountedPopup {
    controller: PopupController,
    trigger: gpui::FocusHandle,
    content: gpui::FocusHandle,
    outside: gpui::FocusHandle,
    show: bool,
    title: bool,
}

impl Render for MountedPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::prelude::*;
        let mut root = div().size_full();
        if !self.show {
            return root;
        }
        let outside = div()
            .id("outside")
            .track_focus(&self.outside)
            .child("Outside");
        let trigger = popup_trigger(
            &self.controller,
            "open".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Open".into()),
                ..PopupTriggerProps::default()
            },
            window,
            cx,
            |_| div().w(gpui::px(80.)).h(gpui::px(32.)).child("Open"),
        );
        let controller = self.controller.clone();
        let title = self.title;
        let content = popup_content(
            &self.controller,
            self.content.clone(),
            PopupContentProps::default(),
            window,
            cx,
            move |_| {
                let panel = div().w(gpui::px(100.)).h(gpui::px(100.));
                if title {
                    panel.child(popup_title(
                        &controller,
                        "Popup title",
                        div().child("Popup title"),
                    ))
                } else {
                    panel
                }
            },
        );
        root = root.child(trigger).child(outside);
        if let Some(content) = content {
            root = root.child(content);
        }
        root
    }
}

#[gpui::test]
fn headless_reopen_completes_after_the_last_popup_part_unmounts(cx: &mut TestAppContext) {
    let controller = create_popup(POPOVER_PRESET, None, None);
    let completed = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle(),
        show: true,
        title: false,
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                on_open_change_complete: Some({
                    let completed = completed.clone();
                    Rc::new(move |open| completed.borrow_mut().push(open))
                }),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(controller.set_open(true, Default::default(), window, cx));
    });
    crate::testing::settle(cx);
    assert_eq!(*completed.borrow(), [true]);
    assert!(controller.0.borrow().content_focus.is_some());

    view.update(cx, |view, cx| {
        view.show = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(controller.0.borrow().mounts, 0);
    assert!(!controller.is_open());
    completed.borrow_mut().clear();

    cx.update(|window, cx| {
        assert!(controller.set_open(true, Default::default(), window, cx));
    });
    crate::testing::settle(cx);
    assert!(controller.is_open());
    assert_eq!(*completed.borrow(), [true]);
}

#[gpui::test]
fn native_trigger_mounts_named_content_and_escape_dismisses_it(cx: &mut TestAppContext) {
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle().tab_stop(true),
        show: true,
        title: true,
    });
    cx.simulate_click(
        gpui::point(gpui::px(10.), gpui::px(10.)),
        gpui::Modifiers::default(),
    );
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(controller.is_open());
    assert_eq!(controller.state().named, Some(true));
    assert_eq!(controller.state().titled, Some(true));
    cx.simulate_keystrokes("escape");
    assert!(!controller.is_open());
    crate::testing::settle(cx);
    assert_eq!(controller.state().titled, Some(false));
}

#[gpui::test]
fn payload_is_visible_to_open_listener_and_veto_leaves_previous_value(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<u8, String>(TOOLTIP_PRESET, None, None);
    let weak = Rc::downgrade(&controller.0);
    let emitted = Rc::new(RefCell::new(Vec::new()));
    let observed = emitted.clone();
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, _| {
                    if open {
                        let controller = PopupController(weak.upgrade().unwrap());
                        assert_eq!(controller.get_payload(), Some(4));
                    }
                })),
                on_payload_change: Some(Rc::new(move |payload, details| {
                    observed.borrow_mut().push(payload.copied());
                    if payload == Some(&8) {
                        details.cancel();
                    }
                })),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        drop(controller.open(
            PopupOpenOptions {
                payload: Some(4),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        ));
        drop(controller.open(
            PopupOpenOptions {
                payload: Some(4),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        ));
        drop(controller.open(PopupOpenOptions::default(), window, cx));
        drop(controller.open(
            PopupOpenOptions {
                payload: Some(8),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        ));
        assert_eq!(controller.get_payload(), Some(4));
    });
    assert_eq!(*emitted.borrow(), vec![Some(4), Some(8)]);
}

#[gpui::test]
fn tooltip_group_replaces_the_open_popup_and_warms_the_next_trigger(cx: &mut TestAppContext) {
    use std::time::Duration;
    let executor = cx.executor();
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let first = create_popup::<(), String>(TOOLTIP_PRESET, None, None);
    let second = create_popup::<(), String>(TOOLTIP_PRESET, None, None);
    let delay = Duration::from_millis(600);
    cx.update(|window, cx| {
        assert_eq!(warm::delay(delay, window, cx), delay);
        first.set_open(true, PopupChangeOptions::default(), window, cx);
        assert_eq!(warm::delay(delay, window, cx), Duration::ZERO);
        second.set_open(
            true,
            PopupChangeOptions {
                reason: Some(ChangeReason::TriggerHover),
                event: None,
            },
            window,
            cx,
        );
        assert!(!first.is_open());
        assert!(second.is_open());
        second.close(PopupChangeOptions::default(), None, window, cx);
        assert_eq!(warm::delay(delay, window, cx), Duration::ZERO);
    });
    executor.advance_clock(Duration::from_millis(401));
    cx.update(|window, cx| assert_eq!(warm::delay(delay, window, cx), delay));
}

#[gpui::test]
async fn native_sheet_accepts_touch_swipe_at_the_bottom_edge(cx: &mut TestAppContext) {
    use gpui::{TouchDragEvent, TouchPhase, point, px};
    let executor = cx.executor();
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle().tab_stop(true),
        show: true,
        title: true,
    });
    let result = cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        controller.open(PopupOpenOptions::default(), window, cx)
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let height = cx.update(|window, _| window.viewport_size().height);
    let start_position = point(px(40.), height - px(85.));
    assert_eq!(controller.state().presentation, Presentation::Sheet);

    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Started,
        start_position,
        position: start_position,
    });
    executor.advance_clock(std::time::Duration::from_millis(40));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Moved,
        start_position,
        position: point(px(40.), height - px(5.)),
    });
    executor.advance_clock(std::time::Duration::from_millis(20));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Ended,
        start_position,
        position: point(px(40.), height + px(20.)),
    });

    assert!(
        !controller.is_open(),
        "sheet should close after a mostly downward swipe"
    );
    let outcome = result.await;
    assert_eq!(outcome.reason, ChangeReason::Swipe);
    assert_eq!(outcome.source, ChangeSource::Touch);
}

#[gpui::test]
async fn mounted_popup_reports_unmount_to_a_controller_the_owner_retains(cx: &mut TestAppContext) {
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle(),
        show: true,
        title: false,
    });
    let result = cx.update(|window, cx| controller.open(PopupOpenOptions::default(), window, cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(controller.is_open());
    view.update(cx, |view, cx| {
        view.show = false;
        cx.notify();
    });
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    assert!(!controller.is_open());
    assert_eq!(result.await.reason, ChangeReason::Unmount);
}

#[gpui::test]
fn modal_content_keeps_tab_inside_and_live_options_can_release_focus(cx: &mut TestAppContext) {
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        outside: cx.focus_handle().tab_stop(true),
        show: true,
        title: false,
    });
    let content = view.read_with(cx, |view, _| view.content.clone());
    let outside = view.read_with(cx, |view, _| view.outside.clone());
    cx.update(|window, cx| {
        controller.set_open(true, PopupChangeOptions::default(), window, cx);
        window.simulate_next_frame(cx);
        content.focus(window, cx);
    });
    assert_eq!(controller.state().modal, Modal::Full);
    cx.simulate_keystrokes("tab shift-tab");
    cx.update(|window, cx| assert!(content.contains_focused(window, cx)));

    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                modal: Some(Modal::None),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        outside.focus(window, cx);
        window.simulate_next_frame(cx);
    });
    assert_eq!(controller.state().modal, Modal::None);
    assert!(controller.is_open());
    cx.update(|window, _| assert!(outside.is_focused(window)));
}

#[gpui::test]
fn popup_label_flags_follow_hidden_retention_and_unmount(cx: &mut TestAppContext) {
    struct Panel {
        api: PopupController,
        focus: gpui::FocusHandle,
        keep: bool,
        labeled: bool,
    }
    impl Render for Panel {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::prelude::*;
            let api = self.api.clone();
            let labeled = self.labeled;
            let content = popup_content(
                &self.api,
                self.focus.clone(),
                PopupContentProps {
                    keep_mounted: self.keep,
                    ..Default::default()
                },
                window,
                cx,
                move |_| {
                    div().when(labeled, |panel| {
                        panel
                            .child(popup_title(&api, "Details", div().child("Details")))
                            .child(popup_description(
                                &api,
                                "For this row",
                                div().child("For this row"),
                            ))
                    })
                },
            );
            // Binding and release must be visible before deferred focus work.
            if self.keep || self.api.state().titled.is_some() {
                assert_eq!(self.api.state().titled, Some(self.keep && labeled));
                assert_eq!(self.api.state().described, self.keep && labeled);
            }
            div().children(content)
        }
    }
    let api = create_popup(POPOVER_PRESET, None, None);
    let (panel, cx) = cx.add_window_view(|_, cx| Panel {
        api: api.clone(),
        focus: cx.focus_handle(),
        keep: false,
        labeled: true,
    });
    crate::testing::settle(cx);
    assert_eq!(api.state().titled, None);
    for (keep, labeled) in [(true, true), (true, false), (true, true), (false, true)] {
        panel.update(cx, |view, cx| {
            view.keep = keep;
            view.labeled = labeled;
            cx.notify();
        });
        crate::testing::settle(cx);
        let state = api.state();
        assert_eq!(state.titled, Some(keep && labeled));
        assert_eq!(state.described, keep && labeled);
        assert_eq!(state.named, Some(keep && labeled));
    }
}

#[gpui::test]
fn title_unmount_restores_the_triggers_accessible_name(cx: &mut TestAppContext) {
    let controller = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle(),
        show: true,
        title: false,
    });
    assert_eq!(controller.state().titled, None);
    cx.simulate_click(
        gpui::point(gpui::px(10.), gpui::px(10.)),
        gpui::Modifiers::default(),
    );
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(controller.state().titled, Some(false));
    assert_eq!(controller.state().named, Some(true));
    for title in [true, false] {
        view.update(cx, |view, cx| {
            view.title = title;
            cx.notify();
        });
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert_eq!(controller.state().titled, Some(title));
        assert_eq!(controller.state().named, Some(true));
    }
}

#[gpui::test]
fn refused_native_sheet_swipe_reports_attempt_and_preserves_open_state(cx: &mut TestAppContext) {
    use gpui::{TouchDragEvent, TouchPhase, point, px};
    let executor = cx.executor();
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle(),
        show: true,
        title: true,
    });
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let observed = attempts.clone();
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                dismissible: Some(false),
                on_dismiss_attempt: Some(Rc::new(move |details| {
                    observed.borrow_mut().push(details.reason)
                })),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        controller.set_open(true, PopupChangeOptions::default(), window, cx);
        window.simulate_next_frame(cx);
    });
    let height = cx.update(|window, _| window.viewport_size().height);
    let start_position = point(px(40.), height - px(85.));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Started,
        start_position,
        position: start_position,
    });
    executor.advance_clock(std::time::Duration::from_millis(40));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Moved,
        start_position,
        position: point(px(40.), height - px(5.)),
    });
    executor.advance_clock(std::time::Duration::from_millis(20));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Ended,
        start_position,
        position: point(px(40.), height + px(20.)),
    });
    assert!(controller.is_open());
    assert_eq!(*attempts.borrow(), vec![DismissAttemptReason::Swipe]);
}

#[gpui::test]
fn canceled_open_reports_payload_rollback(cx: &mut TestAppContext) {
    let controller = create_popup::<u8, String>(POPOVER_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let cancel_open = Rc::new(std::cell::Cell::new(false));
    let report = Rc::new(RefCell::new(Vec::new()));
    let cancel = cancel_open.clone();
    let observed = report.clone();
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    if open && cancel.get() {
                        details.cancel();
                    }
                })),
                on_payload_change: Some(Rc::new(move |next, _| {
                    observed.borrow_mut().push(next.copied())
                })),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        drop(controller.open(
            PopupOpenOptions {
                payload: Some(4),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        ));
        controller.close(PopupChangeOptions::default(), None, window, cx);
        cancel_open.set(true);
        drop(controller.open(
            PopupOpenOptions {
                payload: Some(8),
                ..PopupOpenOptions::default()
            },
            window,
            cx,
        ));
        assert!(!controller.is_open());
        assert_eq!(controller.get_payload(), Some(4));
    });
    assert_eq!(*report.borrow(), vec![Some(4), Some(8), Some(4)]);
}

#[gpui::test]
fn press_keeps_a_hover_opened_popover_open_then_the_next_press_closes(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let controller = create_popup(POPOVER_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        outside: cx.focus_handle().tab_stop(true),
        show: true,
        title: true,
    });
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                open_on_hover: true,
                delay: Some(std::time::Duration::from_millis(25)),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        window.refresh();
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let trigger = gpui::point(gpui::px(10.), gpui::px(10.));
    cx.simulate_mouse_move(trigger, None, gpui::Modifiers::default());
    cx.run_until_parked();
    executor.advance_clock(std::time::Duration::from_millis(25));
    cx.run_until_parked();
    assert!(controller.is_open());

    // The positioned preview leaves its trigger available.
    cx.simulate_click(trigger, gpui::Modifiers::default());
    assert!(controller.is_open());
    assert_eq!(
        controller.0.borrow().opening_reason,
        ChangeReason::TriggerPress
    );
    let peer: PopupController = create_popup(POPOVER_PRESET, None, None);
    cx.update(|w, cx| {
        assert!(peer.set_open(
            true,
            PopupChangeOptions {
                reason: Some(ChangeReason::TriggerHover),
                event: None,
            },
            w,
            cx
        ));
    });
    assert!(
        controller.is_open(),
        "a press pins the popup against hover takeover"
    );
    cx.simulate_click(trigger, gpui::Modifiers::default());
    assert!(!controller.is_open());
}

struct NestedHoverPopup {
    outer: PopupController,
    inner: PopupController,
    outer_trigger: gpui::FocusHandle,
    inner_trigger: gpui::FocusHandle,
    outer_content: gpui::FocusHandle,
    inner_content: gpui::FocusHandle,
}

impl Render for NestedHoverPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::{prelude::*, px};
        let inner = popup_trigger(
            &self.inner,
            "inner".into(),
            self.inner_trigger.clone(),
            None,
            PopupTriggerProps::default(),
            window,
            cx,
            |_| div().size(px(50.)).child("Nested trigger"),
        );
        let outer = popup_trigger(
            &self.outer,
            "outer".into(),
            self.outer_trigger.clone(),
            None,
            PopupTriggerProps::default(),
            window,
            cx,
            |_| div().size(px(200.)).child(inner),
        );
        let mut root = div().size_full().child(outer);
        for (controller, focus) in [
            (&self.outer, &self.outer_content),
            (&self.inner, &self.inner_content),
        ] {
            if let Some(content) = popup_content(
                controller,
                focus.clone(),
                PopupContentProps::default(),
                window,
                cx,
                |_| div().w(px(80.)).h(px(25.)).child("Content"),
            ) {
                root = root.child(content);
            }
        }
        root
    }
}

#[gpui::test]
fn native_nested_hover_restores_the_containing_trigger_on_pointer_leave(cx: &mut TestAppContext) {
    use gpui::{Modifiers, point, px};
    use std::time::Duration;
    let executor = cx.executor();
    for preset in [TOOLTIP_PRESET, HOVER_CARD_PRESET] {
        let outer = create_popup(preset, None, None);
        let inner = create_popup(preset, None, None);
        let (_, cx) = cx.add_window_view(|window, cx| {
            for popup in [&outer, &inner] {
                popup.configure(
                    PopupOptions {
                        delay: Some(Duration::ZERO),
                        close_delay: Some(Duration::ZERO),
                        ..PopupOptions::default()
                    },
                    window,
                    cx,
                );
            }
            NestedHoverPopup {
                outer: outer.clone(),
                inner: inner.clone(),
                outer_trigger: cx.focus_handle(),
                inner_trigger: cx.focus_handle(),
                outer_content: cx.focus_handle(),
                inner_content: cx.focus_handle(),
            }
        });
        for (x, y, expected) in [
            (450., 450., (false, false)),
            (125., 100., (true, false)),
            (10., 10., (false, true)),
            (125., 100., (true, false)),
        ] {
            cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
            cx.run_until_parked();
            executor.advance_clock(Duration::from_millis(1));
            cx.run_until_parked();
            assert_eq!((outer.is_open(), inner.is_open()), expected);
        }
    }
}

#[gpui::test]
fn native_popup_sheet_resolves_multiple_detents_and_can_expand_by_swipe(cx: &mut TestAppContext) {
    use crate::motion::SnapPoint;
    use gpui::{Modifiers, TouchDragEvent, TouchPhase, point, px};
    use std::time::Duration;

    let executor = cx.executor();
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle(),
        show: true,
        title: true,
    });
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        controller.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                sheet_snap_points: vec![SnapPoint::Content, SnapPoint::Px(40.)],
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        controller.set_open(true, PopupChangeOptions::default(), window, cx);
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    let height = cx.update(|window, _| window.viewport_size().height);
    let expanded_only = point(px(35.), height - px(75.));
    cx.simulate_click(expanded_only, Modifiers::default());
    assert!(
        !controller.is_open(),
        "the initial detent occupies the bottom forty pixels"
    );

    cx.update(|window, cx| {
        controller.set_open(true, PopupChangeOptions::default(), window, cx);
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    let start_position = point(px(40.), height - px(20.));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Started,
        start_position,
        position: start_position,
    });
    executor.advance_clock(Duration::from_millis(50));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Moved,
        start_position,
        position: point(px(40.), height - px(75.)),
    });
    executor.advance_clock(Duration::from_millis(20));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Ended,
        start_position,
        position: point(px(40.), height - px(95.)),
    });
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });

    cx.simulate_click(expanded_only, Modifiers::default());
    assert!(
        controller.is_open(),
        "the expanded sheet contains the previous outside point"
    );
}

#[gpui::test]
fn close_restores_the_rebound_trigger_or_the_imperative_opener(cx: &mut TestAppContext) {
    let controller = create_popup(DIALOG_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| MountedPopup {
        controller: controller.clone(),
        trigger: cx.focus_handle(),
        content: cx.focus_handle(),
        outside: cx.focus_handle().tab_stop(true),
        show: true,
        title: false,
    });
    cx.simulate_click(gpui::point(gpui::px(8.), gpui::px(8.)), Default::default());
    cx.update(|w, app| {
        w.simulate_next_frame(app);
        view.update(app, |v, cx| {
            v.trigger = cx.focus_handle();
            cx.notify();
        });
    });
    cx.run_until_parked();
    cx.update(|w, app| {
        w.draw(app).clear(app);
        view.read(app).content.clone().focus(w, app);
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, app| {
        assert!(view.read(app).trigger.is_focused(w));
        view.read(app).outside.clone().focus(w, app);
        assert!(controller.set_open(true, Default::default(), w, app));
        w.simulate_next_frame(app);
    });
    cx.run_until_parked();
    cx.update(|w, app| view.read(app).content.clone().focus(w, app));
    cx.simulate_keystrokes("escape");
    cx.update(|w, app| assert!(view.read(app).outside.is_focused(w)));
}

#[gpui::test]
fn sheet_modality_overrides_the_preset_and_respects_the_owner(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, cx| {
        for preset in [POPOVER_PRESET, DIALOG_PRESET] {
            let controller = create_popup::<(), ()>(preset, None, None);
            let options = PopupOptions {
                presentation: Some(Presentation::Sheet),
                ..Default::default()
            };
            controller.configure(options.clone(), window, cx);
            assert!(controller.set_open(true, Default::default(), window, cx));
            assert_eq!(controller.state().presentation, Presentation::Sheet);
            assert_eq!(controller.state().modal, Modal::Full);
            controller.configure(
                PopupOptions {
                    modal: Some(Modal::None),
                    ..options
                },
                window,
                cx,
            );
            assert_eq!(controller.state().modal, Modal::None);
            controller.configure(Default::default(), window, cx);
            assert_eq!(controller.state().modal, preset.modal.unwrap());
        }
    });
}

#[gpui::test]
fn reopening_without_data_clears_payload_with_imperative_reason(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<u8, ()>(POPOVER_PRESET, None, None);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let reported = changes.clone();
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                on_payload_change: Some(Rc::new(move |value, details| {
                    assert_eq!(details.reason, ChangeReason::Imperative);
                    reported.borrow_mut().push(value.copied());
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        for toggle in [false, true] {
            drop(controller.open(
                PopupOpenOptions {
                    payload: Some(3),
                    ..Default::default()
                },
                window,
                cx,
            ));
            assert!(controller.close(Default::default(), None, window, cx));
            let intent = PopupChangeOptions {
                reason: Some(ChangeReason::TriggerPress),
                event: None,
            };
            if toggle {
                assert!(controller.toggle(intent, window, cx));
            } else {
                assert!(controller.set_open(true, intent, window, cx));
            }
            assert_eq!(controller.get_payload(), None);
            assert_eq!(
                controller.0.borrow().opening_reason,
                ChangeReason::TriggerPress
            );
            assert!(controller.close(Default::default(), None, window, cx));
        }
    });
    assert_eq!(*changes.borrow(), [Some(3), None, Some(3), None]);
}

#[gpui::test]
fn refusing_payload_rollback_cannot_keep_a_canceled_open(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<u8, ()>(POPOVER_PRESET, None, None);
    cx.update(|window, cx| {
        for refuse in [false, true] {
            controller.configure(
                PopupOptions {
                    on_open_change: Some(Rc::new(|_, details| details.cancel())),
                    on_payload_change: Some(Rc::new(move |value, details| {
                        if value.is_none() && refuse {
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            drop(controller.open(
                PopupOpenOptions {
                    payload: Some(7),
                    ..Default::default()
                },
                window,
                cx,
            ));
            assert!(!controller.is_open());
            assert_eq!(controller.get_payload(), None);
        }
    });
}

struct SharedPopover {
    controller: PopupController<u8, ()>,
    triggers: [gpui::FocusHandle; 2],
    content: gpui::FocusHandle,
    field: gpui::FocusHandle,
}

impl Render for SharedPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::prelude::*;
        let mut root = div().size_full().flex();
        for (id, payload, trigger) in [("a", 1, &self.triggers[0]), ("b", 2, &self.triggers[1])] {
            root = root.child(popup_trigger(
                &self.controller,
                id.into(),
                trigger.clone(),
                None,
                PopupTriggerProps {
                    payload: Some(payload),
                    ..Default::default()
                },
                window,
                cx,
                move |_| div().w(gpui::px(80.)).h(gpui::px(32.)).child(id),
            ));
        }
        let field = self.field.clone();
        root.children(popup_content(
            &self.controller,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                div()
                    .w(gpui::px(100.))
                    .h(gpui::px(60.))
                    .child(div().track_focus(&field).child("Field"))
            },
        ))
    }
}

#[gpui::test]
fn trigger_handover_does_not_dismiss_or_replace_a_vetoed_payload(cx: &mut TestAppContext) {
    let controller = create_popup(POPOVER_PRESET, None, None);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = changes.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        controller.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, _| recorded.borrow_mut().push(open))),
                on_payload_change: Some(Rc::new(|value, details| {
                    if value == Some(&2) {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        SharedPopover {
            controller: controller.clone(),
            triggers: [cx.focus_handle(), cx.focus_handle()],
            content: cx.focus_handle(),
            field: cx.focus_handle().tab_stop(true),
        }
    });
    for (x, id) in [(10., "a"), (90., "b")] {
        cx.simulate_click(gpui::point(gpui::px(x), gpui::px(10.)), Default::default());
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert!(controller.is_open());
        assert_eq!(controller.state().trigger.as_deref(), Some(id));
        assert_eq!(controller.get_payload(), Some(1));
    }
    cx.update(|window, cx| {
        drop(controller.open(
            PopupOpenOptions {
                payload: Some(3),
                ..Default::default()
            },
            window,
            cx,
        ));
        assert_eq!(controller.get_payload(), Some(3));
        assert_eq!(controller.state().trigger.as_deref(), Some("b"));
    });
    assert_eq!(*changes.borrow(), [true]);
}

#[gpui::test]
fn controlled_touch_open_focuses_the_panel_instead_of_the_first_field(cx: &mut TestAppContext) {
    let controller = create_popup(DIALOG_PRESET, Some(false), None);
    let (view, cx) = cx.add_window_view(|_, cx| SharedPopover {
        controller: controller.clone(),
        triggers: [cx.focus_handle(), cx.focus_handle()],
        content: cx.focus_handle(),
        field: cx.focus_handle().tab_stop(true),
    });
    cx.update(|window, cx| {
        assert!(controller.set_open(
            true,
            PopupChangeOptions {
                reason: Some(ChangeReason::TriggerPress),
                event: Some(InputEvent::Click(gpui::ClickEvent::Touch(
                    Default::default()
                ))),
            },
            window,
            cx
        ));
        assert!(!controller.is_open());
        controller.configure(
            PopupOptions {
                open: Some(true),
                ..Default::default()
            },
            window,
            cx,
        );
        window.simulate_next_frame(cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(view.read(cx).content.is_focused(window));
        assert!(!view.read(cx).field.is_focused(window));
    });
}

mod dismissal_layers;
mod focus_loss;
#[cfg(debug_assertions)]
mod hover_takeover;
mod modal_touch;
mod nested_keys;
mod pinned_cases;
mod registration;
mod triggers;

#[gpui::test]
fn nested_tooltips_restore_only_live_owners_and_preserve_keyboard_focus(cx: &mut TestAppContext) {
    use crate::platform::VirtualAnchor;
    use ChangeReason::{EscapeKey, TriggerFocus, TriggerHover};
    use gpui::{Bounds, point, px, size};
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, cx| {
        let make = |extent| {
            let popup: PopupController = create_popup(TOOLTIP_PRESET, None, None);
            popup.0.borrow_mut().anchor = Some(
                VirtualAnchor::Rect(Rc::new(move || {
                    Bounds::new(point(px(100.), px(100.)), size(px(extent), px(extent)))
                }))
                .into(),
            );
            popup
        };
        let outer = make(200.);
        let inner = make(50.);
        let outer_mount = outer.mount();
        let inner_mount = inner.mount();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        outer.0.borrow_mut().trigger_focus = Some(focus);
        let change =
            |popup: &PopupController, open, reason, window: &mut Window, cx: &mut gpui::App| {
                popup.set_open(
                    open,
                    PopupChangeOptions {
                        reason: Some(reason),
                        event: None,
                    },
                    window,
                    cx,
                );
            };
        change(&outer, true, TriggerFocus, window, cx);
        change(&inner, true, TriggerHover, window, cx);
        assert!(!outer.is_open() && inner.is_open());
        change(&inner, false, TriggerHover, window, cx);
        assert!(outer.is_open());
        assert_eq!(outer.0.borrow().opening_reason, TriggerFocus);

        change(&inner, true, TriggerHover, window, cx);
        change(&inner, false, EscapeKey, window, cx);
        change(&inner, true, TriggerHover, window, cx);
        change(&inner, false, TriggerHover, window, cx);
        assert!(!outer.is_open());

        change(&outer, true, TriggerFocus, window, cx);
        change(&inner, true, TriggerHover, window, cx);
        drop(inner_mount);
        assert!(!outer.is_open() && !inner.is_open());
        change(&outer, true, TriggerHover, window, cx);
        assert!(outer.is_open());

        let _inner_mount = inner.mount();
        change(&outer, false, EscapeKey, window, cx);
        change(&outer, true, TriggerFocus, window, cx);
        change(&inner, true, TriggerHover, window, cx);
        drop(outer_mount);
        change(&inner, false, TriggerHover, window, cx);
        assert!(!outer.is_open() && !inner.is_open());
    });
}

#[gpui::test]
fn nondismissible_popup_refuses_focus_and_blur_without_reporting_an_attempt(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<(), String>(POPOVER_PRESET, None, Some(true));
    cx.update(|window, cx| {
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let observed = attempts.clone();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let proposals = changes.clone();
        controller.configure(
            PopupOptions {
                dismissible: Some(false),
                on_dismiss_attempt: Some(Rc::new(move |details| {
                    observed.borrow_mut().push(details.reason);
                })),
                on_open_change: Some(Rc::new(move |open, details| {
                    proposals.borrow_mut().push((open, details.reason));
                })),
                ..PopupOptions::default()
            },
            window,
            cx,
        );
        for reason in [
            ChangeReason::EscapeKey,
            ChangeReason::OutsidePress,
            ChangeReason::Back,
            ChangeReason::Swipe,
            ChangeReason::FocusOut,
            ChangeReason::WindowBlur,
        ] {
            assert!(!controller.close(
                PopupChangeOptions {
                    reason: Some(reason),
                    event: None,
                },
                None,
                window,
                cx,
            ));
            assert!(controller.is_open());
        }
        assert_eq!(
            *attempts.borrow(),
            [
                DismissAttemptReason::EscapeKey,
                DismissAttemptReason::OutsidePress,
                DismissAttemptReason::Back,
                DismissAttemptReason::Swipe,
            ],
        );
        assert!(changes.borrow().is_empty());
        assert!(controller.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::ClosePress),
                event: None,
            },
            None,
            window,
            cx,
        ));
        assert_eq!(*changes.borrow(), [(false, ChangeReason::ClosePress)]);
    });
}

#[gpui::test]
async fn popover_close_value_can_veto_a_close_before_any_waiter_resolves(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let values = Rc::new(RefCell::new(Vec::new()));
    let observed = values.clone();
    let (first, second) = cx.update(|window, cx| {
        let popover = crate::popover::Popover::<(), u8>::new(
            crate::popover::PopoverOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    observed
                        .borrow_mut()
                        .push((open, details.return_value.copied()));
                    if details.return_value == Some(&1) {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let controller = popover.api();
        let first = controller.open(PopupOpenOptions::default(), window, cx);
        let second = controller.open(PopupOpenOptions::default(), window, cx);
        assert!(!controller.close(PopupChangeOptions::default(), Some(1), window, cx));
        assert!(controller.is_open());
        assert!(controller.close(PopupChangeOptions::default(), Some(2), window, cx));
        assert!(!controller.is_open());
        (first, second)
    });
    for result in [first.await, second.await] {
        assert_eq!(result.return_value, Some(2));
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(crate::popover::PopoverOpenChangeReason::Imperative)
        );
    }
    assert_eq!(
        *values.borrow(),
        [(true, None), (false, Some(1)), (false, Some(2))]
    );
}

#[gpui::test]
async fn abort_requests_can_be_vetoed_and_an_old_signal_cannot_close_a_reopened_popup(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<(), u8>(POPOVER_PRESET, None, None);
    let attempts = Rc::new(Cell::new(0));
    let observed = attempts.clone();
    let (abort, signal) = oneshot::channel();
    let (stale, second_signal) = oneshot::channel();
    let (first, second) = cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open && details.reason == ChangeReason::Imperative {
                        observed.set(observed.get() + 1);
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        (
            controller.open(
                PopupOpenOptions {
                    signal: Some(signal),
                    ..Default::default()
                },
                window,
                cx,
            ),
            controller.open(
                PopupOpenOptions {
                    signal: Some(second_signal),
                    ..Default::default()
                },
                window,
                cx,
            ),
        )
    });
    abort.send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(attempts.get(), 1);
    assert!(controller.is_open());
    let latest = cx.update(|window, cx| {
        let close = PopupChangeOptions {
            reason: Some(ChangeReason::ClosePress),
            event: None,
        };
        assert!(controller.close(close, Some(3), window, cx));
        controller.open(PopupOpenOptions::default(), window, cx)
    });
    let _ = stale.send(());
    cx.run_until_parked();
    assert_eq!(attempts.get(), 1);
    assert!(controller.is_open());
    cx.update(|window, cx| {
        assert!(controller.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::ClosePress),
                event: None
            },
            Some(4),
            window,
            cx,
        ));
    });
    assert_eq!(first.await.return_value, Some(3));
    assert_eq!(second.await.return_value, Some(3));
    assert_eq!(latest.await.return_value, Some(4));
}

#[gpui::test]
async fn refused_open_reports_its_initiating_reason(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_popup::<(), u8>(POPOVER_PRESET, None, None);
    let result = cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(|_, details| details.cancel())),
                ..Default::default()
            },
            window,
            cx,
        );
        controller.open(
            PopupOpenOptions {
                reason: Some(ChangeReason::TriggerFocus),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    assert!(!controller.is_open());
    assert_eq!(result.await.reason, ChangeReason::TriggerFocus);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn development_observes_popup_lifetime_and_filters_changes_by_instance(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    crate::kernel::dev::events::take("popover");
    cx.update(|window, cx| {
        let popup = create_popup::<(), ()>(POPOVER_PRESET, None, None);
        drop(popup.open(PopupOpenOptions::default(), window, cx));
        assert!(popup.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::ClosePress),
                event: None
            },
            None,
            window,
            cx
        ));
    });
    let events = crate::kernel::dev::events::take("popover");
    assert_eq!(events.len(), 4, "{events:?}");
    let id = &events[0]["id"];
    assert!(id.is_string());
    assert_eq!(events[0]["action"], "create");
    assert_eq!(
        events[1],
        serde_json::json!({"type":"change","component":"popover","id":id,"key":"open","value":true,"reason":"imperative","source":"programmatic","canceled":false,"controlled":false})
    );
    assert_eq!(events[2]["id"], *id);
    assert_eq!(events[2]["reason"], "close-press");
    assert_eq!(events[2]["value"], false);
    assert_eq!(events[3]["id"], *id);
    assert_eq!(events[3]["action"], "destroy");
}

struct TriggerRow {
    disabled: bool,
    controller: PopupController,
    buttons: Vec<(&'static str, gpui::FocusHandle)>,
    panel: gpui::FocusHandle,
}

impl Render for TriggerRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::prelude::*;
        let mut root = div().size_full();
        for &(name, ref focus) in &self.buttons {
            let button = div().w(gpui::px(80.)).h(gpui::px(30.)).child(name);
            if matches!(name, "Before" | "After") {
                root = root.child(button.id(name).track_focus(focus));
            } else {
                root = root.child(popup_trigger(
                    &self.controller,
                    name.into(),
                    focus.clone(),
                    None,
                    PopupTriggerProps {
                        disabled: self.disabled,
                        label: Some(name.into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                    |_| button,
                ));
            }
        }
        if let Some(panel) = popup_content(
            &self.controller,
            self.panel.clone(),
            Default::default(),
            window,
            cx,
            |_| div().size(gpui::px(60.)).child("Inside"),
        ) {
            root = root.child(panel);
        }
        root
    }
}

#[gpui::test]
fn escape_after_trigger_removal_preserves_the_original_tab_order(cx: &mut TestAppContext) {
    use crate::testing::settle;
    #[derive(Clone, Copy, Debug)]
    enum Update {
        Remove,
        Append,
        RebindPanel,
        RebindTriggers,
        FocusSibling,
    }
    for update in [
        Update::Remove,
        Update::Append,
        Update::RebindPanel,
        Update::RebindTriggers,
        Update::FocusSibling,
    ] {
        let controller = create_popup(POPOVER_PRESET, None, None);
        let (view, cx) = cx.add_window_view(|_, cx| TriggerRow {
            disabled: false,
            controller: controller.clone(),
            buttons: ["Ada", "Grace", "After"]
                .map(|name| (name, cx.focus_handle().tab_stop(true)))
                .into(),
            panel: cx.focus_handle(),
        });
        settle(cx);
        cx.update(|w, app| view.read(app).buttons[1].1.clone().focus(w, app));
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert!(controller.is_open());
        assert_eq!(controller.state().trigger.as_deref(), Some("Grace"));
        cx.update(|_, app| {
            view.update(app, |v, cx| {
                if matches!(update, Update::RebindTriggers) {
                    for (_, focus) in &mut v.buttons[..2] {
                        *focus = cx.focus_handle().tab_stop(true);
                    }
                } else {
                    v.buttons.remove(1);
                    if matches!(update, Update::Append) {
                        v.buttons.push(("Linus", cx.focus_handle().tab_stop(true)));
                    }
                    if matches!(update, Update::RebindPanel) {
                        v.panel = cx.focus_handle();
                    }
                }
                cx.notify();
            })
        });
        settle(cx);
        cx.update(|w, app| {
            let row = view.read(app);
            let focus = if matches!(update, Update::FocusSibling) {
                row.buttons[0].1.clone()
            } else {
                row.panel.clone()
            };
            focus.focus(w, app);
        });
        assert_eq!(controller.state().trigger.as_deref(), Some("Grace"));
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!controller.is_open(), "{update:?}");
        cx.update(|w, app| {
            let row = view.read(app);
            let expected = if matches!(update, Update::FocusSibling) {
                0
            } else {
                1
            };
            assert!(
                row.buttons[expected].1.is_focused(w),
                "{update:?} expected {}",
                row.buttons[expected].0
            );
        });
    }
}

#[gpui::test]
fn initially_open_popover_returns_to_the_replacement_trigger(cx: &mut TestAppContext) {
    use crate::testing::settle;
    for controlled in [false, true] {
        let controller = create_popup(
            POPOVER_PRESET,
            controlled.then_some(true),
            (!controlled).then_some(true),
        );
        let (view, cx) = cx.add_window_view(|_, cx| TriggerRow {
            disabled: false,
            controller: controller.clone(),
            buttons: ["Open", "After"]
                .map(|name| (name, cx.focus_handle().tab_stop(true)))
                .into(),
            panel: cx.focus_handle(),
        });
        settle(cx);
        cx.update(|w, app| {
            view.read(app).panel.clone().focus(w, app);
            view.update(app, |v, cx| {
                v.buttons[0] = ("Close", cx.focus_handle().tab_stop(true));
                cx.notify();
            });
        });
        settle(cx);
        cx.update(|w, app| {
            assert!(view.read(app).panel.is_focused(w));
            controller.close(Default::default(), None, w, app);
            if controlled {
                controller.configure(
                    PopupOptions {
                        open: Some(false),
                        ..Default::default()
                    },
                    w,
                    app,
                );
            }
        });
        settle(cx);
        assert!(!controller.is_open());
        cx.update(|w, app| assert!(view.read(app).buttons[0].1.is_focused(w)));
    }
}

#[gpui::test]
fn disabled_dialog_and_popover_openers_yield_to_the_next_control(cx: &mut TestAppContext) {
    use crate::testing::settle;
    for preset in [DIALOG_PRESET, POPOVER_PRESET] {
        for by_owner in [false, true] {
            let controller = create_popup(preset, None, None);
            let (view, cx) = cx.add_window_view(|_, cx| TriggerRow {
                disabled: false,
                controller: controller.clone(),
                buttons: ["Before", "Open", "After"]
                    .map(|name| (name, cx.focus_handle().tab_stop(true)))
                    .into(),
                panel: cx.focus_handle(),
            });
            settle(cx);
            cx.update(|w, app| view.read(app).buttons[1].1.clone().focus(w, app));
            cx.simulate_keystrokes("enter");
            settle(cx);
            assert!(controller.is_open());
            cx.update(|w, app| {
                view.read(app).panel.clone().focus(w, app);
                view.update(app, |row, cx| {
                    row.disabled = true;
                    cx.notify();
                });
            });
            settle(cx);
            if by_owner {
                cx.update(|w, app| {
                    controller.configure(
                        PopupOptions {
                            open: Some(false),
                            ..Default::default()
                        },
                        w,
                        app,
                    )
                });
            } else {
                cx.simulate_keystrokes("escape");
            }
            settle(cx);
            assert!(!controller.is_open());
            cx.update(|w, app| {
                assert!(
                    view.read(app).buttons[2].1.is_focused(w),
                    "{:?}, owner close={by_owner}",
                    preset.behavior
                );
            });
        }
    }
}

#[gpui::test]
fn controller_open_and_toggle_preserve_the_supplied_event_and_imperative_reason(
    cx: &mut TestAppContext,
) {
    let popup = create_popup::<(), ()>(POPOVER_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let heard = changes.clone();
    cx.update(|window, app| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    let Some(InputEvent::Key(key)) = &details.event else {
                        panic!("missing input event")
                    };
                    heard
                        .borrow_mut()
                        .push((open, details.reason, key.keystroke.key.clone()));
                })),
                ..Default::default()
            },
            window,
            app,
        );
        let event = Some(InputEvent::Key(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        }));
        let _result = popup.open(
            PopupOpenOptions {
                event: event.clone(),
                ..Default::default()
            },
            window,
            app,
        );
        assert!(popup.is_open());
        assert!(popup.toggle(
            PopupChangeOptions {
                event,
                ..Default::default()
            },
            window,
            app
        ));
        assert!(!popup.is_open());
        assert_eq!(
            *changes.borrow(),
            [
                (true, ChangeReason::Imperative, "enter".to_owned()),
                (false, ChangeReason::Imperative, "enter".to_owned())
            ]
        );
    });
}

#[gpui::test]
fn owner_reopened_popover_returns_to_surviving_trigger(cx: &mut TestAppContext) {
    use crate::testing::settle;
    let controller = create_popup(POPOVER_PRESET, Some(false), None);
    let (view, cx) = cx.add_window_view(|_, cx| TriggerRow {
        disabled: false,
        controller: controller.clone(),
        buttons: ["Ada", "Grace"]
            .map(|name| (name, cx.focus_handle().tab_stop(true)))
            .into(),
        panel: cx.focus_handle(),
    });
    let deliver = |open, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            controller.configure(
                PopupOptions {
                    open: Some(open),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        settle(cx);
        assert_eq!(controller.is_open(), open);
    };
    settle(cx);
    cx.update(|window, cx| view.read(cx).buttons[1].1.clone().focus(window, cx));
    cx.simulate_keystrokes("enter");
    deliver(true, cx);
    assert_eq!(controller.state().trigger.as_deref(), Some("Grace"));
    cx.update(|window, cx| view.read(cx).panel.clone().focus(window, cx));
    view.update(cx, |row, cx| {
        row.buttons.pop();
        cx.notify();
    });
    settle(cx);
    deliver(false, cx);
    deliver(true, cx);
    cx.update(|window, cx| view.read(cx).panel.clone().focus(window, cx));
    deliver(false, cx);
    cx.update(|window, cx| assert!(view.read(cx).buttons[0].1.is_focused(window)));
}

#[gpui::test]
async fn preview_controllers_follow_the_live_owner_and_detach_with_the_root(
    cx: &mut TestAppContext,
) {
    use crate::{hover_card::*, popover::*, tooltip::*};
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    macro_rules! verify {
        ($factory:expr, $root:ident, $options:ident, $reason:ident) => {{
            let first = $factory;
            let next = $factory;
            let options = |controller| $options {
                controller: Some(controller),
                ..Default::default()
            };
            assert!(!cx.update(|w, cx| first.toggle(Default::default(), w, cx)));
            let root = cx.update(|w, cx| $root::new(options(first.clone()), w, cx));
            let result = cx.update(|w, cx| {
                first.open(
                    PopupOpenOptions {
                        payload: Some(42),
                        ..Default::default()
                    },
                    w,
                    cx,
                )
            });
            cx.update(|w, cx| root.configure(options(next.clone()), w, cx));
            assert_eq!(first.get_payload(), None);
            assert_eq!(next.get_payload(), Some(42));
            assert!(!cx.update(|w, cx| first.close(Default::default(), None, w, cx)));
            assert!(cx.update(|w, cx| next.close(
                PopupChangeOptions {
                    reason: Some($reason::EscapeKey),
                    event: None
                },
                Some("answer".into()),
                w,
                cx
            )));
            let result = result.await;
            assert_eq!(result.reason, PopupResultReason::Closed($reason::EscapeKey));
            assert_eq!(result.return_value.as_deref(), Some("answer"));
            let pending = cx.update(|w, cx| next.open(Default::default(), w, cx));
            drop(root);
            assert_eq!(pending.await.reason, PopupResultReason::Unmount);
            assert!(!next.is_open());
            assert_eq!(
                cx.update(|w, cx| next.open(Default::default(), w, cx))
                    .await
                    .reason,
                PopupResultReason::Unmount
            );
        }};
    }
    verify!(
        create_tooltip_controller::<u8>(),
        Tooltip,
        TooltipOptions,
        TooltipOpenChangeReason
    );
    verify!(
        create_hover_card_controller::<u8>(),
        HoverCard,
        HoverCardOptions,
        HoverCardOpenChangeReason
    );
    verify!(
        create_popover_controller::<u8, String>(),
        Popover,
        PopoverOptions,
        PopoverOpenChangeReason
    );
}
