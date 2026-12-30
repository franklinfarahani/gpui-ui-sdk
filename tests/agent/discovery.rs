use super::*;
use gpui::{FocusHandle, Window, div};
use gpui_ui_sdk::select::{SelectInput, SelectModal};
use std::{cell::RefCell, future::ready, rc::Rc, time::Duration};

struct DiscoveryPage {
    select: SelectController,
    binding: gpui::Entity<SelectBinding>,
    outside: FocusHandle,
    opened: bool,
    data: bool,
    modal: bool,
    refuse: bool,
    veto_close: bool,
    late_mark: bool,
    requested: Rc<RefCell<Vec<bool>>>,
}

impl gpui::Render for DiscoveryPage {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::prelude::*;
        let owner = cx.weak_entity();
        let requested = self.requested.clone();
        let refuse = self.refuse;
        let veto_close = self.veto_close;
        let late = self.late_mark;
        let content = SelectContent::new().child(SelectInput::new("Search plans"));
        let content = if self.opened {
            content
                .child(SelectItem::new("").disabled(true).child("Choose a plan"))
                .child(SelectItem::new("free").child("Free plan"))
                .child(
                    SelectItem::new("pro")
                        .agent_confirm("Charges $20 a month")
                        .child("Pro plan"),
                )
        } else {
            content
        };
        let root = Select::new()
            .controller(&self.select)
            .when(self.data, |s| {
                s.items([
                    gpui_ui_sdk::lists::ListItem::new("", "Choose a plan").disabled(true),
                    gpui_ui_sdk::lists::ListItem::new("free", "Free plan"),
                    gpui_ui_sdk::lists::ListItem::new("pro", "Pro plan"),
                ])
            })
            .modal(if self.modal {
                SelectModal::Full
            } else {
                SelectModal::Off
            })
            .on_open_change(move |open, details, window, cx| {
                requested.borrow_mut().push(open);
                if refuse || (!open && veto_close) {
                    details.cancel();
                } else if late && open {
                    let owner = owner.clone();
                    window.defer(cx, move |_, cx| {
                        _ = owner.update(cx, |page, cx| {
                            page.opened = true;
                            cx.notify();
                        });
                    });
                } else {
                    _ = owner.update(cx, |page, cx| {
                        page.opened = open;
                        cx.notify();
                    });
                }
            })
            .child(
                SelectTrigger::new()
                    .aria_label("Plan")
                    .child(SelectValue::new()),
            )
            .child(content);
        div()
            .child(
                div()
                    .id("outside")
                    .track_focus(&self.outside)
                    .child("Other"),
            )
            .child(root)
    }
}

fn mount_discovery(
    cx: &mut TestAppContext,
    data: bool,
    modal: bool,
    refuse: bool,
    late_mark: bool,
) -> (
    gpui::Entity<DiscoveryPage>,
    gpui::Entity<Agent>,
    &mut gpui::VisualTestContext,
) {
    let select = SelectController::new();
    let (page, cx) = cx.add_window_view(|window, cx| DiscoveryPage {
        binding: cx.new(|cx| SelectBinding::new("Plan", &select, window, cx)),
        select,
        outside: cx.focus_handle(),
        opened: false,
        data,
        modal,
        refuse,
        veto_close: false,
        late_mark,
        requested: Rc::default(),
    });
    gpui_ui_sdk::testing::settle(cx);
    let binding = page.read_with(cx, |page, _| page.binding.clone());
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    (page, agent, cx)
}

fn choose(
    agent: &gpui::Entity<Agent>,
    cx: &mut gpui::VisualTestContext,
    choice: Value,
) -> gpui::Task<Value> {
    agent.update_in(cx, |agent, window, cx| {
        agent.call_in(
            "act",
            &json!({"steps":[{"ref":"Plan","action":"setValue","args":[choice]}]}),
            window,
            cx,
        )
    })
}

#[gpui::test]
async fn cancellation_closes_a_temporary_select_before_reporting_page_values(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::page::{AgentActOptions, create_agent};

    let (page, _agent, cx) = mount_discovery(cx, false, false, false, false);
    let binding = page.update_in(cx, |page, window, cx| {
        page.outside.focus(window, cx);
        page.binding.clone()
    });
    let bridge = cx.update(|_, cx| create_agent(Default::default(), cx));
    let id = bridge.entity().update(cx, |agent, cx| {
        agent.track(&binding, Access::Interactive, cx);
        // An independent control can observe the temporary popup through on_open_change.
        agent.bind(
            &page,
            ("input", "Popup visible"),
            Access::Interactive,
            |page| State::writable(json!(page.opened)),
            |_, _, _, _| unreachable!(),
            cx,
        )
    });
    let (cancel, signal) = futures_channel::oneshot::channel();
    let task = cx.update(|window, cx| {
        bridge.act_in(
            &[AgentStep {
                r#ref: "Plan".into(),
                action: "setValue".into(),
                args: vec![json!("Free plan")],
            }],
            AgentActOptions {
                signal: Some(signal),
            },
            window,
            cx,
        )
    });
    cx.run_until_parked();
    page.read_with(cx, |page, _| assert_eq!(*page.requested.borrow(), [true]));
    cancel.send(()).unwrap();
    let result = task.await;
    assert_eq!(result["ok"], false, "{result}");
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cancelled"),
        "{result}"
    );
    assert_eq!(
        result["values"][format!("{id} Popup visible")],
        false,
        "{result}"
    );
    page.update_in(cx, |page, window, _| {
        assert_eq!(*page.requested.borrow(), [true, false]);
        assert!(!page.select.is_open());
        assert!(page.select.get_value().is_none());
        assert!(page.outside.is_focused(window));
    });
    let retry = choose(bridge.entity(), cx, json!("Free plan")).await;
    assert_eq!(retry["ok"], true, "{retry}");
}

