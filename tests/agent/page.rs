use super::*;

#[gpui::test]
fn marked_toggle_requires_approval_when_released_by_another_toggle(cx: &mut TestAppContext) {
    use gpui::{IntoElement, ParentElement, Render, Window};
    use gpui_ui_sdk::{
        focus::Item,
        toggle::{
            Toggle, ToggleGroup, ToggleGroupAgentBinding, ToggleGroupOptions, ToggleOptions,
            create_toggle_group_controller,
        },
    };

    struct Status(ToggleGroupOptions);

    impl Render for Status {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            ToggleGroup::with_options(self.0.clone()).children(
                [
                    ("publish", "Publish", false),
                    ("draft", "Draft", false),
                    ("archived", "Archived", true),
                ]
                .map(|(value, label, disabled)| {
                    Toggle::with_options(ToggleOptions {
                        value: Some(value.into()),
                        disabled,
                        ..Default::default()
                    })
                    .child(label)
                }),
            )
        }
    }

    let controller = create_toggle_group_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        Status(ToggleGroupOptions {
            controller: Some(controller.clone()),
            default_value: vec!["publish".into()],
            ..Default::default()
        })
    });
    cx.run_until_parked();
    let binding = cx.new(|_| {
        ToggleGroupAgentBinding::new(
            "Status",
            controller.clone(),
            [
                ("publish", "Publish", false),
                ("draft", "Draft", false),
                ("archived", "Archived", true),
            ]
            .map(|(value, label, disabled)| {
                (
                    value.into(),
                    Item {
                        label: label.into(),
                        disabled,
                    },
                )
            }),
        )
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        let target = agent.track(&binding, Access::Interactive, cx);
        agent
            .confirm_item(
                &target,
                json!("publish"),
                Some("Unpublishes the post".into()),
                cx,
            )
            .unwrap();
        agent
    });
    registry.update(cx, |agent, cx| {
        let change = [step("Status", "toggle", json!("Draft"))];
        assert!(agent.act(&change, cx).is_err());
        let asked = std::cell::Cell::new(false);
        assert!(
            agent
                .act_with(
                    &change,
                    |info, _| {
                        assert_eq!(info.confirm.as_deref(), Some("Unpublishes the post"));
                        asked.set(true);
                        false
                    },
                    cx
                )
                .is_err()
        );
        assert!(asked.get());
        assert_eq!(
            controller.get_value(),
            vec![gpui::SharedString::from("publish")]
        );
        assert!(
            agent
                .act(&[step("Status", "toggle", json!("Archived"))], cx)
                .is_err()
        );
        assert_eq!(
            controller.get_value(),
            vec![gpui::SharedString::from("publish")]
        );
        agent
            .act_with(
                &change,
                |info, _| info.confirm.as_deref() == Some("Unpublishes the post"),
                cx,
            )
            .unwrap();
        assert_eq!(
            controller.get_value(),
            vec![gpui::SharedString::from("draft")]
        );
        agent.remove("@1", cx);
        let id = agent.track(&binding, Access::Redacted, cx);
        agent
            .confirm_item(&id, json!("draft"), Some("canary held draft".into()), cx)
            .unwrap();
        let asked = std::cell::Cell::new(false);
        let denied = agent
            .act_with(
                &[step("Status", "setValue", json!(["publish"]))],
                |info, _| {
                    assert_eq!(
                        info.confirm.as_deref(),
                        Some("This action affects a private marked control.")
                    );
                    assert!(info.state.items.is_empty());
                    assert_eq!(info.state.value, "[redacted]");
                    asked.set(true);
                    true
                },
                cx,
            )
            .unwrap_err();
        assert!(asked.get());
        assert!(denied.message.contains("has a disabled item"));
        assert_eq!(
            controller.get_value(),
            vec![gpui::SharedString::from("draft")]
        );
    });
}

#[gpui::test]
fn labeled_numeric_select_preserves_confirmation_and_disabled_state(cx: &mut TestAppContext) {
    let mut choices = numbered_choices(["Free", "Pro", "Team"]);
    choices[2].disabled = true;
    let (select, controller, cx) = picker(cx, "Plan", choices, Some(0), false);
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        let target = agent.track(&select, Access::Interactive, cx);
        agent
            .confirm_item(&target, json!(1), Some("Monthly charge".into()), cx)
            .unwrap();
        agent
    });
    registry.update(cx, |agent, cx| {
        let select_pro = [step("Plan", "setValue", json!("Pro"))];
        assert!(agent.act(&select_pro, cx).is_err());
        assert!(
            agent
                .act(&[step("Plan", "setValue", json!("Team"))], cx)
                .is_err()
        );
        assert_eq!(controller.get_value().unwrap().value, json!(0));
        agent
            .act_with(
                &select_pro,
                |info, _| info.confirm.as_deref() == Some("Monthly charge"),
                cx,
            )
            .unwrap();
        assert_eq!(controller.get_value().unwrap().value, json!(1));
    });
}

