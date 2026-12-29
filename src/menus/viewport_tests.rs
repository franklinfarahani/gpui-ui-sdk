use super::*;
use crate::menu::{
    MenuArrow, MenuContent, MenuContentProps, MenuOpenOptions, MenuOptions, MenuViewport,
    create_menu_controller,
};
use crate::popups::Presentation;
use crate::testing::{settle, tap};
use gpui::{Modifiers, TestAppContext, size};

#[gpui::test]
fn sheet_viewport_stays_at_the_root_as_nested_content_follows_the_payload(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let content = Rc::new(RefCell::new(Vec::new()));
    let viewport = Rc::new(RefCell::new(Vec::new()));
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let more = MenuItem::submenu(
            "more",
            "More",
            vec![
                MenuItem::submenu(
                    "move",
                    "Move",
                    vec![MenuItem::action("save", "Save").into()],
                )
                .into(),
            ],
        )
        .on_submenu_open_change({
            let changes = changes.clone();
            move |open, _| changes.borrow_mut().push(open)
        });
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![more.into()],
                presentation: Presentation::Sheet,
                exit_duration: Duration::from_millis(200),
                on_payload_change: Some(Rc::new({
                    let payloads = payloads.clone();
                    move |payload, _| payloads.borrow_mut().push(payload.cloned())
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            content: Rc::new({
                let content = content.clone();
                move |state| {
                    content.borrow_mut().push(state);
                    div().min_h(px(100.))
                }
            }),
            ..Default::default()
        })
        .viewport(MenuViewport::new({
            let viewport = viewport.clone();
            move |state| {
                viewport.borrow_mut().push(state);
                div().debug_selector(|| "sheet-root".into()).child(
                    div()
                        .absolute()
                        .size_full()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            panic!("exiting sheet caught a press")
                        }),
                )
            }
        }))
    });
    let size = size(px(560.), px(500.));
    cx.simulate_resize(size);
    settle(cx);
    assert!(content.borrow().is_empty());
    assert!(viewport.borrow().is_empty());
    let show = |cx: &mut gpui::VisualTestContext, value: &'static str| {
        cx.update(|window, cx| {
            drop(controller.open(
                MenuOpenOptions {
                    payload: Some(Some(value.into())),
                    ..Default::default()
                },
                window,
                cx,
            ))
        });
    };
    let check = |cx: &mut gpui::VisualTestContext, depth, open: bool, value: &'static str| {
        settle(cx);
        // Inspect one render after the key dispatch and its focus updates.
        content.take();
        viewport.take();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let mut panels = content.take();
        panels.sort_by_key(|panel| panel.depth);
        assert_eq!(panels.len(), depth + 1);
        let [root]: [_; 1] = viewport.take().try_into().unwrap();
        for (depth, panel) in panels.iter().enumerate() {
            assert_eq!((panel.depth, panel.nested), (depth, depth > 0));
        }
        assert_eq!((root.depth, root.nested), (0, false));
        for state in std::iter::once(root).chain(panels) {
            // The viewport and panel keep their trackers through the exit.
            assert_eq!(state.modality, Some("keyboard"));
            assert_eq!(state.open, open);
            assert_eq!(state.presentation, Presentation::Sheet);
            assert_eq!(state.payload, Some(value.into()));
        }
        if open {
            assert_eq!(
                cx.debug_bounds("sheet-root"),
                Some(Bounds::new(Point::default(), size))
            );
            cx.update(|_, cx| {
                let path = &["File", "more", "move"][..=depth];
                let current = if depth == 0 {
                    controller.clone()
                } else {
                    controller.submenu(path, cx).unwrap()
                };
                let bounds = current.popup_element(cx).unwrap().bounds;
                assert_eq!(bounds.bottom(), size.height);
                assert_eq!(bounds.size.height, px(100.));
                assert!(!controller.tree_contains(point(px(20.), px(25.)), cx));
            });
        }
    };
    show(cx, "Ada");
    check(cx, 0, true, "Ada");
    for (key, depth) in [
        ("right", 1),
        ("right", 2),
        ("escape", 1),
        ("left", 0),
        ("right", 1),
    ] {
        cx.simulate_keystrokes(key);
        check(cx, depth, true, "Ada");
    }
    assert_eq!(*changes.borrow(), [true, false, true]);
    assert_eq!(*payloads.borrow(), [Some("Ada".into())]);
    show(cx, "Grace");
    check(cx, 1, true, "Grace");
    assert_eq!(
        *payloads.borrow(),
        [Some("Ada".into()), Some("Grace".into())]
    );
    let root_origin = cx.update(|_, cx| controller.popup_element(cx).unwrap().bounds.origin);
    cx.update(|_, cx| assert!(controller.hide(cx)));
    check(cx, 0, false, "Grace");
    assert!(cx.debug_bounds("menu-exit-1").is_none());
    assert_eq!(cx.debug_bounds("menu-exit-0").unwrap().origin, root_origin);
    cx.simulate_click(point(px(230.), px(350.)), Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx);
    assert!(cx.debug_bounds("menu-exit-0").is_none());
    viewport.take();
    content.take();
    settle(cx);
    assert!(viewport.borrow().is_empty() && content.borrow().is_empty());
}

