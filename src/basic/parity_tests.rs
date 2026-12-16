use super::*;

fn accessibility_nodes(visual: &mut VisualTestContext) -> Vec<Value> {
    visual.update(|window, _| {
        let tree: Value = serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|node| node["aria"].clone())
            .collect()
    })
}

#[test]
fn pagination_range_shapes_and_bounds() {
    use PaginationItem::{GapEnd, GapStart, Page};

    let range = |page, count| PageModel::new(page, count).items(1, 1);
    assert!(range(1, 0).is_empty());
    assert_eq!(range(1, 1), [Page(1)]);
    assert_eq!(range(1, 2), [Page(1), Page(2)]);
    assert_eq!(range(4, 7), (1..=7).map(Page).collect::<Vec<_>>());
    for page in 1..=8 {
        let expected = if page <= 4 {
            [Page(1), Page(2), Page(3), Page(4), Page(5), GapEnd, Page(8)]
        } else {
            [
                Page(1),
                GapStart,
                Page(4),
                Page(5),
                Page(6),
                Page(7),
                Page(8),
            ]
        };
        assert_eq!(range(page, 8), expected);
    }
    assert_eq!(
        range(5, 10),
        [
            Page(1),
            GapStart,
            Page(4),
            Page(5),
            Page(6),
            GapEnd,
            Page(10)
        ]
    );
    assert_eq!(
        range(50, 100),
        [
            Page(1),
            GapStart,
            Page(49),
            Page(50),
            Page(51),
            GapEnd,
            Page(100)
        ]
    );
    assert_eq!(
        range(4, 10),
        [
            Page(1),
            Page(2),
            Page(3),
            Page(4),
            Page(5),
            GapEnd,
            Page(10)
        ]
    );
    assert_eq!(
        range(7, 10),
        [
            Page(1),
            GapStart,
            Page(6),
            Page(7),
            Page(8),
            Page(9),
            Page(10)
        ]
    );
    assert_eq!(range(0, 10), range(1, 10));
    assert_eq!(range(99, 10), range(10, 10));
    assert_eq!(range(1, 10), range(4, 10));
    assert_eq!(range(10, 10), range(7, 10));
    assert_eq!(
        range(500_000, 1_000_000),
        [
            Page(1),
            GapStart,
            Page(499_999),
            Page(500_000),
            Page(500_001),
            GapEnd,
            Page(1_000_000)
        ]
    );
    assert_eq!(
        PageModel::new(1, 20).items(1, 0),
        [Page(1), Page(2), Page(3), Page(4), GapEnd]
    );
    assert_eq!(
        PageModel::new(2, 20).items(1, 0),
        [Page(1), Page(2), Page(3), Page(4), GapEnd]
    );
    assert_eq!(
        PageModel::new(20, 20).items(1, 0),
        [GapStart, Page(17), Page(18), Page(19), Page(20)]
    );
    assert_eq!(
        PageModel::new(10, 20).items(1, 2),
        [
            Page(1),
            Page(2),
            GapStart,
            Page(9),
            Page(10),
            Page(11),
            GapEnd,
            Page(19),
            Page(20)
        ]
    );
    assert_eq!(
        PageModel::new(10, 20).items(1, 0),
        [GapStart, Page(9), Page(10), Page(11), GapEnd]
    );
    for siblings in 0..=4 {
        let items = PageModel::new(50, 100).items(siblings, 1);
        assert_eq!(
            items[2..items.len() - 2],
            ((50 - siblings)..=(50 + siblings))
                .map(Page)
                .collect::<Vec<_>>()
        );
    }
    for (total, size, count) in [
        (95, 10, 10),
        (100, 10, 10),
        (101, 10, 11),
        (0, 10, 1),
        (10, 0, 1),
    ] {
        assert_eq!(PageModel::page_count_for(total, size), count);
    }
    assert_eq!(PageModel::new(3, 0).page(), 1);
    assert_eq!(PageModel::new(0, 5).page(), 1);
    assert_eq!(PageModel::new(6, 5).page(), 5);
}

