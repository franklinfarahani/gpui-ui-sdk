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
fn page_agent_preflight_cancellation_skips_dispatch_and_leaves_no_observation(
    cx: &mut TestAppContext,
) {
    let (agent, city, seen, subscription) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let subscription = agent.subscribe(
            {
                let seen = seen.clone();
                move |change, _| seen.borrow_mut().push(change.clone())
            },
            cx,
        );
        let (cancel, signal) = oneshot::channel();
        cancel.send(()).unwrap();
        let error = agent
            .act_with_options(
                &[set("City", "Rome")],
                AgentActOptions {
                    signal: Some(signal),
                },
                cx,
            )
            .unwrap_err();
        assert_eq!(error.step, 0);
        assert_eq!(error.message, "setValue on City was cancelled.");
        assert_eq!(city.read(cx), "Paris");
        assert_eq!(agent.tools(), &*AGENT_TOOLS);
        (agent, city, seen, subscription)
    });
    assert!(seen.borrow().is_empty());
    cx.update(|cx| {
        agent.act(&[set("City", "Oslo")], cx).unwrap();
    });
    assert_eq!(seen.borrow().len(), 1);
    assert_eq!(seen.borrow()[0].value, "Oslo");
    assert_eq!(seen.borrow()[0].previous, "Paris");
    drop(subscription);
    cx.update(|cx| {
        agent.act(&[set("City", "Rome")], cx).unwrap();
        assert_eq!(city.read(cx), "Rome");
    });
    assert_eq!(seen.borrow().len(), 1);
}

#[gpui::test]
async fn page_agent_cancels_queued_action_without_waiting_for_prior_approval(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    let (approval, decision) = oneshot::channel();
    let (cancel, signal) = oneshot::channel();
    let (agent, city, first, queued) = cx.update(|window, cx| {
        let agent = create_agent(Default::default(), cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let decision = std::cell::RefCell::new(Some(decision));
        let first = agent.entity().update(cx, |agent, cx| {
            agent.call_in_with_approval(
                "act",
                &json!({"steps": [set("City", "Oslo")]}),
                std::time::Duration::from_secs(30),
                move |_, _| {
                    let answer = decision.take().unwrap();
                    async move { answer.await.unwrap_or(false) }
                },
                window,
                cx,
            )
        });
        let queued = agent.act_in(
            &[set("City", "Rome")],
            AgentActOptions {
                signal: Some(signal),
            },
            window,
            cx,
        );
        (agent, city, first, queued)
    });
    cx.run_until_parked();
    cancel.send(()).unwrap();
    let aborted = queued.await;
    assert_eq!(aborted["ok"], false);
    assert_eq!(
        aborted["error"]["message"],
        "setValue on City was cancelled."
    );
    assert_eq!(aborted["steps"], json!([]));
    assert_eq!(aborted["appeared"], json!([]));
    assert_eq!(aborted["values"], json!({}));
    cx.update(|_, cx| assert_eq!(city.read(cx), "Paris"));
    approval.send(true).unwrap();
    assert_eq!(first.await["ok"], true);
    cx.update(|_, cx| {
        assert_eq!(city.read(cx), "Oslo");
        agent.act(&[set("City", "Berlin")], cx).unwrap();
        assert_eq!(city.read(cx), "Berlin");
    });
}

#[gpui::test]
async fn active_agent_cancellation_reports_completed_steps_and_current_values(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    let (cancel, signal) = oneshot::channel();
    let (_agent, city, key, task) = cx.update(|window, cx| {
        let agent = create_agent(Default::default(), cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let key = format!("{} City", agent.snapshot(cx)[0].r#ref);
        let task = agent.entity().update(cx, |agent, cx| {
            agent.call_in_with_signal(
                "act",
                &json!({"steps": [set("City", "Oslo"), set("City", "Rome"), set("City", "Berlin")]}),
                (std::time::Duration::from_secs(30), Some(signal)),
                |_, request| async move {
                    if request.args == [json!("Oslo")] {
                        return Ok(());
                    }
                    std::future::pending().await
                },
                window,
                cx,
            )
        });
        (agent, city, key, task)
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(city.read(cx), "Oslo");
        city.update(cx, |value, cx| {
            *value = json!("Lisbon");
            cx.notify();
        });
    });
    cancel.send(()).unwrap();
    let result = task.await;
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["step"], 1);
    assert_eq!(result["steps"].as_array().unwrap().len(), 1);
    assert_eq!(result["values"][key], "Lisbon");
    cx.update(|_, cx| assert_eq!(city.read(cx), "Lisbon"));
}

#[gpui::test]
async fn staging_skips_rejections_and_restores_each_success_once(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let (agent, city, other, private, staged) = cx.update(|window, cx| {
        let agent = create_agent(Default::default(), cx);
        let city = field(&agent, "City", Access::Interactive, cx);
        let other = field(&agent, "Other", Access::Interactive, cx);
        let private = field(&agent, "Address", Access::Secret, cx);
        let changes = [
            ("Address", "Secret street"),
            ("City", "Rome"),
            ("Not here", "Paris"),
            ("Other", "invalid"),
        ]
        .map(|(target, value)| StagedChange {
            r#ref: target.into(),
            key: None,
            value: json!(value),
        });
        let staged = stage_changes(&agent, &changes, window, cx);
        (agent, city, other, private, staged)
    });
    let mut staged = staged.await;
    assert_eq!(staged.applied.len(), 1);
    cx.update(|_, cx| {
        assert_eq!(private.read(cx), "Paris");
        assert_eq!(city.read(cx), "Rome");
        assert_eq!(other.read(cx), "Paris");
    });
    assert!(
        cx.update(|window, cx| staged.revert(window, cx))
            .await
            .is_empty()
    );
    cx.update(|_, cx| {
        assert_eq!(city.read(cx), "Paris");
        agent.act(&[set("City", "Oslo")], cx).unwrap();
    });
    assert!(
        cx.update(|window, cx| staged.revert(window, cx))
            .await
            .is_empty()
    );
    cx.update(|_, cx| assert_eq!(city.read(cx), "Oslo"));
}

#[gpui::test]
async fn agency_requires_fresh_approval_and_tracks_only_mounted_refs(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let (agent, id, city, snapshot, queried, action) = cx.update(|window, cx| {
        let agent = create_agent(Default::default(), cx);
        let city = field(&agent, "City", Access::Confirm("Replace city?".into()), cx);
        let id = agent.snapshot(cx)[0].r#ref.clone();
        assert_eq!(element_of(&agent, &id, cx), Some(city.entity_id()));
        assert!(agent.act(&[set("City", "Rome")], cx).is_err());
        let execute = register_tools(&agent, |action| {
            gpui::Task::ready(
                action.confirm.as_deref() == Some("Replace city?")
                    && action.args == [json!("Rome")],
            )
        });
        let names: Vec<_> = AGENT_TOOLS
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert_eq!(names, ["act", "query", "snapshot"]);
        let snapshot = execute("snapshot", &json!({}), Default::default(), window, cx);
        let queried = execute(
            "query",
            &json!({"text": "City"}),
            Default::default(),
            window,
            cx,
        );
        let action = execute(
            "act",
            &json!({"steps":[set("City","Rome"),set("City","Oslo")]}),
            Default::default(),
            window,
            cx,
        );
        (agent, id, city, snapshot, queried, action)
    });
    for result in [snapshot.await, queried.await] {
        assert!(
            result
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["ref"] == id && item["label"] == "City")
        );
    }
    let result = action.await;
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["step"], 1);
    assert_eq!(result["steps"].as_array().unwrap().len(), 1);
    cx.update(|_, cx| assert_eq!(city.read(cx), "Rome"));
    drop(city);
    cx.update(|_, cx| assert_eq!(element_of(&agent, &id, cx), None));
}

#[gpui::test]
async fn history_seeks_without_recording_itself_and_truncates_the_future(cx: &mut TestAppContext) {
    let (agent, city, history) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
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
    history.update(cx, |h, _| {
        assert_eq!(h.entries().len(), 2);
        assert_eq!(describe_entry(&h.entries()[0]), "Agent set City to Rome");
    });
    assert!(history.update(cx, |h, cx| h.seek(1, cx)).await.is_empty());
    history.update(cx, |_, cx| {
        assert_eq!(city.read(cx), "Rome");
    });
    cx.update(|cx| {
        agent.act(&[set("City", "Tokyo")], cx).unwrap();
    });
    history.update(cx, |h, _| {
        assert_eq!(h.position(), 2);
        assert_eq!(h.entries()[1].value, "Tokyo");
    });
    assert!(
        history
            .update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx))
            .await
            .is_empty()
    );
    history.update(cx, |h, cx| {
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
async fn history_reports_a_controlled_owner_that_ignores_restoration(cx: &mut TestAppContext) {
    let (view, history) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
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
    history.update(cx, |h, _| {
        assert_eq!(h.entries().len(), 1);
    });
    let failures = history.update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx));
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    let failures = failures.await;
    history.update(cx, |h, cx| {
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].value, "Paris");
        assert_eq!(view.read(cx), "Rome");
        assert!(!h.entries()[0].reverted);
    });
    let seek = history.update(cx, |h, cx| h.seek(0, cx));
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    assert_eq!(seek.await.len(), 1);
    history.update(cx, |h, _| {
        assert_eq!(h.position(), 1);
    });
}

