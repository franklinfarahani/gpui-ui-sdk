use super::*;
use gpui::{IntoElement, ParentElement, Task};
use gpui_ui_sdk::agent::Control;
use gpui_ui_sdk::{
    basic::Collapsible,
    button::AgentButton,
    checks::AgentSwitch,
    overlays::{OverlayHost, Popup, PopupAgentButton, PopupControl},
};
use std::{cell::RefCell, rc::Rc};

fn json_step(target: &str, action: &str, args: Value) -> Value {
    json!({"steps":[{"ref":target,"action":action,"args":args}]})
}

#[gpui::test]
async fn shared_dialog_triggers_list_in_page_order_and_open_with_the_named_payload(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let opened = Rc::new(RefCell::new(Vec::new()));
    let popup = cx.new(|_| {
        let opened = opened.clone();
        PopupControl::new("Edit", &host, move || {
            let opened = opened.clone();
            Some(
                Popup::centered("Edit record", gpui::Role::Dialog, |_, _| {
                    gpui::div().into_any_element()
                })
                .on_open_request(move |payload| {
                    opened.borrow_mut().push(payload.map(str::to_owned));
                    true
                }),
            )
        })
        .named_trigger(1, "beta", "Edit Beta", Some("Beta".into()))
        .named_trigger(0, "alpha", "Edit Alpha", Some("Alpha".into()))
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::default().with_overlay_host(&host);
        agent.track(&popup, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let state = agent.call("snapshot", &json!({}), cx);
        assert_eq!(state[0]["buttons"], json!(["Edit Alpha", "Edit Beta"]));
    });
    let result = cx.update(|window, cx| {
        registry.update(cx, |agent, cx| {
            agent.call_in(
                "act",
                &json_step("Edit", "press", json!(["Edit Beta"])),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let result = result.await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(opened.borrow().as_slice(), [Some(String::from("Beta"))]);
    let layer = popup.read_with(cx, |popup, _| popup.layer().unwrap());
    cx.update(|window, cx| host.update(cx, |host, cx| host.close(layer, None, window, cx)));
    let result = cx.update(|window, cx| {
        registry.update(cx, |agent, cx| {
            agent.call_in(
                "act",
                &json_step("Edit", "open", json!([{"payload":{"id":1}}])),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let result = result.await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(
        opened.borrow().as_slice(),
        [Some("Beta".to_owned()), Some("{\"id\":1}".to_owned())]
    );
}

#[gpui::test]
async fn popup_snapshot_uses_public_title_text_and_named_buttons(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let popup = cx.new(|_| {
        PopupControl::new("", &host, || None)
            .public_text(["Choose a new password.".into(), "x".repeat(2000).into()])
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::default().with_overlay_host(&host);
        agent.track(&popup, Access::Interactive, cx);
        agent
    });
    let secret = "Do not disclose ABCD-1234";
    cx.update(|window, cx| {
        let dialog = popup.read(cx).bind(
            Popup::centered("Review booking", gpui::Role::Dialog, move |_, _| {
                gpui::div().child(secret).into_any_element()
            })
            .agent_button(PopupAgentButton::new("Close", |popup, window, cx| {
                popup.submit(None, window, cx);
                Task::ready(Ok(()))
            })),
        );
        host.update(cx, |host, cx| host.open(dialog, window, cx));
    });
    registry.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        let dialog = &snapshot[0];
        assert_eq!(dialog["label"], "Review booking");
        assert_eq!(dialog["buttons"], json!(["Close"]));
        assert_eq!(dialog["text"][0], "Choose a new password.");
        assert_eq!(dialog["text"][1].as_str().unwrap().chars().count(), 1501);
        assert!(!snapshot.to_string().contains(secret));
        let outcome = agent.call("act", &json_step("Missing booking", "press", json!([])), cx);
        let message = outcome["error"]["message"].as_str().unwrap();
        assert!(message.contains("Review booking"));
        assert!(message.contains("is open over the rest of the page, with the buttons Close"));
    });
    let result = cx.update(|window, cx| {
        registry.update(cx, |agent, cx| {
            agent.call_in(
                "act",
                &json_step("Review booking", "press", json!(["Close"])),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let result = result.await;
    assert_eq!(result["ok"], true, "{result}");
    assert!(popup.read_with(cx, |popup, _| popup.layer().is_none()));
    cx.update(|window, cx| {
        let unnamed = popup.read(cx).bind(
            Popup::centered("", gpui::Role::Dialog, |_, _| {
                gpui::div().child("Descendant name").into_any_element()
            })
            .agent_button(PopupAgentButton::new("Descendant name", |_, _, _| {
                Task::ready(Ok(()))
            })),
        );
        host.update(cx, |host, cx| host.open(unnamed, window, cx));
    });
    registry.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert!(!snapshot.to_string().contains("Descendant name"));
    });
}

#[gpui::test]
fn closed_lookalikes_keep_their_sections_and_refs_until_one_is_revealed(cx: &mut TestAppContext) {
    let panels = ["Email", "Slack"]
        .map(|name| cx.new(|cx| Collapsible::new(name, false, |_, _| gpui::div(), cx)));
    let fields = [
        cx.new(|cx| AgentSwitch::new("Deploy failures", Default::default(), cx)),
        cx.new(|cx| AgentSwitch::new("Deploy failures", Default::default(), cx)),
    ];
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        for (panel, field, section) in [
            (&panels[0], &fields[0], "Email"),
            (&panels[1], &fields[1], "Slack"),
        ] {
            let owner = agent.track(panel, Access::Interactive, cx);
            let child = agent.track(field, Access::Interactive, cx);
            agent
                .place_behind(&child, &owner, json!(true), section, cx)
                .unwrap();
        }
        agent
    });
    registry.update(cx, |agent, cx| {
        let children = agent.call(
            "query",
            &json!({"closed":true,"text":"Deploy failures"}),
            cx,
        );
        let children = children.as_array().unwrap();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0]["section"], "Email");
        assert_eq!(children[1]["section"], "Slack");
        assert_ne!(children[0]["ref"], children[1]["ref"]);
        let action = [step("Deploy failures", "setChecked", json!(true))];
        let error = agent.act(&action, cx).unwrap_err().message;
        assert!(
            error.contains("Email > Deploy failures") && error.contains("Slack > Deploy failures")
        );
        assert!(panels.iter().all(|panel| !panel.read(cx).is_open()));
        panels[1].update(cx, |panel, cx| panel.set_open(true, cx));
        agent.act(&action, cx).unwrap();
        assert!(!fields[0].read(cx).checked());
        assert!(fields[1].read(cx).checked());
    });
}

#[gpui::test]
fn revoked_hidden_controls_do_not_appear_act_or_leave_retained_fields(cx: &mut TestAppContext) {
    let button = cx.new(|cx| AgentButton::new("Private button", cx));
    let field = cx.new(|cx| AgentSwitch::new("Private field", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        let button = agent.track(&button, Access::Interactive, cx);
        let field = agent.track(&field, Access::Interactive, cx);
        for id in [&button, &field] {
            agent.remove(id, cx);
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        let state = agent.call("snapshot", &json!({}), cx);
        assert_eq!(state, json!([]));
        let outcome = agent.call("act", &json_step("Private button", "press", json!([])), cx);
        assert_eq!(outcome["ok"], false);
        assert!(
            outcome["error"]["message"]
                .as_str()
                .unwrap()
                .contains("No component")
        );
    });
    drop(field);
    cx.run_until_parked();
    agent.update(cx, |agent, cx| {
        let result = agent.call("query", &json!({"closed":true}), cx);
        assert_eq!(result, json!([]));
    });
}

#[gpui::test]
fn tab_list_name_wins_over_its_single_tab_and_guarded_tabs_stay_closed(cx: &mut TestAppContext) {
    let (_view, tabs, _) = mount_tabs(cx, "Account settings", &["Profile"], false);
    let (_other, guarded, cx) = mount_tabs(cx, "Settings", &["General", "Members"], false);
    let child = cx.new(|cx| AgentSwitch::new("Invite members", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&tabs, Access::Interactive, cx);
        let owner = agent.track(&guarded, Access::Confirm("Open members".into()), cx);
        let id = agent.track(&child, Access::Interactive, cx);
        agent
            .place_behind(&id, &owner, json!("Members"), "Members", cx)
            .unwrap();
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert!(
            snapshot
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["label"] == "Account settings")
        );
        assert!(!snapshot.to_string().contains("Invite members"));
        assert!(
            agent
                .act(&[step("Invite members", "setChecked", json!(true))], cx)
                .is_err()
        );
        assert!(!child.read(cx).checked());
        assert_eq!(guarded.read(cx).inspect().value, json!("General"));
    });
}

#[gpui::test]
fn closing_layer_children_are_absent_while_incoming_children_accept_actions(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let fields = ["Leaving", "Arriving", "Arriving"]
        .map(|label| cx.new(|cx| AgentSwitch::new(label, Default::default(), cx)));
    let handle = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Outgoing", gpui::Role::Dialog, |_, _| {
                    gpui::div().into_any_element()
                })
                .transition(gpui_ui_sdk::motion::PresenceMotion::default()),
                window,
                cx,
            )
            .0
        })
    });
    let registry = cx.new(|cx| {
        let mut agent = Agent::default().with_overlay_host(&host);
        for (index, field) in fields.iter().enumerate() {
            let id = agent.track(field, Access::Interactive, cx);
            if index != 1 {
                agent.place_in_layer(&id, Some(handle), cx).unwrap();
            }
        }
        agent
    });
    registry.update(cx, |agent, cx| {
        let found = agent.call("snapshot", &json!({}), cx);
        assert!(found.to_string().contains("Leaving"));
    });
    let incoming = cx.update(|window, cx| {
        host.update(cx, |host, cx| {
            host.close(handle, None, window, cx);
            host.open(
                Popup::centered("Incoming", gpui::Role::Dialog, |_, _| {
                    gpui::div().into_any_element()
                }),
                window,
                cx,
            )
            .0
        })
    });
    registry.update(cx, |agent, cx| {
        agent.place_in_layer("@2", Some(incoming), cx).unwrap();
        let active = agent.call("snapshot", &json!({}), cx);
        assert_eq!(
            active
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| entry["label"] == "Arriving")
                .count(),
            1
        );
        let absent = agent.call(
            "act",
            &json_step("Leaving", "setChecked", json!([true])),
            cx,
        );
        assert!(
            absent["error"]["message"]
                .as_str()
                .unwrap()
                .starts_with("No component \"Leaving\"")
        );
        let acted = agent.call(
            "act",
            &json_step("Arriving", "setChecked", json!([true])),
            cx,
        );
        assert_eq!(acted["ok"], true, "{acted}");
        assert!(!acted["values"].to_string().contains("Leaving"));
        assert!(acted["values"].to_string().contains("Arriving"));
        assert!(!fields[0].read(cx).checked());
        assert!(fields[1].read(cx).checked());
        assert!(!fields[2].read(cx).checked());
    });
}

