use super::*;
use crate::{
    agent::{Access, Agent},
    testing::{Mounted, mount},
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, ParentElement, Render, SharedString,
    Styled, TestAppContext, Window, div, px,
};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Root<const ALERT: bool> = DialogRoot<SharedString, String, ALERT>;

struct Page<const ALERT: bool> {
    dialog: Entity<Root<ALERT>>,
    trigger: [FocusHandle; 2],
    panel: FocusHandle,
    close: FocusHandle,
    private: FocusHandle,
}

impl<const ALERT: bool> Page<ALERT> {
    fn new(dialog: Entity<Root<ALERT>>, cx: &mut Context<Self>) -> Self {
        Self {
            dialog,
            trigger: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            panel: cx.focus_handle(),
            close: cx.focus_handle().tab_stop(true),
            private: cx.focus_handle().tab_stop(true),
        }
    }
}

impl<const ALERT: bool> Render for Page<ALERT> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.dialog.update(cx, |dialog, cx| {
            let triggers = [
                ("alpha", "Edit Alpha", "Alpha"),
                ("beta", "Edit Beta", "Beta"),
            ]
            .into_iter()
            .zip(&self.trigger)
            .map(|((key, label, payload), focus)| {
                DialogTrigger::bind(
                    dialog,
                    key.into(),
                    focus.clone(),
                    DialogTriggerProps {
                        label: Some(label.into()),
                        payload: Some(payload.into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |_| div().w(px(96.)).h(px(32.)).child(label),
                )
            })
            .collect::<Vec<_>>();
            let content = DialogContent::bind(
                dialog,
                self.panel.clone(),
                DialogContentProps::default(),
                window,
                cx,
                |_, _, _| {
                    div()
                        .w(px(220.))
                        .h(px(140.))
                        .child(DialogTitle::bind(
                            dialog,
                            "Review booking".into(),
                            div().child("Review booking"),
                        ))
                        .child(DialogDescription::bind(
                            dialog,
                            "Check guest details.".into(),
                            div().child("Check guest details."),
                        ))
                        .child(div().child("Private draft ABCD-1234"))
                        .child(DialogClose::bind(
                            dialog,
                            "private".into(),
                            self.private.clone(),
                            DialogCloseProps::default(),
                            |_| div().child("Private approval code ABCD-1234"),
                        ))
                        .child(DialogClose::bind(
                            dialog,
                            "close".into(),
                            self.close.clone(),
                            DialogCloseProps {
                                label: Some("Close".into()),
                                value: Some("finished".to_string()),
                                ..Default::default()
                            },
                            |_| div().child("Close"),
                        ))
                },
            );
            div().size_full().children(triggers).children(content)
        })
    }
}

fn snapshot(agent: &Entity<Agent>, cx: &mut gpui::VisualTestContext) -> Value {
    agent.update(cx, |agent, cx| agent.call("snapshot", &json!({}), cx))
}

async fn act<const ALERT: bool>(
    agent: &Entity<Agent>,
    view: &mut Mounted<Page<ALERT>>,
    reference: &str,
    action: &str,
    args: Value,
) -> Value {
    let request = json!({"steps": [{"ref": reference, "action": action, "args": args}]});
    let result = agent.update_in(view.context(), |agent, window, cx| {
        agent.call_in("act", &request, window, cx)
    });
    view.settle();
    let result = result.await;
    view.settle();
    result
}

#[gpui::test]
async fn agent_uses_the_new_dialogs_trigger_order_and_selected_payload(cx: &mut TestAppContext) {
    let openings = Rc::new(Cell::new(0));
    let observed = openings.clone();
    let mut view = mount(cx, |window, cx| {
        let dialog = cx.new(|cx| {
            Dialog::new(
                DialogOptions {
                    label: Some("Edit".into()),
                    on_open_change: Some(Rc::new(move |open, details| {
                        if open {
                            assert_eq!(details.source, ChangeSource::Agent);
                            observed.set(observed.get() + 1);
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        Page::new(dialog, cx)
    });
    let dialog = view.read(|page, _, _| page.dialog.clone());
    let registry = view.context().new(|cx| {
        let mut agent = Agent::default();
        agent.track(&dialog, Access::Interactive, cx);
        agent
    });

    assert_eq!(
        snapshot(&registry, view.context())[0]["buttons"],
        json!(["Edit Alpha", "Edit Beta"])
    );
    let pressed = act(&registry, &mut view, "Edit", "press", json!(["Edit Beta"])).await;
    assert_eq!(pressed["ok"], true, "{pressed}");
    assert_eq!(
        view.read(|page, _, cx| page.dialog.read(cx).api().get_payload()),
        Some("Beta".into())
    );
    assert_eq!(openings.get(), 1);
    view.keys("escape");

    let opened = act(
        &registry,
        &mut view,
        "Edit",
        "open",
        json!([{"payload":"From agent"}]),
    )
    .await;
    assert_eq!(opened["ok"], true, "{opened}");
    assert_eq!(
        view.read(|page, _, cx| page.dialog.read(cx).api().get_payload()),
        Some("From agent".into())
    );
    assert_eq!(openings.get(), 2);
}

#[gpui::test]
async fn agent_sees_only_public_alert_dialog_text_and_closes_by_the_public_button_name(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed = changes.clone();
    let mut view = mount(cx, |window, cx| {
        let dialog = cx.new(|cx| {
            AlertDialog::new(
                AlertDialogOptions {
                    default_open: true,
                    on_open_change: Some(Rc::new(move |open, details| {
                        if !open {
                            observed
                                .borrow_mut()
                                .push((details.source, details.return_value.clone()));
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        Page::new(dialog, cx)
    });
    let dialog = view.read(|page, _, _| page.dialog.clone());
    let registry = view.context().new(|cx| {
        let mut agent = Agent::default();
        agent.track(&dialog, Access::Interactive, cx);
        agent
    });
    let visible = snapshot(&registry, view.context());
    let entry = &visible[0];
    assert_eq!(entry["component"], "dialog");
    assert_eq!(entry["buttons"], json!(["Close"]));
    assert_eq!(entry["label"], "Review booking");
    assert!(entry.to_string().contains("Check guest details."));
    assert!(!entry.to_string().contains("ABCD-1234"));
    let reference = entry["ref"].as_str().expect("registered dialog ref");

    let refused = act(
        &registry,
        &mut view,
        reference,
        "press",
        json!(["Private approval code ABCD-1234"]),
    )
    .await;
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(view.read(|page, _, cx| page.dialog.read(cx).api().is_open()));
    let closed = act(&registry, &mut view, reference, "press", json!(["Close"])).await;
    assert_eq!(closed["ok"], true, "{closed}");
    assert!(!view.read(|page, _, cx| page.dialog.read(cx).api().is_open()));
    assert_eq!(
        *changes.borrow(),
        [(ChangeSource::Agent, Some("finished".into()))]
    );
}
