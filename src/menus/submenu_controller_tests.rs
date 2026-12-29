use crate::menu::{
    Menu, MenuCloseOptions, MenuController, MenuInitialFocus, MenuItem,
    MenuOpenChangeReason as Reason, MenuOpenOptions, MenuOptions, create_menu_controller,
};
use crate::menubar::MenubarModal;
use crate::popups::{PopupResultReason, Presentation};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::{Pixels, Point, TestAppContext, point, px};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn fixture(
    cx: &mut TestAppContext,
    options: MenuOptions,
) -> (Mounted<Menu>, MenuController, MenuController) {
    fixture_with_retention(cx, options, false)
}

fn fixture_with_retention(
    cx: &mut TestAppContext,
    mut options: MenuOptions,
    keep_mounted: bool,
) -> (Mounted<Menu>, MenuController, MenuController) {
    use crate::menu::{MenuContent, MenuContentProps};
    let root = create_menu_controller();
    options.controller = Some(root.clone());
    let mut view = mount(cx, |window, cx| {
        Menu::from_options("File", options, window, cx).content(MenuContent::new(
            MenuContentProps {
                keep_mounted,
                ..Default::default()
            },
            |_| gpui::div(),
        ))
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
    (view, root, child)
}

fn more() -> MenuItem {
    MenuItem::submenu(
        "more",
        "More",
        vec![MenuItem::action("save", "Save").into()],
    )
}

fn control(view: &mut Mounted<Menu>, open: bool) {
    view.root().clone().update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["File", "more"], open, cx));
    });
    view.settle();
}

#[gpui::test]
fn submenu_controller_only_closes_its_own_panel(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                items: vec![more().into()],
                presentation,
                ..Default::default()
            },
        );
        let mut result = Box::pin(view.context().update(|window, cx| {
            root.open(
                MenuOpenOptions {
                    payload: Some(Some("Ada".into())),
                    ..Default::default()
                },
                window,
                cx,
            )
        }));
        assert!(!child.is_open());
        assert_eq!(child.get_payload(), None);
        assert!(!view.context().update(|_, cx| child.hide(cx)));
        view.keys("right");
        view.settle();
        assert!(child.is_open());
        assert_eq!(
            child.parent_menu().unwrap().get_payload(),
            Some("Ada".into())
        );
        view.context().update(|_, cx| {
            assert!(child.hide(cx));
            assert!(!child.is_open());
            assert!(root.is_open());
        });
        view.settle();
        view.read(|menu, window, cx| {
            assert_eq!(menu.highlighted().unwrap().value, "more");
            assert!(root.popup_element(cx).unwrap().focus.is_focused(window));
            assert!(child.popup_element(cx).is_none());
        });
        assert!((&mut result).now_or_never().is_none());
        view.context().update(|window, cx| {
            assert!(child.toggle(Default::default(), window, cx));
            assert!(!child.set_open(true, Default::default(), window, cx));
            assert!(child.is_open());
            assert!(child.set_open(false, Default::default(), window, cx));
            assert!(root.hide(cx));
        });
        assert_eq!(
            result.now_or_never().unwrap().reason,
            PopupResultReason::Closed(Reason::Imperative)
        );
    }
}

#[gpui::test]
fn controlled_child_rebinds_with_the_owner_value_after_parent_unmount(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let handles = Rc::new(std::cell::OnceCell::<(MenuController, MenuController)>::new());
        let listener = |name| {
            let events = events.clone();
            let handles = handles.clone();
            move |open: bool, reason| {
                if !open {
                    let (root, child) = handles.get().unwrap();
                    events
                        .borrow_mut()
                        .push((name, reason, root.is_open(), child.is_open()));
                }
            }
        };
        let on_child = listener("child");
        let on_root = listener("root");
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![
                    more()
                        .on_submenu_open_change(move |open, d| on_child(open, d.reason))
                        .into(),
                ],
                on_open_change: Some(Rc::new(move |open, d| on_root(open, d.reason))),
                ..Default::default()
            },
        );
        handles.set((root.clone(), child.clone())).unwrap();
        control(&mut view, true);
        assert!(!child.is_open());
        assert!(!child.is_mounted() && !root.is_mounted());
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
        view.context()
            .update(|window, cx| drop(root.open(Default::default(), window, cx)));
        view.settle();
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
        assert!(view.context().update(|_, cx| root.hide(cx)));
        view.settle();
        assert_eq!(
            events.take(),
            [
                ("child", Reason::ParentClose, true, true),
                ("root", Reason::Imperative, true, true),
                ("child", Reason::ParentClose, false, true),
            ]
        );
        assert!(!root.is_open());
        assert!(!child.is_open());
        assert!(!child.is_mounted() && !root.is_mounted());
        assert!(child.anchor().is_none());
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
        assert!(!view.context().update(|_, cx| child.hide(cx)));
        assert!(events.take().is_empty());
        view.context()
            .update(|window, cx| drop(root.open(Default::default(), window, cx)));
        view.settle();
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
        assert!(child.is_open() && child.is_mounted());
        control(&mut view, false);
        assert!(!child.is_open());
        assert!(!child.is_mounted());
        assert!(root.is_open());
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
        assert!(events.take().is_empty());
    }
}

#[gpui::test]
fn scoped_close_consumes_descendants_before_the_parent_veto(cx: &mut TestAppContext) {
    let veto = Rc::new(Cell::new(true));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let nested = MenuItem::submenu(
        "nested",
        "Nested",
        vec![MenuItem::action("leaf", "Leaf").into()],
    )
    .on_submenu_open_change({
        let heard = heard.clone();
        move |open, d| {
            if !open {
                heard.borrow_mut().push(d.reason)
            }
        }
    });
    let item = MenuItem::submenu("more", "More", vec![nested.into()]).on_submenu_open_change({
        let veto = veto.clone();
        let heard = heard.clone();
        move |open, d| {
            if !open {
                heard.borrow_mut().push(d.reason);
                if veto.get() {
                    d.cancel();
                }
            }
        }
    });
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            items: vec![item.into()],
            ..Default::default()
        },
    );
    let nested = view.read(|_, _, cx| root.submenu(&["File", "more", "nested"], cx).unwrap());
    view.context()
        .update(|window, cx| drop(root.open(Default::default(), window, cx)));
    view.keys("right right");
    view.settle();
    assert!(nested.is_open());
    assert!(
        !view
            .context()
            .update(|_, cx| child.close(MenuCloseOptions::default(), cx))
    );
    assert_eq!(heard.take(), [Reason::ParentClose, Reason::Imperative]);
    assert!(!nested.is_open());
    assert!(nested.parent_menu().unwrap().is_open());
    veto.set(false);
    assert!(view.context().update(|_, cx| child.hide(cx)));
    assert_eq!(heard.take(), [Reason::Imperative]);
    assert!(!child.is_open());
    assert!(root.is_open());
}

#[gpui::test]
fn child_results_and_previous_focus_follow_the_opening_session(cx: &mut TestAppContext) {
    use gpui::{point, px};
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            items: vec![MenuItem::action("first", "First").into(), more().into()],
            ..Default::default()
        },
    );
    let (abort, signal) = futures_channel::oneshot::channel();
    let (first, second) = view.context().update(|window, cx| {
        drop(root.open(Default::default(), window, cx));
        let first = child.open(
            MenuOpenOptions {
                anchor: Some(point(px(180.), px(100.)).into()),
                payload: Some(Some("local".into())),
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        );
        (first, child.show(Default::default(), None, window, cx))
    });
    view.settle();
    view.read(|menu, _, _| {
        assert_eq!(menu.highlighted().unwrap().value, "save");
        assert_eq!(child.anchor().unwrap().origin.x, px(180.));
    });
    view.context().update(|_, cx| {
        assert!(child.close(
            MenuCloseOptions {
                return_value: Some("saved".into()),
                ..Default::default()
            },
            cx
        ));
    });
    view.settle();
    for result in [
        first.now_or_never().unwrap(),
        second.now_or_never().unwrap(),
    ] {
        assert_eq!(result.reason, PopupResultReason::Closed(Reason::Imperative));
        assert_eq!(result.return_value.as_deref(), Some("saved"));
    }
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "first"));
    view.keys("down right");
    view.settle();
    let _ = abort.send(());
    view.settle();
    assert!(child.is_open());
    assert_eq!(child.get_payload(), None);
    view.read(|_, _, cx| {
        assert_eq!(
            child.anchor(),
            Some(child.trigger_element(cx).unwrap().bounds)
        )
    });
    assert!(view.context().update(|_, cx| child.hide(cx)));
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "more"));
    let (abort, signal) = futures_channel::oneshot::channel();
    let result = view.context().update(|window, cx| {
        child.open(
            MenuOpenOptions {
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    abort.send(()).unwrap();
    view.settle();
    assert!(!child.is_open());
    assert!(root.is_open());
    assert_eq!(
        result.now_or_never().unwrap().reason,
        PopupResultReason::Closed(Reason::Imperative)
    );
}

#[gpui::test]
fn controlled_child_waits_for_owner_and_uses_the_last_accepted_close(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture_with_retention(
        cx,
        MenuOptions {
            items: vec![more().into()],
            ..Default::default()
        },
        true,
    );
    control(&mut view, false);
    let mut result = Box::pin(view.context().update(|window, cx| {
        drop(root.open(Default::default(), window, cx));
        root.focus(window, cx);
        child.open(Default::default(), window, cx)
    }));
    view.settle();
    assert!(!child.is_open());
    control(&mut view, true);
    view.read(|menu, window, cx| {
        assert_eq!(menu.highlighted().unwrap().value, "save");
        assert!(child.popup_element(cx).unwrap().focus.is_focused(window));
    });
    assert!(view.context().update(|_, cx| child.close(
        MenuCloseOptions {
            return_value: Some("old".into()),
            ..Default::default()
        },
        cx
    )));
    assert!(child.is_open());
    assert!((&mut result).now_or_never().is_none());
    assert!(view.context().update(|_, cx| root.hide(cx)));
    assert!((&mut result).now_or_never().is_none());
    control(&mut view, false);
    let closed = result.now_or_never().unwrap();
    assert_eq!(
        closed.reason,
        PopupResultReason::Closed(Reason::AnchorHidden)
    );
    assert!(closed.return_value.is_none());
    view.context()
        .update(|window, cx| drop(root.open(Default::default(), window, cx)));
    view.settle();
    assert!(!child.is_open());
    assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
}

#[gpui::test]
fn owner_closing_parent_asks_uncontrolled_child_once(cx: &mut TestAppContext) {
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            open: Some(true),
            items: vec![
                more()
                    .on_submenu_open_change({
                        let requests = requests.clone();
                        move |open, d| {
                            if !open {
                                requests.borrow_mut().push(d.reason)
                            }
                        }
                    })
                    .into(),
            ],
            ..Default::default()
        },
    );
    let result = view
        .context()
        .update(|window, cx| child.open(Default::default(), window, cx));
    view.root().clone().update(view.context(), |menu, cx| {
        menu.set_controlled_open(false, cx)
    });
    assert!(!root.is_open() && !child.is_open());
    assert_eq!(requests.take(), [Reason::ParentClose]);
    assert_eq!(
        result.now_or_never().unwrap().reason,
        PopupResultReason::Closed(Reason::ParentClose)
    );
}

fn two_actions() -> MenuItem {
    MenuItem::submenu(
        "more",
        "More",
        vec![
            MenuItem::action("archive", "Archive").into(),
            MenuItem::action("save", "Save").into(),
        ],
    )
}

fn request(view: &mut Mounted<Menu>, controller: &MenuController, focus: MenuInitialFocus) {
    view.context().update(|window, cx| {
        drop(controller.open(
            MenuOpenOptions {
                focus,
                ..Default::default()
            },
            window,
            cx,
        ))
    });
    view.settle();
}

fn highlighted(view: &mut Mounted<Menu>) -> Option<String> {
    view.read(|menu, _, _| menu.highlighted().map(|row| row.value.to_string()))
}

#[gpui::test]
fn owner_applies_the_latest_child_focus_once_even_after_a_veto(cx: &mut TestAppContext) {
    use MenuInitialFocus::{First, Last, Popup};
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for (focus, expected) in [
            (Last, Some("save")),
            (First, Some("archive")),
            (Popup, None),
            (MenuInitialFocus::None, None),
        ] {
            let veto = Rc::new(Cell::new(false));
            let more = two_actions().on_submenu_open_change({
                let veto = veto.clone();
                move |open, details| {
                    if open && veto.get() {
                        details.cancel();
                    }
                }
            });
            let (mut view, root, child) = fixture(
                cx,
                MenuOptions {
                    presentation,
                    items: vec![MenuItem::action("root", "Root action").into(), more.into()],
                    ..Default::default()
                },
            );
            control(&mut view, false);
            request(&mut view, &root, MenuInitialFocus::None);
            request(&mut view, &child, if focus == Last { First } else { Last });
            veto.set(true);
            request(&mut view, &child, focus);
            assert!(!child.is_open());
            control(&mut view, true);
            assert!(child.is_open());
            assert_eq!(highlighted(&mut view).as_deref(), expected);
            view.read(|_, w, cx| {
                assert_eq!(
                    child.popup_element(cx).unwrap().focus.is_focused(w),
                    focus != MenuInitialFocus::None
                );
            });
            if focus != MenuInitialFocus::None {
                view.keys("down");
                assert_eq!(
                    highlighted(&mut view).as_deref(),
                    Some(if focus == First { "save" } else { "archive" })
                );
            }
            control(&mut view, false);
            request(&mut view, &root, First);
            control(&mut view, true);
            // A direct owner write has no new request. Navigation stays
            // in the parent even when a sheet hides the other root rows.
            view.keys("down");
            assert_eq!(highlighted(&mut view).as_deref(), Some("more"));
            assert!(child.is_open());
        }
    }
}

