use super::*;
use crate::menu::{
    MenuController, MenuInitialFocus, MenuOpenOptions, MenuOptions, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use gpui::TestAppContext;

fn fixture(cx: &mut TestAppContext, options: MenuOptions) -> (Mounted<Menu>, MenuController) {
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Actions",
            MenuOptions {
                controller: Some(controller.clone()),
                ..options
            },
            window,
            cx,
        )
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    (view, controller)
}

fn options() -> MenuOptions {
    let mut first = MenuItem::action("z", "Unavailable");
    first.disabled = true;
    MenuOptions {
        items: vec![
            MenuEntry::Separator,
            MenuEntry::Group(
                Some("Tasks".into()),
                vec![first.into(), MenuItem::action("a", "Later").into()],
            ),
            MenuEntry::Separator,
        ],
        ..Default::default()
    }
}

fn check(view: &mut Mounted<Menu>, focused: bool, highlighted: Option<&str>) {
    view.settle();
    view.read(|menu, window, cx| {
        assert!(menu.is_open());
        assert_eq!(
            menu.highlighted().map(|item| item.value.as_ref()),
            highlighted
        );
        let panel = menu.native_panel(&[]).expect("mounted panel");
        assert_eq!(menu.focus_handle(cx), panel.focus);
        assert_eq!(panel.focus.is_focused(window), focused);
    });
}

fn owner(view: &mut Mounted<Menu>, open: bool) {
    view.root().clone().update(view.context(), |menu, cx| {
        menu.set_controlled_open(open, cx)
    });
    view.settle();
}

#[gpui::test]
fn opening_without_a_request_does_not_take_focus(cx: &mut TestAppContext) {
    for open in [None, Some(true), Some(false)] {
        let (mut view, _) = fixture(
            cx,
            MenuOptions {
                default_open: true,
                open,
                ..options()
            },
        );
        if open == Some(false) {
            owner(&mut view, true);
        }
        check(&mut view, false, None);
    }
}

#[gpui::test]
fn controller_open_and_show_follow_initial_focus_at_owner_application(cx: &mut TestAppContext) {
    use MenuInitialFocus::*;
    for controlled in [false, true] {
        for (focus, focused, highlighted) in [
            (Default::default(), true, Some("z")),
            (First, true, Some("z")),
            (Last, true, Some("a")),
            (Popup, true, Option::None),
            (None, false, Option::None),
        ] {
            let (mut view, controller) = fixture(
                cx,
                MenuOptions {
                    open: controlled.then_some(false),
                    ..options()
                },
            );
            view.context().update(|window, cx| {
                let request = MenuOpenOptions {
                    focus,
                    ..Default::default()
                };
                if controlled {
                    drop(controller.show(request, Option::None, window, cx));
                } else {
                    drop(controller.open(request, window, cx));
                }
            });
            if controlled {
                view.settle();
                view.read(|menu, window, cx| {
                    assert!(!menu.is_open());
                    assert!(menu.highlighted().is_none());
                    assert!(!menu.focus_handle(cx).is_focused(window));
                });
                owner(&mut view, true);
            }
            check(&mut view, focused, highlighted);
        }
    }
}

