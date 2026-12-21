use super::*;
use gpui_ui_sdk::agent::{Observation, observe};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn act(agent: &mut Agent, steps: Value, cx: &mut gpui::Context<Agent>) -> Value {
    agent.call("act", &json!({"steps":steps}), cx)
}

#[gpui::test]
fn password_visibility_and_writes_never_expose_text_or_acknowledge_guesses(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::text::{PasswordEditor, TextInput};
    let (password, cx) =
        cx.add_window_view(|window, cx| PasswordEditor::new("Password", window, cx));
    let (pin, tax) = cx.update(|window, app| {
        let pin = app.new(|cx| {
            let mut pin = TextInput::new("PIN", window, cx).with_default_value("4821");
            pin.on_value_change(|_, details| details.cancel());
            pin
        });
        let tax = app.new(|cx| TextInput::new("Tax ID", window, cx));
        (pin, tax)
    });
    let list = cx.new(|_| false);
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(10);
        agent.track_editable_password(&password, "Password", cx);
        agent.track(&pin, Access::Redacted, cx);
        agent.track(&tax, Access::Redacted, cx);
        agent.bind(
            &list,
            ("select", "Plan"),
            Access::Redacted,
            |open| State {
                value: json!("private plan"),
                actions: vec!["setOpen"],
                items: vec!["private plan".into()],
                properties: [("open".into(), json!(*open))].into(),
                ..Default::default()
            },
            |value, _, args, cx| {
                *value = args[0].as_bool().unwrap();
                cx.notify();
                Ok(())
            },
            cx,
        );
        agent
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let _watch = cx.update(|_, app| {
        observe(
            &registry,
            Observation::Live,
            move |change, _| log.borrow_mut().push(change.clone()),
            app,
        )
    });
    registry.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[0]["visible"], false);
        assert_eq!(snapshot[2]["value"], "");
        assert_eq!(snapshot[3]["open"], false);
        let shown = act(
            agent,
            json!([
                {"ref":"Password","action":"setVisible","args":[true]},
                {"ref":"Plan","action":"setOpen","args":[true]}
            ]),
            cx,
        );
        assert_eq!(shown["ok"], true, "{shown}");
        assert_eq!(shown["steps"][0]["changes"][0]["key"], "visible");
        assert_eq!(shown["steps"][1]["changes"][0]["key"], "open");
        assert!(password.read(cx).is_revealed());
        let result = act(
            agent,
            json!([
                {"ref":"Password","action":"setValue","args":["swordfish"]},
                {"ref":"Tax ID","action":"setValue","args":["12-345"]}
            ]),
            cx,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(password.read(cx).value(), "swordfish");
        assert_eq!(tax.read(cx).value(), "12-345");
        assert_eq!(result["values"]["@3 Tax ID"], "[redacted]");
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[0]["visible"], true);
        assert_eq!(snapshot[0]["value"], "[redacted]");
        assert_eq!(snapshot[3]["open"], true);
        let check = act(
            agent,
            json!([{"ref":"Password","action":"expect","args":["swordfish"]}]),
            cx,
        );
        assert!(
            check["error"]["message"]
                .as_str()
                .unwrap()
                .contains("private")
        );
        let attempts = ["4821", "0000"].map(|guess| {
            act(
                agent,
                json!([{"ref":"PIN","action":"setValue","args":[guess]}]),
                cx,
            )
        });
        assert_eq!(attempts[0], attempts[1]);
        assert_eq!(pin.read(cx).value(), "4821");
        let query = agent.call("query", &json!({"closed":true}), cx);
        let told = format!("{result}{snapshot}{check}{query}{attempts:?}");
        for value in ["swordfish", "4821", "private plan", "12-345"] {
            assert!(!told.contains(value), "{told}");
        }
        assert_eq!(agent.history().1, 0);
    });
    cx.run_until_parked();
    assert!(!changes.borrow().is_empty());
    let seen = format!("{:?}", changes.borrow());
    assert!(!seen.contains("swordfish") && !seen.contains("12-345"));
}

