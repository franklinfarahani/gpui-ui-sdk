use super::*;
use crate::inputs::TokenSegment;
use gpui::TestAppContext;
use std::cell::RefCell;

fn people(marker: &str) -> TriggerDefinition {
    TriggerDefinition::new(
        marker.to_owned(),
        vec![
            TriggerSuggestion::new("alice", "Alice"),
            TriggerSuggestion::new("alan", "Alan"),
            TriggerSuggestion::new("bob", "Bob"),
        ],
    )
}

fn type_at_end(menu: &mut TriggerMenu, text: &str, cx: &mut Context<TriggerMenu>) {
    menu.update_editor(text, text.len()..text.len(), Bounds::default(), cx);
}

#[gpui::test]
fn trigger_menu_inserts_a_pending_token_then_applies_the_patch(cx: &mut TestAppContext) {
    let (editor, cx) =
        cx.add_window_view(|window, cx| TokenInput::new("Prompt", vec![], window, cx));
    let (resolve, pending) = futures_channel::oneshot::channel();
    let pending = RefCell::new(Some(pending));
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .with_token_editor(&editor)
            .with_token_kind("@", "person")
            .on_select(move |details| {
                assert_eq!(details.selection.value.as_ref(), "bob");
                assert_eq!(details.selection.matched.trigger.as_ref(), "@");
                assert!(details.arguments.is_empty());
                let pending = pending.borrow_mut().take().unwrap();
                details.wait_until(async move { pending.await.map_err(|error| error.to_string()) });
            })
    });
    editor.update(cx, |editor, cx| {
        assert!(editor.replace_range(0..0, vec![TokenSegment::Text("é @bo".into())], cx));
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "é @bo", cx);
        assert!(menu.choose_value("bob", cx));
        assert!(!menu.is_open());
    });
    let id = editor.read_with(cx, |editor, _| {
        let value = editor.value();
        let TokenSegment::Token(token) = &value[1] else {
            panic!("{value:?}")
        };
        assert_eq!(editor.offset_text(), "é \u{fffc} ");
        assert_eq!(
            (&*token.r#type, &*token.value, &*token.label),
            ("person", "bob", "Bob")
        );
        assert!(editor.is_token_pending(&token.id));
        token.id.clone()
    });
    resolve
        .send(TokenPatch {
            label: Some("@Bob Jones".into()),
            ..Default::default()
        })
        .unwrap();
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.label_text(), "é @Bob Jones ");
        assert!(!editor.is_token_pending(&id));
    });
}

#[gpui::test]
fn trigger_menu_selection_reports_the_value_and_replaces_the_exact_range(cx: &mut TestAppContext) {
    let menu = cx.new(|cx| TriggerMenu::new("People", vec![people("@")], cx.focus_handle()));
    let edit = Rc::new(RefCell::new(None));
    cx.update(|cx| {
        let edit = edit.clone();
        cx.subscribe(&menu, move |_, event: &TriggerSelected, _| {
            *edit.borrow_mut() = Some(event.clone())
        })
        .detach();
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "hi @bo", cx);
        assert!(menu.choose_value("bob", cx));
    });
    let selected = edit.borrow_mut().take().unwrap();
    let mut text = "hi @bo".to_owned();
    text.replace_range(selected.matched.range(), &selected.replacement);
    assert_eq!(text, "hi @Bob ");
    assert_eq!(selected.value.as_ref(), "bob");
    assert_eq!(selected.matched.trigger.as_ref(), "@");
}

#[gpui::test]
fn trigger_menu_prevent_default_leaves_editor_text_untouched(cx: &mut TestAppContext) {
    let (editor, cx) =
        cx.add_window_view(|window, cx| TokenInput::new("Prompt", vec![], window, cx));
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .with_token_editor(&editor)
            .on_select(TriggerMenuSelectDetails::prevent_default)
    });
    editor.update(cx, |editor, cx| {
        assert!(editor.replace_range(0..0, vec![TokenSegment::Text("@bo".into())], cx));
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@bo", cx);
        assert!(menu.choose_value("bob", cx));
        assert!(!menu.is_open());
    });
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.offset_text()),
        "@bo"
    );
}

fn grouped_people(label: &'static str) -> crate::trigger_menu::TriggerMenuData {
    use crate::trigger_menu::{TriggerMenuGroup, TriggerMenuSeparator};
    vec![
        TriggerMenuGroup::entry(label, [TriggerSuggestion::new("alice", "Alice")]),
        TriggerMenuSeparator::entry(),
        TriggerMenuGroup::entry("", [TriggerSuggestion::new("bob", "Bob")]),
    ]
}

fn check_suggestion_groups(cx: &mut gpui::VisualTestContext, team: Option<&str>) {
    crate::testing::settle(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    for (name, label) in [("Alice", team), ("Bob", None)] {
        let mut groups = nodes.values().filter(|node| {
            node["aria"]["role"] == "Group"
                && node["children"].as_array().is_some_and(|children| {
                    children.iter().any(|id| {
                        let aria = &nodes[id.as_str().unwrap()]["aria"];
                        aria["role"] == "ListBoxOption" && aria["label"] == name
                    })
                })
        });
        let group = groups
            .next()
            .unwrap_or_else(|| panic!("no group for {name}"));
        assert!(groups.next().is_none());
        assert_eq!(group["aria"]["label"].as_str(), label);
        let headings = group["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|id| {
                let aria = &nodes[id.as_str().unwrap()]["aria"];
                (aria["role"] == "Heading").then(|| aria["label"].as_str().unwrap())
            })
            .collect::<Vec<_>>();
        assert_eq!(headings, label.into_iter().collect::<Vec<_>>());
    }
}

#[gpui::test]
fn trigger_menu_group_names_follow_live_data_headings(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .parts(TriggerMenuParts {
                separator: Rc::new(|| div().h(px(2.)).debug_selector(|| "people-divider".into())),
                ..Default::default()
            })
            .with_data("@", grouped_people(""))
    });
    cx.simulate_accessibility_activation();
    let matched = menu.update(cx, |menu, cx| {
        type_at_end(menu, "@", cx);
        menu.matched().unwrap().clone()
    });
    check_suggestion_groups(cx, None);
    assert!(cx.debug_bounds("people-divider").is_some());
    for label in ["Team", "Guests", ""] {
        menu.update(cx, |menu, cx| {
            assert!(menu.set_items(&matched, grouped_people(label), cx));
        });
        check_suggestion_groups(cx, (!label.is_empty()).then_some(label));
    }
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@bo", cx);
        assert!(!menu.set_items(&matched, grouped_people("Outdated"), cx));
        assert_eq!(menu.visible, [1]);
        assert_eq!(menu.suggestions()[menu.visible[0]].label, "Bob");
    });
    crate::testing::settle(cx);
    assert!(cx.debug_bounds("people-divider").is_none());
    menu.update(cx, |menu, cx| type_at_end(menu, "@", cx));
    check_suggestion_groups(cx, None);
    menu.update(cx, |menu, cx| {
        assert!(menu.set_items(
            &matched,
            vec![TriggerMenuDataEntry::Text("Alice".into())],
            cx
        ));
    });
    crate::testing::settle(cx);
    assert!(cx.debug_bounds("people-divider").is_none());
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(tree.contains("Alice"));
    assert!(!tree.contains("Bob"));
}

