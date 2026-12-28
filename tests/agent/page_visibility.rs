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