#[gpui::test]
fn sheet_ancestor_press_closes_the_child_and_restores_opener_focus(cx: &mut TestAppContext) {
    for (controlled, modal) in [
        (false, None),
        (true, None),
        (false, Some(MenubarModal::None)),
    ] {
        let controller = create_menu_controller();
        let veto = Rc::new(Cell::new(true));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let more = MenuItem::submenu(
                "more",
                "More",
                vec![
                    MenuItem::submenu(
                        "move",
                        "Move",
                        vec![MenuItem::action("save", "Save").into()],
                    )
                    .on_submenu_open_change({
                        let changes = changes.clone();
                        move |open, details| {
                            if !open {
                                changes.borrow_mut().push(("move", details.reason));
                            }
                        }
                    })
                    .into(),
                    // Keep the older opener at the same height across pointerdown and click.
                    MenuItem::action("send", "Send").into(),
                ],
            )
            .on_submenu_open_change({
                let veto = veto.clone();
                let changes = changes.clone();
                move |open, details| {
                    if !open {
                        changes.borrow_mut().push(("more", details.reason));
                        if veto.get() {
                            details.cancel();
                        }
                    }
                }
            });

            Menu::from_options(
                "File",
                MenuOptions {
                    items: vec![more.into(), MenuItem::action("copy", "Copy").into()],
                    modal,
                    controller: Some(controller.clone()),
                    presentation: Presentation::Sheet,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(560.), px(500.)));
        if controlled {
            menu.update(cx, |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["File", "more"], true, cx));
            });
        }
        let click_back = |cx: &mut gpui::VisualTestContext| {
            let opener = cx
                .debug_bounds("menu-item-3")
                .expect("visible sheet opener");
            cx.simulate_click(opener.center(), Modifiers::none());
            settle(cx);
        };
        let check_focus = |cx: &mut gpui::VisualTestContext| {
            menu.read_with(cx, |menu, _| {
                assert_eq!(menu.highlighted().unwrap().value.as_ref(), "more");
            });
        };

        cx.focus(&menu);
        cx.simulate_keystrokes("down right right");
        settle(cx);
        assert!(cx.debug_bounds("menu-item-0").is_some());
        assert!(cx.debug_bounds("menu-item-4").is_none());

        cx.update(|window, cx| {
            let child = controller.submenu(&["File", "more"], cx).unwrap();
            assert_eq!(child.modal_setting(cx), Some(MenubarModal::Full));
            assert_eq!(
                controller.modal_setting(cx),
                modal.or(Some(MenubarModal::Full))
            );
            child.focus_trigger_item(window, cx);
        });
        settle(cx);
        check_focus(cx);
        assert!(changes.borrow().is_empty());
        assert!(cx.debug_bounds("menu-item-0").is_some());

        if modal.is_some() {
            // An activation without pointerdown goes straight to the
            // trigger. Even a veto cannot undo the accepted descendant close.
            cx.update(|window, cx| controller.focus(window, cx));
            menu.update_in(cx, |menu, window, cx| {
                let opener = menu.action_row(&["File", "more"]).unwrap();
                menu.press_row(opener, None, window, cx);
                assert!(menu.focus.is_focused(window));
            });
            settle(cx);
            assert_eq!(
                changes.take(),
                [
                    ("move", MenuOpenChangeReason::ParentClose),
                    ("more", MenuOpenChangeReason::TriggerPress),
                ]
            );
            assert!(cx.debug_bounds("menu-item-0").is_none());
            assert!(cx.debug_bounds("menu-item-1").is_some());
            check_focus(cx);
            cx.simulate_keystrokes("right right");
            settle(cx);
            veto.set(false);
            click_back(cx);
            assert_eq!(
                changes.take(),
                [
                    ("move", MenuOpenChangeReason::OutsidePress),
                    ("more", MenuOpenChangeReason::TriggerPress)
                ]
            );
            assert!(cx.debug_bounds("menu-item-4").is_some());
            check_focus(cx);
            continue;
        }

        // The higher opener is outside the innermost menu. Its modal
        // dismissal consumes the press before it reaches the outer trigger.
        click_back(cx);
        assert_eq!(
            changes.take(),
            [("move", MenuOpenChangeReason::OutsidePress)]
        );
        assert!(cx.debug_bounds("menu-item-0").is_none());
        assert!(cx.debug_bounds("menu-item-1").is_some());
        check_focus(cx);

        click_back(cx);
        assert_eq!(
            changes.take(),
            [("more", MenuOpenChangeReason::TriggerPress)]
        );
        assert!(cx.debug_bounds("menu-item-1").is_some());
        check_focus(cx);

        veto.set(false);
        click_back(cx);
        assert_eq!(
            changes.take(),
            [("more", MenuOpenChangeReason::TriggerPress)]
        );
        if controlled {
            assert!(cx.debug_bounds("menu-item-1").is_some());
            menu.update(cx, |menu, cx| {
                assert!(menu.set_controlled_submenu_open(&["File", "more"], false, cx));
            });
            settle(cx);
        }
        assert!(cx.debug_bounds("menu-item-1").is_none());
        assert!(cx.debug_bounds("menu-item-4").is_some());
        assert!(menu.read_with(cx, |menu, _| menu.is_open()));
        check_focus(cx);
    }
}