#[gpui::test]
fn closed_hint_names_inactive_page_and_disclosure_without_revealing_either(
    cx: &mut TestAppContext,
) {
    use gpui_ui_sdk::{
        kernel::define_primitive,
        pagination::{PaginationApi, PaginationOptions},
    };
    let pages = cx.new(|_| {
        define_primitive::<PaginationApi>().create(
            "Orders",
            PaginationOptions {
                total: Some(30),
                page_size: Some(10),
                ..Default::default()
            },
        )
    });
    let more = cx.new(|cx| Collapsible::new("More options", false, |_, _| gpui::div(), cx));
    let order = cx.new(|cx| AgentSwitch::new("Order 2", Default::default(), cx));
    let gift = cx.new(|cx| AgentSwitch::new("Gift wrap", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        let page = agent.track(&pages, Access::Interactive, cx);
        let more = agent.track(&more, Access::Interactive, cx);
        let order = agent.track(&order, Access::Interactive, cx);
        let gift = agent.track(&gift, Access::Interactive, cx);
        agent
            .place_behind(&order, &page, json!(2), "Page 2", cx)
            .unwrap();
        agent
            .place_behind(&gift, &more, json!(true), "More options", cx)
            .unwrap();
        agent
    });
    registry.update(cx, |agent, cx| {
        let outcome = agent.call(
            "act",
            &json_step("Order 9", "setChecked", json!([true])),
            cx,
        );
        let error = outcome["error"]["message"].as_str().unwrap();
        assert!(
            error.contains("Page 2: Order 2") && error.contains("More options: Gift wrap"),
            "{error}"
        );
        assert_eq!(pages.read(cx).get_page(), 1);
        assert!(!more.read(cx).is_open());
    });
}

