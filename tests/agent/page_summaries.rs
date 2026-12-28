use super::Disclosure;
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, TestAppContext, Window, div,
};
use gpui_ui_sdk::{
    agent::{Access, AgentSwitch, Query},
    page::{AgentComponent, AgentStep, create_agent, register_tools},
};
use serde_json::{Value, json};

#[derive(Default)]
struct Mount(Option<Entity<AgentSwitch>>);

impl Render for Mount {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.0.clone())
    }
}

fn summary_matches(typed: &AgentComponent, json: &Value) {
    assert_eq!(typed.r#ref, json["ref"]);
    assert_eq!(typed.component, json["component"]);
    assert_eq!(typed.label, json["label"]);
    assert_eq!(typed.row.as_deref(), json["row"].as_str());
    assert_eq!(typed.off_page, json["offPage"].as_bool().unwrap_or(false));
    assert_eq!(typed.section, json["section"].as_str().unwrap_or(""));
    assert_eq!(json!(typed.actions), json["actions"]);
}

#[gpui::test]
async fn page_snapshot_and_query_keep_retired_switch_until_remounted(cx: &mut TestAppContext) {
    let (root, cx) = cx.add_window_view(|_, _| Mount::default());
    let (page, dispatch) = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        let dispatch = register_tools(&page, |_| gpui::Task::ready(true));
        (page, dispatch)
    });
    let mount = |cx: &mut gpui::App| {
        let switch = cx.new(|cx| AgentSwitch::new("Weekly digest", Default::default(), cx));
        let id = page.entity().update(cx, |agent, cx| {
            agent.track_in_row(&switch, Access::Interactive, "Team", cx)
        });
        root.update(cx, |root, cx| {
            root.0 = Some(switch);
            cx.notify();
        });
        id
    };
    let id = cx.update(|_, cx| mount(cx));
    cx.run_until_parked();
    cx.update(|_, cx| {
        page.act(
            &[AgentStep {
                r#ref: id.clone(),
                action: "setChecked".into(),
                args: vec![json!(true)],
            }],
            cx,
        )
        .unwrap();
    });
    root.update(cx, |root, cx| {
        root.0 = None;
        cx.notify();
    });
    cx.run_until_parked();
    for (off_page, checked) in [(true, true), (false, false)] {
        if !off_page {
            assert_eq!(cx.update(|_, cx| mount(cx)), id);
            cx.run_until_parked();
        }
        let (snapshot, snapshot_json, query, query_json) = cx.update(|window, cx| {
            (
                page.snapshot(cx),
                dispatch("snapshot", &json!({}), Default::default(), window, cx),
                page.query(
                    Query {
                        text: "Weekly digest".into(),
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
                dispatch(
                    "query",
                    &json!({"text":"Weekly digest"}),
                    Default::default(),
                    window,
                    cx,
                ),
            )
        });
        for (typed, json) in [
            (snapshot, snapshot_json.await),
            (query.await.unwrap(), query_json.await),
        ] {
            assert_eq!(typed.len(), 1, "{typed:?}");
            assert_eq!(json.as_array().unwrap().len(), 1, "{json}");
            let entry = &typed[0];
            summary_matches(entry, &json[0]);
            assert_eq!(entry.r#ref, id);
            assert_eq!(entry.row.as_deref(), Some("Team"));
            assert_eq!(entry.off_page, off_page);
            assert_eq!(json[0]["checked"], checked);
            assert_eq!(entry.state.get("checked"), Some(&json!(checked)));
            assert_eq!(entry.actions.is_empty(), off_page);
        }
    }
}

#[gpui::test]
async fn page_closed_query_samples_three_distinct_rows_and_reports_omissions(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    let (page, panel, _fields) = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        let panel = cx.new(|_| Disclosure::new("Team", false));
        let fields = (0..10)
            .map(|i| {
                cx.new(|cx| {
                    AgentSwitch::new(
                        if i % 2 == 0 { "View" } else { "Edit" },
                        Default::default(),
                        cx,
                    )
                })
            })
            .collect::<Vec<_>>();
        page.entity().update(cx, |agent, cx| {
            let parent = agent.track(&panel, Access::Interactive, cx);
            for (i, field) in fields.iter().enumerate() {
                let id =
                    agent.track_in_row(field, Access::Interactive, &format!("Row {}", i / 2), cx);
                agent
                    .place_behind(&id, &parent, json!(true), "Team", cx)
                    .unwrap();
            }
        });
        (page, panel, fields)
    });
    let (snapshot, query) = cx.update(|window, cx| {
        (
            page.snapshot(cx),
            page.query(
                Query {
                    closed: true,
                    ..Default::default()
                },
                window,
                cx,
            ),
        )
    });
    let closed = snapshot
        .iter()
        .find(|entry| entry.component == "closed")
        .expect("closed summary");
    assert_eq!(closed.r#ref, "closed");
    assert_eq!(closed.state.get("closed"), Some(&json!(["Team"])));
    assert!(
        closed.state["note"]
            .as_str()
            .unwrap()
            .contains("closed set to true")
    );
    assert!(closed.actions.is_empty());

    let query = query.await.unwrap();
    let (tool_snapshot, tool_rows) = page.entity().update(cx, |a, cx| {
        (
            a.call("snapshot", &json!({}), cx),
            a.call("query", &json!({"closed":true}), cx),
        )
    });
    assert_eq!(tool_snapshot[1]["closed"], closed.state["closed"]);
    assert_eq!(tool_snapshot[1]["note"], closed.state["note"]);
    assert_eq!(tool_rows.as_array().unwrap().len(), query.len());
    for (row, json) in query.iter().zip(tool_rows.as_array().unwrap()) {
        if row.r#ref == "more" {
            assert_eq!(
                *json,
                json!({"ref":"more","component":"more","more":2,"use":"query","actions":[]})
            );
        } else {
            summary_matches(row, json);
        }
    }
    let rows = query
        .iter()
        .filter(|entry| entry.off_page)
        .collect::<Vec<_>>();
    assert_eq!(
        rows.iter()
            .map(|r| r.row.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["Row 0", "Row 0", "Row 1", "Row 1", "Row 2", "Row 2"]
    );
    assert!(rows.iter().all(|row| row.section == "Team"));
    let more = query.last().unwrap();
    assert_eq!(more.r#ref, "more");
    assert_eq!(more.component, "more");
    assert_eq!(more.more, 2);
    cx.update(|_, cx| assert!(!panel.read(cx).is_open()));
}
