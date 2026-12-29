use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuContent, MenuContentProps, MenuContextTrigger, MenuContextTriggerProps, MenuController,
    MenuOpenOptions, MenuOptions, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::{Keystroke, Modifiers, PlatformInput, TestAppContext};

fn key(view: &mut Mounted<Menu>, stroke: &'static str, handled: bool) {
    let result = view.context().update(|window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::parse(stroke).unwrap(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        )
    });
    assert_eq!(result.default_prevented, handled, "{stroke}");
    assert_eq!(result.propagate, !handled, "{stroke}");
    view.settle();
}

fn area(cx: &mut TestAppContext, disabled: bool) -> (Mounted<Menu>, MenuController) {
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Menu::new(
            "Context",
            vec![
                MenuItem::action("copy", "Copy").into(),
                MenuItem::action("paste", "Paste").into(),
            ],
            window,
            cx,
        )
        .controller(controller.clone(), cx)
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                disabled,
                payload: Some("area".into()),
            },
            |_| div().w(px(260.)).h(px(100.)),
        ))
        .content(MenuContent::new(
            MenuContentProps {
                anchor: Some(point(px(350.), px(120.)).into()),
                final_focus: Some(crate::menu::MenuFinalFocus::Trigger),
                ..Default::default()
            },
            |_| div().w(px(80.)),
        ))
    });
    view.context().simulate_accessibility_activation();
    view.context().update(|window, cx| {
        window.activate_window();
        controller
            .trigger_element(cx)
            .unwrap()
            .focus
            .focus(window, cx);
    });
    view.settle();
    (view, controller)
}

#[gpui::test]
fn ordinary_buttons_leave_context_keys_to_the_host(cx: &mut TestAppContext) {
    let mut view = mount(cx, |window, cx| Menu::new("File", vec![], window, cx));
    let root = view.root().clone();
    view.context().focus(&root);
    for stroke in ["shift-f10", "menu", "contextmenu"] {
        key(&mut view, stroke, false);
        assert!(!view.read(|menu, _, _| menu.is_open()));
    }
}

#[gpui::test]
fn disabled_context_area_leaves_input_unhandled(cx: &mut TestAppContext) {
    let (mut view, controller) = area(cx, true);
    for stroke in ["menu", "contextmenu", "shift-f10"] {
        key(&mut view, stroke, false);
    }
    let center = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().bounds.center());
    let result = view.context().update(|window, cx| {
        window.blur(cx);
        window.dispatch_event(
            PlatformInput::MouseDown(gpui::MouseDownEvent {
                button: MouseButton::Right,
                position: center,
                ..Default::default()
            }),
            cx,
        )
    });
    // GPUI's default action would move focus to the disabled area.
    // Suppress that transfer but let the mouse event reach the host.
    assert!(result.propagate);
    view.read(|_, window, cx| assert!(window.focused(cx).is_none()));
    assert!(!controller.is_open());
    assert!(controller.get_payload().is_none());
}

