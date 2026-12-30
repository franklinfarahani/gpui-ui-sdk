use super::*;
use crate::menu::{
    MenuArrow, MenuArrowState, MenuContent, MenuContentProps, MenuContextTrigger, MenuOpenOptions,
    MenuOptions, MenuTrigger, create_menu_controller,
};
use crate::platform::PhysicalSide::{Bottom, Top};
use crate::testing::settle;
use gpui::{Modifiers, TestAppContext, size};

fn share(window: &mut Window, cx: &mut Context<Menu>, options: MenuOptions) -> Menu {
    Menu::from_options(
        "Share",
        MenuOptions {
            items: vec![
                MenuItem::action("copy", "Copy").into(),
                MenuItem::action("mail", "Mail").into(),
            ],
            ..options
        },
        window,
        cx,
    )
    .trigger(
        MenuTrigger::new(Default::default(), |_| div().w(px(100.)).h(px(32.))),
        window,
        cx,
    )
}

#[gpui::test]
fn menu_trigger_controls_content_until_exit_unmounts_it(cx: &mut TestAppContext) {
    use crate::platform::assert_link;
    for keep_mounted in [false, true] {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            share(
                window,
                cx,
                MenuOptions {
                    exit_duration: Duration::from_millis(200),
                    ..Default::default()
                },
            )
            .content(MenuContent::new(
                MenuContentProps {
                    keep_mounted,
                    ..Default::default()
                },
                |_| div().w(px(120.)),
            ))
        });
        cx.simulate_accessibility_activation();
        assert_link(cx, keep_mounted.then_some("Group"));
        cx.focus(&menu);
        cx.simulate_keystrokes("down");
        settle(cx);
        assert_link(cx, Some("Menu"));
        menu.update(cx, |menu, cx| menu.close(cx));
        settle(cx);
        assert_link(cx, Some("Group"));
        cx.executor().advance_clock(Duration::from_millis(200));
        settle(cx);
        assert_link(cx, keep_mounted.then_some("Group"));
    }
}

#[gpui::test]
fn menu_arrow_hides_authored_semantics_and_adds_no_menu_item(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|window, cx| {
        share(window, cx, Default::default()).content(
            MenuContent::new(Default::default(), |_| div().w(px(120.))).arrow(MenuArrow::new(
                |_| {
                    div()
                        .id("graphic")
                        .role(Role::Image)
                        .aria_label("artwork")
                        .debug_selector(|| "artwork".into())
                        .size(px(12.))
                        .into_any_element()
                },
            )),
        )
    });
    cx.simulate_accessibility_activation();
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    settle(cx);
    assert_eq!(
        cx.debug_bounds("artwork").unwrap().size,
        size(px(12.), px(12.))
    );
    assert_eq!(crate::popups::hidden_surface_count(cx), 1);
    let tree = cx
        .update(|w, _| serde_json::from_str::<Value>(&w.debug_a11y_tree_json().unwrap()).unwrap());
    let nodes = tree["nodes"].as_object().unwrap();
    assert!(
        nodes
            .values()
            .any(|n| n["aria"]["role"] == "Menu" && n["aria"]["label"] == "Share")
    );
    assert_eq!(
        nodes
            .values()
            .filter(|n| n["aria"]["role"] == "MenuItem")
            .count(),
        2
    );
    assert!(nodes.values().any(|n| n["aria"]["role"] == "Group"
        && n["children"].as_array().is_some_and(|children| {
            children
                .iter()
                .any(|id| nodes[id.as_str().unwrap()]["aria"]["label"] == "artwork")
        })));
    for value in ["copy", "mail", "copy"] {
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.highlighted().unwrap().value, value)
        });
        cx.simulate_keystrokes("down");
    }
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(crate::popups::hidden_surface_count(cx), 0);
}