#[gpui::test]
fn repeated_open_moves_focus_without_replacing_the_session(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            on_payload_change: Some(Rc::new(|payload, details| {
                if payload == Some(&"veto".into()) {
                    details.cancel();
                }
            })),
            ..options()
        },
    );
    let first = view.context().update(|window, cx| {
        controller.show(
            MenuOpenOptions {
                payload: Some(Some("old".into())),
                anchor: Some(point(px(42.), px(20.)).into()),
                focus: MenuInitialFocus::First,
                ..Default::default()
            },
            None,
            window,
            cx,
        )
    });
    check(&mut view, true, Some("z"));
    let repeated = view.context().update(|window, cx| {
        controller.open(
            MenuOpenOptions {
                payload: Some(Some("veto".into())),
                anchor: Some(point(px(60.), px(20.)).into()),
                focus: MenuInitialFocus::Last,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    check(&mut view, true, Some("a"));
    assert_eq!(controller.get_payload(), Some("old".into()));
    assert_eq!(controller.anchor().unwrap().origin.x, px(42.));
    view.context().update(|window, cx| {
        drop(controller.show(
            MenuOpenOptions {
                focus: MenuInitialFocus::Popup,
                ..Default::default()
            },
            None,
            window,
            cx,
        ));
    });
    check(&mut view, true, Some("a"));
    view.context()
        .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
    check(&mut view, true, Some("z"));
    use futures_util::FutureExt;
    let mut first = std::pin::pin!(first);
    let mut repeated = std::pin::pin!(repeated);
    assert!(first.as_mut().now_or_never().is_none());
    assert!(repeated.as_mut().now_or_never().is_none());
    view.context().update(|_, cx| {
        assert!(controller.close(
            crate::menu::MenuCloseOptions {
                return_value: Some("saved".into()),
                ..Default::default()
            },
            cx
        ));
    });
    for result in [first.now_or_never(), repeated.now_or_never()] {
        let result = result.unwrap();
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
        );
        assert_eq!(result.return_value.as_deref(), Some("saved"));
    }
}

#[gpui::test]
fn controlled_focus_is_consumed_once_and_latest_request_wins(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            open: Some(false),
            ..options()
        },
    );
    view.context().update(|window, cx| {
        for focus in [MenuInitialFocus::First, MenuInitialFocus::Last] {
            drop(controller.open(
                MenuOpenOptions {
                    focus,
                    ..Default::default()
                },
                window,
                cx,
            ));
        }
    });
    owner(&mut view, true);
    check(&mut view, true, Some("a"));
    owner(&mut view, true);
    check(&mut view, true, Some("a"));
    owner(&mut view, false);
    view.context().update(|window, cx| window.blur(cx));
    owner(&mut view, true);
    check(&mut view, false, None);
}

#[gpui::test]
fn edge_requests_without_entries_do_not_move_focus(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, MenuOptions::default());
    for focus in [MenuInitialFocus::First, MenuInitialFocus::Last] {
        request_focus(&mut view, &controller, focus);
        check(&mut view, false, None);
    }
}

fn request_focus(view: &mut Mounted<Menu>, controller: &MenuController, focus: MenuInitialFocus) {
    view.context().update(|window, cx| {
        drop(controller.open(
            MenuOpenOptions {
                focus,
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    view.settle();
}

#[gpui::test]
fn controlled_open_veto_keeps_focus_pending_for_the_owner(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            open: Some(false),
            on_open_change: Some(Rc::new(|_, details| details.cancel())),
            ..options()
        },
    );
    request_focus(&mut view, &controller, MenuInitialFocus::Last);
    view.read(|menu, window, cx| {
        assert!(!menu.is_open());
        assert!(!menu.focus_handle(cx).is_focused(window));
        assert!(menu.highlighted().is_none());
    });
    owner(&mut view, true);
    check(&mut view, true, Some("a"));
}

#[gpui::test]
fn a_superseded_owner_open_cannot_move_focus_in_a_later_session(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            open: Some(false),
            ..options()
        },
    );
    request_focus(&mut view, &controller, MenuInitialFocus::Last);
    view.root().clone().update(view.context(), |menu, cx| {
        menu.set_controlled_open(true, cx);
        menu.set_controlled_open(false, cx);
        menu.set_controlled_open(true, cx);
    });
    check(&mut view, false, None);
}

#[gpui::test]
fn touch_open_targets_the_panel_but_reopens_use_the_requested_focus(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, options());
    for expected in [None, Some("a")] {
        view.context().update(|window, cx| {
            drop(controller.show(
                MenuOpenOptions {
                    focus: MenuInitialFocus::Last,
                    event: Some(InputEvent::Click(ClickEvent::Touch(
                        gpui::TouchClickEvent {
                            position: point(px(1.), px(1.)),
                            tap_count: 1,
                            long_press: false,
                        },
                    ))),
                    ..Default::default()
                },
                None,
                window,
                cx,
            ));
        });
        check(&mut view, true, expected);
    }
}