#[gpui::test]
async fn select_inspection_canonicalizes_then_checks_marks_without_leaving_focus(
    cx: &mut TestAppContext,
) {
    for (data, modal, late_mark) in [
        (false, false, false),
        (true, true, false),
        (false, true, true),
    ] {
        let (page, agent, cx) = mount_discovery(cx, data, modal, false, late_mark);
        if !late_mark {
            page.update_in(cx, |page, window, cx| page.outside.focus(window, cx));
        }
        let denied = choose(&agent, cx, json!("Pro plan")).await;
        assert_eq!(denied["ok"], false, "{denied}");
        assert!(
            denied["error"]["message"]
                .as_str()
                .unwrap()
                .contains("person"),
            "{denied}"
        );
        page.update_in(cx, |page, window, cx| {
            assert!(page.select.get_value().is_none());
            assert!(!page.select.is_open());
            if late_mark {
                assert!(window.focused(cx).is_none());
            } else {
                assert!(page.outside.is_focused(window));
            }
            assert_eq!(*page.requested.borrow(), [true, false]);
        });

        let free = choose(&agent, cx, json!("Free plan")).await;
        assert_eq!(free["ok"], true, "{free}");
        page.update_in(cx, |page, window, cx| {
            assert_eq!(page.select.get_value().as_deref(), Some("free"));
            assert!(!page.select.is_open());
            if late_mark {
                assert!(window.focused(cx).is_none());
            } else {
                assert!(page.outside.is_focused(window));
            }
        });
    }
}

#[gpui::test]
async fn select_discovery_query_stays_closed_and_preflight_denial_never_opens(
    cx: &mut TestAppContext,
) {
    let (page, agent, cx) = mount_discovery(cx, false, false, false, false);
    agent.update(cx, |agent, cx| {
        let result = agent.call("query", &json!({"within":"Plan"}), cx);
        assert_eq!(result[0]["open"], false);
        assert_eq!(result[0]["items"], json!([]));
        assert!(
            result[0]["note"]
                .as_str()
                .unwrap_or_default()
                .contains("item's label")
        );
    });
    let request = json!({"steps":[{"ref":"Plan","action":"setValue","args":["Free plan"]}]});
    let denied = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in_with_approval(
                "act",
                &request,
                Duration::ZERO,
                |_, _| ready(false),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(denied["ok"], false);
    page.read_with(cx, |page, _| assert!(page.requested.borrow().is_empty()));

    let steps = Rc::new(RefCell::new(Vec::new()));
    let accepted = agent
        .update_in(cx, |agent, window, cx| {
            let steps = steps.clone();
            agent.call_in_with_approval(
                "act",
                &request,
                Duration::ZERO,
                move |_, step| {
                    steps.borrow_mut().push(step.args);
                    ready(true)
                },
                window,
                cx,
            )
        })
        .await;
    assert_eq!(accepted["ok"], true, "{accepted}");
    assert_eq!(
        *steps.borrow(),
        [vec![json!("Free plan")], vec![json!("free")]]
    );
    page.read_with(cx, |page, _| {
        assert_eq!(*page.requested.borrow(), [true, false]);
        assert_eq!(page.select.get_value().as_deref(), Some("free"));
        assert!(!page.select.is_open());
    });
}

#[gpui::test]
async fn a_select_that_refuses_discovery_is_asked_only_once(cx: &mut TestAppContext) {
    let (page, agent, cx) = mount_discovery(cx, false, false, true, false);
    let result = choose(&agent, cx, json!("Free plan")).await;
    assert_eq!(result["ok"], false, "{result}");
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("stayed closed")
    );
    page.read_with(cx, |page, _| {
        assert_eq!(*page.requested.borrow(), [true]);
        assert!(!page.select.is_open());
    });
}