#[gpui::test]
fn replacing_group_data_releases_only_the_old_markers_item_callbacks(cx: &mut TestAppContext) {
    use crate::trigger_menu::{TriggerMenuItem, TriggerMenuItemProps};
    let selected = Rc::new(RefCell::new(Vec::new()));
    let item = |marker| {
        let selected = selected.clone();
        TriggerMenuItem::new(TriggerMenuItemProps {
            value: "alice".into(),
            label: "Alice".into(),
            disabled: false,
            index: None,
            keywords: vec![],
            on_select: Some(Rc::new(move |_| selected.borrow_mut().push(marker))),
        })
    };
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@"), people("#")], cx.focus_handle())
            .items("@", [item("@")])
            .items("#", [item("#")])
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@", cx);
        let matched = menu.matched().unwrap().clone();
        assert!(menu.set_items(&matched, grouped_people("Team"), cx));
        assert!(menu.choose(0, false, None, cx));
        assert!(selected.borrow().is_empty());
        type_at_end(menu, "#", cx);
        assert!(menu.choose(0, false, None, cx));
        assert_eq!(*selected.borrow(), ["#"]);
    });
}

#[gpui::test]
fn trigger_menu_loader_preserves_groups_and_discards_old_headings(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .with_loader("@", |query| async move {
                Ok(grouped_people(if query.is_empty() { "Loaded" } else { "" }))
            })
    });
    cx.simulate_accessibility_activation();
    for (text, label) in [("@", Some("Loaded")), ("@other", None)] {
        menu.update(cx, |menu, cx| type_at_end(menu, text, cx));
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        check_suggestion_groups(cx, label);
    }
}

#[gpui::test]
fn trigger_menu_replacing_grouped_rows_removes_only_group_labels(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle()).with_data(
            "@",
            vec![
                TriggerMenuDataEntry::Group(TriggerSuggestionGroup {
                    r#type: crate::lists::GroupType::Group,
                    label: "Team".into(),
                    items: vec![TriggerSuggestion::new("alice", "Alice")],
                }),
                TriggerMenuDataEntry::Group(TriggerSuggestionGroup {
                    r#type: crate::lists::GroupType::Group,
                    label: "Guests".into(),
                    items: vec![TriggerSuggestion::new("bob", "Bob")],
                }),
            ],
        )
    });
    cx.simulate_accessibility_activation();
    menu.update(cx, |menu, cx| type_at_end(menu, "@", cx));
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    for expected in ["Team", "Guests"] {
        assert!(
            tree["nodes"].as_object().unwrap().values().any(|node| {
                node["aria"]["role"] == "Group" && node["aria"]["label"] == expected
            }),
            "{tree}"
        );
    }
    menu.update(cx, |menu, cx| {
        assert!(menu.set_parts("@", people("@").items, false, cx));
    });
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(!tree.contains("\"label\": \"Team\""), "{tree}");
    assert!(!tree.contains("\"label\": \"Guests\""), "{tree}");
    assert!(tree.contains("\"label\": \"Alice\""), "{tree}");
    assert!(tree.contains("\"label\": \"Bob\""), "{tree}");
}

#[gpui::test]
fn trigger_menu_caps_items_across_group_boundaries(cx: &mut TestAppContext) {
    let menu = cx.new(|cx| {
        let mut rule = people("@");
        rule.max_visible = Some(3);
        let items = rule.items.clone();
        TriggerMenu::new("People", vec![rule], cx.focus_handle()).with_data(
            "@",
            vec![
                TriggerMenuDataEntry::Group(TriggerSuggestionGroup {
                    r#type: crate::lists::GroupType::Group,
                    label: "Team".into(),
                    items: items[..2].to_vec(),
                }),
                TriggerMenuDataEntry::Group(TriggerSuggestionGroup {
                    r#type: crate::lists::GroupType::Group,
                    label: "Guests".into(),
                    items: items[1..].to_vec(),
                }),
            ],
        )
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@", cx);
        let labels = menu
            .visible
            .iter()
            .map(|&i| menu.suggestions()[i].label.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["Alice", "Alan", "Alan"]);
    });
}

#[gpui::test]
fn trigger_menu_close_clears_query_without_reporting_a_new_typed_query(cx: &mut TestAppContext) {
    let menu = cx.new(|cx| TriggerMenu::new("People", vec![people("@")], cx.focus_handle()));
    let queries = Rc::new(RefCell::new(Vec::new()));
    cx.update(|cx| {
        let queries = queries.clone();
        cx.subscribe(&menu, move |_, event: &TriggerQueryChanged, _| {
            if let Some(matched) = &event.0 {
                queries.borrow_mut().push(matched.query.clone());
            }
        })
        .detach();
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@al", cx);
        menu.update_editor("@al", 0..0, Bounds::default(), cx);
        assert!(!menu.is_open());
        assert_eq!(menu.matched().map_or("", |matched| &matched.query), "");
    });
    assert_eq!(*queries.borrow(), ["al"]);
}

#[gpui::test]
fn trigger_menu_loading_status_controls_unmatched_results(cx: &mut TestAppContext) {
    let menu = cx.new(|cx| TriggerMenu::new("People", vec![people("@")], cx.focus_handle()));
    menu.update(cx, |menu, cx| {
        menu.set_status(AsyncOptionsStatus::Loading, cx);
        type_at_end(menu, "@z", cx);
        assert!(menu.is_open());
        menu.set_status(AsyncOptionsStatus::Idle, cx);
        assert!(!menu.is_open());
        type_at_end(menu, "@zx", cx);
        assert!(!menu.is_open());
        menu.set_status(AsyncOptionsStatus::Loading, cx);
        assert!(menu.is_open());
    });
}