#[gpui::test]
fn opening_and_refocusing_reveal_grouped_rows_in_a_scrolling_panel(cx: &mut TestAppContext) {
    let rows = (0..100)
        .map(|i| MenuItem::action(i.to_string(), format!("Action {i}")).into())
        .collect();
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            items: vec![MenuEntry::Group(Some("Group".into()), rows)],
            ..Default::default()
        },
    );
    for (focus, expected) in [
        (MenuInitialFocus::Last, "99"),
        (MenuInitialFocus::First, "0"),
    ] {
        request_focus(&mut view, &controller, focus);
        check(&mut view, true, Some(expected));
        view.read(|menu, _, cx| {
            let scroll = &menu.scroll[&menu.panel_anchor(Root)];
            assert!(scroll.max_offset().y > px(0.));
            let panel = controller.popup_element(cx).unwrap().bounds;
            let row = menu.state.geometry.borrow()[&menu.active.unwrap()];
            assert!(
                panel.contains(&row.center()),
                "panel {panel:?}, item {row:?}"
            );
        });
    }
}

#[gpui::test]
fn reopening_respects_submenu_switch_veto_and_owner_control(cx: &mut TestAppContext) {
    for controlled in [false, true] {
        let veto = Rc::new(Cell::new(true));
        let child = MenuItem::submenu(
            "more",
            "More",
            vec![MenuItem::action("child", "Child").into()],
        )
        .on_submenu_open_change({
            let veto = veto.clone();
            move |open, details| {
                if !open {
                    assert_eq!(details.reason, MenuOpenChangeReason::SubmenuSwitch);
                    if veto.get() {
                        details.cancel();
                    }
                }
            }
        });
        let (mut view, controller) = fixture(
            cx,
            MenuOptions {
                items: vec![child.into(), MenuItem::action("last", "Last").into()],
                ..Default::default()
            },
        );
        request_focus(&mut view, &controller, MenuInitialFocus::First);
        if controlled {
            view.root().clone().update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["Actions", "more"], true, cx));
            });
        }
        view.context().simulate_keystrokes("right");
        check(&mut view, true, Some("child"));
        let submenu = view.read(|_, _, cx| controller.submenu(&["Actions", "more"], cx).unwrap());
        request_focus(&mut view, &controller, MenuInitialFocus::Last);
        check(&mut view, true, Some("child"));
        assert!(view.read(|_, _, cx| submenu.popup_element(cx).is_some()));
        veto.set(false);
        request_focus(&mut view, &controller, MenuInitialFocus::Last);
        check(&mut view, true, Some("last"));
        assert_eq!(
            view.read(|_, _, cx| submenu.popup_element(cx).is_some()),
            controlled
        );
        if controlled {
            view.context().simulate_keystrokes("end");
            check(&mut view, true, Some("last"));
            view.root().clone().update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["Actions", "more"], false, cx));
            });
            check(&mut view, true, Some("last"));
            assert!(view.read(|_, _, cx| submenu.popup_element(cx).is_none()));
        }
    }
}

#[gpui::test]
fn a_scheduled_row_reveal_does_not_keep_an_unmounted_menu_alive(cx: &mut TestAppContext) {
    use futures_util::FutureExt;
    struct Host(Option<Entity<Menu>>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.0.clone())
        }
    }
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Host(Some(cx.new(|cx| {
            Menu::from_options(
                "Actions",
                MenuOptions {
                    controller: Some(controller.clone()),
                    ..options()
                },
                window,
                cx,
            )
        })))
    });
    let result = view
        .context()
        .update(|window, cx| controller.open(Default::default(), window, cx));
    view.context()
        .update(|window, cx| window.draw(cx).clear(cx));
    assert!(view.read(|_, _, cx| controller.popup_element(cx).is_some()));
    assert_eq!(
        view.read(|_, _, cx| controller.modal_setting(cx)),
        Some(MenubarModal::Pointer)
    );
    view.root().clone().update(view.context(), |host, cx| {
        host.0 = None;
        cx.notify();
    });
    view.context()
        .update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        result.now_or_never().unwrap().reason,
        PopupResultReason::Unmount
    );
    assert_eq!(view.read(|_, _, cx| controller.modal_setting(cx)), None);
}