#[gpui::test]
fn first_tab_reaches_the_context_area(cx: &mut TestAppContext) {
    let (mut view, controller) = area(cx, false);
    view.context().update(|window, cx| {
        window.blur(cx);
        window.focus_next(cx);
        assert!(
            controller
                .trigger_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    key(&mut view, "shift-f10", true);
    assert!(controller.is_open());
}

#[gpui::test]
fn context_keys_open_at_the_area_and_ignore_unrelated_chords(cx: &mut TestAppContext) {
    for gesture in ["contextmenu", "menu", "shift-f10"] {
        let (mut view, controller) = area(cx, false);
        for stroke in [
            "f10",
            "ctrl-shift-f10",
            "alt-menu",
            "down",
            "enter",
            "space",
        ] {
            key(&mut view, stroke, false);
            assert!(!controller.is_open());
        }
        key(&mut view, gesture, true);
        view.read(|menu, window, cx| {
            assert_eq!(
                controller.anchor(),
                Some(controller.trigger_element(cx).unwrap().bounds)
            );
            assert_eq!(controller.get_payload(), Some("area".into()));
            assert_eq!(menu.highlighted().unwrap().value, "copy");
            assert!(
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }
}

#[gpui::test]
fn context_takeover_moves_the_anchor_and_preserves_the_result(cx: &mut TestAppContext) {
    let (mut view, controller) = area(cx, false);
    let trigger = view.read(|_, _, cx| controller.trigger_element(cx).unwrap());
    let right_click = |view: &mut Mounted<Menu>, x| {
        let at = trigger.bounds.origin + point(px(x), px(20.));
        view.context()
            .simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        view.context()
            .simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        view.settle();
        assert_eq!(controller.anchor().unwrap().origin, at);
    };
    right_click(&mut view, 180.);
    assert!(controller.is_open());
    assert_eq!(controller.get_payload(), Some("area".into()));
    view.read(|menu, window, cx| {
        assert!(menu.highlighted().is_none());
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    let result = view.context().update(|window, cx| {
        controller.open(
            MenuOpenOptions {
                focus: MenuInitialFocus::None,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let mut result = std::pin::pin!(result);
    right_click(&mut view, 100.);
    let row = view.read(|menu, _, _| menu.state.geometry.borrow()[&0]);
    view.context()
        .simulate_mouse_move(row.center(), None, Modifiers::none());
    view.settle();
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "copy"));
    key(&mut view, "end", true);
    key(&mut view, "shift-f10", false);
    right_click(&mut view, 20.);
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "paste"));
    view.context()
        .update(|window, cx| controller.focus_trigger(window, cx));
    view.settle();
    assert!(controller.is_open());
    key(&mut view, "menu", true);
    assert_eq!(controller.anchor(), Some(trigger.bounds));
    view.read(|menu, window, cx| {
        assert_eq!(menu.highlighted().unwrap().value, "copy");
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    assert!(result.as_mut().now_or_never().is_none());
    view.keys("escape");
    view.settle();
    let result = result.now_or_never().unwrap();
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
    );
    assert_eq!(result.source, ChangeSource::Keyboard);
    view.read(|_, window, _| assert!(trigger.focus.is_focused(window)));
}

#[gpui::test]
fn canceled_context_open_preserves_the_press_through_rollback_and_replay(cx: &mut TestAppContext) {
    use crate::kernel::Cause;
    use ChangeSource::{Agent, Mouse, Pen, Programmatic, Touch};

    let controller = create_menu_controller();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Files",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![MenuItem::action("copy", "Copy").into()],
                on_payload_change: Some(Rc::new({
                    let calls = calls.clone();
                    move |value, details| {
                        calls.borrow_mut().push((
                            if value.is_some() {
                                "payload"
                            } else {
                                "restore"
                            },
                            ChangeReason::from(details.reason),
                            details.source,
                            details.event.clone(),
                        ));
                    }
                })),
                on_open_change: Some(Rc::new({
                    let controller = controller.clone();
                    let calls = calls.clone();
                    move |open, details| {
                        assert!(open);
                        assert_eq!(controller.get_payload(), Some("area".into()));
                        calls.borrow_mut().push((
                            "open",
                            ChangeReason::from(details.reason),
                            details.source,
                            details.event.clone(),
                        ));
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                payload: Some("area".into()),
                ..Default::default()
            },
            |_| div().size(px(100.)),
        ))
    });
    let at = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().bounds.center());
    let check = |reason, source| {
        assert!(!controller.is_open());
        assert_eq!(controller.get_payload(), None);
        let calls = calls.take();
        assert_eq!(
            calls.iter().map(|c| c.0).collect::<Vec<_>>(),
            ["payload", "open", "restore"]
        );
        for (_, why, from, event) in &calls {
            assert_eq!((*why, *from), (reason, source));
            let Some(InputEvent::MouseDown(event)) = event else {
                panic!("missing context press");
            };
            assert_eq!(event.button, MouseButton::Right);
            assert_eq!(event.position, at);
        }
        calls[1].3.clone()
    };
    view.context()
        .simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    view.context()
        .simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    view.settle();
    let event = check(ChangeReason::TriggerPress, Mouse);

    // A controller can reuse the press. Its default reason is imperative,
    // and an agent acting on another input's behalf overrides the event.
    let touch = Cause {
        source: Some(Touch),
        acting_for: None,
    };
    let agent = Cause {
        source: Some(Agent),
        acting_for: Some(Pen),
    };
    for (cause, reason, source) in [
        (touch, None, Programmatic),
        (touch, Some(MenuPayloadChangeReason::TriggerPress), Mouse),
        (agent, Some(MenuPayloadChangeReason::TriggerPress), Pen),
    ] {
        let result = view
            .context()
            .update(|window, cx| {
                cause.run(|| {
                    controller.open(
                        MenuOpenOptions {
                            reason,
                            event: event.clone(),
                            payload: Some(Some("area".into())),
                            ..Default::default()
                        },
                        window,
                        cx,
                    )
                })
            })
            .now_or_never()
            .unwrap();
        let reason = ChangeReason::from(reason.unwrap_or(MenuPayloadChangeReason::Imperative));
        check(reason, source);
        assert_eq!(result.reason, PopupResultReason::Closed(reason.into()));
        assert_eq!(result.source, source);
        assert_eq!(result.return_value, None);
    }
}

#[gpui::test]
fn context_takeover_moves_even_when_the_payload_is_vetoed(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Files",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change: Some(Rc::new(|open, details| {
                    assert!(open);
                    assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
                })),
                on_payload_change: Some(Rc::new({
                    let proposals = proposals.clone();
                    move |payload, details| {
                        if payload != Some(&"area".into()) {
                            return;
                        }
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        match details.event.as_ref().unwrap() {
                            InputEvent::MouseDown(event) => {
                                assert_eq!(event.button, MouseButton::Right);
                                details.cancel();
                            }
                            InputEvent::LongPress(press) => {
                                assert_eq!(press.phase, gpui::TouchPhase::Started);
                                details.cancel();
                            }
                            InputEvent::Key(event) => assert_eq!(event.keystroke.key, "menu"),
                            _ => panic!("unexpected input"),
                        }
                        proposals.borrow_mut().push(details.source);
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                disabled: false,
                payload: Some("area".into()),
            },
            |_| div().size(px(100.)),
        ))
    });
    let trigger = view.context().update(|window, cx| {
        window.activate_window();
        drop(controller.open(
            MenuOpenOptions {
                anchor: Some(point(px(240.), px(100.)).into()),
                payload: Some(Some("old".into())),
                ..Default::default()
            },
            window,
            cx,
        ));
        controller.trigger_element(cx).unwrap()
    });
    view.settle();
    let at = trigger.bounds.center();
    view.context()
        .simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    view.context()
        .simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    view.settle();
    assert_eq!(controller.anchor().unwrap().origin, at);
    assert_eq!(controller.get_payload(), Some("old".into()));
    let held = at - point(px(25.), px(0.));
    touch(&mut view, gpui::TouchPhase::Started, held);
    advance(&mut view, 500);
    touch(&mut view, gpui::TouchPhase::Ended, held);
    view.settle();
    assert_eq!(controller.anchor().unwrap().origin, held);
    assert_eq!(controller.get_payload(), Some("old".into()));
    view.context()
        .update(|window, cx| trigger.focus.focus(window, cx));
    key(&mut view, "menu", true);
    assert_eq!(controller.anchor(), Some(trigger.bounds));
    assert_eq!(controller.get_payload(), Some("area".into()));
    assert_eq!(
        *proposals.borrow(),
        [
            ChangeSource::Mouse,
            ChangeSource::Touch,
            ChangeSource::Keyboard
        ]
    );
}

#[gpui::test]
fn context_focus_requested_before_paint_reaches_the_area(cx: &mut TestAppContext) {
    let mut view = mount(cx, |window, cx| {
        let menu = Menu::new(
            "Context",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .context_only();
        window.activate_window();
        menu.focus_handle(cx).focus(window, cx);
        menu
    });
    key(&mut view, "shift-f10", true);
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "copy"));
}

#[gpui::test]
fn keys_from_a_context_child_observe_cancellation_and_live_disabling(cx: &mut TestAppContext) {
    let child = cx.update(|cx| cx.focus_handle());
    let mut view = mount(cx, |window, cx| {
        let child = child.clone();
        Menu::new(
            "Context",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(Default::default(), move |_| {
            div().child(div().track_focus(&child).on_key_down(|event, window, _| {
                if event.keystroke.key == "menu" {
                    window.prevent_default();
                }
            }))
        }))
    });
    view.context().update(|window, cx| {
        window.activate_window();
        child.focus(window, cx);
    });
    view.keys("menu");
    assert!(!view.read(|menu, _, _| menu.is_open()));
    let root = view.root().clone();
    root.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(true, cx)
    });
    key(&mut view, "shift-f10", false);
    root.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(false, cx)
    });
    key(&mut view, "shift-f10", true);
    view.read(|menu, window, _| {
        assert_eq!(menu.highlighted().unwrap().value, "copy");
        assert!(menu.focus.is_focused(window));
    });
}