#[test]
fn pagination_range_invariants_across_counts() {
    use PaginationItem::Page;
    for (count, siblings, boundaries) in [
        (10, 1, 1),
        (100, 2, 1),
        (37, 0, 0),
        (50, 3, 2),
        (12, 1, 2),
        (1000, 1, 1),
    ] {
        let expected_len = PageModel::new(1, count).items(siblings, boundaries).len();
        for page in 1..=count {
            assert_eq!(
                PageModel::new(page, count)
                    .items(siblings, boundaries)
                    .len(),
                expected_len
            );
        }
    }
    for count in [1, 2, 7, 8, 9, 10, 15, 23, 64, 100] {
        for page in 1..=count {
            let items = PageModel::new(page, count).items(1, 1);
            let pages: Vec<_> = items
                .iter()
                .filter_map(|item| match item {
                    Page(page) => Some(*page),
                    _ => None,
                })
                .collect();
            assert_eq!(pages.first(), Some(&1));
            assert_eq!(pages.last(), Some(&count));
            assert!(pages.contains(&page));
            assert!(pages.windows(2).all(|pair| pair[0] < pair[1]));
            for gap in items
                .windows(3)
                .filter(|triple| !matches!(triple[1], Page(_)))
            {
                let [Page(before), _, Page(after)] = gap else {
                    panic!("adjacent gaps")
                };
                assert!(after - before > 2);
            }
        }
    }
}

#[gpui::test]
fn pagination_commands_clamp_veto_and_cooperate_with_controlled_owner(cx: &mut TestAppContext) {
    let requests = Rc::new(RefCell::new(Vec::new()));
    let view = cx.new(|cx| {
        Pagination::from_total(1, 60, 20, cx).with_change_handler(false, {
            let requests = requests.clone();
            move |request, _| requests.borrow_mut().push(*request.next)
        })
    });
    view.update(cx, |view, cx| {
        assert_eq!(view.page(), 1);
        assert_eq!(view.page_count(), 3);
        assert!(!view.previous_page(cx));
        assert!(view.next_page(cx));
        assert!(view.last_page(cx));
        assert!(!view.next_page(cx));
        assert_eq!(view.page(), 3);
        assert!(view.first_page(cx));
        assert!(view.set_page(9, cx));
        assert_eq!(view.page(), 3);
        assert!(!view.set_page(3, cx));
    });
    assert_eq!(
        requests
            .borrow()
            .iter()
            .map(|request| (request.page, request.source))
            .collect::<Vec<_>>(),
        [2, 3, 1, 3].map(|page| (page, PageChangeSource::Programmatic))
    );
    let veto = cx.new(|cx| {
        Pagination::new(1, 4, cx).with_change_handler(false, |request, _| request.cancel())
    });
    veto.update(cx, |view, cx| {
        assert!(!view.next_page(cx));
        assert_eq!(view.page(), 1);
    });
    let controlled = cx.new(|cx| Pagination::new(9, 10, cx).with_change_handler(true, |_, _| {}));
    controlled.update(cx, |view, cx| {
        assert!(view.previous_page(cx));
        assert_eq!(view.page(), 9);
        assert!(view.set_page(10, cx));
        view.set_page_count(4, cx);
        assert_eq!(view.page(), 4);
        assert_eq!(
            view.items().as_ref(),
            [1, 2, 3, 4].map(PaginationItem::Page)
        );
    });
    let range = cx.new(|cx| Pagination::new(10, 20, cx));
    range.update(cx, |view, cx| {
        let first = view.items();
        assert!(Rc::ptr_eq(&first, &view.items()));
        assert!(view.next_page(cx));
        assert!(!Rc::ptr_eq(&first, &view.items()));
    });
}