#[gpui::test]
async fn closed_multiple_select_resolves_labels_from_content_in_one_inspection(
    cx: &mut TestAppContext,
) {
    use gpui::prelude::*;
    use gpui_ui_sdk::select::Multiple;

    struct Tags {
        control: SelectController<gpui::SharedString, Multiple>,
        binding: gpui::Entity<SelectBinding>,
        open: bool,
    }
    impl gpui::Render for Tags {
        fn render(
            &mut self,
            _: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let owner = cx.weak_entity();
            Select::new()
                .multiple()
                .controller(&self.control)
                .on_open_change(move |open, _, _, cx| {
                    _ = owner.update(cx, |tags, cx| {
                        tags.open = open;
                        cx.notify();
                    });
                })
                .child(SelectTrigger::new().child("Tags"))
                .child(SelectContent::new().when(self.open, |content| {
                    content
                        .child(SelectItem::new("bug").child("Bug"))
                        .child(SelectItem::new("docs").child("Docs"))
                }))
        }
    }
    let (root, cx) = cx.add_window_view(|window, cx| {
        let control = SelectController::new();
        Tags {
            binding: cx.new(|cx| SelectBinding::new("Tags", &control, window, cx)),
            control,
            open: false,
        }
    });
    let binding = root.read_with(cx, |root, _| root.binding.clone());
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let result = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in(
                "act",
                &json!({"steps":[{"ref":"Tags","action":"setValue","args":[["Bug","Docs"]]}]}),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    root.read_with(cx, |root, _| {
        assert_eq!(
            root.control
                .get_value()
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<&str>>(),
            ["bug", "docs"]
        );
        assert!(!root.control.is_open());
    });
}

#[gpui::test]
async fn select_open_ignores_disabled_blank_value_and_preserves_trigger_name(
    cx: &mut TestAppContext,
) {
    let (page, agent, cx) = mount_discovery(cx, true, false, false, false);
    page.update(cx, |page, cx| {
        page.opened = true;
        cx.notify();
    });
    let result = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in(
                "act",
                &json!({"steps":[{"ref":"Plan","action":"setOpen","args":[true]}]}),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    gpui_ui_sdk::testing::settle(cx);
    agent.update(cx, |agent, cx| {
        let result = agent.call("snapshot", &json!({}), cx);
        assert_eq!(result[0]["label"], "Plan");
        assert_eq!(result[0]["open"], true);
    });
}

#[gpui::test]
fn combobox_agent_resolves_original_object_payload_and_syncs_editor_label(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        combobox::{Combobox, ComboboxOptions, ComboboxSelection},
        lists::ListItem,
    };
    let express = Rc::new(String::from("Express"));
    #[derive(Clone)]
    struct Delivery(&'static str, Rc<String>);
    impl gpui_ui_sdk::kernel::ItemKey for Delivery {
        fn item_key(&self) -> gpui::SharedString {
            self.0.into()
        }
    }
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default().items(Rc::from([
            ListItem::new(Delivery("regular", Rc::new("Regular".into())), "Regular").into(),
            ListItem::new(Delivery("express", express.clone()), "Express").into(),
        ]));
        Combobox::new(options, cx)
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&view, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        agent
            .act(&[step("combobox", "setValue", json!("express"))], cx)
            .unwrap();
        let combo = view.read(cx);
        let ComboboxSelection::Single(Some(value)) = combo.get_value() else {
            panic!("expected the original single value");
        };
        assert!(Rc::ptr_eq(&value.get::<Delivery>().unwrap().1, &express));
        assert_eq!(combo.get_query(), "Express");
    });
}

#[gpui::test]
async fn combobox_empty_suggestions_and_filtered_marks_are_resolved_safely(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        combobox::{Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection},
        lists::ListItem,
    };
    for show_empty in [true, false] {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let plans = Rc::from([
                ListItem::new("free", "Basic plan").into(),
                ListItem::new("pro", "Pro plan").into(),
            ]);
            let options = if show_empty {
                ComboboxOptions::default().empty_items(Some(plans))
            } else {
                ComboboxOptions::default().items(plans)
            };
            let mut combo = Combobox::new(options, cx);
            combo.set_parts(
                ComboboxParts {
                    agent_item_confirmation: Some(Rc::new(|value| {
                        value
                            .get::<gpui::SharedString>()
                            .is_some_and(|key| key == "pro")
                            .then_some("Charges $20 a month".into())
                    })),
                    ..Default::default()
                },
                cx,
            );
            combo
        });
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(0);
            agent.track(&view, Access::Interactive, cx);
            agent
        });
        let choice = json!({"ref":"combobox","action":"setValue","args":["pro"]});
        let steps = if show_empty {
            json!([choice])
        } else {
            json!([{"ref":"combobox","action":"setQuery","args":["ba"]}, choice])
        };
        let denied = agent
            .update_in(cx, |agent, window, cx| {
                agent.call_in("act", &json!({"steps":steps}), window, cx)
            })
            .await;
        assert_eq!(denied["ok"], false, "{denied}");
        let error = denied["error"]["message"].as_str().unwrap();
        assert!(
            error.contains(if show_empty { "person" } else { "not shown" }),
            "{denied}"
        );
        view.read_with(cx, |combo, _| {
            assert_eq!(combo.get_value(), &ComboboxSelection::Single(None))
        });
        agent.update(cx, |agent, cx| {
            agent
                .act(&[step("combobox", "setValue", json!("free"))], cx)
                .unwrap();
            let combo = view.read(cx);
            assert_eq!(
                combo.get_value(),
                &ComboboxSelection::Single(Some("free".into()))
            );
            assert!(!combo.is_open());
        });
        if !show_empty {
            let select = json!({"steps":[
                {"ref":"combobox","action":"setQuery","args":[""]},
                {"ref":"combobox","action":"setValue","args":["pro"]},
                {"ref":"combobox","action":"setQuery","args":["ba"]}
            ]});
            let result = agent
                .update_in(cx, |agent, window, cx| {
                    agent.call_in_with_approval(
                        "act",
                        &select,
                        Duration::ZERO,
                        |_, _| ready(true),
                        window,
                        cx,
                    )
                })
                .await;
            assert_eq!(result["ok"], true, "{result}");
            let clear = json!({"steps":[{"ref":"combobox","action":"clear"}]});
            let refused = agent.update(cx, |agent, cx| agent.call("act", &clear, cx));
            assert_eq!(refused["ok"], false, "{refused}");
            view.read_with(cx, |combo, _| {
                assert_eq!(
                    combo.get_value(),
                    &ComboboxSelection::Single(Some("pro".into()))
                )
            });
        }
    }
}

