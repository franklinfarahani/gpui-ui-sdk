use super::*;
use gpui::Task;
use gpui_ui_sdk::{
    agent::AgentSwitch,
    page::{AgentActOptions, AgentAction, AgentOptions, AgentStep, create_agent, register_tools},
};
use std::{cell::RefCell, rc::Rc};

fn assert_closed_hint(message: &str, allowed: bool) {
    assert!(
        message.starts_with("No component \"Wrong name\"."),
        "{message}"
    );
    assert_eq!(message.contains("Weekly digest"), allowed, "{message}");
    assert_eq!(
        message.contains("Behind what is closed:"),
        allowed,
        "{message}"
    );
}

#[gpui::test]
async fn page_agent_wrong_name_hints_require_approval_and_leave_the_disclosure_closed(
    app: &mut TestAppContext,
) {
    let cx = app.add_empty_window();
    for (page_allows, host_allows) in [(false, true), (true, false), (true, true)] {
        let calls = Rc::new(RefCell::new(Vec::<(&str, AgentAction)>::new()));
        let page_calls = calls.clone();
        let (agent, disclosure, _child, outer_ref) = cx.update(|_, cx| {
            let disclosure = cx.new(|_| Disclosure::new("Settings", false));
            let child = cx.new(|cx| AgentSwitch::new("Weekly digest", Default::default(), cx));
            let agent = create_agent(
                AgentOptions {
                    allow: Some(Rc::new(move |action| {
                        page_calls.borrow_mut().push(("page", action));
                        Task::ready(page_allows)
                    })),
                    ..Default::default()
                },
                cx,
            );
            let outer_ref = agent.entity().update(cx, |a, cx| {
                let outer_ref = a.track(&disclosure, Access::Interactive, cx);
                let child_ref = a.track(&child, Access::Interactive, cx);
                a.place_behind(&child_ref, &outer_ref, json!(true), "Settings", cx)
                    .unwrap();
                outer_ref
            });
            (agent, disclosure, child, outer_ref)
        });
        let step = AgentStep {
            r#ref: "Wrong name".into(),
            action: "setChecked".into(),
            args: vec![json!(true)],
        };
        let assert_calls = |expected: &[&str]| {
            let log = calls.borrow();
            let sources = log.iter().map(|(source, _)| *source).collect::<Vec<_>>();
            assert_eq!(sources, expected);
            for (_, action) in log.iter() {
                assert_eq!(action.r#ref, outer_ref);
                assert_eq!(action.label, "Settings");
                assert_eq!(action.action, "setOpen");
                assert_eq!(action.args, [json!(true)]);
            }
        };
        let failure = cx.update(|_, cx| agent.act(std::slice::from_ref(&step), cx).unwrap_err());
        assert_eq!(failure.step, 0);
        assert_closed_hint(&failure.message, page_allows);
        assert_calls(&["page"]);
        assert!(!disclosure.read_with(cx, |section, _| section.is_open()));

        calls.borrow_mut().clear();
        let host_calls = calls.clone();
        let dispatch = register_tools(&agent, move |action| {
            host_calls.borrow_mut().push(("host", action));
            Task::ready(host_allows)
        });
        let result = cx
            .update(|window, cx| {
                dispatch(
                    "act",
                    &json!({"steps":[step]}),
                    AgentActOptions::default(),
                    window,
                    cx,
                )
            })
            .await;
        assert_eq!(result["ok"], false, "{result}");
        assert_closed_hint(
            result["error"]["message"].as_str().unwrap(),
            page_allows && host_allows,
        );
        assert_calls(if page_allows {
            &["page", "host"]
        } else {
            &["page"]
        });
        assert!(!disclosure.read_with(cx, |section, _| section.is_open()));
    }
}

#[gpui::test]
fn ambiguous_hidden_targets_only_describe_permitted_sections(cx: &mut TestAppContext) {
    let page = cx.update(|cx| create_agent(Default::default(), cx));
    let panels = ["Mail", "SMS"].map(|name| cx.new(|_| Disclosure::new(name, false)));
    let fields = ["Weekly digest", "Weekly alerts"]
        .map(|name| cx.new(|cx| AgentSwitch::new(name, Default::default(), cx)));
    page.entity().update(cx, |a, cx| {
        for (i, section) in ["Newsletter", "Text reminders"].into_iter().enumerate() {
            let id = a.track(&panels[i], Access::Interactive, cx);
            let child = a.track(&fields[i], Access::Interactive, cx);
            a.place_behind(&child, &id, json!(true), section, cx)
                .unwrap();
        }
        let error = a
            .act_with(
                &[step("Weekly", "setChecked", json!(true))],
                |info, _| info.label == "Mail",
                cx,
            )
            .unwrap_err();
        assert!(
            error.message.contains("Newsletter > Weekly digest"),
            "{error:?}"
        );
        assert!(
            !error.message.contains("Text reminders") && !error.message.contains("Weekly alerts"),
            "{error:?}"
        );
        assert!(panels.iter().all(|panel| !panel.read(cx).is_open()));
        assert!(fields.iter().all(|field| !field.read(cx).checked()));
    });
}