#[gpui::test]
async fn button_with_hover_hint_and_named_popup_trigger_handles_its_own_press(
    cx: &mut TestAppContext,
) {
    use gpui::Render;
    use gpui_ui_sdk::tooltip::{Tooltip, TooltipOptions, TooltipTrigger};

    struct Account {
        button: gpui::Entity<AgentButton>,
        tooltip: Tooltip,
        focus: gpui::FocusHandle,
    }

    impl Render for Account {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            TooltipTrigger::bind(
                Some(&self.tooltip),
                "account".into(),
                self.focus.clone(),
                None,
                Default::default(),
                window,
                cx,
                |_| gpui::div().child(self.button.clone()),
            )
        }
    }

    let (host, _) = cx.add_window_view(OverlayHost::empty);
    let popup = cx.new(|_| {
        PopupControl::new("Account", &host, || {
            panic!("The owning button should handle the press")
        })
        .named_trigger(0, "account", "Account", None)
    });
    let pressed = Rc::new(std::cell::Cell::new(0));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let pressed = pressed.clone();
        Account {
            button: cx.new(|cx| {
                AgentButton::new("Account", cx).with_action(move |_, _, _| {
                    pressed.set(pressed.get() + 1);
                    Ok(())
                })
            }),
            tooltip: Tooltip::new(TooltipOptions::default(), window, cx),
            focus: cx.focus_handle(),
        }
    });
    cx.run_until_parked();
    let button = view.read_with(cx, |view, _| view.button.clone());
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&button, Access::Interactive, cx);
        agent.track(&popup, Access::Interactive, cx);
        agent
    });
    registry.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert!(
            snapshot
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["component"] == "button")
        );
        assert!(!snapshot.to_string().contains("tooltip"));
    });
    let result = cx.update(|window, cx| {
        registry.update(cx, |agent, cx| {
            agent.call_in("act", &json_step("Account", "press", json!([])), window, cx)
        })
    });
    cx.run_until_parked();
    let result = result.await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(pressed.get(), 1);
    assert!(!view.read_with(cx, |view, _| view.tooltip.api().is_open()));
}