#[gpui::test]
fn controlled_open_from_the_keyboard_enters_the_child_after_owner_confirmation(
    cx: &mut TestAppContext,
) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![two_actions().into()],
                ..Default::default()
            },
        );
        control(&mut view, false);
        request(&mut view, &root, MenuInitialFocus::First);
        view.keys("right");
        assert!(!child.is_open());
        control(&mut view, true);
        assert_eq!(highlighted(&mut view).as_deref(), Some("archive"));
        view.keys("down");
        assert_eq!(highlighted(&mut view).as_deref(), Some("save"));
    }
}

#[gpui::test]
fn sibling_veto_preserves_a_controlled_childs_previous_focus_request(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let child_requests = Rc::new(Cell::new(0));
        let sibling_vetoes = Rc::new(Cell::new(0));
        let more = two_actions().on_submenu_open_change({
            let child_requests = child_requests.clone();
            move |open, _| {
                if open {
                    child_requests.set(child_requests.get() + 1);
                }
            }
        });
        let sibling = MenuItem::submenu(
            "sibling",
            "Sibling",
            vec![MenuItem::action("print", "Print").into()],
        )
        .on_submenu_open_change({
            let sibling_vetoes = sibling_vetoes.clone();
            move |open, details| {
                if !open && details.reason == Reason::SubmenuSwitch {
                    sibling_vetoes.set(sibling_vetoes.get() + 1);
                    details.cancel();
                }
            }
        });
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![more.into(), sibling.into()],
                ..Default::default()
            },
        );
        control(&mut view, false);
        request(&mut view, &root, MenuInitialFocus::First);
        request(&mut view, &child, MenuInitialFocus::Last);
        assert!(!child.is_open());
        assert_eq!(child_requests.get(), 1);
        let owner_sibling = |view: &mut Mounted<Menu>, open| {
            view.root().clone().update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["File", "sibling"], open, cx));
            });
            view.settle();
        };
        owner_sibling(&mut view, true);
        request(&mut view, &child, MenuInitialFocus::First);
        assert_eq!(sibling_vetoes.get(), 1);
        assert_eq!(child_requests.get(), 1);
        assert!(!child.is_open());
        owner_sibling(&mut view, false);
        control(&mut view, true);
        view.read(|menu, window, cx| {
            assert_eq!(menu.highlighted().unwrap().value, "save");
            assert!(child.popup_element(cx).unwrap().focus.is_focused(window));
        });
    }
}

#[gpui::test]
fn touch_child_open_focuses_the_panel_and_reopen_uses_the_requested_edge(cx: &mut TestAppContext) {
    use crate::kernel::InputEvent;
    use gpui::{ClickEvent, TouchClickEvent, point, px};

    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let more = two_actions();
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![more.into()],
                ..Default::default()
            },
        );
        control(&mut view, false);
        request(&mut view, &root, MenuInitialFocus::None);
        let touch_show = |view: &mut Mounted<Menu>| {
            view.context().update(|window, cx| {
                drop(child.show(
                    MenuOpenOptions {
                        focus: MenuInitialFocus::Last,
                        event: Some(InputEvent::Click(ClickEvent::Touch(TouchClickEvent {
                            position: point(px(1.), px(1.)),
                            tap_count: 1,
                            long_press: false,
                        }))),
                        ..Default::default()
                    },
                    None,
                    window,
                    cx,
                ));
            });
            view.settle();
        };
        touch_show(&mut view);
        assert!(!child.is_open());
        control(&mut view, true);
        view.read(|menu, window, cx| {
            assert!(child.popup_element(cx).unwrap().focus.is_focused(window));
            assert!(
                menu.highlighted()
                    .is_none_or(|item| !matches!(item.value.as_ref(), "archive" | "save"))
            );
        });

        touch_show(&mut view);
        view.read(|menu, window, cx| {
            assert!(child.popup_element(cx).unwrap().focus.is_focused(window));
            assert_eq!(menu.highlighted().unwrap().value, "save");
        });
    }
}

#[gpui::test]
fn owner_open_without_focus_keeps_navigation_and_switch_veto_in_the_parent(
    cx: &mut TestAppContext,
) {
    let veto = Rc::new(Cell::new(true));
    let switches = Rc::new(Cell::new(0));
    let child_item = two_actions().on_submenu_open_change({
        let veto = veto.clone();
        let switches = switches.clone();
        move |open, details| {
            if !open && details.reason == Reason::SubmenuSwitch {
                switches.set(switches.get() + 1);
                if veto.get() {
                    details.cancel();
                }
            }
        }
    });
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            presentation: Presentation::Popover,
            items: vec![
                MenuItem::action("root", "Root action").into(),
                child_item.into(),
                MenuItem::action("end", "End").into(),
            ],
            ..Default::default()
        },
    );
    request(&mut view, &root, MenuInitialFocus::Popup);
    control(&mut view, true);
    assert_eq!(highlighted(&mut view), None);
    view.keys("down");
    assert_eq!(switches.get(), 1);
    assert_eq!(highlighted(&mut view), None);
    veto.set(false);
    view.keys("down");
    assert_eq!(highlighted(&mut view).as_deref(), Some("root"));
    view.keys("down");
    assert_eq!(highlighted(&mut view).as_deref(), Some("more"));
    assert_eq!(switches.get(), 2);
    view.keys("down");
    assert_eq!(highlighted(&mut view).as_deref(), Some("end"));
    assert_eq!(switches.get(), 3);
    assert!(child.is_open());
    request(&mut view, &child, MenuInitialFocus::Popup);
    view.keys("down");
    assert_eq!(highlighted(&mut view).as_deref(), Some("archive"));
}

#[gpui::test]
fn child_open_while_parent_is_closed_does_not_take_focus_when_parent_appears(
    cx: &mut TestAppContext,
) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![two_actions().into()],
                ..Default::default()
            },
        );
        control(&mut view, false);
        request(&mut view, &child, MenuInitialFocus::Last);
        control(&mut view, true);
        for _ in 0..2 {
            request(&mut view, &root, MenuInitialFocus::None);
            view.read(|menu, w, cx| {
                assert!(menu.highlighted().is_none());
                assert!(!child.popup_element(cx).unwrap().focus.is_focused(w));
            });
            assert!(view.context().update(|_, cx| root.hide(cx)));
            view.settle();
            assert!(!child.is_open());
        }
    }
}

#[gpui::test]
fn owner_focus_reveals_the_requested_row_in_the_child_scroll_surface(cx: &mut TestAppContext) {
    let rows = (0..100)
        .map(|i| MenuItem::action(i.to_string(), format!("Action {i}")).into())
        .collect();
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            presentation: Presentation::Popover,
            items: vec![MenuItem::submenu("more", "More", rows).into()],
            ..Default::default()
        },
    );
    control(&mut view, false);
    request(&mut view, &root, MenuInitialFocus::First);
    request(&mut view, &child, MenuInitialFocus::Last);
    control(&mut view, true);
    assert_eq!(highlighted(&mut view).as_deref(), Some("99"));
    view.read(|menu, _, cx| {
        let panel = child.popup_element(cx).unwrap().bounds;
        let row = menu.state.geometry.borrow()[&menu.active.unwrap()];
        assert!(
            panel.contains(&row.center()),
            "panel {panel:?}, item {row:?}"
        );
    });
}

#[gpui::test]
fn owner_reopening_the_child_in_one_update_invalidates_deferred_focus(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            items: vec![two_actions().into()],
            ..Default::default()
        },
    );
    control(&mut view, false);
    request(&mut view, &root, MenuInitialFocus::None);
    request(&mut view, &child, MenuInitialFocus::Last);
    view.root().clone().update(view.context(), |menu, cx| {
        for open in [true, false, true] {
            assert!(menu.set_controlled_submenu_open(&["File", "more"], open, cx));
        }
    });
    view.settle();
    view.read(|_, w, cx| assert!(!child.popup_element(cx).unwrap().focus.is_focused(w)));
}

