use futures_channel::oneshot;
use gpui::{
    App, AppContext, Context, Entity, Focusable, IntoElement, KeyUpEvent, Keystroke, ParentElement,
    Render, TestAppContext, Window, div,
};
use gpui_ui_sdk::{
    agent::{Access, AgentCheckbox, Observation},
    button::AgentButton,
    forms::CheckedState,
    kernel::{Cause, ChangeSource, with_source},
    page::{AgentStep, create_agent, create_history, observe},
    text::TextInput,
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc};

struct SaveForm {
    save: Entity<AgentButton>,
    digest: Entity<AgentCheckbox>,
    status: Entity<TextInput>,
}

impl Render for SaveForm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(self.save.clone())
            .child(self.digest.clone())
            .child(self.status.clone())
    }
}

#[gpui::test]
async fn page_save_keeps_the_agent_source_across_await_and_undo_leaves_the_keyboard_edit(
    cx: &mut TestAppContext,
) {
    let (finish, wait) = oneshot::channel();
    let (form, cx) = cx.add_window_view(move |window, cx| {
        let status = cx.new(|cx| TextInput::new("Status", window, cx));
        let digest = cx.new(|cx| AgentCheckbox::new("Weekly digest", Default::default(), cx));
        let field = status.clone();
        let wait = RefCell::new(Some(wait));
        let save = cx.new(|cx| {
            AgentButton::new("Save", cx).with_async_action(move |_, _, cx| {
                let source = Cause::current().source;
                assert_eq!(source, Some(ChangeSource::Agent));
                let mut app = cx.to_async();
                let status = field.clone();
                let wait = wait.borrow_mut().take().expect("one Save press");
                async move {
                    wait.await.expect("finish Save");
                    status.update(&mut app, |status, cx| {
                        with_source(source, || status.set_value("saved", cx));
                    });
                    Ok(())
                }
            })
        });
        SaveForm {
            save,
            digest,
            status,
        }
    });

    let observed = Rc::new(RefCell::new(Vec::new()));
    let subscribed = Rc::new(RefCell::new(Vec::new()));
    let (page, history, save, digest, status, _observation, _subscription) =
        cx.update(|window, cx| {
            window.activate_window();
            let form = form.read(cx);
            let (save, digest, status) =
                (form.save.clone(), form.digest.clone(), form.status.clone());
            let page = create_agent(Default::default(), cx);
            page.entity().update(cx, |agent, cx| {
                agent.track(&save, Access::Interactive, cx);
                agent.track(&digest, Access::Interactive, cx);
                agent.track(&status, Access::Interactive, cx);
            });
            let history = create_history(&page, Default::default(), cx);
            let seen = observed.clone();
            let observation = observe(
                &page,
                Observation::Committed,
                None,
                move |change, _| {
                    seen.borrow_mut().push((
                        change.label.clone(),
                        change.value.clone(),
                        change.source,
                    ));
                },
                cx,
            );
            let seen = subscribed.clone();
            let subscription = page.subscribe(
                move |change, _| {
                    seen.borrow_mut().push((
                        change.label.clone(),
                        change.value.clone(),
                        change.source,
                    ));
                },
                cx,
            );
            (
                page,
                history,
                save,
                digest,
                status,
                observation,
                subscription,
            )
        });

    let pressed = cx.update(|window, cx| {
        page.act_in(
            &[AgentStep {
                r#ref: "Save".into(),
                action: "press".into(),
                args: vec![],
            }],
            Default::default(),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(save.read(cx).is_pending());
        assert_eq!(status.read(cx).value(), "");
        assert_eq!(digest.read(cx).checked(), CheckedState::Unchecked);
        digest.read(cx).focus_handle(cx).focus(window, cx);
    });
    cx.simulate_keystrokes("space");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(save.read(cx).is_pending());
        assert_eq!(digest.read(cx).checked(), CheckedState::Checked);
    });
    finish.send(()).unwrap();
    assert_eq!(pressed.await["ok"], true);
    cx.run_until_parked();
    let changes = [
        (
            "Weekly digest".to_owned(),
            json!(true),
            ChangeSource::Keyboard,
        ),
        ("Status".to_owned(), json!("saved"), ChangeSource::Agent),
    ];
    assert_eq!(*observed.borrow(), changes);
    assert_eq!(*subscribed.borrow(), changes);
    let values = |cx: &App, expected| {
        assert_eq!(status.read(cx).value(), expected);
        assert_eq!(digest.read(cx).checked(), CheckedState::Checked);
        assert!(!save.read(cx).is_pending());
    };
    cx.update(|_, cx| values(cx, "saved"));
    let undo = history.update(cx, |history, cx| {
        history.undo_source(ChangeSource::Agent, cx)
    });
    assert!(undo.await.is_empty());
    cx.update(|_, cx| {
        values(cx, "");
        let entries = history.read(cx).entries();
        assert_eq!(entries.len(), 2);
        assert!(!entries[0].reverted);
        assert!(entries[1].reverted);
    });
    assert_eq!(
        observed.borrow().last().unwrap(),
        &("Status".into(), json!(""), ChangeSource::Programmatic)
    );
    assert_eq!(*subscribed.borrow(), *observed.borrow());
}

