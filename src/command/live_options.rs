use super::*;
use ::core::prelude::v1::test;

#[gpui::test]
fn controlled_command_reports_the_proposed_rank_and_accepts_owner_state_once(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let capture = changes.clone();
    let options = CommandOptions {
        items: vec!["Calendar".into(), "Search Emoji".into(), "Settings".into()],
        query: Some(String::new()),
        value: Some(Some("Calendar".into())),
        on_value_change: Some(Rc::new(move |key, details| {
            capture
                .borrow_mut()
                .push((key.map(str::to_owned), details.index, details.reason))
        })),
        ..Default::default()
    };
    let (view, cx) =
        cx.add_window_view(|window, cx| Command::new("Search", options.clone(), window, cx));
    let api = CommandApi::new(&view);
    cx.update(|window, cx| api.focus(window, cx));
    // A single input event carries the complete proposed text.
    view.update(cx, |cmd, cx| {
        let editor = cmd.engine.read(cx).input.clone();
        editor.update(cx, |editor, cx| editor.set_value("se", cx));
    });
    cx.run_until_parked();
    assert_eq!(
        *changes.borrow(),
        [(
            Some("Settings".into()),
            Some(0),
            CommandValueChangeReason::InputChange
        )]
    );
    cx.update(|_, cx| {
        assert_eq!(api.get_query(cx), "");
        assert_eq!(api.get_value(cx).as_deref(), Some("Calendar"));
    });
    view.update(cx, |cmd, cx| {
        cmd.set_options(
            CommandOptions {
                value: Some(Some("Settings".into())),
                query: Some("se".into()),
                ..options
            },
            cx,
        )
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(api.get_query(cx), "se");
        assert_eq!(api.get_value(cx).as_deref(), Some("Settings"));
    });
    assert_eq!(changes.borrow().len(), 1);
}

#[gpui::test]
fn live_command_options_replace_handlers_and_policy_on_the_focused_editor(cx: &mut TestAppContext) {
    let old = create_command_controller();
    let current = create_command_controller();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                controller: Some(old.clone()),
                items: vec!["Copy".into(), "Commit".into()],
                default_query: "co".into(),
                on_value_change: Some(Rc::new(|_, _| panic!("stale value handler"))),
                on_action: Some(Rc::new(|_, _| panic!("stale action"))),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| old.focus(window, cx));
    let editor = view.read_with(cx, |cmd, cx| cmd.engine.read(cx).input.clone());
    let changes = Rc::new(RefCell::new(Vec::new()));
    let capture = changes.clone();
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let actions = invoked.clone();
    let next = CommandOptions {
        controller: Some(current.clone()),
        items: vec!["Disconnect".into(), "Code".into(), "Color".into()],
        filter: Some(ListFilter::StartsWith.into()),
        default_query: "ignored".into(),
        default_pages: vec!["ignored".into()],
        r#loop: Some(false),
        on_value_change: Some(Rc::new(move |key, details| {
            capture
                .borrow_mut()
                .push((key.unwrap_or("-").to_owned(), details.reason));
        })),
        on_action: Some(Rc::new(move |key, details| {
            actions.borrow_mut().push((key.to_string(), details.source));
            Box::pin(async { Ok(()) })
        })),
        ..Default::default()
    };
    view.update(cx, |cmd, cx| cmd.set_options(next, cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(view.read(cx).engine.read(cx).input, editor);
        assert!(editor.read(cx).focus_handle(cx).is_focused(window));
        assert!(!old.set_query("old", Default::default(), cx));
        assert_eq!(current.get_query(cx), "co");
        assert!(current.get_pages(cx).is_empty());
        assert_eq!(current.get_value(cx).as_deref(), Some("Code"));
    });
    cx.simulate_keystrokes("down down");
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(current.get_value(cx).as_deref(), Some("Color"));
        current.run(None, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        *invoked.borrow(),
        [("Color".into(), ChangeSource::Programmatic)]
    );
    assert_eq!(
        changes.borrow()[..2],
        [
            ("Code".into(), CommandValueChangeReason::ItemRemoved),
            ("Color".into(), CommandValueChangeReason::ListNavigation),
        ]
    );
}

