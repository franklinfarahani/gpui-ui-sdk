use super::*;
use agent::{Access, State};
use gpui::TestAppContext;
use serde_json::json;

fn field(agent: &PageAgent, label: &str, access: Access, cx: &mut App) -> Entity<Value> {
    let view = cx.new(|_| json!("Paris"));
    agent.0.update(cx, |registry, cx| {
        registry.bind(
            &view,
            ("input", label),
            access,
            |value| State::writable(value.clone()),
            |value, _, args, cx| {
                if args[0] == "invalid" {
                    return Err("Invalid value".into());
                }
                *value = args[0].clone();
                cx.notify();
                Ok(())
            },
            cx,
        )
    });
    view
}
fn set(target: &str, value: &str) -> AgentStep {
    AgentStep {
        r#ref: target.into(),
        action: "setValue".into(),
        args: vec![json!(value)],
    }
}

#[gpui::test]
fn staging_skips_rejections_and_restores_each_success_once(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let agent = create_agent(cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let other = field(&agent, "Other", Access::Interactive, cx);
        let changes = [
            ("City", "Rome"),
            ("Not here", "Paris"),
            ("Other", "invalid"),
        ]
        .map(|(target, value)| StagedChange {
            r#ref: target.into(),
            key: None,
            value: json!(value),
        });
        let mut staged = stage_changes(&agent, &changes, cx);
        assert_eq!(staged.applied.len(), 1);
        assert_eq!(city.read(cx), "Rome");
        assert_eq!(other.read(cx), "Paris");
        assert!(staged.revert(cx).is_empty());
        assert_eq!(city.read(cx), "Paris");
        agent.act(&[set("City", "Oslo")], cx).unwrap();
        assert!(staged.revert(cx).is_empty());
        assert_eq!(city.read(cx), "Oslo");
    });
}

#[gpui::test]
fn agency_requires_fresh_approval_and_tracks_only_mounted_refs(cx: &mut TestAppContext) {
    let (agent, id) = cx.update(|cx| {
        let agent = create_agent(cx);
        let city = field(&agent, "City", Access::Confirm("Replace city?".into()), cx);
        let id = agent.snapshot(cx)[0].r#ref.clone();
        assert_eq!(element_of(&agent, &id, cx), Some(city.entity_id()));
        assert!(agent.act(&[set("City", "Rome")], cx).is_err());
        let execute = register_tools(&agent, |action| {
            action.confirm.as_deref() == Some("Replace city?") && action.args == [json!("Rome")]
        });
        assert_eq!(AGENT_TOOLS.as_array().unwrap().len(), 3);
        execute(
            "act",
            &json!({"steps":[set("City","Rome"),set("City","Oslo")]}),
            cx,
        );
        assert_eq!(city.read(cx), "Rome");
        (agent, id)
    });
    cx.update(|cx| assert_eq!(element_of(&agent, &id, cx), None));
}

