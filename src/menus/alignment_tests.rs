use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuCheckboxItem, MenuCheckboxItemProps, MenuCloseOptions, MenuItemIcon, MenuItemIconProps,
    MenuOptions as RootOptions, MenuRadioGroup, MenuRadioGroupProps, MenuRadioItemProps,
    MenuShortcut, MenuShortcutProps, create_menu_controller,
};
use gpui::{Keystroke, TestAppContext, VisualContext};

// GPUI rebuilds the owning view. Compare the states delivered to the actual
// row and indicator renderers separately from kernel subscription counts.
#[gpui::test]
fn menu_checkbox_and_highlight_change_only_the_affected_render_states(cx: &mut TestAppContext) {
    use crate::menu::{MenuItemIndicator, MenuItemIndicatorProps};

    for count in [10, 500, 2000] {
        let states = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let checkbox = |key: &'static str| {
                MenuCheckboxItem::entry(MenuCheckboxItemProps {
                    value: key.into(),
                    label: key.into(),
                    checked: None,
                    default_checked: false,
                    disabled: false,
                    close_on_select: false,
                    on_checked_change: None,
                })
            };
            let mut items = vec![checkbox("wrap"), checkbox("minimap"), MenuEntry::Separator];
            items
                .extend((0..count).map(|i| MenuItem::action(format!("item-{i}"), "Action").into()));
            let rows = states.clone();
            Menu::new("View", items, window, cx).parts(MenuParts {
                item: Rc::new(move |item| {
                    let key = &item.item.value;
                    rows.borrow_mut()
                        .insert(key.to_string(), (item.highlighted, item.checked));
                    let indicator = MenuItemIndicator::bind(
                        &item,
                        MenuItemIndicatorProps { keep_mounted: true },
                        |mark| {
                            rows.borrow_mut()
                                .insert(format!("{key}-check"), (false, Some(mark.checked)));
                            div()
                        },
                    );
                    div().h(px(20.)).child(item.item.label).children(indicator)
                }),
                ..Default::default()
            })
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        let mut expected = states.take();
        assert_eq!(expected.len(), count + 4);
        assert_eq!(
            expected.insert("wrap".into(), (true, Some(true))),
            Some((true, Some(false)))
        );
        assert_eq!(
            expected.insert("wrap-check".into(), (false, Some(true))),
            Some((false, Some(false)))
        );
        cx.simulate_keystrokes("enter");
        crate::testing::settle(cx);
        menu.read_with(cx, |menu, _| assert!(menu.is_open()));
        assert_eq!(states.take(), expected);
        cx.simulate_keystrokes("down down down");
        crate::testing::settle(cx);
        expected.get_mut("wrap").unwrap().0 = false;
        expected.get_mut("item-1").unwrap().0 = true;
        assert_eq!(states.take(), expected);
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        expected.get_mut("item-1").unwrap().0 = false;
        expected.get_mut("item-2").unwrap().0 = true;
        assert_eq!(states.take(), expected);
    }
}

