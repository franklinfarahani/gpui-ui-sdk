use super::*;
use ::core::prelude::v1::test;
use std::time::Duration;

#[gpui::test]
fn command_announces_one_continuous_pending_interval_without_hiding_results(
    cx: &mut TestAppContext,
) {
    let running = Rc::new(RefCell::new(Vec::new()));
    let senders = running.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search",
            CommandOptions {
                items: vec!["Deploy".into(), "Sync".into(), "Refresh".into()],
                on_action: Some(Rc::new(move |_, _| {
                    let (send, receive) = futures_channel::oneshot::channel();
                    senders.borrow_mut().push(send);
                    Box::pin(async move { receive.await.unwrap() })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .status(CommandStatus::new(|_| {
            div()
                .debug_selector(|| "command-results".into())
                .child("Three commands")
        }))
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let api = CommandApi::new(&view);
    let advance = |ms, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    let announces = |cx: &mut VisualTestContext, message: &str| {
        let raw = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let statuses = |label: &str| {
            nodes
                .values()
                .filter(|node| node["aria"]["role"] == "Status" && node["aria"]["label"] == label)
                .count()
        };
        assert!(cx.debug_bounds("command-results").is_some());
        statuses(message)
    };
    cx.update(|_, cx| assert!(api.run(Some("Deploy"), cx)));
    cx.run_until_parked();
    advance(600, cx);
    assert_eq!(announces(cx, "Loading"), 0);
    cx.update(|_, cx| assert!(api.run(Some("Sync"), cx)));
    running.borrow_mut().remove(0).send(Ok(())).unwrap();
    cx.run_until_parked();
    advance(399, cx);
    assert_eq!(announces(cx, "Loading"), 0);
    advance(1, cx);
    assert_eq!(announces(cx, "Loading"), 1);
    assert_ne!(
        cx.update(|_, cx| api.get_value(cx)).as_deref(),
        Some("Sync")
    );
    running
        .borrow_mut()
        .remove(0)
        .send(Err("offline".into()))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(announces(cx, "Loading"), 0);

    cx.update(|_, cx| assert!(api.run(Some("Refresh"), cx)));
    cx.run_until_parked();
    advance(400, cx);
    running.borrow_mut().remove(0).send(Ok(())).unwrap();
    cx.run_until_parked();
    advance(700, cx);
    assert_eq!(announces(cx, "Loading"), 0);

    cx.update(|_, cx| assert!(api.run(Some("Refresh"), cx)));
    cx.run_until_parked();
    advance(500, cx);
    view.update(cx, |command, cx| {
        command.set_options(
            CommandOptions {
                pending_announcement: Some("Refreshing results".into()),
                ..command.options.clone()
            },
            cx,
        );
    });
    advance(500, cx);
    assert_eq!(announces(cx, "Refreshing results"), 1);
    assert_eq!(announces(cx, "Loading"), 0);
    running.borrow_mut().remove(0).send(Ok(())).unwrap();
    cx.run_until_parked();
    assert_eq!(announces(cx, "Refreshing results"), 0);
}
