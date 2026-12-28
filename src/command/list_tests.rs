use super::*;
use ::core::prelude::v1::test;

fn capture_list(data: Rc<RefCell<CommandData>>) -> CommandList {
    CommandList::new(move |state| {
        data.replace(state.items.clone());
        div()
    })
}

fn group(label: &'static str, items: Vec<CommandDataItem>) -> CommandEntry {
    CommandEntry::Group(CommandDataGroup {
        label: label.into(),
        items,
        ..Default::default()
    })
}

#[gpui::test]
fn command_ranks_settings_ahead_of_suggestions_without_the_separator(cx: &mut TestAppContext) {
    let data = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let item = |value: &str, label: &'static str| CommandDataItem {
            label: label.into(),
            ..CommandDataItem::new(value)
        };
        let items = vec![
            group(
                "Suggestions",
                vec![
                    item("calendar", "Calendar"),
                    CommandDataItem {
                        keywords: vec!["smiley".into()],
                        ..item("emoji", "Search Emoji")
                    },
                    CommandDataItem {
                        disabled: true,
                        ..item("calculator", "Calculator")
                    },
                ],
            ),
            CommandEntry::Separator,
            group(
                "Settings",
                vec![
                    CommandDataItem {
                        shortcut: Some("mod+p".into()),
                        ..item("profile", "Profile")
                    },
                    CommandDataItem {
                        items: Some(vec!["Light".into(), "Dark".into()]),
                        ..item("theme", "Change theme…")
                    },
                    CommandDataItem {
                        shortcut: Some("mod+s".into()),
                        ..item("settings", "Settings")
                    },
                ],
            ),
        ];
        Command::new(
            "Search",
            CommandOptions {
                items,
                ..Default::default()
            },
            window,
            cx,
        )
        .list(capture_list(data.clone()))
        .separator(|| div().h(px(1.)).debug_selector(|| "command-divider".into()))
    });
    cx.run_until_parked();
    {
        let entries = data.borrow();
        let [
            CommandEntry::Group(first),
            CommandEntry::Separator,
            CommandEntry::Group(second),
        ] = &entries[..]
        else {
            panic!("expected two groups separated in source order, got {entries:?}");
        };
        assert_eq!(first.label, "Suggestions");
        assert_eq!(second.label, "Settings");
        assert!(first.items[2].disabled);
        assert_eq!(second.items[1].items.as_ref().unwrap().len(), 2);
    }
    let api = CommandApi::new(&view);
    cx.update(|_, cx| assert!(api.set_query("se", Default::default(), cx)));
    cx.run_until_parked();
    let entries = data.borrow();
    let [CommandEntry::Group(first), CommandEntry::Group(second)] = &entries[..] else {
        panic!("expected two ranked groups, got {entries:?}");
    };
    assert_eq!(first.label, "Settings");
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.items[0].value, "settings");
    assert_eq!(first.items[0].shortcut.as_deref(), Some("mod+s"));
    assert_eq!(second.label, "Suggestions");
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.items[0].value, "emoji");
    assert_eq!(second.items[0].keywords, ["smiley"]);
}

