use super::*;
use gpui::{Context, Entity, IntoElement, Render, VisualTestContext, Window, div, prelude::*};
use gpui_ui_sdk::{
    agent::AgentSwitch,
    agent::{Change, Observation, observe},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

struct Saves([Entity<AgentSwitch>; 2]);

impl Render for Saves {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.0.iter().cloned())
    }
}

fn save(writes: &Rc<Cell<usize>>, cx: &mut Context<AgentSwitch>) -> AgentSwitch {
    let writes = writes.clone();
    AgentSwitch::new("Save", Default::default(), cx).on_checked_change(move |_| {
        writes.set(writes.get() + 1);
        true
    })
}

struct Fixture {
    saves: Entity<Saves>,
    agent: Entity<Agent>,
    writes: [Rc<Cell<usize>>; 2],
    changes: Rc<RefCell<Vec<Change>>>,
    _subscription: gpui::Subscription,
}

struct Prompt {
    pending: gpui::Task<Value>,
    send: futures_channel::oneshot::Sender<bool>,
}

impl Prompt {
    async fn answer(self, accepted: bool, cx: &mut VisualTestContext) -> Value {
        self.send.send(accepted).unwrap();
        cx.run_until_parked();
        self.pending.await
    }

    fn cancel(self, cx: &mut VisualTestContext) {
        drop(self.pending);
        cx.run_until_parked();
        assert!(self.send.send(true).is_err());
    }
}

impl Fixture {
    fn mount(app: &mut TestAppContext, access: Access) -> (Self, &mut VisualTestContext) {
        let writes = [Rc::new(Cell::new(0)), Rc::new(Cell::new(0))];
        let (saves, cx) = app.add_window_view(|_, cx| {
            Saves(writes.each_ref().map(|count| cx.new(|cx| save(count, cx))))
        });
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(8);
            for view in saves.read(cx).0.clone() {
                agent.track(&view, access.clone(), cx);
            }
            agent
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let log = changes.clone();
        let subscription = cx.update(|_, app| {
            observe(
                &agent,
                Observation::Committed,
                move |change, _| {
                    log.borrow_mut().push(change.clone());
                },
                app,
            )
        });
        (
            Self {
                saves,
                agent,
                writes,
                changes,
                _subscription: subscription,
            },
            cx,
        )
    }