#[gpui::test]
fn pagination_step_uses_latest_page_and_keeps_disabled_link_semantics(cx: &mut TestAppContext) {
    let links = cx.clone();
    let (view, visual) = cx.add_window_view(|_, cx| {
        Pagination::new(2, 5, cx)
            .with_page_links(|page| format!("https://example.com/{page}").into())
    });
    visual.simulate_accessibility_activation();
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| node["label"] == "Page 2"
        && node["role"] == "Link"
        && node["description"] == "Current page"));
    visual.focus(&view);
    keys(visual, "enter");
    assert_eq!(links.opened_url().as_deref(), Some("https://example.com/1"));
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| node["label"] == "Previous"
        && node["role"] == "Link"
        && node["description"] == "Unavailable"));
    view.update(visual, |view, cx| assert!(view.next_page(cx)));
    keys(visual, "enter");
    assert_eq!(view.read_with(visual, |view, _| view.page()), 1);
    keys(visual, "tab enter");
    assert_eq!(view.read_with(visual, |view, _| view.page()), 1);
}

#[gpui::test]
fn sync_button_records_errors_without_pending(cx: &mut TestAppContext) {
    use std::cell::Cell;
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, cx| {
        let attempts = Cell::new(0);
        Button::new("Save", cx)
            .with_action(move |_, _, _| {
                let attempt = attempts.replace(attempts.get() + 1);
                if attempt == 0 {
                    Err("offline".into())
                } else {
                    Ok(())
                }
            })
            .with_action_debug({
                let changes = changes.clone();
                move |event| changes.borrow_mut().push(event)
            })
    });
    visual.focus(&view);
    keys(visual, "enter");
    view.read_with(visual, |view, _| {
        assert!(!view.is_pending());
        assert_eq!(view.error().map(SharedString::as_str), Some("offline"));
    });
    assert_eq!(
        *changes.borrow(),
        [ButtonActionEvent::Error("offline".into())]
    );
    keys(visual, "enter");
    assert!(view.read_with(visual, |view, _| view.error().is_none()));
    assert_eq!(
        *changes.borrow(),
        [
            ButtonActionEvent::Error("offline".into()),
            ButtonActionEvent::ErrorCleared,
        ]
    );
}

#[gpui::test]
fn button_announces_loading_only_after_one_second_and_until_settled(cx: &mut TestAppContext) {
    use std::time::Duration;
    let app = cx.clone();
    let events = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, cx| {
        Button::new("Save", cx)
            .with_async_action(|_, _, cx| {
                let timer = cx.background_executor().timer(Duration::from_secs(2));
                async move {
                    timer.await;
                    Err("offline".into())
                }
            })
            .with_action_debug({
                let events = events.clone();
                move |event| events.borrow_mut().push(event)
            })
    });
    visual.simulate_accessibility_activation();
    visual.focus(&view);
    keys(visual, "enter");
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| {
        node["label"] == "Save"
            && node["description"] == "Pending"
            && node["on_action"]
                .as_array()
                .is_none_or(|actions| !actions.contains(&json!("Click")))
    }));
    app.executor().advance_clock(Duration::from_millis(999));
    visual.run_until_parked();
    assert!(
        !accessibility_nodes(visual)
            .iter()
            .any(|node| node["role"] == "Status")
    );
    app.executor().advance_clock(Duration::from_millis(1));
    visual.run_until_parked();
    assert_eq!(
        accessibility_nodes(visual)
            .iter()
            .filter(|node| node["role"] == "Status" && node["label"] == "Loading")
            .count(),
        1
    );
    view.update(visual, |view, cx| view.set_disabled(true, true, cx));
    app.executor().advance_clock(Duration::from_secs(1));
    visual.run_until_parked();
    assert!(
        !accessibility_nodes(visual)
            .iter()
            .any(|node| node["role"] == "Status")
    );
    keys(visual, "enter");
    assert_eq!(
        *events.borrow(),
        [
            ButtonActionEvent::Pending(true),
            ButtonActionEvent::Pending(false),
            ButtonActionEvent::Error("offline".into())
        ]
    );
}