#[gpui::test]
fn native_select_coerces_numeric_input_using_each_lists_key_type(cx: &mut TestAppContext) {
    for text in [true, false] {
        let choices = (1..=3)
            .map(|number| Choice {
                value: if text {
                    json!(number.to_string())
                } else {
                    json!(number)
                },
                label: format!("Seat {number}"),
                disabled: false,
            })
            .collect();
        let (view, control, cx) = picker(cx, "Seats", choices, None, false);
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(0);
            agent.track(&view, Access::Interactive, cx);
            agent
        });
        agent.update(cx, |agent, cx| {
            let before = agent.call("snapshot", &json!({}), cx);
            assert!(before[0]["value"].is_null());
            agent
                .act(&[step("Seats", "setValue", json!(2))], cx)
                .unwrap();
        });
        let expected = if text { json!("2") } else { json!(2) };
        assert_eq!(control.get_value().unwrap().value, expected);
        assert!(!control.is_open());
    }
}

#[gpui::test]
fn agent_query_matches_words_and_items_beneath_other_control_names(cx: &mut TestAppContext) {
    use gpui_ui_sdk::agent::AgentSwitch;
    let (select, _, cx) = picker(
        cx,
        "Timezone",
        numbered_choices(["Europe/Paris", "Asia/Tokyo", "America/Toronto"]),
        None,
        false,
    );
    let save = cx.new(|cx| AgentSwitch::new("Save draft", Default::default(), cx));
    let saved = cx.new(|cx| AgentSwitch::new("Saved replies", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&select, Access::Interactive, cx);
        agent.track(&save, Access::Interactive, cx);
        agent.track(&saved, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let by_name = agent.call("query", &json!({"text":"save"}), cx);
        assert_eq!(by_name.as_array().unwrap().len(), 1, "{by_name}");
        assert_eq!(by_name[0]["label"], "Save draft");
        let by_item = agent.call("query", &json!({"text":"to"}), cx);
        assert_eq!(by_item.as_array().unwrap().len(), 1, "{by_item}");
        assert_eq!(by_item[0]["label"], "Timezone");
        assert_eq!(
            by_item[0]["items"],
            json!([{"label":"Asia/Tokyo","value":1},{"label":"America/Toronto","value":2}])
        );
    });
}

#[gpui::test]
fn tree_rejects_non_list_singletons_without_proposing_a_checked_change(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        lists::TreeItemData,
        tree::{Tree, TreeAgentBinding, TreeOptions, create_tree_controller},
    };
    let control = create_tree_controller();
    let proposed = Rc::new(RefCell::new(Vec::new()));
    let (_view, cx) = cx.add_window_view(|_, _| {
        struct Files(TreeOptions);
        impl gpui::Render for Files {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                Tree::with_options(self.0.clone())
            }
        }
        Files(TreeOptions {
            controller: Some(control.clone()),
            checkable: true,
            items: [("readme", "Readme"), ("license", "License")]
                .map(|(value, label)| TreeItemData {
                    value: value.into(),
                    label: label.into(),
                    ..Default::default()
                })
                .into(),
            on_checked_change: Some(Rc::new({
                let proposed = proposed.clone();
                move |values, _, _, _| proposed.borrow_mut().push(values.to_vec())
            })),
            ..Default::default()
        })
    });
    let binding = cx.new(|_| TreeAgentBinding::new("Files", control.clone()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        for invalid in [json!(true), json!(3), json!({"value":"readme"})] {
            assert!(
                agent
                    .act(&[step("Files", "setChecked", invalid)], cx)
                    .is_err()
            );
        }
        assert!(proposed.borrow().is_empty());
        assert!(control.get_checked().is_empty());
        agent
            .act(&[step("Files", "setChecked", json!("Readme"))], cx)
            .unwrap();
        assert_eq!(control.get_checked(), ["readme"]);
    });
}

#[gpui::test]
fn authored_native_choices_exclude_unmounted_regions_and_reject_their_labels(
    cx: &mut TestAppContext,
) {
    use gpui::prelude::*;
    use gpui_ui_sdk::listbox::{
        Listbox, ListboxAgentBinding, ListboxItem, ListboxOptions, create_listbox_controller,
    };
    struct Board(ListboxOptions);
    impl gpui::Render for Board {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Listbox::with_options(self.0.clone())
                .child(ListboxItem::new("a").child("Alpha card"))
                .when(false, |board| {
                    board.child(ListboxItem::new("h").child("Hidden card"))
                })
        }
    }
    let controller = create_listbox_controller();
    let (_page, cx) = cx.add_window_view(|_, _| {
        let mut opts = ListboxOptions::default();
        opts.controller = Some(controller.clone());
        Board(opts)
    });
    gpui_ui_sdk::testing::settle(cx);
    let binding = cx.new(|_| ListboxAgentBinding::new("Board", controller.clone()));
    let agent = cx.new(|cx| {
        let mut a = Agent::new(0);
        a.track(&binding, Access::Interactive, cx);
        a
    });
    agent.update(cx, |agent, cx| {
        let page = agent.call("query", &json!({"within":"Board"}), cx);
        assert_eq!(
            page[0]["items"],
            json!([{"value":"a","label":"Alpha card"}])
        );
        assert!(
            agent
                .act(&[step("Board", "setValue", json!("Hidden card"))], cx)
                .is_err()
        );
        assert!(
            agent
                .act(&[step("Board", "setValue", json!("h"))], cx)
                .is_err()
        );
        assert!(
            agent
                .act(&[step("Board", "setValue", json!("Alpha card"))], cx)
                .is_ok()
        );
    });
}

