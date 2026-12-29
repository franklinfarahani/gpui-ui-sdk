use super::*;
use gpui::{Context, IntoElement, ParentElement, Render, Window, div};
use gpui_ui_sdk::{
    input::TextAgentBinding,
    kernel::ChangeSource,
    otp_input::{OTPInputController, OtpInput, OtpInputControl},
    page::{AgentStep, HistoryOptions, create_agent, create_history},
    password_input::{PasswordInput, PasswordInputControl, PasswordInputController},
};

#[derive(Default)]
struct Credentials {
    password: PasswordInputController,
    otp: OTPInputController,
}

impl Render for Credentials {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(
                PasswordInput::new()
                    .controller(&self.password)
                    .child(PasswordInputControl::new()),
            )
            .child(
                OtpInput::new()
                    .controller(&self.otp)
                    .child(OtpInputControl::new()),
            )
    }
}

#[gpui::test]
async fn page_history_redacts_filled_password_and_otp_edits_and_refuses_undo(
    app: &mut TestAppContext,
) {
    for (is_password, initial, external, requested) in [
        (true, "initial-secret", "changed-secret", "new-secret"),
        (false, "123456", "234567", "345678"),
    ] {
        let (view, cx) = app.add_window_view(|_, _| Credentials::default());
        gpui_ui_sdk::testing::settle(cx);
        let (password, otp) = view.read_with(cx, |v, _| (v.password.clone(), v.otp.clone()));
        let set_value = |value, window: &mut Window, cx: &mut gpui::App| {
            if is_password {
                password.set_value(value, Default::default(), window, cx)
            } else {
                otp.set_value(value, Default::default(), cx)
            }
        };
        let value = || {
            if is_password {
                password.get_value()
            } else {
                otp.get_value()
            }
        };

        let (agent, _binding, history, target) = cx.update(|window, cx| {
            assert!(set_value(initial, window, cx));
            assert_eq!(value().as_ref(), initial);
            let binding = cx.new(|_| {
                if is_password {
                    TextAgentBinding::password_input("Credential", password.clone(), window)
                } else {
                    TextAgentBinding::otp_input("Credential", otp.clone(), window)
                }
            });
            let agent = create_agent(Default::default(), cx);
            let target = agent
                .entity()
                .update(cx, |a, cx| a.track(&binding, Access::Interactive, cx));
            let history = create_history(&agent, HistoryOptions::default(), cx);
            assert!(set_value(external, window, cx));
            assert_eq!(value().as_ref(), external);
            (agent, binding, history, target)
        });
        let result = cx
            .update(|window, cx| {
                agent.act_in(
                    &[AgentStep {
                        r#ref: target.clone(),
                        action: "setValue".into(),
                        args: vec![json!(requested)],
                    }],
                    Default::default(),
                    window,
                    cx,
                )
            })
            .await;
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(value().as_ref(), requested);

        history.read_with(cx, |h, _| {
            assert_eq!(h.position(), 2);
            assert_eq!(h.entries().len(), 2);
            for (entry, origin) in h
                .entries()
                .iter()
                .zip([ChangeSource::Programmatic, ChangeSource::Agent])
            {
                assert_eq!(entry.r#ref, target);
                assert_eq!(entry.key, "value");
                assert_eq!(entry.previous, "[redacted]");
                assert_eq!(entry.value, "[redacted]");
                assert!(entry.redacted);
                assert_eq!(entry.source, origin);
            }
        });

        let failed = history
            .update(cx, |h, cx| h.undo_source(ChangeSource::Agent, cx))
            .await;
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].r#ref, target);
        assert_eq!(failed[0].key.as_deref(), Some("value"));
        assert_eq!(failed[0].value, "[redacted]");
        assert_eq!(value().as_ref(), requested);
        history.read_with(cx, |h, _| {
            assert_eq!(h.position(), 2);
            assert!(h.entries().iter().all(|entry| !entry.reverted));
        });
    }
}

#[gpui::test]
fn mounted_password_and_code_keyboard_requests_stay_private(app: &mut TestAppContext) {
    let (view, cx) = app.add_window_view(|_, _| Credentials::default());
    gpui_ui_sdk::testing::settle(cx);
    let (password, otp) = view.read_with(cx, |v, _| (v.password.clone(), v.otp.clone()));
    let (history, _bindings) = cx.update(|window, cx| {
        window.activate_window();
        let page = create_agent(Default::default(), cx);
        let bindings = [
            cx.new(|_| TextAgentBinding::password_input("Password", password.clone(), window)),
            cx.new(|_| TextAgentBinding::otp_input("Code", otp.clone(), window)),
        ];
        page.entity().update(cx, |a, cx| {
            for b in &bindings {
                a.track(b, Access::Interactive, cx);
            }
        });
        password.focus(window, cx);
        (create_history(&page, Default::default(), cx), bindings)
    });
    cx.simulate_input("abc");
    cx.run_until_parked();
    assert_eq!(password.get_value().as_ref(), "abc");
    cx.update(|window, cx| otp.focus(window, cx));
    cx.simulate_input("2");
    cx.run_until_parked();
    assert_eq!(otp.get_value().as_ref(), "2");
    history.read_with(cx, |h, _| {
        assert_eq!(h.entries().len(), 2);
        for (e, label) in h.entries().iter().zip(["Password", "Code"]) {
            assert_eq!(e.label, label);
            assert_eq!(e.source, ChangeSource::Keyboard);
            assert_eq!(e.reason, "input-change");
            assert!(e.redacted);
            assert_eq!(e.previous, "[redacted]");
            assert_eq!(e.value, "[redacted]");
        }
    });
}