#[gpui::test]
fn agent_accepts_held_and_custom_combobox_values_but_respects_disabled_rows(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        agent::Control,
        combobox::{Combobox, ComboboxOptions, ComboboxSelection},
        lists::ListItem,
    };
    let combos = [("Fixed", false), ("Free", true), ("Empty", true)].map(|(name, custom)| {
        cx.new(|cx| {
            let mut options = ComboboxOptions::default();
            if name != "Empty" {
                options =
                    options.items(std::rc::Rc::from([ListItem::new("closed", "Unavailable")
                        .disabled(true)
                        .into()]));
            }
            options.label = Some(name.into());
            options.allow_custom_value = custom;
            options.default_value = Some(ComboboxSelection::Single(Some("retired".into())));
            Combobox::new(options, cx)
        })
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        for combo in &combos {
            agent.track(combo, Access::Interactive, cx);
        }
        agent
    });
    registry.update(cx, |agent, cx| {
        for label in ["Fixed", "Free", "Empty"] {
            agent
                .act(&[step(label, "setValue", json!("retired"))], cx)
                .unwrap();
            if label != "Empty" {
                for key in ["closed", "Unavailable"] {
                    assert!(
                        agent
                            .act(&[step(label, "setValue", json!(key))], cx)
                            .is_err()
                    );
                }
            }
            let result = agent.act(&[step(label, "setValue", json!("custom"))], cx);
            assert_eq!(result.is_ok(), label != "Fixed", "{result:?}");
        }
        assert_eq!(combos[0].read(cx).inspect().value, "retired");
        for combo in &combos[1..] {
            assert_eq!(combo.read(cx).inspect().value, "custom");
        }
    });
}

#[gpui::test]
async fn page_number_commits_preserve_the_history_callers_source(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        kernel::{ChangeSource, with_source},
        page::{create_agent, create_history},
    };
    use std::{cell::RefCell, rc::Rc};
    type Commits = Rc<RefCell<Vec<(Option<f64>, ChangeSource)>>>;
    struct Form(NumberForm, Commits);
    impl gpui::Render for Form {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let events = self.1.clone();
            self.0.element(cx).on_value_commit(move |value, details| {
                events.borrow_mut().push((value, details.source))
            })
        }
    }
    let commits = Commits::default();
    let (view, cx) =
        cx.add_window_view(|_, _| Form(NumberForm::new("Volume", 1., false), commits.clone()));
    cx.run_until_parked();
    let binding = view.read_with(cx, |view, _| view.0.binding());
    let (page, history) = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        page.entity().update(cx, |agent, cx| {
            agent.track(&binding, Access::Interactive, cx)
        });
        let history = create_history(&page, Default::default(), cx);
        (page, history)
    });
    page.entity().update(cx, |agent, cx| {
        assert!(
            agent
                .act(&[step("Volume", "setValue", json!("1,000"))], cx)
                .is_err()
        );
        agent
            .act(&[step("Volume", "setValue", json!("1000"))], cx)
            .unwrap();
    });
    let seek = history.update(cx, |history, cx| {
        assert_eq!(history.entries().len(), 1);
        with_source(ChangeSource::Mouse, || history.seek(0, cx))
    });
    assert!(seek.await.is_empty());
    assert_eq!(
        *commits.borrow(),
        [
            (Some(1000.), ChangeSource::Agent),
            (Some(1.), ChangeSource::Mouse)
        ]
    );
    assert_eq!(history.read_with(cx, |h, _| h.entries().len()), 1);
}