#[gpui::test]
fn owner_close_restores_the_parent_row_that_held_focus_at_open(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![
                    MenuItem::action("root", "Root action").into(),
                    two_actions().into(),
                ],
                ..Default::default()
            },
        );
        control(&mut view, false);
        request(&mut view, &root, MenuInitialFocus::Last);
        request(&mut view, &child, MenuInitialFocus::Last);
        request(&mut view, &root, MenuInitialFocus::First);
        control(&mut view, true);
        assert_eq!(highlighted(&mut view).as_deref(), Some("save"));
        control(&mut view, false);
        assert_eq!(highlighted(&mut view).as_deref(), Some("root"));
        control(&mut view, true);
        view.keys("down");
        assert_eq!(highlighted(&mut view).as_deref(), Some("more"));
    }
}

#[gpui::test]
fn child_popup_focus_is_distinct_from_hover_and_escape_returns_to_its_trigger(
    cx: &mut TestAppContext,
) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                items: vec![
                    MenuItem::action("root", "Root action").into(),
                    two_actions().into(),
                ],
                ..Default::default()
            },
        );
        control(&mut view, false);
        request(&mut view, &root, MenuInitialFocus::First);
        request(&mut view, &child, MenuInitialFocus::Popup);
        control(&mut view, true);
        view.keys("right");
        assert_eq!(highlighted(&mut view), None);
        view.keys("down");
        assert_eq!(highlighted(&mut view).as_deref(), Some("archive"));
        view.keys("escape");
        assert!(child.is_open());
        assert_eq!(highlighted(&mut view).as_deref(), Some("more"));
        control(&mut view, false);
        assert_eq!(highlighted(&mut view).as_deref(), Some("more"));
    }
}

struct Highlights {
    view: Mounted<Menu>,
    root: MenuController,
    child: MenuController,
    expanded: Rc<Cell<Option<bool>>>,
    rows: Rc<RefCell<std::collections::BTreeMap<String, bool>>>,
}

impl Highlights {
    fn new(
        cx: &mut TestAppContext,
        presentation: Presentation,
        keep_mounted: bool,
        more: MenuItem,
    ) -> Self {
        use crate::menu::{MenuContent, MenuContentProps, MenuParts};
        use gpui::{div, prelude::*, px};
        let root = create_menu_controller();
        let rows = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
        let expanded = Rc::new(Cell::new(None));
        let mut view = mount(cx, |window, cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    presentation,
                    items: vec![
                        MenuItem::action("root", "Root action").into(),
                        more.into(),
                        MenuItem::action("tail", "Tail").into(),
                    ],
                    controller: Some(root.clone()),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                item: Rc::new({
                    let rows = rows.clone();
                    let expanded = expanded.clone();
                    move |state| {
                        if state.item.value == "more" {
                            expanded.set(Some(state.expanded));
                        }
                        rows.borrow_mut()
                            .insert(state.item.value.to_string(), state.highlighted);
                        div().h(px(30.)).child(state.item.label)
                    }
                }),
                ..Default::default()
            })
            .content(MenuContent::new(
                MenuContentProps {
                    keep_mounted,
                    ..Default::default()
                },
                |_| div(),
            ))
        });
        view.context().update(|w, cx| {
            w.activate_window();
            root.focus(w, cx);
        });
        view.settle();
        let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
        control(&mut view, false);
        Self {
            view,
            root,
            child,
            expanded,
            rows,
        }
    }

    fn check(&mut self, highlights: &[&str], focused: Option<&str>) {
        // Read the current render only. A sheet removes the opener's siblings.
        self.rows.borrow_mut().clear();
        self.expanded.set(None);
        self.view
            .root()
            .clone()
            .update(self.view.context(), |_, cx| cx.notify());
        let tree = self.view.accessibility_tree().unwrap();
        let rows = self.rows.borrow();
        if let Some(expanded) = self.expanded.get() {
            assert_eq!(expanded, self.child.is_open(), "submenu trigger state");
        }
        let actual = rows
            .iter()
            .filter_map(|(key, &on)| on.then_some(key.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(actual, highlights, "rendered rows {rows:?}");
        let label = tree["active_descendant_focus"]
            .as_str()
            .and_then(|row| tree["nodes"][row]["aria"]["label"].as_str());
        assert_eq!(label, focused);
    }
}

#[gpui::test]
fn retained_child_can_highlight_without_taking_focus_from_the_parent(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for keep in [true, false] {
            let mut m = Highlights::new(
                cx,
                presentation,
                keep,
                two_actions().on_submenu_open_change(|open, d| {
                    if open {
                        d.cancel()
                    }
                }),
            );
            request(&mut m.view, &m.child, MenuInitialFocus::Last);
            assert!(!m.child.is_open());
            control(&mut m.view, true);
            let expected: &[&str] = if keep { &["save"] } else { &[] };
            for _ in 0..2 {
                m.check(expected, None);
                request(&mut m.view, &m.root, MenuInitialFocus::None);
                m.check(expected, None);
                m.view.read(|_, w, cx| {
                    assert!(!m.child.popup_element(cx).unwrap().focus.is_focused(w))
                });
                request(&mut m.view, &m.root, MenuInitialFocus::Popup);
                m.view.keys(if presentation == Presentation::Sheet {
                    "down"
                } else {
                    "down down"
                });
                m.check(
                    if keep { &["more", "save"] } else { &["more"] },
                    Some("More"),
                );
                assert!(m.view.context().update(|_, cx| m.root.hide(cx)));
                m.view.settle();
                assert_eq!(m.child.is_open(), keep);
            }
            control(&mut m.view, false);
            control(&mut m.view, true);
            request(&mut m.view, &m.root, MenuInitialFocus::None);
            m.check(&[], None);
        }
    }
}

#[gpui::test]
fn a_delayed_close_keeps_both_highlights_but_one_virtual_focus(cx: &mut TestAppContext) {
    use MenuInitialFocus::{First, Last, Popup};
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for key in ["escape", "left"] {
            let reason = Rc::new(Cell::new(None));
            let more = two_actions().on_submenu_open_change({
                let reason = reason.clone();
                move |open, d| {
                    if !open {
                        reason.set(Some(d.reason))
                    }
                }
            });
            let mut m = Highlights::new(cx, presentation, false, more);
            let sheet = presentation == Presentation::Sheet;
            request(&mut m.view, &m.root, First);
            control(&mut m.view, true);
            m.check(
                if sheet { &[] } else { &["root"] },
                (!sheet).then_some("Root action"),
            );
            assert_eq!(m.rows.borrow().contains_key("root"), !sheet);
            request(&mut m.view, &m.child, Last);
            m.check(
                if sheet { &["save"] } else { &["root", "save"] },
                Some("Save"),
            );
            m.view.keys(key);
            assert_eq!(reason.take(), Some(Reason::EscapeKey));
            assert!(m.child.is_open());
            m.check(&["more", "save"], Some("More"));
            if !sheet {
                m.view.keys("down");
                m.check(&["save", "tail"], Some("Tail"));
            }
            request(&mut m.view, &m.child, Popup);
            m.check(
                if sheet {
                    &["more", "save"]
                } else {
                    &["save", "tail"]
                },
                None,
            );
            m.view.keys("up");
            assert_eq!(highlighted(&mut m.view).as_deref(), Some("archive"));
            m.view.keys("left");
            m.check(&["archive", "more"], Some("More"));
            control(&mut m.view, false);
            control(&mut m.view, true);
            m.check(&["more"], Some("More"));
        }
    }
}

#[gpui::test]
fn a_retained_popover_preserves_each_open_descendants_last_highlight(cx: &mut TestAppContext) {
    use MenuInitialFocus::{First, Last, Popup};
    let nested = MenuItem::submenu(
        "nested",
        "Nested",
        vec![
            MenuItem::action("one", "One").into(),
            MenuItem::action("two", "Two").into(),
        ],
    );
    let more = MenuItem::submenu(
        "more",
        "More",
        vec![nested.into(), MenuItem::action("save", "Save").into()],
    );
    let mut m = Highlights::new(
        cx,
        Presentation::Popover,
        true,
        more.submenu_keep_mounted(true),
    );
    let path = &["File", "more", "nested"];
    let grand = m.view.read(|_, _, cx| m.root.submenu(path, cx).unwrap());
    let owner = |view: &mut Mounted<Menu>, open| {
        view.root().clone().update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(path, open, cx))
        });
        view.settle();
    };
    owner(&mut m.view, false);
    request(&mut m.view, &m.root, First);
    m.view.keys("down");
    request(&mut m.view, &m.child, Last);
    control(&mut m.view, true);
    m.check(&["more", "save"], Some("Save"));
    m.view.keys("up");
    request(&mut m.view, &grand, Last);
    owner(&mut m.view, true);
    m.check(&["more", "nested", "two"], Some("Two"));
    request(&mut m.view, &grand, MenuInitialFocus::None);
    m.check(&["more", "nested", "two"], Some("Two"));
    request(&mut m.view, &grand, Popup);
    m.check(&["more", "nested", "two"], None);
    m.view.keys("down left");
    m.check(&["more", "nested", "one"], Some("Nested"));
    assert!(m.view.context().update(|_, cx| m.root.hide(cx)));
    m.view.settle();
    request(&mut m.view, &m.root, MenuInitialFocus::None);
    m.check(&["nested", "one"], None);
    control(&mut m.view, false);
    control(&mut m.view, true);
    m.check(&["one"], None);
    owner(&mut m.view, false);
    owner(&mut m.view, true);
    m.check(&[], None);
}

#[gpui::test]
fn an_accepted_switch_keeps_the_new_parent_highlight_on_delayed_owner_close(
    cx: &mut TestAppContext,
) {
    for switched in [false, true] {
        let mut m = Highlights::new(cx, Presentation::Popover, false, two_actions());
        request(&mut m.view, &m.root, MenuInitialFocus::First);
        control(&mut m.view, true);
        m.view.keys(if switched { "down down" } else { "down" });
        request(&mut m.view, &m.child, MenuInitialFocus::Last);
        control(&mut m.view, false);
        if switched {
            m.check(&["tail"], None);
            m.view.keys("up");
            m.check(&["more"], Some("More"));
        } else {
            m.check(&["root"], Some("Root action"));
            m.view.keys("up");
            m.check(&["tail"], Some("Tail"));
        }
    }
}

#[gpui::test]
fn hidden_child_reopen_changes_only_a_retained_panels_highlight(cx: &mut TestAppContext) {
    for keep in [false, true] {
        let mut m = Highlights::new(cx, Presentation::Popover, keep, two_actions());
        request(&mut m.view, &m.root, MenuInitialFocus::First);
        request(&mut m.view, &m.child, MenuInitialFocus::Last);
        control(&mut m.view, true);
        m.check(&["root", "save"], Some("Save"));
        assert!(m.view.context().update(|_, cx| m.root.hide(cx)));
        m.view.settle();
        m.check(if keep { &["save"] } else { &[] }, None);
        request(&mut m.view, &m.child, MenuInitialFocus::First);
        request(&mut m.view, &m.root, MenuInitialFocus::None);
        m.check(if keep { &["archive"] } else { &[] }, None);
        request(&mut m.view, &m.child, MenuInitialFocus::Last);
        control(&mut m.view, false);
        m.view.read(|_, window, cx| {
            assert_eq!(
                m.root.trigger_element(cx).unwrap().focus.is_focused(window),
                !keep,
                "a freshly mounted child opened from the outer trigger"
            );
        });
        m.check(&[], None);
    }
}