    fn prompt(&self, cx: &mut VisualTestContext, confirmation: Option<&'static str>) -> Prompt {
        let (send, receive) = futures_channel::oneshot::channel();
        let response = Rc::new(RefCell::new(Some(receive)));
        let prompt = response.clone();
        let pending = cx.update(|window, app| {
            self.agent.update(app, |a, cx| {
                a.call_in_with_approval(
                    "act",
                    &check_request("@2"),
                    Duration::from_secs(5),
                    move |info, goal| {
                        assert_eq!(info.id, "@2");
                        assert_eq!(info.label, "Save");
                        assert_eq!(info.confirm.as_deref(), confirmation);
                        assert_eq!(goal, step("@2", "setChecked", json!(true)));
                        let answer = prompt.take().unwrap();
                        async move { answer.await.unwrap() }
                    },
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        assert!(response.borrow().is_none());
        Prompt { pending, send }
    }

    fn assert_untouched(&self, cx: &VisualTestContext) {
        assert_eq!(self.writes.each_ref().map(|w| w.get()), [0, 0]);
        self.saves.read_with(cx, |saves, app| {
            assert!(saves.0.iter().all(|s| !s.read(app).checked()))
        });
        assert!(self.changes.borrow().is_empty());
        self.agent.read_with(cx, |a, _| {
            assert!(a.history().0.is_empty());
            assert_eq!(a.history().1, 0);
        });
    }
}

fn assert_ambiguous(result: &Value) {
    assert_eq!(result["ok"], false);
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("names 2 components")
    );
}

fn check_request(target: &str) -> Value {
    json!({"steps":[{"ref":target,"action":"setChecked","args":[true]}]})
}

#[gpui::test]
async fn immediate_window_answers_precede_the_deadline_and_pending_ones_expire(
    app: &mut TestAppContext,
) {
    let clock = app.executor();
    let (fixture, cx) = Fixture::mount(app, Access::Confirm("Save edits".into()));
    for answer in [None, Some(false), Some(true)] {
        let result = fixture.agent.update_in(cx, |agent, window, cx| {
            agent.call_in_with_approval(
                "act",
                &check_request("@2"),
                Duration::ZERO,
                move |info, step| {
                    assert_eq!(info.id, "@2");
                    assert_eq!(step.r#ref, info.id);
                    assert_eq!(info.confirm.as_deref(), Some("Save edits"));
                    async move {
                        match answer {
                            Some(allowed) => allowed,
                            None => std::future::pending().await,
                        }
                    }
                },
                window,
                cx,
            )
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(1));
        let outcome = result.await;
        match answer {
            None => assert!(
                outcome["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("No answer to setChecked on @2 in 0 ms")
            ),
            Some(false) => assert_eq!(outcome["error"]["message"], "Needs a person"),
            Some(true) => assert_eq!(outcome["ok"], true),
        }
        if answer != Some(true) {
            fixture.assert_untouched(cx);
        }
    }
    assert_eq!(fixture.writes.each_ref().map(|w| w.get()), [0, 1]);
    assert_eq!(fixture.changes.borrow().len(), 1);
}

#[gpui::test]
async fn pending_approval_cannot_follow_a_reused_reference(app: &mut TestAppContext) {
    // Public controls can reuse a ref. The host asks for approval on every write.
    let (fixture, cx) = Fixture::mount(app, Access::Interactive);
    let pending = fixture.prompt(cx, None);
    fixture.assert_untouched(cx);

    let replacement_writes = Rc::new(Cell::new(0));
    let replacement = cx.new(|cx| save(&replacement_writes, cx));
    fixture.saves.update(cx, |saves, cx| {
        saves.0[1] = replacement.clone();
        cx.notify();
    });
    cx.run_until_parked();
    fixture.agent.update(cx, |a, cx| {
        assert_eq!(a.track(&replacement, Access::Interactive, cx), "@2");
    });
    let result = pending.answer(true, cx).await;
    assert_eq!(replacement_writes.get(), 0);
    fixture.assert_untouched(cx);
    assert_eq!(result["ok"], false);

    let fresh = fixture.prompt(cx, None);
    assert_eq!(fresh.answer(true, cx).await["ok"], true);
    assert_eq!(replacement_writes.get(), 1);
    assert!(replacement.read_with(cx, |s, _| s.checked()));
    assert_eq!(fixture.writes.each_ref().map(|w| w.get()), [0, 0]);
}

#[gpui::test]
async fn changing_the_registered_label_invalidates_a_pending_approval(app: &mut TestAppContext) {
    let (fixture, cx) = Fixture::mount(app, Access::Confirm("Save edits".into()));
    let pending = fixture.prompt(cx, Some("Save edits"));
    let target = fixture.saves.read_with(cx, |saves, _| saves.0[1].clone());
    target.update(cx, |switch, cx| switch.set_label("Publish", cx));
    assert_eq!(pending.answer(true, cx).await["ok"], false);
    fixture.assert_untouched(cx);

    fixture.agent.update(cx, |agent, cx| {
        let rows = agent.snapshot(cx);
        assert_eq!(rows[1].id, "@2");
        assert_eq!(rows[1].label, "Publish");
        let result = agent.call_with(
            "act",
            &check_request("Publish"),
            |info, _| info.id == "@2" && info.label == "Publish",
            cx,
        );
        assert_eq!(result["ok"], true, "{result}");
    });
    assert_eq!(fixture.writes.each_ref().map(|w| w.get()), [0, 1]);
    assert_eq!(fixture.changes.borrow()[0].label, "Publish");
}

#[gpui::test]
async fn disabling_the_target_while_approval_is_pending_prevents_the_write(
    app: &mut TestAppContext,
) {
    let (fixture, cx) = Fixture::mount(app, Access::Confirm("Save edits".into()));
    let pending = fixture.prompt(cx, Some("Save edits"));
    let target = fixture.saves.read_with(cx, |saves, _| saves.0[1].clone());
    target.update(cx, |switch, cx| switch.set_form_disabled(true, cx));
    assert_eq!(pending.answer(true, cx).await["ok"], false);
    fixture.assert_untouched(cx);

    target.update(cx, |switch, cx| switch.set_form_disabled(false, cx));
    let fresh = fixture.prompt(cx, Some("Save edits"));
    assert_eq!(fresh.answer(true, cx).await["ok"], true);
    assert_eq!(fixture.writes.each_ref().map(|w| w.get()), [0, 1]);
    assert!(target.read_with(cx, |switch, _| switch.checked()));
}

#[gpui::test]
async fn duplicate_labels_require_an_explicit_approval_for_each_attempt(app: &mut TestAppContext) {
    let (fixture, cx) = Fixture::mount(app, Access::Confirm("Save edits".into()));
    let ambiguous = cx.update(|window, app| {
        fixture.agent.update(app, |a, cx| {
            a.call_in_with_approval(
                "act",
                &check_request("Save"),
                Duration::ZERO,
                |_, _| -> std::future::Ready<bool> { panic!("ambiguous request prompted") },
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_ambiguous(&ambiguous.await);
    fixture.assert_untouched(cx);

    let denied = fixture.prompt(cx, Some("Save edits"));
    assert_eq!(
        denied.answer(false, cx).await["error"]["message"],
        "Needs a person"
    );
    fixture.assert_untouched(cx);

    let canceled = fixture.prompt(cx, Some("Save edits"));
    canceled.cancel(cx);
    fixture.assert_untouched(cx);

    let approved = fixture.prompt(cx, Some("Save edits"));
    fixture.assert_untouched(cx);
    let result = approved.answer(true, cx).await;
    assert_eq!(result["ok"], true);
    assert_eq!(result["steps"][0]["ref"], "@2");
    assert_eq!(
        result["steps"][0]["changes"],
        json!([{
            "component": "switch", "label": "Save", "key": "checked", "value": true
        }])
    );
    assert_eq!(fixture.writes.each_ref().map(|w| w.get()), [0, 1]);
    fixture.saves.read_with(cx, |saves, app| {
        assert!(!saves.0[0].read(app).checked());
        assert!(saves.0[1].read(app).checked());
    });
    let changes = fixture.changes.borrow();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].id, "@2");
    assert_eq!(changes[0].source, Source::Agent);
    assert_eq!(changes[0].previous, false);
    assert_eq!(changes[0].value, true);
    fixture.agent.read_with(cx, |agent, _| {
        let (history, cursor) = agent.history();
        assert_eq!(cursor, 1);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "@2");
        assert_eq!(history[0].value, true);
    });
}

#[gpui::test]
fn bare_press_does_not_choose_between_independent_controls_named_save(app: &mut TestAppContext) {
    use gpui_ui_sdk::{
        button::{AgentButton, Pressed},
        overlays::{OverlayHost, PopupControl},
    };
    let (host, cx) = app.add_window_view(OverlayHost::empty);
    let button = cx.new(|cx| AgentButton::new("Save", cx));
    let popup = cx.new(|_| PopupControl::new("Save", &host, || panic!("opened the wrong control")));
    let switch = cx.new(|cx| AgentSwitch::new("Save", Default::default(), cx));
    let writes = Rc::new(Cell::new(0));
    let count = writes.clone();
    let agent = cx.new(|cx| {
        cx.subscribe(&button, move |_, _, _: &Pressed, _| {
            count.set(count.get() + 1)
        })
        .detach();
        let mut a = Agent::new(8);
        a.track(&button, Access::Confirm("Save edits".into()), cx);
        a.track(&popup, Access::Confirm("Save edits".into()), cx);
        a.track(&switch, Access::Confirm("Save edits".into()), cx);
        a
    });
    let press = |target: &str| json!({"steps":[{"ref":target,"action":"press"}]});
    let ambiguous = agent.update(cx, |a, cx| {
        a.call_with("act", &press("Save"), |_, _| true, cx)
    });
    assert_eq!(writes.get(), 0);
    assert_ambiguous(&ambiguous);
    let unique_action = agent.update(cx, |a, cx| {
        a.call_with(
            "act",
            &check_request("Save"),
            |info, goal| {
                assert_eq!(info.id, "@3");
                assert_eq!(goal.action, "setChecked");
                true
            },
            cx,
        )
    });
    assert_eq!(unique_action["ok"], true);
    assert!(switch.read_with(cx, |s, _| s.checked()));
    assert_eq!(writes.get(), 0);
    let explicit = agent.update(cx, |a, cx| {
        a.call_with("act", &press("@1"), |info, _| info.id == "@1", cx)
    });
    assert_eq!(explicit["ok"], true);
    assert_eq!(writes.get(), 1);
}

#[gpui::test]
async fn new_section_confirmation_requires_fresh_approval(app: &mut TestAppContext) {
    let (fixture, cx) = Fixture::mount(app, Access::Interactive);
    let section = cx.new(|_| Disclosure::new("Billing", true));
    fixture
        .agent
        .update(cx, |agent, cx| agent.place("@2", "Billing", true, cx));
    let pending = fixture.prompt(cx, None);
    fixture.agent.update(cx, |agent, cx| {
        let parent = agent.track(&section, Access::Confirm("Changes billing".into()), cx);
        agent
            .place_behind("@2", &parent, json!(true), "Billing", cx)
            .unwrap();
    });
    assert_eq!(pending.answer(true, cx).await["ok"], false);
    fixture.assert_untouched(cx);
    let fresh = fixture.prompt(cx, Some("Changes billing"));
    assert_eq!(fresh.answer(true, cx).await["ok"], true);
    assert_eq!(fixture.writes.each_ref().map(|w| w.get()), [0, 1]);
}

#[gpui::test]
fn open_state_does_not_disambiguate_a_toggle(app: &mut TestAppContext) {
    let panels = [true, false].map(|open| app.new(|_| Disclosure::new("Save", open)));
    let agent = app.new(|cx| {
        let mut agent = Agent::new(8);
        for panel in &panels {
            agent.track(panel, Access::Confirm("Toggle section".into()), cx);
        }
        agent
    });
    let toggle = |target: &str| json!({"steps":[{"ref":target,"action":"toggle"}]});
    agent.update(app, |agent, cx| {
        let result = agent.call_with("act", &toggle("Save"), |_, _| true, cx);
        assert!(panels[0].read(cx).is_open());
        assert!(!panels[1].read(cx).is_open());
        assert_ambiguous(&result);
        assert!(agent.history().0.is_empty());
        let result = agent.call_with("act", &toggle("@2"), |info, _| info.id == "@2", cx);
        assert_eq!(result["ok"], true);
        assert!(panels.iter().all(|panel| panel.read(cx).is_open()));
    });
}

#[gpui::test]
async fn canceling_a_queued_call_keeps_the_first_approval_and_drops_only_the_waiter(
    app: &mut TestAppContext,
) {
    let (fixture, cx) = Fixture::mount(app, Access::Confirm("Save".into()));
    let first = fixture.prompt(cx, Some("Save"));
    let (queued, invalid) = cx.update(|window, app| {
        fixture.agent.update(app, |agent, cx| {
            let queued = agent.call_in_with_approval(
                "act",
                &check_request("@1"),
                Duration::ZERO,
                |_, _| -> std::future::Ready<bool> { panic!("canceled request ran") },
                window,
                cx,
            );
            let invalid = agent.call_in(
                "act",
                &json!({"steps":[{"ref":"@1","action":"toggle","unexpected":true}]}),
                window,
                cx,
            );
            (queued, invalid)
        })
    });
    cx.run_until_parked();
    drop(queued);
    cx.run_until_parked();
    let bad = invalid.await;
    assert_eq!(bad["ok"], false);
    assert_eq!(bad["steps"], json!([]));
    fixture.assert_untouched(cx);
    assert_eq!(first.answer(true, cx).await["ok"], true);
    assert_eq!(fixture.writes.each_ref().map(|v| v.get()), [0, 1]);
    let after = cx.update(|window, app| {
        fixture
            .agent
            .update(app, |a, cx| a.call_in("snapshot", &json!({}), window, cx))
    });
    cx.run_until_parked();
    assert_eq!(after.await.as_array().unwrap().len(), 2);
}