#[gpui::test]
fn missing_targets_report_only_public_closed_labels_and_remaining_steps(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let panel = cx.new(|_| Disclosure::new("Delivery", false));
    let fields = ["Ready", "Postal mail", "Private address", "Admin only"]
        .map(|label| cx.new(|cx| AgentSwitch::new(label, Default::default(), cx)));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        let parent = agent.track(&panel, Access::Interactive, cx);
        agent.track(&fields[0], Access::Interactive, cx);
        for (field, access) in fields[1..].iter().zip([
            Access::Interactive,
            Access::Secret,
            Access::Confirm("Approve".into()),
        ]) {
            let id = agent.track(field, access, cx);
            agent
                .place_behind(&id, &parent, json!(true), "Shipping", cx)
                .unwrap();
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        let set = |name| json!({"ref":name,"action":"setChecked","args":[true]});
        let steps = [set("Ready"), set("Wrong"), set("Postal mail"), set("Ready")];
        let out = agent.call("act", &json!({"steps":steps}), cx);
        let message = out["error"]["message"].as_str().unwrap();
        assert!(message.contains("Shipping: Postal mail"), "{out}");
        assert!(!message.contains("Private address") && !message.contains("Admin only"));
        assert!(message.contains("steps before this one stay done"));
        assert!(message.contains("3 steps in one call"));
        assert!(fields[0].read(cx).checked());
        assert!(!panel.read(cx).is_open());
        let steps = [
            set("Delivery > Postal mail"),
            json!({"ref":"Postal mail","action":"press"}),
        ];
        let result = agent.call("act", &json!({"steps":steps}), cx);
        assert!(fields[1].read(cx).checked());
        assert_eq!(result["error"]["step"], 1);
        assert!(!result.to_string().contains("Behind what is closed"));
        agent
            .act(
                &[step(
                    "collapsible > Postal mail",
                    "setChecked",
                    json!(false),
                )],
                cx,
            )
            .unwrap();
    });
}

#[gpui::test]
fn native_page_lists_only_useful_controls_and_preserves_custom_arguments(cx: &mut TestAppContext) {
    let empty = cx.new(|_| ());
    let dashboard = cx.new(|_| Vec::<Value>::new());
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        for identity in [("separator", "Line"), ("decoration", "")] {
            agent.bind(
                &empty,
                identity,
                Access::Interactive,
                |_| State::default(),
                |_, _, _, _| unreachable!(),
                cx,
            );
        }
        agent.bind(
            &dashboard,
            ("chart", "Revenue"),
            Access::Interactive,
            |_| State {
                items: vec!["Annual".into(), "Quarterly".into()],
                actions: vec!["plot"],
                ..Default::default()
            },
            |data, _, args, cx| {
                *data = args.to_vec();
                cx.notify();
                Ok(())
            },
            cx,
        );
        agent
    });
    registry.update(cx, |agent, cx| {
        assert_eq!(agent.snapshot(cx).len(), 1);
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot.as_array().unwrap().len(), 1);
        assert_eq!(snapshot[0]["component"], "chart");
        assert!(snapshot[0].get("source").is_none());
        assert_eq!(snapshot[0]["items"][1]["label"], "Quarterly");
        let query = agent.call("query", &json!({"text":"Annual"}), cx);
        assert_eq!(query[0]["label"], "Revenue");
        assert_eq!(query[0]["items"].as_array().unwrap().len(), 1);
        assert!(
            agent
                .act(&[step("Revenue", "setValue", json!("Annual"))], cx)
                .is_err()
        );
        assert!(dashboard.read(cx).is_empty());
        let args = vec![json!("Annual"), json!({"include":[true,null,42]})];
        agent
            .act(
                &[AgentStep {
                    r#ref: "Revenue".into(),
                    action: "plot".into(),
                    args: args.clone(),
                }],
                cx,
            )
            .unwrap();
        assert_eq!(*dashboard.read(cx), args);
        agent.place(snapshot[0]["ref"].as_str().unwrap(), "Reports", false, cx);
        assert!(agent.snapshot(cx).is_empty());
        agent.place(snapshot[0]["ref"].as_str().unwrap(), "Reports", true, cx);
        assert_eq!(agent.snapshot(cx).len(), 1);
    });
}

#[gpui::test]
fn agent_pagination_takes_numeric_text_and_acknowledges_the_current_page(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        kernel::define_primitive,
        pagination::{PaginationApi, PaginationOptions},
    };
    let pages = cx.new(|_| {
        define_primitive::<PaginationApi>().create(
            "orders",
            PaginationOptions {
                total: Some(95),
                page_size: Some(20),
                ..Default::default()
            },
        )
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&pages, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        for value in [json!("3"), json!(3)] {
            agent.act(&[step("orders", "setPage", value)], cx).unwrap();
            assert_eq!(pages.read(cx).get_page(), 3);
        }
        for bad in [json!(0), json!("10"), json!("3.1")] {
            assert!(agent.act(&[step("orders", "setPage", bad)], cx).is_err());
        }
        assert_eq!(pages.read(cx).get_page(), 3);
    });
}