#[gpui::test]
fn an_explicit_close_reason_does_not_suppress_return_to_the_parent_row(cx: &mut TestAppContext) {
    for reason in [Reason::EscapeKey, Reason::SubmenuSwitch] {
        let mut m = Highlights::new(cx, Presentation::Popover, false, two_actions());
        request(&mut m.view, &m.root, MenuInitialFocus::First);
        control(&mut m.view, true);
        request(&mut m.view, &m.child, MenuInitialFocus::Last);
        assert!(m.view.context().update(|_, cx| m.child.close(
            MenuCloseOptions {
                reason: Some(reason),
                ..Default::default()
            },
            cx
        )));
        m.check(&["root", "save"], Some("Save"));
        control(&mut m.view, false);
        m.check(&["root"], Some("Root action"));
    }
}

#[derive(Clone, Debug, PartialEq)]
enum PointerEvent {
    Switch(&'static str, Option<Point<Pixels>>),
    Outside(&'static str),
    HoverOpen(&'static str, Point<Pixels>),
    PressOpen(&'static str),
    Action(String),
    Close(&'static str, Reason),
}

type SiblingEvent = (&'static str, bool, Reason);

struct Siblings {
    trace: Rc<RefCell<Vec<PointerEvent>>>,
    veto_at: Rc<Cell<usize>>,
    view: Mounted<Menu>,
    first: MenuController,
    second: MenuController,
    events: Rc<RefCell<Vec<SiblingEvent>>>,
    veto: Rc<Cell<Option<(&'static str, bool)>>>,
}

impl Siblings {
    fn new(cx: &mut TestAppContext, keep: bool, reverse: bool) -> Self {
        let tree = Self::with_presentation(cx, keep, reverse, Presentation::Sheet);
        tree.veto.set(Some(("a", true)));
        tree
    }

    fn with_presentation(
        cx: &mut TestAppContext,
        keep: bool,
        reverse: bool,
        presentation: Presentation,
    ) -> Self {
        Self::configured(cx, keep, [keep; 2], reverse, presentation, None)
    }

    fn configured(
        cx: &mut TestAppContext,
        keep: bool,
        children: [bool; 2],
        reverse: bool,
        presentation: Presentation,
        modal: Option<MenubarModal>,
    ) -> Self {
        use crate::kernel::InputEvent;
        use crate::menu::{MenuContent, MenuContentProps};
        use PointerEvent::*;
        use gpui::{Styled, div};
        let trace = Rc::new(RefCell::new(Vec::new()));
        let veto_at = Rc::new(Cell::new(0));
        let events = Rc::new(RefCell::new(Vec::new()));
        let veto = Rc::new(Cell::new(None));
        let sub = |key: &'static str, first, last| {
            let trace = trace.clone();
            let veto_at = veto_at.clone();
            let events = events.clone();
            let veto = veto.clone();
            MenuItem::submenu(
                key,
                key,
                vec![
                    MenuItem::action(first, first).into(),
                    MenuItem::action(last, last).into(),
                ],
            )
            .submenu_keep_mounted(children[usize::from(key == "b")])
            .on_submenu_open_change(move |open, details| {
                events.borrow_mut().push((key, open, details.reason));
                if modal.is_some() && details.reason != Reason::Imperative {
                    let event = match (details.reason, &details.event) {
                        (Reason::TriggerHover, Some(InputEvent::MouseMove(e))) if open => {
                            HoverOpen(key, e.position)
                        }
                        (Reason::TriggerPress, Some(InputEvent::Click(_))) if open => {
                            PressOpen(key)
                        }
                        (Reason::SubmenuSwitch, Some(InputEvent::MouseMove(e))) => {
                            Switch(key, Some(e.position))
                        }
                        (Reason::SubmenuSwitch, None) => Switch(key, None),
                        (Reason::OutsidePress, Some(InputEvent::MouseDown(_))) => Outside(key),
                        (Reason::ParentClose, None) => Close(key, Reason::ParentClose),
                        (Reason::AnchorHidden, None) if !open => {
                            assert_eq!(details.source, crate::kernel::ChangeSource::Programmatic);
                            Close(key, Reason::AnchorHidden)
                        }
                        _ => panic!(
                            "unexpected proposal {:?} {:?}",
                            details.reason, details.event
                        ),
                    };
                    trace.borrow_mut().push(event);
                    if trace.borrow().len() == veto_at.get() {
                        details.cancel();
                    }
                }
                if veto.get() == Some((key, open)) {
                    details.cancel();
                }
            })
            .into()
        };
        let mut entries = [sub("a", "Archive", "Save"), sub("b", "Print", "Send")];
        if reverse {
            entries.reverse();
        }
        let root = create_menu_controller();
        let mut view = mount(cx, |window, cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    modal,
                    on_action: Some(Rc::new({
                        let trace = trace.clone();
                        move |value, _| {
                            trace.borrow_mut().push(Action(value.to_string()));
                            None
                        }
                    })),
                    on_open_change: Some(Rc::new({
                        let trace = trace.clone();
                        let veto_at = veto_at.clone();
                        move |open, details| {
                            if !open {
                                trace.borrow_mut().push(Close("File", details.reason));
                                if trace.borrow().len() == veto_at.get() {
                                    details.cancel();
                                }
                            }
                        }
                    })),
                    presentation,
                    controller: Some(root.clone()),
                    items: std::iter::once(MenuItem::action("Root", "Root").into())
                        .chain(entries)
                        .collect(),
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(MenuContent::new(
                MenuContentProps {
                    keep_mounted: keep,
                    ..Default::default()
                },
                |_| div().w(px(140.)),
            ))
        });
        view.context().update(|w, _| w.activate_window());
        view.settle();
        let first = view.read(|_, _, cx| root.submenu(&["File", "a"], cx).unwrap());
        let second = view.read(|_, _, cx| root.submenu(&["File", "b"], cx).unwrap());
        let mut tree = Self {
            trace,
            veto_at,
            view,
            first,
            second,
            events,
            veto,
        };
        tree.write("a", false);
        tree.write("b", false);
        request(&mut tree.view, &root, MenuInitialFocus::First);
        tree
    }

    fn write(&mut self, key: &str, open: bool) {
        self.view
            .root()
            .clone()
            .update(self.view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["File", key], open, cx));
            });
        self.view.settle();
    }

    fn check(&mut self, triggers: [bool; 2], panels: [bool; 2], focused: Option<&str>) {
        self.view.read(|_, _, cx| {
            let children = [&self.first, &self.second];
            assert_eq!(children.map(|c| c.trigger_element(cx).is_some()), triggers);
            assert_eq!(children.map(|c| c.popup_element(cx).is_some()), panels);
            for child in children {
                if let Some(panel) = child.popup_element(cx) {
                    assert!(panel.bounds.size.height > gpui::px(0.));
                    assert!(child.tree_contains(panel.bounds.center(), cx));
                }
            }
        });
        let tree = self.view.accessibility_tree().unwrap();
        let label = tree["active_descendant_focus"]
            .as_str()
            .and_then(|row| tree["nodes"][row]["aria"]["label"].as_str());
        assert_eq!(label, focused);
    }

    fn check_highlights(&mut self, expected: [Option<&str>; 3]) {
        self.view.read(|menu, _, _| {
            let panels = [
                None,
                menu.action_row(&["File", "a"]),
                menu.action_row(&["File", "b"]),
            ];
            let labels = panels.map(|parent| {
                menu.panel_highlight(parent)
                    .map(|row| menu.rows[row].item.label.as_ref())
            });
            assert_eq!(labels, expected);
        });
    }
}

#[gpui::test]
fn concurrent_popover_siblings_keep_their_own_layout_and_focus(cx: &mut TestAppContext) {
    use MenuInitialFocus::{Last, Popup};
    for keep in [false, true] {
        for reverse in [false, true] {
            for first_is_a in [false, true] {
                for close_earlier in [false, true] {
                    for mode in ["direct", "request", "veto"] {
                        let mut t =
                            Siblings::with_presentation(cx, keep, reverse, Presentation::Popover);
                        let branches = [
                            ("a", t.first.clone(), "Archive", "Save"),
                            ("b", t.second.clone(), "Print", "Send"),
                        ];
                        let earlier_index = usize::from(!first_is_a);
                        let (earlier, ref earlier_controller, earlier_first, earlier_last) =
                            branches[earlier_index];
                        let (later, ref later_controller, later_first, _) =
                            branches[1 - earlier_index];

                        request(&mut t.view, earlier_controller, Last);
                        assert!(!earlier_controller.is_open());
                        assert_eq!(t.events.take(), [(earlier, true, Reason::Imperative)]);
                        t.write(earlier, true);

                        if mode == "veto" {
                            t.veto.set(Some((later, true)));
                        }
                        let direct = mode == "direct";
                        if !direct {
                            request(&mut t.view, later_controller, Popup);
                            assert!(!later_controller.is_open());
                            assert_eq!(
                                t.events.take(),
                                [
                                    (earlier, false, Reason::SubmenuSwitch),
                                    (later, true, Reason::Imperative),
                                ]
                            );
                        }
                        t.write(later, true);
                        assert!(t.first.is_open() && t.second.is_open());
                        t.check([true; 2], [true; 2], direct.then_some(earlier_last));
                        t.view.read(|_, _, cx| {
                            let a = t.first.popup_element(cx).unwrap().bounds;
                            let b = t.second.popup_element(cx).unwrap().bounds;
                            assert_ne!(a.origin.y, b.origin.y);
                            assert_eq!(a.origin.y > b.origin.y, reverse);
                        });
                        let mut highlights = [Some("Root"), None, None];
                        highlights[earlier_index + 1] = Some(earlier_last);
                        t.check_highlights(highlights);

                        t.view.keys("down");
                        let focused = if direct { earlier_first } else { later_first };
                        t.check([true; 2], [true; 2], Some(focused));
                        highlights[if direct {
                            earlier_index + 1
                        } else {
                            2 - earlier_index
                        }] = Some(focused);
                        t.check_highlights(highlights);

                        let closed_index = if close_earlier {
                            earlier_index
                        } else {
                            1 - earlier_index
                        };
                        let surviving_index = 1 - closed_index;
                        let (survivor, ref survivor_controller, survivor_first, survivor_last) =
                            branches[surviving_index];
                        t.write(branches[closed_index].0, false);
                        let panels = [closed_index != 0, closed_index != 1];
                        assert_eq!([t.first.is_open(), t.second.is_open()], panels);
                        let root_fallback = direct && close_earlier;
                        let restored = if root_fallback {
                            "Root"
                        } else if !direct && !close_earlier {
                            earlier_last
                        } else {
                            focused
                        };
                        t.check([true; 2], panels, Some(restored));
                        assert!(t.events.borrow().is_empty());

                        let last_trigger = if reverse { "a" } else { "b" };
                        t.view.keys("up");
                        let after_up = if root_fallback {
                            last_trigger
                        } else if restored == earlier_last {
                            survivor_first
                        } else {
                            survivor_last
                        };
                        t.check([true; 2], panels, Some(after_up));
                        if root_fallback && survivor != last_trigger {
                            assert_eq!(t.events.take(), [(survivor, false, Reason::SubmenuSwitch)]);
                        } else {
                            assert!(t.events.borrow().is_empty());
                        }

                        t.veto.set(Some((survivor, false)));
                        t.view.keys("left");
                        let back = if root_fallback {
                            last_trigger
                        } else {
                            survivor
                        };
                        assert!(survivor_controller.is_open());
                        t.check([true; 2], panels, Some(back));
                        if root_fallback {
                            assert!(t.events.borrow().is_empty());
                        } else {
                            assert_eq!(t.events.take(), [(survivor, false, Reason::EscapeKey)]);
                        }
                        t.veto.set(None);
                        t.view.keys("left");
                        t.check([true; 2], panels, Some(back));
                        assert!(t.events.borrow().is_empty());
                        t.write(survivor, false);
                        t.check([true; 2], [false; 2], Some(back));
                        assert!(t.events.borrow().is_empty());
                    }
                }
            }
        }
    }
}

#[gpui::test]
fn sheet_cover_depends_on_the_new_siblings_own_retention(cx: &mut TestAppContext) {
    for root in [false, true] {
        for children in [[false, true], [true, false]] {
            for reverse in [false, true] {
                let mut t =
                    Siblings::configured(cx, root, children, false, Presentation::Sheet, None);
                let (first, second, older, newer, saved, next) = if reverse {
                    ("b", "a", &t.second, &t.first, "Send", "Save")
                } else {
                    ("a", "b", &t.first, &t.second, "Save", "Send")
                };
                let newer = newer.clone();
                request(&mut t.view, older, MenuInitialFocus::Last);
                t.write(first, true);
                let old = [!reverse, reverse];
                t.check(old, old, Some(saved));
                request(&mut t.view, &newer, MenuInitialFocus::Last);
                t.write(second, true);
                let visible = !children[usize::from(!reverse)];
                t.check(
                    [false; 2],
                    [reverse && visible, !reverse && visible],
                    visible.then_some(next),
                );
                t.check_highlights([Some("Root"), Some("Save"), Some("Send")]);
                t.write(second, false);
                t.check(old, old, Some(saved));
                t.view.keys("down");
                t.check(old, old, Some(if reverse { "Print" } else { "Archive" }));
            }
        }
    }
}

#[gpui::test]
fn sheet_siblings_restore_the_covered_item_or_popup_and_route_the_next_key(
    cx: &mut TestAppContext,
) {
    use MenuInitialFocus::{Last, Popup};
    for keep in [false, true] {
        for reverse in [false, true] {
            for (first, second) in [(Last, Last), (Last, Popup), (Popup, Last)] {
                let mut t = Siblings::new(cx, keep, reverse);
                request(&mut t.view, &t.first, first);
                assert!(!t.first.is_open());
                t.write("a", true);
                let saved = (first == Last).then_some("Save");
                t.check([true, false], [true, false], saved);
                request(&mut t.view, &t.second, second);
                t.check([true, false], [true, false], saved);
                assert_eq!(
                    t.events.take(),
                    [
                        ("a", true, Reason::Imperative),
                        ("a", false, Reason::SubmenuSwitch),
                        ("b", true, Reason::Imperative),
                    ]
                );
                t.write("b", true);
                assert!(t.first.is_open() && t.second.is_open());
                t.check(
                    [false, false],
                    [false, !keep],
                    (!keep && second == Last).then_some("Send"),
                );
                t.write("b", false);
                assert!(t.first.is_open() && !t.second.is_open());
                t.check([true, false], [true, false], saved);
                assert!(t.events.borrow().is_empty());
                t.view.keys("down");
                t.check([true, false], [true, false], Some("Archive"));
                t.view.keys("left");
                t.check([true, false], [true, false], Some("a"));
                assert_eq!(t.events.take(), [("a", false, Reason::EscapeKey)]);
                t.write("a", false);
                t.check([true, true], [false, false], Some("a"));
            }
        }
    }
}

#[gpui::test]
fn closing_a_covered_sheet_sibling_keeps_the_newer_panel_and_its_focus(cx: &mut TestAppContext) {
    for keep in [false, true] {
        for reverse in [false, true] {
            let mut t = Siblings::new(cx, keep, reverse);
            request(&mut t.view, &t.first, MenuInitialFocus::Last);
            t.write("a", true);
            request(&mut t.view, &t.second, MenuInitialFocus::Last);
            t.write("b", true);
            t.events.take();
            t.write("a", false);
            assert!(!t.first.is_open() && t.second.is_open());
            t.check([false, true], [false, true], (!keep).then_some("Send"));
            t.view.keys("down");
            t.check([false, true], [false, true], (!keep).then_some("Print"));
            t.view.keys("left");
            t.check([false, true], [false, true], (!keep).then_some("b"));
            if keep {
                assert!(t.events.borrow().is_empty());
            } else {
                assert_eq!(t.events.take(), [("b", false, Reason::EscapeKey)]);
            }
            t.write("b", false);
            t.check(
                [true, true],
                [false, false],
                Some(if keep { "Root" } else { "b" }),
            );
        }
    }
}

#[gpui::test]
fn sheet_siblings_opened_directly_keep_navigation_in_the_parent(cx: &mut TestAppContext) {
    for keep in [false, true] {
        for close_top in [false, true] {
            let mut t = Siblings::new(cx, keep, false);
            t.write("a", true);
            t.write("b", true);
            t.check([false, false], [false, !keep], None);
            t.write(if close_top { "b" } else { "a" }, false);
            let shown = [close_top, !close_top];
            let trigger = if close_top { "a" } else { "b" };
            t.check(shown, shown, None);
            t.view.keys("down left");
            t.check(shown, shown, Some(trigger));
            assert!(t.events.borrow().is_empty());
        }
    }
}

#[gpui::test]
fn sheet_owner_write_without_a_focus_request_releases_the_covered_focus(cx: &mut TestAppContext) {
    for keep in [false, true] {
        for close_top in [false, true] {
            let mut t = Siblings::new(cx, keep, false);
            request(&mut t.view, &t.first, MenuInitialFocus::Last);
            t.write("a", true);
            t.write("b", true);
            t.view.keys("down");
            t.check([false, false], [false, !keep], None);
            t.write(if close_top { "b" } else { "a" }, false);
            let shown = [close_top, !close_top];
            t.check(shown, shown, Some(if close_top { "Save" } else { "Root" }));
            t.write(if close_top { "a" } else { "b" }, false);
            t.check([true, true], [false, false], Some("Root"));
        }
    }
}

#[gpui::test]
fn sheet_back_cannot_focus_a_hidden_trigger_and_asks_the_first_open_child(cx: &mut TestAppContext) {
    for reverse in [false, true] {
        for key in ["left", "escape"] {
            let mut t = Siblings::new(cx, false, reverse);
            request(&mut t.view, &t.first, MenuInitialFocus::Last);
            t.write("a", true);
            request(&mut t.view, &t.second, MenuInitialFocus::Last);
            t.write("b", true);
            t.events.take();
            t.view.keys(key);
            t.check([false, false], [false, true], Some("Send"));
            let mut expected = vec![("b", false, Reason::EscapeKey)];
            if !reverse {
                expected.push(("a", false, Reason::SubmenuSwitch));
            }
            assert_eq!(t.events.take(), expected);
            t.write("b", false);
            t.check([true, false], [true, false], None);
            t.view.keys("down");
            t.check([true, false], [true, false], Some("a"));
        }
    }
}

#[gpui::test]
fn naming_escape_in_a_controller_close_does_not_use_the_next_key(cx: &mut TestAppContext) {
    for presentation in [Presentation::Sheet, Presentation::Popover] {
        let mut t = Siblings::with_presentation(cx, false, false, presentation);
        t.write("a", true);
        t.view.context().update(|_, cx| {
            assert!(t.first.close(
                MenuCloseOptions {
                    reason: Some(Reason::EscapeKey),
                    ..Default::default()
                },
                cx
            ));
        });
        assert_eq!(t.events.take(), [("a", false, Reason::EscapeKey)]);
        t.view.keys("escape");
        assert_eq!(t.events.take(), [("a", false, Reason::EscapeKey)]);
        t.view.read(|menu, _, _| assert!(menu.is_open()));
    }
}

#[gpui::test]
fn escape_visits_the_top_popover_then_the_first_registered_child(cx: &mut TestAppContext) {
    use Reason::{EscapeKey, SubmenuSwitch};
    for reverse in [false, true] {
        for direct in [false, true] {
            let mut t = Siblings::with_presentation(cx, false, reverse, Presentation::Popover);
            request(&mut t.view, &t.first, MenuInitialFocus::Last);
            t.write("a", true);
            if !direct {
                request(&mut t.view, &t.second, MenuInitialFocus::Popup);
            }
            t.write("b", true);
            t.events.take();
            t.view.keys("escape");
            t.check([true; 2], [true; 2], Some("b"));
            if reverse {
                assert_eq!(t.events.take(), [("b", false, EscapeKey)]);
            } else {
                assert_eq!(
                    t.events.take(),
                    [("b", false, EscapeKey), ("a", false, SubmenuSwitch)]
                );
                t.view.keys("escape");
                t.check([true; 2], [true; 2], Some("b"));
                assert_eq!(t.events.take(), [("a", false, EscapeKey)]);
            }
            t.view.keys("escape");
            t.view.read(|menu, _, _| assert!(!menu.is_open()));
        }
    }
}

#[gpui::test]
fn agent_selects_in_the_focused_branch_and_reports_only_its_ancestors(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let mut t = Siblings::with_presentation(cx, false, false, Presentation::Popover);
    request(&mut t.view, &t.first, MenuInitialFocus::Last);
    t.write("a", true);
    t.write("b", true);
    let menu = t.view.root().clone();
    let path = Rc::new(RefCell::new(Vec::new()));
    t.view.context().update(|_, cx| {
        let path = path.clone();
        cx.subscribe(&menu, move |_, selection: &super::MenuSelection, _| {
            *path.borrow_mut() = selection.path.iter().map(ToString::to_string).collect();
        })
        .detach();
    });
    menu.update(t.view.context(), |menu, cx| {
        assert_eq!(menu.inspect().items, ["Archive", "Save"]);
        menu.apply("select", &[serde_json::json!("Save")], cx)
            .unwrap();
    });
    assert_eq!(path.take(), ["File", "a", "Save"]);
}

impl Siblings {
    fn popovers(cx: &mut TestAppContext, modal: MenubarModal, earlier: &str, keep: bool) -> Self {
        let mut t = Self::configured(
            cx,
            keep,
            [keep; 2],
            false,
            Presentation::Popover,
            Some(modal),
        );
        let (first, later) = if earlier == "a" {
            (&t.first, "b")
        } else {
            (&t.second, "a")
        };
        request(&mut t.view, first, MenuInitialFocus::Last);
        t.write(earlier, true);
        t.write(later, true);
        t
    }

    fn point(&mut self, key: &str) -> Point<Pixels> {
        self.view.read(|menu, _, cx| match key {
            // Use the exposed strips regardless of which sibling paints last.
            "Archive" | "Send" => {
                let a = self.first.popup_element(cx).unwrap().bounds;
                let b = self.second.popup_element(cx).unwrap().bounds;
                let upper = point(a.center().x, a.top() + px(5.));
                let lower = point(b.center().x, b.bottom() - px(5.));
                assert!(!a.contains(&lower) && !b.contains(&upper));
                if key == "Archive" { upper } else { lower }
            }
            "outside" => point(px(600.), px(400.)),
            _ => {
                let row = menu.action_row(&["File", key]).unwrap();
                menu.state.geometry.borrow()[&row].center()
            }
        })
    }

    fn hover(&mut self, key: &str) -> Point<Pixels> {
        let at = self.point(key);
        // These tests advance the safe-area timer from the mouse event itself.
        self.view
            .context()
            .simulate_mouse_move(at, None, Default::default());
        self.rest(0);
        at
    }

    fn rest(&mut self, ms: u64) {
        self.view
            .context()
            .executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        self.view.context().run_until_parked();
        self.view
            .context()
            .update(|window, cx| window.draw(cx).clear(cx));
    }
}

#[gpui::test]
fn leaving_a_sibling_clears_only_the_departing_popover_highlight(cx: &mut TestAppContext) {
    for keep in [false, true] {
        for earlier in ["a", "b"] {
            let mut t = Siblings::popovers(cx, MenubarModal::None, earlier, keep);
            let a = earlier == "a";
            let first = if a { "Archive" } else { "Send" };
            let second = if a { "Send" } else { "Archive" };
            t.hover(second);
            t.check([true; 2], [true; 2], Some(second));
            t.check_highlights([
                Some("Root"),
                Some(if a { "Save" } else { "Archive" }),
                Some("Send"),
            ]);
            t.view.keys(if a { "up" } else { "down" });
            t.check([true; 2], [true; 2], Some(if a { "Print" } else { "Save" }));
            t.hover(first);
            t.check([true; 2], [true; 2], Some(first));
            t.check_highlights([Some("Root"), a.then_some("Archive"), (!a).then_some("Send")]);
            t.hover("outside");
            t.check([true; 2], [true; 2], None);
            t.check_highlights([Some("Root"), None, None]);
            t.view.keys("down");
            t.check(
                [true; 2],
                [true; 2],
                Some(if a { "Archive" } else { "Print" }),
            );
            assert!(t.trace.take().is_empty());
        }
    }
}

#[gpui::test]
fn parent_hover_arbitrates_before_highlight_and_ignores_stationary_moves(cx: &mut TestAppContext) {
    use PointerEvent::Switch;
    for earlier in ["a", "b"] {
        for modal in [MenubarModal::None, MenubarModal::Full] {
            for veto in 0..=2 {
                let mut t = Siblings::popovers(cx, modal, earlier, false);
                let exempt = t.hover("a");
                t.check([true; 2], [true; 2], Some("a"));
                assert!(t.trace.take().is_empty());
                t.view.keys("down");
                assert_eq!(t.trace.take(), [Switch("a", None)]);
                t.view.hover(exempt);
                t.check([true; 2], [true; 2], Some("b"));
                t.view.hover(exempt + point(px(5.), px(0.)));
                t.check([true; 2], [true; 2], Some("a"));
                t.veto_at.set(veto);
                let root = t.hover("Root");
                t.rest(99);
                assert!(t.trace.borrow().is_empty());
                t.rest(1);
                let expected = [Switch("a", Some(root)), Switch("a", None)];
                assert_eq!(t.trace.take(), expected[..if veto == 1 { 1 } else { 2 }]);
                t.check(
                    [true; 2],
                    [true; 2],
                    Some(if veto == 0 { "Root" } else { "a" }),
                );
                t.view.hover(root);
                assert!(t.trace.take().is_empty());
                if veto == 0 {
                    let next = root + point(px(4.), px(0.));
                    t.view.hover(next);
                    assert_eq!(t.trace.take(), [Switch("a", Some(next))]);
                    let other = t.hover("b");
                    assert_eq!(
                        t.trace.take(),
                        [Switch("a", Some(other)), Switch("a", None)]
                    );
                }
            }
        }
    }
}

#[gpui::test]
fn entering_the_other_popup_cancels_the_parent_safe_area(cx: &mut TestAppContext) {
    let mut t = Siblings::popovers(cx, MenubarModal::None, "a", true);
    t.hover("a");
    t.hover("b");
    t.rest(90);
    // Reading the accessibility tree would advance another two frames.
    t.check_highlights([Some("a"), Some("Save"), None]);
    t.hover("Send");
    t.rest(120);
    assert!(t.trace.take().is_empty());
    t.check_highlights([Some("a"), Some("Save"), Some("Send")]);
    t.check([true; 2], [true; 2], Some("Send"));
}

#[gpui::test]
fn popover_presses_stop_at_the_first_layer_containing_the_target(cx: &mut TestAppContext) {
    use PointerEvent::{Action, Close, Outside};
    use Reason::{ItemPress, OutsidePress, ParentClose};
    use gpui::{Modifiers, MouseButton};
    for (first, last, early_item, late_item) in
        [("a", "b", "Archive", "Send"), ("b", "a", "Send", "Archive")]
    {
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            for key in [first, last, early_item, late_item, "Root", "outside"] {
                for veto in [false, true] {
                    let mut t = Siblings::popovers(cx, modal, first, true);
                    let at = t.hover(key);
                    t.rest(150);
                    t.trace.take();
                    let mut expected = Vec::new();
                    if key != last && key != late_item {
                        expected.push(Outside(last));
                        if key == "Root" || key == "outside" {
                            expected.push(Outside(first));
                        }
                    }
                    let trigger = key == first || key == last;
                    let consumed = modal != MenubarModal::None && !expected.is_empty();
                    let closes = key == "outside" || (!trigger && !consumed);
                    let root_reason = if key == "outside" {
                        OutsidePress
                    } else {
                        ItemPress
                    };
                    if veto {
                        t.veto_at.set(if key == "outside" {
                            4
                        } else if trigger || consumed {
                            1
                        } else {
                            2
                        });
                    }
                    let mut close = vec![Close("a", ParentClose)];
                    if !veto || key == "outside" {
                        close.push(Close("File", root_reason));
                    }
                    if !veto {
                        close.extend([
                            Close("a", ParentClose),
                            Close("b", ParentClose),
                            Close(first, Reason::AnchorHidden),
                            Close(last, Reason::AnchorHidden),
                        ]);
                    }
                    if key == "outside" {
                        expected.extend(close.clone());
                    }
                    t.view
                        .context()
                        .simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
                    t.view.settle();
                    assert_eq!(t.trace.take(), expected, "{first} {key} {modal:?} down");
                    t.view
                        .context()
                        .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
                    t.view.settle();
                    let mut expected = Vec::new();
                    if closes && key != "outside" {
                        expected.push(Action(key.to_string()));
                        expected.extend(close);
                    }
                    assert_eq!(t.trace.take(), expected, "{first} {key} {modal:?} up");
                    assert_eq!(t.view.read(|menu, _, _| menu.is_open()), !closes || veto);
                    if trigger {
                        t.check([true; 2], [true; 2], Some(key));
                    }
                }
            }
        }
    }
}

#[gpui::test]
fn a_closed_trigger_checks_siblings_again_on_press_and_after_the_delay(cx: &mut TestAppContext) {
    use PointerEvent::{HoverOpen, Outside, PressOpen, Switch};
    for press in [false, true] {
        for accept in [false, true] {
            for veto in 0..=3 {
                let mut t = Siblings::configured(
                    cx,
                    false,
                    [false; 2],
                    false,
                    Presentation::Popover,
                    Some(MenubarModal::None),
                );
                t.write("a", true);
                // The down proposal precedes the third switch on a click.
                t.veto_at.set(if press && veto == 3 { 4 } else { veto });
                let at = t.hover("b");
                let mut expected = vec![Switch("a", Some(at))];
                if veto != 1 {
                    expected.push(Switch("a", None));
                }
                if press {
                    t.view.context().simulate_click(at, gpui::Modifiers::none());
                    expected.extend([Outside("a"), Switch("a", None)]);
                    if veto != 3 {
                        expected.push(PressOpen("b"));
                    }
                }
                let opened = press && accept && veto != 3;
                if opened {
                    t.write("b", true);
                }
                let focus = if press || veto == 0 || veto == 3 {
                    "b"
                } else {
                    "Root"
                };
                t.check_highlights([Some(focus), None, None]);
                assert_eq!(*t.trace.borrow(), expected);
                t.rest(110);
                if veto != 1 && !opened {
                    expected.push(Switch("a", None));
                    if press || veto != 3 {
                        expected.push(HoverOpen("b", at));
                        if accept {
                            t.write("b", true);
                        }
                    }
                }
                assert_eq!(
                    t.trace.take(),
                    expected,
                    "press {press} veto {veto} accept {accept}"
                );
                t.check_highlights([Some(focus), None, None]);
                t.check(
                    [true; 2],
                    [true, accept && (press || matches!(veto, 0 | 2))],
                    Some(focus),
                );
            }
        }
    }
}

#[gpui::test]
fn a_brief_owner_open_cancels_the_pending_sibling_hover(cx: &mut TestAppContext) {
    let mut t = Siblings::configured(
        cx,
        false,
        [false; 2],
        false,
        Presentation::Popover,
        Some(MenubarModal::None),
    );
    t.hover("b");
    t.write("b", true);
    t.write("b", false);
    t.rest(110);
    assert!(t.trace.take().is_empty());
}

#[gpui::test]
fn held_sheet_siblings_keep_press_order_and_isolate_each_other_on_remount(cx: &mut TestAppContext) {
    use std::time::Duration;
    for keep in [false, true] {
        for reverse in [false, true] {
            for settled in [false, true] {
                let mut tree = Siblings::new(cx, keep, false);
                let menu = tree.view.root().clone();
                let (first, second) = if reverse { ("b", "a") } else { ("a", "b") };
                tree.write(first, true);
                tree.write(second, true);
                tree.events.take();
                menu.update(tree.view.context(), |menu, cx| {
                    menu.exit_duration = Duration::from_millis(500);
                    menu.set_controlled_open(false, cx);
                });
                tree.view.settle();
                assert_eq!(
                    tree.events.take(),
                    [
                        ("a", false, Reason::ParentClose),
                        ("b", false, Reason::ParentClose)
                    ]
                );
                if settled {
                    tree.view
                        .context()
                        .executor()
                        .advance_clock(Duration::from_millis(550));
                    tree.view.settle();
                }
                tree.view.context().simulate_mouse_down(
                    point(px(500.), px(100.)),
                    gpui::MouseButton::Left,
                    Default::default(),
                );
                tree.view.context().simulate_mouse_up(
                    point(px(500.), px(100.)),
                    gpui::MouseButton::Left,
                    Default::default(),
                );
                if keep || !settled {
                    assert_eq!(
                        tree.events.take(),
                        [
                            (second, false, Reason::OutsidePress),
                            (first, false, Reason::OutsidePress)
                        ]
                    );
                } else {
                    assert!(tree.events.take().is_empty());
                }
                menu.update(tree.view.context(), |menu, cx| {
                    menu.set_controlled_open(true, cx)
                });
                tree.view.settle();
                tree.check([false, false], [false, false], None);
                tree.write(second, false);
                tree.check([!reverse, reverse], [!reverse, reverse], None);
            }
        }
    }
}

#[gpui::test]
fn hidden_grandchild_requires_every_ancestor_content_to_stay_attached(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for root in [false, true] {
            for keep in [false, true] {
                let nested = MenuItem::submenu(
                    "nested",
                    "Nested",
                    vec![
                        MenuItem::action("one", "One").into(),
                        MenuItem::action("two", "Two").into(),
                    ],
                )
                .submenu_keep_mounted(true);
                let more = MenuItem::submenu("more", "More", vec![nested.into()])
                    .submenu_keep_mounted(keep);
                let mut m = Highlights::new(cx, presentation, root, more);
                let path = &["File", "more", "nested"];
                let grand = m.view.read(|_, _, cx| m.root.submenu(path, cx).unwrap());
                let owner = |view: &mut Mounted<Menu>, open| {
                    view.root().clone().update(view.context(), |menu, cx| {
                        assert!(menu.set_controlled_submenu_open(path, open, cx))
                    });
                    view.settle();
                };
                owner(&mut m.view, false);
                request(&mut m.view, &m.root, MenuInitialFocus::None);
                control(&mut m.view, true);
                request(&mut m.view, &grand, MenuInitialFocus::Last);
                owner(&mut m.view, true);
                m.check(&["two"], Some("Two"));
                control(&mut m.view, false);
                m.check(if keep { &["two"] } else { &[] }, None);
                m.view.read(|_, _, cx| {
                    assert!(grand.popup_element(cx).is_none());
                    assert!(grand.trigger_element(cx).is_none());
                });
                request(&mut m.view, &grand, MenuInitialFocus::First);
                control(&mut m.view, true);
                m.check(if keep { &["one"] } else { &[] }, None);
                control(&mut m.view, false);
                assert!(m.view.context().update(|_, cx| m.root.hide(cx)));
                m.view.settle();
                request(&mut m.view, &m.root, MenuInitialFocus::None);
                control(&mut m.view, true);
                m.check(if root && keep { &["one"] } else { &[] }, None);
            }
        }
    }
}

