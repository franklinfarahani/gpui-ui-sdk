use super::*;
use crate::menu::{Menu, MenuItem, MenuParts, MenuSelection};

// The dialog intentionally scrolls the trigger out of view. Define a menu
// wider than the dialog's margin so a reachable row lies outside the dialog.
fn dialog_menu_parts() -> MenuParts {
    MenuParts {
        trigger: Rc::new(|state| div().px_3().py_2().child(state.label)),
        content: Rc::new(|_| div().p_1().border_1()),
        item: Rc::new(|state| {
            div()
                .min_w(px(160.))
                .h(px(30.))
                .px_2()
                .child(state.item.label)
        }),
        ..Default::default()
    }
}

fn dialog_bounds(dialog: &Entity<Popup>, cx: &gpui::VisualTestContext) -> Bounds<Pixels> {
    dialog.read_with(cx, |d, _| d.mounted.as_ref().unwrap().bounds.get().unwrap())
}

fn assert_active_item(cx: &mut gpui::VisualTestContext, label: &str) {
    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let id = tree["active_descendant_focus"]
        .as_str()
        .expect("active menu item");
    assert_eq!(tree["nodes"][id]["aria"]["label"], label);
}

fn assert_dialog_menu(cx: &mut gpui::VisualTestContext, expected: &[(&str, &str)]) {
    use serde_json::Value;

    fn visit<'a>(
        nodes: &'a Value,
        id: &str,
        in_dialog: bool,
        menu: Option<&'a str>,
        items: &mut Vec<(&'a str, &'a str)>,
    ) -> bool {
        let node = &nodes[id];
        let role = node["aria"]["role"].as_str().unwrap_or_default();
        let label = node["aria"]["label"].as_str().unwrap_or_default();
        let mut found = role == "Dialog" && label == "Editor";
        let in_dialog = in_dialog || found;
        let menu = if role == "Menu" {
            assert!(in_dialog, "menu {label} is outside Editor");
            Some(label)
        } else {
            menu
        };
        if role == "MenuItem" {
            items.push((menu.expect("item belongs to a menu"), label));
        }
        for child in node["children"].as_array().into_iter().flatten() {
            found |= visit(nodes, child.as_str().unwrap(), in_dialog, menu, items);
        }
        found
    }

    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&json).unwrap();
    let mut items = Vec::new();
    assert!(visit(
        &tree["nodes"],
        tree["root"].as_str().unwrap(),
        false,
        None,
        &mut items
    ));
    assert_eq!(items, expected);
}

#[gpui::test]
fn context_menu_outside_dialog_bounds_receives_clicks(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let clicked = Rc::new(Cell::new(false));
    let (id, dialog, menu) = cx.update(|window, cx| {
        let menu = cx.new(|cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .context_only()
        });
        let observed = clicked.clone();
        cx.subscribe(&menu, move |_, _: &MenuSelection, _| observed.set(true))
            .detach();
        let child = menu.clone();
        let (id, dialog) = host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div()
                        .w(px(140.))
                        .h(px(62.))
                        .child(child.clone())
                        .into_any_element()
                }),
                window,
                cx,
            )
        });
        (id, dialog, menu)
    });
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    assert_dialog_menu(cx, &[]);
    let bounds = dialog_bounds(&dialog, cx);
    let position = point(bounds.right() - px(2.), bounds.bottom() - px(2.));
    cx.update(|window, cx| menu.update(cx, |menu, cx| menu.open_at(position, window, cx)));
    cx.run_until_parked();
    assert_dialog_menu(cx, &[("File", "Save")]);
    let item = cx
        .debug_bounds("menu-item-0")
        .expect("visible context action")
        .center();
    assert!(!bounds.contains(&item));
    cx.simulate_mouse_down(item, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(item, MouseButton::Left, Modifiers::default());
    assert!(clicked.get());
    assert_dialog_menu(cx, &[]);
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
}

