use super::*;

#[path = "return_fallback_tests.rs"]
mod return_fallback;

fn open(view: &mut Mounted<Fixture>, controller: &MenuController) -> FocusHandle {
    view.context()
        .update(|window, cx| controller.focus_trigger(window, cx));
    let context = view.read(|host, _, _| host.context_area);
    view.keys(if context { "shift-f10" } else { "enter" });
    view.settle();
    assert!(controller.is_open());
    view.read(|_, window, cx| {
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
        controller.trigger_element(cx).unwrap().focus
    })
}

fn down(view: &mut Mounted<Fixture>, at: Point<Pixels>) {
    view.context()
        .simulate_mouse_down(at, MouseButton::Left, Default::default());
    view.settle();
}

fn up(view: &mut Mounted<Fixture>, at: Point<Pixels>) {
    view.context()
        .simulate_mouse_up(at, MouseButton::Left, Default::default());
    view.settle();
}

fn plain() -> Point<Pixels> {
    point(px(420.), px(420.))
}

fn advance(view: &mut Mounted<Fixture>, ms: u64) {
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(ms));
    view.context().run_until_parked();
}

#[gpui::test]
fn outside_space_closes_on_down_and_returns_on_release(cx: &mut TestAppContext) {
    for context in [false, true] {
        for modal in [MenubarModal::None, MenubarModal::Pointer] {
            let (mut view, controller) = fixture(
                cx,
                context,
                MenuOptions {
                    modal: Some(modal),
                    ..options()
                },
            );
            let trigger = open(&mut view, &controller);
            let result = view
                .context()
                .update(|window, cx| controller.open(Default::default(), window, cx));
            down(&mut view, plain());
            assert!(!controller.is_open());
            let result = result.now_or_never().unwrap();
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
            );
            assert_eq!(result.source, ChangeSource::Mouse);
            view.read(|_, w, cx| assert!(w.focused(cx).is_none(), "focus while pressed"));
            up(&mut view, plain());
            view.read(|_, w, _| assert!(trigger.is_focused(w)));
        }
    }
}

#[gpui::test]
fn only_a_targetable_outside_button_skips_final_focus(cx: &mut TestAppContext) {
    for context in [false, true] {
        for modal in [
            MenubarModal::Pointer,
            MenubarModal::None,
            MenubarModal::Full,
        ] {
            let target = cx.update(|cx| cx.focus_handle());
            let (mut view, controller) = fixture_with_target(
                cx,
                context,
                MenuOptions {
                    modal: Some(modal),
                    ..options()
                },
                Some(target.clone()),
            );
            let trigger = open(&mut view, &controller);
            let at = view.part("outside-button").unwrap();
            let hit = modal == MenubarModal::None;
            down(&mut view, at);
            assert!(!controller.is_open());
            let check = |_: &Fixture, w: &Window, cx: &App| {
                assert!(!trigger.is_focused(w));
                assert!(!target.is_focused(w), "final target for {modal:?}");
                assert_eq!(w.focused(cx).is_some(), hit, "{modal:?}");
            };
            view.read(check);
            up(&mut view, at);
            let released = |host: &Fixture, w: &Window, cx: &App| {
                if modal == MenubarModal::Full {
                    assert!(target.is_focused(w));
                } else {
                    check(host, w, cx);
                }
            };
            view.read(released);
            advance(&mut view, 1000);
            view.read(released);
            view.read(|host, _, _| assert_eq!(host.clicks.get(), usize::from(hit)));
            if hit {
                view.keys("space");
                view.read(|host, _, _| assert_eq!(host.clicks.get(), 2));
            }
        }
    }
}

#[gpui::test]
fn a_sheet_returns_focus_after_a_press_on_an_inert_button(cx: &mut TestAppContext) {
    for modal in [
        None,
        Some(MenubarModal::Full),
        Some(MenubarModal::Pointer),
        Some(MenubarModal::None),
    ] {
        let (mut view, controller) = fixture(
            cx,
            false,
            MenuOptions {
                modal,
                presentation: crate::popups::Presentation::Sheet,
                ..options()
            },
        );
        let trigger = open(&mut view, &controller);
        let button = view.part("outside-button").unwrap();
        down(&mut view, button);
        assert!(!controller.is_open());
        view.read(|_, w, _| assert!(!trigger.is_focused(w)));
        up(&mut view, button);
        view.read(|host, w, _| {
            assert_eq!(
                trigger.is_focused(w),
                matches!(modal, None | Some(MenubarModal::Full)),
                "{modal:?}"
            );
            assert_eq!(
                host.clicks.get(),
                usize::from(modal == Some(MenubarModal::None))
            );
        });
    }
}

#[gpui::test]
fn an_inert_menu_cannot_intercept_an_outside_press(cx: &mut TestAppContext) {
    for (first, other_modal) in [
        (true, MenubarModal::None),
        (false, MenubarModal::None),
        (false, MenubarModal::Full),
    ] {
        for (panel, initial_focus) in [(true, true), (false, true), (true, false), (false, false)] {
            let changes = Rc::new(RefCell::new(Vec::new()));
            let config = |name, modal| MenuOptions {
                modal: Some(modal),
                on_open_change: Some(Rc::new({
                    let changes = changes.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.source, ChangeSource::Mouse);
                            changes.borrow_mut().push((name, details.reason));
                        }
                    }
                })),
                ..options()
            };
            let (mut view, root) = fixture(cx, false, config("root", MenubarModal::Full));
            let other = mount_other_with_options(&mut view, config("other", other_modal));
            if initial_focus {
                view.context().update(|w, cx| root.focus_trigger(w, cx));
            }
            for menu in if first {
                [&root, &other]
            } else {
                [&other, &root]
            } {
                view.context()
                    .update(|w, cx| drop(menu.open(Default::default(), w, cx)));
                view.settle();
            }
            let at = view.read(|_, w, cx| {
                let active = root.popup_element(cx).unwrap();
                assert!(active.focus.is_focused(w));
                let target = if panel {
                    other.popup_element(cx)
                } else {
                    other.trigger_element(cx)
                }
                .unwrap();
                assert!(!active.bounds.contains(&target.bounds.center()));
                target.bounds.center()
            });
            down(&mut view, at);
            let order = if first {
                ["other", "root"]
            } else {
                ["root", "other"]
            };
            assert_eq!(
                *changes.borrow(),
                order.map(|name| (name, MenuOpenChangeReason::OutsidePress)),
                "{first} {panel}"
            );
            up(&mut view, at);
            assert!(!root.is_open() && !other.is_open());
            // An eventless open inherits the earlier Menu's return path.
            // Starting on the root button gives both paths the same destination.
            let expected = if first || initial_focus {
                &root
            } else {
                &other
            };
            view.read(|_, w, cx| {
                assert!(
                    expected.trigger_element(cx).unwrap().focus.is_focused(w),
                    "{initial_focus} {first} {other_modal:?} {panel}"
                );
            });
        }
    }
}

fn mount_other(view: &mut Mounted<Fixture>) -> MenuController {
    mount_other_with_options(view, options())
}

fn mount_other_with_options(view: &mut Mounted<Fixture>, options: MenuOptions) -> MenuController {
    let other = create_menu_controller();
    let menu = view.context().update(|window, cx| {
        cx.new(|cx| {
            Menu::from_options(
                "Another menu",
                MenuOptions {
                    controller: Some(other.clone()),
                    ..options
                },
                window,
                cx,
            )
        })
    });
    view.root().clone().update(view.context(), |host, cx| {
        host.other = Some(menu);
        cx.notify();
    });
    view.settle();
    other
}

#[gpui::test]
fn outside_release_uses_the_focused_menus_opening_event_and_return_path(cx: &mut TestAppContext) {
    check_outside_return(cx, false);
    check_outside_return(cx, true);
}