#[gpui::test]
fn command_keeps_separators_only_when_filtered_rows_keep_their_order(cx: &mut TestAppContext) {
    let data = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let items = vec![
            "Apple".into(),
            "Apricot".into(),
            CommandEntry::Separator,
            "Avocado".into(),
            "Banana".into(),
        ];
        Command::new(
            "Search",
            CommandOptions {
                items,
                ..Default::default()
            },
            window,
            cx,
        )
        .list(capture_list(data.clone()))
        .separator(|| div().h(px(1.)).debug_selector(|| "command-divider".into()))
    });
    let labels = || {
        data.borrow()
            .iter()
            .map(|entry| match entry {
                CommandEntry::Item(item) => item.value.clone(),
                CommandEntry::Separator => "|".to_owned(),
                CommandEntry::Group(_) => panic!("unexpected group"),
            })
            .collect::<Vec<_>>()
    };
    view.update(cx, |cmd, cx| {
        cmd.set_options(
            CommandOptions {
                filter: Some(
                    ListFilter::Custom(Rc::new(|item, _| item.label.starts_with('A'))).into(),
                ),
                ..cmd.options.clone()
            },
            cx,
        )
    });
    let api = CommandApi::new(&view);
    cx.update(|_, cx| assert!(api.set_query("a", Default::default(), cx)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("command-divider").is_some());
    assert_eq!(labels(), ["Apple", "Apricot", "|", "Avocado"]);
    view.update(cx, |cmd, cx| {
        cmd.set_options(
            CommandOptions {
                filter: Some(
                    ListFilter::Rank(Rc::new(|item, _| {
                        if item.value.get::<String>().unwrap() == "Avocado" {
                            2.
                        } else {
                            1.
                        }
                    }))
                    .into(),
                ),
                ..cmd.options.clone()
            },
            cx,
        )
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("command-divider").is_none());
    assert_eq!(labels(), ["Avocado", "Apple", "Apricot", "Banana"]);
}

#[gpui::test]
fn command_page_filter_keeps_equal_headings_distinct_and_skips_hidden_boundaries(
    cx: &mut TestAppContext,
) {
    let data = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let page = |items| {
            CommandDataItem {
                items: Some(items),
                ..CommandDataItem::new("page")
            }
            .into()
        };
        let items = vec![
            page(vec!["earlier".into()]),
            page(vec![
                CommandEntry::Separator,
                group(
                    "Actions",
                    vec![CommandDataItem::new("Add"), CommandDataItem::new("Copy")],
                ),
                group("Actions", vec![CommandDataItem::new("Apply")]),
                CommandEntry::Separator,
                "Cut".into(),
                CommandEntry::Separator,
                "Append".into(),
                CommandEntry::Separator,
            ]),
        ];
        Command::new(
            "Search",
            CommandOptions {
                items,
                empty_items: Some(vec!["Recent".into()]),
                filter: Some(ListFilter::StartsWith.into()),
                ..Default::default()
            },
            window,
            cx,
        )
        .list(capture_list(data.clone()))
    });
    cx.run_until_parked();
    assert!(matches!(&data.borrow()[..], [CommandEntry::Item(item)] if item.value == "Recent"));
    let api = CommandApi::new(&view);
    cx.update(|_, cx| {
        assert!(api.push("page", Default::default(), cx));
        assert!(api.set_query("a", Default::default(), cx));
    });
    cx.run_until_parked();
    {
        let entries = data.borrow();
        let [
            CommandEntry::Group(left),
            CommandEntry::Group(right),
            CommandEntry::Separator,
            CommandEntry::Item(last),
        ] = &entries[..]
        else {
            panic!("expected separate matching groups and a single boundary, got {entries:?}");
        };
        assert_eq!(left.items.len(), 1);
        assert_eq!(left.items[0].value, "Add");
        assert_eq!(right.items[0].value, "Apply");
        assert_eq!(last.value, "Append");
    }
    view.update(cx, |cmd, cx| {
        cmd.set_options(
            CommandOptions {
                filter: Some(ListFilter::Off.into()),
                ..cmd.options.clone()
            },
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(data.borrow().len(), 8);
    cx.update(|_, cx| assert!(api.push("unloaded", Default::default(), cx)));
    cx.run_until_parked();
    assert!(data.borrow().is_empty());
}

#[gpui::test]
fn composed_command_filters_in_author_order_for_highlight_and_navigation(cx: &mut TestAppContext) {
    let data = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let items = ["git push", "fetch", "push"]
            .into_iter()
            .map(|label| {
                CommandItem(CommandItemProps {
                    value: label.into(),
                    label: label.into(),
                    ..Default::default()
                })
            })
            .collect();
        Command::new("Search", CommandOptions::default(), window, cx)
            .compose(vec![CommandPage(Default::default(), items)], cx)
            .list(capture_list(data.clone()))
    });
    let api = CommandApi::new(&view);
    cx.update(|window, cx| {
        api.focus(window, cx);
        assert!(api.set_query("push", Default::default(), cx));
    });
    let check_order = || {
        assert_eq!(
            commands(&data.borrow())
                .map(|(item, _)| item.value.clone())
                .collect::<Vec<_>>(),
            ["git push", "push"]
        );
    };
    cx.run_until_parked();
    check_order();
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("git push")));
    cx.simulate_keystrokes("down");
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("push")));

    view.update(cx, |command, cx| {
        let score = ListFilter::Rank(Rc::new(|item, _| match item.label.as_ref() {
            "push" => 2.,
            "git push" => 1.,
            _ => 0.,
        }));
        command.set_options(
            CommandOptions {
                filter: Some(score.into()),
                ..Default::default()
            },
            cx,
        );
    });
    cx.run_until_parked();
    check_order();
    cx.simulate_keystrokes("up");
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("git push")));
}

#[gpui::test]
fn command_custom_scoring_ranks_and_hides_zeroes(cx: &mut TestAppContext) {
    let data = Rc::new(RefCell::new(Vec::new()));
    let score = ListFilter::Rank(Rc::new(|item, query| {
        assert_eq!(query, "x");
        item.label.len() as f64 - 1.
    }));
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                items: vec!["a".into(), "bb".into(), "ccc".into()],
                default_query: "x".into(),
                filter: Some(score.into()),
                ..Default::default()
            },
            window,
            cx,
        )
        .list(capture_list(data.clone()))
    });
    cx.run_until_parked();
    assert_eq!(
        commands(&data.borrow())
            .map(|(item, _)| item.value.clone())
            .collect::<Vec<_>>(),
        ["ccc", "bb"]
    );
    let api = CommandApi::new(&view);
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("ccc")));
}

