use super::*;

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
fn outside_button_skips_final_focus_even_when_the_press_is_consumed(cx: &mut TestAppContext) {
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
            advance(&mut view, 1000);
            view.read(check);
            view.read(|host, _, _| assert_eq!(host.clicks.get(), usize::from(hit)));
            if hit {
                view.keys("space");
                view.read(|host, _, _| assert_eq!(host.clicks.get(), 2));
            }
        }
    }
}

fn mount_other(view: &mut Mounted<Fixture>) -> MenuController {
    let other = create_menu_controller();
    let menu = view.context().update(|window, cx| {
        cx.new(|cx| {
            Menu::from_options(
                "Another menu",
                MenuOptions {
                    controller: Some(other.clone()),
                    ..options()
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
fn outside_press_returns_only_to_the_menu_that_held_focus(cx: &mut TestAppContext) {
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
    view.context()
        .update(|window, cx| drop(other.open(Default::default(), window, cx)));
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
        assert!(!trigger.is_focused(w));
        assert!(top.is_focused(w));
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
            fixture_with_target(cx, false, options(), Some(target.clone()));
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
fn outside_return_starts_at_owner_close_and_waits_for_release_or_timeout(cx: &mut TestAppContext) {
    for release_before_close in [false, true] {
        let target = cx.update(|cx| cx.focus_handle());
        let veto = Rc::new(Cell::new(true));
        let (mut view, controller) = fixture_with_target(
            cx,
            true,
            MenuOptions {
                open: Some(false),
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
        down(&mut view, plain());
        assert!(!veto.get());
        up(&mut view, plain());
        advance(&mut view, 1000);
        assert!(controller.is_open());
        view.read(|host, w, cx| assert!(host.menu.read(cx).focus.is_focused(w)));
        down(&mut view, plain());
        if release_before_close {
            up(&mut view, plain());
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
            up(&mut view, plain());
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
fn held_sheet_child_receives_outside_presses_only_while_attached(cx: &mut TestAppContext) {
    use crate::popups::Presentation;
    use MenuOpenChangeReason::{OutsidePress, ParentClose, TriggerPress};

    for keep in [false, true] {
        for modal in [MenubarModal::None, MenubarModal::Full] {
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
                    presentation: Presentation::Sheet,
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

mod nested_sheets {
    use super::*;
    use crate::popups::Presentation;
    use MenuOpenChangeReason::{ItemPress, OutsidePress, ParentClose, TriggerPress};

    type Details = crate::kernel::ChangeDetails<MenuOpenChangeReason, InputEvent>;
    type Request = (&'static str, bool, MenuOpenChangeReason);
    const GRAND: Request = ("grand", false, OutsidePress);
    const SIBLING: Request = ("sibling", false, OutsidePress);
    const ROOT: Request = ("root", false, OutsidePress);

    struct Sheets {
        view: Mounted<Fixture>,
        root: MenuController,
        events: Rc<RefCell<Vec<Request>>>,
    }

    impl Sheets {
        fn new(
            cx: &mut TestAppContext,
            modal: MenubarModal,
            [root_keep, child_keep]: [bool; 2],
            veto: bool,
        ) -> Self {
            let events = Rc::new(RefCell::new(Vec::new()));
            let record = |name: &'static str| {
                let events = events.clone();
                move |open: bool, details: &mut Details| {
                    events.borrow_mut().push((name, open, details.reason));
                    match details.reason {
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
                    presentation: Presentation::Sheet,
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
                let mut t = Sheets::new(cx, modal, [keep, true], true);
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
                    let mut t = Sheets::new(cx, modal, [true; 2], veto);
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
                let mut t = Sheets::new(cx, MenubarModal::Full, [true, keep], veto);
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
}