#[gpui::test]
fn unmount_discards_child_focus_requests_made_during_exit(cx: &mut TestAppContext) {
    use std::time::Duration;
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for keep in [false, true] {
            for finish in [false, true] {
                let mut m = Highlights::new(
                    cx,
                    presentation,
                    keep,
                    two_actions().submenu_keep_mounted(true),
                );
                m.view.root().clone().update(m.view.context(), |menu, _| {
                    menu.exit_duration = Duration::from_millis(500);
                });
                request(&mut m.view, &m.root, MenuInitialFocus::None);
                assert!(m.view.context().update(|_, cx| m.root.hide(cx)));
                m.view.settle();
                assert!(m.root.is_mounted());
                request(&mut m.view, &m.child, MenuInitialFocus::Last);
                if finish {
                    m.view
                        .context()
                        .executor()
                        .advance_clock(Duration::from_millis(550));
                    m.view.settle();
                    assert!(!m.root.is_mounted());
                }
                request(&mut m.view, &m.root, MenuInitialFocus::None);
                control(&mut m.view, true);
                if keep || !finish {
                    m.check(&["save"], Some("Save"));
                } else {
                    m.check(&[], None);
                }
            }
        }
    }
}

#[gpui::test]
fn eager_path_handles_only_forward_to_attached_submenus(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(Cell::new(0));
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            items: vec![
                more()
                    .submenu_keep_mounted(true)
                    .on_submenu_open_change({
                        let changes = changes.clone();
                        move |_, d| {
                            changes.set(changes.get() + 1);
                            d.cancel();
                        }
                    })
                    .into(),
            ],
            on_action: Some(Rc::new({
                let calls = calls.clone();
                move |value, _| {
                    calls.borrow_mut().push(value.to_string());
                    None
                }
            })),
            ..Default::default()
        },
    );
    for _ in 0..2 {
        view.context().update(|window, cx| {
            assert!(root.submenu(&["File", "more"], cx).is_some());
            assert!(child.id().is_none());
            assert!(child.options(cx).is_none());
            assert!(!child.set_open(true, Default::default(), window, cx));
            assert!(!child.toggle(Default::default(), window, cx));
            let result = child
                .open(
                    MenuOpenOptions {
                        anchor: Some(point(px(25.), px(25.)).into()),
                        payload: Some(Some("detached".into())),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .now_or_never()
                .unwrap();
            assert_eq!(result.reason, PopupResultReason::Unmount);
            assert_eq!(child.get_payload(), None);
            assert!(child.anchor().is_none());
            child.action(Some("ignored".into()), None, cx);
            drop(child.run_action("ignored", None, cx));
            assert_eq!(changes.get(), 0);
            child.root().action(Some("closed".into()), None, cx);
            drop(root.open(Default::default(), window, cx));
            assert_eq!(child.id(), root.id());
            assert!(child.options(cx).is_some());
            assert!(!child.is_mounted());
            assert!(!child.toggle(Default::default(), window, cx));
            assert_eq!(changes.replace(0), 1);
            drop(child.run_action("local", None, cx));
            drop(child.root().run_action("direct", None, cx));
            child.action(Some("save".into()), None, cx);
            assert!(!root.is_open());
            assert_eq!(calls.take(), ["closed", "direct", "save"]);
        });
    }
}

#[gpui::test]
fn held_child_results_and_aborts_follow_parent_content_lifetime(cx: &mut TestAppContext) {
    use std::time::Duration;
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for keep in [false, true] {
            let closes = Rc::new(RefCell::new(Vec::new()));
            let mut m = Highlights::new(
                cx,
                presentation,
                keep,
                more().on_submenu_open_change({
                    let closes = closes.clone();
                    move |open, d| {
                        assert!(!open);
                        closes.borrow_mut().push(d.reason);
                        if d.reason != Reason::ClosePress {
                            d.cancel();
                        }
                    }
                }),
            );
            control(&mut m.view, true);
            assert_eq!(m.child.is_open(), keep);
            request(&mut m.view, &m.root, MenuInitialFocus::None);
            let (abort, signal) = futures_channel::oneshot::channel();
            let mut old = Box::pin(m.view.context().update(|window, cx| {
                m.child.open(
                    MenuOpenOptions {
                        signal: Some(signal),
                        payload: Some(Some("old".into())),
                        anchor: Some(point(px(180.), px(100.)).into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            }));
            m.view.settle();
            m.view.root().clone().update(m.view.context(), |menu, cx| {
                menu.exit_duration = Duration::from_millis(500);
                menu.set_controlled_open(false, cx);
            });
            m.view.settle();
            assert!(m.child.is_open() && m.child.is_mounted());
            assert!(!m.view.context().update(|_, cx| m.child.hide(cx)));
            assert_eq!(closes.take(), [Reason::ParentClose, Reason::Imperative]);
            assert!((&mut old).now_or_never().is_none());
            m.view
                .context()
                .executor()
                .advance_clock(Duration::from_millis(550));
            m.view.settle();
            assert_eq!(m.child.is_open(), keep);
            assert_eq!(m.child.is_mounted(), keep);
            assert_eq!(m.child.get_payload(), keep.then(|| "old".into()));
            assert_eq!(m.child.anchor().is_some(), keep);
            if keep {
                assert!((&mut old).now_or_never().is_none());
            } else {
                let closed = (&mut old).now_or_never().unwrap();
                assert_eq!(closed.reason, PopupResultReason::Unmount);
                assert_eq!(closed.source, crate::kernel::ChangeSource::Programmatic);
                assert!(closed.return_value.is_none());
            }
            request(&mut m.view, &m.root, MenuInitialFocus::None);
            assert!(m.child.is_open());
            assert_eq!(m.child.get_payload(), keep.then(|| "old".into()));
            let fresh = m
                .view
                .context()
                .update(|window, cx| m.child.open(Default::default(), window, cx));
            _ = abort.send(());
            m.view.settle();
            assert_eq!(
                closes.take(),
                if keep {
                    vec![Reason::Imperative]
                } else {
                    vec![]
                }
            );
            assert!(m.view.context().update(|_, cx| m.child.close(
                MenuCloseOptions {
                    reason: Some(Reason::ClosePress),
                    return_value: Some("new".into()),
                    ..Default::default()
                },
                cx
            )));
            control(&mut m.view, false);
            let closed = fresh.now_or_never().unwrap();
            assert_eq!(closed.return_value.as_deref(), Some("new"));
            if keep {
                assert_eq!(
                    old.now_or_never().unwrap().return_value,
                    closed.return_value
                );
            }
        }
    }
}

#[gpui::test]
fn nested_owner_and_pending_open_follow_the_immediate_parent_content(cx: &mut TestAppContext) {
    let path = &["File", "more", "next"];
    for keep in [false, true] {
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                default_open: true,
                items: vec![
                    MenuItem::submenu(
                        "more",
                        "More",
                        vec![
                            MenuItem::submenu(
                                "next",
                                "Next",
                                vec![MenuItem::action("save", "Save").into()],
                            )
                            .into(),
                        ],
                    )
                    .submenu_keep_mounted(keep)
                    .into(),
                ],
                ..Default::default()
            },
        );
        let nested = view.read(|_, _, cx| child.submenu(path, cx).unwrap());
        let owner = |view: &mut Mounted<Menu>, open| {
            view.root().clone().update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(path, open, cx));
            });
            view.settle();
        };
        owner(&mut view, true);
        assert_eq!(nested.is_open(), keep);
        control(&mut view, true);
        assert!(nested.is_open());
        owner(&mut view, false);
        let mut proposed = Box::pin(
            view.context()
                .update(|w, cx| nested.open(Default::default(), w, cx)),
        );
        assert!((&mut proposed).now_or_never().is_none());
        control(&mut view, false);
        assert!(root.is_open() && !child.is_open());
        assert_eq!(nested.id().is_some(), keep);
        owner(&mut view, true);
        control(&mut view, true);
        assert!(nested.is_mounted());
        assert!(view.context().update(|_, cx| nested.hide(cx)));
        owner(&mut view, false);
        let result = proposed.now_or_never().unwrap();
        assert_eq!(
            result.reason,
            if keep {
                PopupResultReason::Closed(Reason::Imperative)
            } else {
                PopupResultReason::Unmount
            }
        );
    }
}