#[gpui::test]
fn command_empty_tracks_loading_and_results_outside_the_listbox(cx: &mut TestAppContext) {
    let latest = Rc::new(RefCell::new(None));
    let seen = latest.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                items: vec!["Alpha".into(), CommandEntry::Separator, "Beta".into()],
                ..Default::default()
            },
            window,
            cx,
        )
        .empty(CommandEmpty::new(move |state| {
            seen.replace(Some((state.empty, state.loading, state.query.to_string())));
            div()
                .child(
                    div()
                        .id("prompt")
                        .role(Role::Label)
                        .aria_label("Empty status"),
                )
                .when(state.empty && !state.loading, |d| d.child("Nothing here"))
        }))
    });
    cx.simulate_accessibility_activation();
    let check = |cx: &mut VisualTestContext, empty, loading, query: &str| {
        cx.run_until_parked();
        assert_eq!(*latest.borrow(), Some((empty, loading, query.to_owned())));
        let raw = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let list = nodes
            .values()
            .find(|n| n["aria"]["role"] == "ListBox")
            .unwrap();
        let (id, _) = nodes
            .iter()
            .find(|(_, n)| {
                n["aria"]["role"] == "Status"
                    && n["children"].as_array().is_some_and(|ids| {
                        ids.iter().any(|child| {
                            nodes[child.as_str().unwrap()]["aria"]["label"] == "Empty status"
                        })
                    })
            })
            .unwrap();
        assert!(
            !list["children"]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|child| child == id))
        );
        assert!(!nodes.values().any(|n| n["aria"]["role"] == "Splitter"));
    };
    check(cx, false, false, "");
    let api = CommandApi::new(&view);
    cx.update(|_, cx| assert!(api.set_query("no", Default::default(), cx)));
    check(cx, true, false, "no");
    view.update(cx, |v, cx| {
        v.set_options(
            CommandOptions {
                items: vec![],
                status: AsyncOptionsStatus::Loading,
                ..v.options.clone()
            },
            cx,
        )
    });
    check(cx, true, true, "no");
    view.update(cx, |v, cx| {
        v.set_options(
            CommandOptions {
                items: vec!["Notes".into()],
                status: AsyncOptionsStatus::Idle,
                ..v.options.clone()
            },
            cx,
        )
    });
    check(cx, false, false, "no");
}

#[gpui::test]
fn command_names_distinct_groups_and_reveals_the_nested_option(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let section = |range: std::ops::Range<usize>| {
            group(
                "Actions",
                range
                    .map(|n| CommandDataItem::new(format!("Action {n}")))
                    .collect(),
            )
        };
        Command::new(
            "Search",
            CommandOptions {
                default_value: Some(Some("Action 10".into())),
                items: vec![
                    section(0..8),
                    CommandEntry::Separator,
                    group("Empty", vec![]),
                    section(8..16),
                    "Exit".into(),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
        .list(CommandList::new(|_| {
            div().max_h(px(96.)).debug_selector(|| "viewport".into())
        }))
        .item(|item, _| {
            let label = item.label.to_string();
            div()
                .h(px(28.))
                .debug_selector(move || label.clone())
                .child(item.label.clone())
        })
    });
    cx.simulate_accessibility_activation();
    cx.focus(&view);
    let check = |cx: &mut VisualTestContext, target: &'static str, expected: &[usize]| {
        cx.run_until_parked();
        let raw = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let list = nodes
            .values()
            .find(|n| n["aria"]["role"] == "ListBox")
            .unwrap();
        let groups = list["children"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| &nodes[key.as_str().unwrap()])
            .filter(|node| node["aria"]["role"] == "Group" && node["aria"]["label"].is_string())
            .map(|group| {
                assert_eq!(group["aria"]["label"], "Actions");
                group["children"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|key| nodes[key.as_str().unwrap()]["aria"]["role"] == "ListBoxOption")
                    .count()
            })
            .collect::<Vec<_>>();
        assert_eq!(groups, expected);
        let row = cx.debug_bounds(target).unwrap();
        let viewport = cx.debug_bounds("viewport").unwrap();
        assert!(
            row.top() >= viewport.top() && row.bottom() <= viewport.bottom(),
            "{target} {row:?} outside {viewport:?}"
        );
    };
    check(cx, "Action 10", &[8, 8]);
    cx.simulate_keystrokes("end");
    check(cx, "Exit", &[8, 8]);
    cx.simulate_keystrokes("up");
    check(cx, "Action 15", &[8, 8]);
    cx.simulate_keystrokes("home");
    check(cx, "Action 0", &[8, 8]);
    cx.simulate_input("15");
    check(cx, "Action 15", &[1]);
    cx.simulate_keystrokes("escape");
    check(cx, "Action 0", &[8, 8]);
    let api = CommandApi::new(&view);
    cx.update(|_, cx| assert!(api.set_value(Some("Action 12".into()), Default::default(), cx)));
    check(cx, "Action 12", &[8, 8]);
}