fn check_outside_return(cx: &mut TestAppContext, forwarded: bool) {
    let (mut view, controller) = fixture(
        cx,
        false,
        MenuOptions {
            modal: Some(MenubarModal::None),
            ..options()
        },
    );
    let other = mount_other(&mut view);
    let trigger = open(&mut view, &controller);
    let at = view.read(|_, _, cx| other.trigger_element(cx).unwrap().bounds.center());
    view.context().update(|window, cx| {
        drop(other.open(
            crate::menu::MenuOpenOptions {
                event: forwarded.then(forwarded_key),
                ..Default::default()
            },
            window,
            cx,
        ))
    });
    view.settle();
    let top = view.read(|_, window, cx| {
        assert!(controller.is_open() && other.is_open());
        assert!(other.popup_element(cx).unwrap().focus.is_focused(window));
        other.trigger_element(cx).unwrap().focus
    });
    down(&mut view, plain());
    assert!(!controller.is_open() && !other.is_open());
    up(&mut view, plain());
    view.read(|_, w, _| {
        assert_eq!(trigger.is_focused(w), !forwarded);
        assert_eq!(top.is_focused(w), forwarded);
    });
    open(&mut view, &controller);
    down(&mut view, at);
    up(&mut view, at);
    assert!(other.is_open());
    view.read(|_, w, cx| assert!(other.popup_element(cx).unwrap().focus.is_focused(w)));
}

#[gpui::test]
fn outside_release_preserves_moved_focus_and_checks_the_reopened_panel(cx: &mut TestAppContext) {
    for destination in ["same", "other", "page", "release"] {
        let target = cx.update(|cx| cx.focus_handle());
        let (mut view, controller) =
            fixture_with_content(cx, false, options(), Some(target.clone()), true);
        open(&mut view, &controller);
        down(&mut view, plain());
        view.read(|_, w, _| assert!(!target.is_focused(w)));
        let expected = match destination {
            "page" => {
                let page = view.read(|host, _, _| host.before.clone());
                view.context().update(|window, cx| page.focus(window, cx));
                page
            }
            "release" => view.read(|host, _, _| host.before.clone()),
            "other" => {
                let other = mount_other(&mut view);
                view.context()
                    .update(|window, cx| drop(other.open(Default::default(), window, cx)));
                view.settle();
                view.read(|_, window, cx| {
                    let focus = other.popup_element(cx).unwrap().focus;
                    assert!(focus.is_focused(window));
                    focus
                })
            }
            _ => {
                open(&mut view, &controller);
                target
            }
        };
        let release = if destination == "release" {
            view.part("take-focus-on-up").unwrap()
        } else {
            plain()
        };
        up(&mut view, release);
        view.read(|_, w, _| assert!(expected.is_focused(w), "{destination}"));
        assert_eq!(controller.is_open(), destination == "same");
    }
}

#[gpui::test]
fn outside_release_distinguishes_reversed_exit_from_remounted_content(cx: &mut TestAppContext) {
    for presentation in [
        crate::popups::Presentation::Popover,
        crate::popups::Presentation::Sheet,
    ] {
        for (keep, exit_ms, wait_ms, returns) in [
            (false, 0, 0, false),
            (false, 320, 100, true),
            (false, 320, 550, false),
            (true, 320, 550, true),
        ] {
            let (mut view, controller) = fixture_with_content(
                cx,
                false,
                MenuOptions {
                    modal: Some(MenubarModal::Full),
                    presentation,
                    exit_duration: Duration::from_millis(exit_ms),
                    ..options()
                },
                None,
                keep,
            );
            let trigger = open(&mut view, &controller);
            let button = view.part("outside-button").unwrap();
            down(&mut view, button);
            assert!(!controller.is_open());
            advance(&mut view, wait_ms);
            open(&mut view, &controller);
            up(&mut view, button);
            view.read(|host, w, cx| {
                assert_eq!(
                    trigger.is_focused(w),
                    returns,
                    "{presentation:?} {keep} {exit_ms} {wait_ms}"
                );
                assert_eq!(
                    controller.popup_element(cx).unwrap().focus.is_focused(w),
                    !returns
                );
                assert_eq!(host.clicks.get(), 0);
            });
            assert!(controller.is_open());
        }
    }
}

#[gpui::test]
fn outside_return_starts_at_owner_close_and_waits_for_release_or_timeout(cx: &mut TestAppContext) {
    for (release_before_close, frozen) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let target = cx.update(|cx| cx.focus_handle());
        let veto = Rc::new(Cell::new(true));
        let (mut view, controller) = fixture_with_target(
            cx,
            true,
            MenuOptions {
                open: Some(false),
                modal: frozen.then_some(MenubarModal::Full),
                on_open_change: Some(Rc::new({
                    let veto = veto.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::OutsidePress);
                            if veto.replace(false) {
                                details.cancel()
                            }
                        }
                    }
                })),
                ..options()
            },
            Some(target.clone()),
        );
        let menu = view.read(|host, _, _| host.menu.clone());
        view.context()
            .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(true, cx)
        });
        view.settle();
        let at = if frozen {
            view.part("outside-button").unwrap()
        } else {
            plain()
        };
        down(&mut view, at);
        assert!(!veto.get());
        up(&mut view, at);
        advance(&mut view, 1000);
        assert!(controller.is_open());
        view.read(|host, w, cx| assert!(host.menu.read(cx).focus.is_focused(w)));
        down(&mut view, at);
        if release_before_close {
            up(&mut view, at);
        }
        advance(&mut view, 500);
        assert!(controller.is_open());
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(false, cx)
        });
        view.context().run_until_parked();
        assert!(!controller.is_open());
        advance(&mut view, 999);
        view.read(|_, w, _| assert!(!target.is_focused(w)));
        if release_before_close {
            advance(&mut view, 1);
        } else {
            up(&mut view, at);
        }
        view.read(|_, w, _| assert!(target.is_focused(w)));
    }
}

#[gpui::test]
fn outside_release_skips_a_removed_final_target_and_deactivation_cancels_return(
    cx: &mut TestAppContext,
) {
    for deactivate in [false, true] {
        let target = cx.update(|cx| cx.focus_handle());
        let (mut view, controller) =
            fixture_with_target(cx, false, options(), Some(target.clone()));
        let trigger = open(&mut view, &controller);
        down(&mut view, plain());
        if deactivate {
            view.context().deactivate_window();
            view.settle();
            view.context().update(|w, _| w.activate_window());
        } else {
            view.root().clone().update(view.context(), |host, cx| {
                host.after = cx.focus_handle();
                cx.notify();
            });
        }
        view.settle();
        view.read(|_, w, _| assert_eq!(target.is_rendered(w), deactivate));
        up(&mut view, plain());
        advance(&mut view, 1000);
        view.read(|_, w, _| {
            assert!(!target.is_focused(w));
            assert_eq!(trigger.is_focused(w), !deactivate);
        });
    }
}

#[gpui::test]
fn outside_tap_returns_focus_on_delivery(cx: &mut TestAppContext) {
    for context in [false, true] {
        let (mut view, controller) = fixture(cx, context, options());
        let trigger = open(&mut view, &controller);
        for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
            assert!(controller.is_open());
            view.context().simulate_event(gpui::TouchEvent {
                id: gpui::TouchId(1),
                phase,
                position: plain(),
                ..Default::default()
            });
        }
        assert!(!controller.is_open());
        view.read(|_, w, _| assert!(trigger.is_focused(w)));
    }
}

#[gpui::test]
fn consumed_press_recognizes_native_fields_only_while_mounted(cx: &mut TestAppContext) {
    let (mut view, controller) = fixture(cx, false, options());
    let fields = |view: &mut Mounted<Fixture>, show| {
        view.root().clone().update(view.context(), |host, cx| {
            host.fields = show;
            cx.notify();
        });
        view.settle();
    };
    fields(&mut view, true);
    let mut at = plain();
    for selector in ["single", "multi"] {
        let trigger = open(&mut view, &controller);
        at = view.part(selector).unwrap();
        down(&mut view, at);
        assert!(!controller.is_open());
        up(&mut view, at);
        view.read(|_, w, cx| {
            assert!(!trigger.is_focused(w), "{selector}");
            assert!(w.focused(cx).is_none());
        });
    }
    fields(&mut view, false);
    let trigger = open(&mut view, &controller);
    down(&mut view, at);
    up(&mut view, at);
    view.read(|_, w, _| assert!(trigger.is_focused(w)));
}

