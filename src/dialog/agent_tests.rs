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
    asynchronous: bool,
    beta_disabled: bool,
}

impl<const ALERT: bool> Page<ALERT> {
    fn new(dialog: Entity<Root<ALERT>>, cx: &mut Context<Self>) -> Self {
        Self {
            dialog,
            trigger: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            panel: cx.focus_handle(),
            close: cx.focus_handle().tab_stop(true),
            private: cx.focus_handle().tab_stop(true),
            asynchronous: false,
            beta_disabled: false,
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
                        disabled: key == "beta" && self.beta_disabled,
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |_| div().w(px(96.)).h(px(32.)).child(label),
                )
            })
            .collect::<Vec<_>>();
            let mut close = DialogCloseProps {
                label: Some("Close".into()),
                value: Some("finished".to_string()),
                ..Default::default()
            };
            if self.asynchronous {
                close = close
                    .action(|_, _, window, cx| window.spawn(cx, async move |_| Ok::<(), &str>(())));
            }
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
                            close,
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

    let page = view.root().clone();
    page.update(view.context(), |page, cx| {
        page.beta_disabled = true;
        cx.notify();
    });
    view.settle();
    let unnamed = act(&registry, &mut view, "Edit", "press", json!([])).await;
    assert_eq!(unnamed["ok"], false, "{unnamed}");
    assert_eq!(openings.get(), 1);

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

#[gpui::test]
async fn async_agent_close_reports_an_owner_veto(cx: &mut TestAppContext) {
    let mut view = mount(cx, |w, cx| {
        let dialog = cx.new(|cx| {
            Dialog::new(
                DialogOptions {
                    label: Some("Edit".into()),
                    default_open: true,
                    on_open_change: Some(Rc::new(|open, details| {
                        if !open {
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                },
                w,
                cx,
            )
        });
        let mut page = Page::new(dialog, cx);
        page.asynchronous = true;
        page
    });
    let dialog = view.read(|page, _, _| page.dialog.clone());
    let registry = view.context().new(|cx| {
        let mut agent = Agent::default();
        agent.track(&dialog, Access::Interactive, cx);
        agent
    });
    let result = act(&registry, &mut view, "Edit", "press", json!(["Close"])).await;
    assert_eq!(result["ok"], false, "{result}");
    assert!(result.to_string().contains("refused"), "{result}");
    assert!(view.read(|page, _, cx| page.dialog.read(cx).api().is_open()));
}

#[gpui::test]
async fn agent_can_use_a_public_trigger_and_press_a_freshly_mounted_button(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut view = mount(cx, |w, cx| {
        let dialog = cx.new(|cx| {
            Dialog::new(
                DialogOptions {
                    on_open_change: Some(Rc::new(move |open, details| {
                        log.borrow_mut()
                            .push((open, details.source, details.return_value.clone()))
                    })),
                    ..Default::default()
                },
                w,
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
    let bare = act(&registry, &mut view, "dialog", "press", json!([])).await;
    assert_eq!(bare["ok"], false, "{bare}");
    let ambiguous = act(&registry, &mut view, "dialog", "press", json!(["Edit"])).await;
    assert_eq!(ambiguous["ok"], false, "{ambiguous}");
    assert!(changes.borrow().is_empty());
    let beta = act(&registry, &mut view, "Edit Beta", "press", json!([])).await;
    assert_eq!(beta["ok"], true, "{beta}");
    assert_eq!(
        view.read(|page, _, cx| page.dialog.read(cx).api().get_payload()),
        Some("Beta".into())
    );
    view.keys("escape");
    let bad = act(
        &registry,
        &mut view,
        "Edit Alpha",
        "press",
        json!(["Missing"]),
    )
    .await;
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(!view.read(|page, _, cx| page.dialog.read(cx).api().is_open()));
    changes.borrow_mut().clear();
    let closed = act(&registry, &mut view, "Edit Beta", "press", json!(["Close"])).await;
    assert_eq!(closed["ok"], true, "{closed}");
    assert_eq!(
        view.read(|page, _, cx| page.dialog.read(cx).api().get_payload()),
        Some("Beta".into())
    );
    assert_eq!(
        &*changes.borrow(),
        &[
            (true, ChangeSource::Agent, None),
            (false, ChangeSource::Agent, Some("finished".to_owned()))
        ]
    );
}

#[gpui::test]
async fn a_modal_dialog_permits_its_registered_children_and_blocks_the_page(
    cx: &mut TestAppContext,
) {
    use crate::agent::AgentSwitch;
    let mut view = mount(cx, |w, cx| {
        let dialog = cx.new(|cx| {
            Dialog::new(
                DialogOptions {
                    label: Some("Edit".into()),
                    default_open: true,
                    ..Default::default()
                },
                w,
                cx,
            )
        });
        Page::new(dialog, cx)
    });
    let dialog = view.read(|page, _, _| page.dialog.clone());
    let inside = view
        .context()
        .new(|cx| AgentSwitch::new("Inside", Default::default(), cx));
    let behind = view
        .context()
        .new(|cx| AgentSwitch::new("Behind", Default::default(), cx));
    let registry = view.context().new(|cx| {
        let mut agent = Agent::default();
        let modal = agent.track(&dialog, Access::Interactive, cx);
        let child = agent.track(&inside, Access::Interactive, cx);
        agent.track(&behind, Access::Interactive, cx);
        agent
            .place_behind(&child, &modal, json!(true), "Edit", cx)
            .unwrap();
        agent
    });
    let page = act(&registry, &mut view, "Behind", "setChecked", json!([true])).await;
    assert_eq!(page["ok"], false, "{page}");
    let child = act(&registry, &mut view, "Inside", "setChecked", json!([true])).await;
    assert_eq!(child["ok"], true, "{child}");
}