#[gpui::test]
async fn history_restore_is_programmatic_and_does_not_feed_other_histories(
    cx: &mut TestAppContext,
) {
    let sources = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (city, first, second, _subscription) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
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
    assert!(
        first
            .update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx))
            .await
            .is_empty()
    );
    cx.update(|cx| {
        assert_eq!(city.read(cx), "Paris");
        assert_eq!(second.read(cx).entries().len(), 1);
        assert_eq!(
            *sources.borrow(),
            [ChangeSource::Agent, ChangeSource::Programmatic]
        );
    });
}

#[gpui::test]
async fn history_restores_exact_decimals_and_preserves_the_cursor_on_rejection(
    cx: &mut TestAppContext,
) {
    let refuse = std::rc::Rc::new(std::cell::Cell::new(false));
    let (history, count) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
        let count = cx.new(|_| json!(0.121));
        agent.0.update(cx, |registry, cx| {
            let refuse = refuse.clone();
            registry.bind(
                &count,
                ("number-input", "Precision"),
                Access::Interactive,
                |value| State::writable(value.clone()),
                move |value, _, args, cx| {
                    if refuse.get() {
                        return Err("Change refused".into());
                    }
                    *value = args[0].clone();
                    cx.notify();
                    Ok(())
                },
                cx,
            );
        });
        let history = create_history(&agent, Default::default(), cx);
        agent
            .act(
                &[AgentStep {
                    r#ref: "Precision".into(),
                    action: "setValue".into(),
                    args: vec![json!(0.124)],
                }],
                cx,
            )
            .unwrap();
        (history, count)
    });
    history.update(cx, |_, cx| {
        assert_eq!(count.read(cx), &json!(0.124));
        refuse.set(true);
    });
    assert_eq!(
        history
            .update(cx, |history, cx| history.seek(0, cx))
            .await
            .len(),
        1
    );
    history.update(cx, |history, _| {
        assert_eq!(history.position(), 1);
    });
    assert_eq!(
        history
            .update(cx, |history, cx| history
                .undo_source(ChangeSource::Agent, cx))
            .await
            .len(),
        1
    );
    history.update(cx, |history, cx| {
        assert!(!history.entries()[0].reverted);
        assert_eq!(count.read(cx), &json!(0.124));
        refuse.set(false);
    });
    assert!(
        history
            .update(cx, |history, cx| history.seek(0, cx))
            .await
            .is_empty()
    );
    history.update(cx, |history, cx| {
        assert_eq!(history.position(), 0);
        assert_eq!(count.read(cx), &json!(0.121));
    });
    assert!(
        history
            .update(cx, |history, cx| history.seek(1, cx))
            .await
            .is_empty()
    );
    assert!(
        history
            .update(cx, |history, cx| history
                .undo_source(ChangeSource::Agent, cx))
            .await
            .is_empty()
    );
    history.update(cx, |history, cx| {
        assert!(history.entries()[0].reverted);
        assert_eq!(count.read(cx), &json!(0.121));
    });
}

#[gpui::test]
async fn history_restore_setter_receives_the_callers_source(cx: &mut TestAppContext) {
    use crate::kernel::{Cause, ChangeReason, with_source};
    use std::{cell::RefCell, rc::Rc};

    let sources = Rc::new(RefCell::new(Vec::new()));
    let (history, count) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
        let count = cx.new(|_| json!(1));
        agent.0.update(cx, |registry, cx| {
            let sources = sources.clone();
            registry.bind(
                &count,
                ("number-input", "Count"),
                Access::Interactive,
                |value| State::writable(value.clone()),
                move |value, _, args, cx| {
                    sources
                        .borrow_mut()
                        .push(ChangeReason::Imperative.source(None, Cause::current()));
                    *value = args[0].clone();
                    cx.notify();
                    Ok(())
                },
                cx,
            );
        });
        let history = create_history(&agent, Default::default(), cx);
        agent
            .act(
                &[AgentStep {
                    r#ref: "Count".into(),
                    action: "setValue".into(),
                    args: vec![json!(5)],
                }],
                cx,
            )
            .unwrap();
        (history, count)
    });
    history.update(cx, |_, _| {
        sources.borrow_mut().clear();
    });
    assert!(
        history
            .update(cx, |history, cx| with_source(ChangeSource::Mouse, || {
                history.seek(0, cx)
            }))
            .await
            .is_empty()
    );
    history.update(cx, |history, cx| {
        assert_eq!(*sources.borrow(), [ChangeSource::Mouse]);
        assert_eq!(count.read(cx), &json!(1));
        assert_eq!(history.entries().len(), 1);
    });
}

#[gpui::test]
async fn history_seek_replaces_an_uncommitted_edit_and_keeps_forward_entries(
    cx: &mut TestAppContext,
) {
    let (history, count) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
        let count = cx.new(|_| (1, false));
        agent.0.update(cx, |registry, cx| {
            registry.bind(
                &count,
                ("number-input", "Seats"),
                Access::Interactive,
                |&(count, editing)| State {
                    editing,
                    ..State::writable(count)
                },
                |count, _, args, cx| {
                    *count = (args[0].as_i64().ok_or("Expected a whole number")?, false);
                    cx.notify();
                    Ok(())
                },
                cx,
            )
        });
        let history = create_history(&agent, Default::default(), cx);
        for value in [5, 7] {
            agent
                .act(
                    &[AgentStep {
                        r#ref: "Seats".into(),
                        action: "setValue".into(),
                        args: vec![json!(value)],
                    }],
                    cx,
                )
                .unwrap();
        }
        (history, count)
    });
    count.update(cx, |count, cx| {
        *count = (9, true);
        cx.notify();
    });
    cx.run_until_parked();
    history.update(cx, |history, cx| {
        assert_eq!(count.read(cx), &(9, true));
        assert_eq!(history.position(), 2);
    });
    assert!(
        history
            .update(cx, |history, cx| history.seek(1, cx))
            .await
            .is_empty()
    );
    history.update(cx, |history, cx| {
        assert_eq!(count.read(cx), &(5, false));
        assert_eq!(history.position(), 1);
        assert_eq!(history.entries().len(), 2);
        assert_eq!(history.entries()[1].value, json!(7));
    });
}

struct HistoryTabs(crate::tabs::TabsController);

impl gpui::Render for HistoryTabs {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use crate::tabs::{Tabs, TabsList, TabsOptions, TabsTab, TabsTabProps};
        use gpui::ParentElement as _;

        Tabs::with_options(TabsOptions {
            controller: Some(self.0.clone()),
            default_value: Some(Some("general".into())),
            ..Default::default()
        })
        .child(
            TabsList::with_props(()).children(["general", "notifications"].map(|key| {
                TabsTab::with_props(TabsTabProps {
                    value: key.into(),
                    ..Default::default()
                })
                .child(key)
            })),
        )
    }
}

