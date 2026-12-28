use super::*;
use gpui_ui_sdk::{agent::AgentSwitch, page::create_agent, text::TextInput};

#[gpui::test]
fn host_hidden_field_leaves_the_page_and_revocation_forgets_its_value(cx: &mut TestAppContext) {
    let (field, view) =
        cx.add_window_view(|window, cx| TextInput::new("Session token", window, cx));
    let shown = view.new(|cx| AgentSwitch::new("Shown", Default::default(), cx));
    let page = view.update(|_, cx| create_agent(Default::default(), cx));
    let registry = page.entity();
    let id = registry.update(view, |agent, cx| {
        agent.track(&shown, Access::Interactive, cx);
        agent.track(&field, Access::Interactive, cx)
    });
    view.update(|_, cx| {
        assert!(page.snapshot(cx).iter().any(|item| item.r#ref == id));
    });

    registry.update(view, |agent, cx| agent.place(&id, "", false, cx));
    view.update(|_, cx| {
        let snapshot = page.snapshot(cx);
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].label, "Shown");
    });
    registry.update(view, |agent, cx| {
        let result = agent.call(
            "act",
            &json!({"steps":[{"ref": id, "action":"setValue", "args":["overwrite"]}]}),
            cx,
        );
        assert_eq!(result["ok"], false, "{result}");
        assert!(field.read(cx).value().is_empty());
        for guess in ["", "incorrect"] {
            let error = agent
                .act(&[step(&id, "expect", json!(guess))], cx)
                .unwrap_err();
            assert_eq!(error.message, "Control is off the page");
        }
    });

    // Collapsing alone is not revocation. Remove the public registration
    // before this editor becomes a hidden credential.
    registry.update(view, |agent, cx| agent.remove(&id, cx));
    const TOKEN: &str = "hidden-session-sentinel";
    field.update(view, |field, cx| field.set_value(TOKEN, cx));
    view.update(|_, cx| {
        assert_eq!(field.read(cx).value(), TOKEN);
        assert!(page.snapshot(cx).iter().all(|c| c.r#ref != id));
        let closed = registry.update(cx, |agent, cx| {
            agent.call("query", &json!({"closed":true}), cx)
        });
        assert!(!closed.to_string().contains(TOKEN));
    });
    drop(field);
    view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    registry.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        let closed = agent.call("query", &json!({"closed": true}), cx);
        let action = agent.call(
            "act",
            &json!({"steps":[{"ref": id, "action":"setValue", "args":["overwrite"]}]}),
            cx,
        );
        assert_eq!(action["ok"], false);
        let returned = json!([snapshot, closed, action]).to_string();
        assert!(!returned.contains(TOKEN));
        assert!(!returned.contains("Session token"));
    });
}

#[gpui::test]
fn private_field_values_and_row_text_do_not_escape_through_page_tools(cx: &mut TestAppContext) {
    const VALUE: &str = "private-value-sentinel";
    const ROW: &str = "private-row-sentinel";

    let (field, view) = cx.add_window_view(|window, cx| {
        TextInput::new("Notes", window, cx).with_default_value(VALUE)
    });
    let public = view.new(|cx| AgentSwitch::new("Make admin", Default::default(), cx));
    let page = view.update(|_, cx| create_agent(Default::default(), cx));
    let registry = page.entity();
    let id = registry.update(view, |agent, cx| {
        assert_eq!(field.read(cx).value(), VALUE);
        let id = agent.track_in_row(&field, Access::Redacted, ROW, cx);
        agent.track_in_row(&public, Access::Interactive, "Jane", cx);
        let snapshot = agent.call("snapshot", &json!({}), cx);
        let rows = snapshot.as_array().unwrap();
        assert!(rows.iter().any(|row| row["label"] == "Notes"));
        assert!(
            rows.iter()
                .any(|row| row["label"] == "Make admin" && row["row"] == "Jane")
        );
        let query = agent.call("query", &json!({"within":id}), cx);
        assert_eq!(query[0]["label"], "Notes");
        let failed = agent.call(
            "act",
            &json!({"steps":[{"ref":id, "action":"expect", "args":["unrelated guess"]}]}),
            cx,
        );
        assert_eq!(failed["ok"], false);
        let missing = agent.call(
            "act",
            &json!({"steps":[{"ref":"Nowhere","action":"setChecked","args":[true]}]}),
            cx,
        );
        assert_eq!(missing["ok"], false);
        let returned = json!([snapshot, query, failed, missing]).to_string();
        for sentinel in [VALUE, ROW] {
            assert!(!returned.contains(sentinel));
        }
        id
    });

    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let events = heard.clone();
    let _subscription =
        view.update(|_, cx| page.subscribe(move |c, _| events.borrow_mut().push(c.clone()), cx));
    field.update(view, |field, cx| {
        field.set_value("updated private value", cx)
    });
    let changes = heard.take();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].row, None);
    assert_eq!(changes[0].value, "[redacted]");
    assert_eq!(changes[0].previous, "[redacted]");
    drop(field);
    view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    registry.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        let rows = snapshot.as_array().unwrap();
        assert!(rows.iter().all(|row| row["ref"] != id.as_str()));
        let returned = snapshot.to_string();
        for sentinel in [VALUE, ROW] {
            assert!(!returned.contains(sentinel));
        }
    });
}