#[gpui::test]
fn sheet_isolates_groups_and_keeps_focus_distinct_from_highlights(cx: &mut TestAppContext) {
    use crate::menu::{MenuGroup, MenuSeparator};
    let modes = Rc::new(RefCell::new([None; 2]));
    let back_source = Rc::new(Cell::new(None));
    let highlights = Rc::new(RefCell::new(HashMap::new()));
    let controller = create_menu_controller();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let more = MenuItem::submenu(
            "more",
            "More",
            vec![MenuItem::action("save", "Save").into()],
        )
        .on_submenu_open_change({
            let back_source = back_source.clone();
            move |open, details| {
                if !open && details.reason == MenuOpenChangeReason::EscapeKey {
                    details.cancel();
                } else if !open && details.reason == MenuOpenChangeReason::TriggerPress {
                    back_source.set(Some(details.source));
                }
            }
        });
        Menu::from_options(
            "File",
            MenuOptions {
                items: vec![
                    MenuGroup::entry(
                        Some("Actions".into()),
                        [
                            more.into(),
                            MenuSeparator::entry(),
                            MenuItem::action("copy", "Copy").into(),
                        ],
                    ),
                    MenuItem::submenu(
                        "tools",
                        "Tools",
                        vec![MenuItem::action("undo", "Undo").into()],
                    )
                    .into(),
                ],
                controller: Some(controller.clone()),
                presentation: Presentation::Sheet,
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            content: Rc::new({
                let modes = modes.clone();
                move |state| {
                    modes.borrow_mut()[state.depth] = state.modality;
                    div()
                }
            }),
            item: Rc::new({
                let highlights = highlights.clone();
                move |state| {
                    highlights
                        .borrow_mut()
                        .insert(state.item.value.clone(), state.highlighted);
                    div().h(px(32.)).child(state.item.label)
                }
            }),
            group_label: Rc::new(|label| {
                let heading = div()
                    .debug_selector(|| "heading".into())
                    .child(label.clone());
                (label, heading)
            }),
            separator: Rc::new(|| div().h(px(2.)).debug_selector(|| "divider".into())),
            ..Default::default()
        })
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    settle(cx);
    let (child, sibling) = cx.update(|_, cx| {
        (
            controller.submenu(&["File", "more"], cx).unwrap(),
            controller.submenu(&["File", "tools"], cx).unwrap(),
        )
    });
    for touch in [false, true] {
        for selector in ["heading", "divider", "menu-item-2", "menu-item-4"] {
            assert!(cx.debug_bounds(selector).is_some());
        }
        let opener = cx.update(|_, cx| {
            assert_eq!(
                sibling.anchor(),
                Some(sibling.trigger_element(cx).unwrap().bounds)
            );
            assert!(child.popup_element(cx).is_none());
            child.trigger_element(cx).unwrap().bounds.center()
        });
        if touch {
            tap(cx, opener);
        } else {
            cx.simulate_click(opener, Modifiers::none());
        }
        settle(cx);
        for selector in ["heading", "divider", "menu-item-2", "menu-item-4"] {
            assert!(cx.debug_bounds(selector).is_none());
        }
        assert_eq!(*modes.borrow(), [Some("pointer"), Some("pointer")]);
        let opener = cx.update(|window, cx| {
            assert!(sibling.trigger_element(cx).is_none());
            assert!(sibling.anchor().is_none());
            let trigger = child.trigger_element(cx).unwrap();
            assert!(trigger.focus.is_focused(window));
            let nested = child.popup_element(cx).unwrap().bounds;
            assert!(trigger.bounds.bottom() <= nested.top());
            assert!(controller.tree_contains(trigger.bounds.center(), cx));
            assert!(controller.tree_contains(nested.center(), cx));
            assert!(!child.tree_contains(trigger.bounds.center(), cx));
            assert!(child.tree_contains(nested.center(), cx));
            assert!(!sibling.tree_contains(nested.center(), cx));
            trigger.bounds.center()
        });
        let active = |cx: &mut gpui::VisualTestContext| {
            menu.read_with(cx, |menu, _| menu.highlighted().unwrap().value.clone())
        };
        assert_eq!(active(cx).as_ref(), "more");
        cx.simulate_keystrokes("end enter");
        settle(cx);
        assert_eq!(*modes.borrow(), [Some("keyboard"), Some("keyboard")]);
        assert_eq!(active(cx).as_ref(), "save");
        // A pointer move over just the parent does not enter the child.
        for offset in [0., 5.] {
            cx.simulate_mouse_move(opener + point(px(offset), px(0.)), None, Modifiers::none());
        }
        settle(cx);
        assert_eq!(*modes.borrow(), [Some("pointer"), Some("keyboard")]);
        cx.simulate_keystrokes("left");
        settle(cx);
        assert_eq!(*modes.borrow(), [Some("keyboard"), Some("keyboard")]);
        assert_eq!(active(cx).as_ref(), "more");
        assert!(highlights.borrow()["more"]);
        assert!(highlights.borrow()["save"]);
        let source = if touch {
            tap(cx, opener);
            crate::kernel::ChangeSource::Touch
        } else {
            cx.simulate_click(opener, Modifiers::none());
            crate::kernel::ChangeSource::Mouse
        };
        settle(cx);
        assert_eq!(back_source.take(), Some(source));
        assert_eq!(active(cx).as_ref(), "more");
    }
    cx.simulate_keystrokes("right");
    settle(cx);
    // The open modal child consumes the press on the root trigger.
    let trigger = cx.update(|_, cx| controller.trigger_element(cx).unwrap().bounds.center());
    cx.simulate_click(trigger, Modifiers::none());
    settle(cx);
    assert!(!child.is_open());
    assert!(controller.is_open());
    cx.simulate_click(trigger, Modifiers::none());
    settle(cx);
    assert!(!controller.is_open());
}

