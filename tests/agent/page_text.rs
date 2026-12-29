use futures_channel::oneshot;
use gpui::{AppContext, Context, IntoElement, ParentElement, Render, TestAppContext, Window, div};
use gpui_ui_sdk::{
    agent::{Access, Observation},
    input::{
        Input, InputController, TextAgentBinding, Textarea, TextareaController,
        create_input_controller,
    },
    kernel::{ChangeSource, with_source},
    page::{AgentActOptions, AgentStep, create_agent, create_history, observe},
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc};

struct Editors {
    title: InputController,
    body: TextareaController,
}

impl Render for Editors {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(Input::new().controller(&self.title))
            .child(Textarea::new().controller(&self.body))
    }
}

#[gpui::test]
async fn page_text_records_controller_and_agent_sources_and_undo_keeps_local_edits(
    cx: &mut TestAppContext,
) {
    let title = create_input_controller();
    let body = TextareaController::default();
    let (_, cx) = cx.add_window_view(|_, _| Editors {
        title: title.clone(),
        body: body.clone(),
    });
    cx.run_until_parked();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (page, history, _single, _multiline, _observation) = cx.update(|window, cx| {
        window.activate_window();
        let single = cx.new(|_| TextAgentBinding::input("Title", title.clone(), window));
        let multiline = cx.new(|_| TextAgentBinding::textarea("Body", body.clone(), window));
        let page = create_agent(Default::default(), cx);
        page.entity().update(cx, |agent, cx| {
            agent.track(&single, Access::Interactive, cx);
            agent.track(&multiline, Access::Interactive, cx);
        });
        let history = create_history(&page, Default::default(), cx);
        let seen = changes.clone();
        let observation = observe(
            &page,
            Observation::Committed,
            None,
            move |change, _| {
                seen.borrow_mut().push((
                    change.label.clone(),
                    change.previous.clone(),
                    change.value.clone(),
                    change.source,
                ));
            },
            cx,
        );
        (page, history, single, multiline, observation)
    });
    cx.update(|window, cx| assert!(title.set_value("local", Default::default(), window, cx)));
    cx.update(|window, cx| assert!(body.set_value("draft\nline", Default::default(), window, cx)));
    cx.update(|window, cx| {
        with_source(ChangeSource::Agent, || {
            assert!(title.set_value("agent title", Default::default(), window, cx));
            assert!(body.set_value("agent\nbody", Default::default(), window, cx));
        });
    });
    let set_body = |value| AgentStep {
        r#ref: "Body".into(),
        action: "setValue".into(),
        args: vec![json!(value)],
    };
    let result = cx
        .update(|window, cx| {
            page.act_in(&[set_body("saved\nbody")], Default::default(), window, cx)
        })
        .await;
    assert_eq!(result["ok"], true, "{result}");
    cx.update(|window, cx| title.focus(window, cx));
    cx.simulate_keystrokes("end");
    cx.simulate_input("!");
    cx.run_until_parked();

    let (abort, signal) = oneshot::channel();
    abort.send(()).unwrap();
    cx.update(|_, cx| {
        assert!(
            page.act_with_options(
                &[set_body("cancelled")],
                AgentActOptions {
                    signal: Some(signal)
                },
                cx
            )
            .is_err()
        );
    });
    let expected = [
        ("Title", "", "local", ChangeSource::Programmatic),
        ("Body", "", "draft\nline", ChangeSource::Programmatic),
        ("Title", "local", "agent title", ChangeSource::Agent),
        ("Body", "draft\nline", "agent\nbody", ChangeSource::Agent),
        ("Body", "agent\nbody", "saved\nbody", ChangeSource::Agent),
        (
            "Title",
            "agent title",
            "agent title!",
            ChangeSource::Keyboard,
        ),
    ]
    .map(|(label, before, after, source)| (label.to_owned(), json!(before), json!(after), source));
    assert_eq!(*changes.borrow(), expected);
    assert_eq!(title.get_value().as_ref(), "agent title!");
    assert_eq!(body.get_value().as_ref(), "saved\nbody");

    let undo = history.update(cx, |history, cx| {
        history.undo_source(ChangeSource::Agent, cx)
    });
    assert!(undo.await.is_empty());
    assert_eq!(title.get_value().as_ref(), "agent title!");
    assert_eq!(body.get_value().as_ref(), "draft\nline");
    cx.update(|_, cx| {
        let history = history.read(cx);
        assert_eq!(history.entries().len(), expected.len());
        assert_eq!(
            history
                .entries()
                .iter()
                .map(|entry| entry.reverted)
                .collect::<Vec<_>>(),
            [false, false, true, true, true, false]
        );
    });
}

#[gpui::test]
fn input_binding_follows_remount_and_records_only_accepted_requests(app: &mut TestAppContext) {
    struct Form(InputController, Option<&'static str>);
    impl Render for Form {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.1.map(|value| {
                Input::new()
                    .controller(&self.0)
                    .value(value)
                    .on_value_change(|value, details, _, _| {
                        if value.as_ref() == "veto" {
                            details.cancel();
                        }
                    })
            }))
        }
    }
    let controller = create_input_controller();
    let (form, cx) = app.add_window_view(|_, _| Form(controller.clone(), Some("start")));
    gpui_ui_sdk::testing::settle(cx);
    let (history, _binding) = cx.update(|window, cx| {
        let page = create_agent(Default::default(), cx);
        let binding = cx.new(|_| TextAgentBinding::input("Title", controller.clone(), window));
        page.entity()
            .update(cx, |a, cx| a.track(&binding, Access::Interactive, cx));
        (create_history(&page, Default::default(), cx), binding)
    });
    let edit = |value: &'static str, window: &mut Window, cx: &mut gpui::App| {
        controller.set_value(value, Default::default(), window, cx)
    };
    cx.update(|window, cx| {
        assert!(!edit("veto", window, cx));
        assert!(edit("accepted", window, cx));
        assert_eq!(controller.get_value().as_ref(), "start");
    });
    history.read_with(cx, |h, _| assert_eq!(h.entries().len(), 1));
    for next in [Some("accepted"), None, Some("fresh")] {
        form.update(cx, |form, cx| {
            form.1 = next;
            cx.notify();
        });
        gpui_ui_sdk::testing::settle(cx);
        history.read_with(cx, |h, _| assert_eq!(h.entries().len(), 1));
    }
    cx.update(|window, cx| assert!(edit("last", window, cx)));
    history.read_with(cx, |h, _| {
        let entries = h.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].previous, "start");
        assert_eq!(entries[0].value, "accepted");
        assert_eq!(entries[1].previous, "fresh");
        assert_eq!(entries[1].value, "last");
    });
}
