use super::*;
use gpui::Task;
use gpui_ui_sdk::{
    agent::AgentCheckbox,
    forms::CheckedState,
    page::{AgentAction, AgentOptions, AgentStep, HistoryOptions, create_agent, create_history},
};
use std::{cell::RefCell, rc::Rc};

#[gpui::test]
async fn page_history_seek_checks_each_nested_reveal_before_restoring_checkbox(
    app: &mut TestAppContext,
) {
    for mode in ["allow", "deny", "cancel"] {
        let deny_inner = mode != "allow";
        let (answer, wait) = futures_channel::oneshot::channel();
        let wait = RefCell::new(Some(wait));
        let approvals = Rc::new(RefCell::new(Vec::<AgentAction>::new()));
        let seen = approvals.clone();
        let (outer, inner, checkbox, history, checkbox_ref) = app.update(|cx| {
            let outer = cx.new(|_| Disclosure::new("Settings", true));
            let inner = cx.new(|_| Disclosure::new("Notifications", true));
            let checkbox = cx.new(|cx| AgentCheckbox::new("Weekly digest", Default::default(), cx));
            let app = cx.to_async();
            let agent = create_agent(
                AgentOptions {
                    allow: Some(Rc::new(move |action| {
                        let granted = !deny_inner
                            || action.label != "Notifications"
                            || action.args == [json!(false)];
                        seen.borrow_mut().push(action);
                        if !granted && mode == "cancel" {
                            let wait = wait.take().unwrap();
                            return app.spawn(async move |_| wait.await.unwrap_or(false));
                        }
                        Task::ready(granted)
                    })),
                    ..Default::default()
                },
                cx,
            );
            let (outer_ref, inner_ref, checkbox_ref) = agent.entity().update(cx, |a, cx| {
                let outer_ref = a.track(&outer, Access::Interactive, cx);
                let inner_ref = a.track(&inner, Access::Interactive, cx);
                let check_ref = a.track(&checkbox, Access::Interactive, cx);
                a.place_behind(&inner_ref, &outer_ref, json!(true), "Settings", cx)
                    .unwrap();
                a.place_behind(&check_ref, &inner_ref, json!(true), "Notifications", cx)
                    .unwrap();
                (outer_ref, inner_ref, check_ref)
            });
            let history = create_history(
                &agent,
                HistoryOptions {
                    keys: vec!["checked".into()],
                    ..Default::default()
                },
                cx,
            );

            agent
                .act(
                    &[AgentStep {
                        r#ref: checkbox_ref.clone(),
                        action: "setChecked".into(),
                        args: vec![json!(true)],
                    }],
                    cx,
                )
                .unwrap();
            let close = |target| AgentStep {
                r#ref: target,
                action: "setOpen".into(),
                args: vec![json!(false)],
            };
            agent
                .act(&[close(inner_ref), close(outer_ref)], cx)
                .unwrap();
            (outer, inner, checkbox, history, checkbox_ref)
        });

        approvals.borrow_mut().clear();
        let initial = history.update(app, |h, cx| {
            assert_eq!(h.position(), 1);
            assert!(!outer.read(cx).is_open());
            assert!(!inner.read(cx).is_open());
            assert_eq!(checkbox.read(cx).checked(), CheckedState::Checked);
            assert_eq!(h.entries().len(), 1);
            h.entries()[0].clone()
        });
        let seek = history.update(app, |h, cx| h.seek(0, cx));
        let failed = if mode == "cancel" {
            app.run_until_parked();
            assert!(!answer.is_canceled());
            drop(seek);
            app.run_until_parked();
            assert!(answer.is_canceled());
            Vec::new()
        } else {
            seek.await
        };
        let approvals = approvals.borrow();
        let labels = approvals
            .iter()
            .map(|action| action.label.as_str())
            .collect::<Vec<_>>();
        if deny_inner {
            assert_eq!(labels, ["Settings", "Notifications"]);
            if mode == "deny" {
                assert_eq!(failed.len(), 1, "{failed:?}");
                assert_eq!(failed[0].r#ref, checkbox_ref);
                assert_eq!(failed[0].key.as_deref(), Some("checked"));
                assert_eq!(failed[0].value, false);
            }
        } else {
            assert_eq!(labels, ["Settings", "Notifications", "Weekly digest"]);
            assert_eq!(approvals[2].action, "setChecked");
            assert_eq!(approvals[2].args, [json!(false)]);
            assert!(failed.is_empty(), "{failed:?}");
        }

        history.update(app, |h, cx| {
            assert!(outer.read(cx).is_open());
            assert_eq!(inner.read(cx).is_open(), !deny_inner);
            assert_eq!(
                checkbox.read(cx).checked(),
                if deny_inner {
                    CheckedState::Checked
                } else {
                    CheckedState::Unchecked
                }
            );
            assert_eq!(h.position(), usize::from(deny_inner));
            assert_eq!(h.entries(), [initial]);
        });
    }
}