#[gpui::test]
fn remount_rebuilds_nested_sheet_covers_from_current_owners(cx: &mut TestAppContext) {
    let submenu =
        |key| MenuItem::submenu(key, key, vec![MenuItem::action("save", "Save").into()]).into();
    let (mut view, _, child) = fixture(
        cx,
        MenuOptions {
            default_open: true,
            presentation: Presentation::Sheet,
            items: vec![
                MenuItem::submenu("more", "More", vec![submenu("first"), submenu("second")]).into(),
            ],
            ..Default::default()
        },
    );
    let second = view.read(|_, _, cx| child.submenu(&["File", "more", "second"], cx).unwrap());
    let owner = |view: &mut Mounted<Menu>, key, open| {
        view.root().clone().update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(&["File", "more", key], open, cx));
        });
        view.settle();
    };
    control(&mut view, true);
    owner(&mut view, "first", true);
    owner(&mut view, "second", true);
    assert!(second.is_open());
    control(&mut view, false);
    assert!(!second.is_open());
    owner(&mut view, "second", false);
    control(&mut view, true);
    assert!(!second.is_open());
    let first = view.read(|_, _, cx| child.submenu(&["File", "more", "first"], cx).unwrap());
    assert!(first.is_open());
    assert!(view.read(|_, _, cx| first.popup_element(cx).is_some()));
}

