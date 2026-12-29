use super::*;
use crate::{
    agent::{Access, Agent, Query},
    kernel::ChangeReason,
    overlays::{OverlayEvent, Placement},
};
use futures_channel::oneshot;
use gpui::{AppContext, IntoElement, Styled, TestAppContext, div, px};
use std::cell::Cell;

fn popup() -> Popup {
    Popup::new(
        "Internal surface title",
        Placement::new(Default::default()),
        |_, _| div().w(px(140.)).h(px(90.)).into_any_element(),
    )
}

fn fixture(
    cx: &mut TestAppContext,
    factory: impl Fn() -> Option<Popup> + 'static,
    access: Access,
) -> (
    Entity<OverlayHost>,
    Entity<PopupControl>,
    Entity<Agent>,
    &mut gpui::VisualTestContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let control = cx.new(|_| PopupControl::new("Tom Becker", &host, factory).trigger("auto-1"));
    let agent = cx.new(|_| Agent::default().with_overlay_host(&host));
    agent.update(cx, |agent, cx| {
        agent.track(&control, access, cx);
    });
    (host, control, agent, cx)
}

fn press(
    agent: &Entity<Agent>,
    text: Option<&str>,
    cx: &mut gpui::VisualTestContext,
) -> Task<Value> {
    let args = text.map(|text| vec![text]).unwrap_or_default();
    agent.update_in(cx, |agent, window, cx| {
        agent.call_in(
            "act",
            &json!({"steps": [{"ref":"Tom Becker","action":"press","args":args}]}),
            window,
            cx,
        )
    })
}

#[gpui::test]
async fn popup_agent_opens_and_presses_a_named_public_button(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let count = clicks.clone();
    let (host, _control, agent, cx) = fixture(
        cx,
        move || {
            let count = count.clone();
            Some(
                popup().agent_button(PopupAgentButton::new("Remove", move |popup, _, _| {
                    assert_eq!(popup.open_reason(), OpenReason::Agent);
                    count.set(count.get() + 1);
                    Task::ready(Ok(()))
                })),
            )
        },
        Access::Interactive,
    );
    assert_eq!(press(&agent, Some("remove"), cx).await["ok"], true);
    assert_eq!(clicks.get(), 1);
    assert!(cx.read(|cx| host.read(cx).top().is_some()));
}

#[gpui::test]
async fn closed_popup_activates_a_public_button_through_both_action_aliases(
    cx: &mut TestAppContext,
) {
    for action in ["setValue", "click"] {
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let (_host, _control, agent, cx) = fixture(
            cx,
            move || {
                let seen = seen.clone();
                Some(
                    popup().agent_button(PopupAgentButton::new("Remove", move |_, _, _| {
                        seen.set(seen.get() + 1);
                        Task::ready(Ok(()))
                    })),
                )
            },
            Access::Interactive,
        );
        let result = agent
            .update_in(cx, |a, window, cx| {
                a.call_in(
                    "act",
                    &json!({"steps":[{"ref":"Tom Becker","action":action,"args":["Remove"]}]}),
                    window,
                    cx,
                )
            })
            .await;
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(count.get(), 1);
    }
}

#[gpui::test]
async fn popup_agent_label_order_and_near_misses(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let history = calls.clone();
    let (_, control, agent, cx) = fixture(
        cx,
        move || {
            Some(
                ["Edit", "Mark paid", "Archive"]
                    .into_iter()
                    .fold(popup(), |popup, label| {
                        let history = history.clone();
                        popup.agent_button(PopupAgentButton::new(label, move |_, _, _| {
                            history.borrow_mut().push(label);
                            Task::ready(Ok(()))
                        }))
                    }),
            )
        },
        Access::Interactive,
    );
    assert_eq!(press(&agent, None, cx).await["ok"], true);
    assert_eq!(
        cx.read(|cx| control.read(cx).inspect().properties["open"].clone()),
        true
    );
    for text in ["Mark as paid", "Mark it paid now"] {
        assert_eq!(press(&agent, Some(text), cx).await["ok"], true);
    }
    for text in ["Paid mark", "Do not mark paid", "Archive order"] {
        let result = press(&agent, Some(text), cx).await;
        assert!(
            result["error"]["message"]
                .as_str()
                .unwrap()
                .contains(&format!("No button \"{text}\""))
        );
    }
    assert_eq!(*calls.borrow(), ["Mark paid", "Mark paid"]);
}