#[gpui::test]
fn a_custom_list_action_passes_literal_text_to_its_own_decoder(cx: &mut TestAppContext) {
    let widths = cx.new(|_| vec![50_u32, 50]);
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.bind(
            &widths,
            ("columns", "Columns"),
            Access::Interactive,
            |widths| State {
                value: json!(widths),
                actions: vec!["setWidths"],
                ..Default::default()
            },
            |widths, _, args, cx| {
                let [Value::String(text)] = args else {
                    return Err("Expected text".into());
                };
                *widths = text
                    .split(',')
                    .map(str::parse::<u32>)
                    .collect::<Result<_, _>>()
                    .map_err(|_| "Expected comma-separated widths")?;
                cx.notify();
                Ok(())
            },
            cx,
        );
        agent
    });
    agent.update(cx, |agent, cx| {
        agent
            .act(&[step("Columns", "setWidths", json!("60,40"))], cx)
            .unwrap();
        assert_eq!(widths.read(cx), &[60, 40]);
    });
}

#[gpui::test]
fn command_agent_keeps_query_highlight_and_pages_independent(cx: &mut TestAppContext) {
    use gpui_ui_sdk::command::{Command, CommandApi, CommandDataItem, CommandOptions};
    let calls = Rc::new(RefCell::new(Vec::new()));
    let captured = calls.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Palette",
            CommandOptions {
                items: vec![
                    "Calendar".into(),
                    CommandDataItem {
                        label: "Choose theme".into(),
                        items: Some(vec!["Light".into(), "Dark".into()]),
                        ..CommandDataItem::new("theme")
                    }
                    .into(),
                ],
                on_action: Some(Rc::new(move |key, details| {
                    assert_eq!(details.source, gpui_ui_sdk::kernel::ChangeSource::Agent);
                    captured.borrow_mut().push(key.to_owned());
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = CommandApi::new(&view);
    let agent = cx.new(|_| Agent::new(0));
    let pages = Rc::new(RefCell::new(Vec::new()));
    let captured = pages.clone();
    let _sub = cx.update(|_, cx| {
        gpui_ui_sdk::agent::observe(
            &agent,
            gpui_ui_sdk::agent::Observation::Committed,
            move |change, _| {
                if change.key == "pages" {
                    captured.borrow_mut().push(change.value.clone());
                }
            },
            cx,
        )
    });
    agent.update(cx, |agent, cx| {
        let id = agent.track(&view, Access::Interactive, cx);
        agent
            .act(&[step(&id, "setValue", json!("Choose theme"))], cx)
            .unwrap();
        assert_eq!(api.get_value(cx).as_deref(), Some("theme"));
        assert_eq!(api.get_query(cx), "");
        let state = &agent.snapshot(cx)[0].state;
        assert_eq!(state.value, "theme");
        assert_eq!(state.properties["query"], "");
        assert_eq!(state.properties["pages"], json!([]));
        assert!(state.actions.contains(&"setPages"));

        agent
            .act(
                &[
                    step(&id, "setPages", json!("theme")),
                    step(&id, "setQuery", json!("dar")),
                ],
                cx,
            )
            .unwrap();
        assert_eq!(api.get_pages(cx), ["theme"]);
        assert_eq!(api.get_query(cx), "dar");
        assert_eq!(api.get_value(cx).as_deref(), Some("Dark"));
        assert!(agent.act(&[step(&id, "run", json!("Light"))], cx).is_err());
        assert!(calls.borrow().is_empty());
        assert!(
            agent
                .act(&[step(&id, "setPages", json!(["theme", 1]))], cx)
                .is_err()
        );
        assert_eq!(api.get_pages(cx), ["theme"]);
        agent.act(&[step(&id, "run", json!("Dark"))], cx).unwrap();
        assert_eq!(*calls.borrow(), ["Dark"]);
        agent.act(&[step(&id, "setPages", json!([]))], cx).unwrap();
        assert!(api.get_pages(cx).is_empty());
        assert_eq!(api.get_query(cx), "dar");
    });
    cx.run_until_parked();
    assert_eq!(*pages.borrow(), [json!(["theme"]), json!([])]);
}

#[gpui::test]
fn command_search_keeps_literal_text_when_an_option_key_has_that_label(cx: &mut TestAppContext) {
    use gpui_ui_sdk::command::{Command, CommandApi, CommandDataItem, CommandOptions};
    let (view, cx) = cx.add_window_view(|window, cx| {
        Command::new(
            "Search commands",
            CommandOptions {
                items: [("2", "Website"), ("3", "2")]
                    .map(|(key, label)| {
                        CommandDataItem {
                            value: key.into(),
                            label: label.into(),
                            ..Default::default()
                        }
                        .into()
                    })
                    .into(),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&view, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        agent
            .act(&[step("Search commands", "setQuery", json!("2"))], cx)
            .unwrap();
        assert_eq!(CommandApi::new(&view).get_query(cx), "2");
    });
}

#[gpui::test]
async fn native_tab_press_uses_label_before_a_colliding_key(cx: &mut TestAppContext) {
    use gpui::prelude::*;
    struct Settings(TabsOptions, gpui::Entity<TabsBinding>);
    impl gpui::Render for Settings {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Tabs::with_options(self.0.clone()).child(TabsList::with_props(()).children(
                [("billing", "Account"), ("account", "Billing")].map(|(key, label)| {
                    TabsTab::with_props(TabsTabProps {
                        value: key.into(),
                        disabled: false,
                    })
                    .child(label)
                }),
            ))
        }
    }
    let controller = create_tabs_controller();
    let (root, cx) = cx.add_window_view(|window, cx| {
        Settings(
            TabsOptions {
                default_value: Some(Some("account".into())),
                controller: Some(controller.clone()),
                ..Default::default()
            },
            cx.new(|cx| TabsBinding::new("Settings", &controller, window, cx)),
        )
    });
    gpui_ui_sdk::testing::settle(cx);
    let binding = root.read_with(cx, |root, _| root.1.clone());
    let agent = cx.new(|cx| {
        let mut a = Agent::new(0);
        a.track(&binding, Access::Interactive, cx);
        a
    });
    let result = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in(
                "act",
                &json!({"steps":[{"ref":"Settings","action":"press","args":["Account"]}]}),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(controller.get_value().as_deref(), Some("billing"));
}

#[gpui::test]
async fn numeric_render_on_open_select_asks_once_for_the_canonical_number(cx: &mut TestAppContext) {
    use gpui::prelude::*;
    struct Numbered {
        controller: SelectController<i32>,
        binding: gpui::Entity<SelectBinding>,
        open: bool,
        opens: usize,
    }
    impl gpui::Render for Numbered {
        fn render(
            &mut self,
            _: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let owner = cx.weak_entity();
            Select::of::<i32>()
                .controller(&self.controller)
                .default_value(Some(1))
                .on_open_change(move |open, _, _, cx| {
                    _ = owner.update(cx, |view, cx| {
                        view.open = open;
                        view.opens += usize::from(open);
                        cx.notify();
                    });
                })
                .child(SelectTrigger::new().child("Project"))
                .child(SelectContent::new().when(self.open, |content| {
                    content
                        .child(SelectItem::new(1).child("Website"))
                        .child(SelectItem::new(2).child("Mobile app"))
                }))
        }
    }
    let (view, cx) = cx.add_window_view(|window, cx| {
        let controller = SelectController::new();
        Numbered {
            binding: cx.new(|cx| SelectBinding::new("Project", &controller, window, cx)),
            controller,
            open: false,
            opens: 0,
        }
    });
    let binding = view.read_with(cx, |view, _| view.binding.clone());
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let approved = Rc::new(RefCell::new(Vec::new()));
    let result = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in_with_approval(
                "act",
                &json!({"steps":[{"ref":"Project","action":"setValue","args":["2"]}]}),
                Duration::ZERO,
                {
                    let approved = approved.clone();
                    move |_, step| {
                        approved.borrow_mut().push(step.args);
                        ready(true)
                    }
                },
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(*approved.borrow(), [vec![json!(2)]]);
    view.read_with(cx, |view, _| {
        assert_eq!(view.controller.get_value(), Some(2));
        assert_eq!(view.opens, 1);
        assert!(!view.controller.is_open());
    });
}

struct Stepper {
    value: i64,
    open_offers: Rc<RefCell<Vec<Value>>>,
    pending: bool,
}

impl gpui_ui_sdk::agent::Control for Stepper {
    fn name(&self) -> (&str, &str) {
        ("stepper", "Signup")
    }
    fn inspect(&self) -> State {
        let choice_labels = vec![
            (json!(1), "One".into()),
            (json!(2), "Two".into()),
            (json!(3), "2".into()),
        ];
        State {
            value: json!(self.value),
            actions: vec!["setValue"],
            items: choice_labels
                .iter()
                .map(|(_, label): &(Value, String)| label.clone())
                .collect(),
            choice_labels: Some(choice_labels),
            ..Default::default()
        }
    }
    fn wants_choice_discovery(&self) -> bool {
        false
    }
    fn begin_choice_discovery(
        &self,
        _: &mut Window,
        _: &mut gpui::App,
    ) -> Result<gpui_ui_sdk::agent::ChoiceDiscovery, String> {
        self.open_offers.borrow_mut().push(json!(true));
        Err("A stepper has no open state".into())
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [arg]) = (action, args) else {
            return Err("Expected a step number".into());
        };
        self.value = arg.as_i64().ok_or("The stepper takes a number")?;
        cx.notify();
        Ok(())
    }
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        _: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        self.apply(action, args, cx)?;
        Ok(self.pending.then(|| {
            let timer = cx
                .background_executor()
                .timer(std::time::Duration::from_secs(16));
            cx.spawn(async move |_, _| {
                timer.await;
                Ok(())
            })
        }))
    }
}

#[gpui::test]
async fn nonopening_stepper_resolves_numeric_labels_and_rejects_unknown_text(
    cx: &mut TestAppContext,
) {
    let (_view, cx) = cx.add_window_view(|_, cx| gpui_ui_sdk::button::AgentButton::new("Root", cx));
    let stepper = cx.new(|_| Stepper {
        value: 1,
        open_offers: Rc::default(),
        pending: false,
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&stepper, Access::Interactive, cx);
        agent
    });
    for (argument, accepted, held) in [(json!("Billing"), false, 1), (json!("Two"), true, 2)] {
        let result = agent
            .update_in(cx, |agent, window, cx| {
                agent.call_in(
                    "act",
                    &json!({"steps":[{"ref":"Signup","action":"setValue","args":[argument]}]}),
                    window,
                    cx,
                )
            })
            .await;
        assert_eq!(result["ok"], accepted, "{result}");
        if !accepted {
            assert!(
                result["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("takes a number")
            );
        }
        stepper.read_with(cx, |stepper, _| {
            assert_eq!(stepper.value, held);
            assert!(stepper.open_offers.borrow().is_empty());
        });
    }
}

#[gpui::test]
async fn pending_numeric_choice_preserves_its_ambiguity_warning(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (_view, cx) = cx.add_window_view(|_, cx| gpui_ui_sdk::button::AgentButton::new("Root", cx));
    let stepper = cx.new(|_| Stepper {
        value: 1,
        open_offers: Rc::default(),
        pending: true,
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&stepper, Access::Interactive, cx);
        agent
    });
    let task = agent.update_in(cx, |agent, window, cx| {
        agent.call_in(
            "act",
            &json!({"steps":[{"ref":"Signup","action":"setValue","args":["2"]}]}),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    clock.advance_clock(Duration::from_secs(15));
    cx.run_until_parked();
    let result = task.await;
    assert_eq!(result["steps"][0]["result"], "setValue is still running.");
    assert_eq!(
        result["steps"][0]["warning"],
        "\"2\" is the value of \"Two\", which this step chose, and the label of the item with value 3."
    );
    assert_eq!(stepper.read_with(cx, |stepper, _| stepper.value), 2);
}

#[gpui::test]
fn custom_list_can_opt_into_closed_choice_validation(cx: &mut TestAppContext) {
    for closed in [false, true] {
        let size = cx.new(|_| String::from("m"));
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(0);
            agent.bind(
                &size,
                ("size-picker", "Size"),
                Access::Interactive,
                move |value| State {
                    value: json!(value),
                    items: ["s", "m", "l"].map(str::to_owned).into(),
                    choice_labels: Some(
                        ["s", "m", "l"]
                            .map(|key| (json!(key), key.to_owned()))
                            .into(),
                    ),
                    actions: vec!["setValue"],
                    properties: [("closedChoices".into(), json!(closed))].into(),
                    ..Default::default()
                },
                |size, _, args, cx| {
                    *size = args[0].as_str().ok_or("Expected text")?.to_owned();
                    cx.notify();
                    Ok(())
                },
                cx,
            );
            agent
        });
        agent.update(cx, |agent, cx| {
            let result = agent.act(&[step("Size", "setValue", json!("xl"))], cx);
            assert_eq!(result.is_err(), closed);
            assert_eq!(size.read(cx), if closed { "m" } else { "xl" });
        });
    }
}

#[gpui::test]
fn select_refuses_disabled_data_even_when_its_option_is_hidden(cx: &mut TestAppContext) {
    use gpui::prelude::*;
    struct Regions {
        controller: SelectController,
        binding: gpui::Entity<SelectBinding>,
        hidden_by_parent: bool,
    }
    impl gpui::Render for Regions {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let item = SelectItem::new("fra").disabled(true).child("Frankfurt");
            Select::new()
                .controller(&self.controller)
                .items([
                    gpui_ui_sdk::lists::ListItem::new("fra", "Frankfurt").disabled(true),
                    gpui_ui_sdk::lists::ListItem::new("tyo", "Tokyo"),
                ])
                .child(SelectTrigger::new().child("Region"))
                .child(
                    SelectContent::new()
                        .child(if self.hidden_by_parent {
                            div().hidden().child(item).into_any_element()
                        } else {
                            item.render(|props, _, _, _| props.apply(div()).hidden())
                                .into_any_element()
                        })
                        .child(SelectItem::new("tyo").child("Tokyo")),
                )
        }
    }
    for hidden_by_parent in [false, true] {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let controller = SelectController::new();
            Regions {
                binding: cx.new(|cx| SelectBinding::new("Region", &controller, window, cx)),
                controller,
                hidden_by_parent,
            }
        });
        gpui_ui_sdk::testing::settle(cx);
        let binding = view.read_with(cx, |view, _| view.binding.clone());
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(0);
            agent.track(&binding, Access::Interactive, cx);
            agent
        });
        agent.update(cx, |agent, cx| {
            let denied = agent
                .act(&[step("Region", "setValue", json!("fra"))], cx)
                .unwrap_err();
            assert!(denied.message.contains("disabled"), "{denied:?}");
        });
        view.read_with(cx, |view, _| assert!(view.controller.get_value().is_none()));
    }
}