#[gpui::test]
fn held_child_receives_outside_presses_only_while_attached(cx: &mut TestAppContext) {
    for presentation in [
        crate::popups::Presentation::Popover,
        crate::popups::Presentation::Sheet,
    ] {
        check_held_child(cx, presentation);
    }
}

fn check_held_child(cx: &mut TestAppContext, presentation: crate::popups::Presentation) {
    use MenuOpenChangeReason::{AnchorHidden, OutsidePress, ParentClose, TriggerPress};

    for keep in [false, true] {
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            let events = Rc::new(RefCell::new(Vec::new()));
            let child = MenuItem::submenu(
                "more",
                "More",
                vec![MenuItem::action("save", "Save").into()],
            )
            .on_submenu_open_change({
                let events = events.clone();
                move |_, details| {
                    events.borrow_mut().push(details.reason);
                    details.cancel();
                }
            });
            let (mut view, root) = fixture_with_content(
                cx,
                false,
                MenuOptions {
                    open: Some(false),
                    modal: Some(modal),
                    exit_duration: Duration::from_millis(500),
                    presentation,
                    items: vec![child.into()],
                    on_open_change: Some(Rc::new({
                        let events = events.clone();
                        move |_, details| events.borrow_mut().push(details.reason)
                    })),
                    ..Default::default()
                },
                None,
                keep,
            );
            let menu = view.read(|host, _, _| host.menu.clone());
            menu.update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["Detached menu", "more"], true, cx));
            });
            view.settle();
            let trigger = view.read(|_, _, cx| root.trigger_element(cx).unwrap().bounds.center());
            let outside = view.part("outside-button").unwrap();
            let press = |view: &mut Mounted<Fixture>, point, bound: bool| {
                let clicks = view.read(|host, _, _| host.clicks.get());
                down(view, point);
                up(view, point);
                let consumed = bound && modal != MenubarModal::None;
                let mut expected = Vec::new();
                if bound {
                    expected.push(OutsidePress);
                }
                if point == trigger && !consumed {
                    expected.push(TriggerPress);
                }
                assert_eq!(
                    events.take(),
                    expected,
                    "keep={keep}, modal={modal:?}, bound={bound}"
                );
                view.read(|host, _, _| {
                    assert_eq!(
                        host.clicks.get(),
                        clicks + usize::from(point == outside && !consumed)
                    )
                });
                assert!(!root.is_open());
            };
            press(&mut view, outside, keep);
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(true, cx)
            });
            view.settle();
            let item = view.part("menu-item-1").unwrap();
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            view.settle();
            assert_eq!(events.take(), [ParentClose]);
            press(&mut view, item, true);
            press(&mut view, outside, true);
            advance(&mut view, 600);
            view.settle();
            if presentation == crate::popups::Presentation::Popover {
                assert_eq!(events.take(), [AnchorHidden]);
            }
            press(&mut view, outside, keep);
            press(&mut view, trigger, keep);
            menu.update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["Detached menu", "more"], false, cx));
            });
            view.settle();
            press(&mut view, outside, false);
        }
    }
}

#[gpui::test]
fn held_popover_acceptance_settles_once_and_releases_the_next_press(cx: &mut TestAppContext) {
    use MenuOpenChangeReason::{AnchorHidden, OutsidePress, ParentClose};
    for controlled in [false, true] {
        for settled in [false, true] {
            let reasons = Rc::new(RefCell::new(Vec::new()));
            let item = MenuItem::submenu(
                "more",
                "More",
                vec![MenuItem::action("save", "Save").into()],
            )
            .on_submenu_open_change({
                let reasons = reasons.clone();
                move |open, details| {
                    if open {
                        return;
                    }
                    reasons.borrow_mut().push(details.reason);
                    if details.reason == OutsidePress {
                        assert_eq!(details.source, ChangeSource::Mouse);
                        assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                    } else {
                        details.cancel();
                    }
                }
            });
            let (mut view, root) = fixture_with_content(
                cx,
                false,
                MenuOptions {
                    presentation: crate::popups::Presentation::Popover,
                    modal: Some(MenubarModal::Pointer),
                    items: vec![item.into()],
                    exit_duration: Duration::from_millis(500),
                    ..Default::default()
                },
                None,
                true,
            );
            let trigger = open(&mut view, &root);
            let path = &["Detached menu", "more"];
            let (child, menu) =
                view.read(|host, _, cx| (root.submenu(path, cx).unwrap(), host.menu.clone()));
            let result = view
                .context()
                .update(|window, cx| child.open(Default::default(), window, cx));
            view.settle();
            assert!(child.is_open());
            if controlled {
                menu.update(view.context(), |menu, cx| {
                    assert!(menu.set_controlled_submenu_open(path, true, cx))
                });
            }
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            view.settle();
            assert_eq!(reasons.take(), [ParentClose]);
            if settled {
                advance(&mut view, 600);
                view.settle();
                assert_eq!(reasons.take(), [AnchorHidden]);
            }
            let at = view.part("outside-button").unwrap();
            down(&mut view, at);
            assert_eq!(reasons.take(), [OutsidePress]);
            assert_eq!(child.is_open(), controlled);
            if controlled {
                menu.update(view.context(), |menu, cx| {
                    assert!(menu.set_controlled_submenu_open(path, false, cx))
                });
                view.settle();
            }
            let result = result.now_or_never().unwrap();
            assert_eq!(result.reason, PopupResultReason::Closed(OutsidePress));
            assert_eq!(result.source, ChangeSource::Mouse);
            assert!(result.return_value.is_none());
            up(&mut view, at);
            view.read(|host, window, _| {
                assert!(trigger.is_focused(window));
                assert_eq!(host.clicks.get(), 0);
            });
            down(&mut view, at);
            up(&mut view, at);
            assert!(reasons.take().is_empty());
            view.read(|host, window, _| {
                assert!(!trigger.is_focused(window));
                assert_eq!(host.clicks.get(), 1);
            });
        }
    }
}

#[gpui::test]
fn a_held_grandchild_can_accept_parent_close_after_vetoing_the_press(cx: &mut TestAppContext) {
    use MenuOpenChangeReason::{OutsidePress, ParentClose};
    for settled in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let grand = MenuItem::submenu(
            "grand",
            "Grand",
            vec![MenuItem::action("save", "Save").into()],
        )
        .on_submenu_open_change({
            let events = events.clone();
            move |open, details| {
                if !open {
                    if details.source == ChangeSource::Mouse {
                        events.borrow_mut().push(details.reason);
                    }
                    if details.source != ChangeSource::Mouse || details.reason != ParentClose {
                        details.cancel();
                    }
                }
            }
        });
        let child = MenuItem::submenu("child", "Child", vec![grand.into()]);
        let (mut view, root) = fixture_with_content(
            cx,
            false,
            MenuOptions {
                open: Some(true),
                presentation: crate::popups::Presentation::Popover,
                modal: Some(MenubarModal::Pointer),
                items: vec![child.into()],
                exit_duration: Duration::from_millis(500),
                ..Default::default()
            },
            None,
            true,
        );
        let (menu, grand) = view.read(|host, _, cx| {
            (
                host.menu.clone(),
                root.submenu(&["Detached menu", "child", "grand"], cx)
                    .unwrap(),
            )
        });
        menu.update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(&["Detached menu", "child"], true, cx));
        });
        view.settle();
        let result = view
            .context()
            .update(|w, cx| grand.open(Default::default(), w, cx));
        view.settle();
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(false, cx)
        });
        view.settle();
        if settled {
            advance(&mut view, 600);
            view.settle();
        }
        assert!(grand.is_open());
        let closed = Rc::new(Cell::new(false));
        let _watch = view.context().update(|_, cx| {
            let closed = closed.clone();
            let grand = grand.clone();
            cx.observe(&menu, move |_, _| closed.set(!grand.is_open()))
        });
        down(&mut view, plain());
        assert_eq!(events.take(), [OutsidePress, ParentClose]);
        let result = result.now_or_never().unwrap();
        assert_eq!(result.reason, PopupResultReason::Closed(ParentClose));
        assert_eq!(result.source, ChangeSource::Mouse);
        assert!(!grand.is_open());
        assert!(
            closed.get(),
            "observers missed the accepted close, settled={settled}"
        );
        up(&mut view, plain());
    }
}

