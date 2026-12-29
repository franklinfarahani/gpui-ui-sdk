use super::*;
use crate::menu::{MenuOpenOptions, MenuOptions, create_menu_controller};
use gpui::TestAppContext;

fn request(payload: Option<&'static str>, x: f32) -> MenuOpenOptions {
    MenuOpenOptions {
        payload: payload.map(|value| Some(value.into())),
        anchor: Some(point(px(x), px(10.)).into()),
        ..Default::default()
    }
}

#[gpui::test]
async fn menu_show_separates_open_and_payload_reasons(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let openings = Rc::new(RefCell::new(Vec::new()));
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                on_open_change: Some(Rc::new({
                    let openings = openings.clone();
                    move |open, details| {
                        if open {
                            openings.borrow_mut().push(details.reason);
                            if details.reason == MenuOpenChangeReason::Shortcut {
                                details.cancel();
                            }
                        }
                    }
                })),
                on_payload_change: Some(Rc::new({
                    let payloads = payloads.clone();
                    move |_, details| payloads.borrow_mut().push(details.reason)
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let show = |value, reason, window: &mut Window, cx: &mut App| {
        controller.show(
            MenuOpenOptions {
                reason: Some(MenuPayloadChangeReason::TriggerPress),
                ..request(Some(value), 1.)
            },
            Some(reason),
            window,
            cx,
        )
    };
    let denied = cx.update(|window, cx| {
        let result = show("denied", MenuOpenChangeReason::Shortcut, window, cx);
        assert!(!controller.is_open());
        assert_eq!(controller.get_payload(), None);
        result
    });
    assert_eq!(
        denied.await.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::Shortcut)
    );
    cx.update(|window, cx| {
        drop(show(
            "accepted",
            MenuOpenChangeReason::Imperative,
            window,
            cx,
        ));
        assert!(controller.is_open());
        drop(show("updated", MenuOpenChangeReason::Shortcut, window, cx));
        assert_eq!(controller.get_payload(), Some("updated".into()));
    });
    assert_eq!(
        *openings.borrow(),
        [
            MenuOpenChangeReason::Shortcut,
            MenuOpenChangeReason::Imperative
        ]
    );
    assert_eq!(
        *payloads.borrow(),
        [MenuPayloadChangeReason::TriggerPress; 4]
    );
}

#[gpui::test]
fn menu_veto_reports_and_restores_the_previous_payload(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let veto = Rc::new(Cell::new(false));
    let (_, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                on_payload_change: Some(Rc::new({
                    let calls = calls.clone();
                    let veto = veto.clone();
                    let controller = controller.clone();
                    move |payload, details| {
                        calls.borrow_mut().push(
                            payload
                                .and_then(|v| v.get::<SharedString>())
                                .cloned()
                                .unwrap_or("cleared".into()),
                        );
                        if veto.get() && payload == Some(&"old".into()) {
                            assert_eq!(controller.get_payload(), Some("new".into()));
                            assert_eq!(controller.anchor().unwrap().origin.x, px(2.));
                            details.cancel();
                        }
                    }
                })),
                on_open_change: Some(Rc::new({
                    let calls = calls.clone();
                    let veto = veto.clone();
                    move |open, details| {
                        if open {
                            calls.borrow_mut().push("open".into());
                            if veto.get() {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        drop(controller.open(request(Some("old"), 1.), window, cx));
        assert!(controller.hide(cx));
        veto.set(true);
        drop(controller.open(request(Some("new"), 2.), window, cx));
        assert!(!controller.is_open());
        assert_eq!(controller.get_payload(), Some("old".into()));
        veto.set(false);
        drop(controller.open(Default::default(), window, cx));
        assert_eq!(controller.get_payload(), None);
        assert_eq!(
            *calls.borrow(),
            ["old", "open", "new", "open", "old", "cleared", "open"]
        );
    });
}

#[gpui::test]
fn menu_reopening_moves_only_with_an_accepted_payload(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let (_, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                on_payload_change: Some(Rc::new(|payload, details| {
                    if payload == Some(&"veto".into()) {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        for (payload, x, expected) in [
            (Some("first"), 1., 1.),
            (None, 2., 1.),
            (Some("first"), 3., 1.),
            (Some("veto"), 4., 1.),
            (Some("second"), 5., 5.),
        ] {
            drop(controller.open(request(payload, x), window, cx));
            assert_eq!(controller.anchor().unwrap().origin.x, px(expected));
        }
        assert_eq!(controller.get_payload(), Some("second".into()));
        for x in [5.5, 5.75] {
            drop(controller.open(
                MenuOpenOptions {
                    payload: Some(None),
                    ..request(None, x)
                },
                window,
                cx,
            ));
            assert_eq!(controller.anchor().unwrap().origin.x, px(5.5));
            assert_eq!(controller.get_payload(), None);
        }
        for (value, x, expected) in [
            (42., 6., 6.),
            (42., 7., 6.),
            (f64::NAN, 8., 8.),
            (f64::NAN, 9., 8.),
            (0., 10., 10.),
            (-0., 11., 11.),
        ] {
            drop(controller.open(
                MenuOpenOptions {
                    payload: Some(Some(value.into())),
                    ..request(None, x)
                },
                window,
                cx,
            ));
            assert_eq!(controller.anchor().unwrap().origin.x, px(expected));
        }
    });
}

fn key() -> InputEvent {
    InputEvent::Key(KeyDownEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
        is_held: false,
        prefer_character_input: false,
    })
}

#[gpui::test]
async fn menu_proposals_read_the_transaction_and_show_shares_the_close(cx: &mut TestAppContext) {
    use crate::kernel::ChangeSource;
    let controller = create_menu_controller();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                open: Some(false),
                controller: Some(controller.clone()),
                on_payload_change: Some(Rc::new({
                    let calls = calls.clone();
                    let controller = controller.clone();
                    move |_, details| {
                        calls.borrow_mut().push((
                            details.reason,
                            details.source,
                            details.event.is_some(),
                            controller.get_payload(),
                            controller.is_open(),
                            controller.anchor().unwrap().origin.x,
                        ));
                    }
                })),
                on_open_change: Some(Rc::new({
                    let controller = controller.clone();
                    move |open, details| {
                        if open {
                            assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                            assert!(!controller.is_open());
                            assert_eq!(controller.get_payload(), Some("first".into()));
                            assert_eq!(controller.anchor().unwrap().origin.x, px(1.));
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let mut first = std::pin::pin!(cx.update(|window, cx| {
        controller.show(
            MenuOpenOptions {
                event: Some(key()),
                ..request(Some("first"), 1.)
            },
            None,
            window,
            cx,
        )
    }));
    assert!(!controller.is_open());
    assert_eq!(controller.get_payload(), Some("first".into()));
    assert!(futures_util::poll!(first.as_mut()).is_pending());
    menu.update(cx, |menu, cx| menu.set_controlled_open(true, cx));
    let second = cx.update(|window, cx| {
        let result = controller.open(
            MenuOpenOptions {
                event: Some(key()),
                reason: Some(MenuPayloadChangeReason::Shortcut),
                ..request(Some("second"), 2.)
            },
            window,
            cx,
        );
        assert_eq!(controller.anchor().unwrap().origin.x, px(2.));
        assert!(controller.close(
            crate::menu::MenuCloseOptions {
                return_value: Some("saved".into()),
                ..Default::default()
            },
            cx
        ));
        result
    });
    assert_eq!(
        *calls.borrow(),
        [
            (
                MenuPayloadChangeReason::TriggerPress,
                ChangeSource::Keyboard,
                true,
                None,
                false,
                px(1.)
            ),
            (
                MenuPayloadChangeReason::Shortcut,
                ChangeSource::Programmatic,
                false,
                Some("first".into()),
                true,
                px(1.)
            ),
        ]
    );
    assert!(futures_util::poll!(first.as_mut()).is_pending());
    menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
    for result in [first.await, second.await] {
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
        );
        assert_eq!(result.return_value.as_deref(), Some("saved"));
    }
}

#[gpui::test]
fn menu_set_open_uses_its_own_reason_and_a_vetoable_imperative_clear(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let cleared = Rc::new(Cell::new(false));
    let (_, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                on_payload_change: Some(Rc::new({
                    let cleared = cleared.clone();
                    move |payload, details| {
                        if payload.is_none() {
                            assert_eq!(details.reason, MenuPayloadChangeReason::Imperative);
                            assert!(matches!(details.event, Some(InputEvent::Key(_))));
                            details.cancel();
                            cleared.set(true);
                        }
                    }
                })),
                on_open_change: Some(Rc::new({
                    let cleared = cleared.clone();
                    let controller = controller.clone();
                    move |open, details| {
                        if open && details.event.is_some() {
                            assert!(cleared.get());
                            assert_eq!(details.reason, MenuOpenChangeReason::Shortcut);
                            assert_eq!(controller.get_payload(), Some("old".into()));
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        drop(controller.open(request(Some("old"), 1.), window, cx));
        assert!(controller.hide(cx));
        assert!(controller.set_open(
            true,
            crate::menu::MenuChangeOptions {
                reason: Some(MenuOpenChangeReason::Shortcut),
                event: Some(key()),
            },
            window,
            cx
        ));
        assert!(controller.is_open() && cleared.get());
        assert_eq!(controller.get_payload(), Some("old".into()));
    });
}

#[gpui::test]
fn menu_context_takeover_preserves_the_open_branch_and_yields_to_a_new_anchor(
    cx: &mut TestAppContext,
) {
    let controller = create_menu_controller();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let share = MenuItem::submenu(
            "share",
            "Share",
            vec![MenuItem::action("copy", "Copy").into()],
        )
        .on_submenu_open_change(|open, _| {
            assert!(open, "context takeover tried to close the child")
        });
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![share.into()],
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down right");
    menu.update_in(cx, |menu, window, cx| {
        assert_eq!(menu.trail.len(), 1);
        let active = menu.active;
        let at = point(px(30.), px(45.));
        menu.open_at(at, window, cx);
        assert_eq!(controller.anchor().unwrap().origin, at);
        assert_eq!(menu.trail.len(), 1);
        assert_eq!(menu.active, active);
    });
    cx.update(|window, cx| {
        drop(controller.open(request(Some("copy"), 90.), window, cx));
        assert_eq!(controller.anchor().unwrap().origin.x, px(90.));
        drop(controller.open(
            MenuOpenOptions {
                payload: Some(Some("link".into())),
                ..Default::default()
            },
            window,
            cx,
        ));
        assert_eq!(controller.anchor().unwrap().origin.x, px(90.));
    });
}