#[gpui::test]
fn agent_autocomplete_edits_free_text_even_when_the_suggestion_is_disabled(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        autocomplete::{Autocomplete, AutocompleteOptions},
        lists::ListItem,
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        Autocomplete::new(
            AutocompleteOptions {
                label: Some("Fruit".into()),
                items: std::rc::Rc::from([ListItem::new("pear", "Pear").disabled(true).into()]),
                ..Default::default()
            },
            cx,
        )
    });
    cx.run_until_parked();
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&view, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let clear = AgentStep {
            r#ref: "Fruit".into(),
            action: "clear".into(),
            args: vec![],
        };
        agent
            .act(
                &[
                    clear.clone(),
                    step("Fruit", "setValue", json!("Pear")),
                    step("Fruit", "setValue", json!("Pear")),
                ],
                cx,
            )
            .unwrap();
        assert_eq!(view.read(cx).get_value(cx).as_str(), "Pear");
        agent.act(&[clear.clone(), clear], cx).unwrap();
        assert!(view.read(cx).get_value(cx).is_empty());
    });
}

#[gpui::test]
fn closed_rows_keep_their_refs_and_sample_three_distinct_rows(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let panel = cx.new(|_| Disclosure::new("Team", false));
    let fields = (0..8)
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
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        let parent = agent.track(&panel, Access::Interactive, cx);
        for (i, field) in fields.iter().enumerate() {
            let id = agent.track_in_row(field, Access::Interactive, &format!("Row {}", i / 2), cx);
            agent
                .place_behind(&id, &parent, json!(true), "Team", cx)
                .unwrap();
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        let results = agent.call("query", &json!({"closed":true}), cx);
        let rows = results
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["offPage"] == true)
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 6);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row["row"], format!("Row {}", i / 2));
            assert_eq!(row["section"], "Team");
            assert_eq!(row["ref"], format!("@{}", i + 2));
        }
        assert!(!panel.read(cx).is_open());
        // The same route can acquire a confirmation after discovery.
        agent
            .confirm_item("Team", json!(true), Some("Team access".into()), cx)
            .unwrap();
        let guarded = agent.call("query", &json!({"closed":true}), cx);
        assert!(!guarded.to_string().contains("Row 0"));
        let action = step(rows[0]["ref"].as_str().unwrap(), "setChecked", json!(true));
        assert!(agent.act(&[action], cx).is_err());
        assert!(!panel.read(cx).is_open());
        assert!(!fields[0].read(cx).checked());
    });
}

#[gpui::test]
fn long_list_warnings_follow_numeric_keys_through_refusal_and_approval(cx: &mut TestAppContext) {
    let selection = cx.new(|_| json!([]));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.bind(
            &selection,
            ("select", "Project"),
            Access::Confirm("Choose".into()),
            |value| {
                let mut state = State::writable(value.clone());
                state.items = (1..=12)
                    .map(|i| match i {
                        9 | 10 => "Duplicate".to_owned(),
                        11 => "3".to_owned(),
                        12 => "2".to_owned(),
                        _ => format!("Project {i}"),
                    })
                    .collect();
                state.choice_labels = Some(
                    state
                        .items
                        .iter()
                        .enumerate()
                        .map(|(index, label)| (json!(index + 1), label.clone()))
                        .collect(),
                );
                state.properties.insert("multiple".into(), json!(true));
                state
            },
            |value, _, args, cx| {
                *value = args[0].clone();
                cx.notify();
                Ok(())
            },
            cx,
        );
        agent
    });
    agent.update(cx, |agent, cx| {
        assert_eq!(agent.call("snapshot", &json!({}), cx)[0]["more"], 12);
        let steps = json!({"steps":[{"ref":"Project","action":"setValue","args":[["2","3"]]}]});
        let failed = agent.call("act", &steps, cx);
        let message = failed["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("Needs a person")
                && message.contains("Project 2")
                && message.contains("Project 3"),
            "{failed}"
        );
        assert_eq!(selection.read(cx), &json!([]));
        let approved = agent.call_with("act", &steps, |_, _| true, cx);
        assert_eq!(approved["ok"], true, "{approved}");
        let warning = approved["steps"][0]["warning"].as_str().unwrap();
        assert!(warning.contains("value 12") && warning.contains("value 11"));
        assert_eq!(selection.read(cx), &json!([2, 3]));
        let error = agent
            .act(&[step("Project", "setValue", json!("Duplicate"))], cx)
            .unwrap_err();
        assert!(error.message.contains("9, 10"));
    });
}