#[gpui::test]
fn inline_trigger_focus_and_panel_focus_are_independent(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, options());
    let button = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().focus);
    request_focus(&mut view, &controller, MenuInitialFocus::First);
    let panel = view.read(|_, _, cx| controller.popup_element(cx).unwrap().focus);
    assert_ne!(button, panel);
    for (focus, edge) in [
        (MenuInitialFocus::Last, "a"),
        (MenuInitialFocus::First, "z"),
    ] {
        view.context()
            .update(|window, cx| controller.focus_trigger(window, cx));
        request_focus(&mut view, &controller, MenuInitialFocus::None);
        view.read(|_, window, cx| {
            assert_eq!(controller.trigger_element(cx).unwrap().focus, button);
            assert!(button.is_focused(window));
            assert!(!panel.is_focused(window));
        });
        request_focus(&mut view, &controller, focus);
        check(&mut view, true, Some(edge));
        view.read(|_, window, _| assert!(panel.is_focused(window)));
    }
    view.keys("escape");
    view.settle();
    view.read(|_, window, _| assert!(button.is_focused(window)));
}

#[gpui::test]
fn arrows_on_the_open_button_return_to_the_requested_edge(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, options());
    request_focus(&mut view, &controller, MenuInitialFocus::First);
    for (key, edge) in [("down", "z"), ("up", "a"), ("alt-up", "a")] {
        view.context()
            .update(|window, cx| controller.focus(window, cx));
        view.settle();
        view.keys(key);
        check(&mut view, true, Some(edge));
    }
}

#[gpui::test]
fn pressing_the_open_button_never_chooses_the_highlight(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            on_open_change: Some(Rc::new(|open, details| {
                if !open {
                    assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                    assert!(matches!(
                        details.event,
                        Some(InputEvent::Click(ClickEvent::Keyboard(_)))
                    ));
                }
            })),
            ..options()
        },
    );
    for key in ["enter", "space"] {
        request_focus(&mut view, &controller, MenuInitialFocus::Last);
        view.context()
            .update(|window, cx| controller.focus_trigger(window, cx));
        view.settle();
        view.keys(key);
        view.settle();
        assert!(!controller.is_open());
        view.read(|_, window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            )
        });
    }
}

#[gpui::test]
fn only_the_focused_panel_reports_a_virtual_row(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, options());
    request_focus(&mut view, &controller, MenuInitialFocus::Last);
    for button in [false, true, false] {
        if button {
            view.context()
                .update(|window, cx| controller.focus(window, cx));
        } else {
            request_focus(&mut view, &controller, MenuInitialFocus::Last);
        }
        let tree = view.accessibility_tree().unwrap();
        let focused = tree["gpui_focus"].as_str().unwrap();
        if button {
            assert_eq!(tree["nodes"][focused]["aria"]["role"], "Button");
            assert!(tree["active_descendant_focus"].is_null());
        } else {
            let row = tree["active_descendant_focus"]
                .as_str()
                .unwrap_or_else(|| panic!("missing row {tree}"));
            assert_eq!(tree["nodes"][row]["aria"]["label"], "Later");
        }
    }
}

struct InlineHost {
    before: FocusHandle,
    after: FocusHandle,
    menu: Entity<Menu>,
}

impl Render for InlineHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(div().track_focus(&self.before).child("Before"))
            .child(self.menu.clone())
            .child(div().track_focus(&self.after).child("After"))
    }
}