#[gpui::test]
fn menu_radio_activation_reports_its_group_and_leaves_empty_groups_unset(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let radio = |value: &str, label: &str| MenuRadioItemProps {
        value: value.to_owned().into(),
        label: label.to_owned().into(),
        close_on_select: false,
        disabled: false,
    };
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        Menu::from_options(
            "View",
            RootOptions {
                on_value_change: Some(Rc::new(move |value, details| {
                    changes.borrow_mut().push((
                        value.clone(),
                        details.group.clone(),
                        details.change.reason,
                        details.change.source,
                    ));
                })),
                items: vec![
                    MenuRadioGroup::entry(
                        "sort",
                        None,
                        MenuRadioGroupProps {
                            value: None,
                            default_value: Some("name".into()),
                            on_value_change: None,
                        },
                        [radio("name", "Name"), radio("date", "Date")],
                    ),
                    MenuRadioGroup::entry(
                        "density",
                        None,
                        MenuRadioGroupProps {
                            value: None,
                            default_value: None,
                            on_value_change: None,
                        },
                        [radio("compact", "Compact"), radio("roomy", "Roomy")],
                    ),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    });
    menu.read_with(cx, |menu, _| {
        assert_eq!(menu.radio_value(&["View", "compact"]), None);
        assert_eq!(menu.radio_value(&["View", "roomy"]), None);
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down down enter");
    menu.read_with(cx, |menu, _| {
        assert_eq!(menu.radio_value(&["View", "name"]).as_deref(), Some("date"));
        assert_eq!(menu.radio_value(&["View", "compact"]), None);
    });
    assert_eq!(
        changes.borrow().as_slice(),
        &[(
            "date".into(),
            "sort".into(),
            MenuValueChangeReason::ItemPress,
            ChangeSource::Keyboard
        )]
    );
}

#[gpui::test]
fn menu_checkbox_keyboard_proposes_the_same_value_through_both_callbacks(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let veto = Rc::new(Cell::new(false));
    let callback = |owner| {
        let changes = changes.clone();
        let veto = veto.clone();
        Rc::new(move |checked, mut details: MenuCheckedChangeDetails<'_>| {
            changes.borrow_mut().push((
                owner,
                checked,
                details.value.clone(),
                details.change.reason,
            ));
            if owner == "menu" && veto.get() {
                details.cancel();
            }
        }) as Rc<OnMenuCheckedChange>
    };
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "View",
            RootOptions {
                items: vec![MenuCheckboxItem::entry(MenuCheckboxItemProps {
                    value: "grid".into(),
                    label: "Grid".into(),
                    checked: None,
                    default_checked: false,
                    disabled: false,
                    close_on_select: false,
                    on_checked_change: Some(callback("item")),
                })],
                on_checked_change: Some(callback("menu")),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    veto.set(true);
    cx.simulate_keystrokes("enter");
    menu.read_with(cx, |menu, _| {
        assert_eq!(menu.checkbox_value(&["View", "grid"]), Some(false))
    });
    veto.set(false);
    cx.simulate_keystrokes("enter");
    menu.read_with(cx, |menu, _| {
        assert_eq!(menu.checkbox_value(&["View", "grid"]), Some(true))
    });
    assert_eq!(
        changes.borrow().as_slice(),
        &[
            (
                "item",
                true,
                "grid".into(),
                MenuCheckedChangeReason::ItemPress
            ),
            (
                "menu",
                true,
                "grid".into(),
                MenuCheckedChangeReason::ItemPress
            ),
            (
                "item",
                true,
                "grid".into(),
                MenuCheckedChangeReason::ItemPress
            ),
            (
                "menu",
                true,
                "grid".into(),
                MenuCheckedChangeReason::ItemPress
            ),
        ]
    );
}

#[gpui::test]
fn menu_submenu_parent_close_preserves_keyboard_source(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        Menu::from_options(
            "File",
            RootOptions {
                controller: Some(controller.clone()),
                items: vec![
                    MenuItem::submenu(
                        "share",
                        "Share",
                        vec![MenuItem::action("email", "Email").into()],
                    )
                    .on_submenu_open_change(move |open, details| {
                        changes
                            .borrow_mut()
                            .push((open, details.reason, details.source))
                    })
                    .into(),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down right");
    cx.update(|_, cx| {
        assert!(controller.close(
            MenuCloseOptions {
                reason: Some(MenuOpenChangeReason::EscapeKey),
                event: Some(InputEvent::Key(KeyDownEvent {
                    keystroke: Keystroke::parse("escape").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                })),
                ..Default::default()
            },
            cx
        ))
    });
    assert_eq!(
        changes.borrow().as_slice(),
        &[
            (
                true,
                MenuOpenChangeReason::TriggerPress,
                ChangeSource::Keyboard
            ),
            (
                false,
                MenuOpenChangeReason::ParentClose,
                ChangeSource::Keyboard
            ),
        ]
    );
    menu.read_with(cx, |menu, _| {
        assert!(!menu.is_open() && menu.trail.is_empty())
    });
}

struct ShortcutPreview {
    mode: Option<bool>,
    item: MenuItem,
    observed: Rc<RefCell<Vec<String>>>,
}

impl gpui::Render for ShortcutPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = self.mode.and_then(|custom| {
            MenuShortcut::bind(
                &self.item,
                MenuShortcutProps {
                    shortcut: custom.then(|| "mod+s".into()),
                },
                cx,
                |state| {
                    self.observed.borrow_mut().push(state.text.clone());
                    let text = if custom {
                        "Search command".into()
                    } else {
                        state.text
                    };
                    div()
                        .id("menu-shortcut-hint")
                        .debug_selector(|| "menu-shortcut-hint".into())
                        .child(text)
                        .into_any_element()
                },
            )
        });
        div().flex().children(hint)
    }
}

#[gpui::test]
fn menu_shortcut_uses_explicit_keys_and_preserves_custom_children(cx: &mut TestAppContext) {
    let observed = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        assert!(
            MenuShortcut::bind(
                &MenuItem::action("clear", "Clear"),
                MenuShortcutProps::default(),
                cx,
                |_| panic!("absent keys should not render")
            )
            .is_none()
        );
        let mut item = MenuItem::action("search", "Search");
        item.shortcut = Some("mod+k".into());
        ShortcutPreview {
            mode: Some(false),
            item,
            observed: observed.clone(),
        }
    });
    let platform = cx.update(|_, cx| {
        if crate::platform::is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        }
    });
    let generated_width = cx.debug_bounds("menu-shortcut-hint").unwrap().size.width;
    assert_eq!(
        observed.borrow().last(),
        Some(&crate::platform::format_shortcut("mod+k", platform))
    );
    view.update(cx, |view, cx| {
        view.mode = Some(true);
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(
        observed.borrow().last(),
        Some(&crate::platform::format_shortcut("mod+s", platform))
    );
    let custom_width = cx.debug_bounds("menu-shortcut-hint").unwrap().size.width;
    assert!(
        custom_width > generated_width,
        "custom text should determine the mounted width"
    );
    view.update(cx, |view, cx| {
        view.mode = None;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert!(cx.debug_bounds("menu-shortcut-hint").is_none());
}

#[gpui::test]
fn menu_item_icon_mirrors_only_in_rtl_and_keeps_the_item_name(cx: &mut TestAppContext) {
    let mirror = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let mirror = mirror.clone();
        Menu::new(
            "Edit",
            vec![
                MenuItem::action("search", "Search").into(),
                MenuItem::action("clear", "Clear").into(),
            ],
            window,
            cx,
        )
        .parts(MenuParts {
            item: Rc::new(move |state| {
                let mut item = div().child(state.item.label.clone());
                if state.item.value.as_ref() == "search" {
                    for (rtl, enabled) in [(true, false), (false, true), (true, true)] {
                        let icon = MenuItemIcon::bind(
                            &state,
                            MenuItemIconProps {
                                item: Some("search".into()),
                                mirror: enabled,
                            },
                            |icon| {
                                assert_eq!(icon.mirror, enabled);
                                mirror.borrow_mut().push(icon.mirror && rtl);
                                div().size(px(10.)).into_any_element()
                            },
                        )
                        .unwrap();
                        item = item.child(icon);
                    }
                } else {
                    assert!(
                        MenuItemIcon::bind(
                            &state,
                            MenuItemIconProps {
                                item: Some("search".into()),
                                mirror: true,
                            },
                            |_| panic!("a different item must not render the icon")
                        )
                        .is_none()
                    );
                }
                item
            }),
            ..Default::default()
        })
    });
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    assert!(
        mirror
            .borrow()
            .as_chunks::<3>()
            .0
            .contains(&[false, false, true])
    );
    let tree = cx.update(|window, _| {
        serde_json::from_str::<Value>(&window.debug_a11y_tree_json().unwrap()).unwrap()
    });
    assert!(
        tree["nodes"].as_object().unwrap().values().any(|node| {
            node["aria"]["role"] == "MenuItem" && node["aria"]["label"] == "Search"
        })
    );
}

#[gpui::test]
fn menu_zero_duration_open_and_close_report_completion_synchronously(cx: &mut TestAppContext) {
    let completed = Rc::new(RefCell::new(Vec::new()));
    let controller = create_menu_controller();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let completed = completed.clone();
        Menu::from_options(
            "File",
            RootOptions {
                controller: Some(controller.clone()),
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change_complete: Some(Rc::new(move |open| {
                    completed.borrow_mut().push(open)
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        drop(controller.show(Default::default(), None, window, cx));
        assert!(controller.is_open());
        assert_eq!(completed.borrow().as_slice(), &[true]);
        assert!(controller.close(MenuCloseOptions::default(), cx));
        assert_eq!(completed.borrow().as_slice(), &[true, false]);
    });
}

fn controlled_menu(
    cx: &mut TestAppContext,
    open: bool,
    on_open_change: Option<Rc<OnMenuOpenChange>>,
) -> (
    crate::menu::MenuController,
    Entity<Menu>,
    &mut gpui::VisualTestContext,
) {
    let controller = create_menu_controller();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "File",
            RootOptions {
                open: Some(open),
                controller: Some(controller.clone()),
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    (controller, menu, cx)
}

#[gpui::test]
async fn menu_abort_before_controlled_open_keeps_the_shared_result_pending(
    cx: &mut TestAppContext,
) {
    let (controller, menu, cx) = controlled_menu(cx, false, None);
    let (abort, signal) = futures_channel::oneshot::channel();
    let mut first = std::pin::pin!(cx.update(|window, cx| {
        controller.open(
            crate::menu::MenuOpenOptions {
                signal: Some(signal),
                payload: Some(Some("report".into())),
                ..Default::default()
            },
            window,
            cx,
        )
    }));
    abort.send(()).unwrap();
    cx.run_until_parked();
    assert!(futures_util::poll!(first.as_mut()).is_pending());
    menu.update(cx, |menu, cx| menu.set_controlled_open(true, cx));
    let mut second = std::pin::pin!(cx.update(|window, cx| {
        let second = controller.open(Default::default(), window, cx);
        assert_eq!(controller.get_payload(), Some("report".into()));
        assert!(controller.close(
            MenuCloseOptions {
                reason: Some(MenuOpenChangeReason::EscapeKey),
                return_value: Some("saved".into()),
                ..Default::default()
            },
            cx
        ));
        assert!(controller.is_open());
        second
    }));
    assert!(futures_util::poll!(first.as_mut()).is_pending());
    assert!(futures_util::poll!(second.as_mut()).is_pending());
    menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
    for result in [first.await, second.await] {
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
        );
        assert_eq!(result.return_value.as_deref(), Some("saved"));
    }
}

#[gpui::test]
async fn menu_veto_clears_an_earlier_unapplied_close_result(cx: &mut TestAppContext) {
    let (controller, menu, cx) = controlled_menu(
        cx,
        true,
        Some(Rc::new(|open, details| {
            assert!(!open);
            match details.return_value.map(SharedString::as_ref) {
                Some("proposed") => assert_eq!(details.reason, MenuOpenChangeReason::EscapeKey),
                Some("vetoed") => details.cancel(),
                other => panic!("unexpected close value {other:?}"),
            }
        })),
    );
    let result = cx.update(|window, cx| {
        let result = controller.open(Default::default(), window, cx);
        for (reason, value, accepted) in [
            (MenuOpenChangeReason::EscapeKey, "proposed", true),
            (MenuOpenChangeReason::ClosePress, "vetoed", false),
        ] {
            assert_eq!(
                controller.close(
                    MenuCloseOptions {
                        reason: Some(reason),
                        return_value: Some(value.into()),
                        ..Default::default()
                    },
                    cx
                ),
                accepted
            );
        }
        assert!(controller.is_open());
        result
    });
    menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
    let result = result.await;
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
    );
    assert_eq!(result.source, ChangeSource::Programmatic);
    assert_eq!(result.return_value, None);
}

#[gpui::test]
fn menu_wait_is_invalidated_by_owner_close_only(cx: &mut TestAppContext) {
    let (controller, menu, cx) = controlled_menu(cx, false, None);
    let path = &["File", "save"];
    let completed = Rc::new(RefCell::new(Vec::new()));
    for open in [true, false] {
        cx.update(|_, cx| {
            let completions = completed.clone();
            controller.wait(
                path,
                Task::ready(Ok(())),
                move |_| completions.borrow_mut().push(open),
                cx,
            );
            assert!(controller.is_pending(path, cx));
            menu.update(cx, |menu, cx| menu.set_controlled_open(open, cx));
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert!(!controller.is_pending(path, cx)));
    }
    assert_eq!(*completed.borrow(), [true]);
}

#[gpui::test]
fn menu_controller_open_preserves_event_and_hide_reports_the_controlled_proposal(
    cx: &mut TestAppContext,
) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let heard = calls.clone();
    let (controller, menu, cx) = controlled_menu(
        cx,
        false,
        Some(Rc::new(move |open, details| {
            assert!(details.return_value.is_none());
            if open {
                let Some(InputEvent::Key(key)) = &details.event else {
                    panic!("lost opening key")
                };
                assert_eq!(key.keystroke.key, "enter");
            }
            assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
            assert_eq!(details.source, ChangeSource::Programmatic);
            heard.borrow_mut().push(open);
        })),
    );
    let _result = cx.update(|window, cx| {
        controller.open(
            crate::menu::MenuOpenOptions {
                event: Some(InputEvent::Key(KeyDownEvent {
                    keystroke: Keystroke::parse("enter").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    menu.update(cx, |menu, cx| menu.set_controlled_open(true, cx));
    cx.update(|_, cx| {
        assert!(controller.hide(cx));
        assert!(controller.is_open());
    });
    assert_eq!(*calls.borrow(), [true, false]);
}

#[gpui::test]
async fn menu_abort_after_owner_open_can_be_vetoed(cx: &mut TestAppContext) {
    let attempts = Rc::new(Cell::new(0));
    let heard = attempts.clone();
    let (controller, menu, cx) = controlled_menu(
        cx,
        false,
        Some(Rc::new(move |open, details| {
            if !open {
                assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
                assert!(details.return_value.is_none());
                heard.set(heard.get() + 1);
                details.cancel();
            }
        })),
    );
    let (abort, signal) = futures_channel::oneshot::channel();
    let mut result = std::pin::pin!(cx.update(|window, cx| {
        controller.open(
            crate::menu::MenuOpenOptions {
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        )
    }));
    menu.update(cx, |menu, cx| menu.set_controlled_open(true, cx));
    abort.send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(attempts.get(), 1);
    assert!(futures_util::poll!(result.as_mut()).is_pending());
    cx.update(|_, cx| {
        assert!(controller.is_open());
        assert!(!controller.hide(cx));
    });
    assert_eq!(attempts.get(), 2);
    menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
    assert_eq!(
        result.await.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
    );
}

#[gpui::test]
fn menu_wait_rechecks_the_session_after_pending_observers_run(cx: &mut TestAppContext) {
    let (controller, menu, cx) = controlled_menu(cx, true, None);
    let path = &["File", "save"];
    let completed = Rc::new(Cell::new(false));
    let _watch = cx.update(|_, cx| {
        let completed = completed.clone();
        let watch = cx.observe(&menu, move |menu, cx| {
            if !menu.read(cx).action_pending(path) {
                menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
            }
        });
        controller.wait(path, Task::ready(Ok(())), move |_| completed.set(true), cx);
        watch
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(!controller.is_pending(path, cx));
        assert!(!controller.is_open());
    });
    assert!(!completed.get());
}