#[gpui::test]
async fn history_seeks_and_undoes_a_tab_child_before_closing_the_tab(cx: &mut TestAppContext) {
    use crate::tabs::{TabsBinding, create_tabs_controller};

    let tabs = create_tabs_controller();
    let (_, cx) = cx.add_window_view(|_, _| HistoryTabs(tabs.clone()));
    crate::testing::settle(cx);
    let (agent, history, _settings, digest) = cx.update(|window, cx| {
        let agent = create_agent(Default::default(), cx);
        let settings = cx.new(|cx| TabsBinding::new("Settings", &tabs, window, cx));
        let digest = cx.new(|_| true);
        agent.0.update(cx, |registry, cx| {
            let parent = registry.track(&settings, Access::Interactive, cx);
            let active_tab = tabs.clone();
            let child = registry.bind(
                &digest,
                ("checkbox", "Weekly digest"),
                Access::Interactive,
                |checked| State {
                    value: json!(*checked),
                    actions: vec!["setChecked"],
                    properties: [("checked".into(), json!(*checked))].into(),
                    ..Default::default()
                },
                move |checked, _, args, cx| {
                    if active_tab.get_value().as_deref() != Some("notifications") {
                        return Err("The checkbox's panel is closed".into());
                    }
                    *checked = args[0].as_bool().ok_or("Expected a boolean")?;
                    cx.notify();
                    Ok(())
                },
                cx,
            );
            registry
                .place_behind(&child, &parent, json!("notifications"), "Notifications", cx)
                .unwrap();
        });
        let history = create_history(&agent, Default::default(), cx);
        (agent, history, settings, digest)
    });
    agent.0.update(cx, |registry, cx| {
        registry
            .act(
                &[AgentStep {
                    r#ref: "Weekly digest".into(),
                    action: "setChecked".into(),
                    args: vec![json!(false)],
                }],
                cx,
            )
            .unwrap();
        assert!(!*digest.read(cx));
        assert_eq!(tabs.get_value().as_deref(), Some("notifications"));
    });
    history.update(cx, |history, _| {
        assert_eq!(
            history
                .entries()
                .iter()
                .map(|e| (e.key.as_str(), e.previous.clone(), e.value.clone()))
                .collect::<Vec<_>>(),
            [
                ("value", json!("general"), json!("notifications")),
                ("checked", json!(true), json!(false))
            ]
        );
    });
    assert!(
        history
            .update(cx, |history, cx| history.seek(0, cx))
            .await
            .is_empty()
    );
    history.update(cx, |_, cx| {
        assert!(*digest.read(cx));
        assert_eq!(tabs.get_value().as_deref(), Some("general"));
    });
    assert!(
        history
            .update(cx, |history, cx| history.seek(history.entries().len(), cx))
            .await
            .is_empty()
    );
    history.update(cx, |_, cx| {
        assert!(!*digest.read(cx));
        assert_eq!(tabs.get_value().as_deref(), Some("notifications"));
    });
    assert!(
        history
            .update(cx, |history, cx| history.seek(0, cx))
            .await
            .is_empty()
    );
    let forward = history.update(cx, |history, cx| history.seek(history.entries().len(), cx));
    cx.run_until_parked();
    let failures = forward.await;
    assert!(failures.is_empty(), "{failures:?}");
    history.update(cx, |_, cx| {
        assert!(!*digest.read(cx));
        assert_eq!(tabs.get_value().as_deref(), Some("notifications"));
    });
    assert!(
        history
            .update(cx, |history, cx| history
                .undo_source(ChangeSource::Agent, cx))
            .await
            .is_empty()
    );
    history.update(cx, |_, cx| {
        assert!(*digest.read(cx));
        assert_eq!(tabs.get_value().as_deref(), Some("general"));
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

#[gpui::test]
async fn pending_history_preserves_newer_drafts_and_unrelated_edits(cx: &mut TestAppContext) {
    use std::cell::RefCell;
    use std::rc::Rc;
    for undo in [false, true] {
        for coalesce in [false, true] {
            for edit in [None, Some(0), Some(1)] {
                let (send, receive) = futures_channel::oneshot::channel::<bool>();
                let pending = Rc::new(RefCell::new(Some(receive)));
                let waiting = pending.clone();
                let (history, fields, agent) = cx.update(|cx| {
                    let app = cx.to_async();
                    let agent = create_agent(
                        AgentOptions {
                            allow: Some(Rc::new(move |action| {
                                if action.args != [json!(1)] {
                                    return gpui::Task::ready(true);
                                }
                                assert_eq!(action.label, "First");
                                let wait = waiting.take().unwrap();
                                app.spawn(async move |_| wait.await.unwrap())
                            })),
                            ..Default::default()
                        },
                        cx,
                    );
                    let fields = ["First", "Second"].map(|label| {
                        let field = cx.new(|_| (1, false));
                        agent.0.update(cx, |a, cx| {
                            a.bind(
                                &field,
                                ("number-input", label),
                                Access::Interactive,
                                |&(value, editing)| State {
                                    editing,
                                    ..State::writable(value)
                                },
                                |value, _, args, cx| {
                                    *value = (args[0].as_i64().unwrap(), false);
                                    cx.notify();
                                    Ok(())
                                },
                                cx,
                            );
                        });
                        field
                    });
                    let history = create_history(
                        &agent,
                        HistoryOptions {
                            coalesce,
                            ..Default::default()
                        },
                        cx,
                    );
                    agent
                        .act(
                            &[AgentStep {
                                r#ref: "First".into(),
                                action: "setValue".into(),
                                args: vec![json!(2)],
                            }],
                            cx,
                        )
                        .unwrap();
                    (history, fields, agent)
                });
                let task = history.update(cx, |h, cx| {
                    if undo {
                        h.undo_source(ChangeSource::Agent, cx)
                    } else {
                        h.seek(0, cx)
                    }
                });
                cx.run_until_parked();
                assert!(pending.borrow().is_none());
                if let Some(i) = edit {
                    fields[i].update(cx, |v, cx| {
                        *v = (3, coalesce);
                        cx.notify();
                    });
                    cx.run_until_parked();
                }
                send.send(true).unwrap();
                cx.run_until_parked();
                let failures = task.await;
                assert_eq!(failures.len(), usize::from(edit == Some(0)));
                history.update(cx, |h, cx| {
                    assert_eq!(fields[0].read(cx).0, if edit == Some(0) { 3 } else { 1 });
                    assert_eq!(fields[1].read(cx).0, if edit == Some(1) { 3 } else { 1 });
                    if !coalesce && edit.is_some() {
                        assert_eq!(h.entries().last().unwrap().value, 3);
                    } else {
                        assert_eq!(h.entries().len(), 1);
                    }
                    if undo {
                        assert_eq!(h.entries()[0].reverted, edit != Some(0));
                    } else if edit != Some(1) && (coalesce || edit.is_none()) {
                        assert_eq!(h.position(), usize::from(edit == Some(0)));
                    }
                });
                cx.update(|cx| {
                    agent
                        .act(
                            &[AgentStep {
                                r#ref: "First".into(),
                                action: "setValue".into(),
                                args: vec![json!(4)],
                            }],
                            cx,
                        )
                        .unwrap();
                    assert_eq!(fields[0].read(cx).0, 4);
                });
            }
        }
    }
}

#[gpui::test]
async fn keyboard_edit_back_to_original_value_still_supersedes_a_pending_restore(
    cx: &mut TestAppContext,
) {
    use crate::{
        agent::{Control, RequestedChange},
        kernel::ChangeReason,
    };
    struct Counter(i32);
    impl gpui::EventEmitter<RequestedChange> for Counter {}
    impl Counter {
        fn set(&mut self, next: i32, input: ChangeSource, cx: &mut gpui::Context<Self>) {
            let previous = std::mem::replace(&mut self.0, next);
            cx.emit(RequestedChange {
                mode: None,
                key: "value",
                previous: json!(previous),
                value: json!(next),
                reason: ChangeReason::StepKey,
                input,
                thumb: None,
            });
            cx.notify();
        }
    }
    impl Control for Counter {
        fn name(&self) -> (&str, &str) {
            ("number-input", "Count")
        }
        fn inspect(&self) -> State {
            State::writable(self.0)
        }
        fn apply(
            &mut self,
            _: &str,
            args: &[Value],
            cx: &mut gpui::Context<Self>,
        ) -> Result<(), String> {
            self.set(
                serde_json::from_value(args[0].clone()).unwrap(),
                ChangeSource::Agent,
                cx,
            );
            Ok(())
        }
        fn observe_requests(
            view: &Entity<Self>,
            mut notify: impl FnMut(RequestedChange, &mut App) + 'static,
            cx: &mut App,
        ) -> Option<gpui::Subscription> {
            Some(cx.subscribe(view, move |_, event: &RequestedChange, cx| {
                notify(event.clone(), cx)
            }))
        }
    }
    let counter = cx.new(|_| Counter(1));
    let (send, receive) = futures_channel::oneshot::channel();
    let (history, agent) = cx.update(|cx| {
        let app = cx.to_async();
        let wait = std::cell::RefCell::new(Some(receive));
        let agent = create_agent(
            AgentOptions {
                allow: Some(std::rc::Rc::new(move |step| {
                    if step.args != [json!(1)] {
                        return gpui::Task::ready(true);
                    }
                    let wait = wait.take().unwrap();
                    app.spawn(async move |_| wait.await.unwrap())
                })),
                ..Default::default()
            },
            cx,
        );
        agent
            .0
            .update(cx, |a, cx| a.track(&counter, Access::Interactive, cx));
        let history = create_history(
            &agent,
            HistoryOptions {
                coalesce: false,
                ..Default::default()
            },
            cx,
        );
        agent
            .act(
                &[AgentStep {
                    r#ref: "Count".into(),
                    action: "setValue".into(),
                    args: vec![json!(2)],
                }],
                cx,
            )
            .unwrap();
        (history, agent)
    });
    let task = history.update(cx, |history, cx| history.seek(0, cx));
    cx.run_until_parked();
    counter.update(cx, |field, cx| {
        field.set(3, ChangeSource::Keyboard, cx);
        field.set(2, ChangeSource::Keyboard, cx);
    });
    cx.run_until_parked();
    send.send(true).unwrap();
    cx.run_until_parked();
    assert_eq!(task.await.len(), 1);
    history.update(cx, |history, cx| {
        // The first edit from position zero replaces the abandoned future.
        assert_eq!(history.position(), 2);
        assert_eq!(history.entries().len(), 2);
        assert_eq!(history.entries()[0].source, ChangeSource::Keyboard);
        assert_eq!(history.entries()[0].value, 3);
        assert_eq!(history.entries()[1].value, 2);
        assert_eq!(agent.snapshot(cx)[0].state["value"], 2);
    });
}

#[gpui::test]
async fn creation_policy_runs_before_tool_approval_and_cannot_be_skipped_via_entity(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    let input = |value: &str| json!({"steps":[set("City",value)]});
    let (page, city, id, seen, dispatch) = cx.update(|_, cx| {
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = seen.clone();
        let page = create_agent(
            AgentOptions {
                allow: Some(std::rc::Rc::new(move |step| {
                    log.borrow_mut().push(("page", step.clone()));
                    gpui::Task::ready(step.args != [json!("Rome")])
                })),
                ..Default::default()
            },
            cx,
        );
        let city = field(&page, "City", Access::Confirm("Change city?".into()), cx);
        let id = page.snapshot(cx)[0].r#ref.clone();
        let log = seen.clone();
        let dispatch = register_tools(&page, move |step| {
            log.borrow_mut().push(("host", step.clone()));
            gpui::Task::ready(step.args != [json!("Lima")])
        });
        (page, city, id, seen, dispatch)
    });
    let refused = cx
        .update(|window, cx| dispatch("act", &input("Rome"), Default::default(), window, cx))
        .await;
    assert_eq!(refused["ok"], false);
    assert_eq!(
        refused["error"]["message"],
        r#"The person said no to "Change city?"."#
    );
    let blocked = cx
        .update(|window, cx| dispatch("act", &input("Lima"), Default::default(), window, cx))
        .await;
    assert_eq!(blocked["ok"], false);
    assert_eq!(
        blocked["error"]["message"],
        format!("The app refused setValue on {id}.")
    );
    cx.update(|_, cx| assert_eq!(city.read(cx), "Paris"));
    assert_eq!(
        cx.update(|window, cx| dispatch("act", &input("Oslo"), Default::default(), window, cx))
            .await["ok"],
        true
    );
    cx.update(|_, cx| {
        let calls = seen.borrow();
        assert_eq!(
            calls.iter().map(|(who, _)| *who).collect::<Vec<_>>(),
            ["page", "page", "host", "page", "host"]
        );
        assert_eq!(calls[1].1, calls[2].1);
        assert_eq!(calls[3].1, calls[4].1);
        assert_eq!(
            calls[3].1,
            AgentAction {
                r#ref: id,
                component: "input".into(),
                label: "City".into(),
                action: "setValue".into(),
                args: vec![json!("Oslo")],
                confirm: Some("Change city?".into())
            }
        );
        drop(calls);
        page.entity().update(cx, |agent, cx| {
            assert_eq!(
                agent.call_with("act", &input("Rome"), |_, _| true, cx)["ok"],
                false
            );
        });
        assert_eq!(city.read(cx), "Oslo");
        page.act(&[set("City", "Tokyo")], cx).unwrap();
        assert_eq!(city.read(cx), "Tokyo");
    });
}

#[gpui::test]
async fn creation_policy_waits_for_approval_then_cancels_or_times_out_without_writing(
    cx: &mut TestAppContext,
) {
    use std::time::Duration;
    assert_eq!(AgentOptions::default().timeout, Duration::from_secs(300));
    let clock = cx.executor();
    let cx = cx.add_empty_window();
    for mode in ["approve", "cancel", "timeout"] {
        let (answer, decision) = oneshot::channel();
        let (cancel, signal) = oneshot::channel();
        let (page, city, task, next) = cx.update(|window, cx| {
            let decision = std::cell::RefCell::new(Some(decision));
            let app = cx.to_async();
            let page = create_agent(
                AgentOptions {
                    timeout: Duration::from_millis(50),
                    allow: Some(std::rc::Rc::new(move |step| {
                        assert_eq!(step.confirm.as_deref(), Some("Change city?"));
                        assert_eq!(step.args, [json!("Oslo")]);
                        let pending = decision.take().unwrap();
                        app.spawn(async move |_| pending.await.unwrap_or(false))
                    })),
                },
                cx,
            );
            let city = field(&page, "City", Access::Confirm("Change city?".into()), cx);
            let mut steps = vec![set("City", "Oslo")];
            if mode != "approve" {
                steps.push(set("City", "Rome"));
            }
            let task = page.act_in(
                &steps,
                AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            );
            let next = page.entity().update(cx, |agent, cx| {
                agent.call_in("snapshot", &json!({}), window, cx)
            });
            (page, city, task, next)
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(city.read(cx), "Paris"));
        if mode == "approve" {
            answer.send(true).unwrap();
            assert_eq!(task.await["ok"], true);
        } else {
            if mode == "cancel" {
                cancel.send(()).unwrap();
            } else {
                clock.advance_clock(Duration::from_millis(51));
            }
            cx.run_until_parked();
            let report = task.await;
            let message = report["error"]["message"].as_str().unwrap();
            if mode == "cancel" {
                let id = cx.update(|_, cx| page.snapshot(cx)[0].r#ref.clone());
                assert_eq!(message, format!("setValue on {id} was cancelled."));
            }
            assert!(
                message.contains(if mode == "cancel" {
                    "cancelled"
                } else {
                    "in 50 ms, so it didn't run."
                }),
                "{report}"
            );
            cx.run_until_parked();
            assert!(answer.is_canceled());
        }
        let expected = if mode == "approve" { "Oslo" } else { "Paris" };
        assert_eq!(next.await[0]["value"], expected);
        cx.update(|_, cx| assert_eq!(page.snapshot(cx)[0].state["value"], expected));
    }
}

#[gpui::test]
fn page_policy_does_not_dispatch_after_cancellation_or_a_pending_answer(cx: &mut TestAppContext) {
    let (answer, pending) = oneshot::channel::<bool>();
    let (cancel, signal) = oneshot::channel();
    let (page, city) = cx.update(|cx| {
        let cancel = std::cell::Cell::new(Some(cancel));
        let pending = std::cell::RefCell::new(Some(pending));
        let app = cx.to_async();
        let page = create_agent(
            AgentOptions {
                allow: Some(std::rc::Rc::new(move |_| {
                    if let Some(sender) = cancel.take() {
                        sender.send(()).unwrap();
                        return gpui::Task::ready(true);
                    }
                    let receiver = pending.take().unwrap();
                    app.spawn(async move |_| receiver.await.unwrap_or(false))
                })),
                ..Default::default()
            },
            cx,
        );
        let city = field(&page, "City", Access::Interactive, cx);
        let step = set("City", "Lima");
        let error = page
            .act_with_options(
                std::slice::from_ref(&step),
                AgentActOptions {
                    signal: Some(signal),
                },
                cx,
            )
            .unwrap_err();
        assert_eq!(error.message, "setValue on City was cancelled.");
        assert!(
            page.act(&[step], cx)
                .unwrap_err()
                .message
                .contains("pending")
        );
        (page, city)
    });
    cx.run_until_parked();
    assert!(answer.is_canceled());
    cx.update(|cx| {
        assert_eq!(city.read(cx), "Paris");
        assert_eq!(page.snapshot(cx)[0].state["value"], "Paris");
    });
}

#[gpui::test]
async fn registered_approval_shares_the_page_deadline_and_releases_queued_queries(
    cx: &mut TestAppContext,
) {
    use std::time::Duration;
    let clock = cx.executor();
    let cx = cx.add_empty_window();
    for mode in ["cancel", "timeout", "approve"] {
        let (cancel, signal) = oneshot::channel();
        let (answer, wait) = oneshot::channel();
        let (host, pending) = oneshot::channel();
        let (page, city, id, act, query, started) = cx.update(|window, cx| {
            let app = cx.to_async();
            let wait = std::cell::RefCell::new(Some(wait));
            let page = create_agent(
                AgentOptions {
                    allow: Some(std::rc::Rc::new(move |_| {
                        let wait = wait.take().unwrap();
                        app.spawn(async move |_| wait.await.unwrap())
                    })),
                    timeout: Duration::from_millis(50),
                },
                cx,
            );
            let city = field(&page, "City", Access::Confirm("Change city?".into()), cx);
            let id = page.snapshot(cx)[0].r#ref.clone();
            let started = std::rc::Rc::new(std::cell::Cell::new(false));
            let called = started.clone();
            let app = cx.to_async();
            let pending = std::cell::RefCell::new(Some(pending));
            let dispatch = register_tools(&page, move |step| {
                assert_eq!(step.confirm.as_deref(), Some("Change city?"));
                called.set(true);
                let pending = pending.take().unwrap();
                app.spawn(async move |_| pending.await.unwrap_or(false))
            });
            let act = dispatch(
                "act",
                &json!({"steps":[set("City","Rome")]}),
                AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            );
            let query = dispatch(
                "query",
                &json!({"kind":"input"}),
                Default::default(),
                window,
                cx,
            );
            (page, city, id, act, query, started)
        });
        cx.run_until_parked();
        assert!(!started.get());
        clock.advance_clock(Duration::from_millis(30));
        answer.send(true).unwrap();
        cx.run_until_parked();
        assert!(started.get());
        let mut query = std::pin::pin!(query);
        assert!(futures_util::poll!(query.as_mut()).is_pending());
        if mode == "approve" {
            host.send(true).unwrap();
        } else {
            if mode == "cancel" {
                cancel.send(()).unwrap();
            } else {
                clock.advance_clock(Duration::from_millis(21));
            }
            cx.run_until_parked();
            assert!(host.is_canceled());
        }
        cx.run_until_parked();
        let result = act.await;
        assert_eq!(result["ok"], mode == "approve", "{result}");
        if mode == "cancel" {
            assert_eq!(
                result["error"]["message"],
                format!("setValue on {id} was cancelled.")
            );
        } else if mode == "timeout" {
            assert!(
                result["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("in 50 ms, so it didn't run.")
            );
        }
        let expected = if mode == "approve" { "Rome" } else { "Paris" };
        assert_eq!(query.await[0]["value"], expected);
        cx.update(|_, cx| {
            assert_eq!(city.read(cx), expected);
            assert_eq!(page.snapshot(cx)[0].state["value"], expected);
        });
    }
}

#[gpui::test]
async fn cancelling_inside_registered_approval_keeps_the_reveal_but_skips_the_write(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    for answer in [true, false] {
        let (cancel, signal) = oneshot::channel();
        let (page, section, city, id, task) = cx.update(|window, cx| {
            let page = create_agent(Default::default(), cx);
            let section = field(&page, "Section", Access::Interactive, cx);
            let city = field(&page, "City", Access::Interactive, cx);
            let id = page
                .snapshot(cx)
                .into_iter()
                .find(|item| item.label == "City")
                .unwrap()
                .r#ref;
            page.entity().update(cx, |agent, cx| {
                agent
                    .place_behind(&id, "Section", json!("Details"), "Details", cx)
                    .unwrap();
            });
            let cancel = std::cell::RefCell::new(Some(cancel));
            let dispatch = register_tools(&page, move |action| {
                if action.label == "Section" {
                    assert_eq!(action.args, [json!("Details")]);
                    return gpui::Task::ready(true);
                }
                assert_eq!(action.label, "City");
                cancel.take().unwrap().send(()).unwrap();
                gpui::Task::ready(answer)
            });
            let task = dispatch(
                "act",
                &json!({"steps":[set(&id,"Rome")]}),
                AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            );
            (page, section, city, id, task)
        });
        let result = task.await;
        assert_eq!(result["ok"], false);
        assert_eq!(
            result["error"]["message"],
            format!("setValue on {id} was cancelled.")
        );
        cx.update(|_, cx| {
            assert_eq!(section.read(cx), "Details");
            assert_eq!(city.read(cx), "Paris");
            assert!(page.snapshot(cx).iter().any(|item| item.r#ref == id));
        });
    }
}

#[gpui::test]
async fn closed_queries_ask_once_per_route_and_do_not_open_sections(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (page, settings, nested, _children) = cx.update(|_, cx| {
        let seen = asked.clone();
        let page = create_agent(
            AgentOptions {
                allow: Some(std::rc::Rc::new(move |step| {
                    seen.borrow_mut().push((step.action, step.args[0].clone()));
                    gpui::Task::ready(step.args[0] != "Members")
                })),
                ..Default::default()
            },
            cx,
        );
        let settings = cx.new(|_| json!("General"));
        page.entity().update(cx, |agent, cx| {
            agent.bind(
                &settings,
                ("tabs", "Settings"),
                Access::Interactive,
                |value| {
                    let mut state = State::writable(value.clone());
                    state.items = ["General", "Members", "Notifications", "Advanced"]
                        .map(String::from)
                        .into();
                    state.choice_labels = Some(
                        state
                            .items
                            .iter()
                            .map(|name| (json!(name), name.clone()))
                            .collect(),
                    );
                    state
                },
                |_, _, _, _| panic!("query switched tabs"),
                cx,
            );
        });
        let nested = cx.new(|_| json!([]));
        page.entity().update(cx, |agent, cx| {
            agent.bind(
                &nested,
                ("accordion", "Channels"),
                Access::Interactive,
                |value| {
                    let mut state = State::writable(value.clone());
                    state.actions.push("open");
                    state
                },
                |_, _, _, _| panic!("query opened the accordion"),
                cx,
            );
        });
        let children = ["Invite only", "Digest", "Deploy", "Mentions", "Theme"]
            .map(|label| field(&page, label, Access::Interactive, cx));
        page.entity().update(cx, |agent, cx| {
            for (child, owner, section) in [
                ("Invite only", "Settings", "Members"),
                ("Channels", "Settings", "Notifications"),
                ("Digest", "Channels", "email"),
                ("Deploy", "Channels", "email"),
                ("Mentions", "Channels", "slack"),
                ("Theme", "Settings", "Advanced"),
            ] {
                agent
                    .place_behind(child, owner, json!(section), section, cx)
                    .unwrap();
            }
        });
        (page, settings, nested, children)
    });
    let first = cx
        .update(|window, cx| {
            page.query(
                Query {
                    closed: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        })
        .await
        .unwrap();
    let labels = |data: &Value| {
        data.as_array()
            .unwrap()
            .iter()
            .map(|item| item["label"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        first
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Settings", "Channels", "Digest", "Deploy", "Mentions", "Theme"
        ]
    );
    assert_eq!(
        asked.take(),
        [
            ("setValue".into(), json!("Members")),
            ("setValue".into(), json!("Notifications")),
            ("open".into(), json!("email")),
            ("open".into(), json!("slack")),
            ("setValue".into(), json!("Advanced"))
        ]
    );
    let host = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let dispatch = register_tools(&page, {
        let host = host.clone();
        move |step| {
            host.borrow_mut().push(step.args[0].clone());
            gpui::Task::ready(false)
        }
    });
    let result = cx
        .update(|window, cx| {
            dispatch(
                "query",
                &json!({"closed":true}),
                Default::default(),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(labels(&result), ["Settings"]);
    assert_eq!(host.take(), [json!("Notifications"), json!("Advanced")]);
    assert_eq!(asked.take().len(), 3);

    // Stop during nested discovery. No later sibling or section should be probed.
    let (cancel, signal) = oneshot::channel();
    let dispatch = register_tools(&page, {
        let cancel = std::cell::RefCell::new(Some(cancel));
        let host = host.clone();
        move |step| {
            host.borrow_mut().push(step.args[0].clone());
            if step.component == "accordion" {
                cancel.take().unwrap().send(()).unwrap();
            }
            gpui::Task::ready(true)
        }
    });
    let result = cx
        .update(|window, cx| {
            dispatch(
                "act",
                &json!({"steps":[set("Nothing by this name", "Rome")]}),
                AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], false, "{result}");
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cancelled"),
        "{result}"
    );
    assert_eq!(host.take(), [json!("Notifications"), json!("email")]);
    assert_eq!(asked.take().len(), 3);
    cx.update(|_, cx| {
        assert_eq!(settings.read(cx), "General");
        assert_eq!(nested.read(cx), &json!([]));
        let screen = page.snapshot(cx);
        assert_eq!(screen.len(), 2);
        assert_eq!(screen[0].label, "Settings");
        assert_eq!(screen[1].component, "closed");
        assert_eq!(
            screen[1].state["closed"],
            json!(["Members", "Notifications", "Advanced"])
        );
    });
}

#[gpui::test]
async fn missing_tab_keeps_its_error_when_closed_discovery_times_out_or_is_cancelled(
    cx: &mut TestAppContext,
) {
    let clock = cx.executor();
    let cx = cx.add_empty_window();
    for mode in ["timeout", "cancel", "mark"] {
        let (cancel, signal) = oneshot::channel();
        let (answer, wait) = oneshot::channel();
        let (page, settings, child, id, task) = cx.update(|window, cx| {
            let app = cx.to_async();
            let wait = std::cell::RefCell::new(Some(wait));
            let page = create_agent(
                AgentOptions {
                    timeout: std::time::Duration::from_millis(50),
                    allow: Some(std::rc::Rc::new(move |step| {
                        assert_eq!(step.label, "Settings");
                        assert_eq!(step.args, [json!("Members")]);
                        let wait = wait.take().unwrap();
                        app.spawn(async move |_| wait.await.unwrap_or(false))
                    })),
                },
                cx,
            );
            let settings = cx.new(|_| json!("General"));
            let child = field(&page, "Invite only", Access::Interactive, cx);
            let id = page.0.update(cx, |a, cx| {
                let id = a.bind(
                    &settings,
                    ("tabs", "Settings"),
                    Access::Interactive,
                    |value| {
                        let mut state = State::writable(value.clone());
                        state.items = ["General", "Members", "Notifications"]
                            .map(String::from)
                            .into();
                        state.choice_labels =
                            Some(state.items.iter().map(|n| (json!(n), n.clone())).collect());
                        state
                    },
                    |_, _, _, _| panic!("failed action switched tabs"),
                    cx,
                );
                a.place_behind("Invite only", &id, json!("Members"), "Members", cx)
                    .unwrap();
                id
            });
            let task = page.act_in(
                &[set("Settings", "Billing")],
                AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            );
            (page, settings, child, id, task)
        });
        cx.run_until_parked();
        assert!(!answer.is_canceled());
        match mode {
            "timeout" => clock.advance_clock(std::time::Duration::from_millis(51)),
            "cancel" => cancel.send(()).unwrap(),
            _ => {
                page.0.update(cx, |a, cx| {
                    a.confirm_item(&id, json!("Members"), Some("Restricted".into()), cx)
                        .unwrap()
                });
                answer.send(true).unwrap();
            }
        }
        let result = task.await;
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"]["step"], 0);
        let message = result["error"]["message"].as_str().unwrap();
        if mode == "cancel" {
            assert!(message.contains("cancelled"), "{result}");
        } else {
            assert_eq!(
                message,
                format!(
                    r#"No item "Billing" in Settings ({id}). Its items: General, Members, Notifications."#
                )
            );
        }
        assert!(!result.to_string().contains("Invite only"), "{result}");
        cx.update(|_, cx| {
            assert_eq!(settings.read(cx), "General");
            assert_eq!(child.read(cx), "Paris");
        });
    }
}

#[gpui::test]
async fn a_closed_query_timeout_or_cancellation_keeps_the_page_and_frees_the_queue(
    cx: &mut TestAppContext,
) {
    let clock = cx.executor();
    let cx = cx.add_empty_window();
    for mode in ["timeout", "cancel", "mark", "revoke"] {
        let (cancel, signal) = oneshot::channel();
        let (answer, wait) = oneshot::channel();
        let (page, owner, child, id, task, next) = cx.update(|window, cx| {
            let page = create_agent(
                AgentOptions {
                    timeout: std::time::Duration::from_millis(50),
                    ..Default::default()
                },
                cx,
            );
            let owner = field(&page, "Section", Access::Interactive, cx);
            let child = field(&page, "Address", Access::Interactive, cx);
            let id = page.snapshot(cx)[0].r#ref.clone();
            page.entity().update(cx, |agent, cx| {
                agent
                    .place_behind("Address", &id, json!("Office"), "Office", cx)
                    .unwrap()
            });
            let app = cx.to_async();
            let wait = std::cell::RefCell::new(Some(wait));
            let dispatch = register_tools(&page, move |step| {
                assert_eq!(step.args, [json!("Office")]);
                let wait = wait.take().unwrap();
                app.spawn(async move |_| wait.await.unwrap_or(false))
            });
            let task = dispatch(
                "query",
                &json!({"closed":true}),
                AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            );
            let next = dispatch(
                "query",
                &json!({"text":"Section"}),
                Default::default(),
                window,
                cx,
            );
            (page, owner, child, id, task, next)
        });
        cx.run_until_parked();
        let mut next = std::pin::pin!(next);
        assert!(futures_util::poll!(next.as_mut()).is_pending());
        if mode == "timeout" || mode == "cancel" {
            if mode == "timeout" {
                clock.advance_clock(std::time::Duration::from_millis(51));
            } else {
                cancel.send(()).unwrap();
            }
            cx.run_until_parked();
            assert!(answer.is_canceled());
            let message = if mode == "timeout" {
                format!(
                    "No answer to setValue on {id} in 50 ms, so it didn't run. The page asks before an agent's step and nobody answered: tell the person what you could and couldn't do before trying again."
                )
            } else {
                format!("setValue on {id} was cancelled.")
            };
            assert_eq!(
                task.await,
                json!({"error":format!("{message} What is closed wasn't read.")})
            );
        } else {
            cx.update(|_, cx| {
                page.entity().update(cx, |agent, cx| {
                    if mode == "mark" {
                        agent
                            .confirm_item(&id, json!("Office"), Some("Now protected".into()), cx)
                            .unwrap();
                    } else {
                        let child = agent.query(
                            &Query {
                                closed: true,
                                text: "Address".into(),
                                ..Default::default()
                            },
                            cx,
                        )[0]
                        .id
                        .clone();
                        agent.remove(&child, cx);
                    }
                })
            });
            answer.send(true).unwrap();
            let result = task.await;
            assert_eq!(result.as_array().unwrap().len(), 1);
            assert_eq!(result[0]["ref"], id);
        }
        assert_eq!(next.await[0]["ref"], id);
        cx.update(|_, cx| {
            assert_eq!(owner.read(cx), "Paris");
            assert_eq!(child.read(cx), "Paris");
            assert_eq!(page.snapshot(cx).len(), 1);
        });
    }
}

#[gpui::test]
fn closed_query_skips_confirmed_routes_and_never_retains_an_unseen_child(cx: &mut TestAppContext) {
    let (page, _owner, _other) = cx.update(|cx| {
        let page = create_agent(Default::default(), cx);
        let owner = field(&page, "Section", Access::Confirm("Open?".into()), cx);
        let other = field(&page, "Other", Access::Interactive, cx);
        let address = field(&page, "Address", Access::Interactive, cx);
        let label = field(&page, "Label", Access::Interactive, cx);
        page.entity().update(cx, |agent, cx| {
            agent
                .place_behind("Address", "Section", json!("Office"), "Office", cx)
                .unwrap();
            agent
                .place_behind("Label", "Other", json!("Work"), "Work", cx)
                .unwrap();
            let query = json!({"closed":true});
            let result = agent.call_with(
                "query",
                &query,
                |owner, _| {
                    assert_eq!(owner.label, "Other");
                    true
                },
                cx,
            );
            assert!(!result.to_string().contains("Address"));
            assert!(result.to_string().contains("Label"));
            let scoped = agent.call("query", &json!({"within":"Address","closed":true}), cx);
            assert!(scoped["error"].is_string(), "{scoped}");
            let denied = agent.call_with("query", &query, |_, _| false, cx);
            assert!(!denied.to_string().contains("Label"));
            assert!(
                !agent
                    .query(
                        &Query {
                            closed: true,
                            ..Default::default()
                        },
                        cx
                    )
                    .iter()
                    .any(|item| item.label == "Address")
            );
        });
        drop((address, label));
        (page, owner, other)
    });
    cx.run_until_parked();
    cx.update(|cx| {
        page.entity().update(cx, |agent, cx| {
            let fields = agent.call("query", &json!({"closed":true}), cx);
            assert_eq!(fields.as_array().unwrap().len(), 2, "{fields}");
        })
    });
}

#[gpui::test]
fn accordion_look_and_reveal_use_the_same_section_key_and_do_not_repeat_open(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        let page = create_agent(Default::default(), cx);
        let sections = cx.new(|_| json!([]));
        page.entity().update(cx, |agent, cx| {
            agent.bind(
                &sections,
                ("accordion", "Channels"),
                Access::Interactive,
                |value| {
                    let mut state = State::writable(value.clone());
                    state.actions.push("open");
                    state
                },
                |value, action, args, cx| {
                    assert_eq!(action, "open");
                    assert_eq!(args, [json!("email")]);
                    assert_eq!(*value, json!([]));
                    *value = json!(args);
                    cx.notify();
                    Ok(())
                },
                cx,
            );
        });
        let child = field(&page, "Address", Access::Interactive, cx);
        page.entity().update(cx, |agent, cx| {
            agent
                .place_behind("Address", "Channels", json!("email"), "Email", cx)
                .unwrap();
            let results = agent.call_with(
                "query",
                &json!({"closed":true}),
                |_, step| {
                    assert_eq!(step.action, "open");
                    assert_eq!(step.args, [json!("email")]);
                    true
                },
                cx,
            );
            assert_eq!(results[1]["offPage"], true);
        });
        assert_eq!(sections.read(cx), &json!([]));
        page.act(&[set("Address", "Rome"), set("Address", "Oslo")], cx)
            .unwrap();
        assert_eq!(sections.read(cx), &json!(["email"]));
        assert_eq!(child.read(cx), "Oslo");
        assert_eq!(page.snapshot(cx).len(), 2);
    });
}

#[gpui::test]
async fn typed_queries_match_tool_words_rows_kinds_and_original_item_keys(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let (page, _fields, _list) = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        let fields = ["Username", "Display name", "Straße"]
            .map(|label| cx.new(|cx| agent::AgentSwitch::new(label, Default::default(), cx)));
        let list = cx.new(|_| ());
        page.entity().update(cx, |agent, cx| {
            for (field, row) in fields.iter().zip(["Alice", "Jäne Doe", "Région"]) {
                agent.track_in_row(field, Access::Interactive, row, cx);
            }
            agent.bind(
                &list,
                ("async-select", "Country"),
                Access::Interactive,
                |_| State {
                    items: (1..=70).map(|i| format!("Country {i}")).collect(),
                    ..State::writable(0)
                },
                |_, _, _, _| unreachable!(),
                cx,
            );
        });
        (page, fields, list)
    });
    for (input, expected) in [
        (json!({"text":"name"}), vec!["Display name"]),
        (json!({"text":"jane doe"}), vec!["Display name"]),
        (json!({"text":"name jane"}), vec!["Display name"]),
        (json!({"text":"STRASSE"}), vec!["Straße"]),
        (json!({"kind":"select"}), vec!["Country"]),
        (json!({"text":"!!!"}), vec![]),
        (
            json!({"within":"Country","text":"Country 6","from":1}),
            vec!["Country"],
        ),
        (json!({"within":"Country","from":0}), vec!["Country"]),
        (json!({"within":"Country","from":70}), vec!["Country"]),
    ] {
        let typed = cx
            .update(|window, cx| {
                page.query(serde_json::from_value(input.clone()).unwrap(), window, cx)
            })
            .await
            .unwrap();
        let json = cx.update(|_, cx| {
            page.entity()
                .update(cx, |agent, cx| agent.call("query", &input, cx))
        });
        assert_eq!(
            typed.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(),
            expected,
            "{input}"
        );
        assert_eq!(json.as_array().unwrap().len(), typed.len(), "{input}");
        for (c, item) in typed.iter().zip(json.as_array().unwrap()) {
            assert_eq!(item["ref"], c.r#ref);
            assert_eq!(item["more"].as_u64().unwrap_or_default() as usize, c.more);
            assert_eq!(item["items"].as_array().map_or(0, Vec::len), c.items.len());
            for (index, (key, label)) in c.items.iter().enumerate() {
                assert_eq!(item["items"][index], json!({"value":key,"label":label}));
            }
            if input.get("kind").is_some() {
                assert_eq!(c.more, 70);
                assert!(c.items.is_empty());
            } else if input["from"] == 0 {
                assert_eq!(c.items.len(), 50);
                assert_eq!(c.items[0], (json!(0), "Country 1".into()));
                assert_eq!(c.more, 20);
            } else if input["from"] == 1 {
                assert_eq!(c.items.len(), 10);
                assert_eq!(c.items[0], (json!(59), "Country 60".into()));
            } else if input["from"] == 70 {
                assert_eq!(item["items"], json!([]));
                assert!(item.get("more").is_none());
            }
        }
    }

    for input in [
        json!({}),
        json!({"text":"Country","from":0}),
        json!({"text":"Country","from":50}),
        json!({"within":"Unknown"}),
    ] {
        let error = cx
            .update(|window, cx| {
                page.query(serde_json::from_value(input.clone()).unwrap(), window, cx)
            })
            .await
            .unwrap_err();
        let tool = cx.update(|_, cx| {
            page.entity()
                .update(cx, |agent, cx| agent.call("query", &input, cx))
        });
        assert_eq!(tool["error"], error);
    }
}

#[gpui::test]
async fn staged_password_reports_its_redacted_prior_value_and_restores_the_public_field(
    cx: &mut TestAppContext,
) {
    use crate::text::{PasswordEditor, TextInput};
    let (pin, cx) = cx.add_window_view(|window, cx| PasswordEditor::new("PIN", window, cx));
    let (name, page, task) = cx.update(|window, cx| {
        pin.update(cx, |pin, cx| pin.set_value("1234".to_owned(), cx));
        let name = cx.new(|cx| TextInput::new("Name", window, cx));
        let page = create_agent(Default::default(), cx);
        page.entity().update(cx, |agent, cx| {
            agent.track_editable_password(&pin, "PIN", cx);
            agent.track(&name, Access::Interactive, cx);
        });
        let changes = [("PIN", "9999"), ("Name", "Ada")].map(|(target, value)| StagedChange {
            r#ref: target.into(),
            key: None,
            value: json!(value),
        });
        assert!(!format!("{changes:?}").contains("9999"));
        let task = stage_changes(&page, &changes, window, cx);
        (name, page, task)
    });
    let mut staged = task.await;
    assert_eq!(
        staged
            .applied
            .iter()
            .map(|item| item.before.clone())
            .collect::<Vec<_>>(),
        [json!("[redacted]"), json!("")]
    );
    assert!(!format!("{staged:?}").contains("9999"));
    cx.update(|_, cx| {
        assert_eq!(pin.read(cx).value(), "9999");
        assert_eq!(name.read(cx).value(), "Ada");
        assert_eq!(page.snapshot(cx)[0].state["value"], "[redacted]");
    });
    let failed = cx.update(|window, cx| staged.revert(window, cx)).await;
    assert_eq!(failed, [staged.applied[0].clone()]);
    assert_eq!(failed[0].key, "value");
    assert_eq!(failed[0].value, "9999");
    cx.update(|_, cx| {
        assert_eq!(pin.read(cx).value(), "9999");
        assert_eq!(name.read(cx).value(), "");
    });
}

#[gpui::test]
async fn stage_finds_a_registered_ref_beyond_the_snapshot_limit(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let (fields, id, task) = cx.update(|window, cx| {
        let page = create_agent(Default::default(), cx);
        let fields = (0..120)
            .map(|i| field(&page, &format!("Field {i}"), Access::Interactive, cx))
            .collect::<Vec<_>>();
        let id = page.entity().update(cx, |agent, cx| {
            let snapshot = agent.call("snapshot", &json!({}), cx);
            assert_eq!(snapshot[100]["more"], 20);
            assert!(!snapshot.to_string().contains("Field 119"));
            let found = agent.call("query", &json!({"text":"Field 119"}), cx);
            found[0]["ref"].as_str().unwrap().to_owned()
        });
        let task = stage_changes(
            &page,
            &[StagedChange {
                r#ref: id.clone(),
                key: None,
                value: json!("Ada"),
            }],
            window,
            cx,
        );
        (fields, id, task)
    });
    let mut staged = task.await;
    assert_eq!(staged.applied.len(), 1);
    assert_eq!(staged.applied[0].r#ref, id);
    cx.update(|_, cx| {
        assert_eq!(fields[119].read(cx), "Ada");
        assert_eq!(fields[118].read(cx), "Paris");
    });
    assert!(
        cx.update(|window, cx| staged.revert(window, cx))
            .await
            .is_empty()
    );
    cx.update(|_, cx| assert_eq!(fields[119].read(cx), "Paris"));
}

#[gpui::test]
async fn stage_waits_for_approval_and_restores_accepted_keys_in_reverse_order(
    cx: &mut TestAppContext,
) {
    use crate::{agent::AgentCheckbox, forms::CheckedState};
    let cx = cx.add_empty_window();
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (send, wait) = oneshot::channel();
    let (wifi, city, other, task) = cx.update(|window, cx| {
        let app = cx.to_async();
        let wait = std::cell::RefCell::new(Some(wait));
        let seen = log.clone();
        let page = create_agent(
            AgentOptions {
                allow: Some(std::rc::Rc::new(move |step| {
                    seen.borrow_mut().push((step.action, step.args[0].clone()));
                    if let Some(pending) = wait.take() {
                        app.spawn(async move |_| pending.await.unwrap())
                    } else {
                        gpui::Task::ready(step.label != "Other")
                    }
                })),
                ..Default::default()
            },
            cx,
        );
        let wifi = cx.new(|cx| AgentCheckbox::new("Wi-Fi", Default::default(), cx));
        page.entity().update(cx, |agent, cx| {
            agent.track(&wifi, Access::Confirm("Enable?".into()), cx)
        });
        let city = field(&page, "City", Access::Interactive, cx);
        let other = field(&page, "Other", Access::Interactive, cx);
        let proposals = [
            ("Wi-Fi", Some("checked"), json!(true)),
            ("Nothing here", None, json!(1)),
            ("Other", None, json!("Rome")),
            ("City", None, json!("Tokyo")),
        ]
        .map(|(target, key, value)| StagedChange {
            r#ref: target.into(),
            key: key.map(String::from),
            value,
        });
        (
            wifi,
            city,
            other,
            stage_changes(&page, &proposals, window, cx),
        )
    });
    cx.run_until_parked();
    assert_eq!(log.borrow().len(), 1);
    cx.update(|_, cx| assert_eq!(wifi.read(cx).checked(), CheckedState::Unchecked));
    send.send(true).unwrap();
    let mut staged = task.await;
    assert_eq!(staged.applied.len(), 2);
    assert_eq!(staged.applied[0].key, "checked");
    assert_eq!(staged.applied[0].before, false);
    cx.update(|_, cx| {
        assert_eq!(wifi.read(cx).checked(), CheckedState::Checked);
        assert_eq!(other.read(cx), "Paris");
        assert_eq!(city.read(cx), "Tokyo");
    });
    // The report is public, but callers cannot redirect the approved undo.
    staged.applied[0].before = json!(true);
    assert!(
        cx.update(|window, cx| staged.revert(window, cx))
            .await
            .is_empty()
    );
    assert_eq!(
        log.take(),
        [
            ("setChecked".into(), json!(true)),
            ("setValue".into(), json!("Rome")),
            ("setValue".into(), json!("Tokyo")),
            ("setValue".into(), json!("Paris")),
            ("setChecked".into(), json!(false))
        ]
    );
    cx.update(|_, cx| {
        assert_eq!(wifi.read(cx).checked(), CheckedState::Unchecked);
        assert_eq!(city.read(cx), "Paris");
    });
}

#[gpui::test]
async fn revert_distinguishes_hidden_values_from_public_text_that_spells_redacted(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    let (public, private, empty, task) = cx.update(|window, cx| {
        let page = create_agent(Default::default(), cx);
        let public = field(&page, "Public", Access::Interactive, cx);
        let private = field(&page, "Private", Access::Redacted, cx);
        let empty = field(&page, "Empty", Access::Redacted, cx);
        page.act(&[set("Public", "[redacted]"), set("Empty", "")], cx)
            .unwrap();
        let changes = ["Public", "Private", "Empty"].map(|name| StagedChange {
            r#ref: name.into(),
            key: None,
            value: json!("staged"),
        });
        (
            public,
            private,
            empty,
            stage_changes(&page, &changes, window, cx),
        )
    });
    let mut staged = task.await;
    assert_eq!(staged.applied.len(), 3);
    let failed = cx.update(|window, cx| staged.revert(window, cx)).await;
    assert_eq!(failed, [staged.applied[1].clone()]);
    cx.update(|_, cx| {
        assert_eq!(public.read(cx), "[redacted]");
        assert_eq!(private.read(cx), "staged");
        assert_eq!(empty.read(cx), "");
    });
    assert!(
        cx.update(|window, cx| staged.revert(window, cx))
            .await
            .is_empty()
    );
}

#[gpui::test]
async fn history_uses_the_page_prompt_and_preserves_edits_during_undo(cx: &mut TestAppContext) {
    let (answer, wait) = oneshot::channel();
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (page, name, email, notes) = cx.update(|cx| {
        let app = cx.to_async();
        let log = asked.clone();
        let wait = std::cell::RefCell::new(Some(wait));
        let page = create_agent(
            AgentOptions {
                allow: Some(std::rc::Rc::new(move |step| {
                    if step.args != [json!("")] {
                        return gpui::Task::ready(true);
                    }
                    log.borrow_mut().push(step.label);
                    let wait = wait.take().unwrap();
                    app.spawn(async move |_| wait.await.unwrap_or(false))
                })),
                ..Default::default()
            },
            cx,
        );
        let [name, email, notes] = ["Name", "Email", "Notes"].map(|label| {
            let field = field(&page, label, Access::Interactive, cx);
            field.update(cx, |value, cx| {
                *value = json!("");
                cx.notify();
            });
            field
        });
        (page, name, email, notes)
    });
    cx.run_until_parked();
    let history = cx.update(|cx| {
        let history = create_history(&page, Default::default(), cx);
        page.act(&[set("Name", "Ada"), set("Email", "ada@example.com")], cx)
            .unwrap();
        history
    });
    let task = history.update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx));
    cx.run_until_parked();
    assert_eq!(asked.borrow().as_slice(), ["Email"]);
    assert!(!answer.is_canceled());
    for (field, next) in [(&notes, "Call back"), (&name, "Ada Lovelace")] {
        field.update(cx, |value, cx| {
            *value = json!(next);
            cx.notify();
        });
        cx.run_until_parked();
    }
    answer.send(true).unwrap();
    let failed = task.await;
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].value, "");
    assert_eq!(failed[0].key.as_deref(), Some("value"));
    assert_eq!(asked.take(), ["Email"]);
    history.update(cx, |h, cx| {
        assert_eq!(name.read(cx), "Ada Lovelace");
        assert_eq!(email.read(cx), "");
        assert_eq!(notes.read(cx), "Call back");
        assert_eq!(
            h.entries()
                .iter()
                .map(|entry| (describe_entry(entry), entry.reverted))
                .collect::<Vec<_>>(),
            [
                ("Agent set Name to Ada".into(), false),
                ("Agent set Email to ada@example.com".into(), true),
                ("You set Notes to Call back".into(), false),
                ("You set Name to Ada Lovelace".into(), false)
            ]
        );
    });
}

#[gpui::test]
async fn timed_out_or_dropped_seek_restores_the_cursor_and_releases_both_queues(
    cx: &mut TestAppContext,
) {
    let clock = cx.executor();
    for cancel in [true, false] {
        let (answer, wait) = oneshot::channel();
        let (page, city, history) = cx.update(|cx| {
            let app = cx.to_async();
            let wait = std::cell::RefCell::new(Some(wait));
            let page = create_agent(
                AgentOptions {
                    timeout: std::time::Duration::from_millis(50),
                    allow: Some(std::rc::Rc::new(move |step| {
                        if step.args == [json!("Paris")]
                            && let Some(wait) = wait.take()
                        {
                            return app.spawn(async move |_| wait.await.unwrap_or(false));
                        }
                        gpui::Task::ready(true)
                    })),
                },
                cx,
            );
            let city = field(&page, "City", Access::Interactive, cx);
            let history = create_history(&page, Default::default(), cx);
            page.act(&[set("City", "Rome")], cx).unwrap();
            (page, city, history)
        });
        let first = history.update(cx, |h, cx| h.seek(0, cx));
        cx.run_until_parked();
        assert!(!answer.is_canceled());
        history.update(cx, |h, _| assert_eq!(h.position(), 0));
        if cancel {
            drop(first);
        } else {
            clock.advance_clock(std::time::Duration::from_millis(51));
            assert_eq!(first.await.len(), 1);
        }
        cx.run_until_parked();
        assert!(answer.is_canceled());
        history.update(cx, |h, cx| {
            assert_eq!(h.position(), 1);
            assert_eq!(city.read(cx), "Rome");
        });
        assert!(history.update(cx, |h, cx| h.seek(0, cx)).await.is_empty());
        cx.update(|cx| {
            assert_eq!(city.read(cx), "Paris");
            page.act(&[set("City", "Berlin")], cx).unwrap();
            assert_eq!(city.read(cx), "Berlin");
        });
    }
}

#[gpui::test]
async fn selective_undo_publishes_one_consistent_history_after_all_writes(cx: &mut TestAppContext) {
    let (first, second, history) = cx.update(|cx| {
        let page = create_agent(Default::default(), cx);
        let first = field(&page, "First", Access::Interactive, cx);
        let second = field(&page, "Second", Access::Interactive, cx);
        let history = create_history(&page, Default::default(), cx);
        page.act(&[set("First", "London"), set("Second", "Rome")], cx)
            .unwrap();
        (first, second, history)
    });
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let events = seen.clone();
    let _observer = cx.update(|cx| {
        cx.observe(&history, move |history, cx| {
            events.borrow_mut().push(
                history
                    .read(cx)
                    .entries()
                    .iter()
                    .map(|e| e.reverted)
                    .collect::<Vec<_>>(),
            );
        })
    });
    assert!(
        history
            .update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx))
            .await
            .is_empty()
    );
    cx.update(|cx| {
        assert_eq!(first.read(cx), "Paris");
        assert_eq!(second.read(cx), "Paris");
    });
    assert_eq!(seen.take(), [vec![true, true]]);
}

#[gpui::test]
fn delayed_change_cannot_borrow_the_identity_of_a_remounted_field(cx: &mut TestAppContext) {
    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let events = changes.clone();
    let (page, original, target, _watch) = cx.update(|cx| {
        let page = create_agent(Default::default(), cx);
        let original = field(&page, "City", Access::Interactive, cx);
        let target = page.snapshot(cx)[0].r#ref.clone();
        let watch = agent::observe(
            &page.0,
            Observation::Committed,
            move |c, _| events.borrow_mut().push(c.clone()),
            cx,
        );
        (page, original, target, watch)
    });
    cx.update(|cx| page.act(&[set("City", "Rome")], cx).unwrap());
    let old = changes.take().pop().unwrap();
    cx.update(|cx| {
        assert_eq!(
            page.0.read(cx).observation_target(&old, None).unwrap().0,
            original.entity_id()
        );
    });
    cx.update(|_| drop(original));
    cx.run_until_parked();
    cx.update(|cx| {
        let screen = page.snapshot(cx);
        assert_eq!(screen.len(), 1);
        assert!(screen[0].off_page);
        assert_eq!(screen[0].state["value"], "Rome");
        assert!(screen[0].actions.is_empty());
        assert!(element_of(&page, &target, cx).is_none());
    });
    let new = cx.update(|cx| field(&page, "City", Access::Interactive, cx));
    cx.update(|cx| {
        assert_eq!(page.snapshot(cx)[0].r#ref, target);
        assert_eq!(element_of(&page, &target, cx), Some(new.entity_id()));
        assert_eq!(page.0.read(cx).observation_target(&old, None), None);
    });
}