#[gpui::test]
fn hidden_retained_fields_keep_values_while_the_next_tab_appears(cx: &mut TestAppContext) {
    let (_view, tabs, cx) = mount_tabs(cx, "Settings", &["General", "Mail"], false);
    let newsletter = cx.new(|cx| AgentSwitch::new("Newsletter", Default::default(), cx));
    let reminders = cx.new(|cx| AgentSwitch::new("Reminders", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        let owner = agent.track(&tabs, Access::Interactive, cx);
        let first = agent.track(&newsletter, Access::Interactive, cx);
        let second = agent.track(&reminders, Access::Interactive, cx);
        agent
            .place_behind(&first, &owner, json!("General"), "General", cx)
            .unwrap();
        agent
            .place_behind(&second, &owner, json!("Mail"), "Mail", cx)
            .unwrap();
        agent
    });
    registry.update(cx, |agent, cx| {
        agent
            .act(&[step("Newsletter", "setChecked", json!(true))], cx)
            .unwrap();
        let outcome = agent.call(
            "act",
            &json_step("Reminders", "setChecked", json!([true])),
            cx,
        );
        assert_eq!(outcome["ok"], true, "{outcome}");
        assert!(
            outcome["appeared"]
                .as_array()
                .unwrap()
                .iter()
                .any(|info| info["label"] == "Reminders")
        );
        let values = outcome["values"].as_object().unwrap();
        assert!(
            values
                .iter()
                .any(|(key, value)| key.ends_with(" Newsletter") && value == true)
        );
        assert!(
            values
                .iter()
                .any(|(key, value)| key.ends_with(" Reminders") && value == true)
        );
    });
}

#[gpui::test]
fn missing_tab_item_names_the_tab_list_and_only_public_closed_children(cx: &mut TestAppContext) {
    let (_view, tabs, cx) = mount_tabs(cx, "Settings", &["General", "Members"], false);
    let invite = cx.new(|cx| AgentSwitch::new("Invite only", Default::default(), cx));
    let secret = cx.new(|cx| AgentSwitch::new("Private membership token", Default::default(), cx));
    let registry = cx.new(|cx| {
        let mut agent = Agent::default();
        let owner = agent.track(&tabs, Access::Interactive, cx);
        for (field, access) in [(&invite, Access::Interactive), (&secret, Access::Secret)] {
            let child = agent.track(field, access, cx);
            agent
                .place_behind(&child, &owner, json!("Members"), "Members", cx)
                .unwrap();
        }
        agent
    });
    registry.update(cx, |agent, cx| {
        let failure = agent
            .act(&[step("Settings", "setValue", json!("Missing"))], cx)
            .unwrap_err();
        assert!(failure.message.contains("Settings"), "{failure:?}");
        assert!(
            failure.message.contains("Members: Invite only"),
            "{failure:?}"
        );
        assert!(
            !failure.message.contains("Private membership token"),
            "{failure:?}"
        );
        assert_eq!(tabs.read(cx).inspect().value, json!("General"));
    });
}

#[gpui::test]
fn late_page_agent_tracks_controls_that_are_already_mounted(cx: &mut TestAppContext) {
    let (field, cx) =
        cx.add_window_view(|_, cx| AgentSwitch::new("Keep me signed in", Default::default(), cx));
    cx.run_until_parked();
    let agent = cx.update(|_, cx| gpui_ui_sdk::page::create_agent(cx));
    agent.entity().update(cx, |agent, cx| {
        agent.track(&field, Access::Interactive, cx);
    });
    cx.update(|_, cx| {
        let snapshot = agent.snapshot(cx);
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].label, "Keep me signed in");
    });
    agent.entity().update(cx, |agent, cx| {
        agent
            .act(&[step("Keep me signed in", "setChecked", json!(true))], cx)
            .unwrap();
        assert!(field.read(cx).checked());
    });
}