#[gpui::test]
fn context_submenu_waits_for_a_real_move_then_for_rest(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let mut view = mount(cx, |window, cx| {
        Menu::new(
            "Context",
            vec![
                MenuItem::submenu(
                    "share",
                    "Share",
                    vec![MenuItem::action("copy", "Copy").into()],
                )
                .into(),
            ],
            window,
            cx,
        )
        .context_only()
    });
    let root = view.root().clone();
    view.context().focus(&root);
    key(&mut view, "menu", true);
    let row = view.read(|menu, _, _| {
        assert_eq!(menu.highlighted().unwrap().value, "share");
        menu.state.geometry.borrow()[&menu.active.unwrap()]
    });
    let first = row.center();
    for at in [first, first + point(px(1.), px(0.))] {
        view.context()
            .simulate_mouse_move(at, None, Modifiers::none());
        view.context().run_until_parked();
        clock.advance_clock(Duration::from_millis(70));
        view.context().run_until_parked();
        view.read(|menu, _, _| assert!(menu.trail.is_empty()));
    }
    clock.advance_clock(Duration::from_millis(30));
    view.context().run_until_parked();
    view.read(|menu, _, _| assert_eq!(menu.trail.len(), 1));
}

fn touch(view: &mut Mounted<Menu>, phase: gpui::TouchPhase, position: Point<Pixels>) {
    view.context().simulate_event(gpui::TouchEvent {
        id: gpui::TouchId(1),
        phase,
        position,
        ..Default::default()
    });
    view.context().run_until_parked();
}

