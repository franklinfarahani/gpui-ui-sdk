use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{MenuOptions, MenuTrigger, MenuTriggerProps, create_menu_controller};
use gpui::{Modifiers, TestAppContext, TouchEvent, TouchPhase};

#[gpui::test]
fn inline_trigger_arrows_deliver_the_key_to_payload_and_open(cx: &mut TestAppContext) {
    for (key, expected) in [("down", "copy"), ("up", "paste"), ("alt-up", "paste")] {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut view = crate::testing::mount(cx, |window, cx| {
            Menu::from_options(
                "Actions",
                MenuOptions {
                    items: vec![
                        MenuItem::action("copy", "Copy").into(),
                        MenuItem::action("paste", "Paste").into(),
                    ],
                    on_payload_change: Some(Rc::new({
                        let calls = calls.clone();
                        move |payload, details| {
                            assert_eq!(payload, Some(&"Ada".into()));
                            assert_eq!(details.source, ChangeSource::Keyboard);
                            assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                            let Some(InputEvent::Key(event)) = &details.event else {
                                panic!("expected key")
                            };
                            calls
                                .borrow_mut()
                                .push(("payload", event.keystroke.clone()));
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .trigger(
                MenuTrigger::new(
                    MenuTriggerProps {
                        payload: Some("Ada".into()),
                        ..Default::default()
                    },
                    |_| div().size(px(50.)),
                ),
                window,
                cx,
            )
            .on_open_change({
                let calls = calls.clone();
                move |open, details| {
                    assert!(open);
                    assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    let Some(InputEvent::Key(event)) = &details.event else {
                        panic!("expected key")
                    };
                    calls.borrow_mut().push(("open", event.keystroke.clone()));
                }
            })
        });
        let focus = view.read(|menu, _, cx| menu.focus_handle(cx));
        view.context().update(|window, cx| {
            window.activate_window();
            focus.focus(window, cx);
        });
        view.keys(key);
        view.settle();
        let stroke = gpui::Keystroke::parse(key).unwrap();
        assert_eq!(
            *calls.borrow(),
            [("payload", stroke.clone()), ("open", stroke)]
        );
        view.read(|menu, window, _| {
            assert!(menu.focus.is_focused(window));
            assert_eq!(menu.highlighted().unwrap().value, expected);
        });
    }
}

#[gpui::test]
fn menu_primary_press_toggles_once_before_release(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let calls = calls.clone();
        Menu::new("Actions", vec![MenuItem::action("copy", "Copy").into()], window, cx)
            .on_open_change(move |open, details| {
                assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                assert_eq!(details.source, ChangeSource::Mouse);
                assert!(matches!(&details.event, Some(InputEvent::MouseDown(e)) if e.button == MouseButton::Left));
                calls.borrow_mut().push(open);
            })
    });
    cx.update(|window, _| window.activate_window());
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    for (i, open) in [true, false].into_iter().enumerate() {
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
        assert_eq!(calls.borrow().len(), i + 1);
        cx.update(|window, cx| {
            let menu = menu.read(cx);
            assert_eq!(menu.is_open(), open);
            assert!(menu.focus_handle(cx).is_focused(window));
            assert!(menu.highlighted().is_none());
        });
        cx.simulate_mouse_up(trigger, MouseButton::Left, Modifiers::default());
        assert_eq!(menu.read_with(cx, |menu, _| menu.is_open()), open);
        assert_eq!(calls.borrow().len(), i + 1);
    }
    assert_eq!(*calls.borrow(), [true, false]);
}

#[gpui::test]
fn menu_button_ignores_secondary_and_disabled_presses(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::new("Actions", vec![], window, cx)
            .on_open_change(|_, _| panic!("unexpected proposal"))
    });
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    for button in [MouseButton::Right, MouseButton::Middle] {
        cx.simulate_mouse_down(trigger, button, Modifiers::default());
        cx.simulate_mouse_up(trigger, button, Modifiers::default());
    }
    cx.update(|window, cx| {
        window.activate_window();
        window.blur(cx);
    });
    menu.update(cx, |menu, cx| menu.set_trigger_disabled(true, cx));
    cx.run_until_parked();
    cx.simulate_click(trigger, Modifiers::default());
    cx.update(|window, cx| {
        assert!(!menu.read(cx).is_open());
        assert!(!menu.read(cx).focus.is_focused(window));
    });
}

#[gpui::test]
fn controlled_menu_press_does_not_repeat_when_the_owner_applies_before_click(
    cx: &mut TestAppContext,
) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let calls = calls.clone();
        Menu::from_options(
            "Actions",
            MenuOptions {
                open: Some(false),
                items: vec![MenuItem::action("copy", "Copy").into()],
                ..Default::default()
            },
            window,
            cx,
        )
        .on_open_change(move |open, _| calls.borrow_mut().push(open))
    });
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    for open in [true, false] {
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
        assert_eq!(*calls.borrow(), [open]);
        menu.update(cx, |menu, cx| {
            assert_ne!(menu.is_open(), open);
            menu.set_controlled_open(open, cx);
            assert!(menu.highlighted().is_none());
        });
        cx.run_until_parked();
        cx.simulate_mouse_up(trigger, MouseButton::Left, Modifiers::default());
        assert_eq!(calls.take(), [open]);
        assert_eq!(menu.read_with(cx, |menu, _| menu.is_open()), open);
    }
}

#[gpui::test]
fn menu_press_veto_rolls_back_payload_and_consumes_only_its_click(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let calls = Rc::new(Cell::new(0));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let calls = calls.clone();
        let controller = controller.clone();
        Menu::new(
            "Actions",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .controller(controller.clone(), cx)
        .trigger(
            MenuTrigger::new(
                MenuTriggerProps {
                    payload: Some("Ada".into()),
                    ..Default::default()
                },
                |_| div().size(px(50.)),
            ),
            window,
            cx,
        )
        .on_open_change(move |open, details| {
            assert!(open);
            assert_eq!(controller.get_payload(), Some("Ada".into()));
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                details.cancel();
            }
        })
    });
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
    assert_eq!(calls.get(), 1);
    assert_eq!(controller.get_payload(), None);
    cx.simulate_mouse_up(trigger, MouseButton::Left, Modifiers::default());
    assert_eq!(calls.get(), 1);
    assert!(!controller.is_open());
    assert_eq!(controller.get_payload(), None);
    cx.simulate_keystrokes("enter");
    assert!(controller.is_open());
    assert_eq!(calls.get(), 2);
    menu.read_with(cx, |menu, _| {
        assert_eq!(menu.highlighted().unwrap().value, "copy")
    });
}

#[gpui::test]
fn menu_taps_wait_for_the_click_and_report_touch(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let calls = calls.clone();
        Menu::new(
            "Actions",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .on_open_change(move |open, details| {
            assert_eq!(details.source, ChangeSource::Touch);
            assert!(matches!(
                details.event,
                Some(InputEvent::Click(ClickEvent::Touch(_)))
            ));
            calls.borrow_mut().push(open);
        })
    });
    let position = cx.debug_bounds("menu-trigger-0").unwrap().center();
    let tap = |phase| TouchEvent {
        id: gpui::TouchId(1),
        phase,
        position,
        ..Default::default()
    };
    for open in [true, false] {
        cx.simulate_event(tap(TouchPhase::Started));
        assert!(calls.borrow().is_empty());
        cx.simulate_event(tap(TouchPhase::Ended));
        assert_eq!(calls.take(), [open]);
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.is_open(), open);
            assert!(menu.highlighted().is_none());
        });
    }
}