#[gpui::test]
fn trigger_menu_status_waits_for_typing_to_pause_and_has_no_stale_message(cx: &mut TestAppContext) {
    let mut view = crate::testing::mount(cx, |_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle()).parts(Default::default())
    });
    view.context().simulate_accessibility_activation();
    let menu = view.root().clone();
    menu.update(view.context(), |menu, cx| {
        assert!(menu.set_parts(
            "@",
            vec![
                TriggerSuggestion::new("alice", "Alice"),
                TriggerSuggestion::new("alan", "Alan")
            ],
            true,
            cx,
        ));
        type_at_end(menu, "@", cx);
    });
    view.settle();
    let clock = view.context().executor();
    clock.advance_clock(Duration::from_millis(200));
    menu.update(view.context(), |menu, cx| type_at_end(menu, "@ali", cx));
    // settle and accessibility_tree each advance two frames. Draw directly
    // so the assertion before the deadline observes the 349th millisecond.
    view.context()
        .update(|window, cx| window.draw(cx).clear(cx));
    view.context().run_until_parked();
    clock.advance_clock(Duration::from_millis(349));
    view.context().run_until_parked();
    assert!(view.read(|menu, _, _| menu.status_message.is_empty()));
    clock.advance_clock(Duration::from_millis(1));
    view.context().run_until_parked();
    assert!(!view.read(|menu, _, _| menu.status_message.is_empty()));
    view.settle();
    let message = "1 suggestion. Up and Down to choose, Enter to insert";
    let tree = view.accessibility_tree().unwrap().to_string();
    let json_label = |message: &str| serde_json::to_string(message).unwrap();
    assert!(tree.contains(&json_label(message)), "{tree}");
    assert!(!tree.contains("2 suggestions"), "{tree}");

    menu.update(view.context(), |menu, cx| type_at_end(menu, "@alic", cx));
    view.settle();
    clock.advance_clock(Duration::from_millis(350));
    view.settle();
    assert_eq!(
        view.read(|menu, _, _| menu.status_message.to_string()),
        format!("{message}\u{00a0}"),
    );

    menu.update(view.context(), |menu, cx| type_at_end(menu, "@z", cx));
    view.settle();
    clock.advance_clock(Duration::from_millis(350));
    view.settle();
    let tree = view.accessibility_tree().unwrap().to_string();
    assert!(tree.contains("No matches"), "{tree}");
    assert!(!tree.contains("Up and Down to choose"), "{tree}");

    menu.update(view.context(), |menu, cx| {
        type_at_end(menu, "@ali", cx);
        menu.dismiss(cx);
    });
    view.settle();
    clock.advance_clock(Duration::from_millis(350));
    view.settle();
    let tree = view.accessibility_tree().unwrap().to_string();
    assert!(
        !tree.contains("No matches") && !tree.contains("Up and Down to choose"),
        "{tree}"
    );

    let mut node = gpui::accesskit::Node::new(Role::Status);
    status_liveness(&mut node);
    assert_eq!(node.live(), Some(gpui::accesskit::Live::Polite));
    assert!(node.is_live_atomic());
}

#[gpui::test]
fn an_authored_status_replaces_the_automatic_suggestion_message(cx: &mut TestAppContext) {
    let mut view = crate::testing::mount(cx, |_, cx| {
        let mut parts = TriggerMenuParts::default();
        crate::trigger_menu::TriggerMenuStatus::new(|state| {
            let text = format!("{} people", state.count);
            div().child(
                div()
                    .id("people")
                    .role(Role::Label)
                    .aria_label(text.clone())
                    .child(text),
            )
        })
        .bind(&mut parts);
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle()).parts(parts)
    });
    view.context().simulate_accessibility_activation();
    view.root()
        .clone()
        .update(view.context(), |menu, cx| type_at_end(menu, "@al", cx));
    view.settle();
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(400));
    let tree = view.accessibility_tree().unwrap().to_string();
    assert!(tree.contains("2 people"), "{tree}");
    assert!(!tree.contains("Up and Down to choose"), "{tree}");
}

#[gpui::test]
fn trigger_menu_explicit_idle_overrides_a_loader_until_the_status_is_unset(
    cx: &mut TestAppContext,
) {
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .with_loader("@", |_| std::future::pending())
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@z", cx);
        assert_eq!(*menu.loading(), AsyncOptionsStatus::Loading);
        assert!(menu.is_open());
        menu.set_status(AsyncOptionsStatus::Idle, cx);
        assert_eq!(*menu.loading(), AsyncOptionsStatus::Idle);
        assert!(!menu.is_open());
        menu.set_status(None, cx);
        assert_eq!(*menu.loading(), AsyncOptionsStatus::Loading);
        assert!(menu.is_open());
    });
}

