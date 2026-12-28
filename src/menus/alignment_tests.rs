use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuCheckboxItem, MenuCheckboxItemProps, MenuCloseOptions, MenuItemIcon, MenuItemIconProps,
    MenuOptions as RootOptions, MenuRadioGroup, MenuRadioGroupProps, MenuRadioItemProps,
    MenuShortcut, MenuShortcutProps, create_menu_controller,
};
use gpui::{Keystroke, TestAppContext, VisualContext};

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
    menu.read_with(cx, |menu, _| assert!(!menu.open && menu.trail.is_empty()));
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
        assert!(controller.show(Default::default(), window, cx));
        assert_eq!(completed.borrow().as_slice(), &[true]);
        assert!(controller.close(MenuCloseOptions::default(), cx));
        assert_eq!(completed.borrow().as_slice(), &[true, false]);
    });
}