fn write_root(view: &mut Mounted<Menu>, open: bool) {
    view.root().clone().update(view.context(), |menu, cx| {
        menu.set_controlled_open(open, cx);
    });
    view.settle();
}

#[gpui::test]
fn a_held_popover_reports_each_loss_of_its_rendered_opener(cx: &mut TestAppContext) {
    use crate::kernel::ChangeSource::Programmatic;
    use Reason::{AnchorHidden, ParentClose};

    for (keep, virtual_anchor, veto) in [
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (false, false, false),
    ] {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let item = more().on_submenu_open_change({
            let requests = requests.clone();
            move |open, d| {
                assert_eq!(d.source, Programmatic);
                assert!(d.event.is_none());
                if !open {
                    requests.borrow_mut().push(d.reason);
                    if veto && d.reason == AnchorHidden {
                        d.cancel();
                    }
                }
            }
        });
        let (mut view, root, child) = fixture_with_retention(
            cx,
            MenuOptions {
                open: Some(true),
                presentation: Presentation::Popover,
                items: vec![item.into()],
                ..Default::default()
            },
            keep,
        );
        control(&mut view, false);
        let anchor = point(px(370.), px(100.));
        let mut result = Box::pin(view.context().update(|window, cx| {
            child.open(
                MenuOpenOptions {
                    anchor: virtual_anchor.then(|| anchor.into()),
                    ..Default::default()
                },
                window,
                cx,
            )
        }));
        control(&mut view, true);
        let first = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds);
        for _ in 0..2 {
            write_root(&mut view, false);
            assert!(!root.is_open());
            assert_eq!(child.is_open(), keep);
            assert_eq!(child.is_mounted(), keep);
            assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
            assert_eq!(
                requests.take(),
                if keep && !virtual_anchor {
                    vec![ParentClose, AnchorHidden]
                } else {
                    vec![ParentClose]
                }
            );
            write_root(&mut view, false);
            assert!(requests.take().is_empty());
            if !keep {
                break;
            }
            assert!(result.as_mut().now_or_never().is_none());
            write_root(&mut view, true);
            assert_eq!(
                view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds),
                first
            );
            assert!(requests.take().is_empty());
        }
        control(&mut view, false);
        let closed = result.now_or_never().unwrap();
        assert_eq!(closed.source, Programmatic);
        assert_eq!(
            closed.reason,
            if !keep {
                PopupResultReason::Unmount
            } else if veto {
                PopupResultReason::Closed(Reason::Imperative)
            } else if virtual_anchor {
                PopupResultReason::Closed(ParentClose)
            } else {
                PopupResultReason::Closed(AnchorHidden)
            }
        );
        control(&mut view, true);
        write_root(&mut view, true);
        assert!(child.is_open());
        assert!(requests.take().is_empty());
    }
}