#[gpui::test]
fn uncontrolled_grandchild_can_accept_escape_without_focusing_inert_rows(cx: &mut TestAppContext) {
    use MenuOpenChangeReason::EscapeKey;
    for presentation in [
        crate::popups::Presentation::Popover,
        crate::popups::Presentation::Sheet,
    ] {
        for settled in [false, true] {
            let grand = MenuItem::submenu(
                "grand",
                "Grand",
                vec![MenuItem::action("save", "Save").into()],
            )
            .on_submenu_open_change(|open, details| {
                if !open && details.reason != EscapeKey {
                    details.cancel();
                }
            });
            let child = MenuItem::submenu("child", "Child", vec![grand.into()]);
            let (mut view, root) = fixture_with_content(
                cx,
                false,
                MenuOptions {
                    open: Some(true),
                    presentation,
                    modal: Some(MenubarModal::None),
                    items: vec![child.into()],
                    exit_duration: Duration::from_millis(500),
                    ..Default::default()
                },
                None,
                true,
            );
            let (menu, grand, trigger) = view.read(|host, _, cx| {
                (
                    host.menu.clone(),
                    root.submenu(&["Detached menu", "child", "grand"], cx)
                        .unwrap(),
                    root.trigger_element(cx).unwrap().focus,
                )
            });
            menu.update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["Detached menu", "child"], true, cx));
            });
            view.settle();
            let result = view
                .context()
                .update(|w, cx| grand.open(Default::default(), w, cx));
            view.settle();
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            view.settle();
            if settled {
                advance(&mut view, 600);
            }
            assert!(grand.is_open());
            view.read(|_, w, _| assert!(trigger.is_focused(w)));
            view.keys("escape");
            assert!(!grand.is_open());
            let result = result.now_or_never().unwrap();
            assert_eq!(result.reason, PopupResultReason::Closed(EscapeKey));
            assert_eq!(result.source, ChangeSource::Keyboard);
            view.read(|_, w, cx| {
                assert!(trigger.is_focused(w));
                assert!(menu.read(cx).active.is_none());
            });
        }
    }
}

mod nested {
    use super::*;
    use crate::popups::Presentation;
    use MenuOpenChangeReason::{EscapeKey, ItemPress, OutsidePress, ParentClose, TriggerPress};

    type Details = crate::kernel::ChangeDetails<MenuOpenChangeReason, InputEvent>;
    type Request = (&'static str, bool, MenuOpenChangeReason);
    const GRAND: Request = ("grand", false, OutsidePress);
    const SIBLING: Request = ("sibling", false, OutsidePress);
    const ROOT: Request = ("root", false, OutsidePress);

    struct Tree {
        view: Mounted<Fixture>,
        root: MenuController,
        events: Rc<RefCell<Vec<Request>>>,
    }

    impl Tree {
        fn new(cx: &mut TestAppContext, modal: MenubarModal, keep: [bool; 2], veto: bool) -> Self {
            Self::with_presentation(cx, modal, keep, veto, Presentation::Sheet)
        }

        fn with_presentation(
            cx: &mut TestAppContext,
            modal: MenubarModal,
            [root_keep, child_keep]: [bool; 2],
            veto: bool,
            presentation: Presentation,
        ) -> Self {
            let events = Rc::new(RefCell::new(Vec::new()));
            let record = |name: &'static str| {
                let events = events.clone();
                move |open: bool, details: &mut Details| {
                    events.borrow_mut().push((name, open, details.reason));
                    match details.reason {
                        EscapeKey => {
                            assert_eq!(details.source, ChangeSource::Keyboard);
                            assert!(
                                matches!(&details.event, Some(InputEvent::Key(key)) if key.keystroke.key == "escape")
                            );
                            if veto {
                                details.cancel();
                            }
                        }
                        OutsidePress => {
                            assert_eq!(details.source, ChangeSource::Mouse);
                            assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                            if veto {
                                details.cancel();
                            }
                        }
                        ParentClose => {
                            assert!(details.event.is_none());
                            if veto && name == "grand" {
                                details.cancel();
                            }
                        }
                        TriggerPress | ItemPress => {
                            assert_eq!(details.source, ChangeSource::Mouse);
                            if name == "root" && details.reason == TriggerPress {
                                assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                            } else {
                                assert!(matches!(details.event, Some(InputEvent::Click(_))));
                            }
                        }
                        MenuOpenChangeReason::AnchorHidden
                        | MenuOpenChangeReason::SubmenuSwitch => {
                            assert_eq!(details.source, ChangeSource::Programmatic);
                            assert!(details.event.is_none());
                        }
                        other => panic!("unexpected request from {name}: {other:?}"),
                    }
                }
            };
            let sub = |name, item| {
                MenuItem::submenu(name, name, vec![MenuItem::action(item, item).into()])
                    .on_submenu_open_change(record(name))
            };
            let child = MenuItem::submenu("child", "Child", vec![sub("grand", "Save").into()])
                .submenu_keep_mounted(child_keep)
                .on_submenu_open_change(record("child"));
            let (view, root) = fixture_with_content(
                cx,
                false,
                MenuOptions {
                    open: Some(false),
                    modal: Some(modal),
                    presentation,
                    exit_duration: Duration::from_millis(500),
                    on_open_change: Some(Rc::new({
                        let root = record("root");
                        move |open, details| root(open, details)
                    })),
                    items: vec![
                        MenuItem::action("root", "Root").into(),
                        child.into(),
                        sub("sibling", "Print").into(),
                    ],
                    ..Default::default()
                },
                None,
                root_keep,
            );
            Self { view, root, events }
        }

        fn mount_other(&mut self) -> MenuController {
            mount_other_with_options(
                &mut self.view,
                MenuOptions {
                    modal: Some(MenubarModal::None),
                    on_open_change: Some(Rc::new({
                        let events = self.events.clone();
                        move |open, details| {
                            if !open {
                                events.borrow_mut().push(("other", open, details.reason));
                            }
                        }
                    })),
                    ..options()
                },
            )
        }

        fn write(&mut self, key: &str, open: bool) {
            let menu = self.view.read(|host, _, _| host.menu.clone());
            menu.update(self.view.context(), |menu, cx| {
                if key == "root" {
                    menu.set_controlled_open(open, cx);
                } else {
                    let path: &[&str] = if key == "grand" {
                        &["Detached menu", "child", key]
                    } else {
                        &["Detached menu", key]
                    };
                    assert!(menu.set_controlled_submenu_open(path, open, cx));
                }
            });
            self.view.settle();
        }

        fn press(&mut self, part: &'static str) -> Vec<Request> {
            let at = if part == "trigger" {
                self.view
                    .read(|_, _, cx| self.root.trigger_element(cx).unwrap().bounds.center())
            } else {
                self.view.part(part).unwrap()
            };
            down(&mut self.view, at);
            up(&mut self.view, at);
            self.events.take()
        }

        fn expect_focus(&mut self, item: &str) {
            self.view.read(|host, window, cx| {
                assert!(
                    self.root
                        .popup_element(cx)
                        .unwrap()
                        .focus
                        .is_focused(window)
                );
                assert_eq!(
                    host.menu.read(cx).highlighted().unwrap().value.as_ref(),
                    item
                );
            });
        }

        fn outside(&mut self, requests: &[Request], consumed: bool) {
            let clicks = self.view.read(|host, _, _| host.clicks.get());
            assert_eq!(self.press("outside-button"), requests);
            self.view
                .read(|host, _, _| assert_eq!(host.clicks.get(), clicks + usize::from(!consumed)));
        }

        fn page_focus(&mut self) -> FocusHandle {
            let focus = self.view.read(|host, _, _| host.after.clone());
            self.view.context().update(|w, cx| focus.focus(w, cx));
            focus
        }

        fn point_at(&mut self, panel: &MenuController) {
            let at = self
                .view
                .read(|_, _, cx| panel.popup_element(cx).unwrap().bounds.center());
            for position in [at - point(px(5.), px(0.)), at] {
                self.view
                    .context()
                    .simulate_mouse_move(position, None, Default::default());
            }
            self.view.settle();
        }

        fn modes(&mut self) -> [Option<&'static str>; 5] {
            self.view.read(|host, _, cx| {
                let menu = host.menu.read(cx);
                let mode = |path: &[&str]| {
                    let row = menu.action_row(path).unwrap();
                    menu.content_state(Child(row)).modality
                };
                [
                    menu.content_state(PanelId::Root).modality,
                    mode(&["Detached menu", "child"]),
                    mode(&["Detached menu", "child", "grand"]),
                    mode(&["Detached menu", "sibling"]),
                    host.other
                        .as_ref()
                        .and_then(|other| other.read(cx).content_state(PanelId::Root).modality),
                ]
            })
        }

        fn escape(&mut self, expected: &[Request]) {
            self.events.take();
            let result = self.view.context().update(|w, cx| {
                w.dispatch_event(
                    gpui::PlatformInput::KeyDown(KeyDownEvent {
                        keystroke: gpui::Keystroke::parse("escape").unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    cx,
                )
            });
            self.view.settle();
            assert_eq!(self.events.take(), expected);
            assert_eq!(result.propagate, expected.is_empty());
            assert_eq!(result.default_prevented, !expected.is_empty());
        }
    }

    const GRAND_ESCAPE: Request = ("grand", false, EscapeKey);
    const CHILD_ESCAPE: Request = ("child", false, EscapeKey);
    const OTHER_ESCAPE: Request = ("other", false, EscapeKey);

    const P: Option<&str> = Some("pointer");
    const K: Option<&str> = Some("keyboard");

    #[gpui::test]
    fn a_full_menu_shields_the_page_through_child_opens_but_releases_it_on_root_exit(
        cx: &mut TestAppContext,
    ) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            let mut t =
                Tree::with_presentation(cx, MenubarModal::Full, [true; 2], true, presentation);
            let other = t.mount_other();
            t.write("root", true);
            t.view
                .context()
                .update(|w, cx| drop(other.open(Default::default(), w, cx)));
            t.view.settle();
            t.write("child", true);
            t.write("grand", true);
            let (grand, blocked) = t.view.read(|_, _, cx| {
                (
                    t.root
                        .submenu(&["Detached menu", "child", "grand"], cx)
                        .unwrap(),
                    other.popup_element(cx).unwrap().focus,
                )
            });
            t.view
                .context()
                .update(|w, cx| grand.focus_trigger_item(w, cx));
            t.view.settle();
            t.expect_focus("grand");
            t.view.context().update(|w, cx| blocked.focus(w, cx));
            t.view.settle();
            t.expect_focus("grand");
            t.write("root", false);
            assert!(grand.is_open());
            t.view.context().update(|w, cx| blocked.focus(w, cx));
            t.view.settle();
            t.view
                .context()
                .update(|w, cx| grand.focus_trigger_item(w, cx));
            t.view.settle();
            t.view.read(|_, w, _| assert!(blocked.is_focused(w)));
            t.write("root", true);
            t.view.read(|_, w, cx| assert!(w.focused(cx).is_none()));
            t.view
                .context()
                .update(|w, cx| grand.focus_trigger_item(w, cx));
            t.view.settle();
            t.expect_focus("grand");
        }
    }