#[gpui::test]
fn inactive_public_refs_expire_after_five_hundred_distinct_labels(cx: &mut TestAppContext) {
    let agent = cx.new(|_| Agent::default());
    let register = |i, cx: &mut TestAppContext| {
        let view = cx.new(|_| false);
        let id = agent.update(cx, |agent, cx| {
            let id = agent.bind(
                &view,
                ("switch", &format!("Field {i}")),
                Access::Interactive,
                |v| State::writable(*v),
                |_, _, _, _| unreachable!(),
                cx,
            );
            assert_eq!(agent.snapshot(cx).len(), 1);
            id
        });
        drop(view);
        cx.run_until_parked();
        id
    };
    let ids: Vec<_> = (0..=500).map(|i| register(i, cx)).collect();
    assert_eq!(register(1, cx), ids[1]);
    assert_ne!(register(0, cx), ids[0]);
}

#[gpui::test]
fn agent_resolves_multiple_combobox_labels_and_atomic_disabled_arrays(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::Control,
        combobox::{Combobox, ComboboxOptions},
        lists::ListItem,
    };

    let (combo, cx) = cx.add_window_view(|_, cx| {
        let mut options = ComboboxOptions::default().items(std::rc::Rc::from([
            ListItem::new("theo", "Theo Ng").into(),
            ListItem::new("ana", "Ana Silva").into(),
            ListItem::new("lee", "Lee Park").disabled(true).into(),
        ]));
        options.label = Some("People".into());
        options.multiple = true;
        Combobox::new(options, cx)
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&combo, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        for (input, selected) in [
            (json!(["Theo Ng", "Ana Silva"]), json!(["theo", "ana"])),
            (json!("Ana Silva"), json!(["ana"])),
            (json!("theo"), json!(["theo"])),
        ] {
            agent.act(&[step("People", "setValue", input)], cx).unwrap();
            assert_eq!(combo.read(cx).inspect().value, selected);
        }
        assert!(
            agent
                .act(
                    &[step("People", "setValue", json!(["ana", "Lee Park"]))],
                    cx
                )
                .is_err()
        );
        assert_eq!(combo.read(cx).inspect().value, json!(["theo"]));
        assert!(!combo.read(cx).is_open());
    });
    combo.update_in(cx, |combo, window, cx| {
        combo.set_items(
            std::rc::Rc::from([ListItem::new("lee", "Lee Park").into()]),
            window,
            cx,
        );
    });
    registry.update(cx, |agent, cx| {
        agent
            .act(&[step("People", "setValue", json!("Lee Park"))], cx)
            .unwrap();
        assert_eq!(combo.read(cx).inspect().value, json!(["lee"]));
    });
}

#[gpui::test]
fn agent_refuses_unknown_options_in_empty_single_and_multiple_lists(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::Control,
        combobox::{Combobox, ComboboxOptions},
    };

    let (select, _, cx) = picker(cx, "Plan", vec![], None, false);
    let combos = [("Region", false), ("Stops", true)].map(|(label, multiple)| {
        cx.new(|cx| {
            let mut options = ComboboxOptions::default();
            options.label = Some(label.into());
            options.multiple = multiple;
            Combobox::new(options, cx)
        })
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&select, Access::Interactive, cx);
        for combo in &combos {
            agent.track(combo, Access::Interactive, cx);
        }
        agent
    });
    registry.update(cx, |agent, cx| {
        for (label, proposed) in [
            ("Region", json!("Tokyo")),
            ("Stops", json!(["tok"])),
            ("Plan", json!("Pro")),
        ] {
            assert!(agent.act(&[step(label, "setValue", proposed)], cx).is_err());
        }
        assert_eq!(select.read(cx).inspect().value, Value::Null);
        assert_eq!(combos[0].read(cx).inspect().value, Value::Null);
        assert_eq!(combos[1].read(cx).inspect().value, json!([]));
    });
}