#[gpui::test]
fn retained_ancestors_hide_open_descendants_in_placement_order(cx: &mut TestAppContext) {
    use Reason::{AnchorHidden, ParentClose};
    for close_root in [true, false] {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let watch = |item: MenuItem, name| {
            let requests = requests.clone();
            item.on_submenu_open_change(move |open, d| {
                assert!(!open);
                assert_eq!(d.source, crate::kernel::ChangeSource::Programmatic);
                assert!(d.event.is_none());
                requests.borrow_mut().push((name, d.reason));
            })
        };
        let parent = MenuItem::submenu("more", "More", vec![watch(more(), "grand").into()])
            .submenu_keep_mounted(true);
        let (mut view, root, child) = fixture_with_retention(
            cx,
            MenuOptions {
                open: Some(true),
                presentation: Presentation::Popover,
                items: vec![watch(parent, "child").into()],
                ..Default::default()
            },
            true,
        );
        let path = &["File", "more", "more"];
        let grand = view.read(|_, _, cx| root.submenu(path, cx).unwrap());
        view.root().clone().update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(path, true, cx));
        });
        view.settle();
        assert!(requests.take().is_empty());
        for _ in 0..2 {
            write_root(&mut view, true);
            control(&mut view, true);
            assert!(view.read(|_, _, cx| grand.popup_element(cx).is_some()));
            if close_root {
                write_root(&mut view, false);
                assert_eq!(
                    requests.take(),
                    [
                        ("grand", ParentClose),
                        ("child", ParentClose),
                        ("grand", ParentClose),
                        ("child", AnchorHidden),
                        ("grand", AnchorHidden)
                    ]
                );
            } else {
                control(&mut view, false);
                assert_eq!(
                    requests.take(),
                    [("grand", ParentClose), ("grand", AnchorHidden)]
                );
            }
            assert_eq!(child.is_open(), close_root);
            assert!(grand.is_open());
            assert!(view.read(|_, _, cx| grand.popup_element(cx).is_none()));
        }
    }
}

#[gpui::test]
fn a_child_that_vetoes_parent_close_can_accept_anchor_loss(cx: &mut TestAppContext) {
    let item = more().on_submenu_open_change(|_, d| {
        if d.reason == Reason::ParentClose {
            d.cancel();
        }
    });
    let (mut view, _, child) = fixture_with_retention(
        cx,
        MenuOptions {
            open: Some(true),
            presentation: Presentation::Popover,
            items: vec![item.into()],
            ..Default::default()
        },
        true,
    );
    let result = view
        .context()
        .update(|w, cx| child.open(Default::default(), w, cx));
    view.settle();
    assert!(child.is_open());
    let menu = view.root().clone();
    let closed = Rc::new(Cell::new(false));
    let _watch = view.context().update(|_, cx| {
        let closed = closed.clone();
        let child = child.clone();
        cx.observe(&menu, move |_, _| closed.set(!child.is_open()))
    });
    write_root(&mut view, false);
    assert_eq!(
        result.now_or_never().unwrap().reason,
        PopupResultReason::Closed(Reason::AnchorHidden)
    );
    assert!(closed.get());
    write_root(&mut view, true);
    assert!(!child.is_open());
}

#[gpui::test]
fn retained_child_uses_the_new_auto_presentation_only_on_reopen(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture_with_retention(
        cx,
        MenuOptions {
            open: Some(false),
            presentation: Presentation::Auto,
            items: vec![more().into()],
            ..Default::default()
        },
        true,
    );
    let check = |view: &mut Mounted<Menu>, setting| {
        view.settle();
        view.read(|_, _, cx| {
            assert!(!child.is_open());
            assert_eq!(root.modal_setting(cx), Some(setting));
            assert_eq!(child.modal_setting(cx), Some(setting));
        });
    };
    view.context()
        .simulate_resize(gpui::size(px(500.), px(500.)));
    crate::testing::tap(view.context(), point(px(450.), px(400.)));
    check(&mut view, MenubarModal::Pointer);
    write_root(&mut view, true);
    check(&mut view, MenubarModal::Full);
    view.context()
        .simulate_resize(gpui::size(px(900.), px(500.)));
    check(&mut view, MenubarModal::Full);
    write_root(&mut view, false);
    check(&mut view, MenubarModal::Full);
    write_root(&mut view, true);
    check(&mut view, MenubarModal::Pointer);
}

#[gpui::test]
fn submenu_modal_setting_follows_its_parent_presentation_and_binding(cx: &mut TestAppContext) {
    for (presentation, root_modal, submenu_modal) in [
        (
            Presentation::Popover,
            MenubarModal::Full,
            MenubarModal::Pointer,
        ),
        (Presentation::Sheet, MenubarModal::None, MenubarModal::Full),
    ] {
        let nested = MenuItem::submenu(
            "nested",
            "Nested",
            vec![MenuItem::action("leaf", "Leaf").into()],
        );
        let (mut view, root, child) = fixture(
            cx,
            MenuOptions {
                presentation,
                modal: Some(root_modal),
                items: vec![MenuItem::submenu("more", "More", vec![nested.into()]).into()],
                ..Default::default()
            },
        );
        let grandchild =
            view.read(|_, _, cx| root.submenu(&["File", "more", "nested"], cx).unwrap());
        let assert_settings = |view: &mut Mounted<Menu>, child_modal, grandchild_modal| {
            view.read(|_, _, cx| {
                assert_eq!(root.modal_setting(cx), Some(root_modal));
                assert_eq!(child.modal_setting(cx), child_modal);
                assert_eq!(child.root().modal_setting(cx), Some(root_modal));
                assert_eq!(grandchild.modal_setting(cx), grandchild_modal);
            });
        };

        assert_settings(&mut view, None, None);
        request(&mut view, &root, MenuInitialFocus::Popup);
        assert!(!child.is_open());
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
        assert_settings(&mut view, Some(submenu_modal), None);

        request(&mut view, &child, MenuInitialFocus::Popup);
        assert!(child.is_open());
        assert!(!grandchild.is_open());
        assert_settings(&mut view, Some(submenu_modal), Some(submenu_modal));
        request(&mut view, &grandchild, MenuInitialFocus::Popup);
        assert!(grandchild.is_open());
        assert_settings(&mut view, Some(submenu_modal), Some(submenu_modal));

        assert!(view.context().update(|_, cx| child.hide(cx)));
        view.settle();
        assert!(!child.is_open());
        assert_settings(&mut view, Some(submenu_modal), None);
        assert!(view.context().update(|_, cx| root.hide(cx)));
        view.settle();
        assert_settings(&mut view, None, None);

        request(&mut view, &root, MenuInitialFocus::Popup);
        assert_settings(&mut view, Some(submenu_modal), None);
        request(&mut view, &child, MenuInitialFocus::Popup);
        assert_settings(&mut view, Some(submenu_modal), Some(submenu_modal));
    }
}