#[gpui::test]
async fn combobox_discovery_waits_for_a_late_option_mark_before_applying(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        combobox::{Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection},
        lists::ListItem,
    };
    use std::cell::Cell;

    let clock = cx.executor();
    let ready = Rc::new(Cell::new(false));
    let marks = Rc::new(RefCell::new(Vec::new()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = ComboboxOptions::default()
            .items(Rc::from([ListItem::new("basic", "Basic").into()]))
            .empty_items(Some(Rc::from([
                ListItem::new("free", "Free").into(),
                ListItem::new("pro", "Pro").into(),
            ])))
            .on_open_change({
                let opened = opened.clone();
                move |open, _| opened.borrow_mut().push(*open)
            });
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                agent_choices_ready: Some(Rc::new({
                    let ready = ready.clone();
                    move || ready.get()
                })),
                agent_item_confirmation: Some(Rc::new({
                    let ready = ready.clone();
                    let marks = marks.clone();
                    move |value| {
                        if ready.get()
                            && value
                                .get::<gpui::SharedString>()
                                .is_some_and(|name| name == "pro")
                        {
                            marks.borrow_mut().push("pro");
                            return Some("Charges $20 a month".into());
                        }
                        None
                    }
                })),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(0);
        agent.track(&view, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        assert!(
            agent
                .act(&[step("combobox", "setValue", json!("pro"))], cx)
                .is_err()
        );
    });
    for already_open in [false, true] {
        if already_open {
            ready.set(false);
            marks.borrow_mut().clear();
            opened.borrow_mut().clear();
            let result = agent
                .update_in(cx, |a, window, cx| {
                    a.call_in(
                        "act",
                        &json!({"steps":[{"ref":"combobox","action":"open"}]}),
                        window,
                        cx,
                    )
                })
                .await;
            assert_eq!(result["ok"], true, "{result}");
        }
        let task = agent.update_in(cx, |agent, window, cx| {
            agent.call_in(
                "act",
                &json!({"steps":[{"ref":"combobox","action":"setValue","args":["Pro"]}]}),
                window,
                cx,
            )
        });
        cx.run_until_parked();
        assert_eq!(*opened.borrow(), [true]);
        assert!(marks.borrow().is_empty());
        view.read_with(cx, |view, _| {
            assert_eq!(view.get_value(), &ComboboxSelection::Single(None))
        });

        clock.advance_clock(Duration::from_millis(30));
        ready.set(true);
        clock.advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
        let denied = task.await;
        assert_eq!(denied["ok"], false, "{denied}");
        assert!(
            denied["error"]["message"]
                .as_str()
                .unwrap()
                .contains("person"),
            "{denied}"
        );
        assert_eq!(*marks.borrow(), ["pro"]);
        assert_eq!(
            *opened.borrow(),
            if already_open {
                vec![true]
            } else {
                vec![true, false]
            }
        );
        view.read_with(cx, |view, _| {
            assert_eq!(view.get_value(), &ComboboxSelection::Single(None));
            assert_eq!(view.is_open(), already_open);
        });
    }
}