fn inline_host(cx: &mut TestAppContext, explicit: bool) -> (Mounted<InlineHost>, MenuController) {
    use crate::menu::{MenuContent, MenuContentProps, MenuFinalFocus};
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        let before = cx.focus_handle().tab_stop(true);
        let after = cx.focus_handle().tab_stop(true);
        let menu = cx.new(|cx| {
            Menu::from_options(
                "Actions",
                MenuOptions {
                    controller: Some(controller.clone()),
                    modal: Some(MenubarModal::None),
                    ..options()
                },
                window,
                cx,
            )
            .content(MenuContent::new(
                MenuContentProps {
                    final_focus: explicit.then(|| MenuFinalFocus::Handle(before.clone())),
                    ..Default::default()
                },
                |_| div().w(px(120.)),
            ))
        });
        InlineHost {
            before,
            after,
            menu,
        }
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    (view, controller)
}

#[gpui::test]
fn tab_from_the_open_button_skips_the_popup_without_dismissing(cx: &mut TestAppContext) {
    for backwards in [false, true] {
        let (mut view, controller) = inline_host(cx, false);
        view.context()
            .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        view.settle();
        view.context()
            .update(|window, cx| controller.focus_trigger(window, cx));
        view.settle();
        view.keys(if backwards { "shift-tab" } else { "tab" });
        view.settle();
        assert!(controller.is_open());
        view.read(|host, window, _| {
            let stop = if backwards { &host.before } else { &host.after };
            assert!(stop.is_focused(window));
        });
    }
}

#[gpui::test]
fn inline_outside_return_and_escape_follow_the_live_button_and_final_target(
    cx: &mut TestAppContext,
) {
    for explicit in [false, true] {
        for disabled in [false, true] {
            for outside in [false, true] {
                let (mut view, controller) = inline_host(cx, explicit);
                view.context()
                    .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
                view.settle();
                let menu = view.read(|host, _, _| host.menu.clone());
                menu.update(view.context(), |menu, cx| {
                    menu.set_trigger_disabled(disabled, cx)
                });
                view.settle();
                if disabled {
                    view.context()
                        .update(|window, cx| controller.focus_trigger(window, cx));
                    view.read(|_, window, cx| {
                        assert!(
                            controller
                                .popup_element(cx)
                                .unwrap()
                                .focus
                                .is_focused(window)
                        )
                    });
                }
                if outside {
                    let point = point(px(420.), px(420.));
                    view.context().simulate_mouse_down(
                        point,
                        MouseButton::Left,
                        Default::default(),
                    );
                    view.settle();
                    view.read(|_, window, cx| assert!(window.focused(cx).is_none()));
                    view.context()
                        .simulate_mouse_up(point, MouseButton::Left, Default::default());
                } else {
                    view.keys("escape");
                }
                view.settle();
                assert!(!controller.is_open());
                view.read(|host, window, cx| {
                    let expected = if explicit {
                        host.before.clone()
                    } else if disabled {
                        host.after.clone()
                    } else {
                        controller.trigger_element(cx).unwrap().focus
                    };
                    assert!(
                        expected.is_focused(window),
                        "explicit={explicit} disabled={disabled} outside={outside}"
                    );
                });
            }
        }
    }
}

#[gpui::test]
fn vetoed_direct_opens_leave_focus_on_the_button(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(
        cx,
        MenuOptions {
            on_open_change: Some(Rc::new(|_, details| details.cancel())),
            ..options()
        },
    );
    view.context()
        .update(|window, cx| controller.focus(window, cx));
    view.root()
        .clone()
        .update_in(view.context(), |menu, window, cx| {
            let button = menu.focus_handle(cx);
            menu.open("Actions", window, cx);
            assert!(button.is_focused(window));
            menu.open_at(point(px(20.), px(20.)), window, cx);
            assert!(button.is_focused(window));
        });
    assert!(!controller.is_open());
}