    #[gpui::test]
    fn inert_descendants_keep_their_input_until_the_ancestor_shows_again(cx: &mut TestAppContext) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            let mut t =
                Tree::with_presentation(cx, MenubarModal::None, [true; 2], true, presentation);
            for key in ["root", "child", "grand"] {
                t.write(key, true);
            }
            let grand = t.view.read(|_, _, cx| {
                t.root
                    .submenu(&["Detached menu", "child", "grand"], cx)
                    .unwrap()
            });
            t.point_at(&grand);
            assert_eq!(t.modes(), [P, P, P, None, None]);
            t.write("root", false);
            t.page_focus();
            t.escape(&[GRAND_ESCAPE]);
            assert_eq!(t.modes(), [P, P, P, None, None]);
            t.view.context().update(|w, cx| t.root.focus_trigger(w, cx));
            t.escape(&[GRAND_ESCAPE]);
            assert_eq!(t.modes(), [K, P, P, None, None]);
            advance(&mut t.view, 600);
            t.escape(&[GRAND_ESCAPE]);
            assert_eq!(t.modes(), [None, P, P, None, None]);
            t.write("root", true);
            assert_eq!(t.modes(), [K, K, K, None, None]);
            t.point_at(&grand);
            t.write("child", false);
            assert_eq!(t.modes(), [P, None, P, None, None]);
            t.write("child", true);
            assert_eq!(t.modes(), [P, K, K, None, None]);
        }
    }

    #[gpui::test]
    fn escape_tracks_only_the_original_menu_across_interleaved_layers(cx: &mut TestAppContext) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            for between in [true, false] {
                let mut t =
                    Tree::with_presentation(cx, MenubarModal::None, [true; 2], true, presentation);
                let other = t.mount_other();
                t.write("root", true);
                let open_child = |t: &mut Tree| {
                    t.write("sibling", true);
                    let child = t.view.read(|_, _, cx| {
                        t.root.submenu(&["Detached menu", "sibling"], cx).unwrap()
                    });
                    t.point_at(&child);
                };
                if !between {
                    open_child(&mut t);
                }
                t.view
                    .context()
                    .update(|w, cx| drop(other.open(Default::default(), w, cx)));
                t.view.settle();
                t.point_at(&other);
                if between {
                    open_child(&mut t);
                }
                assert_eq!(t.modes(), [P, None, None, P, P]);
                if between {
                    t.view.context().update(|w, cx| other.focus_trigger(w, cx));
                    t.escape(&[("sibling", false, EscapeKey)]);
                    assert_eq!(t.modes(), [P, None, None, P, K]);
                    t.expect_focus("sibling");
                    t.escape(&[("sibling", false, EscapeKey)]);
                    assert_eq!(t.modes(), [K, None, None, K, K]);
                } else {
                    t.view.context().update(|w, cx| t.root.focus_trigger(w, cx));
                    t.escape(&[OTHER_ESCAPE]);
                    assert_eq!(t.modes(), [K, None, None, P, None]);
                }
            }
        }
    }

    #[gpui::test]
    fn sibling_escape_observes_the_key_path_before_opener_focus_moves(cx: &mut TestAppContext) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            let mut t =
                Tree::with_presentation(cx, MenubarModal::None, [true, false], false, presentation);
            t.write("root", true);
            for name in ["child", "sibling"] {
                t.write(name, true);
                let sub = t
                    .view
                    .read(|_, _, cx| t.root.submenu(&["Detached menu", name], cx).unwrap());
                t.point_at(&sub);
            }
            t.page_focus();
            t.escape(&[
                ("sibling", false, EscapeKey),
                ("child", false, MenuOpenChangeReason::SubmenuSwitch),
            ]);
            assert_eq!(t.modes(), [P, P, None, P, None]);
            t.escape(&[CHILD_ESCAPE]);
            if presentation == Presentation::Popover {
                assert_eq!(t.modes(), [K, P, None, K, None]);
            } else {
                assert_eq!(t.modes(), [P, P, None, P, None]);
            }
        }
    }

    #[gpui::test]
    fn escape_checks_the_immediate_parent_even_under_an_inert_root(cx: &mut TestAppContext) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            for keep in [false, true] {
                for veto in [false, true] {
                    let mut t = Tree::with_presentation(
                        cx,
                        MenubarModal::None,
                        [keep, true],
                        veto,
                        presentation,
                    );
                    for key in ["root", "child", "grand"] {
                        t.write(key, true);
                    }
                    let grand = t.view.read(|_, _, cx| {
                        t.root
                            .submenu(&["Detached menu", "child", "grand"], cx)
                            .unwrap()
                    });
                    let result = t
                        .view
                        .context()
                        .update(|w, cx| grand.open(Default::default(), w, cx));
                    t.write("root", false);
                    let page = t.page_focus();
                    t.escape(&[GRAND_ESCAPE]);
                    t.escape(if veto { &[GRAND_ESCAPE] } else { &[] });
                    advance(&mut t.view, 600);
                    t.escape(if keep && veto { &[GRAND_ESCAPE] } else { &[] });
                    t.view.read(|host, w, cx| {
                        assert!(page.is_focused(w));
                        assert!(host.menu.read(cx).active.is_none());
                    });
                    if keep && !veto {
                        t.write("grand", false);
                        let result = result.now_or_never().unwrap();
                        // Losing the popover anchor at exit completion makes
                        // a later proposal before the owner writes false.
                        let (reason, source) = if presentation == Presentation::Popover {
                            (
                                MenuOpenChangeReason::AnchorHidden,
                                ChangeSource::Programmatic,
                            )
                        } else {
                            (EscapeKey, ChangeSource::Keyboard)
                        };
                        assert_eq!(result.reason, PopupResultReason::Closed(reason));
                        assert_eq!(result.source, source);
                    }
                }
            }
        }
    }

    #[gpui::test]
    fn escape_resets_on_direct_parent_change_but_not_root_reversal(cx: &mut TestAppContext) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            let mut t =
                Tree::with_presentation(cx, MenubarModal::None, [true; 2], false, presentation);
            for key in ["root", "child", "grand"] {
                t.write(key, true);
            }
            t.write("root", false);
            t.page_focus();
            t.escape(&[GRAND_ESCAPE]);
            t.write("root", true);
            t.escape(&[("grand", false, ParentClose), CHILD_ESCAPE]);
            t.expect_focus("child");
            t.write("child", false);
            t.escape(&[("root", false, EscapeKey)]);
            t.write("child", true);
            t.escape(&[GRAND_ESCAPE]);
            t.expect_focus("grand");
        }
    }

    #[gpui::test]
    fn interleaved_escape_respects_focused_parent_and_window_order(cx: &mut TestAppContext) {
        for presentation in [Presentation::Popover, Presentation::Sheet] {
            for reset in [true, false] {
                let mut t =
                    Tree::with_presentation(cx, MenubarModal::None, [true; 2], false, presentation);
                let other = t.mount_other();
                t.write("root", true);
                t.view
                    .context()
                    .update(|w, cx| drop(other.open(Default::default(), w, cx)));
                t.view.settle();
                t.write("child", true);
                t.page_focus();
                t.escape(&[CHILD_ESCAPE]);
                t.expect_focus("child");
                if reset {
                    t.page_focus();
                    t.escape(&[OTHER_ESCAPE]);
                }
                t.escape(&[("child", false, ParentClose), ("root", false, EscapeKey)]);
                t.write("root", false);
                if !reset {
                    t.escape(&[OTHER_ESCAPE]);
                }
                t.escape(&[]);
            }
        }
    }

    #[gpui::test]
    fn sibling_escape_uses_window_order_until_the_parent_gets_focus(cx: &mut TestAppContext) {
        use MenuOpenChangeReason::SubmenuSwitch;
        const SIBLING_ESCAPE: Request = ("sibling", false, EscapeKey);
        const SWITCH: Request = ("child", false, SubmenuSwitch);
        for presentation in [Presentation::Sheet, Presentation::Popover] {
            for first in ["child", "sibling"] {
                let mut t =
                    Tree::with_presentation(cx, MenubarModal::None, [true; 2], false, presentation);
                let last = if first == "child" { "sibling" } else { "child" };
                for key in ["root", first, last] {
                    t.write(key, true);
                }
                let result = t.view.context().update(|window, cx| {
                    t.root.submenu(&["Detached menu", last], cx).unwrap().open(
                        crate::menu::MenuOpenOptions {
                            focus: MenuInitialFocus::None,
                            ..Default::default()
                        },
                        window,
                        cx,
                    )
                });
                let page = t.page_focus();
                if last == "sibling" {
                    t.escape(&[SIBLING_ESCAPE, SWITCH]);
                } else {
                    t.escape(&[CHILD_ESCAPE]);
                }
                if presentation == Presentation::Sheet {
                    t.view.read(|_, w, _| assert!(page.is_focused(w)));
                } else {
                    t.expect_focus(last);
                }
                let (reason, source) = if first == "child" {
                    t.escape(&[CHILD_ESCAPE]);
                    (EscapeKey, ChangeSource::Keyboard)
                } else if presentation == Presentation::Sheet {
                    t.escape(&[SIBLING_ESCAPE, SWITCH]);
                    (SubmenuSwitch, ChangeSource::Programmatic)
                } else {
                    t.escape(&[("child", false, ParentClose), ("root", false, EscapeKey)]);
                    (ParentClose, ChangeSource::Keyboard)
                };
                t.write(last, false);
                let result = result.now_or_never().unwrap();
                assert_eq!(result.reason, PopupResultReason::Closed(reason));
                assert_eq!(result.source, source);
                t.write(last, true);
                t.page_focus();
                if last == "sibling" {
                    t.escape(&[SIBLING_ESCAPE, SWITCH]);
                } else {
                    t.escape(&[CHILD_ESCAPE]);
                }
            }
        }
    }

    #[gpui::test]
    fn reversing_exit_rearms_the_child_above_a_newer_menu(cx: &mut TestAppContext) {
        for presentation in [Presentation::Sheet, Presentation::Popover] {
            for modal in [
                MenubarModal::None,
                MenubarModal::Pointer,
                MenubarModal::Full,
            ] {
                let mut t = Tree::with_presentation(cx, modal, [true; 2], false, presentation);
                let other = t.mount_other();
                t.write("root", true);
                t.write("child", true);
                t.escape(&[CHILD_ESCAPE]);
                t.write("root", false);
                t.view
                    .context()
                    .update(|w, cx| drop(other.open(Default::default(), w, cx)));
                t.view.settle();
                t.write("root", true);
                t.escape(&[CHILD_ESCAPE]);
                t.expect_focus("child");
                t.write("root", false);
                t.escape(&[OTHER_ESCAPE]);
                t.escape(&[]);
            }
        }
    }

    #[gpui::test]
    fn hidden_grandchild_precedes_root_input_while_bound(cx: &mut TestAppContext) {
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            let consumed = modal != MenubarModal::None;
            for keep in [false, true] {
                let mut t = Tree::new(cx, modal, [keep, true], true);
                t.write("child", false);
                t.write("grand", true);
                t.outside(if keep { &[GRAND] } else { &[] }, keep && consumed);
                for _ in 0..2 {
                    t.write("root", true);
                    assert!(t.view.part("menu-item-1").is_none());
                    t.outside(&[GRAND, ROOT], consumed);
                    for (target, request) in [
                        ("trigger", ("root", false, TriggerPress)),
                        ("menu-item-0", ("root", false, ItemPress)),
                        ("menu-item-3", ("child", true, TriggerPress)),
                    ] {
                        let mut expected = vec![GRAND];
                        if !consumed {
                            expected.push(request);
                        }
                        assert_eq!(t.press(target), expected, "{target} {modal:?}");
                        if consumed && target != "trigger" {
                            t.expect_focus(request.0);
                        }
                    }
                    t.write("root", false);
                    t.outside(&[GRAND], consumed);
                    advance(&mut t.view, 600);
                    t.view.settle();
                    t.outside(if keep { &[GRAND] } else { &[] }, keep && consumed);
                    let mut expected = Vec::new();
                    if keep {
                        expected.push(GRAND);
                    }
                    if !(keep && consumed) {
                        expected.push(("root", true, TriggerPress));
                    }
                    assert_eq!(t.press("trigger"), expected);
                }
                t.write("grand", false);
                t.outside(&[], false);
            }
        }
    }

    #[gpui::test]
    fn sheet_press_stops_at_the_newest_layer_containing_the_hit(cx: &mut TestAppContext) {
        for modal in [MenubarModal::None, MenubarModal::Full] {
            for newer_grand in [false, true] {
                for veto in [false, true] {
                    let mut t = Tree::new(cx, modal, [true; 2], veto);
                    t.write("root", true);
                    let (first, last) = if newer_grand {
                        (SIBLING, GRAND)
                    } else {
                        (GRAND, SIBLING)
                    };
                    t.write(first.0, true);
                    t.write(last.0, true);
                    let modal = modal != MenubarModal::None;
                    let parent = ("sibling", false, ParentClose);
                    t.outside(&[last, first, parent, ROOT], modal);
                    let mut trigger = vec![last, first];
                    if !modal {
                        trigger.extend([parent, ("root", false, TriggerPress)]);
                    }
                    assert_eq!(t.press("trigger"), trigger);
                    let mut row = Vec::new();
                    if newer_grand {
                        row.push(GRAND);
                    }
                    if !modal || !newer_grand {
                        row.extend([parent, ("root", false, ItemPress)]);
                    }
                    assert_eq!(t.press("menu-item-4"), row);
                    if newer_grand && modal {
                        t.expect_focus("Print");
                    }
                    t.write("grand", false);
                    t.outside(&[SIBLING, parent, ROOT], modal);
                    t.write("grand", true);
                    t.write("sibling", false);
                    t.outside(&[GRAND, ROOT], modal);
                }
            }
        }
    }

    #[gpui::test]
    fn closing_a_sheet_during_root_exit_releases_only_unretained_layers(cx: &mut TestAppContext) {
        let grand_parent = ("grand", false, ParentClose);
        let child_parent = ("child", false, ParentClose);
        let child_outside = ("child", false, OutsidePress);
        for keep in [false, true] {
            for veto in [false, true] {
                let mut t = Tree::new(cx, MenubarModal::Full, [true, keep], veto);
                t.write("root", true);
                t.write("grand", true);
                t.write("child", true);
                let at = t.view.part("menu-item-1").unwrap();
                let mut closing = vec![grand_parent];
                let mut outside = vec![GRAND, grand_parent];
                if !veto {
                    closing.push(child_parent);
                    outside.push(child_outside);
                }
                let mut open_press = outside.clone();
                open_press.extend(&closing);
                if !veto {
                    open_press.push(ROOT);
                }
                t.outside(&open_press, true);
                t.write("root", false);
                assert_eq!(t.events.take(), closing);
                down(&mut t.view, at);
                up(&mut t.view, at);
                assert_eq!(t.events.take(), outside);
                t.write("child", false);
                assert_eq!(t.events.take(), [grand_parent]);
                t.outside(if keep { &[GRAND] } else { &[] }, keep);
                advance(&mut t.view, 600);
                t.view.settle();
                t.outside(if keep { &[GRAND] } else { &[] }, keep);
                let after = t.view.read(|host, _, _| host.after.clone());
                t.view.context().update(|w, cx| after.focus(w, cx));
                t.view.settle();
                t.view.read(|_, w, _| assert!(after.is_focused(w)));
                assert!(t.events.take().is_empty());
                t.write("root", true);
                t.write("child", true);
                t.outside(&open_press, true);
            }
        }
    }

    #[gpui::test]
    fn retained_grandchild_hears_presses_outside_a_closed_popover(cx: &mut TestAppContext) {
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            let mut t = Tree::with_presentation(cx, modal, [true; 2], false, Presentation::Popover);
            t.write("root", true);
            t.write("child", true);
            t.write("grand", true);
            let child = ("child", false, OutsidePress);
            let parent = ("grand", false, ParentClose);
            let consumed = modal != MenubarModal::None;
            t.write("root", false);
            assert_eq!(t.events.take(), [parent, ("child", false, ParentClose)]);
            t.outside(&[GRAND, parent, child], consumed);
            t.write("root", true);
            t.outside(
                &[
                    GRAND,
                    parent,
                    child,
                    parent,
                    ("child", false, ParentClose),
                    ROOT,
                ],
                consumed,
            );
            t.write("child", false);
            assert_eq!(
                t.events.take(),
                [parent, ("grand", false, MenuOpenChangeReason::AnchorHidden)]
            );
            t.outside(&[GRAND, ROOT], consumed);
            let mut row = vec![GRAND];
            if !consumed {
                row.push(("root", false, ItemPress));
            }
            assert_eq!(t.press("menu-item-0"), row);
            t.write("grand", false);
            t.outside(&[ROOT], consumed);
        }
    }

    #[gpui::test]
    fn reversing_a_popover_exit_raises_the_whole_tree(cx: &mut TestAppContext) {
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            let mut t = Tree::with_presentation(cx, modal, [true; 2], false, Presentation::Popover);
            let controller = t.mount_other();
            t.write("root", true);
            t.write("sibling", true);
            t.write("child", true);
            t.view
                .context()
                .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
            t.view.settle();
            t.write("root", false);
            t.events.take();
            t.write("root", true);
            t.outside(
                &[
                    ("child", false, OutsidePress),
                    SIBLING,
                    ("child", false, ParentClose),
                    ROOT,
                    ("other", false, OutsidePress),
                ],
                modal != MenubarModal::None,
            );
        }
    }

    #[gpui::test]
    fn exiting_popovers_keep_their_order_among_other_menus(cx: &mut TestAppContext) {
        let child = ("child", false, OutsidePress);
        let other = ("other", false, OutsidePress);
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            for reverse in [false, true] {
                for slot in 0..=2 {
                    let mut t =
                        Tree::with_presentation(cx, modal, [true; 2], true, Presentation::Popover);
                    let controller = t.mount_other();
                    let (first, last) = if reverse {
                        (child, SIBLING)
                    } else {
                        (SIBLING, child)
                    };
                    let show = |view: &mut Mounted<Fixture>| {
                        view.context().update(|window, cx| {
                            drop(controller.open(Default::default(), window, cx))
                        });
                        view.settle();
                    };
                    if slot == 0 {
                        show(&mut t.view);
                    }
                    t.write("root", true);
                    t.write(first.0, true);
                    if slot == 1 {
                        show(&mut t.view);
                    }
                    t.write(last.0, true);
                    if slot == 2 {
                        show(&mut t.view);
                    }
                    t.write("root", false);
                    assert_eq!(
                        t.events.take(),
                        [
                            ("child", false, ParentClose),
                            ("sibling", false, ParentClose)
                        ]
                    );
                    let mut expected = vec![last, first];
                    let shielded = slot == 0 && modal != MenubarModal::None;
                    if !shielded {
                        expected.insert(2 - slot, other);
                    }
                    t.outside(&expected, modal != MenubarModal::None);
                    assert_eq!(controller.is_open(), shielded);
                    advance(&mut t.view, 600);
                    t.view.settle();
                    let hidden = |r: Request| (r.0, false, MenuOpenChangeReason::AnchorHidden);
                    assert_eq!(t.events.take(), [hidden(first), hidden(last)]);
                    let mut expected = vec![last, first];
                    if shielded {
                        expected.push(other);
                    }
                    t.outside(&expected, modal != MenubarModal::None);
                    assert!(!controller.is_open());
                }
            }
        }
    }

    #[gpui::test]
    fn pressing_an_interleaved_menu_reaches_only_the_newer_held_sibling(cx: &mut TestAppContext) {
        for modal in [MenubarModal::None, MenubarModal::Pointer] {
            let mut t = Tree::with_presentation(cx, modal, [true; 2], true, Presentation::Popover);
            let controller = t.mount_other();
            t.write("root", true);
            t.write("child", true);
            t.view
                .context()
                .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
            t.view.settle();
            t.write("sibling", true);
            t.write("root", false);
            t.events.take();
            let at = t
                .view
                .read(|_, _, cx| controller.popup_element(cx).unwrap().bounds.center());
            down(&mut t.view, at);
            assert_eq!(t.events.take(), [SIBLING]);
            up(&mut t.view, at);
            if modal == MenubarModal::None {
                assert_eq!(t.events.take(), [("other", false, ItemPress)]);
            } else {
                assert!(t.events.take().is_empty());
            }
            assert_eq!(controller.is_open(), modal != MenubarModal::None);
        }
    }

    #[gpui::test]
    fn held_grandchild_result_uses_the_last_accepted_request_before_the_owner_write(
        cx: &mut TestAppContext,
    ) {
        for middle_open in [true, false] {
            let mut t = Tree::with_presentation(
                cx,
                MenubarModal::None,
                [true; 2],
                false,
                Presentation::Popover,
            );
            t.write("root", true);
            t.write("child", true);
            t.write("grand", true);
            let grand = t.view.read(|_, _, cx| {
                t.root
                    .submenu(&["Detached menu", "child", "grand"], cx)
                    .unwrap()
            });
            let result = t
                .view
                .context()
                .update(|window, cx| grand.open(Default::default(), window, cx));
            t.write(if middle_open { "root" } else { "child" }, false);
            t.events.take();
            let outside = t.view.part("outside-button").unwrap();
            down(&mut t.view, outside);
            let expected = if middle_open {
                assert_eq!(
                    t.events.take(),
                    [
                        GRAND,
                        ("grand", false, ParentClose),
                        ("child", false, OutsidePress)
                    ]
                );
                ParentClose
            } else {
                assert_eq!(t.events.take(), [GRAND, ROOT]);
                OutsidePress
            };
            t.write("grand", false);
            let result = result.now_or_never().unwrap();
            assert_eq!(result.reason, PopupResultReason::Closed(expected));
            assert_eq!(result.source, ChangeSource::Mouse);
            up(&mut t.view, outside);
        }
    }
}