#[gpui::test]
fn trigger_menu_query_callback_follows_a_filtered_match_even_if_the_list_is_closed(
    cx: &mut TestAppContext,
) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        TriggerMenu::from_options(
            "People",
            cx.focus_handle(),
            TriggerMenuOptions {
                triggers: vec![people("@")],
                on_query_change: Some(Rc::new({
                    let heard = heard.clone();
                    move |query, details| {
                        assert_eq!(details.trigger, "@");
                        assert_eq!(
                            details.change.reason,
                            TriggerMenuQueryChangeReason::InputChange
                        );
                        heard.borrow_mut().push(query.to_owned());
                        details.change.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    menu.update(cx, |menu, cx| {
        assert!(menu.set_parts("@", people("@").items, false, cx));
        type_at_end(menu, "@al", cx);
        assert!(menu.is_open());
        type_at_end(menu, "@alz", cx);
        assert!(!menu.is_open());
        type_at_end(menu, "@alzz", cx);
        assert!(!menu.is_open());
    });
    assert_eq!(*heard.borrow(), ["al", "alz", "alzz"]);
}

#[gpui::test]
fn trigger_menu_parts_apply_row_and_empty_state_changes_together(cx: &mut TestAppContext) {
    let menu =
        cx.new(|cx| TriggerMenu::new("People", vec![people("@"), people("/")], cx.focus_handle()));
    menu.update(cx, |menu, cx| {
        menu.set_parts("@", vec![], true, cx);
        type_at_end(menu, "@zzz", cx);
        assert!(menu.is_open());
        menu.set_parts("@", vec![], true, cx);
        assert!(menu.is_open());
        menu.set_parts("@", vec![], false, cx);
        assert!(!menu.is_open());
        type_at_end(menu, "@zzz /nomatch", cx);
        assert!(!menu.is_open());

        let alice = TriggerSuggestion::new("alice", "Alice");
        menu.set_parts("@", vec![alice.clone()], false, cx);
        type_at_end(menu, "@a", cx);
        assert!(menu.is_open());
        menu.set_parts("@", vec![], true, cx);
        assert!(menu.is_open());
        menu.set_parts("@", vec![alice], false, cx);
        assert!(menu.is_open());
        menu.set_parts("@", vec![], false, cx);
        assert!(!menu.is_open());
    });
}

#[gpui::test]
fn trigger_menu_exit_keeps_old_rows_until_it_finishes(cx: &mut TestAppContext) {
    let duration = Duration::from_millis(150);
    let clock = cx.executor();
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new(
            "People",
            vec![TriggerDefinition::new(
                "@",
                vec![
                    TriggerSuggestion::new("hollis", "Hollis Grant"),
                    TriggerSuggestion::new("ines", "Inès Moreau"),
                ],
            )],
            cx.focus_handle(),
        )
        .with_exit_duration(duration)
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@hol", cx);
        assert!(menu.choose_value("hollis", cx));
        assert!(!menu.is_open());
        assert!(menu.matched().is_none());
        assert_eq!(
            menu.exit
                .as_ref()
                .unwrap()
                .items
                .iter()
                .map(|item| item.label.clone())
                .collect::<Vec<_>>(),
            [SharedString::from("Hollis Grant")]
        );
    });
    while clock.tick() {}
    clock.advance_clock(duration);
    while clock.tick() {}
    menu.update(cx, |menu, cx| {
        assert!(menu.exit.is_none());
        type_at_end(menu, " @", cx);
        assert_eq!(menu.visible, [0, 1]);
    });
}

#[gpui::test]
fn trigger_menu_exit_keeps_only_separators_between_matching_groups(cx: &mut TestAppContext) {
    for (text, divider) in [("@", true), ("@bo", false)] {
        let (menu, cx) = cx.add_window_view(|_, cx| {
            TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
                .parts(TriggerMenuParts {
                    separator: Rc::new(|| {
                        div().h(px(2.)).debug_selector(|| "retained-divider".into())
                    }),
                    ..Default::default()
                })
                .with_data("@", grouped_people("Team"))
                .with_exit_duration(Duration::from_secs(1))
        });
        menu.update(cx, |menu, cx| type_at_end(menu, text, cx));
        crate::testing::settle(cx);
        assert_eq!(cx.debug_bounds("retained-divider").is_some(), divider);
        menu.update(cx, |menu, cx| menu.dismiss(cx));
        crate::testing::settle(cx);
        assert!(menu.read_with(cx, |menu, _| menu.exit.is_some()));
        assert_eq!(cx.debug_bounds("retained-divider").is_some(), divider);
    }
}

#[gpui::test]
fn trigger_menu_exit_waits_for_controlled_owner(cx: &mut TestAppContext) {
    let duration = Duration::from_millis(150);
    let clock = cx.executor();
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .parts(TriggerMenuParts {
                item: Rc::new(|item, _| {
                    div().child(
                        div()
                            .debug_selector(|| "retained-row".into())
                            .child(item.label.clone()),
                    )
                }),
                ..Default::default()
            })
            .with_controlled_open(false)
            .with_exit_duration(duration)
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@bo", cx);
        menu.set_controlled_open(true, cx);
        menu.dismiss(cx);
        assert!(menu.is_open());
        assert!(menu.matched().is_none());
        assert!(!menu.handle_key(&Keystroke::parse("pagedown").unwrap(), cx));
        assert!(!menu.handle_key(&Keystroke::parse("ctrl-enter").unwrap(), cx));
        assert!(menu.exit.is_none());
        assert_eq!(
            menu.pending_exit
                .as_ref()
                .unwrap()
                .items
                .iter()
                .map(|item| item.label.clone())
                .collect::<Vec<_>>(),
            [SharedString::from("Bob")]
        );
    });
    while clock.tick() {}
    assert!(cx.debug_bounds("retained-row").is_some());
    clock.advance_clock(duration);
    while clock.tick() {}
    menu.update(cx, |menu, cx| {
        assert!(menu.is_open());
        assert!(menu.pending_exit.is_some());
        menu.set_controlled_open(false, cx);
        assert!(!menu.is_open());
        assert!(menu.pending_exit.is_none());
        assert_eq!(
            menu.exit
                .as_ref()
                .unwrap()
                .items
                .iter()
                .map(|item| item.label.clone())
                .collect::<Vec<_>>(),
            [SharedString::from("Bob")]
        );
    });
    while clock.tick() {}
    assert!(cx.debug_bounds("retained-row").is_some());
    clock.advance_clock(duration);
    while clock.tick() {}
    menu.update(cx, |menu, _| assert!(menu.exit.is_none()));
}

#[gpui::test]
fn trigger_menu_editor_keys_page_skip_and_consume_vetoed_tab(cx: &mut TestAppContext) {
    let selected = Rc::new(RefCell::new(Vec::new()));
    let (menu, cx) = cx.add_window_view(|_, cx| {
        let items = (0..15)
            .map(|index| {
                let mut item = TriggerSuggestion::new(index.to_string(), format!("Item {index}"));
                item.disabled = index == 1;
                item
            })
            .collect();
        let selected = selected.clone();
        TriggerMenu::new(
            "People",
            vec![TriggerDefinition::new("@", items)],
            cx.focus_handle(),
        )
        .on_select(move |details| {
            selected.borrow_mut().push(details.selection.value.clone());
            details.prevent_default();
        })
    });
    cx.update(|_, cx| crate::platform::set_platform(cx, crate::platform::ShortcutPlatform::Apple));
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@", cx);
        for (key, handled, active) in [
            ("pagedown", true, 11),
            ("pagedown", true, 14),
            ("pagedown", true, 14),
            ("shift-down", true, 0),
            ("alt-down", false, 0),
            ("ctrl-down", true, 2),
            ("ctrl-n", true, 3),
            ("ctrl-p", true, 2),
            ("ctrl-shift-n", false, 2),
            ("pageup", true, 0),
            ("pageup", true, 0),
            ("ctrl-enter", true, 0),
            ("ctrl-shift-enter", false, 0),
            ("ctrl-alt-enter", false, 0),
            ("shift-tab", false, 0),
        ] {
            assert_eq!(
                menu.handle_key(&Keystroke::parse(key).unwrap(), cx),
                handled,
                "{key}"
            );
            assert_eq!(menu.active, Some(active), "{key}");
        }
        assert!(selected.borrow().is_empty());
        assert!(menu.handle_key(&Keystroke::parse("tab").unwrap(), cx));
        assert_eq!(*selected.borrow(), [SharedString::from("0")]);

        type_at_end(menu, "", cx);
        type_at_end(menu, "@zz", cx);
        assert!(!menu.is_open());
        assert!(menu.candidate().is_some());
        assert!(menu.handle_key(&Keystroke::parse("shift-escape").unwrap(), cx));
        assert!(menu.candidate().is_none());
    });
}

#[gpui::test]
fn trigger_menu_free_text_keeps_caret_hints_without_opening_a_list(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|_, cx| {
        let mut name = TriggerArgument::new("name");
        name.required = true;
        name.hint = Some("full name".into());
        let mut effort = TriggerArgument::new("effort");
        effort.items = Some(vec![TriggerSuggestion::new("high", "High")]);
        TriggerMenu::new(
            "Commands",
            vec![TriggerDefinition::new(
                "/",
                vec![TriggerSuggestion::new("run", "run")],
            )],
            cx.focus_handle(),
        )
        .with_command_arguments("/", "run", vec![name, effort])
    });
    cx.simulate_accessibility_activation();
    let tab = Keystroke::parse("tab").unwrap();
    let down = Keystroke::parse("down").unwrap();
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "/r", cx);
        assert!(menu.choose_value("run", cx));
        assert!(!menu.is_open());
        assert_eq!(menu.argument_hint().as_deref(), Some("full name <effort>"));
        assert!(!menu.handle_key(&down, cx));
        assert!(menu.handle_key(&tab, cx));
        assert_eq!(menu.argument().unwrap().name.as_ref(), "name");
    });
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(!tree.contains("\"role\": \"ListBox\""), "{tree}");
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "/run Ada", cx);
        assert_eq!(menu.argument_hint().as_deref(), Some("<effort>"));
        assert!(menu.handle_key(&tab, cx));
        assert!(menu.is_open());
        assert_eq!(menu.argument().unwrap().name.as_ref(), "effort");
    });
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(tree.contains("\"role\": \"ListBox\""), "{tree}");
}