fn advance(view: &mut Mounted<Menu>, millis: u64) {
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(millis));
    view.context().run_until_parked();
}

#[gpui::test]
fn context_hold_does_not_add_an_accessible_button(cx: &mut TestAppContext) {
    let (mut view, _) = area(cx, false);
    let tree = view.accessibility_tree().unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    assert!(nodes.values().any(|n| n["aria"]["role"] == "Group"));
    assert!(!nodes.values().any(|n| n["aria"]["role"] == "Button"));
}

#[gpui::test]
fn touch_opens_at_the_press_origin_then_takes_over_without_refocusing(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let (mut view, controller) = area(cx, false);
    let trigger = view.read(|_, _, cx| controller.trigger_element(cx).unwrap());
    let origin = trigger.bounds.center();
    let drift = origin + point(px(3.), px(4.));
    touch(&mut view, Started, origin);
    touch(&mut view, Moved, drift);
    advance(&mut view, 499);
    assert!(!controller.is_open());
    advance(&mut view, 1);
    assert!(controller.is_open());
    assert_eq!(controller.anchor().unwrap().origin, origin);
    touch(&mut view, Ended, drift);
    view.settle();
    view.read(|menu, window, cx| {
        assert!(menu.highlighted().is_none());
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    key(&mut view, "end", true);
    let result = view.context().update(|window, cx| {
        controller.open(
            MenuOpenOptions {
                focus: MenuInitialFocus::None,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let next = origin - point(px(80.), px(0.));
    touch(&mut view, Started, next);
    advance(&mut view, 500);
    touch(&mut view, Ended, next);
    view.settle();
    assert_eq!(controller.anchor().unwrap().origin, next);
    view.read(|menu, window, cx| {
        assert_eq!(menu.highlighted().unwrap().value, "paste");
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    let mut result = std::pin::pin!(result);
    assert!(result.as_mut().now_or_never().is_none());
    view.keys("escape");
    view.settle();
    assert_eq!(
        result.now_or_never().unwrap().reason,
        PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
    );
}

#[gpui::test]
fn context_hold_respects_cancellation_before_the_deadline(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    for cancel in [
        "release",
        "cancel",
        "scroll",
        "disabled",
        "enabled",
        "escape",
        "blur",
        "window blur",
    ] {
        let (mut view, controller) = area(cx, cancel == "enabled");
        let origin = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().bounds.center());
        touch(&mut view, Started, origin);
        advance(&mut view, 200);
        match cancel {
            "release" => touch(&mut view, Ended, origin),
            "cancel" => touch(&mut view, Cancelled, origin),
            "scroll" => touch(&mut view, Moved, origin + point(px(11.), px(0.))),
            "disabled" | "enabled" => {
                view.root().clone().update(view.context(), |menu, cx| {
                    menu.set_trigger_disabled(cancel == "disabled", cx)
                });
            }
            "escape" => view.keys("escape"),
            "blur" => view.context().update(|window, cx| window.blur(cx)),
            "window blur" => view.context().deactivate_window(),
            _ => unreachable!(),
        }
        view.settle();
        advance(&mut view, 500);
        assert!(!controller.is_open(), "{cancel}");
        assert_eq!(controller.get_payload(), None, "{cancel}");
    }
}

#[gpui::test]
fn touch_proposals_preserve_the_event_and_wait_for_the_owner_before_focusing(
    cx: &mut TestAppContext,
) {
    use gpui::TouchPhase::*;
    let controller = create_menu_controller();
    let veto = Rc::new(Cell::new(true));
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Area",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![MenuItem::action("copy", "Copy").into()],
                open: Some(false),
                on_payload_change: Some(Rc::new({
                    let log = log.clone();
                    move |value, details| {
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        assert_eq!(details.source, ChangeSource::Touch);
                        log.borrow_mut().push((
                            if value.is_some() {
                                "payload"
                            } else {
                                "rollback"
                            },
                            details.event.clone(),
                        ));
                    }
                })),
                on_open_change: Some(Rc::new({
                    let log = log.clone();
                    let veto = veto.clone();
                    move |open, details| {
                        assert!(open);
                        assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                        assert_eq!(details.source, ChangeSource::Touch);
                        log.borrow_mut().push(("open", details.event.clone()));
                        if veto.get() {
                            details.cancel();
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                payload: Some("selection".into()),
                ..Default::default()
            },
            |_| div().size(px(100.)),
        ))
    });
    let trigger = view.read(|_, _, cx| controller.trigger_element(cx).unwrap());
    view.context().update(|window, cx| {
        window.activate_window();
        trigger.focus.focus(window, cx);
    });
    view.settle();
    let origin = trigger.bounds.center();
    let drift = origin + point(px(0.), px(4.));
    for canceled in [true, false] {
        veto.set(canceled);
        touch(&mut view, Started, origin);
        touch(&mut view, Moved, drift);
        advance(&mut view, 500);
        touch(&mut view, Ended, drift);
        view.settle();
        assert!(!controller.is_open());
        assert_eq!(
            controller.get_payload(),
            (!canceled).then(|| "selection".into())
        );
        view.read(|_, window, _| assert!(trigger.focus.is_focused(window)));
    }
    assert_eq!(
        log.borrow()
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>(),
        ["payload", "open", "rollback", "payload", "open"]
    );
    for (_, event) in log.borrow().iter() {
        let Some(InputEvent::LongPress(press)) = event else {
            panic!("expected the native long press");
        };
        assert_eq!(press.phase, Started);
        assert_eq!(press.start_position, origin);
        assert_eq!(press.position, drift);
    }
    view.root().clone().update(view.context(), |menu, cx| {
        menu.set_controlled_open(true, cx)
    });
    view.settle();
    assert!(controller.is_open());
    view.read(|menu, window, cx| {
        assert!(menu.highlighted().is_none());
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
}

#[gpui::test]
fn canceling_a_context_hold_does_not_click_a_child_on_release(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let clicks = Rc::new(Cell::new(0));
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        let clicks = clicks.clone();
        Menu::new(
            "Area",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .controller(controller.clone(), cx)
        .context_trigger(MenuContextTrigger::new(Default::default(), move |_| {
            let clicks = clicks.clone();
            div().child(
                div()
                    .id("child")
                    .size(px(100.))
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
        }))
    });
    let trigger = view.read(|_, _, cx| controller.trigger_element(cx).unwrap());
    let at = trigger.bounds.center();
    view.context().update(|window, cx| {
        window.activate_window();
        trigger.focus.focus(window, cx);
    });
    view.settle();
    for (escape, delay) in [(false, 100), (false, 550), (true, 100), (true, 550)] {
        touch(&mut view, Started, at);
        if escape {
            view.keys("escape");
        } else {
            view.context().update(|window, cx| window.blur(cx));
        }
        view.settle();
        advance(&mut view, delay);
        touch(&mut view, Ended, at);
        view.settle();
        assert!(!controller.is_open());
        assert_eq!(clicks.get(), 0, "{delay}");
        view.read(|_, window, cx| {
            if escape {
                assert!(trigger.focus.is_focused(window));
            } else {
                assert!(window.focused(cx).is_none());
            }
        });
        view.context()
            .update(|window, cx| trigger.focus.focus(window, cx));
        view.settle();
    }
    touch(&mut view, Started, at);
    touch(&mut view, Ended, at);
    assert_eq!(clicks.get(), 1);
}

#[gpui::test]
fn context_hold_yields_to_a_child_gesture(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let controller = create_menu_controller();
    let claimed = Rc::new(Cell::new(false));
    let mut view = mount(cx, |window, cx| {
        let claimed = claimed.clone();
        Menu::new(
            "Area",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .controller(controller.clone(), cx)
        .context_trigger(MenuContextTrigger::new(Default::default(), move |_| {
            let claimed = claimed.clone();
            div().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        window.on_mouse_event(
                            move |event: &gpui::LongPressEvent, phase, window, _| {
                                if phase.bubble()
                                    && event.phase == Started
                                    && !claimed.replace(true)
                                {
                                    window.prevent_default();
                                }
                            },
                        );
                    },
                )
                .size(px(100.)),
            )
        }))
    });
    let at = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().bounds.center());
    for open in [false, true] {
        touch(&mut view, Started, at);
        advance(&mut view, 500);
        touch(&mut view, Ended, at);
        assert!(claimed.get());
        assert_eq!(controller.is_open(), open);
    }
}

#[gpui::test]
fn context_primary_press_dismisses_at_the_area_but_not_an_overlapping_panel(
    cx: &mut TestAppContext,
) {
    for (disabled, button) in [
        (false, MouseButton::Left),
        (true, MouseButton::Left),
        (false, MouseButton::Middle),
    ] {
        let (mut view, controller) = area(cx, false);
        let bounds = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().bounds);
        let start = bounds.center();
        let outside = start - point(px(80.), px(0.));
        view.context()
            .simulate_mouse_down(start, MouseButton::Right, Modifiers::none());
        view.context()
            .simulate_mouse_up(start, MouseButton::Right, Modifiers::none());
        view.settle();
        let panel = view.read(|_, _, cx| controller.popup_element(cx).unwrap().bounds);
        assert!(bounds.contains(&panel.center()));
        assert!(view.read(|_, _, cx| controller.tree_contains(panel.center(), cx)));
        assert!(!panel.contains(&outside));
        view.context()
            .simulate_mouse_down(panel.center(), MouseButton::Left, Modifiers::none());
        assert!(controller.is_open());
        view.context()
            .simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
        assert!(controller.is_open());
        if disabled {
            view.root().clone().update(view.context(), |menu, cx| {
                menu.set_trigger_disabled(true, cx)
            });
            view.settle();
        }
        view.context()
            .simulate_mouse_down(outside, MouseButton::Right, Modifiers::none());
        view.context()
            .simulate_mouse_up(outside, MouseButton::Right, Modifiers::none());
        view.settle();
        assert_eq!(
            controller.anchor().unwrap().origin,
            if disabled { start } else { outside }
        );
        let at = bounds.origin + point(px(10.), px(10.));
        assert!(!view.read(|_, _, cx| controller.tree_contains(at, cx)));
        view.context()
            .simulate_mouse_down(at, button, Modifiers::none());
        assert!(!controller.is_open());
        view.context()
            .simulate_mouse_up(at, button, Modifiers::none());
        view.settle();
        assert!(!view.read(|_, _, cx| controller.tree_contains(panel.center(), cx)));
    }
}

#[gpui::test]
fn context_child_press_respects_modality_and_preserves_the_dismissal_input(
    cx: &mut TestAppContext,
) {
    for modal in [
        None,
        Some(MenubarModal::Pointer),
        Some(MenubarModal::Full),
        Some(MenubarModal::None),
    ] {
        for tap in [false, true] {
            let controller = create_menu_controller();
            let child = cx.update(|cx| cx.focus_handle());
            let clicks = Rc::new(Cell::new(0));
            let changes = Rc::new(RefCell::new(Vec::new()));
            let mut view = mount(cx, |window, cx| {
                let child = child.clone();
                let clicks = clicks.clone();
                let changes = changes.clone();
                Menu::from_options(
                    "Context",
                    MenuOptions {
                        controller: Some(controller.clone()),
                        items: vec![MenuItem::action("copy", "Copy").into()],
                        modal,
                        on_open_change: Some(Rc::new(move |open, details| {
                            if !open {
                                assert_eq!(details.reason, MenuOpenChangeReason::OutsidePress);
                                changes
                                    .borrow_mut()
                                    .push((details.source, details.event.clone().unwrap()));
                            }
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .context_trigger(MenuContextTrigger::new(
                    Default::default(),
                    move |_| {
                        let clicks = clicks.clone();
                        div().w(px(260.)).h(px(100.)).child(
                            div()
                                .id("child")
                                .track_focus(&child)
                                .size(px(70.))
                                .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                        )
                    },
                ))
            });
            let bounds = view.context().update(|window, cx| {
                window.activate_window();
                controller.trigger_element(cx).unwrap().bounds
            });
            let at = bounds.origin + point(px(20.), px(20.));
            view.context().simulate_mouse_down(
                bounds.center(),
                MouseButton::Right,
                Modifiers::none(),
            );
            view.context().simulate_mouse_up(
                bounds.center(),
                MouseButton::Right,
                Modifiers::none(),
            );
            view.settle();
            assert!(controller.is_open());
            let result = view.context().update(|window, cx| {
                controller.open(
                    MenuOpenOptions {
                        focus: MenuInitialFocus::None,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            if tap {
                touch(&mut view, gpui::TouchPhase::Started, at);
                advance(&mut view, 100);
                assert!(controller.is_open());
                touch(&mut view, gpui::TouchPhase::Ended, at);
            } else {
                view.context()
                    .simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
                assert!(!controller.is_open(), "{modal:?}");
                view.context()
                    .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
            }
            view.settle();
            assert!(!controller.is_open(), "{modal:?} tap={tap}");
            assert_eq!(
                clicks.get(),
                usize::from(modal == Some(MenubarModal::None)),
                "{modal:?} tap={tap}"
            );
            view.read(|_, window, cx| {
                assert_eq!(
                    child.is_focused(window),
                    modal == Some(MenubarModal::None),
                    "{modal:?} tap={tap}"
                );
                assert!(
                    !controller
                        .trigger_element(cx)
                        .unwrap()
                        .focus
                        .is_focused(window)
                );
            });
            let result = std::pin::pin!(result).now_or_never().unwrap();
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
            );
            assert_eq!(result.return_value, None);
            assert_eq!(
                result.source,
                if tap {
                    ChangeSource::Touch
                } else {
                    ChangeSource::Mouse
                }
            );
            let changes = changes.borrow();
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0].0, result.source);
            match &changes[0].1 {
                InputEvent::Click(ClickEvent::Touch(event)) if tap => {
                    assert_eq!(event.position, at);
                    assert!(!event.long_press);
                    assert_eq!(event.tap_count, 1);
                }
                InputEvent::MouseDown(event) if !tap => {
                    assert_eq!(event.position, at);
                    assert_eq!(event.button, MouseButton::Left);
                }
                event => panic!("unexpected input {event:?}"),
            }
        }
    }
}