#[gpui::test]
fn history_seeks_without_recording_itself_and_truncates_the_future(cx: &mut TestAppContext) {
    let (agent, city, history) = cx.update(|cx| {
        let agent = create_agent(cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let history = create_history(
            &agent,
            HistoryOptions {
                coalesce: false,
                ..Default::default()
            },
            cx,
        );
        agent
            .act(&[set("City", "Rome"), set("City", "Oslo")], cx)
            .unwrap();
        (agent, city, history)
    });
    history.update(cx, |h, cx| {
        assert_eq!(h.entries().len(), 2);
        assert_eq!(describe_entry(&h.entries()[0]), "Agent set City to Rome");
        assert!(h.seek(1, cx).is_empty());
        assert_eq!(city.read(cx), "Rome");
    });
    cx.update(|cx| {
        agent.act(&[set("City", "Tokyo")], cx).unwrap();
    });
    history.update(cx, |h, cx| {
        assert_eq!(h.position(), 2);
        assert_eq!(h.entries()[1].value, "Tokyo");
        assert!(h.undo_source(ChangeSource::Agent, cx).is_empty());
        assert_eq!(city.read(cx), "Paris");
        assert!(h.entries().iter().all(|e| e.reverted));
        h.clear(cx);
        h.destroy();
    });
    cx.update(|cx| {
        agent.act(&[set("City", "Lyon")], cx).unwrap();
    });
    history.update(cx, |h, _| assert!(h.entries().is_empty()));
}

#[gpui::test]
fn history_reports_a_controlled_owner_that_ignores_restoration(cx: &mut TestAppContext) {
    let (view, history) = cx.update(|cx| {
        let agent = create_agent(cx);
        let view = cx.new(|_| json!("Paris"));
        agent.0.update(cx, |registry, cx| {
            registry.bind(
                &view,
                ("input", "City"),
                Access::Interactive,
                |v| State::writable(v.clone()),
                |value, _, args, cx| {
                    if args[0] != "Paris" {
                        *value = args[0].clone();
                        cx.notify();
                    }
                    Ok(())
                },
                cx,
            )
        });
        let history = create_history(&agent, Default::default(), cx);
        agent.act(&[set("City", "Rome")], cx).unwrap();
        (view, history)
    });
    history.update(cx, |h, cx| {
        assert_eq!(h.entries().len(), 1);
        let failures = h.undo_source(ChangeSource::Agent, cx);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].value, "Paris");
        assert_eq!(view.read(cx), "Rome");
        assert!(!h.entries()[0].reverted);
        assert_eq!(h.seek(0, cx).len(), 1);
        assert_eq!(h.position(), 1);
    });
}

#[gpui::test]
fn history_restore_is_programmatic_and_does_not_feed_other_histories(cx: &mut TestAppContext) {
    let sources = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (city, first, second, _subscription) = cx.update(|cx| {
        let agent = create_agent(cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let first = create_history(
            &agent,
            HistoryOptions {
                coalesce: false,
                ..Default::default()
            },
            cx,
        );
        let second = create_history(&agent, Default::default(), cx);
        let changes = sources.clone();
        let sub = observe(
            &agent,
            Observation::Live,
            None,
            move |change, _| changes.borrow_mut().push(change.source),
            cx,
        );
        agent.act(&[set("City", "Rome")], cx).unwrap();
        (city, first, second, sub)
    });
    first.update(cx, |h, cx| {
        assert!(h.undo_source(ChangeSource::Agent, cx).is_empty())
    });
    cx.update(|cx| {
        assert_eq!(city.read(cx), "Paris");
        assert_eq!(second.read(cx).entries().len(), 1);
        assert_eq!(
            *sources.borrow(),
            [ChangeSource::Agent, ChangeSource::Programmatic]
        );
    });
}

#[test]
fn tool_descriptions_explain_actions_approval_and_a_guarded_save() {
    let tools = AGENT_TOOLS.as_array().unwrap();
    assert!(
        tools
            .iter()
            .map(|t| t["description"].as_str().unwrap().chars().count())
            .sum::<usize>()
            <= 2500
    );
    let act = tools.iter().find(|t| t["name"] == "act").unwrap()["description"]
        .as_str()
        .unwrap();
    for phrase in [
        "setValue with a value or an item's label",
        "tabs)",
        "setChecked with true or false",
        "press with a button's or menu item's text",
        "expect with the value, checked state or row text",
        r#"{ "ref": "Jane Doe", "action": "expect", "args": ["Admin"] }"#,
        "an expect before the save guards it, with no call of its own",
        "Billing > Auto renew",
        r#""Needs a person" means the person must do or approve it"#,
    ] {
        assert!(act.contains(phrase), "{phrase}");
    }
    let example: Value = serde_json::from_str(act.split_once("Example: ").unwrap().1).unwrap();
    let steps = example["steps"].as_array().unwrap();
    assert_eq!(
        steps[0],
        json!({"ref":"Display name","action":"setValue","args":["Acme"]})
    );
    assert!(steps.contains(&json!({"ref":"dialog","action":"press","args":["Delete"]})));
    assert_eq!(
        steps.last().unwrap(),
        &json!({"ref":"Save","action":"press"})
    );
}