#[gpui::test]
fn secret_group_replacements_recheck_every_disabled_member_and_never_disclose_held_keys(
    cx: &mut TestAppContext,
) {
    for (kind, multiple) in [
        ("checkbox-group", true),
        ("toggle-group", true),
        ("toggle-group", false),
    ] {
        let locked = Rc::new(Cell::new(true));
        let held = cx.new(|_| json!([]));
        let disabled = locked.clone();
        let registry = cx.new(|cx| {
            let mut a = Agent::default();
            for (label, access) in [
                ("Choices", Access::Redacted),
                ("Public", Access::Interactive),
            ] {
                let disabled = disabled.clone();
                a.bind(
                    &held,
                    (kind, label),
                    access,
                    move |value| State {
                        value: value.clone(),
                        actions: vec!["setValue"],
                        items: vec!["Private label".into(), "Public label".into()],
                        choice_labels: Some(vec![
                            (json!("private-key"), "Private label".into()),
                            (json!("public-key"), "Public label".into()),
                        ]),
                        properties: [
                            (
                                "disabledItems".into(),
                                if disabled.get() {
                                    json!(["private-key"])
                                } else {
                                    json!([])
                                },
                            ),
                            ("multiple".into(), json!(multiple)),
                            ("deselectable".into(), json!(multiple)),
                        ]
                        .into(),
                        ..Default::default()
                    },
                    |held, _, args, cx| {
                        *held = args[0].clone();
                        cx.notify();
                        Ok(())
                    },
                    cx,
                );
            }
            a
        });
        registry.update(cx, |a, cx| {
            for allow in [false, true] {
                for request in [json!([]), json!(["private-key"]), json!(["public-key"])] {
                    let mut messages = Vec::new();
                    for prior in [json!([]), json!(["private-key"]), json!(["public-key"])] {
                        held.update(cx, |v, _| *v = prior.clone());
                        let result = a.act_with(
                            &[step("Choices", "setValue", request.clone())],
                            |_, _| allow,
                            cx,
                        );
                        let error = result.unwrap_err().message;
                        assert!(!error.contains("Private label") && !error.contains("private-key"));
                        messages.push(error);
                        assert_eq!(*held.read(cx), prior);
                    }
                    assert!(messages.windows(2).all(|pair| pair[0] == pair[1]));
                }
            }
            held.update(cx, |v, _| *v = json!(["private-key"]));
            let public = a
                .act(&[step("Public", "setValue", json!([]))], cx)
                .unwrap_err();
            assert!(
                public.message.contains(if multiple {
                    "disabled now"
                } else {
                    "keeps one toggle"
                }),
                "{public:?}"
            );
            locked.set(false);
            let change = step("Choices", "setValue", json!(["public-key"]));
            a.act(std::slice::from_ref(&change), cx).unwrap();
            assert_eq!(*held.read(cx), json!(["public-key"]));
            let result = a.act_with(
                &[change],
                |info, _| {
                    assert_eq!(info.state.value, "[redacted]");
                    assert!(info.state.items.is_empty());
                    locked.set(true);
                    true
                },
                cx,
            );
            assert!(result.unwrap_err().message.contains("has a disabled item"));
            if !multiple {
                locked.set(false);
                let errors = [json!([]), json!(["private-key"])].map(|value| {
                    held.update(cx, |held, _| *held = value.clone());
                    let error = a
                        .act(&[step("Choices", "setValue", json!([]))], cx)
                        .unwrap_err();
                    assert_eq!(*held.read(cx), value);
                    error
                });
                assert_eq!(errors[0], errors[1]);
            }
        });
    }
}