#[gpui::test]
fn command_reconfigures_controlled_paths_without_intermediate_writes(cx: &mut TestAppContext) {
    let options = CommandOptions {
        items: vec![
            CommandDataItem {
                items: Some(vec!["Dark".into(), "Light".into()]),
                ..CommandDataItem::new("Theme")
            }
            .into(),
            "Other".into(),
        ],
        value: Some(Some("Other".into())),
        query: Some("oth".into()),
        pages: Some(vec![]),
        on_value_change: Some(Rc::new(|_, _| panic!("owner value echoed"))),
        on_pages_change: Some(Rc::new(|_, _| panic!("owner pages echoed"))),
        on_query_change: Some(Rc::new(|_, _| panic!("owner query echoed"))),
        ..Default::default()
    };
    let (view, first) =
        cx.add_window_view(|window, cx| Command::new("Search", options.clone(), window, cx));
    let next = CommandOptions {
        pages: Some(vec!["Theme".into()]),
        query: Some("l".into()),
        value: Some(Some("Light".into())),
        ..options
    };
    view.update(first, |cmd, cx| cmd.set_options(next.clone(), cx));
    let (fresh, cx) =
        cx.add_window_view(|window, cx| Command::new("Search", next.clone(), window, cx));
    let snapshot = |cmd: &Command, cx: &App| {
        let e = cmd.engine.read(cx);
        (
            e.pages().to_vec(),
            e.query().to_owned(),
            e.highlighted().cloned(),
            e.visible()
                .iter()
                .map(|item| item.key.clone())
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(view.read_with(cx, snapshot), fresh.read_with(cx, snapshot));
    view.update(cx, |cmd, cx| {
        cmd.set_options(
            CommandOptions {
                items: next.items,
                ..Default::default()
            },
            cx,
        )
    });
    let api = CommandApi::new(&view);
    cx.update(|_, cx| {
        assert_eq!(api.get_pages(cx), ["Theme"]);
        assert_eq!(api.get_query(cx), "l");
        assert!(api.set_query("d", Default::default(), cx));
        assert_eq!(api.get_value(cx).as_deref(), Some("Dark"));
        assert!(api.pop(Default::default(), cx));
        assert!(api.get_pages(cx).is_empty());
    });
}

#[gpui::test]
fn replacing_command_results_proposes_only_a_missing_owner_highlight(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let capture = changes.clone();
    let mut options = CommandOptions {
        items: vec!["Inbox".into(), "Profile".into()],
        filter: Some(ListFilter::Off.into()),
        query: Some(String::new()),
        value: Some(Some("Profile".into())),
        on_value_change: Some(Rc::new(move |key, details| {
            capture
                .borrow_mut()
                .push((key.map(str::to_owned), details.index, details.reason));
        })),
        ..Default::default()
    };
    let (view, cx) =
        cx.add_window_view(|window, cx| Command::new("Search", options.clone(), window, cx));
    let api = CommandApi::new(&view);
    let refresh = |options: &CommandOptions, cx: &mut VisualTestContext| {
        view.update(cx, |cmd, cx| cmd.set_options(options.clone(), cx));
        cx.run_until_parked();
    };
    options.query = Some("se".into());
    options.status = AsyncOptionsStatus::Loading;
    refresh(&options, cx);
    assert!(changes.borrow().is_empty());
    options.items = vec!["Settings".into(), "Profile".into()];
    options.status = AsyncOptionsStatus::Idle;
    refresh(&options, cx);
    assert!(changes.borrow().is_empty());
    options.items = vec!["Settings".into()];
    refresh(&options, cx);
    assert_eq!(
        changes.take(),
        [(
            Some("Settings".into()),
            Some(0),
            CommandValueChangeReason::ItemRemoved
        )]
    );
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("Profile")));
    refresh(&options, cx);
    assert!(changes.borrow().is_empty());
    options.value = Some(Some("Settings".into()));
    refresh(&options, cx);
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("Settings")));
    assert!(changes.borrow().is_empty());

    // A stable key can also leave the results when its label changes.
    options.filter = Some(ListFilter::StartsWith.into());
    options.items.push("Search".into());
    refresh(&options, cx);
    assert!(changes.borrow().is_empty());
    options.items[0] = CommandDataItem {
        label: "Preferences".into(),
        ..CommandDataItem::new("Settings")
    }
    .into();
    refresh(&options, cx);
    assert_eq!(
        changes.take(),
        [(
            Some("Search".into()),
            Some(0),
            CommandValueChangeReason::ItemRemoved
        )]
    );
    cx.update(|_, cx| assert_eq!(api.get_value(cx).as_deref(), Some("Settings")));
}