#[gpui::test]
fn button_pending_announcement_respects_settlement_silence_and_removal(cx: &mut TestAppContext) {
    use std::time::Duration;

    struct Other;
    impl Render for Other {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    let app = cx.clone();
    for (delay, message, expected, remove) in [
        (500, "Loading", None, false),
        (1500, "", None, false),
        (1500, "Saving changes", Some("Saving changes"), false),
        (1500, "Loading", None, true),
    ] {
        let (view, visual) = cx.add_window_view(|_, cx| {
            Button::new("Save", cx)
                .with_pending_announcement(message)
                .with_async_action(move |_, _, cx| {
                    let timer = cx.background_executor().timer(Duration::from_millis(delay));
                    async move {
                        timer.await;
                        Ok(())
                    }
                })
        });
        visual.simulate_accessibility_activation();
        visual.focus(&view);
        keys(visual, "enter");
        if remove {
            visual.update(|window, cx| {
                window.replace_root(cx, |_, _| Other);
            });
            drop(view);
        }
        app.executor().advance_clock(Duration::from_secs(1));
        visual.run_until_parked();
        let nodes = accessibility_nodes(visual);
        let statuses: Vec<_> = nodes
            .iter()
            .filter(|node| node["role"] == "Status")
            .collect();
        assert_eq!(statuses.len(), usize::from(expected.is_some()));
        if let Some(label) = expected {
            assert_eq!(statuses[0]["label"], label);
        }
    }
}

#[gpui::test]
fn toggle_click_reports_native_source_and_cancel_preserves_the_pressed_state(
    cx: &mut TestAppContext,
) {
    use std::cell::Cell;

    let requests = Rc::new(RefCell::new(Vec::new()));
    let cancel = Rc::new(Cell::new(true));
    let (view, visual) = cx.add_window_view(|_, cx| {
        Toggle::new("Bold", ToggleState::Off, cx).with_change_handler(false, {
            let requests = requests.clone();
            let cancel = cancel.clone();
            move |request, _| {
                requests.borrow_mut().push((
                    request.next.0,
                    matches!(request.source, Some(ClickEvent::Mouse(_))),
                ));
                if cancel.get() {
                    request.cancel();
                }
            }
        })
    });
    visual.simulate_accessibility_activation();
    visual.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
    assert_eq!(
        view.read_with(visual, |view, _| view.state()),
        ToggleState::Off
    );
    cancel.set(false);
    visual.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
    assert_eq!(
        view.read_with(visual, |view, _| view.state()),
        ToggleState::On
    );
    assert!(
        accessibility_nodes(visual)
            .iter()
            .any(|node| node["label"] == "Bold" && node["toggled"] == "True")
    );
    view.update(visual, |view, cx| view.set_disabled(true, true, cx));
    keys(visual, "enter");
    assert_eq!(
        *requests.borrow(),
        [(ToggleState::On, true), (ToggleState::On, true)]
    );
}

#[gpui::test]
fn toggle_item_hears_before_group_and_either_can_veto(cx: &mut TestAppContext) {
    use std::cell::Cell;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let veto = Rc::new(Cell::new(1));
    let (view, visual) = cx.add_window_view(|_, cx| {
        let item = GroupItem::new("center", "Center").with_on_pressed_change({
            let calls = calls.clone();
            let veto = veto.clone();
            move |request, _| {
                assert_eq!(request.next.0, ToggleState::On);
                calls.borrow_mut().push("item");
                if veto.get() == 1 {
                    request.cancel();
                }
            }
        });
        let mut group = ToggleGroup::new(
            "Align",
            vec![GroupItem::new("left", "Left"), item],
            false,
            true,
            cx,
        )
        .with_change_handler(false, {
            let calls = calls.clone();
            let veto = veto.clone();
            move |request, _| {
                assert_eq!(request.next.0, [SharedString::from("center")]);
                calls.borrow_mut().push("group");
                if veto.get() == 2 {
                    request.cancel();
                }
            }
        });
        group.set_pressed(["left".into()], cx);
        group
    });
    visual.focus(&view);
    keys(visual, "right enter");
    assert_eq!(*calls.borrow(), ["item"]);
    assert_eq!(
        view.read_with(visual, |view, _| view.pressed()),
        [SharedString::from("left")]
    );
    veto.set(2);
    keys(visual, "enter");
    assert_eq!(*calls.borrow(), ["item", "item", "group"]);
    assert_eq!(
        view.read_with(visual, |view, _| view.pressed()),
        [SharedString::from("left")]
    );
    veto.set(0);
    keys(visual, "enter");
    assert_eq!(*calls.borrow(), ["item", "item", "group", "item", "group"]);
    assert_eq!(
        view.read_with(visual, |view, _| view.pressed()),
        [SharedString::from("center")]
    );
}

#[gpui::test]
fn toggle_group_tab_stop_prefers_pressed_enabled_and_values_follow_item_order(
    cx: &mut TestAppContext,
) {
    let view = cx.new(|cx| {
        ToggleGroup::new(
            "Format",
            vec![
                GroupItem::new("bold", "Bold").disabled(true),
                GroupItem::new("italic", "Italic"),
                GroupItem::new("underline", "Underline"),
            ],
            true,
            true,
            cx,
        )
    });
    view.update(cx, |view, cx| {
        assert_eq!(view.stop(), Some(1));
        view.set_pressed(["underline".into(), "bold".into()], cx);
        assert_eq!(
            view.pressed(),
            [SharedString::from("bold"), "underline".into()]
        );
        assert_eq!(view.stop(), Some(2));
        view.set_disabled(true, cx);
        assert_eq!(view.stop(), Some(0));
        assert!(!view.request_toggle(2, None, cx));
    });
}

#[gpui::test]
fn toolbar_reports_roles_orientation_and_disabled_groups_follow_root(cx: &mut TestAppContext) {
    let (view, visual) = cx.add_window_view(|_, cx| {
        Toolbar::with_items(
            "Tools",
            vec![
                ToolbarItem::Separator,
                ToolbarItem::Group {
                    label: "Group".into(),
                    disabled: false,
                    items: vec![ToolbarItem::Command(
                        GroupItem::new("help", "Help").with_link("https://example.com/help"),
                    )],
                },
            ],
            cx,
        )
    });
    visual.simulate_accessibility_activation();
    let nodes = accessibility_nodes(visual);
    assert!(
        nodes
            .iter()
            .any(|node| node["role"] == "Toolbar" && node["orientation"] == "Horizontal")
    );
    assert!(
        nodes
            .iter()
            .any(|node| node["role"] == "Splitter" && node["orientation"] == "Vertical")
    );
    assert!(nodes.iter().any(|node| {
        node["label"] == "Help"
            && node["role"] == "Link"
            && node["on_action"]
                .as_array()
                .unwrap()
                .contains(&json!("Click"))
    }));
    view.update(visual, |view, cx| {
        view.set_navigation(
            RovingFocus {
                orientation: Orientation::Vertical,
                wrap: true,
                rtl: false,
            },
            cx,
        );
        view.set_disabled(true, cx);
    });
    let nodes = accessibility_nodes(visual);
    assert!(
        nodes
            .iter()
            .any(|node| node["role"] == "Toolbar" && node["orientation"] == "Vertical")
    );
    assert!(
        nodes
            .iter()
            .any(|node| node["role"] == "Splitter" && node["orientation"] == "Horizontal")
    );
    assert!(nodes.iter().any(|node| {
        node["label"] == "Help"
            && node["role"] == "Link"
            && node["description"] == "Unavailable"
            && node["on_action"]
                .as_array()
                .is_none_or(|actions| !actions.contains(&json!("Click")))
    }));
    assert!(
        nodes
            .iter()
            .any(|node| node["role"] == "Group" && node["label"] == "Group")
    );
}

#[gpui::test]
fn collapsible_mount_and_keyboard_lifecycle(cx: &mut TestAppContext) {
    use std::cell::Cell;
    for keep_mounted in [false, true] {
        let renders = Rc::new(Cell::new(0));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, visual) = cx.add_window_view(|_, cx| {
            let view = Collapsible::new(
                "Details",
                false,
                {
                    let renders = renders.clone();
                    move |_, _| {
                        renders.set(renders.get() + 1);
                        div()
                    }
                },
                cx,
            )
            .with_change_handler(false, {
                let requests = requests.clone();
                move |request, _| {
                    requests
                        .borrow_mut()
                        .push((request.next.0, request.source.is_some()))
                }
            });
            if keep_mounted {
                view.keep_mounted()
            } else {
                view
            }
        });
        visual.simulate_accessibility_activation();
        visual.focus(&view);
        assert_eq!(renders.get() > 0, keep_mounted);
        assert!(requests.borrow().is_empty());
        assert!(
            accessibility_nodes(visual)
                .iter()
                .any(|node| node["label"] == "Details" && node["expanded"] == false)
        );
        visual.simulate_keystrokes("space");
        visual.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("shift").unwrap(),
        });
        assert!(!view.read_with(visual, |view, _| view.is_open()));
        visual.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("space").unwrap(),
        });
        assert!(view.read_with(visual, |view, _| view.is_open()));
        assert!(
            accessibility_nodes(visual)
                .iter()
                .any(|node| node["label"] == "Details" && node["expanded"] == true)
        );
        assert!(renders.get() > 0);
        view.update(visual, |view, cx| {
            view.set_disabled(true, cx);
            assert!(view.change_open(false, cx));
        });
        keys(visual, "enter");
        assert_eq!(*requests.borrow(), [(true, true), (false, false)]);
    }
}