#[gpui::test]
async fn popup_agent_empty_press_opens_keyed_trigger(cx: &mut TestAppContext) {
    let (host, _control, agent, cx) = fixture(cx, || Some(popup()), Access::Interactive);
    assert_eq!(press(&agent, None, cx).await["ok"], true);
    cx.read(|cx| {
        let host = host.read(cx);
        let entry = host.entry(host.top().unwrap()).unwrap();
        assert_eq!(
            entry.popup.read(cx).active_trigger(),
            Some(&ElementId::from("auto-1"))
        );
    });
}

fn disabled() -> Popup {
    popup().agent_button(
        PopupAgentButton::new("Remove", |_, _, _| {
            panic!("Disabled button activated");
        })
        .enabled_when(|_, _| false),
    )
}

#[gpui::test]
async fn popup_agent_requires_a_named_press_when_triggers_are_shared(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let control = cx.new(|_| {
        PopupControl::new("Tom Becker", &host, || Some(popup()))
            .named_trigger(0, "alpha", "Edit Alpha", Some("Alpha".into()))
            .named_trigger(1, "beta", "Edit Beta", Some("Beta".into()))
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default().with_overlay_host(&host);
        agent.track(&control, Access::Interactive, cx);
        agent
    });

    let unnamed = press(&agent, None, cx).await;
    assert_eq!(unnamed["ok"], false);
    assert_eq!(unnamed["error"]["message"], "Name the trigger to press");
    assert_eq!(cx.read(|cx| host.read(cx).top()), None);

    let ambiguous = press(&agent, Some("Edit"), cx).await;
    assert_eq!(ambiguous["ok"], false);
    assert!(
        ambiguous["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("names 2 buttons"))
    );
    assert_eq!(cx.read(|cx| host.read(cx).top()), None);

    let named = press(&agent, Some("Beta"), cx).await;
    assert_eq!(named["ok"], true, "{named}");
    let layer = cx.read(|cx| host.read(cx).top().unwrap());
    let unnamed = press(&agent, None, cx).await;
    assert_eq!(unnamed["ok"], false);
    assert_eq!(unnamed["error"]["message"], "Name the button to press");
    assert_eq!(cx.read(|cx| host.read(cx).top()), Some(layer));
    cx.read(|cx| {
        let host = host.read(cx);
        let popup = host.entry(host.top().unwrap()).unwrap().popup.read(cx);
        assert_eq!(
            popup.payload().map(|payload| payload.as_str()),
            Some("Beta")
        );
        assert_eq!(popup.active_trigger, Some("beta".into()));
    });
}

#[gpui::test]
async fn popup_agent_confirmation_without_approver_only_rolls_back_its_own_opening(
    cx: &mut TestAppContext,
) {
    fn marked_popup() -> Popup {
        popup().agent_button(
            PopupAgentButton::new("Remove", |_, _, _| panic!("Unapproved button activated"))
                .confirm("Removes Tom from the team"),
        )
    }
    let (host, control, agent, cx) = fixture(cx, || Some(marked_popup()), Access::Interactive);
    let expected =
        "Needs a person: \"Removes Tom from the team\". Ask them to press \"Remove\" themselves.";

    let automatic = press(&agent, Some("Remove"), cx).await;
    assert_eq!(automatic["ok"], false);
    assert_eq!(automatic["error"]["message"], expected);
    assert_eq!(cx.read(|cx| host.read(cx).top()), None);

    let owner_opened = host.update_in(cx, |host, window, cx| {
        let popup = control.read(cx).bind(marked_popup());
        host.open(popup, window, cx).0
    });
    let owner = press(&agent, Some("Remove"), cx).await;
    assert_eq!(owner["ok"], false);
    assert_eq!(owner["error"]["message"], expected);
    assert_eq!(cx.read(|cx| host.read(cx).top()), Some(owner_opened));
}

#[gpui::test]
async fn popup_agent_disabled_press_closes_only_its_own_opening(cx: &mut TestAppContext) {
    let (host, control, agent, cx) = fixture(cx, || Some(disabled()), Access::Interactive);
    let result = press(&agent, Some("Remove"), cx).await;
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["message"], "\"Remove\" is disabled now.");
    assert_eq!(cx.read(|cx| host.read(cx).top()), None);

    let id = host.update_in(cx, |host, window, cx| {
        let popup = control.read(cx).bind(disabled());
        host.open(popup, window, cx).0
    });
    assert_eq!(press(&agent, Some("Remove"), cx).await["ok"], false);
    assert_eq!(cx.read(|cx| host.read(cx).top()), Some(id));
}

