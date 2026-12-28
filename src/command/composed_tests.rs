use super::*;
use ::core::prelude::v1::test;

#[gpui::test]
fn composed_command_opens_the_named_page_and_keeps_its_local_handlers(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let rows = Rc::new(RefCell::new(Vec::new()));
    let item = |label: &'static str, page: Option<&str>| {
        let calls = calls.clone();
        CommandItem(CommandItemProps {
            value: "switch".into(),
            label: label.into(),
            page: page.map(str::to_owned),
            group: Some("Actions".into()),
            on_select: Some(Rc::new(move |_, _| {
                calls.borrow_mut().push(label);
                None
            })),
            ..Default::default()
        })
    };
    let capture = rows.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new("Search", CommandOptions::default(), window, cx)
            .compose(
                vec![
                    CommandPage(
                        Default::default(),
                        vec![item("Choose theme", Some("theme"))],
                    ),
                    CommandPage(
                        CommandPageProps {
                            value: Some("theme".into()),
                        },
                        vec![item("Dark", None)],
                    ),
                ],
                cx,
            )
            .item(move |props, _| {
                capture.borrow_mut().push(props.clone());
                div().child(props.label.clone())
            })
    });
    let api = CommandApi::new(&view);
    cx.update(|_, cx| {
        assert!(api.set_query("choose", Default::default(), cx));
        assert!(api.run(Some("switch"), cx));
        assert_eq!(api.get_pages(cx), ["theme"]);
        assert_eq!(api.get_query(cx), "");
    });
    cx.run_until_parked();
    view.update(cx, |cmd, cx| {
        cmd.set_options(
            CommandOptions {
                r#loop: Some(false),
                ..Default::default()
            },
            cx,
        )
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(api.run(None, cx)));
    assert_eq!(*calls.borrow(), ["Choose theme", "Dark"]);
    {
        let rows = rows.borrow();
        let root = rows.iter().find(|props| props.in_page.is_none()).unwrap();
        assert_eq!(root.page.as_deref(), Some("theme"));
        assert_eq!(root.group.as_deref(), Some("Actions"));
        assert!(root.on_select.is_some());
        let child = rows.last().unwrap();
        assert_eq!(child.label, "Dark");
        assert_eq!(child.in_page.as_deref(), Some("theme"));
        assert!(child.page.is_none());
        assert!(child.data.is_none());
    }
    cx.update(|_, cx| {
        assert!(api.pop(Default::default(), cx));
        assert_eq!(api.get_query(cx), "choose");
        assert!(api.push("unloaded", Default::default(), cx));
        assert!(api.push("theme", Default::default(), cx));
        assert!(api.run(None, cx));
    });
    assert_eq!(*calls.borrow(), ["Choose theme", "Dark", "Dark"]);
}

#[gpui::test]
fn composed_command_defaults_are_silent_and_unnamed_items_keep_distinct_keys(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let capture = changes.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let items = ["First", "Second"].map(|label| {
            CommandItem(CommandItemProps {
                label: label.into(),
                ..Default::default()
            })
        });
        Command::new(
            "Search",
            CommandOptions {
                on_value_change: Some(Rc::new(move |key, _| {
                    capture.borrow_mut().push(key.unwrap().to_owned())
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .compose(vec![CommandPage(Default::default(), items.into())], cx)
    });
    let api = CommandApi::new(&view);
    let first = cx.update(|window, cx| {
        api.focus(window, cx);
        api.get_value(cx).unwrap()
    });
    assert!(!first.is_empty());
    assert!(changes.borrow().is_empty());
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let second = cx.update(|_, cx| api.get_value(cx).unwrap());
    assert_ne!(first, second);
    assert_eq!(changes.borrow().as_slice(), std::slice::from_ref(&second));
    view.update(cx, |cmd, cx| cmd.set_options(Default::default(), cx));
    cx.update(|_, cx| assert_eq!(api.get_value(cx), Some(second)));
    assert_eq!(changes.borrow().len(), 1);
}
