use super::*;
use crate::kernel::dev::{enabled, events::take};
use ::core::prelude::v1::test;
use serde_json::json;

#[gpui::test]
fn command_diagnostics_report_canceled_controlled_and_applied_writes(cx: &mut TestAppContext) {
    take("command");
    let controller = create_command_controller();
    let options = CommandOptions {
        controller: Some(controller.clone()),
        auto_highlight: Some(false),
        debug: true,
        on_query_change: Some(Rc::new(|query, details| {
            if query == "vetoed" {
                details.cancel();
            }
        })),
        ..Default::default()
    };
    let (view, cx) =
        cx.add_window_view(|window, cx| Command::new("Search", options.clone(), window, cx));

    cx.update(|_, cx| {
        assert!(!controller.set_query("vetoed", Default::default(), cx));
        assert!(controller.get_query(cx).is_empty());
        assert!(controller.set_query("initial", Default::default(), cx));
        assert!(!controller.set_query("initial", Default::default(), cx));
    });

    let options = CommandOptions {
        query: Some("initial".into()),
        on_query_change: None,
        ..options
    };
    view.update(cx, |command, cx| command.set_options(options.clone(), cx));
    cx.update(|_, cx| {
        assert!(controller.set_query("requested", Default::default(), cx));
        assert_eq!(controller.get_query(cx), "initial");
    });
    view.update(cx, |command, cx| {
        command.set_options(
            CommandOptions {
                query: Some("requested".into()),
                ..options
            },
            cx,
        );
    });
    cx.update(|_, cx| {
        assert_eq!(controller.get_query(cx), "requested");
        assert!(controller.set_pages(&["tools".into()], Default::default(), cx));
        assert_eq!(controller.get_pages(cx), ["tools"]);
        assert!(!controller.set_pages(&["tools".into()], Default::default(), cx));
        assert!(controller.set_value(Some("inspect".into()), Default::default(), cx));
        assert!(!controller.set_value(Some("inspect".into()), Default::default(), cx));
    });

    let events = take("command");
    if !enabled() {
        assert!(events.is_empty());
        return;
    }
    let changes = events
        .iter()
        .filter(|event| event["type"] == "change")
        .collect::<Vec<_>>();
    assert_eq!(changes.len(), 5, "{events:?}");
    let id = changes[0]["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .unwrap();
    for (event, (key, value, canceled, controlled)) in changes.into_iter().zip([
        ("query", json!("vetoed"), true, false),
        ("query", json!("initial"), false, false),
        ("query", json!("requested"), false, true),
        ("pages", json!(["tools"]), false, false),
        ("value", json!("inspect"), false, false),
    ]) {
        assert_eq!(
            *event,
            json!({
                "type": "change", "component": "command", "id": id, "key": key,
                "value": value, "reason": "imperative", "source": "programmatic",
                "canceled": canceled, "controlled": controlled
            })
        );
    }
}