#[gpui::test]
fn trigger_menu_new_marker_filters_fresh_during_exit(cx: &mut TestAppContext) {
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@"), people("/")], cx.focus_handle())
            .with_exit_duration(Duration::from_millis(150))
            .without_filter("/")
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@bo", cx);
        menu.dismiss(cx);
        assert!(!menu.is_open());
        assert!(menu.exit.is_some());
        type_at_end(menu, "@bo /z", cx);
        assert!(menu.is_open());
        assert_eq!(menu.visible, [0, 1, 2]);
        assert!(menu.exit.is_none());
    });
}

#[gpui::test]
fn trigger_menu_dismissed_range_follows_edits_before_it(cx: &mut TestAppContext) {
    let menu = cx.new(|cx| TriggerMenu::new("People", vec![people("@")], cx.focus_handle()));
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "hi @a", cx);
        assert!(menu.is_open());
        menu.dismiss(cx);
        type_at_end(menu, "oh hi @a", cx);
        assert!(!menu.is_open());
        type_at_end(menu, "oh hi @al", cx);
        assert!(!menu.is_open());
        type_at_end(menu, "well @al", cx);
        assert!(!menu.is_open());
        type_at_end(menu, "well al", cx);
        type_at_end(menu, "well @al", cx);
        assert!(menu.is_open());
    });
}

#[gpui::test]
fn trigger_menu_keeps_the_opener_until_controlled_approval_and_clears_it_on_close(
    cx: &mut TestAppContext,
) {
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle()).with_controlled_open(false)
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@", cx);
        let request = TriggerMenuChangeOptions {
            event: Some(crate::kernel::InputEvent::MouseDown(Default::default())),
            ..Default::default()
        };
        assert!(menu.reopen_with_options(request, cx));
        assert_eq!(menu.content_state().modality, None);
        menu.set_controlled_open(true, cx);
        assert_eq!(menu.content_state().modality, Some("pointer"));
        menu.set_controlled_open(false, cx);
        assert_eq!(menu.content_state().modality, None);
        menu.set_controlled_open(true, cx);
        assert_eq!(menu.content_state().modality, Some("keyboard"));
    });
}

#[gpui::test]
fn trigger_menu_controlled_open_requests_close_without_status(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle()).with_controlled_open(false)
    });
    cx.simulate_accessibility_activation();
    let requests = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, cx| {
        let requests = requests.clone();
        cx.subscribe(&menu, move |_, event: &TriggerOpenRequested, _| {
            requests.borrow_mut().push(event.0);
        })
        .detach();
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "@a", cx);
        assert!(!menu.is_open());
        menu.update_editor("@a", 2..2, Bounds::default(), cx);
        menu.set_controlled_open(true, cx);
        assert!(menu.is_open());
        menu.update_editor("@a", 0..0, Bounds::default(), cx);
        menu.set_controlled_open(false, cx);
    });
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(!tree.contains("\"role\": \"Status\""), "{tree}");
    assert_eq!(*requests.borrow(), [true, false]);
}

#[gpui::test]
fn trigger_menu_places_option_roles_in_its_custom_logical_list(cx: &mut TestAppContext) {
    use crate::trigger_menu::{TriggerMenuContent, TriggerMenuList};
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .content(TriggerMenuContent::new(Default::default(), |_| {
                div().child(
                    div()
                        .id("panel-marker")
                        .role(Role::Group)
                        .aria_label("Suggestion panel"),
                )
            }))
            .list(TriggerMenuList::new(|state| {
                assert_eq!(state.query, "bo");
                div()
            }))
    });
    cx.simulate_accessibility_activation();
    menu.update(cx, |menu, cx| type_at_end(menu, "@bo", cx));
    crate::testing::settle(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let list = nodes
        .values()
        .find(|node| node["aria"]["role"] == "ListBox")
        .unwrap();
    assert!(
        list["children"]
            .as_array()
            .unwrap()
            .iter()
            .all(|id| { nodes[id.as_str().unwrap()]["aria"]["label"] != "Suggestion panel" })
    );
    assert_eq!(list["aria"]["label"], "People");
    assert!(list["children"].as_array().unwrap().iter().any(|id| {
        let row = &nodes[id.as_str().unwrap()]["aria"];
        row["role"] == "ListBoxOption" && row["label"] == "Bob"
    }));
}

#[gpui::test]
fn trigger_menu_a11y_positions_follow_the_filtered_native_list(cx: &mut TestAppContext) {
    let (menu, cx) = cx.add_window_view(|_, cx| {
        let items = (1..=100)
            .map(|n| TriggerSuggestion::new(format!("item-{n}"), format!("Item {n}")))
            .collect();
        TriggerMenu::new(
            "People",
            vec![TriggerDefinition::new("@", items)],
            cx.focus_handle(),
        )
    });
    cx.simulate_accessibility_activation();
    menu.update(cx, |menu, cx| type_at_end(menu, "@", cx));
    let row = |tree: &str, label: &str| {
        let label = format!("\"label\": \"{label}\"");
        let index = tree.find(&label).unwrap_or_else(|| panic!("{tree}"));
        tree[..index].rsplit_once('{').unwrap().1.to_owned()
            + tree[index..].split_once('}').unwrap().0
    };
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let item = row(&tree, "Item 50");
    assert!(item.contains("\"position_in_set\": 50"), "{item}");
    assert!(item.contains("\"size_of_set\": 100"), "{item}");
    menu.update(cx, |menu, cx| type_at_end(menu, "@50", cx));
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let item = row(&tree, "Item 50");
    assert!(item.contains("\"size_of_set\": 1"), "{item}");

    menu.update(cx, |menu, cx| {
        menu.set_parts("@", vec![TriggerSuggestion::new("ada", "Ada")], false, cx);
        type_at_end(menu, "@", cx);
    });
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let item = row(&tree, "Ada");
    assert!(!item.contains("position_in_set"), "{item}");
    assert!(!item.contains("size_of_set"), "{item}");
}