#[gpui::test]
fn hidden_save_is_absent_and_cannot_be_pressed_until_shown(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::{AgentButton, Pressed};
    let (save, view) = cx.add_window_view(|_, cx| AgentButton::new("Save", cx));
    let presses = std::rc::Rc::new(std::cell::Cell::new(0));
    let events = presses.clone();
    let (page, id, _events) = view.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        let id = page.entity().update(cx, |a, cx| {
            let id = a.track(&save, Access::Interactive, cx);
            a.place(&id, "Details", false, cx);
            id
        });
        let watch = cx.subscribe(&save, move |_, _: &Pressed, _| events.set(events.get() + 1));
        (page, id, watch)
    });
    let action = gpui_ui_sdk::page::AgentStep {
        r#ref: "Save".into(),
        action: "press".into(),
        args: vec![],
    };
    view.update(|_, cx| {
        assert!(page.snapshot(cx).is_empty());
        assert!(page.act(std::slice::from_ref(&action), cx).is_err());
    });
    assert_eq!(presses.get(), 0);
    view.update(|_, cx| {
        page.entity()
            .update(cx, |a, cx| a.place(&id, "Details", true, cx));
        assert_eq!(page.snapshot(cx)[0].label, "Save");
        page.act(&[action], cx).unwrap();
    });
    assert_eq!(presses.get(), 1);
}

#[gpui::test]
async fn expect_reveals_the_section_before_comparing_and_stops_later_writes(
    app: &mut TestAppContext,
) {
    use gpui_ui_sdk::page::{AgentOptions, AgentStep};
    use std::{cell::RefCell, rc::Rc};
    let cx = app.add_empty_window();
    for mode in ["deny", "cancel", "changed", "accept"] {
        let (answer, wait) = futures_channel::oneshot::channel();
        let (cancel, signal) = futures_channel::oneshot::channel();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = calls.clone();
        let (page, section, child, save) = cx.update(|_, cx| {
            let app = cx.to_async();
            let wait = RefCell::new(Some(wait));
            let page = create_agent(
                AgentOptions {
                    allow: Some(Rc::new(move |action| {
                        seen.borrow_mut().push(action.label.clone());
                        if action.label == "Settings" {
                            assert_eq!(action.action, "setOpen");
                            assert_eq!(action.args, [true]);
                            let pending = wait.take().unwrap();
                            return app.spawn(async move |_| pending.await.unwrap_or(false));
                        }
                        gpui::Task::ready(true)
                    })),
                    ..Default::default()
                },
                cx,
            );
            let section = cx.new(|_| Disclosure::new("Settings", false));
            let child = cx.new(|cx| AgentSwitch::new("Weekly digest", Default::default(), cx));
            let save = cx.new(|cx| AgentSwitch::new("Save", Default::default(), cx));
            page.entity().update(cx, |a, cx| {
                let owner = a.track(&section, Access::Interactive, cx);
                let id = a.track(&child, Access::ReadOnly, cx);
                a.place_behind(&id, &owner, json!(true), "Settings", cx)
                    .unwrap();
                a.track(&save, Access::Interactive, cx);
            });
            (page, section, child, save)
        });
        let result = cx.update(|window, cx| {
            page.act_in(
                &[
                    AgentStep {
                        r#ref: "Weekly digest".into(),
                        action: "expect".into(),
                        args: vec![json!(false)],
                    },
                    AgentStep {
                        r#ref: "Save".into(),
                        action: "setChecked".into(),
                        args: vec![json!(true)],
                    },
                ],
                gpui_ui_sdk::page::AgentActOptions {
                    signal: Some(signal),
                },
                window,
                cx,
            )
        });
        cx.run_until_parked();
        assert_eq!(*calls.borrow(), ["Settings"]);
        assert!(!section.read_with(cx, |panel, _| panel.is_open()));
        assert!(!save.read_with(cx, |switch, _| switch.checked()));
        if mode == "changed" {
            child.update(cx, |field, cx| field.set_checked(true, cx));
        }
        if mode == "cancel" {
            cancel.send(()).unwrap();
        } else {
            answer.send(mode != "deny").unwrap();
        }
        let result = result.await;
        assert_eq!(result["ok"], mode == "accept", "{result}");
        if mode != "accept" {
            assert_eq!(result["error"]["step"], 0);
            assert_eq!(*calls.borrow(), ["Settings"]);
        } else {
            assert_eq!(*calls.borrow(), ["Settings", "Save"]);
        }
        assert_eq!(
            section.read_with(cx, |panel, _| panel.is_open()),
            matches!(mode, "changed" | "accept")
        );
        assert_eq!(
            child.read_with(cx, |field, _| field.checked()),
            mode == "changed"
        );
        assert_eq!(
            save.read_with(cx, |switch, _| switch.checked()),
            mode == "accept"
        );
    }
}

