use super::*;
use ::core::prelude::v1::test;
use std::cell::Cell;

#[gpui::test]
fn controlled_command_notifies_its_owner_of_fresh_proposals_only(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                items: vec!["Apple".into(), "Banana".into()],
                value: Some(Some("Apple".into())),
                query: Some(String::new()),
                pages: Some(Vec::new()),
                on_query_change: Some(Rc::new(|text, details| {
                    if text == "veto" {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.run_until_parked();
    let notified = Rc::new(Cell::new(false));
    let capture = notified.clone();
    let _sub = cx.update(|_, cx| cx.observe(&view, move |_, _| capture.set(true)));
    let api = CommandApi::new(&view);
    cx.update(|_, cx| assert!(!api.set_query("veto", Default::default(), cx)));
    cx.run_until_parked();
    assert!(!notified.replace(false));
    cx.update(|_, cx| assert!(api.set_query("Ap", Default::default(), cx)));
    cx.run_until_parked();
    assert!(notified.replace(false), "owner missed proposed query");
    cx.update(|_, cx| assert!(api.set_value(Some("Banana".into()), Default::default(), cx)));
    cx.run_until_parked();
    assert!(notified.replace(false), "owner missed proposed value");
    cx.update(|_, cx| assert!(api.set_pages(&["Theme".into()], Default::default(), cx)));
    cx.run_until_parked();
    assert!(notified.replace(false), "owner missed proposed page path");
    cx.update(|_, cx| {
        assert!(api.get_pages(cx).is_empty());
        assert_eq!(api.get_query(cx), "");
        assert_eq!(api.get_value(cx).as_deref(), Some("Apple"));
    });
}

#[gpui::test]
fn command_shortcuts_match_all_alternatives_and_publish_platform_keys(cx: &mut TestAppContext) {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let capture = actions.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::platform::set_platform(cx, ShortcutPlatform::Other);
        Command::new(
            "Search",
            CommandOptions {
                items: vec![
                    "First".into(),
                    CommandDataItem {
                        shortcut: Some("mod+p alt+enter".into()),
                        ..CommandDataItem::new("Profile")
                    }
                    .into(),
                ],
                on_action: Some(Rc::new(move |key, details| {
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    capture.borrow_mut().push(key.to_owned());
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    let api = CommandApi::new(&view);
    cx.update(|window, cx| api.focus(window, cx));
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    cx.simulate_keystrokes("alt-enter");
    cx.run_until_parked();
    assert_eq!(*actions.borrow(), ["Profile"]);
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let profile = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["role"] == "ListBoxOption" && node["aria"]["label"] == "Profile")
        .unwrap();
    assert_eq!(profile["aria"]["keyboard_shortcut"], "Control+P Alt+Enter");
    cx.update(|_, cx| {
        assert!(api.set_query("first", Default::default(), cx));
        crate::platform::set_platform(cx, ShortcutPlatform::Apple);
    });
    cx.simulate_keystrokes("ctrl-p");
    cx.run_until_parked();
    assert_eq!(*actions.borrow(), ["Profile"]);
    cx.simulate_keystrokes("cmd-p");
    cx.run_until_parked();
    assert_eq!(*actions.borrow(), ["Profile", "Profile"]);
}

#[gpui::test]
fn shortcut_on_enter_opens_a_page_with_the_shortcut_reason(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                items: vec![
                    CommandDataItem {
                        shortcut: Some("alt+enter".into()),
                        items: Some(vec!["Dark".into()]),
                        ..CommandDataItem::new("Theme")
                    }
                    .into(),
                ],
                on_pages_change: Some(Rc::new(|_, details| {
                    assert_eq!(details.reason, CommandPagesChangeReason::Shortcut);
                    assert_eq!(details.source, ChangeSource::Keyboard);
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = CommandApi::new(&view);
    cx.update(|window, cx| api.focus(window, cx));
    cx.simulate_keystrokes("alt-enter");
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(api.get_pages(cx), ["Theme"]));
}

#[gpui::test]
fn plain_shortcut_alternatives_leave_text_entry_to_the_editor(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                items: vec![
                    CommandDataItem {
                        shortcut: Some("p mod+p".into()),
                        ..CommandDataItem::new("Profile")
                    }
                    .into(),
                ],
                on_action: Some(Rc::new(|_, _| panic!("plain text ran a shortcut"))),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = CommandApi::new(&view);
    cx.update(|window, cx| api.focus(window, cx));
    cx.simulate_keystrokes("p");
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(api.get_query(cx), "p"));
}

#[gpui::test]
fn page_prompt_changes_without_renaming_or_replacing_the_focused_editor(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new("Search commands", Default::default(), window, cx).input(
            CommandInput::default().placeholder(|state| {
                if state.page.is_some() {
                    "Search this page…"
                } else {
                    "Choose a command…"
                }
                .into()
            }),
        )
    });
    let api = CommandApi::new(&view);
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| api.focus(window, cx));
    let prompt = |cx: &mut VisualTestContext, expected: &str| {
        crate::testing::settle(cx);
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let id = tree["gpui_focus"].as_str().unwrap();
        let field = &tree["nodes"][id]["aria"];
        assert_eq!(field["label"], "Search commands");
        assert_eq!(field["placeholder"], expected);
        id.to_owned()
    };
    let field = prompt(cx, "Choose a command…");
    cx.update(|_, cx| assert!(api.push("theme", Default::default(), cx)));
    assert_eq!(prompt(cx, "Search this page…"), field);
    cx.update(|_, cx| assert!(api.pop(Default::default(), cx)));
    assert_eq!(prompt(cx, "Choose a command…"), field);
}

#[gpui::test]
fn accepted_page_reports_its_own_cause_after_a_later_write(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let capture = changes.clone();
    let options = CommandOptions {
        pages: Some(vec![]),
        value: Some(Some("Theme".into())),
        items: vec![
            "Home".into(),
            CommandDataItem {
                items: Some(vec!["Dark".into()]),
                ..CommandDataItem::new("Theme")
            }
            .into(),
        ],
        default_query: "th".into(),
        on_value_change: Some(Rc::new(move |next, details| {
            capture
                .borrow_mut()
                .push((next.map(str::to_owned), details.reason, details.source));
        })),
        ..Default::default()
    };
    let (view, cx) =
        cx.add_window_view(|window, cx| Command::new("Search", options.clone(), window, cx));
    let api = CommandApi::new(&view);
    cx.update(|window, cx| api.focus(window, cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(
        changes.borrow().is_empty(),
        "the previous page should not propose Home while clearing its query"
    );
    cx.update(|_, cx| {
        assert!(api.get_pages(cx).is_empty());
        assert_eq!(api.get_query(cx), "");
        assert!(!api.set_value(Some("Theme".into()), Default::default(), cx));
    });
    view.update(cx, |command, cx| {
        command.set_options(
            CommandOptions {
                pages: Some(vec!["Theme".into()]),
                ..options
            },
            cx,
        )
    });
    assert_eq!(
        *changes.borrow(),
        [(
            Some("Dark".into()),
            CommandValueChangeReason::ItemPress,
            ChangeSource::Keyboard
        )]
    );
}