#[gpui::test]
fn only_a_new_full_menu_can_take_focus_from_a_shielded_tree(cx: &mut TestAppContext) {
    for modal in [MenubarModal::None, MenubarModal::Full] {
        let (mut view, root) = fixture(
            cx,
            false,
            MenuOptions {
                modal: Some(MenubarModal::Full),
                ..options()
            },
        );
        let other = mount_other_with_options(
            &mut view,
            MenuOptions {
                modal: Some(modal),
                ..options()
            },
        );
        let trigger = open(&mut view, &root);
        let first = view.read(|_, _, cx| root.popup_element(cx).unwrap().focus);
        view.context()
            .update(|w, cx| drop(other.open(Default::default(), w, cx)));
        view.settle();
        let (second, other_trigger) = view.read(|_, _, cx| {
            (
                other.popup_element(cx).unwrap().focus,
                other.trigger_element(cx).unwrap().focus,
            )
        });
        let active = if modal == MenubarModal::Full {
            &second
        } else {
            &first
        };
        for blocked in [
            &other_trigger,
            if modal == MenubarModal::Full {
                &trigger
            } else {
                &second
            },
        ] {
            view.read(|_, w, _| assert!(active.is_focused(w), "{modal:?}"));
            view.context().update(|w, cx| blocked.focus(w, cx));
            view.settle();
            view.read(|_, w, _| assert!(active.is_focused(w), "{modal:?}"));
        }
        view.keys("escape");
        view.settle();
        assert!(!other.is_open());
        assert!(root.is_open());
        view.read(|_, w, _| assert!(first.is_focused(w)));
        view.keys("escape");
        view.settle();
        view.read(|_, w, _| assert!(trigger.is_focused(w)));
    }
}