#[gpui::test]
fn custom_credential_bindings_redact_mixed_case_kinds_and_keep_host_restrictions(
    cx: &mut TestAppContext,
) {
    const HELD: &str = "credential-sentinel";
    for (kind, access) in [
        ("PassWord", Access::Interactive),
        ("password-input", Access::Interactive),
        ("OTP-Input", Access::Confirm("Approve code".into())),
        ("PASSWORD-INPUT", Access::ReadOnly),
        ("otp-input", Access::Secret),
    ] {
        let secret = access == Access::Secret;
        let writable = !matches!(access, Access::Secret | Access::ReadOnly);
        let confirmed = matches!(access, Access::Confirm(_));
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = events.clone();
        let (page, field, history, id, _watch) = cx.update(|cx| {
            let page = create_agent(Default::default(), cx);
            let field = cx.new(|_| json!(""));
            let id = page.entity().update(cx, |a, cx| {
                a.bind(
                    &field,
                    (kind, "Sign in"),
                    access,
                    move |value| {
                        assert!(!secret);
                        let mut state = State::writable(value.clone());
                        state.properties.insert("hint".into(), json!(HELD));
                        state.items = vec![HELD.into()];
                        state
                    },
                    |value, _, args, cx| {
                        if args[0] == "reject" {
                            return Err(HELD.into());
                        }
                        *value = args[0].clone();
                        cx.notify();
                        Ok(())
                    },
                    cx,
                )
            });
            let history = create_history(&page, Default::default(), cx);
            let watch = page.subscribe(move |event, _| seen.borrow_mut().push(event.clone()), cx);
            (page, field, history, id, watch)
        });
        field.update(cx, |value, cx| {
            *value = json!(HELD);
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|cx| {
            let screen = page.snapshot(cx);
            assert_eq!(screen.len(), 1);
            assert_eq!(screen[0].state["value"], "[redacted]", "{kind}");
            assert_eq!(screen[0].component, kind);
            assert_eq!(screen[0].actions.contains(&"setValue"), writable);
            assert_eq!(screen[0].confirm.is_some(), confirmed);
            assert!(!format!("{screen:?}").contains(HELD));
            let history = history.read(cx);
            if !secret {
                assert_eq!(events.borrow().len(), 1);
                assert_eq!(events.borrow()[0].value, "[redacted]");
                assert_eq!(events.borrow()[0].previous, "[redacted]");
                assert_eq!(history.entries()[0].previous, "[redacted]");
                assert_eq!(history.entries().len(), 1);
                assert!(history.entries()[0].redacted);
            }
            assert!(!format!("{:?}{:?}", events.borrow(), history.entries()).contains(HELD));
        });
        if !secret {
            field.update(cx, |value, cx| {
                *value = json!("");
                cx.notify();
            });
            cx.update(|cx| {
                assert_eq!(page.snapshot(cx)[0].state["value"], "");
                assert_eq!(events.borrow()[1].previous, "[redacted]");
                assert_eq!(events.borrow()[1].value, "[redacted]");
            });
            field.update(cx, |value, cx| {
                *value = json!(HELD);
                cx.notify();
            });
        }
        page.entity().update(cx, |a, cx| {
            assert!(a.act(&[step(&id, "expect", json!(HELD))], cx).is_err());
            let query = a.call("query", &json!({}), cx);
            assert!(!query.to_string().contains(HELD));
            let rejected = a
                .act_with(&[step(&id, "setValue", json!("reject"))], |_, _| true, cx)
                .unwrap_err();
            assert!(!rejected.message.contains(HELD));
            let edit = step(&id, "setValue", json!("replacement"));
            if confirmed {
                assert!(a.act(std::slice::from_ref(&edit), cx).is_err());
            }
            assert_eq!(a.act_with(&[edit], |_, _| true, cx).is_ok(), writable);
            assert_eq!(field.read(cx), if writable { "replacement" } else { HELD });
        });
        cx.update(|_| drop(field));
        cx.run_until_parked();
        cx.update(|cx| assert!(page.snapshot(cx).is_empty()));
    }
}