#[gpui::test]
fn synchronous_writes_cannot_skip_conditional_choice_marks(cx: &mut TestAppContext) {
    let (page, agent, cx) = mount_discovery(cx, true, false, false, false);
    agent.update(cx, |agent, cx| {
        let request = step("Plan", "setValue", json!("pro"));
        assert!(agent.act(&[request], cx).is_err());
        assert!(page.read(cx).select.get_value().is_none());
        assert!(page.read(cx).requested.borrow().is_empty());
    });
}

#[gpui::test]
async fn clearing_a_closed_select_checks_the_held_options_mark(cx: &mut TestAppContext) {
    let (page, agent, cx) = mount_discovery(cx, true, false, false, false);
    let accepted = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in_with_approval(
                "act",
                &json!({"steps":[{"ref":"Plan","action":"setValue","args":["pro"]}]}),
                Duration::ZERO,
                |_, _| ready(true),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(accepted["ok"], true, "{accepted}");
    gpui_ui_sdk::testing::settle(cx);
    for clear in [
        json!({"ref":"Plan","action":"clear"}),
        json!({"ref":"Plan","action":"setValue","args":[null]}),
    ] {
        let denied = agent
            .update_in(cx, |agent, window, cx| {
                agent.call_in("act", &json!({"steps":[clear]}), window, cx)
            })
            .await;
        assert_eq!(denied["ok"], false, "{denied}");
        assert!(
            denied["error"]["message"]
                .as_str()
                .unwrap()
                .contains("person"),
            "{denied}"
        );
        page.read_with(cx, |page, _| {
            assert_eq!(page.select.get_value().as_deref(), Some("pro"));
            assert!(!page.select.is_open());
        });
    }
}

#[gpui::test]
async fn vetoing_the_end_of_a_select_inspection_keeps_the_open_popup_visible(
    cx: &mut TestAppContext,
) {
    let (page, agent, cx) = mount_discovery(cx, true, false, false, false);
    page.update(cx, |page, cx| {
        page.veto_close = true;
        cx.notify();
    });
    gpui_ui_sdk::testing::settle(cx);
    let denied = choose(&agent, cx, json!("pro")).await;
    assert_eq!(denied["ok"], false, "{denied}");
    gpui_ui_sdk::testing::settle(cx);
    page.read_with(cx, |page, _| {
        assert!(page.select.is_open());
        assert!(page.select.get_value().is_none());
        assert_eq!(*page.requested.borrow(), [true, false]);
    });
    agent.update(cx, |a, cx| {
        assert_eq!(a.call("snapshot", &json!({}), cx)[0]["open"], true)
    });
}