#[gpui::test]
async fn popup_agent_rechecks_disabled_after_confirmation(cx: &mut TestAppContext) {
    let disabled = Rc::new(Cell::new(false));
    let (send, approval) = oneshot::channel();
    let approval = Rc::new(RefCell::new(Some(approval)));
    let enabled = disabled.clone();
    let started = Rc::new(Cell::new(false));
    let ask_started = started.clone();
    let (host, _control, agent, cx) = fixture(
        cx,
        move || {
            let approval = approval.clone();
            let enabled = enabled.clone();
            let ask_started = ask_started.clone();
            Some(
                popup().agent_button(
                    PopupAgentButton::new("Remove", |_, _, _| {
                        panic!("Disabled button activated");
                    })
                    .enabled_when(move |_, _| !enabled.get())
                    .confirm_with(
                        "Removes Tom from the team",
                        move |prompt, _, cx| {
                            assert_eq!(prompt, "Removes Tom from the team");
                            ask_started.set(true);
                            let approval = approval.borrow_mut().take().unwrap();
                            cx.background_executor()
                                .spawn(async move { approval.await.unwrap() })
                        },
                    ),
                ),
            )
        },
        Access::Interactive,
    );
    let result = press(&agent, Some("Remove"), cx);
    cx.run_until_parked();
    assert!(started.get());
    assert!(cx.read(|cx| host.read(cx).top().is_some()));
    disabled.set(true);
    send.send(true).unwrap();
    let result = result.await;
    assert_eq!(result["error"]["message"], "\"Remove\" is disabled now.");
    assert_eq!(cx.read(|cx| host.read(cx).top()), None);
}

#[gpui::test]
async fn popup_agent_preflight_refusal_and_query_leave_it_closed(cx: &mut TestAppContext) {
    let (host, _control, agent, cx) = fixture(
        cx,
        || panic!("Refused press opened"),
        Access::Confirm("Confirm".into()),
    );
    cx.read(|cx| {
        let found = agent.read(cx).query(&Query::default(), cx);
        assert_eq!(found.len(), 1);
        assert!(found[0].state.items.is_empty());
    });
    assert_eq!(press(&agent, Some("Remove"), cx).await["ok"], false);
    assert_eq!(cx.read(|cx| host.read(cx).top()), None);
}

#[gpui::test]
async fn popup_agent_button_refusal_requests_close_and_respects_owner_veto(
    cx: &mut TestAppContext,
) {
    let veto = Rc::new(Cell::new(false));
    let owner = veto.clone();
    let (host, _control, agent, cx) = fixture(
        cx,
        move || {
            let owner = owner.clone();
            Some(
                popup()
                    .on_close_request(move |reason, _| {
                        assert_eq!(reason, ChangeReason::Imperative);
                        !owner.get()
                    })
                    .agent_button(
                        PopupAgentButton::new("Remove", |_, _, _| {
                            panic!("Refused button activated");
                        })
                        .confirm_with("Removes Tom from the team", |_, _, _| Task::ready(false)),
                    ),
            )
        },
        Access::Interactive,
    );
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
    });
    for refuse_close in [false, true] {
        veto.set(refuse_close);
        let result = press(&agent, Some("Remove"), cx).await;
        assert_eq!(
            result["error"]["message"],
            "The person said no to \"Removes Tom from the team\"."
        );
        assert_eq!(cx.read(|cx| host.read(cx).top().is_some()), refuse_close);
    }
    assert!(matches!(
        events.borrow().as_slice(),
        [OverlayEvent::Opened(open), OverlayEvent::Closed { id, .. }, OverlayEvent::Opened(_)] if open == id
    ));
}