#[gpui::test]
async fn controlled_text_reports_the_agent_request_before_the_owner_echo(app: &mut TestAppContext) {
    let clock = app.executor();
    let (field, cx) = app.add_window_view(|window, cx| {
        let mut field = TextInput::new("Status", window, cx);
        field.set_controlled_value(Some("draft"), cx);
        field
    });
    let (history, task) = cx.update(|window, cx| {
        let page = create_agent(Default::default(), cx);
        page.entity()
            .update(cx, |agent, cx| agent.track(&field, Access::Interactive, cx));
        let history = create_history(&page, Default::default(), cx);
        let task = page.act_in(
            &[AgentStep {
                r#ref: "Status".into(),
                action: "setValue".into(),
                args: vec![json!("saved")],
            }],
            Default::default(),
            window,
            cx,
        );
        (history, task)
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(field.read(cx).value(), "draft");
        let entries = history.read(cx).entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source, ChangeSource::Agent);
    });
    field.update(cx, |v, cx| v.set_controlled_value(Some("saved"), cx));
    clock.advance_clock(std::time::Duration::from_millis(20));
    cx.run_until_parked();
    assert_eq!(task.await["ok"], true);
    cx.update(|_, cx| {
        assert_eq!(field.read(cx).value(), "saved");
        assert_eq!(history.read(cx).entries().len(), 1);
    });
    field.update(cx, |v, cx| v.set_value("next", cx));
    cx.update(|_, cx| {
        let entries = history.read(cx).entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].previous, "draft");
        assert_eq!(entries[0].value, "saved");
        assert_eq!(entries[0].source, ChangeSource::Agent);
        assert_eq!(entries[1].source, ChangeSource::Programmatic);
    });
}

#[gpui::test]
fn text_history_skips_ime_preedit_and_preserves_order_within_an_update(app: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (field, cx) = app.add_window_view(|window, cx| TextInput::new("Status", window, cx));
    let history = cx.update(|_, cx| {
        let page = create_agent(Default::default(), cx);
        page.entity()
            .update(cx, |agent, cx| agent.track(&field, Access::Interactive, cx));
        create_history(&page, Default::default(), cx)
    });
    cx.update(|window, cx| {
        field.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "未", None, window, cx);
            v.replace_and_mark_text_in_range(None, "日", None, window, cx);
        })
    });
    cx.update(|window, cx| {
        assert!(history.read(cx).entries().is_empty());
        field.update(cx, |v, cx| {
            v.unmark_text(window, cx);
            with_source(ChangeSource::Agent, || v.set_value("saved", cx));
            v.set_value("next", cx);
        });
    });
    cx.update(|_, cx| {
        let entries = history.read(cx).entries();
        assert_eq!(
            entries
                .iter()
                .map(|e| (e.previous.clone(), e.value.clone(), e.source))
                .collect::<Vec<_>>(),
            [
                (json!(""), json!("日"), ChangeSource::Keyboard),
                (json!("日"), json!("saved"), ChangeSource::Agent),
                (json!("saved"), json!("next"), ChangeSource::Programmatic)
            ]
        );
    });
}