#[gpui::test]
fn sheet_scroll_reveals_the_child_then_the_restored_parent_row(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let actions = || {
            (0..16)
                .map(|n| {
                    let label = format!("Item {n}");
                    MenuItem::action(label.clone(), label).into()
                })
                .collect::<Vec<_>>()
        };
        let mut items = actions();
        items.push(MenuItem::submenu("more", "More", actions()).into());
        Menu::from_options(
            "File",
            MenuOptions {
                items,
                controller: Some(controller.clone()),
                presentation: Presentation::Sheet,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.simulate_resize(size(px(420.), px(240.)));
    cx.focus(&menu);
    let child = cx.update(|_, cx| controller.submenu(&["File", "more"], cx).unwrap());
    for (keys, id) in [
        ("down end", "menu-item-32"),
        ("right", "menu-item-16"),
        ("end", "menu-item-31"),
        ("left", "menu-item-32"),
    ] {
        cx.simulate_keystrokes(keys);
        settle(cx);
        let row = cx.debug_bounds(id).unwrap();
        cx.update(|_, cx| {
            let bounds = controller.popup_element(cx).unwrap().bounds;
            assert!(
                bounds.top() <= row.top() && row.bottom() <= bounds.bottom(),
                "{keys} {bounds:?} {row:?}"
            );
            assert!(!controller.tree_contains(point(row.center().x, bounds.top() - px(1.)), cx));
            if matches!(keys, "right" | "end") {
                let nested = child.popup_element(cx).unwrap().bounds;
                let clipped = point(
                    row.center().x,
                    if keys == "right" {
                        bounds.bottom() + px(1.)
                    } else {
                        bounds.top() - px(1.)
                    },
                );
                assert!(nested.contains(&clipped), "{keys} {nested:?} {clipped:?}");
                assert!(child.tree_contains(row.center(), cx));
                assert!(!child.tree_contains(clipped, cx));
            }
        });
    }
}

#[gpui::test]
fn menu_arrow_and_viewport_follow_the_resolved_presentation(cx: &mut TestAppContext) {
    for presentation in [
        Presentation::Popover,
        Presentation::Sheet,
        Presentation::Auto,
    ] {
        let controller = create_menu_controller();
        let (_, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "Open",
                MenuOptions {
                    default_open: true,
                    presentation,
                    controller: Some(controller.clone()),
                    items: vec![MenuItem::action("save", "Save").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(
                MenuContent::new(Default::default(), |_| div().h(px(80.))).arrow(MenuArrow::new(
                    |state| {
                        assert!(state.open);
                        div()
                            .size(px(8.))
                            .debug_selector(|| "arrow".into())
                            .into_any_element()
                    },
                )),
            )
            .viewport(MenuViewport::new(|state| {
                assert_eq!(state.presentation, Presentation::Sheet);
                div().debug_selector(|| "viewport".into())
            }))
        });
        cx.simulate_resize(size(px(560.), px(500.)));
        let check = |cx: &mut gpui::VisualTestContext, sheet: bool| {
            settle(cx);
            let setting = if sheet {
                MenubarModal::Full
            } else {
                MenubarModal::Pointer
            };
            cx.update(|_, cx| assert_eq!(controller.modal_setting(cx), Some(setting)));
            assert!(cx.debug_bounds("menu-item-0").is_some());
            assert_eq!(cx.debug_bounds("viewport").is_some(), sheet);
            assert_eq!(cx.debug_bounds("arrow").is_some(), !sheet);
        };
        check(cx, presentation == Presentation::Sheet);
        cx.update(|_, cx| assert!(controller.hide(cx)));
        settle(cx);
        tap(cx, point(px(460.), px(160.)));
        cx.update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        check(cx, presentation != Presentation::Popover);
        cx.simulate_resize(size(px(800.), px(500.)));
        check(cx, presentation != Presentation::Popover);
        cx.simulate_click(point(px(300.), px(200.)), Modifiers::none());
        settle(cx);
        assert!(!controller.is_open());
        cx.update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        check(cx, presentation == Presentation::Sheet);
    }
}

#[gpui::test]
fn closed_kept_sheet_uses_a_hidden_root_viewport(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(None));
    let painted = Rc::new(Cell::new(false));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "Open",
            MenuOptions {
                presentation: Presentation::Sheet,
                items: vec![MenuItem::action("copy", "Copy").into()],
                ..Default::default()
            },
            window,
            cx,
        )
        .content(MenuContent::new(
            MenuContentProps {
                keep_mounted: true,
                ..Default::default()
            },
            |_| div(),
        ))
        .viewport(MenuViewport::new({
            let seen = seen.clone();
            let painted = painted.clone();
            move |state| {
                seen.set(Some(state.open));
                let painted = painted.clone();
                div().child(
                    gpui::canvas(|_, _, _| (), move |_, _, _, _| painted.set(true))
                        .absolute()
                        .size_0(),
                )
            }
        }))
    });
    settle(cx);
    assert_eq!(seen.take(), Some(false));
    assert!(!painted.take());
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    settle(cx);
    assert_eq!(seen.take(), Some(true));
    assert!(painted.take());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(seen.take(), Some(false));
    assert!(!painted.take());
}