#[gpui::test]
fn context_hold_escape_reaches_dialog_and_area_press_closes_menu(cx: &mut TestAppContext) {
    use crate::kernel::ChangeSource;
    use crate::menu::{MenuContextTrigger, create_menu_controller};
    use gpui::{TouchEvent, TouchId, TouchPhase};

    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let controller = create_menu_controller();
    let dismiss_attempts = Rc::new(RefCell::new(Vec::new()));
    let id = cx.update(|window, cx| {
        let menu = cx.new(|cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .controller(controller.clone(), cx)
            .context_trigger(MenuContextTrigger::new(Default::default(), |_| {
                div().w(px(240.)).h(px(100.))
            }))
        });
        let dialog = Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
            div().child(menu.clone()).into_any_element()
        })
        .on_close_request(|_, _| false)
        .on_dismiss_attempt({
            let dismiss_attempts = dismiss_attempts.clone();
            move |details| dismiss_attempts.borrow_mut().push(details)
        });
        host.update(cx, |host, cx| host.open(dialog, window, cx).0)
    });
    cx.run_until_parked();
    let trigger = cx.update(|window, cx| {
        window.activate_window();
        let trigger = controller.trigger_element(cx).unwrap();
        trigger.focus.focus(window, cx);
        trigger
    });
    cx.run_until_parked();
    let origin = trigger.bounds.center();
    let touch = |cx: &mut gpui::VisualTestContext, phase| {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position: origin,
            ..Default::default()
        });
    };
    let advance_hold = |cx: &mut gpui::VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(550));
        cx.run_until_parked();
    };

    for cancel_before_escape in [false, true] {
        touch(cx, TouchPhase::Started);
        if cancel_before_escape {
            touch(cx, TouchPhase::Cancelled);
        }
        cx.simulate_keystrokes("escape");
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        let details = dismiss_attempts.borrow_mut().pop().unwrap();
        assert_eq!(details.reason, DismissAttemptReason::EscapeKey);
        let Some(InputEvent::Key(key)) = details.event.as_ref() else {
            panic!("dialog dismissal lost the Escape key event");
        };
        assert_eq!(key.keystroke.key, "escape");
        assert_eq!(details.event.unwrap().source(), ChangeSource::Keyboard);
        advance_hold(cx);
        assert!(!controller.is_open());
        if !cancel_before_escape {
            touch(cx, TouchPhase::Ended);
        }
    }

    touch(cx, TouchPhase::Started);
    advance_hold(cx);
    assert!(controller.is_open());
    touch(cx, TouchPhase::Ended);
    let outside_panel = point(trigger.bounds.left() + px(2.), origin.y);
    let panel = cx.update(|_, cx| controller.popup_element(cx).unwrap().bounds);
    assert!(trigger.bounds.contains(&outside_panel));
    assert!(!panel.contains(&outside_panel));
    cx.simulate_mouse_down(outside_panel, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside_panel, MouseButton::Left, Modifiers::default());
    assert!(!controller.is_open());
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    assert!(dismiss_attempts.borrow().is_empty());
}