#[gpui::test]
fn toggle_group_keeps_values_without_items_after_visible_values(cx: &mut TestAppContext) {
    let group = cx.new(|cx| {
        ToggleGroup::new(
            "Format",
            vec![
                GroupItem::new("bold", "Bold"),
                GroupItem::new("italic", "Italic"),
                GroupItem::new("underline", "Underline"),
            ],
            true,
            true,
            cx,
        )
    });
    group.update(cx, |group, cx| {
        group.set_values(["gone".into(), "underline".into(), "bold".into()], cx);
        assert_eq!(
            group.pressed(),
            [
                SharedString::from("bold"),
                "underline".into(),
                "gone".into()
            ]
        );
        assert!(group.request_toggle(1, None, cx));
        assert_eq!(
            group.pressed(),
            [
                SharedString::from("bold"),
                "italic".into(),
                "underline".into(),
                "gone".into()
            ]
        );
    });
}

#[gpui::test]
fn toolbar_disabled_fields_are_read_only_or_removed_from_focus(cx: &mut TestAppContext) {
    let (toolbar, visual) = cx.add_window_view(|window, cx| {
        let readonly = cx.new(|cx| crate::text::Input::new("Read only", window, cx));
        let unavailable = cx.new(|cx| crate::text::Input::new("Unavailable field", window, cx));
        Toolbar::new(
            "Tools",
            vec![
                GroupItem::new("read", "Read only").with_toolbar_input(readonly),
                GroupItem::new("skip", "Unavailable field")
                    .with_toolbar_input(unavailable)
                    .disabled(false),
            ],
            cx,
        )
    });
    let first = toolbar.read_with(visual, |toolbar, _| toolbar.group.handles[0].clone());
    visual.simulate_accessibility_activation();
    visual.focus(&toolbar);
    visual.update(|window, _| assert!(first.is_focused(window)));
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| node["label"] == "Unavailable field"
        && node["role"] == "TextInput"
        && node["description"] == "Unavailable"));
    toolbar.update(visual, |toolbar, cx| toolbar.set_disabled(true, cx));
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| node["label"] == "Read only"
        && node["role"] == "TextInput"
        && node["description"] == "Read only"));
    visual.update(|window, _| assert!(first.is_focused(window)));
    keys(visual, "a enter space");
    let input = toolbar.read_with(visual, |toolbar, _| {
        toolbar.group.items[0].toolbar_input.clone().unwrap()
    });
    assert_eq!(
        input.read_with(visual, |input, _| input.value().to_string()),
        ""
    );
    toolbar.update(visual, |toolbar, cx| toolbar.set_disabled(false, cx));
    keys(visual, "a");
    assert_eq!(
        input.read_with(visual, |input, _| input.value().to_string()),
        "a"
    );
}

