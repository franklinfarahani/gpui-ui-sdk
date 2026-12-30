use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{MenuContent, MenuContentProps, MenuOptions, MenuTrigger, MenuTriggerProps};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn press(cx: &mut VisualTestContext) -> Point<Pixels> {
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    trigger
}

fn release(cx: &mut VisualTestContext, at: Point<Pixels>, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    crate::testing::settle(cx);
}

#[gpui::test]
fn menu_release_over_a_covering_item_uses_the_painted_target(cx: &mut TestAppContext) {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let actions = actions.clone();
        Menu::from_options(
            "Copy",
            MenuOptions {
                items: vec![MenuItem::action("copy", "Copy").into()],
                on_action: Some(Rc::new(move |value, details| {
                    assert_eq!(value.as_str(), "copy");
                    assert_eq!(details.source, ChangeSource::Mouse);
                    let Some(InputEvent::MouseUp(event)) = details.event else {
                        panic!("expected MouseUp")
                    };
                    actions.borrow_mut().push(event.position);
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .trigger(
            MenuTrigger::new(MenuTriggerProps::default(), |_| div().w(px(90.)).h(px(30.))),
            window,
            cx,
        )
        .content(MenuContent::new(
            MenuContentProps {
                side_offset: Some(px(-30.)),
                ..Default::default()
            },
            |_| div().w(px(160.)),
        ))
    });
    cx.update(|window, _| window.activate_window());
    for dx in [0., 4., 5.] {
        for ms in [0, 199, 200, 300] {
            let at = press(cx) + point(px(dx), px(0.));
            assert!(cx.debug_bounds("menu-trigger-0").unwrap().contains(&at));
            assert!(cx.debug_bounds("menu-item-0").unwrap().contains(&at));
            release(cx, at, ms);
            if ms < 200 || dx <= 4. {
                assert!(actions.borrow().is_empty());
                assert!(menu.read_with(cx, |menu, _| menu.is_open()));
                // Even a suppressed release consumes the opening press.
                release(cx, at + point(px(5.), px(0.)), 200);
                assert!(actions.borrow().is_empty());
                menu.update(cx, |menu, cx| menu.close(cx));
                crate::testing::settle(cx);
            } else {
                assert_eq!(actions.take(), [at]);
                assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
            }
        }
    }
    // Keyboard input suppresses hover, but the item still covers the button.
    let at = press(cx) + point(px(5.), px(0.));
    cx.simulate_keystrokes("down");
    crate::testing::settle(cx);
    release(cx, at, 200);
    assert_eq!(actions.take(), [at]);
    assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
}

#[gpui::test]
fn stationary_opening_release_does_not_dismiss_when_the_trigger_moves(cx: &mut TestAppContext) {
    let trigger_offset = Rc::new(Cell::new(px(0.)));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let trigger_offset = trigger_offset.clone();
        Menu::from_options(
            "File",
            MenuOptions {
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change: Some(Rc::new(|open, details| {
                    assert!(open, "unexpected close: {:?}", details.reason);
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .trigger(
            MenuTrigger::new(MenuTriggerProps::default(), move |_| {
                div().ml(trigger_offset.get()).w(px(90.)).h(px(30.))
            }),
            window,
            cx,
        )
    });
    let at = press(cx);
    trigger_offset.set(px(100.));
    menu.update(cx, |_, cx| cx.notify());
    crate::testing::settle(cx);
    assert!(!cx.debug_bounds("menu-trigger-0").unwrap().contains(&at));
    assert!(!cx.debug_bounds("menu-item-0").unwrap().contains(&at));
    release(cx, at, 300);
    assert!(menu.read_with(cx, |menu, _| menu.is_open()));
}

#[gpui::test]
fn menu_drag_selects_nested_item_but_skips_disabled_submenu_and_panel(cx: &mut TestAppContext) {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let actions = actions.clone();
        let mut disabled = MenuItem::action("paste", "Paste");
        disabled.disabled = true;
        Menu::from_options(
            "Edit",
            MenuOptions {
                delay: Duration::from_millis(100),
                items: vec![
                    disabled.into(),
                    MenuItem::submenu(
                        "share",
                        "Share",
                        vec![MenuItem::action("mail", "Mail").into()],
                    )
                    .into(),
                ],
                on_action: Some(Rc::new(move |value, details| {
                    assert!(matches!(details.event, Some(InputEvent::MouseUp(_))));
                    actions.borrow_mut().push(value.to_string());
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .content(MenuContent::new(MenuContentProps::default(), |_| {
            div().w(px(180.)).p(px(10.))
        }))
    });
    for target in ["trigger", "disabled", "submenu", "padding", "nested"] {
        let trigger = press(cx);
        let disabled = cx.debug_bounds("menu-item-0").unwrap();
        let share = cx.debug_bounds("menu-item-2").unwrap().center();
        let at = match target {
            "trigger" => trigger + point(px(5.), px(0.)),
            "disabled" => disabled.center(),
            "submenu" => share,
            "padding" => disabled.origin - point(px(3.), px(3.)),
            _ => {
                cx.simulate_mouse_move(share, MouseButton::Left, Modifiers::default());
                cx.executor().advance_clock(Duration::from_millis(100));
                crate::testing::settle(cx);
                cx.debug_bounds("menu-item-1").unwrap().center()
            }
        };
        release(cx, at, 200);
        if target == "nested" {
            assert_eq!(actions.take(), ["mail"]);
            assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
        } else {
            assert!(actions.borrow().is_empty());
            menu.update(cx, |menu, cx| {
                assert!(menu.is_open(), "{target}");
                assert!(menu.trail.is_empty(), "{target}");
                menu.close(cx);
            });
            crate::testing::settle(cx);
        }
    }
}

#[gpui::test]
fn menu_outside_release_is_vetoable_but_is_not_a_dismiss_attempt(cx: &mut TestAppContext) {
    let closes = Rc::new(Cell::new(0));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let closes = closes.clone();
        Menu::from_options(
            "File",
            MenuOptions {
                dismissible: false,
                items: vec![MenuItem::action("save", "Save").into()],
                on_dismiss_attempt: Some(Rc::new(|_| panic!("unexpected dismissal"))),
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open {
                        assert_eq!(details.reason, MenuOpenChangeReason::TriggerRelease);
                        assert_eq!(details.source, ChangeSource::Mouse);
                        if closes.get() == 0 {
                            details.cancel();
                        }
                        closes.set(closes.get() + 1);
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let outside = point(px(400.), px(400.));
    press(cx);
    release(cx, outside, 199);
    assert_eq!(closes.get(), 0);
    // Clear the first session without an additional proposal.
    menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
    crate::testing::settle(cx);
    for count in [1, 2] {
        press(cx);
        release(cx, outside, 200);
        assert_eq!(closes.get(), count);
        assert_eq!(menu.read_with(cx, |menu, _| menu.is_open()), count == 1);
        release(cx, outside, 200);
        assert_eq!(closes.get(), count);
        menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
        crate::testing::settle(cx);
    }
}

#[gpui::test]
fn only_the_live_accepted_opening_press_can_select(cx: &mut TestAppContext) {
    let veto = Rc::new(Cell::new(false));
    let actions = Rc::new(Cell::new(0));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let veto = veto.clone();
        let actions = actions.clone();
        Menu::from_options(
            "Edit",
            MenuOptions {
                open: Some(false),
                items: vec![MenuItem::action("copy", "Copy").into()],
                on_open_change: Some(Rc::new(move |open, details| {
                    if open && veto.get() {
                        details.cancel();
                    }
                })),
                on_action: Some(Rc::new(move |_, _| {
                    actions.set(actions.get() + 1);
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let apply = |cx: &mut VisualTestContext, open| {
        menu.update(cx, |menu, cx| menu.set_controlled_open(open, cx));
        cx.run_until_parked();
    };
    for case in [
        "veto",
        "owner-declined",
        "released",
        "reopen",
        "button-lost",
        "exit",
        "new-press",
        "accepted",
    ] {
        veto.set(case == "veto");
        let trigger = press(cx);
        assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
        match case {
            "owner-declined" => apply(cx, false),
            "released" => release(cx, trigger, 200),
            _ => {}
        }
        apply(cx, true);
        match case {
            "reopen" => {
                apply(cx, false);
                apply(cx, true);
            }
            "button-lost" => cx.simulate_mouse_move(trigger, None, Modifiers::default()),
            "exit" => cx.simulate_event(gpui::MouseExitEvent {
                position: trigger,
                pressed_button: None,
                modifiers: Modifiers::default(),
            }),
            "new-press" => cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default()),
            _ => {}
        }
        let item = cx.debug_bounds("menu-item-0").unwrap().center();
        release(cx, item, 200);
        release(cx, item, 200);
        assert_eq!(actions.get(), usize::from(case == "accepted"), "{case}");
        apply(cx, false);
    }
}

#[gpui::test]
fn menu_drag_release_toggles_a_checkbox_once_and_keeps_the_panel_open(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        Menu::from_options(
            "View",
            MenuOptions {
                items: vec![MenuItem::checkbox("grid", "Grid", false).into()],
                on_checked_change: Some(Rc::new(move |checked, details| {
                    assert_eq!(details.value.as_ref(), "grid");
                    assert_eq!(details.change.source, ChangeSource::Mouse);
                    assert!(matches!(details.change.event, Some(InputEvent::MouseUp(_))));
                    changes.borrow_mut().push(checked);
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    press(cx);
    let item = cx.debug_bounds("menu-item-0").unwrap().center();
    release(cx, item, 200);
    release(cx, item, 200);
    assert_eq!(*changes.borrow(), [true]);
    assert!(menu.read_with(cx, |menu, _| menu.is_open()));
}

#[gpui::test]
fn dragging_across_a_sheet_submenu_cannot_replace_it_with_an_action(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "Share",
            MenuOptions {
                presentation: crate::popups::Presentation::Sheet,
                delay: Duration::from_millis(100),
                items: vec![
                    MenuItem::submenu(
                        "send",
                        "Send",
                        vec![MenuItem::action("mail", "Mail").into()],
                    )
                    .into(),
                ],
                on_action: Some(Rc::new(|_, _| panic!("selected the replacement row"))),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    press(cx);
    let submenu = cx.debug_bounds("menu-item-1").unwrap().center();
    cx.simulate_mouse_move(submenu, MouseButton::Left, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    release(cx, submenu, 0);
    assert!(menu.read_with(cx, |menu, _| menu.is_open()));
    assert!(cx.debug_bounds("menu-item-1").is_some());
    assert!(cx.debug_bounds("menu-item-0").is_none());
    cx.simulate_click(submenu, Modifiers::default());
    assert!(cx.debug_bounds("menu-item-0").is_some());
}

#[gpui::test]
fn held_sheet_press_releases_only_on_the_visible_child_action(cx: &mut TestAppContext) {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let actions = actions.clone();
        Menu::from_options(
            "Share",
            MenuOptions {
                presentation: crate::popups::Presentation::Sheet,
                items: vec![
                    MenuItem::submenu(
                        "send",
                        "Send",
                        vec![MenuItem::action("mail", "Mail").into()],
                    )
                    .into(),
                    MenuItem::action("copy", "Copy").into(),
                ],
                on_action: Some(Rc::new(move |value, details| {
                    assert!(matches!(details.event, Some(InputEvent::MouseUp(_))));
                    actions.borrow_mut().push(value.to_string());
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    menu.update(cx, |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["Share", "send"], true, cx));
    });
    for target in ["menu-item-1", "menu-item-0"] {
        press(cx);
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("menu-item-2").is_none());
        let at = cx.debug_bounds(target).unwrap().center();
        release(cx, at, 200);
        if target == "menu-item-1" {
            assert!(actions.borrow().is_empty());
            assert!(cx.debug_bounds("menu-item-0").is_some());
            menu.update(cx, |menu, cx| menu.close(cx));
            crate::testing::settle(cx);
        }
    }
    assert_eq!(actions.take(), ["mail"]);
    assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
}