#[gpui::test]
fn scrollable_dialog_keeps_submenu_above_controls_and_inside_window(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollSource, TouchPhase};

    let page_presses = Rc::new(Cell::new(0));
    let (host, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
            presses: page_presses.clone(),
        });
        page.read(cx).focus.clone().focus(window, cx);
        OverlayHost::new(page, window, cx)
    });
    let opener = cx.update(|window, cx| window.focused(cx).unwrap());
    let selections = Rc::new(RefCell::new(Vec::new()));
    let (id, dialog, menu, viewport) = cx.update(|window, cx| {
        let menu = cx.new(|cx| {
            Menu::new(
                "File",
                vec![
                    MenuItem::submenu(
                        "export",
                        "Export",
                        vec![MenuItem::action("pdf", "PDF").into()],
                    )
                    .into(),
                ],
                window,
                cx,
            )
            .parts(dialog_menu_parts())
        });
        let observed = selections.clone();
        cx.subscribe(&menu, move |_, selection: &MenuSelection, _| {
            observed.borrow_mut().push(selection.path.clone());
        })
        .detach();
        let child = menu.clone();
        let viewport = window.viewport_size();
        let (id, dialog) = host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div()
                        .w(px(200.))
                        .child(div().h(px(100.)))
                        .child(child.clone())
                        .child(
                            div()
                                .id("neighbor")
                                .debug_selector(|| "neighbor".into())
                                .h(viewport.height * 2.)
                                .on_click(|_, _, _| {
                                    panic!("click reached the control behind the menu")
                                }),
                        )
                        .into_any_element()
                }),
                window,
                cx,
            )
        });
        (id, dialog, menu, viewport)
    });
    cx.simulate_accessibility_activation();
    let bounds = dialog_bounds(&dialog, cx);
    let scroll = |cx: &mut gpui::VisualTestContext, distance: f32| {
        let before = cx.debug_bounds("menu-trigger-0").unwrap().top();
        cx.simulate_event(ScrollEvent {
            position: bounds.center(),
            delta: ScrollDelta::Pixels(point(px(0.), px(-distance))),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-trigger-0").unwrap().top() < before);
    };
    scroll(cx, 30.);
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    assert_dialog_menu(cx, &[("File", "Export")]);
    scroll(cx, 30.);
    let export = cx.debug_bounds("menu-item-1").unwrap().center();
    assert!(cx.debug_bounds("neighbor").unwrap().contains(&export));
    assert!(bounds.contains(&export));
    cx.simulate_click(export, Modifiers::default());
    assert_dialog_menu(cx, &[("File", "Export"), ("Export", "PDF")]);
    cx.simulate_keystrokes("escape");
    assert_dialog_menu(cx, &[("File", "Export")]);
    menu.read_with(cx, |m, _| {
        assert_eq!(m.highlighted().unwrap().value, "export")
    });
    cx.simulate_keystrokes("escape");
    assert_dialog_menu(cx, &[]);
    cx.update(|window, cx| assert!(menu.read(cx).focus_handle(cx).is_focused(window)));
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));

    let corner = point(bounds.right() - px(2.), bounds.bottom() - px(2.));
    cx.update(|window, cx| menu.update(cx, |m, cx| m.open_at(corner, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("down right");
    assert_dialog_menu(cx, &[("File", "Export"), ("Export", "PDF")]);
    let item = cx.debug_bounds("menu-item-0").unwrap();
    assert!(item.bottom() <= viewport.height && item.right() <= viewport.width);
    assert_active_item(cx, "PDF");
    cx.simulate_keystrokes("escape");
    assert_active_item(cx, "Export");
    cx.simulate_keystrokes("escape");
    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(tree["active_descendant_focus"].is_null());
    let button_id = tree["gpui_focus"].as_str().expect("focused menu button");
    assert_eq!(tree["nodes"][button_id]["aria"]["role"], "Button");
    assert_eq!(tree["nodes"][button_id]["aria"]["label"], "File");
    assert_dialog_menu(cx, &[]);

    cx.simulate_keystrokes("down right");
    scroll(cx, 200.);
    assert!(cx.debug_bounds("menu-trigger-0").unwrap().bottom() < bounds.top());
    assert_dialog_menu(cx, &[("File", "Export"), ("Export", "PDF")]);
    let item = cx.debug_bounds("menu-item-0").unwrap();
    assert!(item.top() >= px(0.) && item.right() <= viewport.width);
    assert!(!bounds.contains(&item.center()));
    cx.simulate_click(item.center(), Modifiers::default());
    assert_eq!(
        selections.borrow().as_slice(),
        &[vec!["File", "export", "pdf"]]
    );
    assert_eq!(page_presses.get(), 0);
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
    assert_dialog_menu(cx, &[]);
    cx.simulate_keystrokes("escape");
    assert!(host.read_with(cx, |host, _| host.top()).is_none());
    cx.update(|window, _| assert!(opener.is_focused(window)));
}

#[gpui::test]
fn dialog_menu_keeps_its_tab_position_and_click_target_when_trigger_scrolls_away(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let clicks = Rc::new(Cell::new(0));
    let (id, dialog, menu, before, after) = cx.update(|window, cx| {
        let menu = cx.new(|cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .parts(dialog_menu_parts())
        });
        let observed = clicks.clone();
        cx.subscribe(&menu, move |_, _: &MenuSelection, _| {
            observed.set(observed.get() + 1)
        })
        .detach();
        let before = cx.focus_handle().tab_stop(true);
        let after = cx.focus_handle().tab_stop(true);
        let stops = [before.clone(), after.clone()];
        let child = menu.clone();
        let (id, dialog) = host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |window, _| {
                    div()
                        .w(px(80.))
                        .child(div().track_focus(&stops[0]).child("Before"))
                        .child(child.clone())
                        .child(div().track_focus(&stops[1]).child("After"))
                        .child(div().h(window.viewport_size().height * 2.))
                        .into_any_element()
                }),
                window,
                cx,
            )
        });
        (id, dialog, menu, before, after)
    });
    cx.simulate_accessibility_activation();
    let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    assert_dialog_menu(cx, &[("File", "Save")]);
    cx.simulate_click(trigger, Modifiers::default());
    assert_dialog_menu(cx, &[]);
    cx.focus(&menu);
    cx.simulate_keystrokes("down ctrl-tab");
    assert_active_item(cx, "Save");
    cx.simulate_keystrokes("escape");
    for (keys, target) in [("down tab", after), ("down shift-tab", before)] {
        cx.focus(&menu);
        cx.simulate_keystrokes(keys);
        cx.update(|window, _| assert!(target.is_focused(window), "{keys}"));
        assert_dialog_menu(cx, &[]);
    }
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    let bounds = dialog_bounds(&dialog, cx);
    cx.simulate_event(ScrollEvent {
        position: bounds.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-200.))),
        modifiers: Modifiers::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("menu-trigger-0").unwrap().bottom() < bounds.top());
    let item = cx.debug_bounds("menu-item-0").unwrap();
    let click = point(item.right() - px(5.), item.center().y);
    assert!(!bounds.contains(&click));
    cx.simulate_click(click, Modifiers::default());
    assert_eq!(clicks.get(), 1);
    assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
}