#[gpui::test]
fn menu_arrow_follows_retention_exit_flip_and_reopen(cx: &mut TestAppContext) {
    for keep_mounted in [true, false] {
        let controller = create_menu_controller();
        let state = Rc::new(Cell::new(None));
        let presses = Rc::new(Cell::new(0));
        let focus = cx.update(|cx| cx.focus_handle().tab_stop(true));
        let (_, cx) = cx.add_window_view(|window, cx| {
            share(
                window,
                cx,
                MenuOptions {
                    controller: Some(controller.clone()),
                    exit_duration: Duration::from_millis(200),
                    ..Default::default()
                },
            )
            .content(
                MenuContent::new(
                    MenuContentProps {
                        keep_mounted,
                        side_offset: Some(px(12.)),
                        arrow_padding: Some(px(11.)),
                        ..Default::default()
                    },
                    |_| div().w(px(120.)).h(px(70.)),
                )
                .arrow(MenuArrow::new({
                    let focus = focus.clone();
                    let state = state.clone();
                    let presses = presses.clone();
                    move |arrow| {
                        state.set(Some(arrow));
                        let presses = presses.clone();
                        div()
                            .id("art")
                            .track_focus(&focus)
                            .child(
                                div()
                                    .size(px(12.))
                                    .debug_selector(|| "art".into())
                                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                        presses.set(presses.get() + 1)
                                    }),
                            )
                            .into_any_element()
                    }
                })),
            )
        });
        cx.simulate_resize(size(px(500.), px(400.)));
        settle(cx);
        let closed = |side| MenuArrowState { open: false, side };
        assert_eq!(state.take(), keep_mounted.then(|| closed(Bottom)));
        assert!(cx.debug_bounds("art").is_none());
        let open = |cx: &mut gpui::VisualTestContext, y| {
            cx.update(|w, cx| {
                drop(controller.open(
                    MenuOpenOptions {
                        anchor: Some(point(px(100.), px(y)).into()),
                        ..Default::default()
                    },
                    w,
                    cx,
                ))
            });
            settle(cx);
            cx.debug_bounds("art").unwrap()
        };
        let first = open(cx, 100.);
        assert_eq!(
            state.take(),
            Some(MenuArrowState {
                open: true,
                side: Bottom
            })
        );
        cx.update(|window, _| assert!(focus.is_rendered(window)));
        assert_eq!(first.left(), px(111.));
        assert_eq!(first.center().y, px(112.));
        cx.update(|_, cx| assert!(controller.hide(cx)));
        settle(cx);
        assert_eq!(state.take(), Some(closed(Bottom)));
        assert_eq!(cx.debug_bounds("art"), Some(first));
        cx.simulate_click(first.center(), Modifiers::none());
        assert_eq!(presses.get(), 0);
        cx.update(|window, cx| {
            controller.focus_trigger(window, cx);
            window.focus_next(cx);
            assert!(!focus.is_focused(window), "Tab reached the exiting arrow");
        });
        let flipped = open(cx, 380.);
        assert_eq!(
            state.take(),
            Some(MenuArrowState {
                open: true,
                side: Top
            })
        );
        assert_eq!(flipped.center().y, px(368.));
        cx.executor().advance_clock(Duration::from_millis(200));
        settle(cx);
        assert_eq!(cx.debug_bounds("art"), Some(flipped));
        cx.update(|_, cx| assert!(controller.hide(cx)));
        settle(cx);
        assert_eq!(state.take(), Some(closed(Top)));
        assert_eq!(cx.debug_bounds("art"), Some(flipped));
        cx.executor().advance_clock(Duration::from_millis(200));
        settle(cx);
        assert!(cx.debug_bounds("art").is_none());
        assert_eq!(state.take(), keep_mounted.then(|| closed(Top)));
    }
}

