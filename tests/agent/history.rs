use super::*;
use gpui::{Context, Entity, IntoElement, Render, VisualTestContext, Window, div, prelude::*};
use gpui_ui_sdk::{
    agent::Change,
    checks::AgentSwitch,
    numeric::{NumberInput, NumberInputChanged},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

struct Form {
    amount: Entity<NumberInput>,
    secondary_switch: Entity<AgentSwitch>,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(self.amount.clone())
            .child(self.secondary_switch.clone())
    }
}

fn amount(window: &mut Window, cx: &mut Context<NumberInput>) -> NumberInput {
    NumberInput::new("Amount", Some(1.), Default::default(), window, cx).with_controlled_value()
}

struct Position {
    cursor: usize,
    len: usize,
}

struct Fixture {
    amount_ref: String,
    switch_ref: String,
    clock: gpui::BackgroundExecutor,
    form: Entity<Form>,
    agent: Entity<Agent>,
    requests: Rc<RefCell<Vec<Option<f64>>>>,
    changes: Rc<RefCell<Vec<Change>>>,
    _listeners: [gpui::Subscription; 2],
}

impl Fixture {
    fn mount(app: &mut TestAppContext) -> (Self, &mut VisualTestContext) {
        let clock = app.executor();
        let (form, cx) = app.add_window_view(|window, cx| Form {
            amount: cx.new(|cx| amount(window, cx)),
            secondary_switch: cx.new(|cx| AgentSwitch::new("Secondary", Default::default(), cx)),
        });
        cx.simulate_accessibility_activation();
        let agent = cx.new(|_| Agent::new(8));
        let (amount_ref, switch_ref) = agent.update(cx, |agent, cx| {
            let amount = form.read(cx).amount.clone();
            let switch = form.read(cx).secondary_switch.clone();
            (
                agent.track(&amount, Access::Interactive, cx),
                agent.track(&switch, Access::Interactive, cx),
            )
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let proposals = requests.clone();
        let events = changes.clone();
        let listeners = cx.update(|_, app| {
            [
                app.subscribe(
                    &form.read(app).amount.clone(),
                    move |_, e: &NumberInputChanged, _| {
                        proposals.borrow_mut().push(e.0);
                    },
                ),
                app.subscribe(&agent, move |_, e: &Change, _| {
                    events.borrow_mut().push(e.clone());
                }),
            ]
        });
        (
            Self {
                clock,
                amount_ref,
                switch_ref,
                form,
                agent,
                requests,
                changes,
                _listeners: listeners,
            },
            cx,
        )
    }

    fn poll_owner(&self, cx: &mut VisualTestContext) {
        self.clock.advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }

    fn accept(&self, value: f64, cx: &mut VisualTestContext) {
        assert_eq!(self.requests.take(), [Some(value)]);
        let field = self.form.read_with(cx, |form, _| form.amount.clone());
        field.update(cx, |field, cx| field.set_controlled_value(Some(value), cx));
        cx.run_until_parked();
    }

    async fn edit_amount(&self, cx: &mut VisualTestContext) {
        let edit = cx.update(|window, app| {
            self.agent.update(app, |a, cx| {
                a.call_in(
                    "act",
                    &json!({"steps":[step(&self.amount_ref, "setValue", json!(2))]}),
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        self.accept(2., cx);
        self.poll_owner(cx);
        assert_eq!(edit.await["ok"], true);
        assert_eq!(self.changes.take().last().unwrap().source, Source::Agent);
    }

    fn seek(&self, to: usize, cx: &mut VisualTestContext) -> gpui::Task<Result<(), String>> {
        let task =
            cx.update(|window, app| self.agent.update(app, |a, cx| a.seek_in(to, window, cx)));
        cx.run_until_parked();
        task
    }

    fn assert_state(
        &self,
        cx: &mut VisualTestContext,
        amount: f64,
        secondary_switch: bool,
        position: Position,
    ) {
        self.form.read_with(cx, |form, app| {
            assert_eq!(form.amount.read(app).value(), Some(amount));
            assert_eq!(form.secondary_switch.read(app).checked(), secondary_switch);
            let (entries, at) = self.agent.read(app).history();
            assert_eq!(at, position.cursor);
            assert_eq!(entries.len(), position.len);
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
            let tree: Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let field = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .map(|node| &node["aria"])
                .find(|aria| aria["role"] == "SpinButton" && aria["label"] == "Amount")
                .expect("mounted Amount spin button");
            assert_eq!(field["value"], amount.to_string(), "{field}");
        });
    }
}

#[gpui::test]
async fn delayed_restore_moves_history_once_when_the_owner_accepts(app: &mut TestAppContext) {
    let (fixture, cx) = Fixture::mount(app);
    fixture.edit_amount(cx).await;
    let undo = fixture.seek(0, cx);
    fixture.clock.advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    fixture.assert_state(cx, 2., false, Position { cursor: 1, len: 1 });
    assert!(fixture.changes.borrow().is_empty());

    fixture.accept(1., cx);
    fixture.assert_state(cx, 1., false, Position { cursor: 0, len: 1 });
    fixture.poll_owner(cx);
    undo.await.unwrap();
    fixture.assert_state(cx, 1., false, Position { cursor: 0, len: 1 });
    let events = fixture.changes.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].source, Source::History);
    assert_eq!(events[0].id, fixture.amount_ref);
    assert_eq!(events[0].previous, 2.);
    assert_eq!(events[0].value, 1.);
}

#[gpui::test]
async fn timed_out_restore_keeps_the_switch_edit_and_allows_a_retry(app: &mut TestAppContext) {
    let (fixture, cx) = Fixture::mount(app);
    let secondary_switch = fixture
        .form
        .read_with(cx, |form, _| form.secondary_switch.clone());
    secondary_switch.update(cx, |switch, cx| switch.set_checked(true, cx));
    cx.run_until_parked();
    fixture.edit_amount(cx).await;
    let undo = fixture.seek(0, cx);
    fixture.clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(
        undo.await.unwrap_err(),
        "The owner did not accept the saved value"
    );
    assert_eq!(fixture.requests.take(), [Some(1.)]);
    fixture.assert_state(cx, 2., true, Position { cursor: 2, len: 2 });
    assert!(fixture.changes.borrow().is_empty());

    let retry = fixture.seek(1, cx);
    fixture.accept(1., cx);
    fixture.poll_owner(cx);
    retry.await.unwrap();
    fixture.assert_state(cx, 1., true, Position { cursor: 1, len: 2 });
}

#[gpui::test]
async fn pending_restore_cannot_follow_a_reused_reference(app: &mut TestAppContext) {
    let (fixture, cx) = Fixture::mount(app);
    fixture.edit_amount(cx).await;
    let undo = fixture.seek(0, cx);
    assert_eq!(fixture.requests.take(), [Some(1.)]);

    // Match the original name and current value so the public ref looks unchanged.
    let replacement = cx.update(|window, app| {
        app.new(|cx| NumberInput::new("Amount", Some(2.), Default::default(), window, cx))
    });
    fixture.form.update(cx, |form, cx| {
        form.amount = replacement.clone();
        cx.notify();
    });
    cx.run_until_parked();
    fixture.agent.update(cx, |a, cx| {
        assert_eq!(
            a.track(&replacement, Access::Interactive, cx),
            fixture.amount_ref
        );
    });
    fixture.poll_owner(cx);
    assert_eq!(
        undo.await.unwrap_err(),
        "History restoration was superseded"
    );
    fixture.assert_state(cx, 2., false, Position { cursor: 1, len: 1 });
    assert!(fixture.changes.borrow().is_empty());

    let retry = fixture.seek(0, cx);
    assert_eq!(retry.await.unwrap_err(), "The original control was removed");
    fixture.assert_state(cx, 2., false, Position { cursor: 1, len: 1 });
    fixture.agent.update(cx, |a, cx| {
        a.act(&[step(&fixture.amount_ref, "setValue", json!(3))], cx)
            .unwrap();
    });
    fixture.assert_state(cx, 3., false, Position { cursor: 2, len: 2 });
    fixture.seek(1, cx).await.unwrap();
    fixture.assert_state(cx, 2., false, Position { cursor: 1, len: 2 });
}

#[gpui::test]
async fn selective_undo_preserves_the_last_human_edit_and_reports_the_controlled_number(
    app: &mut TestAppContext,
) {
    let (fixture, cx) = Fixture::mount(app);
    fixture.agent.update(cx, |a, cx| {
        a.act(&[step(&fixture.switch_ref, "setChecked", json!(true))], cx)
            .unwrap();
    });
    fixture.edit_amount(cx).await;

    // The user ends on the same value as the agent. Restoring the original
    // switch value would silently discard that choice.
    let secondary_switch = fixture
        .form
        .read_with(cx, |form, _| form.secondary_switch.clone());
    for checked in [false, true] {
        secondary_switch.update(cx, |switch, cx| switch.set_checked(checked, cx));
        cx.run_until_parked();
    }
    fixture.assert_state(cx, 2., true, Position { cursor: 4, len: 4 });
    fixture.changes.take();
    let failures = fixture
        .agent
        .update(cx, |a, cx| a.undo_source(Source::Agent, cx));
    cx.run_until_parked();
    assert_eq!(
        failures,
        [(
            fixture.amount_ref.clone(),
            "Use Agent::seek_in to restore a controlled number".into()
        )]
    );
    fixture.assert_state(cx, 2., true, Position { cursor: 4, len: 4 });
    assert!(fixture.requests.borrow().is_empty());
    assert!(fixture.changes.borrow().is_empty());
    fixture.agent.read_with(cx, |a, _| {
        let (entries, _) = a.history();
        assert_eq!(
            entries
                .iter()
                .map(|e| (e.source, e.reverted))
                .collect::<Vec<_>>(),
            [
                (Source::Agent, true),
                (Source::Agent, false),
                (Source::User, false),
                (Source::User, false)
            ]
        );
    });
}