#[gpui::test]
fn tab_from_open_menu_wraps_at_dialog_edges(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let (first, middle, last) = cx.update(|window, cx| {
        use crate::menubar::Menubar;
        let first = cx.new(|cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
        });
        let last = cx.new(|cx| {
            Menu::new(
                "View",
                vec![MenuItem::action("zoom", "Zoom").into()],
                window,
                cx,
            )
        });
        let middle = cx.focus_handle().tab_stop(true);
        let (start, stop, end) = (first.clone(), middle.clone(), last.clone());
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div()
                        .child(Menubar::new().child(start.clone()))
                        .child(div().track_focus(&stop).child("Other"))
                        .child(end.clone())
                        .into_any_element()
                }),
                window,
                cx,
            )
        });
        (first, middle, last)
    });
    cx.run_until_parked();
    cx.focus(&last);
    cx.simulate_keystrokes("down");
    assert!(last.read_with(cx, |m, _| m.value().is_some()));
    cx.simulate_keystrokes("tab");
    cx.update(|window, app| {
        assert!(last.read(app).value().is_none());
        assert!(
            first.read(app).focus_handle(app).is_focused(window),
            "Tab must wrap to the first trigger"
        )
    });
    cx.simulate_keystrokes("down");
    assert!(first.read_with(cx, |m, _| m.value().is_some()));
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, app| {
        assert!(first.read(app).value().is_none());
        assert!(
            last.read(app).focus_handle(app).is_focused(window),
            "Shift+Tab must wrap to the last trigger"
        )
    });
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, _| assert!(middle.is_focused(window)));
}

#[gpui::test]
fn detached_menu_tabs_from_the_trigger_at_both_dialog_edges(cx: &mut TestAppContext) {
    use crate::menu::{MenuOpenChangeReason, MenuTrigger, create_menu_controller};

    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let controller = create_menu_controller();
    let (id, first, last) = cx.update(|window, cx| {
        let menu = cx.new(|cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .controller(controller.clone(), cx)
            .external_triggers()
            .on_open_change(|open, details| {
                if !open {
                    assert_eq!(details.reason, MenuOpenChangeReason::FocusOut);
                }
            })
        });
        let first = cx.focus_handle().tab_stop(true);
        let last = cx.focus_handle().tab_stop(true);
        let edges = [first.clone(), last.clone()];
        let buttons = controller.clone();
        let dialog = Popup::centered("Editor", gpui::Role::Dialog, move |window, cx| {
            let button = |id: &'static str, window: &mut Window, cx: &mut App| {
                MenuTrigger::new(Default::default(), move |_| div().child(id))
                    .bind(id, id, &buttons, window, cx)
            };
            div()
                .child(button("Start", window, cx))
                .child(div().track_focus(&edges[0]).child("Previous"))
                .child(menu.clone())
                .child(div().track_focus(&edges[1]).child("Next"))
                .child(button("End", window, cx))
                .into_any_element()
        });
        let (id, _) = host.update(cx, |host, cx| host.open(dialog, window, cx));
        (id, first, last)
    });
    settle_dialog(cx);
    let (start, end) = cx.update(|window, cx| {
        first.focus(window, cx);
        window.focus_prev(cx);
        let start = window.focused(cx).unwrap();
        last.focus(window, cx);
        window.focus_next(cx);
        (start, window.focused(cx).unwrap())
    });
    assert_ne!(start, end);
    for (key, origin, destination) in [("tab", &end, &start), ("shift-tab", &start, &end)] {
        cx.simulate_keystrokes("down");
        assert!(controller.is_open());
        cx.update(|_, cx| assert_eq!(&controller.trigger_element(cx).unwrap().focus, origin));
        cx.simulate_keystrokes(key);
        settle_dialog(cx);
        assert!(!controller.is_open());
        cx.update(|window, cx| {
            assert!(destination.is_focused(window), "{key}");
            assert_eq!(host.read(cx).top(), Some(id));
        });
    }
}