#[gpui::test]
fn handled_keydown_cannot_activate_disclosure(cx: &mut TestAppContext) {
    struct Host(gpui::Entity<Collapsible>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .capture_key_down(|event, window, _| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                    }
                })
                .child(self.0.clone())
        }
    }

    let (host, visual) = cx.add_window_view(|_, cx| {
        Host(cx.new(|cx| Collapsible::new("Details", false, |_, _| div(), cx)))
    });
    let view = host.read_with(visual, |host, _| host.0.clone());
    visual.focus(&view);
    keys(visual, "enter space");
    assert!(!view.read_with(visual, |view, _| view.is_open()));
}

#[gpui::test]
fn standalone_link_ignores_space_and_disabled_activation(cx: &mut TestAppContext) {
    let app = cx.clone();
    let (host, visual) = cx.add_window_view(|_, cx| {
        let link = cx.new(|cx| Button::new("Open", cx).with_link("https://example.com/"));
        let successor = cx.new(|cx| Button::new("Next", cx));
        LinkHost { link, successor }
    });

    struct LinkHost {
        link: gpui::Entity<Button>,
        successor: gpui::Entity<Button>,
    }

    impl Render for LinkHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .child(self.link.clone())
                .child(self.successor.clone())
        }
    }

    let (link, successor) = host.read_with(visual, |host, _| {
        (host.link.clone(), host.successor.clone())
    });
    visual.simulate_accessibility_activation();
    visual.focus(&link);
    keys(visual, "space");
    assert!(app.opened_url().is_none());
    keys(visual, "enter");
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/"));
    link.update(visual, |link, cx| {
        link.activation = Some(DefaultActivation::Link(
            "https://example.com/disabled".into(),
        ));
        link.set_disabled(true, false, cx);
    });
    visual.update(|window, cx| {
        window.blur(cx);
        window.focus_next(cx);
    });
    visual.update(|window, cx| assert!(successor.read(cx).focus_handle(cx).is_focused(window)));
    visual.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/"));
    let nodes = accessibility_nodes(visual);
    assert!(nodes.iter().any(|node| node["label"] == "Open"
        && node["role"] == "Link"
        && node["description"] == "Unavailable"));
    link.update(visual, |link, cx| link.set_disabled(true, true, cx));
    visual.update(|window, cx| {
        window.blur(cx);
        window.focus_next(cx);
    });
    keys(visual, "enter");
    visual.update(|window, cx| assert!(link.read(cx).focus_handle(cx).is_focused(window)));
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/"));
}