#[gpui::test]
fn controller_return_follows_the_opening_input_even_after_owner_delay(cx: &mut TestAppContext) {
    for controlled in [false, true] {
        for (event, reason) in [
            (None, Some(MenuPayloadChangeReason::TriggerPress)),
            (
                Some(InputEvent::MouseDown(Default::default())),
                Some(MenuPayloadChangeReason::TriggerPress),
            ),
            (Some(enter_click(Bounds::default())), None),
            (Some(forwarded_key()), None),
            (
                Some(forwarded_key()),
                Some(MenuPayloadChangeReason::Shortcut),
            ),
            (
                Some(forwarded_key()),
                Some(MenuPayloadChangeReason::TriggerPress),
            ),
        ] {
            for press in [false, true] {
                let (mut view, root) = fixture(
                    cx,
                    false,
                    MenuOptions {
                        modal: Some(MenubarModal::Full),
                        open: controlled.then_some(false),
                        ..options()
                    },
                );
                let (owner, before, after, trigger) = view.read(|host, _, cx| {
                    (
                        host.menu.clone(),
                        host.before.clone(),
                        host.after.clone(),
                        root.trigger_element(cx).unwrap().focus,
                    )
                });
                view.context().update(|w, cx| {
                    before.focus(w, cx);
                    drop(root.open(
                        crate::menu::MenuOpenOptions {
                            reason,
                            event: event.clone(),
                            ..Default::default()
                        },
                        w,
                        cx,
                    ));
                });
                if controlled {
                    assert!(!root.is_open());
                    view.context().update(|w, cx| after.focus(w, cx));
                    owner.update(view.context(), |menu, cx| {
                        menu.set_controlled_open(true, cx)
                    });
                }
                view.settle();
                view.read(|_, w, cx| assert!(root.popup_element(cx).unwrap().focus.is_focused(w)));
                if press {
                    down(&mut view, plain());
                } else {
                    view.keys("escape");
                }
                if controlled {
                    owner.update(view.context(), |menu, cx| {
                        menu.set_controlled_open(false, cx)
                    });
                }
                view.settle();
                assert!(!root.is_open());
                if press {
                    view.read(|_, w, cx| assert!(w.focused(cx).is_none()));
                    up(&mut view, plain());
                }
                let expected =
                    if matches!(event, Some(InputEvent::MouseDown(_) | InputEvent::Click(_))) {
                        &trigger
                    } else if controlled {
                        &after
                    } else {
                        &before
                    };
                view.read(|_, w, _| {
                    assert!(
                        expected.is_focused(w),
                        "event={event:?} reason={reason:?} controlled={controlled} press={press}"
                    )
                });
            }
        }
    }
}

