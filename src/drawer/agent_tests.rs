use super::*;
use crate::{
    agent::{Access, Agent},
    checks::AgentSwitch,
    kernel::ChangeSource,
    testing::{Mounted, mount},
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, Render, TestAppContext, div, prelude::*,
    px,
};
use serde_json::{Value, json};

struct Page {
    drawer: Entity<Drawer<SharedString>>,
    opener: FocusHandle,
    second: FocusHandle,
    panel: FocusHandle,
    close: FocusHandle,
    private: FocusHandle,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawer.update(cx, |drawer, cx| {
            let trigger = DrawerTrigger::bind(
                drawer,
                "open".into(),
                self.opener.clone(),
                DrawerTriggerProps {
                    label: Some("Edit order".into()),
                    payload: Some("order".into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| div().child("Edit order"),
            );
            let second = DrawerTrigger::bind(
                drawer,
                "second".into(),
                self.second.clone(),
                DrawerTriggerProps {
                    label: Some("Edit invoice".into()),
                    payload: Some("invoice".into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| div().child("Edit invoice"),
            );
            let content = DrawerContent::bind(
                drawer,
                self.panel.clone(),
                DrawerContentProps::default(),
                window,
                cx,
                |_, _, _| {
                    div()
                        .h(px(220.))
                        .child(DrawerTitle::bind(
                            drawer,
                            "Review order".into(),
                            div().child("Review order"),
                        ))
                        .child(DrawerDescription::bind(
                            drawer,
                            "Check delivery details.".into(),
                            div().child("Check delivery details."),
                        ))
                        .child(DrawerClose::bind(
                            drawer,
                            "private".into(),
                            self.private.clone(),
                            DrawerCloseProps::default(),
                            |_| div().child("Private draft code 1234"),
                        ))
                        .child(DrawerClose::bind(
                            drawer,
                            "close".into(),
                            self.close.clone(),
                            DrawerCloseProps {
                                label: Some("Done".into()),
                                value: Some("finished".into()),
                                ..Default::default()
                            },
                            |_| div().child("Done"),
                        ))
                },
            );
            div()
                .size_full()
                .child(trigger)
                .child(second)
                .children(content)
        })
    }
}

fn view(cx: &mut TestAppContext, options: DrawerOptions<SharedString>) -> Mounted<Page> {
    mount(cx, |window, cx| {
        let drawer = cx.new(|cx| Drawer::new(options, window, cx));
        Page {
            drawer,
            opener: cx.focus_handle(),
            second: cx.focus_handle(),
            panel: cx.focus_handle(),
            close: cx.focus_handle(),
            private: cx.focus_handle(),
        }
    })
}

async fn act(
    agent: &Entity<Agent>,
    view: &mut Mounted<Page>,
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
async fn drawer_agent_opens_with_trigger_payload_and_only_exposes_public_controls(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let snap_sources = Rc::new(RefCell::new(Vec::new()));
    let mut view = view(
        cx,
        DrawerOptions {
            snap_points: vec![SnapPoint::Px(100.), SnapPoint::Px(200.)],
            on_open_change: Some(Rc::new({
                let changes = changes.clone();
                move |open, details| {
                    changes
                        .borrow_mut()
                        .push((open, details.source, details.return_value.clone()));
                }
            })),
            on_snap_point_change: Some(Rc::new({
                let snap_sources = snap_sources.clone();
                move |_, details| {
                    snap_sources.borrow_mut().push(details.source);
                }
            })),
            ..Default::default()
        },
    );
    let drawer = view.read(|page, _, _| page.drawer.clone());
    let agent = view.context().new(|cx| {
        let mut agent = Agent::default();
        agent.track(&drawer, Access::Interactive, cx);
        agent
    });
    let opened = act(&agent, &mut view, "Edit order", "press", json!([])).await;
    assert_eq!(opened["ok"], true, "{opened}");
    assert_eq!(
        view.read(|page, _, cx| page.drawer.read(cx).api().get_payload()),
        Some("order".into())
    );

    let snapshot = agent.update(view.context(), |agent, cx| {
        agent.call("snapshot", &json!({}), cx)
    });
    let entry = &snapshot[0];
    assert_eq!(entry["component"], "drawer");
    assert_eq!(entry["label"], "Review order");
    assert_eq!(entry["buttons"], json!(["Done"]));
    assert!(entry.to_string().contains("Check delivery details."));
    assert!(!entry.to_string().contains("Private draft code"));
    let reference = entry["ref"].as_str().expect("drawer reference");
    let moved = act(
        &agent,
        &mut view,
        reference,
        "setSnapPoint",
        json!(["200px"]),
    )
    .await;
    assert_eq!(moved["ok"], true, "{moved}");
    assert_eq!(
        view.read(|page, _, cx| page.drawer.read(cx).api().get_snap_point()),
        Some(SnapPoint::Px(200.))
    );
    assert_eq!(*snap_sources.borrow(), [ChangeSource::Agent]);
    let closed = act(&agent, &mut view, reference, "press", json!(["Done"])).await;
    assert_eq!(closed["ok"], true, "{closed}");
    assert!(!view.read(|page, _, cx| page.drawer.read(cx).api().is_open()));
    assert_eq!(
        *changes.borrow(),
        [
            (true, ChangeSource::Agent, None),
            (false, ChangeSource::Agent, Some("finished".into())),
        ]
    );
}

#[gpui::test]
async fn modal_drawer_agent_keeps_registered_descendants_reachable(cx: &mut TestAppContext) {
    let mut view = view(
        cx,
        DrawerOptions {
            default_open: true,
            label: Some("Delivery".into()),
            ..Default::default()
        },
    );
    let drawer = view.read(|page, _, _| page.drawer.clone());
    let inside = view
        .context()
        .new(|cx| AgentSwitch::new("Inside", Default::default(), cx));
    let behind = view
        .context()
        .new(|cx| AgentSwitch::new("Behind", Default::default(), cx));
    let agent = view.context().new(|cx| {
        let mut agent = Agent::default();
        let modal = agent.track(&drawer, Access::Interactive, cx);
        let child = agent.track(&inside, Access::Interactive, cx);
        agent.track(&behind, Access::Interactive, cx);
        agent
            .place_behind(&child, &modal, json!(true), "Delivery", cx)
            .unwrap();
        agent
    });
    let page = act(&agent, &mut view, "Behind", "setChecked", json!([true])).await;
    assert_eq!(page["ok"], false, "{page}");
    let child = act(&agent, &mut view, "Inside", "setChecked", json!([true])).await;
    assert_eq!(child["ok"], true, "{child}");
    let closed = act(&agent, &mut view, "Delivery", "setOpen", json!([false])).await;
    assert_eq!(closed["ok"], true, "{closed}");
    let page = act(&agent, &mut view, "Behind", "setChecked", json!([true])).await;
    assert_eq!(page["ok"], true, "{page}");
}

#[gpui::test]
async fn drawer_agent_routes_the_named_button_through_the_requested_row(cx: &mut TestAppContext) {
    let mut view = view(cx, Default::default());
    let drawer = view.read(|page, _, _| page.drawer.clone());
    let agent = view.context().new(|cx| {
        let mut agent = Agent::default();
        agent.track(&drawer, Access::Interactive, cx);
        agent
    });
    let result = act(&agent, &mut view, "Edit invoice", "press", json!(["Done"])).await;
    assert_eq!(result["ok"], true, "{result}");
    let api = view.read(|page, _, cx| page.drawer.read(cx).api().clone());
    assert_eq!(api.get_payload(), Some("invoice".into()));
    assert!(!api.is_open());
    let invalid = act(
        &agent,
        &mut view,
        "Edit invoice",
        "press",
        json!(["Done", "Edit order"]),
    )
    .await;
    assert_eq!(invalid["ok"], false, "{invalid}");
    assert_eq!(api.get_payload(), Some("invoice".into()));
}

#[gpui::test]
async fn drawer_agent_checks_live_payload_handover_and_veto_before_acting(cx: &mut TestAppContext) {
    let openings = Rc::new(Cell::new(0));
    let count = openings.clone();
    let mut view = view(
        cx,
        DrawerOptions {
            label: Some("Editor".into()),
            on_payload_change: Some(Rc::new(|payload: Option<&SharedString>, details| {
                if payload.map(|s| s.as_str()) == Some("invoice") {
                    details.cancel();
                }
            })),
            on_open_change: Some(Rc::new(move |open, _| {
                if open {
                    count.set(count.get() + 1)
                }
            })),
            ..Default::default()
        },
    );
    let drawer = view.read(|page, _, _| page.drawer.clone());
    let agent = view.context().new(|cx| {
        let mut agent = Agent::default();
        agent.track(&drawer, Access::Interactive, cx);
        agent
    });
    let api = view.read(|page, _, cx| page.drawer.read(cx).api().clone());
    for (name, accepted) in [("order", true), ("other", true), ("invoice", false)] {
        let result = act(
            &agent,
            &mut view,
            "Editor",
            "open",
            json!([{"payload":name}]),
        )
        .await;
        assert_eq!(result["ok"], accepted, "{result}");
        assert_eq!(
            api.get_payload().as_deref(),
            Some(if accepted { name } else { "other" })
        );
    }
    assert_eq!(openings.get(), 1);
    view.keys("escape");
    let result = act(&agent, &mut view, "Edit invoice", "press", json!(["Done"])).await;
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(openings.get(), 1);
    assert!(!api.is_open());
}