#[gpui::test]
fn agent_refuses_malformed_slider_values_before_notifying_the_owner(cx: &mut TestAppContext) {
    let changed = std::rc::Rc::new(std::cell::Cell::new(false));
    let slider = |cx: &mut gpui::App, label, value| {
        let changed = changed.clone();
        cx.new(|cx| {
            SliderBinding::new(
                label,
                SliderOptions {
                    default_value: Some(value),
                    on_value_change: Some(std::rc::Rc::new(move |_, _| changed.set(true))),
                    ..Default::default()
                },
                |s| s,
                cx,
            )
        })
    };
    let volume = cx.update(|cx| slider(cx, "Volume", 50.0.into()));
    let price = cx.update(|cx| slider(cx, "Price", [2., 6.].into()));
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&volume, Access::Interactive, cx);
        agent.track(&price, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        for (label, input) in [
            ("Volume", json!({})),
            ("Volume", json!(true)),
            ("Volume", json!([])),
            ("Volume", json!("NaN")),
            ("Price", json!(["a", "b"])),
            ("Price", json!([3])),
            ("Price", json!(3)),
            ("Price", json!([1, 3, 5])),
        ] {
            assert!(agent.act(&[step(label, "setValue", input)], cx).is_err());
        }
        assert_eq!(volume.read(cx).get_value().as_ref(), &[50.0]);
        assert_eq!(price.read(cx).get_value().as_ref(), &[2.0, 6.0]);
        assert!(!changed.get());
    });
}

#[gpui::test]
fn agent_snapshot_and_checkbox_steps_share_the_native_contract(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentCheckbox, forms::CheckedState};

    let terms = cx.new(|cx| AgentCheckbox::new("Résumé terms", Default::default(), cx));
    let _spare = cx.new(|cx| AgentCheckbox::new("Spare", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&terms, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let page = agent.call("snapshot", &json!({}), cx);
        assert_eq!(page.as_array().unwrap().len(), 1);
        assert_eq!(page[0]["component"], "checkbox");
        assert_eq!(page[0]["label"], "Résumé terms");
        assert_eq!(page[0]["checked"], false);
        let actions = page[0]["actions"].as_array().unwrap();
        assert!(actions.contains(&json!("setChecked")));
        assert!(!actions.contains(&json!("focus")));

        for (request, field) in [
            (json!({"action":"press"}), "ref"),
            (json!({"ref":"Résumé terms"}), "action"),
        ] {
            let result = agent.call("act", &json!({"steps":[request]}), cx);
            assert_eq!(result["ok"], false);
            assert_eq!(result["error"]["step"], 0);
            let message = result["error"]["message"].as_str().unwrap();
            assert!(message.contains(field), "{message}");
            assert!(message.contains("No step ran"), "{message}");
        }
        assert!(
            agent
                .act(&[step("RESUME TERMS", "setChecked", json!("yes"))], cx)
                .is_err()
        );
        assert_eq!(terms.read(cx).checked(), CheckedState::Unchecked);
        agent
            .act(&[step("RESUME TERMS", "setChecked", json!(true))], cx)
            .unwrap();
        assert_eq!(terms.read(cx).checked(), CheckedState::Checked);
    });
}

#[test]
fn native_host_agent_tools_advertise_the_act_schema() {
    let tools = &*gpui_ui_sdk::page::AGENT_TOOLS;
    let tools = tools.as_array().unwrap();
    let names = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["act", "query", "snapshot"]);
    let schema = &tools[0]["inputSchema"];
    assert_eq!(schema["required"], json!(["steps"]));
    let step = &schema["properties"]["steps"]["items"];
    assert_eq!(step["required"], json!(["ref", "action"]));
    assert_eq!(step["properties"]["args"]["type"], "array");
}

#[gpui::test]
fn page_and_registry_accept_the_same_step_and_keep_the_wire_ref(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::AgentSwitch,
        page::{AgentStep, create_agent},
    };
    let page = cx.update(|cx| create_agent(Default::default(), cx));
    let field = cx.new(|cx| AgentSwitch::new("Updates", Default::default(), cx));
    let id = page
        .entity()
        .update(cx, |a, cx| a.track(&field, Access::Interactive, cx));
    let wire = json!({"ref":id,"action":"setChecked","args":[true]});
    let input: AgentStep = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&input).unwrap(), wire);
    let steps = [input];
    page.entity().update(cx, |a, cx| {
        let changes = a.act(&steps, cx).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].id, id);
        assert_eq!(changes[0].value, true);
    });
    cx.update(|cx| {
        assert!(page.act(&steps, cx).unwrap().is_empty());
        assert!(field.read(cx).checked());
    });
    let without_args: AgentStep =
        serde_json::from_value(json!({"ref":id,"action":"toggle"})).unwrap();
    assert!(without_args.args.is_empty());
    assert!(
        serde_json::from_value::<AgentStep>(json!({"ref":id,"target":"Other","action":"toggle"}))
            .is_err()
    );
}
