use crate::menu::{
    Menu, MenuCloseOptions, MenuController, MenuInitialFocus, MenuItem,
    MenuOpenChangeReason as Reason, MenuOpenOptions, MenuOptions, create_menu_controller,
};
use crate::popups::{PopupResultReason, Presentation};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::TestAppContext;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn fixture(
    cx: &mut TestAppContext,
    mut options: MenuOptions,
) -> (Mounted<Menu>, MenuController, MenuController) {
    let root = create_menu_controller();
    options.controller = Some(root.clone());
    let mut view = mount(cx, |window, cx| {
        Menu::from_options("File", options, window, cx)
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
fn controlled_child_outlives_the_closed_parent_but_has_no_visible_panel(cx: &mut TestAppContext) {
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
        assert!(child.is_open());
        assert!(child.is_mounted() && !root.is_mounted());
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
        assert!(child.is_open());
        assert!(child.is_mounted() && !root.is_mounted());
        assert!(child.anchor().is_none());
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
        assert!(view.context().update(|_, cx| child.hide(cx)));
        assert_eq!(events.take(), [("child", Reason::Imperative, false, true)]);
        view.context()
            .update(|window, cx| drop(root.open(Default::default(), window, cx)));
        view.settle();
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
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
        (first, child.show(Default::default(), window, cx))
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
    let (mut view, root, child) = fixture(
        cx,
        MenuOptions {
            items: vec![more().into()],
            ..Default::default()
        },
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
        PopupResultReason::Closed(Reason::ParentClose)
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
            assert!(child.is_open());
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