#[gpui::test]
fn collapsible_pointer_veto_leaves_closed_and_reports_its_source(cx: &mut TestAppContext) {
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, cx| {
        Collapsible::new("Details", false, |_, _| div(), cx).with_change_handler(false, {
            let requests = requests.clone();
            move |request, _| {
                requests.borrow_mut().push((
                    request.next.0,
                    matches!(request.source, Some(ClickEvent::Mouse(_))),
                ));
                request.cancel();
            }
        })
    });
    visual.simulate_click(gpui::point(px(10.), px(10.)), gpui::Modifiers::default());
    assert_eq!(*requests.borrow(), [(true, true)]);
    assert!(!view.read_with(visual, |view, _| view.is_open()));
}

#[gpui::test]
fn toolbar_only_leaves_a_field_at_a_caret_boundary(cx:&mut TestAppContext){
    let (toolbar,visual)=cx.add_window_view(|window,cx|{
        let input=cx.new(|cx|crate::text::Input::new("Search",window,cx));
        Toolbar::new("Actions",vec![GroupItem::new("search","Search").with_toolbar_input(input),GroupItem::new("save","Save")],cx)
    });
    visual.focus(&toolbar);
    let focused=|index:usize,visual:&mut gpui::VisualTestContext|visual.update(|window,app|assert!(toolbar.read(app).group.handles[index].is_focused(window)));
    visual.simulate_keystrokes("right");
    focused(1,visual);
    visual.simulate_keystrokes("left a left right");
    focused(0,visual);
    visual.simulate_keystrokes("right");
    focused(1,visual);
}
