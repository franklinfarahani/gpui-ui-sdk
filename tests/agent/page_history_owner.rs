use super::NumberForm;
use gpui::{Context, IntoElement, Render, TestAppContext, Window};
use gpui_ui_sdk::{
    agent::Access,
    kernel::ChangeSource,
    number_input::NumberInputChanged,
    page::{AgentStep, create_agent, create_history},
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc, time::Duration};

struct Form(NumberForm);

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.element(cx)
    }
}

#[gpui::test]
async fn page_history_waits_for_controlled_owner_and_keeps_cursor_on_timeout(
    app: &mut TestAppContext,
) {
    let clock = app.executor();
    let (form, cx) = app.add_window_view(|_, _| Form(NumberForm::new("Amount", 1., true)));
    cx.simulate_accessibility_activation();

    let requests = Rc::new(RefCell::new(Vec::new()));
    let positions = Rc::new(RefCell::new(Vec::new()));
    let (page, history, amount, id, _requests, _positions) = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        let amount = form.read(cx).0.binding();
        let id = page.entity().update(cx, |agent, cx| {
            agent.track(&amount, Access::Interactive, cx)
        });
        let history = create_history(&page, Default::default(), cx);
        let seen = requests.clone();
        let request_subscription = cx.subscribe(&amount, move |_, e: &NumberInputChanged, _| {
            seen.borrow_mut().push(e.0);
        });
        let seen = positions.clone();
        let position_subscription = cx.observe(&history, move |history, cx| {
            seen.borrow_mut().push(history.read(cx).position());
        });
        (
            page,
            history,
            amount,
            id,
            request_subscription,
            position_subscription,
        )
    });

    let edit = cx.update(|window, cx| {
        page.act_in(
            &[AgentStep {
                r#ref: id.clone(),
                action: "setValue".into(),
                args: vec![json!(2.0)],
            }],
            Default::default(),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(requests.take(), [Some(2.)]);
    amount.update(cx, |amount, cx| amount.set_controlled_value(Some(2.), cx));
    clock.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    assert_eq!(edit.await["ok"], true);

    let check = |cx: &gpui::App, value, cursor| {
        assert_eq!(amount.read(cx).value(), Some(value));
        let history = history.read(cx);
        assert_eq!(history.position(), cursor);
        assert_eq!(history.entries().len(), 1);
        let entry = &history.entries()[0];
        assert_eq!(entry.source, ChangeSource::Agent);
        assert_eq!(entry.previous, json!(1.0));
        assert_eq!(entry.value, json!(2.0));
    };
    cx.update(|_, cx| check(cx, 2., 1));
    assert_eq!(positions.take(), [1]);

    let refused = history.update(cx, |history, cx| history.seek(0, cx));
    cx.run_until_parked();
    assert_eq!(requests.take(), [Some(1.)]);
    // Seek publishes its target while writing, so edits can branch there.
    cx.update(|_, cx| check(cx, 2., 0));
    assert_eq!(*positions.borrow(), [0]);
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let failed = refused.await;
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].r#ref, id);
    assert_eq!(failed[0].value, json!(1.0));
    cx.update(|_, cx| check(cx, 2., 1));
    assert_eq!(positions.take(), [0, 1]);

    let accepted = history.update(cx, |history, cx| history.seek(0, cx));
    cx.run_until_parked();
    assert_eq!(requests.take(), [Some(1.)]);
    clock.advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    cx.update(|_, cx| check(cx, 2., 0));
    assert_eq!(*positions.borrow(), [0]);

    amount.update(cx, |amount, cx| amount.set_controlled_value(Some(1.), cx));
    clock.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    assert!(accepted.await.is_empty());
    cx.update(|_, cx| check(cx, 1., 0));
    assert_eq!(positions.take(), [0]);

    // An intervening edit supersedes the request even when the next edit
    // happens to equal the target before the next owner poll.
    let forward = history.update(cx, |history, cx| history.seek(1, cx));
    cx.run_until_parked();
    assert_eq!(requests.take(), [Some(2.)]);
    for value in [3., 2.] {
        amount.update(cx, |amount, cx| {
            amount.set_controlled_value(Some(value), cx)
        });
        cx.run_until_parked();
    }
    clock.advance_clock(Duration::from_millis(20));
    assert_eq!(forward.await.len(), 1);
    history.update(cx, |history, _| {
        let last = history.entries().last().unwrap();
        assert_eq!(last.value, json!(2.0));
        assert_eq!(last.source, ChangeSource::Programmatic);
    });
}