#[gpui::test]
async fn popup_agent_secret_registration_exposes_no_button_labels(cx: &mut TestAppContext) {
    let (host, control, agent, cx) = fixture(cx, || panic!("Private popup opened"), Access::Secret);
    host.update_in(cx, |host, window, cx| {
        let popup = control.read(cx).bind(disabled());
        host.open(popup, window, cx);
    });
    cx.read(|cx| {
        let components = agent.read(cx).query(&Query::default(), cx);
        assert!(
            !serde_json::to_string(&components)
                .unwrap()
                .contains("Remove")
        );
    });
    assert_eq!(press(&agent, Some("Remove"), cx).await["ok"], false);
}

#[gpui::test]
async fn popup_agent_failed_activation_respects_controlled_close(cx: &mut TestAppContext) {
    let requests = Rc::new(Cell::new(0));
    let count = requests.clone();
    let (host, control, agent, cx) = fixture(
        cx,
        move || {
            let count = count.clone();
            Some(
                popup()
                    .controlled()
                    .on_close_request(move |_, _| {
                        count.set(count.get() + 1);
                        true
                    })
                    .agent_button(PopupAgentButton::new("Remove", |_, _, _| {
                        Task::ready(Err("Removal failed".into()))
                    })),
            )
        },
        Access::Interactive,
    );
    assert_eq!(
        press(&agent, Some("Remove"), cx).await["error"]["message"],
        "Removal failed"
    );
    assert_eq!(requests.get(), 1);
    let id = cx.read(|cx| control.read(cx).layer().unwrap());
    host.update_in(cx, |host, window, cx| {
        assert!(host.apply_controlled_close(id, window, cx));
    });
    assert_eq!(cx.read(|cx| control.read(cx).layer()), None);
    assert_eq!(requests.get(), 1);
}

#[gpui::test]
async fn popup_agent_pending_confirmation_cannot_activate_or_close_a_replacement(
    cx: &mut TestAppContext,
) {
    let (send, approval) = oneshot::channel();
    let approval = Rc::new(RefCell::new(Some(approval)));
    let (host, control, agent, cx) = fixture(
        cx,
        move || {
            let approval = approval.clone();
            Some(
                popup().agent_button(
                    PopupAgentButton::new("Remove", |_, _, _| panic!("Old button activated"))
                        .confirm_with("Remove", move |_, _, cx| {
                            let approval = approval.borrow_mut().take().unwrap();
                            cx.background_executor()
                                .spawn(async move { approval.await.unwrap() })
                        }),
                ),
            )
        },
        Access::Interactive,
    );
    let result = press(&agent, Some("Remove"), cx);
    cx.run_until_parked();
    let replacement = host.update_in(cx, |host, window, cx| {
        let first = host.top().unwrap();
        assert!(host.close(first, None, window, cx));
        let popup = control.read(cx).bind(disabled());
        host.open(popup, window, cx).0
    });
    send.send(true).unwrap();
    assert_eq!(result.await["ok"], false);
    assert_eq!(cx.read(|cx| host.read(cx).top()), Some(replacement));
}