#[gpui::test]
fn trigger_menu_follows_its_editor_again_after_reattaching(cx: &mut TestAppContext) {
    let (editor, cx) =
        cx.add_window_view(|window, cx| TokenInput::new("Prompt", vec![], window, cx));
    let menu = cx.new(|cx| TriggerMenu::new("People", vec![people("@")], cx.focus_handle()));
    menu.update(cx, |menu, cx| {
        menu.follow_token_editor(Some(&editor), cx);
        menu.follow_token_editor(None, cx);
    });
    cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_input("hi @");
    assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
    menu.update(cx, |menu, cx| menu.follow_token_editor(Some(&editor), cx));
    cx.simulate_input("a");
    assert!(menu.read_with(cx, |menu, _| menu.is_open()));
    menu.update(cx, |menu, cx| {
        assert!(menu.handle_key(&Keystroke::parse("down").unwrap(), cx));
        assert!(menu.handle_key(&Keystroke::parse("enter").unwrap(), cx));
        assert!(!menu.is_open());
    });
    editor.read_with(cx, |editor, _| {
        let value = editor.value();
        let TokenSegment::Token(token) = &value[1] else {
            panic!("{value:?}")
        };
        assert_eq!(token.value.as_str(), "alan");
    });
    cx.simulate_input(" @bo");
    assert!(menu.read_with(cx, |menu, _| menu.is_open()));
    menu.update(cx, |menu, cx| {
        menu.follow_token_editor(None, cx);
        assert!(!menu.is_open());
        assert!(menu.matched().is_none());
        assert!(!menu.handle_key(&Keystroke::parse("enter").unwrap(), cx));
    });
    editor.read_with(cx, |editor, _| {
        assert!(editor.label_text().ends_with("@bo"))
    });
}

#[gpui::test]
fn trigger_menu_dismisses_once_when_a_followed_text_field_loses_focus(cx: &mut TestAppContext) {
    use crate::text::{NativeEditor, TextInput, text_field_adapter};

    struct Page {
        editor: Entity<TextInput>,
        other: Entity<TextInput>,
        menu: Entity<TriggerMenu>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(self.editor.clone())
                .child(self.other.clone())
                .child(self.menu.clone())
        }
    }

    let dismissed = Rc::new(RefCell::new(Vec::new()));
    let observed = dismissed.clone();
    let (page, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| TextInput::new("Message", window, cx));
        let other = cx.new(|cx| TextInput::new("Other field", window, cx));
        let focus = editor.read(cx).focus_handle(cx);
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "People",
                focus,
                TriggerMenuOptions {
                    triggers: vec![people("@")],
                    on_open_change: Some(Rc::new(move |open, _, details| {
                        if !open {
                            observed.borrow_mut().push(details.reason);
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            menu.follow_editor(Rc::new(text_field_adapter(&editor)), window, cx);
            menu
        });
        Page {
            editor,
            other,
            menu,
        }
    });
    let (editor, other, menu) = page.read_with(cx, |page, _| {
        (page.editor.clone(), page.other.clone(), page.menu.clone())
    });
    cx.update(|window, cx| {
        window.activate_window();
        editor.read(cx).focus_handle(cx).focus(window, cx);
    });
    crate::testing::settle(cx);
    cx.simulate_input("@");
    crate::testing::settle(cx);
    assert!(menu.read_with(cx, |menu, _| menu.is_open()));
    assert!(dismissed.borrow().is_empty());
    let before = editor.read_with(cx, |editor, _| {
        (editor.value().to_owned(), editor.editor_selection())
    });
    assert_eq!(before, ("@".to_owned(), 1..1));

    cx.update(|window, cx| other.read(cx).focus_handle(cx).focus(window, cx));
    crate::testing::settle(cx);

    cx.update(|window, cx| assert!(other.read(cx).focus_handle(cx).is_focused(window)));
    assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
    assert_eq!(
        dismissed.borrow().as_slice(),
        &[TriggerMenuOpenChangeReason::CaretMove]
    );
    assert_eq!(
        editor.read_with(cx, |editor, _| {
            (editor.value().to_owned(), editor.editor_selection())
        }),
        before
    );

    cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
    crate::testing::settle(cx);
    assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
    cx.simulate_input("a");
    crate::testing::settle(cx);
    menu.read_with(cx, |menu, _| {
        assert!(menu.is_open());
        assert_eq!(menu.matched().unwrap().query, "a");
    });
    assert_eq!(dismissed.borrow().len(), 1);
    cx.simulate_keystrokes("home");
    crate::testing::settle(cx);
    assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
    assert_eq!(
        *dismissed.borrow(),
        [TriggerMenuOpenChangeReason::CaretMove; 2]
    );
}

