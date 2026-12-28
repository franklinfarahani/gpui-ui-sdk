use super::*;
use gpui::Task;
use gpui_ui_sdk::{
    agent::AgentCheckbox,
    forms::CheckedState,
    kernel::ChangeSource,
    page::{AgentOptions, AgentStep, HistoryOptions, StagedChange, create_agent, create_history},
    text::PasswordEditor,
};
use std::rc::Rc;

fn assert_restore_failure(failed: &[StagedChange], target: &str, key: &str, value: Value) {
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0].r#ref, target);
    assert_eq!(failed[0].key.as_deref(), Some(key));
    assert_eq!(failed[0].value, value);
}

fn write(target: &str, action: &str, value: Value) -> AgentStep {
    AgentStep {
        r#ref: target.into(),
        action: action.into(),
        args: vec![value],
    }
}

#[gpui::test]
async fn page_history_reports_refused_checkbox_undo_and_seek(cx: &mut TestAppContext) {
    let (checkbox, history, target) = cx.update(|cx| {
        let agent = create_agent(
            AgentOptions {
                allow: Some(Rc::new(|step| {
                    Task::ready(step.args.first() != Some(&json!(false)))
                })),
                ..Default::default()
            },
            cx,
        );
        let checkbox = cx.new(|cx| AgentCheckbox::new("Wi-Fi", Default::default(), cx));
        let target = agent
            .entity()
            .update(cx, |a, cx| a.track(&checkbox, Access::Interactive, cx));
        let history = create_history(&agent, HistoryOptions::default(), cx);
        agent
            .act(&[write(&target, "setChecked", json!(true))], cx)
            .unwrap();
        (checkbox, history, target)
    });

    let failed = history
        .update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx))
        .await;
    assert_restore_failure(&failed, &target, "checked", json!(false));
    history.update(cx, |h, _| assert!(!h.entries()[0].reverted));

    let failed = history.update(cx, |h, cx| h.seek(0, cx)).await;
    assert_restore_failure(&failed, &target, "checked", json!(false));
    history.update(cx, |h, cx| {
        assert_eq!(h.position(), 1);
        assert_eq!(checkbox.read(cx).checked(), CheckedState::Checked);
    });
}

#[gpui::test]
async fn page_history_seek_reports_missing_checkbox_and_restores_present_checkbox(
    cx: &mut TestAppContext,
) {
    let (agent, wifi, bluetooth, history, missing) = cx.update(|cx| {
        let agent = create_agent(Default::default(), cx);
        let wifi = cx.new(|cx| AgentCheckbox::new("Wi-Fi", Default::default(), cx));
        let bluetooth = cx.new(|cx| AgentCheckbox::new("Bluetooth", Default::default(), cx));
        let wifi_ref = agent.entity().update(cx, |a, cx| {
            let target = a.track(&wifi, Access::Interactive, cx);
            a.track(&bluetooth, Access::Interactive, cx);
            target
        });
        let history = create_history(&agent, HistoryOptions::default(), cx);
        wifi.update(cx, |v, cx| v.set_checked(CheckedState::Checked, cx));
        bluetooth.update(cx, |v, cx| v.set_checked(CheckedState::Checked, cx));
        (agent, wifi, bluetooth, history, wifi_ref)
    });
    agent.entity().update(cx, |a, cx| a.remove(&missing, cx));
    drop(wifi);
    cx.update(|cx| {
        assert!(agent.snapshot(cx).iter().all(|item| item.r#ref != missing));
        assert_eq!(bluetooth.read(cx).checked(), CheckedState::Checked);
    });

    let failed = history.update(cx, |h, cx| h.seek(0, cx)).await;
    assert_restore_failure(&failed, &missing, "checked", json!(false));
    history.update(cx, |h, cx| {
        assert_eq!(h.position(), 0);
        assert_eq!(bluetooth.read(cx).checked(), CheckedState::Unchecked);
    });
}

#[gpui::test]
async fn page_history_records_redacted_password_and_refuses_to_restore_it(
    app: &mut TestAppContext,
) {
    let (password, cx) =
        app.add_window_view(|window, cx| PasswordEditor::new("Password", window, cx));
    let (history, target) = cx.update(|_, cx| {
        let agent = create_agent(Default::default(), cx);
        let target = agent.entity().update(cx, |a, cx| {
            a.track_editable_password(&password, "Password", cx)
        });
        let history = create_history(&agent, HistoryOptions::default(), cx);
        password.update(cx, |field, cx| field.set_value("initial value", cx));
        password.update(cx, |field, cx| field.set_value("first value", cx));
        agent
            .act(&[write(&target, "setValue", json!("second value"))], cx)
            .unwrap();
        (history, target)
    });
    history.update(cx, |h, _| {
        let entries = h.entries();
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|entry| {
            entry.r#ref == target
                && entry.key == "value"
                && entry.redacted
                && entry.value == "[redacted]"
                && entry.previous == "[redacted]"
        }));
        assert_eq!(entries[2].source, ChangeSource::Agent);
    });

    let failed = history
        .update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx))
        .await;
    assert_restore_failure(&failed, &target, "value", json!("[redacted]"));
    history.update(cx, |h, cx| {
        assert!(!h.entries()[2].reverted);
        assert_eq!(password.read(cx).value(), "second value");
    });

    let failed = history.update(cx, |h, cx| h.seek(0, cx)).await;
    assert_restore_failure(&failed, &target, "value", json!("[redacted]"));
    history.update(cx, |h, cx| {
        assert_eq!(h.position(), 3);
        assert_eq!(password.read(cx).value(), "second value");
    });
}