#[gpui::test]
fn forwarded_key_prefers_the_new_trigger_in_an_open_or_just_closed_menu(cx: &mut TestAppContext) {
    for start in ["panel", "trigger", "same dispatch", "later", "outside"] {
        let (mut view, first) = fixture(
            cx,
            false,
            MenuOptions {
                modal: Some(MenubarModal::None),
                ..options()
            },
        );
        let second = mount_other(&mut view);
        let first_trigger = open(&mut view, &first);
        let field = view.read(|host, _, _| host.before.clone());
        if start == "later" {
            view.context()
                .update(|_, cx| assert!(first.close(Default::default(), cx)));
            view.settle();
        }
        view.context().update(|window, cx| {
            match start {
                "panel" => assert!(first.popup_element(cx).unwrap().focus.is_focused(window)),
                "trigger" => first_trigger.focus(window, cx),
                _ => field.focus(window, cx),
            }
            if start == "same dispatch" {
                assert!(first.close(Default::default(), cx));
            }
            drop(second.open(
                crate::menu::MenuOpenOptions {
                    event: Some(forwarded_key()),
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        view.settle();
        view.read(|_, w, cx| assert!(second.popup_element(cx).unwrap().focus.is_focused(w)));
        view.keys("escape");
        view.settle();
        assert!(!second.is_open());
        assert_eq!(
            first.is_open(),
            matches!(start, "panel" | "trigger" | "outside")
        );
        view.read(|_, w, cx| {
            let trigger = second.trigger_element(cx).unwrap().focus;
            let expected = if matches!(start, "later" | "outside") {
                &field
            } else {
                &trigger
            };
            assert!(expected.is_focused(w), "{start}");
        });
    }
}