#[gpui::test]
fn menu_arrow_overhang_is_inside_for_clicks_and_held_releases(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let clicks = Rc::new(Cell::new(0));
    let focus = cx.update(|cx| cx.focus_handle());
    let (_, cx) = cx.add_window_view(|window, cx| {
        share(
            window,
            cx,
            MenuOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
        )
        .content(
            MenuContent::new(
                MenuContentProps {
                    side_offset: Some(px(16.)),
                    ..Default::default()
                },
                |_| div().w(px(130.)),
            )
            .arrow(MenuArrow::new({
                let clicks = clicks.clone();
                let focus = focus.clone();
                move |_| {
                    let clicks = clicks.clone();
                    div()
                        .id("art")
                        .debug_selector(|| "art".into())
                        .size(px(14.))
                        .track_focus(&focus)
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                        .into_any_element()
                }
            })),
        )
    });
    settle(cx);
    let button = cx.debug_bounds("menu-trigger-0").unwrap();
    cx.simulate_mouse_down(button.center(), MouseButton::Left, Modifiers::none());
    settle(cx);
    let art = cx.debug_bounds("art").unwrap();
    let at = point(art.center().x, art.top() + px(2.));
    cx.update(|_, cx| {
        assert!(at.y < controller.popup_element(cx).unwrap().bounds.top());
        assert!(controller.tree_contains(at, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    settle(cx);
    assert!(controller.is_open());
    assert_eq!(clicks.get(), 0);
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
    assert_eq!(clicks.get(), 1);
    cx.update(|window, _| assert!(focus.is_focused(window)));
    assert!(controller.is_open());
    cx.simulate_click(art.origin - point(px(1.), px(1.)), Modifiers::none());
    settle(cx);
    assert!(!controller.is_open());
}

#[gpui::test]
fn menu_arrows_keep_independent_panel_edges_during_nested_exit(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                items: vec![
                    MenuItem::submenu(
                        "more",
                        "More",
                        vec![MenuItem::action("copy", "Copy").into()],
                    )
                    .submenu_exit_duration(Duration::from_millis(200))
                    .into(),
                ],
                controller: Some(controller.clone()),
                exit_duration: Duration::from_millis(200),
                ..Default::default()
            },
            window,
            cx,
        )
        .content(
            MenuContent::new(Default::default(), |_| {
                div().w(px(150.)).pt(px(6.)).border_t_1()
            })
            .arrow(MenuArrow::new(|state| {
                div()
                    .id("same-art-id")
                    .child(
                        div()
                            .size(px(10.))
                            .debug_selector(move || format!("{:?}-{}", state.side, state.open)),
                    )
                    .into_any_element()
            })),
        )
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down right");
    settle(cx);
    let edges = ["Bottom-true", "Right-true"].map(|id| cx.debug_bounds(id).unwrap());
    assert_eq!(
        edges[0].center().y,
        cx.debug_bounds("menu-item-1").unwrap().top() - px(7.)
    );
    assert_eq!(
        edges[1].center().x,
        cx.debug_bounds("menu-item-0").unwrap().left()
    );
    let opener = cx.debug_bounds("menu-item-1").unwrap();
    let child = cx.debug_bounds("menu-item-0").unwrap();
    assert_eq!(child.left(), opener.right());
    assert_eq!(child.top(), opener.top());
    let submenu = cx.update(|_, cx| controller.submenu(&["File", "more"], cx).unwrap());
    let overhang = point(edges[1].left() + px(1.), edges[1].center().y);
    let (root_panel, child_panel) = cx.update(|_, cx| {
        let root_panel = controller.popup_element(cx).unwrap().bounds;
        let child_panel = submenu.popup_element(cx).unwrap().bounds;
        assert!(controller.is_mounted() && submenu.is_mounted());
        assert!(!child_panel.contains(&overhang));
        assert!(submenu.tree_contains(overhang, cx));
        assert!(!submenu.tree_contains(edges[0].center(), cx));
        assert!(controller.tree_contains(edges[0].center(), cx));
        assert!(controller.tree_contains(overhang, cx));
        (root_panel, child_panel)
    });
    cx.simulate_mouse_move(child.center(), None, Modifiers::none());
    settle(cx);
    cx.simulate_mouse_move(overhang, None, Modifiers::none());
    settle(cx);
    menu.read_with(cx, |menu, _| {
        assert_eq!(menu.highlighted().unwrap().label, "Copy");
    });
    menu.update(cx, Menu::close);
    settle(cx);
    for (id, edge) in ["Bottom-false", "Right-false"].into_iter().zip(edges) {
        assert_eq!(cx.debug_bounds(id), Some(edge));
    }
    cx.update(|_, cx| {
        assert!(!controller.is_open() && !submenu.is_open());
        assert!(controller.is_mounted() && submenu.is_mounted());
        assert_eq!(controller.popup_element(cx).unwrap().bounds, root_panel);
        assert_eq!(submenu.popup_element(cx).unwrap().bounds, child_panel);
        assert!(submenu.tree_contains(overhang, cx));
        assert!(!submenu.tree_contains(edges[0].center(), cx));
        assert!(controller.tree_contains(edges[0].center(), cx));
        assert!(controller.tree_contains(overhang, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx);
    cx.update(|_, cx| {
        assert!(!controller.is_mounted() && !submenu.is_mounted());
        assert!(controller.popup_element(cx).is_none());
        assert!(submenu.popup_element(cx).is_none());
        assert!(!controller.tree_contains(overhang, cx));
        assert!(!submenu.tree_contains(overhang, cx));
    });
}

#[gpui::test]
fn context_menu_arrow_tracks_the_active_pointer_anchor(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|window, cx| {
        share(window, cx, Default::default())
            .context_trigger(MenuContextTrigger::new(Default::default(), |_| {
                div().w(px(300.)).h(px(50.))
            }))
            .content(
                MenuContent::new(Default::default(), |_| div().w(px(120.))).arrow(MenuArrow::new(
                    |_| {
                        div()
                            .size(px(10.))
                            .debug_selector(|| "context-art".into())
                            .into_any_element()
                    },
                )),
            )
    });
    settle(cx);
    for x in [180., 55.] {
        let at = point(px(x), px(20.));
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        settle(cx);
        let art = cx.debug_bounds("context-art").unwrap();
        assert_eq!(art.left(), at.x + px(6.));
        assert_eq!(art.center().y, at.y + px(4.));
    }
}

#[gpui::test]
fn dialog_allows_wheel_input_on_the_exposed_half_of_a_menu_arrow(cx: &mut TestAppContext) {
    use crate::overlays::{OverlayHost, Popup};
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};

    let controller = create_menu_controller();
    let wheels = Rc::new(Cell::new(0));
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let dialog = cx.update(|window, cx| {
        let menu = cx.new(|cx| {
            share(
                window,
                cx,
                MenuOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
            )
            .content(
                MenuContent::new(Default::default(), |_| div().w(px(120.))).arrow(MenuArrow::new(
                    {
                        let wheels = wheels.clone();
                        move |_| {
                            let wheels = wheels.clone();
                            div()
                                .size(px(14.))
                                .debug_selector(|| "dialog-art".into())
                                .on_scroll(move |_, _, _| wheels.set(wheels.get() + 1))
                                .into_any_element()
                        }
                    },
                )),
            )
        });
        let popup = Popup::centered("Editor", Role::Dialog, move |_, _| {
            menu.clone().into_any_element()
        });
        host.update(cx, |host, cx| host.open(popup, window, cx).0)
    });
    settle(cx);
    cx.update(|window, cx| {
        drop(controller.open(
            MenuOpenOptions {
                anchor: Some(point(px(50.), px(50.)).into()),
                ..Default::default()
            },
            window,
            cx,
        ))
    });
    settle(cx);
    let art = cx.debug_bounds("dialog-art").unwrap();
    for (count, dy) in [(1, 3.), (2, -3.)] {
        cx.simulate_event(ScrollEvent {
            position: art.center() + point(px(0.), px(dy)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-10.))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        settle(cx);
        assert_eq!(wheels.get(), count);
    }
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(dialog));
}
