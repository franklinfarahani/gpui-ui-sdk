use super::*;
use ::core::prelude::v1::test;

type Row = (&'static str, bool, bool);
type MountedRows = Rc<RefCell<Vec<(String, bool, bool)>>>;

fn capture_rows(command: Command, rows: MountedRows) -> Command {
    let frame = rows.clone();
    command
        .input(CommandInput::new(move |_, editor| {
            frame.borrow_mut().clear();
            editor
        }))
        .item(move |props, state| {
            rows.borrow_mut()
                .push((props.value.clone(), state.highlighted, state.pending));
            div().h(px(24.)).child(props.label.clone())
        })
}

fn assert_rows(cx: &mut VisualTestContext, rows: &MountedRows, expected: &[Row]) {
    crate::testing::settle(cx);
    let rows = rows.borrow();
    let rendered: Vec<_> = rows
        .iter()
        .map(|(key, highlighted, pending)| (key.as_str(), *highlighted, *pending))
        .collect();
    assert_eq!(rendered, expected);
}

#[gpui::test]
fn mounted_command_projects_navigation_and_controller_writes(app: &mut TestAppContext) {
    let controller = create_command_controller();
    let rows = MountedRows::default();
    let (_, cx) = app.add_window_view(|window, cx| {
        capture_rows(
            Command::new(
                "Commands",
                CommandOptions {
                    controller: Some(controller.clone()),
                    items: vec![
                        "apple".into(),
                        "banana".into(),
                        CommandDataItem {
                            disabled: true,
                            ..CommandDataItem::new("cherry")
                        }
                        .into(),
                    ],
                    ..Default::default()
                },
                window,
                cx,
            ),
            rows.clone(),
        )
    });
    cx.update(|window, cx| {
        window.activate_window();
        controller.focus(window, cx);
    });
    const APPLE: Row = ("apple", false, false);
    const BANANA: Row = ("banana", false, false);
    const CHERRY: Row = ("cherry", false, false);
    assert_rows(cx, &rows, &[("apple", true, false), BANANA, CHERRY]);

    cx.simulate_keystrokes("down");
    assert_rows(cx, &rows, &[APPLE, ("banana", true, false), CHERRY]);
    cx.simulate_keystrokes("down");
    assert_rows(cx, &rows, &[("apple", true, false), BANANA, CHERRY]);

    cx.update(|_, cx| {
        assert!(controller.set_value(Some("banana".into()), Default::default(), cx));
        assert_eq!(controller.get_value(cx).as_deref(), Some("banana"));
        assert!(controller.get_query(cx).is_empty());
    });
    assert_rows(cx, &rows, &[APPLE, ("banana", true, false), CHERRY]);
    cx.update(|_, cx| {
        assert!(controller.set_query("ch", Default::default(), cx));
        assert_eq!(controller.get_query(cx), "ch");
        assert_eq!(controller.get_value(cx), None);
    });
    assert_rows(cx, &rows, &[CHERRY]);
}

#[gpui::test]
fn mounted_command_projects_pending_settlement_and_late_items(app: &mut TestAppContext) {
    let controller = create_command_controller();
    let rows = MountedRows::default();
    let completion = Rc::new(RefCell::new(None));
    let (view, cx) = app.add_window_view(|window, cx| {
        let finish = completion.clone();
        capture_rows(
            Command::new(
                "Commands",
                CommandOptions {
                    controller: Some(controller.clone()),
                    items: vec!["apple".into(), "banana".into(), "grape".into()],
                    filter: Some(ListFilter::Contains.into()),
                    on_action: Some(Rc::new(move |key, _| {
                        assert_eq!(key, "banana");
                        let (send, receive) = futures_channel::oneshot::channel();
                        finish.replace(Some(send));
                        Box::pin(async move { receive.await.unwrap() })
                    })),
                    ..Default::default()
                },
                window,
                cx,
            ),
            rows.clone(),
        )
    });
    cx.update(|window, _| window.activate_window());
    const BANANA: Row = ("banana", false, false);
    const GRAPE: Row = ("grape", false, false);
    const ACTIVE_APPLE: Row = ("apple", true, false);
    assert_rows(cx, &rows, &[ACTIVE_APPLE, BANANA, GRAPE]);

    cx.update(|_, cx| assert!(controller.set_query("a", Default::default(), cx)));
    assert_rows(cx, &rows, &[ACTIVE_APPLE, BANANA, GRAPE]);
    cx.update(|_, cx| assert!(controller.set_query("an", Default::default(), cx)));
    assert_rows(cx, &rows, &[("banana", true, false)]);
    cx.update(|_, cx| assert!(controller.set_query("p", Default::default(), cx)));
    assert_rows(cx, &rows, &[ACTIVE_APPLE, GRAPE]);
    cx.update(|_, cx| assert!(controller.set_query("", Default::default(), cx)));
    assert_rows(cx, &rows, &[ACTIVE_APPLE, BANANA, GRAPE]);

    cx.update(|_, cx| {
        controller.run(Some("banana"), cx);
        controller.run(Some("banana"), cx);
    });
    assert_rows(cx, &rows, &[ACTIVE_APPLE, ("banana", false, true), GRAPE]);
    completion
        .borrow_mut()
        .take()
        .unwrap()
        .send(Ok(()))
        .unwrap();
    assert_rows(cx, &rows, &[ACTIVE_APPLE, BANANA, GRAPE]);

    cx.update(|_, cx| {
        assert!(controller.set_query("e", Default::default(), cx));
        view.update(cx, |command, cx| {
            command.set_options(
                CommandOptions {
                    items: vec![
                        "apple".into(),
                        "banana".into(),
                        "grape".into(),
                        "pear".into(),
                    ],
                    status: AsyncOptionsStatus::Idle,
                    ..command.options.clone()
                },
                cx,
            )
        });
    });
    assert_rows(cx, &rows, &[ACTIVE_APPLE, GRAPE, ("pear", false, false)]);
    cx.update(|_, cx| assert_eq!(controller.get_query(cx), "e"));
    cx.update(|_, cx| assert!(controller.set_query("ar", Default::default(), cx)));
    assert_rows(cx, &rows, &[("pear", true, false)]);
}