#[gpui::test]
fn configured_trigger_menu_filters_keywords_and_preserves_refused_escape(cx: &mut TestAppContext) {
    use crate::trigger_menu::{TriggerMenuOptions, create_trigger_menu_controller};
    let attempts = Rc::new(std::cell::RefCell::new(Vec::new()));
    let observed = attempts.clone();
    let controller = create_trigger_menu_controller();
    let handle = controller.clone();
    let (menu, cx) = cx.add_window_view(|window, cx| {
        let mut ada = TriggerSuggestion::new("ada", "Ada Lovelace");
        ada.keywords.push("Analyst".into());
        TriggerMenu::from_options(
            "People",
            cx.focus_handle(),
            TriggerMenuOptions {
                triggers: vec![TriggerDefinition::new("@", vec![ada])],
                dismissible: false,
                on_dismiss_attempt: Some(Rc::new(move |details| {
                    observed.borrow_mut().push(details)
                })),
                controller: Some(handle),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    menu.update(cx, |menu, cx| {
        menu.update_editor("@anal", 5..5, Bounds::default(), cx);
        assert!(menu.is_open());
        assert_eq!(menu.enabled().next(), Some(0));
        assert!(menu.handle_key(&Keystroke::parse("escape").unwrap(), cx));
        assert!(menu.is_open());
    });
    assert_eq!(attempts.borrow().len(), 1);
    assert_eq!(
        attempts.borrow()[0].reason,
        crate::kernel::DismissAttemptReason::EscapeKey
    );
    assert!(matches!(
        attempts.borrow()[0].event,
        Some(crate::kernel::InputEvent::Key(_))
    ));
    cx.update(|_, cx| assert!(controller.close(Default::default(), cx)));
    menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
}

#[gpui::test]
fn trigger_virtual_list_reveals_last_of_ten_thousand_without_mounting_all_rows(
    cx: &mut TestAppContext,
) {
    let renders = Rc::new(std::cell::Cell::new(0));
    let rendered = renders.clone();
    let (menu, cx) = cx.add_window_view(|_, cx| {
        TriggerMenu::new(
            "Issues",
            vec![TriggerDefinition::new(
                "#",
                (1..=10_000)
                    .map(|id| TriggerSuggestion::new(format!("issue-{id}"), format!("Issue {id}")))
                    .collect(),
            )],
            cx.focus_handle(),
        )
        .with_virtualized_rows(px(32.))
        .parts(TriggerMenuParts {
            list: Rc::new(|| div().w(px(200.))),
            item: Rc::new(move |item, _| {
                rendered.set(rendered.get() + 1);
                div().child(item.label.clone())
            }),
            ..Default::default()
        })
    });
    menu.update(cx, |menu, cx| type_at_end(menu, "#", cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(cx.debug_bounds("trigger-suggestion-0").is_some());
    assert!(cx.debug_bounds("trigger-suggestion-9999").is_none());
    menu.update(cx, |menu, cx| {
        assert!(menu.handle_key(&Keystroke::parse("up").unwrap(), cx));
        assert_eq!(menu.active, Some(9999));
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(cx.debug_bounds("trigger-suggestion-9999").is_some());
    assert!(cx.debug_bounds("trigger-suggestion-0").is_none());
    assert!(renders.get() < 100, "only viewport rows should render");
}

#[gpui::test]
fn trigger_menu_agent_edits_without_focus_and_chooses_only_an_open_item(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use serde_json::json;
    let (editor, cx) =
        cx.add_window_view(|window, cx| TokenInput::new("Message", vec![], window, cx));
    let menu = cx.new(|cx| TriggerMenu::new("Message", vec![people("@")], cx.focus_handle()));
    menu.update(cx, |menu, cx| menu.follow_token_editor(Some(&editor), cx));
    let agent = cx.new(|_| Agent::new(20));
    agent.update(cx, |agent, cx| {
        let target = agent.track(&menu, Access::Interactive, cx);
        let step = |action: &str, args| AgentStep {
            r#ref: target.clone(),
            action: action.into(),
            args,
        };
        let choose = step("choose", vec![json!("alan")]);
        assert!(agent.act(std::slice::from_ref(&choose), cx).is_err());
        agent
            .act(&[step("insert", vec![json!("Hello ")])], cx)
            .unwrap();
        assert_eq!(editor.read(cx).label_text(), "Hello ");
        agent.act(&[step("open", vec![]), choose], cx).unwrap();
        assert!(editor.read(cx).label_text().contains("Alan"));
        assert!(!menu.read(cx).is_open());
    });
}

#[gpui::test]
fn trigger_menu_agent_checks_each_named_argument_before_choosing(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use serde_json::json;
    let mut rule = people("/");
    let mut name = TriggerArgument::new("name");
    name.required = true;
    name.items = Some(vec![
        TriggerSuggestion::new("wipe", "Wipe"),
        TriggerSuggestion::new("fast", "Fast"),
    ]);
    rule.items[0].arguments = vec![name];
    let chosen = Rc::new(RefCell::new(Vec::new()));
    let log = chosen.clone();
    let menu = cx.new(|cx| {
        TriggerMenu::new("Prompt", vec![rule], cx.focus_handle())
            .on_select(move |details| log.borrow_mut().push(details.arguments["name"].clone()))
    });
    menu.update(cx, |menu, cx| {
        type_at_end(menu, "/", cx);
        menu.set_controlled_open(false, cx);
        assert!(!menu.choose_value("alice", cx));
        menu.set_controlled_open(true, cx);
        assert!(menu.choose_value("alice", cx));
        type_at_end(menu, "/Alice ", cx);
        assert_eq!(menu.active, Some(0));
    });
    let agent = cx.new(|_| Agent::new(20));
    agent.update(cx, |agent, cx| {
        let target = agent.track(&menu, Access::Interactive, cx);
        let choose = |value: &str| AgentStep {
            r#ref: target.clone(),
            action: "choose".into(),
            args: vec![json!(value)],
        };
        agent
            .confirm_item(
                &target,
                json!("wipe"),
                Some("Erases the workspace.".into()),
                cx,
            )
            .unwrap();
        assert!(agent.act(&[choose("wipe")], cx).is_err());
        assert!(chosen.borrow().is_empty());
        agent.act(&[choose("fast")], cx).unwrap();
        assert_eq!(*chosen.borrow(), ["fast"]);
    });
}

#[gpui::test]
fn trigger_controller_result_uses_the_close_the_controlled_owner_applied(cx: &mut TestAppContext) {
    use crate::popups::PopupResultReason::Closed;
    use crate::trigger_menu::create_trigger_menu_controller;
    use futures_util::FutureExt;

    let (editor, cx) =
        cx.add_window_view(|window, cx| TokenInput::new("Message", vec![], window, cx));
    let controller = create_trigger_menu_controller();
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
            .with_controlled_open(false)
            .controller(controller.clone(), cx)
    });
    menu.update(cx, |menu, cx| menu.follow_token_editor(Some(&editor), cx));
    let mut result =
        Box::pin(cx.update(|window, cx| controller.open(Default::default(), window, cx)));
    assert!(result.as_mut().now_or_never().is_none());
    menu.update(cx, |menu, cx| menu.set_controlled_open(true, cx));
    cx.update(|_, cx| {
        assert!(controller.is_open(cx));
        assert!(controller.close(
            TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::ClosePress),
                event: None,
            },
            cx,
        ));
    });
    assert!(result.as_mut().now_or_never().is_none());
    menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
    assert_eq!(
        result.as_mut().now_or_never().unwrap().reason,
        Closed(TriggerMenuOpenChangeReason::ClosePress),
    );
}

#[gpui::test]
async fn trigger_open_writes_one_marker_and_settles_only_its_session(cx: &mut TestAppContext) {
    use crate::{
        popups::PopupResultReason::Closed,
        trigger_menu::{TriggerMenuOpenOptions, create_trigger_menu_controller},
    };
    let (editor, cx) =
        cx.add_window_view(|window, cx| TokenInput::new("Message", vec![], window, cx));
    let controller = create_trigger_menu_controller();
    let menu = cx.new(|cx| {
        TriggerMenu::new("People", vec![people("@"), people("/")], cx.focus_handle())
            .controller(controller.clone(), cx)
    });
    menu.update(cx, |menu, cx| menu.follow_token_editor(Some(&editor), cx));
    let (send, signal) = futures_channel::oneshot::channel();
    send.send(()).unwrap();
    let skipped = cx.update(|window, cx| {
        controller.open(
            TriggerMenuOpenOptions {
                signal: Some(signal),
                reason: Some(TriggerMenuOpenChangeReason::Shortcut),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    assert_eq!(
        skipped.await.reason,
        Closed(TriggerMenuOpenChangeReason::Shortcut)
    );
    assert_eq!(editor.read_with(cx, |editor, _| editor.offset_text()), "");
    let (stale, signal) = futures_channel::oneshot::channel();
    let (first, other) = cx.update(|window, cx| {
        let first = controller.open(
            TriggerMenuOpenOptions {
                trigger: Some("/".into()),
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(controller.is_open(cx));
        let other = controller.open(
            TriggerMenuOpenOptions {
                trigger: Some("/".into()),
                ..Default::default()
            },
            window,
            cx,
        );
        assert_eq!(editor.read(cx).offset_text(), "/");
        assert!(controller.close(
            TriggerMenuChangeOptions {
                reason: Some(TriggerMenuOpenChangeReason::ClosePress),
                event: None
            },
            cx
        ));
        (first, other)
    });
    for result in [first.await, other.await] {
        assert_eq!(
            result.reason,
            Closed(TriggerMenuOpenChangeReason::ClosePress)
        );
        assert!(result.return_value.is_none());
    }
    let (send, signal) = futures_channel::oneshot::channel();
    let reopened = cx.update(|window, cx| {
        controller.open(
            TriggerMenuOpenOptions {
                trigger: Some("/".into()),
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    _ = stale.send(());
    cx.run_until_parked();
    cx.update(|_, cx| assert!(controller.is_open(cx)));
    send.send(()).unwrap();
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!controller.is_open(cx)));
    assert_eq!(
        reopened.await.reason,
        Closed(TriggerMenuOpenChangeReason::Imperative)
    );
}

#[gpui::test]
fn overlapping_trigger_actions_keep_the_first_announcement_deadline(cx: &mut TestAppContext) {
    let mut view = crate::testing::mount(cx, |_, cx| {
        TriggerMenu::new("People", vec![people("@")], cx.focus_handle())
    });
    view.context().simulate_accessibility_activation();
    let menu = view.root().clone();
    let clock = view.context().executor();
    let mut start = || {
        menu.update(view.context(), |menu, cx| {
            menu.track_pending_announcement(Box::pin(std::future::pending()), cx)
        })
    };
    let first = start();
    clock.advance_clock(Duration::from_millis(600));
    let second = start();
    drop(first);
    view.context().run_until_parked();
    clock.advance_clock(Duration::from_millis(400));
    assert!(
        view.accessibility_tree()
            .unwrap()
            .to_string()
            .contains("Loading")
    );
    drop(second);
    view.settle();
    assert!(
        !view
            .accessibility_tree()
            .unwrap()
            .to_string()
            .contains("Loading")
    );
}

#[gpui::test]
fn cancelling_a_close_keeps_the_current_editor_and_its_subscription(cx: &mut TestAppContext) {
    use crate::text::{TextInput, text_field_adapter};

    for detach in [false, true] {
        let (editor, cx) = cx.add_window_view(|window, cx| TextInput::new("Message", window, cx));
        let veto = Rc::new(std::cell::Cell::new(true));
        let completions = Rc::new(RefCell::new(Vec::new()));
        let (menu, next) = cx.update(|window, cx| {
            let next = cx.new(|cx| TextInput::new("Other", window, cx));
            let focus = editor.read(cx).focus_handle(cx);
            focus.focus(window, cx);
            let menu = cx.new(|cx| {
                TriggerMenu::from_options(
                    "People",
                    focus,
                    TriggerMenuOptions {
                        editor: Some(Rc::new(text_field_adapter(&editor))),
                        triggers: vec![people("@")],
                        on_open_change: Some(Rc::new({
                            let veto = veto.clone();
                            move |open, _, details| {
                                if !open && veto.get() {
                                    details.cancel();
                                }
                            }
                        })),
                        on_open_change_complete: Some(Rc::new({
                            let completions = completions.clone();
                            move |open| completions.borrow_mut().push(open)
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            (menu, next)
        });
        let rebind =
            |menu: &mut TriggerMenu, window: &mut Window, cx: &mut Context<TriggerMenu>| {
                if detach {
                    menu.follow_token_editor(None, cx);
                } else {
                    menu.follow_editor(Rc::new(text_field_adapter(&next)), window, cx);
                }
            };
        crate::testing::settle(cx);
        cx.simulate_input("@");
        crate::testing::settle(cx);
        assert!(menu.read_with(cx, |menu, _| menu.is_open()));
        menu.update_in(cx, rebind);
        assert!(menu.read_with(cx, |menu, _| menu.is_open()));
        assert_eq!(*completions.borrow(), [true]);
        cx.simulate_input("a");
        crate::testing::settle(cx);
        menu.read_with(cx, |menu, _| assert_eq!(menu.matched().unwrap().query, "a"));

        veto.set(false);
        menu.update_in(cx, rebind);
        cx.simulate_input("l");
        crate::testing::settle(cx);
        assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
        assert_eq!(*completions.borrow(), [true, false]);
    }
}

#[gpui::test]
fn a_queued_editor_update_cannot_open_suggestions_for_its_replacement(cx: &mut TestAppContext) {
    use crate::text::{
        EditorChange, EditorContent, EditorReplaceOptions, TextEditorAdapter, TextRange, TextRect,
    };

    type Listener = Box<dyn FnMut(EditorChange, &mut App)>;

    #[derive(Default)]
    struct Editor {
        text: std::cell::Cell<&'static str>,
        listener: RefCell<Option<Listener>>,
    }

    impl TextEditorAdapter for Editor {
        fn element(&self, _: &App) -> Option<FocusHandle> {
            None
        }

        fn text_before(&self, _: usize, _: &Window, _: &App) -> Option<(String, usize)> {
            Some((self.text.get().into(), 0))
        }

        fn selection(&self, _: &Window, _: &App) -> Option<TextRange> {
            let end = self.text.get().len();
            Some((end..end).into())
        }

        fn rect_at(&self, _: usize, _: &App) -> Option<TextRect> {
            None
        }

        fn replace(
            &self,
            _: TextRange,
            _: EditorContent,
            _: EditorReplaceOptions,
            _: &mut Window,
            _: &mut App,
        ) {
            panic!("no suggestion should be applied");
        }

        fn subscribe(&self, listener: Listener, _: &mut App) -> Option<Subscription> {
            self.listener.replace(Some(listener));
            None
        }

        fn composing(&self, _: &App) -> bool {
            false
        }

        fn tokens(&self) -> bool {
            false
        }

        fn submit(&self, _: &mut Window, _: &mut App) {}
    }

    for same_adapter in [false, true] {
        let old = Rc::new(Editor::default());
        let replacement = if same_adapter {
            old.clone()
        } else {
            Rc::new(Editor::default())
        };
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let focus = cx.focus_handle();
            let mut menu = TriggerMenu::from_options(
                "People",
                focus,
                TriggerMenuOptions {
                    triggers: vec![people("@")],
                    ..Default::default()
                },
                window,
                cx,
            );
            menu.follow_editor(old.clone(), window, cx);
            menu
        });

        cx.update(|window, cx| {
            old.listener.borrow_mut().as_mut().unwrap()(EditorChange::CompositionEnd, cx);
            menu.update(cx, |menu, cx| {
                menu.follow_editor(replacement.clone(), window, cx)
            });
            replacement.text.set("@");
        });
        crate::testing::settle(cx);

        assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
        menu.update(cx, |menu, cx| {
            assert!(!menu.handle_key(&Keystroke::parse("enter").unwrap(), cx));
        });

        cx.update(|_, cx| {
            replacement.listener.borrow_mut().as_mut().unwrap()(EditorChange::CompositionEnd, cx);
        });
        crate::testing::settle(cx);
        assert!(menu.read_with(cx, |menu, _| menu.is_open()));

        // The same trigger at the same offset in another document isn't a user edit.
        let next = Rc::new(Editor::default());
        next.text.set("@");
        menu.update_in(cx, |menu, window, cx| menu.follow_editor(next, window, cx));
        crate::testing::settle(cx);
        assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
        menu.update(cx, |menu, cx| {
            assert!(!menu.handle_key(&Keystroke::parse("enter").unwrap(), cx));
        });
    }
}