#[gpui::test]
fn expect_checks_public_row_words_and_reports_the_row_when_the_guard_fails(
    cx: &mut TestAppContext,
) {
    let page = cx.update(|cx| create_agent(Default::default(), cx));
    let field = cx.new(|cx| AgentSwitch::new("Select", Default::default(), cx));
    page.entity().update(cx, |a, cx| {
        let id = a.track_in_row(&field, Access::Interactive, "Priya Shah Admin", cx);
        let result = a.call(
            "act",
            &json!({"steps":[
                {"ref":"Priya Shah","action":"expect","args":["Admin"]},
                {"ref":"Priya Shah","action":"expect","args":[false]},
                {"ref":"Priya Shah","action":"expect","args":["Member"]}
            ]}),
            cx,
        );
        assert_eq!(result["steps"].as_array().unwrap().len(), 2);
        assert_eq!(result["error"]["step"], 2);
        let mismatch = format!(r#"Select ({id}) is "Priya Shah Admin", not "Member"."#);
        assert_eq!(
            result["error"]["message"],
            format!("{mismatch} The steps before this one stay done.")
        );
        a.act(&[step(&id, "expect", json!("Select Priya"))], cx)
            .unwrap();
        assert!(a.act(&[step(&id, "expect", json!("min"))], cx).is_err());
        assert!(!field.read(cx).checked());
    });
}

#[gpui::test]
fn expect_accepts_an_item_label_and_key_and_reports_a_mismatch_before_the_next_write(
    cx: &mut TestAppContext,
) {
    let page = cx.update(|cx| create_agent(Default::default(), cx));
    let field = cx.new(|_| json!("fra"));
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let edits = calls.clone();
    page.entity().update(cx, |a, cx| {
        let id = a.bind(
            &field,
            ("select", "Region"),
            Access::Interactive,
            |value| {
                let mut state = State::writable(value.clone());
                state.items = vec!["Frankfurt".into(), "Singapore".into()];
                state.choice_labels = Some(vec![
                    (json!("fra"), "Frankfurt".into()),
                    (json!("sin"), "Singapore".into()),
                ]);
                state
            },
            move |value, _, args, cx| {
                edits.set(edits.get() + 1);
                *value = args[0].clone();
                cx.notify();
                Ok(())
            },
            cx,
        );
        let result = a
            .act(
                &[
                    step("Region", "setValue", json!("Singapore")),
                    step("Region", "expect", json!("Singapore")),
                    step("Region", "expect", json!("sin")),
                    step("Region", "expect", json!("Frankfurt")),
                    step("Region", "setValue", json!("Frankfurt")),
                ],
                cx,
            )
            .unwrap_err();
        assert_eq!(result.step, 3);
        let mismatch = format!(r#"Region ({id}) is "sin", not "Frankfurt"."#);
        let done = "The steps before this one stay done.";
        let retry = "Send it again with the step after it, 2 steps in one call.";
        assert_eq!(result.message, format!("{mismatch} {done} {retry}"));
        let missing = a.call(
            "act",
            &json!({"steps":[{"ref":"Region","action":"expect"}]}),
            cx,
        );
        let error = r#"expect on "Region" needs what to check, as "args": [value]. No step ran."#;
        assert_eq!(missing["error"]["message"], error);
        assert_eq!(field.read(cx), "sin");
        assert_eq!(calls.get(), 1);
    });
}