#[gpui::test]
fn redacted_controls_mask_errors_and_only_commit_the_named_target(cx: &mut TestAppContext) {
    let [pin, seats, capacity] = std::array::from_fn(|_| cx.new(|_| json!(1)));
    let limit = Rc::new(RefCell::new(None));
    let commits = Rc::new(Cell::new(0));
    let target_commits = Rc::new(Cell::new(0));
    let registry = cx.new(|cx| {
        let owner = cx.weak_entity();
        let mut agent = Agent::default();
        for (field, name, access) in [
            (&pin, "Pin", Access::Redacted),
            (&seats, "Seats", Access::Interactive),
        ] {
            agent.bind(
                field,
                ("number-input", name),
                access,
                |v| State::writable(v.clone()),
                move |v, _, args, cx| {
                    *v = args[0].clone();
                    cx.notify();
                    Err(format!("{name} 4242 was refused"))
                },
                cx,
            );
        }
        let recorded = commits.clone();
        let other = limit.clone();
        let applied = target_commits.clone();
        agent.bind(
            &capacity,
            ("slider", "Capacity"),
            Access::Interactive,
            |v| State::writable(v.clone()),
            move |v, _, args, cx| {
                *v = args[0].clone();
                let next = json!(args[0].as_i64().unwrap() * 10);
                let field = cx.new(|_| json!(1));
                *other.borrow_mut() = Some(field.clone());
                let recorded = recorded.clone();
                let owner = owner.clone();
                // GPUI defers registration until the outer registry update ends.
                cx.defer(move |cx| {
                    owner
                        .update(cx, |a: &mut Agent, cx| {
                            a.bind(
                                &field,
                                ("number-input", "Limit"),
                                Access::Redacted,
                                |v| State::writable(v.clone()),
                                move |_, _, _, _| {
                                    recorded.set(recorded.get() + 1);
                                    Err("canary private commit".into())
                                },
                                cx,
                            );
                            field.update(cx, |v, cx| {
                                *v = next;
                                cx.notify();
                            });
                        })
                        .unwrap();
                });
                applied.set(applied.get() + 1);
                cx.notify();
                Ok(())
            },
            cx,
        );
        agent
    });
    registry.update(cx, |a, cx| {
        let change = |name| json!([{"ref":name,"action":"setValue","args":[2]}]);
        let secret = act(a, change("Pin"), cx);
        assert_eq!(secret["ok"], false);
        assert!(
            secret["error"]["message"]
                .as_str()
                .unwrap()
                .contains("[redacted]")
        );
        assert!(!secret.to_string().contains("4242"));
        assert_eq!(
            secret["error"]["message"],
            "The commit of Pin (@1) failed: [redacted]"
        );
        assert_eq!(pin.read(cx), 2);
        let public = act(a, change("Seats"), cx);
        assert_eq!(public["error"]["message"], "Seats 4242 was refused");
        assert_eq!(seats.read(cx), 2);
        let result = act(
            a,
            json!([{"ref":"Capacity","action":"setValue","args":[7]}]),
            cx,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert!(!result.to_string().contains("70"));
    });
    cx.run_until_parked();
    registry.update(cx, |a, cx| {
        assert_eq!(limit.borrow().as_ref().unwrap().read(cx), 70);
        assert_eq!(commits.get(), 0);
        assert_eq!(target_commits.get(), 1);
        assert_eq!(a.snapshot(cx).last().unwrap().state.value, "[redacted]");
    });
}

#[gpui::test]
async fn redacted_async_action_hides_failure_and_private_state(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::Control, button::AgentButton};
    struct Reveal;
    impl Control for Reveal {
        fn name(&self) -> (&str, &str) {
            ("button", "Reveal")
        }
        fn inspect(&self) -> State {
            State {
                actions: vec!["press"],
                properties: [("error".into(), json!("canary stored"))].into(),
                ..Default::default()
            }
        }
        fn apply(
            &mut self,
            _: &str,
            _: &[Value],
            _: &mut gpui::Context<Self>,
        ) -> Result<(), String> {
            unreachable!()
        }
        fn apply_in(
            &mut self,
            _: &str,
            _: &[Value],
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
            Ok(Some(gpui::Task::ready(Err("canary expired".into()))))
        }
    }
    let (_view, cx) = cx.add_window_view(|_, cx| AgentButton::new("Root", cx));
    let button = cx.new(|_| Reveal);
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&button, Access::Redacted, cx);
        agent
    });
    let pending = cx.update(|window, app| {
        registry.update(app, |a, cx| {
            a.call_in(
                "act",
                &json!({"steps":[{"ref":"Reveal","action":"press"}]}),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let result = pending.await;
    assert_eq!(result["ok"], false);
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("[redacted]")
    );
    assert!(!result.to_string().contains("canary"));
    registry.update(cx, |agent, cx| {
        assert!(
            !agent
                .call("snapshot", &json!({}), cx)
                .to_string()
                .contains("canary")
        )
    });
}

#[gpui::test]
fn redacted_number_at_the_limit_has_no_value_diagnostic(cx: &mut TestAppContext) {
    struct Number(NumberForm);
    impl gpui::Render for Number {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            self.0.element(cx).max(10.)
        }
    }
    let (form, cx) = cx.add_window_view(|_, _| Number(NumberForm::new("Limit", 10., false)));
    cx.run_until_parked();
    let number = form.read_with(cx, |n, _| n.0.binding());
    let registry = cx.new(|cx| {
        let mut a = Agent::default();
        a.track(&number, Access::Redacted, cx);
        a
    });
    registry.update(cx, |a, cx| {
        let result = act(a, json!([{"ref":"Limit","action":"increment"}]), cx);
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["steps"][0]["result"], false);
        assert!(!result.to_string().contains("10"));
        assert_eq!(number.read(cx).value(), Some(10.));
    });
}

// The advertised action sets of core/test/component-cases.ts at the port pin.
// Bind at the dispatch boundary so even a permissive host cannot bypass denial.
const COMPONENT_ACTIONS: &[(&str, &[&str])] = &[
    (
        "accordion",
        &["setValue", "open", "close", "toggle", "openAll", "closeAll"],
    ),
    ("autocomplete", &["setOpen", "setValue", "clear"]),
    ("button", &["press"]),
    ("calendar", &["setValue", "setMonth", "previous", "next"]),
    ("checkbox", &["setChecked"]),
    ("collapsible", &["setOpen", "press"]),
    ("combobox", &["setOpen", "setValue", "clear", "setQuery"]),
    (
        "date-picker",
        &[
            "setOpen", "setValue", "clear", "setMonth", "previous", "next",
        ],
    ),
    (
        "file-input",
        &["setValue", "addFiles", "removeFile", "clear", "open"],
    ),
    ("listbox", &["setValue", "clear", "selectAll"]),
    ("number-input", &["setValue", "increment", "decrement"]),
    ("otp-input", &["setValue", "clear"]),
    (
        "password-input",
        &["setValue", "clear", "setVisible", "toggleVisible"],
    ),
    ("radio", &["setValue"]),
    ("resizable", &["setLayout", "collapse", "expand"]),
    ("select", &["setOpen", "setValue", "clear", "setQuery"]),
    ("slider", &["setValue"]),
    ("switch", &["setChecked"]),
    ("toggle", &["setPressed"]),
    (
        "token-input",
        &["setValue", "insert", "removeToken", "clear"],
    ),
    ("toolbar", &["press"]),
    (
        "tree",
        &[
            "setExpanded",
            "expand",
            "collapse",
            "expandAll",
            "collapseAll",
            "setValue",
            "setChecked",
        ],
    ),
];

#[gpui::test]
fn refused_and_revoked_controls_never_dispatch_any_advertised_action(cx: &mut TestAppContext) {
    for &(kind, actions) in COMPONENT_ACTIONS {
        let field = cx.new(|_| false);
        let registry = cx.new(|cx| {
            let mut a = Agent::new(10);
            a.bind(
                &field,
                (kind, "Example"),
                Access::Interactive,
                move |value| State {
                    value: json!(value),
                    actions: actions.to_vec(),
                    items: vec!["Apple".into()],
                    choice_labels: Some(vec![(json!("a"), "Apple".into())]),
                    ..Default::default()
                },
                |v, _, _, cx| {
                    *v = true;
                    cx.notify();
                    Ok(())
                },
                cx,
            );
            a
        });
        registry.update(cx, |a, cx| {
            let before = a.snapshot(cx);
            let id = before[0].id.clone();
            for hidden in [false, true] {
                if hidden {
                    a.remove(&id, cx);
                    assert!(a.snapshot(cx).is_empty());
                    assert_eq!(
                        a.call("query", &json!({"closed":true,"kind":kind}), cx),
                        json!([])
                    );
                }
                for &action in actions {
                    let asked = Cell::new(false);
                    for target in ["Example", kind, &id] {
                        for args in [
                            vec![],
                            vec![json!(true)],
                            vec![json!([])],
                            vec![json!("Ada")],
                            vec![json!(1)],
                            vec![json!("a")],
                            vec![json!("Apple")],
                        ] {
                            let request = Step {
                                target: target.into(),
                                action: action.into(),
                                args,
                            };
                            let denied = a.act_with(
                                &[request],
                                |_, _| {
                                    asked.set(true);
                                    false
                                },
                                cx,
                            );
                            assert!(denied.is_err(), "{kind} {action}");
                        }
                    }
                    assert_eq!(asked.get(), !hidden, "{kind} {action}");
                }
                assert!(!field.read(cx));
                assert_eq!(a.history().1, 0);
                if !hidden {
                    assert_eq!(a.snapshot(cx), before);
                }
            }
        });
    }
}

#[gpui::test]
fn every_private_text_date_and_numeric_setter_hides_held_values_from_tools_and_observers(
    cx: &mut TestAppContext,
) {
    for (kind, canary) in [
        ("autocomplete", json!("zq7canary")),
        ("calendar", json!("2031-07-19")),
        ("date-picker", json!("2031-07-19")),
        ("number-input", json!(739146)),
        ("otp-input", json!("739146")),
        ("password-input", json!("zq7canary")),
        ("slider", json!(739146)),
        ("token-input", json!(["zq7canary"])),
    ] {
        let field = cx.new(|_| Value::Null);
        let registry = cx.new(|cx| {
            let mut a = Agent::new(10);
            a.bind(
                &field,
                (kind, "Account"),
                Access::Redacted,
                |value| State {
                    items: vec![value.to_string()],
                    properties: [("draft".into(), value.clone())].into(),
                    ..State::writable(value.clone())
                },
                |v, _, args, cx| {
                    *v = args[0].clone();
                    cx.notify();
                    Ok(())
                },
                cx,
            );
            a
        });
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let _watch = cx.update(|app| {
            observe(
                &registry,
                Observation::Live,
                move |change, _| log.borrow_mut().push(change.clone()),
                app,
            )
        });
        let mut told = registry.update(cx, |a, cx| {
            let result = act(
                a,
                json!([{"ref":"Account","action":"setValue","args":[canary]}]),
                cx,
            );
            assert_eq!(result["ok"], true, "{kind}: {result}");
            assert_eq!(*field.read(cx), canary);
            assert_eq!(a.history().1, 0);
            let query = a.call("query", &json!({"closed":true}), cx);
            let snapshot = a.call("snapshot", &json!({}), cx);
            format!("{result}{query}{snapshot}{:?}", a.snapshot(cx))
        });
        cx.run_until_parked();
        assert!(!seen.borrow().is_empty(), "{kind}");
        drop(field);
        cx.run_until_parked();
        let retired = registry.update(cx, |a, cx| a.call("query", &json!({"closed":true}), cx));
        assert_eq!(retired, json!([]));
        told.push_str(&format!("{:?}", seen.borrow()));
        for value in ["zq7canary", "2031-07-19", "739146"] {
            assert!(!told.contains(value), "{kind}: {told}");
        }
    }
}

#[gpui::test]
fn private_and_guarded_sections_stay_protected_across_all_page_tools(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{basic::Collapsible, checks::AgentSwitch};
    let panels = ["Advanced", "Danger zone", "Billing"]
        .map(|name| cx.new(|cx| Collapsible::new(name, false, |_, _| gpui::div(), cx)));
    let fields = [
        "Beta features",
        "Delete everything",
        "Auto renew",
        "Accept the terms",
        "Invoices",
    ]
    .map(|name| cx.new(|cx| AgentSwitch::new(name, Default::default(), cx)));
    let pin = cx.new(|_| json!("canary-pin"));
    let code = cx.new(|_| json!("kanary-secret"));
    let registry = cx.new(|cx| {
        let mut a = Agent::default();
        for (index, panel) in panels.iter().enumerate() {
            let owner = a.track(
                panel,
                if index == 0 {
                    Access::Interactive
                } else {
                    Access::Confirm("Approve first".into())
                },
                cx,
            );
            let id = a.track(&fields[index], Access::Interactive, cx);
            a.place_behind(&id, &owner, json!(true), "Settings", cx)
                .unwrap();
        }
        for field in &fields[3..] {
            a.track(field, Access::Interactive, cx);
        }
        for (field, label) in [(&pin, "Recovery code"), (&code, "Backup code")] {
            a.bind(
                field,
                ("input", label),
                Access::Redacted,
                |v| State::writable(v.clone()),
                |_, _, _, _| Err("kanary-error".into()),
                cx,
            );
        }
        a
    });
    registry.update(cx, |a, cx| {
        let mut told = vec![
            a.call("snapshot", &json!({}), cx),
            a.call("query", &json!({"closed":true}), cx),
        ];
        assert!(panels.iter().all(|p| !p.read(cx).is_open()));
        for (label, allowed) in [
            ("Accept the terms", true),
            ("Beta features", true),
            ("Delete everything", false),
            ("Nowhere", false),
            ("Auto renew", false),
            ("Invoices", true),
        ] {
            let result = act(
                a,
                json!([{"ref":label,"action":"setChecked","args":[true]}]),
                cx,
            );
            assert_eq!(result["ok"], allowed, "{result}");
            told.push(result);
        }
        for label in ["Danger zone", "Billing"] {
            let result = act(
                a,
                json!([{"ref":label,"action":"setOpen","args":[true]}]),
                cx,
            );
            assert!(
                result["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("Needs a person")
            );
            told.push(result);
        }
        for (label, action, error) in [
            ("Recovery code", "expect", "is private"),
            ("Backup code", "setValue", "failed: [redacted]"),
        ] {
            let result = act(a, json!([{"ref":label,"action":action,"args":[""]}]), cx);
            assert!(result["error"]["message"].as_str().unwrap().contains(error));
            told.push(result);
        }
        pin.update(cx, |v, cx| {
            *v = json!("canary-changed");
            cx.notify();
        });
        for query in [
            json!({"kind":"input"}),
            json!({"text":"draft"}),
            json!({"text":"code"}),
            json!({"closed":true}),
        ] {
            told.push(a.call("query", &query, cx));
        }
        told.push(a.call("snapshot", &json!({}), cx));
        let log = format!("{told:?}");
        assert!(!log.contains("canary") && !log.contains("kanary"));
        assert_eq!(
            panels.each_ref().map(|panel| panel.read(cx).is_open()),
            [true, false, false]
        );
        assert_eq!(
            fields.each_ref().map(|field| field.read(cx).checked()),
            [true, false, false, true, true]
        );
    });
}

#[gpui::test]
fn only_the_public_section_name_distinguishes_duplicate_actions(cx: &mut TestAppContext) {
    use gpui_ui_sdk::button::AgentButton;
    let buttons = [0, 1].map(|_| cx.new(|cx| AgentButton::new("Delete", cx)));
    let legend = cx.new(|_| json!("Card 4242"));
    for policy in [Access::Secret, Access::Redacted] {
        let registry = cx.new(|cx| {
            let mut a = Agent::default();
            let first = a.track(&buttons[0], Access::Interactive, cx);
            let second = a.track(&buttons[1], Access::Interactive, cx);
            a.place(&first, "Draft", true, cx);
            // Native sections have explicit public names. A private legend
            // cannot supply either an ancestor value or an inferred name.
            let parent = a.bind(
                &legend,
                ("input", "Legend"),
                policy,
                |v| State::writable(v.clone()),
                |_, _, _, _| Ok(()),
                cx,
            );
            assert!(
                a.place_behind(&second, &parent, json!(true), "Card 4242", cx)
                    .is_err()
            );
            a
        });
        registry.update(cx, |a, cx| {
            let result = a.call("query", &json!({"text":"Delete"}), cx);
            assert_eq!(result.as_array().unwrap().len(), 2);
            assert_eq!(result[0]["section"], "Draft");
            assert!(result[1].get("section").is_none());
            assert!(
                !a.call("snapshot", &json!({}), cx)
                    .to_string()
                    .contains("4242")
            );
        });
    }
}
