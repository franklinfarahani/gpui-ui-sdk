use super::*;
use gpui::Task;
use gpui_ui_sdk::{
    agent::AgentCheckbox,
    page::{AgentActOptions, AgentComponent, create_agent, register_tools},
};

fn assert_more(components: &[AgentComponent], omitted: usize) {
    assert_eq!(components.len(), 101);
    let more = components.last().unwrap();
    assert_eq!(more.r#ref, "more");
    assert_eq!(more.component, "more");
    assert_eq!(more.more, omitted);
    assert_eq!(more.state["use"], "query");
    assert!(more.actions.is_empty());
}

#[gpui::test]
async fn page_agent_bounds_snapshot_and_query_but_keeps_open_and_direct_targets(
    app: &mut TestAppContext,
) {
    let cx = app.add_empty_window();
    let (agent, rows, _open, late_ref) = cx.update(|_, cx| {
        let agent = create_agent(Default::default(), cx);
        let rows = (1..=120)
            .map(|index| {
                cx.new(|cx| AgentCheckbox::new(format!("Row {index}"), Default::default(), cx))
            })
            .collect::<Vec<_>>();
        let open = cx.new(|_| ());
        let late_ref = agent.entity().update(cx, |agent, cx| {
            let mut late_ref = String::new();
            for row in &rows {
                late_ref = agent.track(row, Access::Interactive, cx);
            }
            agent.bind(
                &open,
                ("select", "Status"),
                Access::Interactive,
                |_| State {
                    properties: [("open".into(), json!(true))].into(),
                    ..Default::default()
                },
                |_, _, _, _| Ok(()),
                cx,
            );
            late_ref
        });
        (agent, rows, open, late_ref)
    });
    let tools = register_tools(&agent, |_| Task::ready(true));

    let (snapshot, json_snapshot) = cx.update(|window, cx| {
        (
            agent.snapshot(cx),
            tools(
                "snapshot",
                &json!({}),
                AgentActOptions::default(),
                window,
                cx,
            ),
        )
    });
    assert_more(&snapshot, 21);
    assert!(
        snapshot
            .iter()
            .any(|item| item.label == "Status" && item.state["open"] == true)
    );
    assert!(snapshot.iter().all(|item| item.r#ref != late_ref));
    let json_snapshot = json_snapshot.await;
    assert_eq!(json_snapshot.as_array().unwrap().len(), 101);
    assert!(
        json_snapshot
            .as_array()
            .unwrap()
            .iter()
            .any(|item| { item["label"] == "Status" && item["open"] == true })
    );
    assert_eq!(
        json_snapshot[100],
        json!({
            "ref": "more", "component": "more", "more": 21, "use": "query", "actions": []
        })
    );

    let (filtered, json_filtered) = cx.update(|window, cx| {
        (
            agent.query(
                Query {
                    text: "row".into(),
                    ..Default::default()
                },
                window,
                cx,
            ),
            tools(
                "query",
                &json!({"text":"row"}),
                AgentActOptions::default(),
                window,
                cx,
            ),
        )
    });
    let filtered = filtered.await.unwrap();
    assert_more(&filtered, 20);
    assert!(
        filtered[..100]
            .iter()
            .all(|row| row.label.starts_with("Row "))
    );
    let json_filtered = json_filtered.await;
    assert_eq!(json_filtered.as_array().unwrap().len(), filtered.len());
    for (row, json_row) in filtered.iter().zip(json_filtered.as_array().unwrap()) {
        assert_eq!(json_row["ref"], row.r#ref);
    }
    assert_eq!(json_filtered[100]["more"], 20);

    let (direct, json_direct) = cx.update(|window, cx| {
        (
            agent.query(
                Query {
                    within: Some(late_ref.clone()),
                    ..Default::default()
                },
                window,
                cx,
            ),
            tools(
                "query",
                &json!({"within":late_ref}),
                AgentActOptions::default(),
                window,
                cx,
            ),
        )
    });
    let direct = direct.await.unwrap();
    assert_eq!(direct.len(), 1);
    assert_eq!(direct[0].r#ref, late_ref);
    assert_eq!(direct[0].label, "Row 120");
    let json_direct = json_direct.await;
    assert_eq!(json_direct.as_array().unwrap().len(), 1);
    assert_eq!(json_direct[0]["ref"], late_ref);
    assert_eq!(json_direct[0]["label"], "Row 120");
    let history =
        cx.update(|_, cx| gpui_ui_sdk::page::create_history(&agent, Default::default(), cx));
    rows[119].update(cx, |row, cx| {
        assert!(row.set_checked(gpui_ui_sdk::forms::CheckedState::Checked, cx))
    });
    assert!(history.update(cx, |h, cx| h.seek(0, cx)).await.is_empty());
    rows[119].read_with(cx, |row, _| {
        assert_eq!(row.checked(), gpui_ui_sdk::forms::CheckedState::Unchecked)
    });
}