#[gpui::test]
fn held_sheet_child_stays_inert_until_exit_and_survives_an_interrupted_close(
    cx: &mut TestAppContext,
) {
    for keep in [false, true] {
        let root = create_menu_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let completed = Rc::new(RefCell::new(Vec::new()));
        let painted = Rc::new(RefCell::new(Vec::new()));
        let panels = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let more = MenuItem::submenu(
                "more",
                "More",
                vec![
                    MenuItem::action("archive", "Archive").into(),
                    MenuItem::action("save", "Save").into(),
                ],
            )
            .on_submenu_open_change({
                let changes = changes.clone();
                move |open, details| {
                    changes.borrow_mut().push((open, details.reason));
                    details.cancel();
                }
            });
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(root.clone()),
                    items: vec![MenuItem::action("root", "Root action").into(), more.into()],
                    open: Some(false),
                    presentation: Presentation::Sheet,
                    exit_duration: Duration::from_millis(600),
                    on_open_change_complete: Some(Rc::new({
                        let completed = completed.clone();
                        move |open| completed.borrow_mut().push(open)
                    })),
                    on_action: Some(Rc::new(|_, _| panic!("inert item activated"))),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                item: Rc::new({
                    let painted = painted.clone();
                    move |state| {
                        let painted = painted.clone();
                        div().h(px(30.)).child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |_, _, _, _| {
                                    painted
                                        .borrow_mut()
                                        .push((state.item.value.to_string(), state.highlighted))
                                },
                            )
                            .size_full(),
                        )
                    }
                }),
                ..Default::default()
            })
            .content(MenuContent::new(
                MenuContentProps {
                    keep_mounted: keep,
                    ..Default::default()
                },
                {
                    let panels = panels.clone();
                    move |state| {
                        panels.borrow_mut().push((state.depth, state.open));
                        div().w(px(200.))
                    }
                },
            ))
        });
        cx.simulate_resize(size(px(560.), px(500.)));
        settle(cx);
        let child = cx.update(|w, cx| {
            w.activate_window();
            assert_eq!(root.modal_setting(cx), Some(MenubarModal::Full));
            root.focus(w, cx);
            root.submenu(&["File", "more"], cx).unwrap()
        });
        let write = |cx: &mut gpui::VisualTestContext, parent: bool, open| {
            menu.update(cx, |menu, cx| {
                if parent {
                    menu.set_controlled_open(open, cx);
                } else {
                    assert!(menu.set_controlled_submenu_open(&["File", "more"], open, cx));
                }
            });
            settle(cx);
        };
        let check = |cx: &mut gpui::VisualTestContext, expected: &[(&str, bool)]| {
            painted.take();
            panels.take();
            cx.update(|w, cx| w.draw(cx).clear(cx));
            cx.update(|_, cx| {
                assert_eq!(root.modal_setting(cx), Some(MenubarModal::Full));
                assert_eq!(
                    child.modal_setting(cx),
                    (keep || root.is_mounted()).then_some(MenubarModal::Full)
                );
            });
            let actual = painted.take();
            assert_eq!(
                actual
                    .iter()
                    .map(|(v, h)| (v.as_str(), *h))
                    .collect::<Vec<_>>(),
                expected
            );
        };
        let last = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                drop(child.open(
                    MenuOpenOptions {
                        focus: MenuInitialFocus::Last,
                        ..Default::default()
                    },
                    window,
                    cx,
                ))
            });
            settle(cx);
        };
        let highlighted = [("more", false), ("archive", false), ("save", true)];
        write(cx, false, false);
        write(cx, true, true);
        write(cx, false, true);
        last(cx);
        check(cx, &highlighted);
        let bounds = cx.update(|w, cx| {
            assert!(child.popup_element(cx).unwrap().focus.is_focused(w));
            child.popup_element(cx).unwrap().bounds
        });
        write(cx, true, false);
        assert_eq!(changes.take(), [(false, MenuOpenChangeReason::ParentClose)]);
        assert!(!root.is_open() && root.is_mounted() && child.is_open());
        check(cx, &highlighted);
        assert_eq!(panels.take(), [(0, false), (1, true)]);
        cx.update(|w, cx| {
            assert!(root.trigger_element(cx).unwrap().focus.is_focused(w));
            assert_eq!(child.popup_element(cx).unwrap().bounds, bounds);
            assert!(child.tree_contains(bounds.center(), cx));
        });
        cx.simulate_keystrokes("escape");
        assert!(changes.borrow().is_empty());
        write(cx, false, false);
        check(cx, &[("root", false), ("more", false)]);
        cx.update(|_, cx| assert!(child.popup_element(cx).is_none()));
        last(cx);
        assert_eq!(changes.take(), [(true, MenuOpenChangeReason::Imperative)]);
        write(cx, false, true);
        check(cx, &highlighted);
        cx.update(|w, cx| {
            assert!(root.trigger_element(cx).unwrap().focus.is_focused(w));
            assert_eq!(child.popup_element(cx).unwrap().bounds, bounds);
        });
        write(cx, true, true);
        cx.executor().advance_clock(Duration::from_millis(650));
        settle(cx);
        check(cx, &highlighted);
        assert_eq!(completed.take(), [true, true]);
        write(cx, true, false);
        check(cx, &highlighted);
        cx.executor().advance_clock(Duration::from_millis(650));
        settle(cx);
        check(cx, &[]);
        assert_eq!(completed.take(), [false]);
        assert!(!root.is_mounted());
        assert_eq!(child.is_open(), keep);
        cx.update(|_, cx| {
            assert!(root.popup_element(cx).is_none());
            assert!(child.popup_element(cx).is_none());
        });
        write(cx, true, true);
        check(cx, &[("more", false), ("archive", false), ("save", keep)]);
        cx.update(|w, cx| assert!(root.trigger_element(cx).unwrap().focus.is_focused(w)));
    }
}