#[gpui::test]
async fn popup_agent_refusal_waits_for_animated_dialog_exit(cx: &mut TestAppContext) {
    use crate::{motion::PresenceMotion, overlays::Popup};

    let (send, approval) = oneshot::channel();
    let approval = Rc::new(RefCell::new(Some(approval)));
    let (host, _control, agent, cx) = fixture(
        cx,
        move || {
            let approval = approval.clone();
            Some(
                Popup::centered("Dialog", gpui::Role::Dialog, |_, _| {
                    div().into_any_element()
                })
                .transition(PresenceMotion::default())
                .agent_button(
                    PopupAgentButton::new("Remove", |_, _, _| {
                        panic!("Refused button activated");
                    })
                    .confirm_with("Remove", move |_, _, cx| {
                        let reply = approval.borrow_mut().take().unwrap();
                        cx.background_executor()
                            .spawn(async move { reply.await.unwrap() })
                    }),
                ),
            )
        },
        Access::Interactive,
    );

    let result = press(&agent, Some("Remove"), cx);
    let finished = Rc::new(Cell::new(false));
    let observed = finished.clone();
    let result = cx.update(|window, cx| {
        window.spawn(cx, async move |_| {
            let result = result.await;
            observed.set(true);
            result
        })
    });
    let clock = cx.cx.executor();
    let duration = PresenceMotion::default().duration;
    cx.run_until_parked();
    clock.advance_clock(duration);
    cx.run_until_parked();
    send.send(false).unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        let host = host.read(cx);
        assert!(host.top().is_none());
        assert!(!host.exiting.is_empty());
    });
    assert!(!finished.get());
    clock.advance_clock(duration + Duration::from_millis(32));
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(16));
    cx.run_until_parked();
    assert_eq!(result.await["ok"], false);
    assert!(cx.read(|cx| host.read(cx).exiting.is_empty()));
}

#[gpui::test]
async fn popup_agent_missing_or_ambiguous_button_rolls_back_its_opening(cx: &mut TestAppContext) {
    let (host, control, agent, cx) = fixture(
        cx,
        || {
            Some(
                ["Remove", "Remove"]
                    .into_iter()
                    .fold(popup(), |popup, label| {
                        popup.agent_button(PopupAgentButton::new(label, |_, _, _| {
                            panic!("An ambiguous button activated");
                        }))
                    }),
            )
        },
        Access::Interactive,
    );
    for (text, error) in [("Archive", "No button"), ("Remove", "names 2 buttons")] {
        let result = press(&agent, Some(text), cx).await;
        assert!(result["error"]["message"].as_str().unwrap().contains(error));
        assert_eq!(cx.read(|cx| host.read(cx).top()), None);
        assert_eq!(cx.read(|cx| control.read(cx).layer()), None);
    }
}

#[gpui::test]
async fn named_press_reaches_an_already_open_modal(cx: &mut TestAppContext) {
    let clicks = Rc::new(Cell::new(0));
    let count = clicks.clone();
    let (_host, _control, agent, cx) = fixture(
        cx,
        move || {
            let count = count.clone();
            Some(
                crate::overlays::Popup::centered("Dialog", gpui::Role::Dialog, |_, _| {
                    div().into_any_element()
                })
                .agent_button(PopupAgentButton::new("Remove", move |_, _, _| {
                    count.set(count.get() + 1);
                    Task::ready(Ok(()))
                })),
            )
        },
        Access::Interactive,
    );
    assert_eq!(press(&agent, None, cx).await["ok"], true);
    let result = agent
        .update_in(cx, |a, window, cx| {
            a.call_in(
                "act",
                &json!({"steps":[{"ref":"Remove","action":"press"}]}),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(clicks.get(), 1);
}

#[gpui::test]
async fn row_press_prefers_the_open_popup_over_a_standalone_button(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let clicks = Rc::new(Cell::new(0));
    let count = clicks.clone();
    let control = cx.new(|_| {
        PopupControl::new("Actions", &host, move || {
            let count = count.clone();
            Some(
                popup().agent_button(PopupAgentButton::new("Delete", move |_, _, _| {
                    count.set(count.get() + 1);
                    Task::ready(Ok(()))
                })),
            )
        })
    });
    let button = cx.new(|cx| crate::button::AgentButton::new("Delete", cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default().with_overlay_host(&host);
        agent.track_in_row(&button, Access::Interactive, "Order 1042", cx);
        agent.track_in_row(&control, Access::Interactive, "Order 1042", cx);
        agent
    });
    let result = agent
        .update_in(cx, |agent, window, cx| {
            agent.call_in(
                "act",
                &json!({"steps":[
                    {"ref":"Actions","action":"press"},
                    {"ref":"1042","action":"press","args":["Delete"]}
                ]}),
                window,
                cx,
            )
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(clicks.get(), 1);
}
