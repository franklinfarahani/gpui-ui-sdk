use super::*;
use crate::kernel::define_primitive;
use gpui::{Context, IntoElement, Render, TestAppContext, prelude::*};
use std::cell::Cell;

#[gpui::test]
fn trigger_controls_panel_only_while_mounted(app: &mut TestAppContext) {
    struct Disclosure {
        controller: CollapsibleController,
        panel: bool,
        keep: bool,
    }

    impl Render for Disclosure {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let root = Collapsible::new()
                .controller(self.controller.clone())
                .child(CollapsibleTrigger::new().child("Details"));
            if self.panel {
                root.child(
                    CollapsiblePanel::new()
                        .keep_mounted(self.keep)
                        .child("More information"),
                )
            } else {
                root
            }
        }
    }

    fn check(cx: &mut gpui::VisualTestContext, mounted: bool) {
        crate::testing::settle(cx);
        crate::platform::assert_link(cx, mounted.then_some("Group"));
    }

    let controller = create_collapsible_controller();
    let (view, cx) = app.add_window_view(|_, _| Disclosure {
        controller: controller.clone(),
        panel: true,
        keep: false,
    });
    cx.simulate_accessibility_activation();
    check(cx, false);
    cx.update(|_, cx| assert!(controller.open(CollapsibleChangeOptions::default(), cx)));
    check(cx, true);
    cx.update(|_, cx| assert!(controller.close(CollapsibleChangeOptions::default(), cx)));
    check(cx, false);
    view.update(cx, |host, cx| {
        host.keep = true;
        cx.notify();
    });
    check(cx, true);
    view.update(cx, |host, cx| {
        host.panel = false;
        cx.notify();
    });
    cx.update(|_, cx| assert!(controller.open(CollapsibleChangeOptions::default(), cx)));
    check(cx, false);
}

#[gpui::test]
fn closed_disclosure_binds_its_panel_on_press_or_when_retained(cx: &mut TestAppContext) {
    struct Disclosure {
        controller: CollapsibleController,
        keep: bool,
    }

    impl Render for Disclosure {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Collapsible::new()
                .controller(self.controller.clone())
                .child(CollapsibleTrigger::new().child("Details"))
                .child(
                    CollapsiblePanel::new()
                        .keep_mounted(self.keep)
                        .child(gpui::div().id("details-body").child("More information")),
                )
        }
    }

    fn expanded(cx: &mut gpui::VisualTestContext) -> bool {
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["role"] == "Button")
            .expect("mounted Details trigger")["aria"]["expanded"]
            .as_bool()
            .unwrap()
    }

    for keep_after_bind in [false, true] {
        let controller = create_collapsible_controller();
        let (view, cx) = cx.add_window_view(|_, _| Disclosure {
            controller: controller.clone(),
            keep: false,
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        assert!(!controller.is_open());
        assert!(!expanded(cx));

        let root = controller.0.instance().unwrap();
        assert!(root.panels.borrow().is_none());
        assert!(root.context.element("panel", None).is_none());
        if keep_after_bind {
            view.update(cx, |host, cx| {
                host.keep = true;
                cx.notify();
            });
            crate::testing::settle(cx);
            let binding = root
                .panels
                .borrow()
                .clone()
                .expect("retained panel binds while closed");
            cx.update(|_, cx| {
                assert_eq!(
                    binding.read(cx).phase(cx),
                    crate::motion::PresencePhase::Hidden
                );
            });
            assert!(!controller.is_open());
            assert!(!expanded(cx));
        } else {
            let trigger = root.context.element("trigger", None).unwrap();
            cx.simulate_click(trigger.bounds().unwrap().center(), gpui::Modifiers::none());
            crate::testing::settle(cx);
            assert!(controller.is_open());
            assert!(expanded(cx));
            assert!(root.panels.borrow().is_some());
            assert!(
                root.context
                    .element("panel", None)
                    .unwrap()
                    .bounds()
                    .is_some()
            );
        }
    }
}

#[gpui::test]
fn canceled_key_capture_prevents_both_disclosure_activations(cx: &mut TestAppContext) {
    struct Capture(CollapsibleController);
    impl Render for Capture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .capture_key_down(|event, window, _| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                    }
                })
                .child(
                    Collapsible::new()
                        .controller(self.0.clone())
                        .child(CollapsibleTrigger::new().child("Details")),
                )
        }
    }
    let controller = create_collapsible_controller();
    let (_, cx) = cx.add_window_view(|_, _| Capture(controller.clone()));
    cx.update(|window, cx| controller.focus(window, cx));
    for key in ["enter", "space"] {
        cx.simulate_keystrokes(key);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
        assert!(!controller.is_open());
    }
}

#[gpui::test]
fn kept_disclosure_returns_focus_and_restores_its_natural_height(cx: &mut TestAppContext) {
    struct Kept {
        controller: CollapsibleController,
        content: gpui::FocusHandle,
    }
    impl Render for Kept {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Collapsible::new()
                .default_open(true)
                .controller(self.controller.clone())
                .child(CollapsibleTrigger::new().child("Details"))
                .child(
                    CollapsiblePanel::new().hidden_until_found(true).child(
                        gpui::div()
                            .id("kept-details")
                            .debug_selector(|| "kept-details".into())
                            .h(gpui::px(41.))
                            .track_focus(&self.content)
                            .child("Kept content"),
                    ),
                )
        }
    }
    let controller = create_collapsible_controller();
    let (view, cx) = cx.add_window_view(|_, cx| Kept {
        controller: controller.clone(),
        content: cx.focus_handle().tab_stop(true),
    });
    let height = cx.debug_bounds("kept-details").unwrap().size.height;
    cx.update(|window, cx| {
        view.read(cx).content.clone().focus(window, cx);
        assert!(controller.close(Default::default(), cx));
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        let root = controller.0.instance().unwrap();
        assert!(
            root.context
                .element("trigger", None)
                .unwrap()
                .focus()
                .is_focused(window)
        );
        assert!(!view.read(cx).content.is_focused(window));
        assert!(controller.open(Default::default(), cx));
    });
    crate::testing::settle(cx);
    assert_eq!(cx.debug_bounds("kept-details").unwrap().size.height, height);
}

#[gpui::test]
fn controlled_open_waits_and_uses_the_proposed_reason(cx: &mut TestAppContext) {
    let factory = define_primitive::<CollapsibleApi>();
    cx.update(|cx| {
        let proposed = Rc::new(Cell::new(None));
        let instance = factory.create(
            "disclosure",
            CollapsibleOptions {
                open: Some(false),
                on_open_change: Some({
                    let proposed = proposed.clone();
                    Rc::new(move |open, details| proposed.set(Some((open, details.reason))))
                }),
                ..Default::default()
            },
        );
        assert!(instance.open(
            CollapsibleChangeOptions {
                reason: Some(CollapsibleOpenChangeReason::FindInPage),
                event: None,
            },
            cx
        ));
        assert_eq!(
            proposed.get(),
            Some((true, CollapsibleOpenChangeReason::FindInPage))
        );
        assert!(!instance.is_open());
        assert!(!instance.close(Default::default(), cx));
        assert_eq!(
            proposed.get(),
            Some((true, CollapsibleOpenChangeReason::FindInPage))
        );
        instance.set_options(CollapsibleOptions {
            open: Some(true),
            ..Default::default()
        });
        assert!(instance.is_open());
        assert_eq!(instance.opened.get(), PanelOpening::Instant);
        instance.set_options(CollapsibleOptions {
            open: Some(false),
            on_open_change: Some(Rc::new(|_, details| details.cancel())),
            ..Default::default()
        });
        assert!(!instance.open(
            CollapsibleChangeOptions {
                reason: Some(CollapsibleOpenChangeReason::FindInPage),
                event: None,
            },
            cx
        ));
        instance.set_options(CollapsibleOptions {
            open: Some(true),
            ..Default::default()
        });
        assert_eq!(instance.opened.get(), PanelOpening::Animate);
        instance.set_options(CollapsibleOptions {
            open: Some(false),
            ..Default::default()
        });
        assert!(instance.open(
            CollapsibleChangeOptions {
                reason: Some(CollapsibleOpenChangeReason::FindInPage),
                event: None,
            },
            cx
        ));
        instance.pending.borrow_mut().expire();
        instance.set_options(CollapsibleOptions {
            open: Some(true),
            ..Default::default()
        });
        assert_eq!(instance.opened.get(), PanelOpening::Animate);
    });
}

#[gpui::test]
fn synchronous_disclosure_owner_echo_uses_the_search_reason(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mounted = Rc::new(RefCell::new(std::rc::Weak::<
            crate::kernel::PrimitiveInstance<CollapsibleApi>,
        >::new()));
        let instance = define_primitive::<CollapsibleApi>().create(
            "disclosure",
            CollapsibleOptions {
                open: Some(false),
                on_open_change: Some({
                    let mounted = mounted.clone();
                    Rc::new(move |open, _| {
                        mounted
                            .borrow()
                            .upgrade()
                            .unwrap()
                            .set_options(CollapsibleOptions {
                                open: Some(open),
                                ..Default::default()
                            });
                    })
                }),
                ..Default::default()
            },
        );
        mounted.replace(Rc::downgrade(&instance));
        assert!(instance.open(
            CollapsibleChangeOptions {
                reason: Some(CollapsibleOpenChangeReason::FindInPage),
                ..Default::default()
            },
            cx
        ));
        assert!(instance.is_open());
        assert_eq!(instance.opened.get(), PanelOpening::Instant);
    });
}

#[gpui::test]
fn disclosure_imperative_source_uses_the_shared_reason_vocabulary(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let sources = Rc::new(RefCell::new(Vec::new()));
        let instance = define_primitive::<CollapsibleApi>().create(
            "disclosure",
            CollapsibleOptions {
                on_open_change: Some({
                    let sources = sources.clone();
                    Rc::new(move |_, details| sources.borrow_mut().push(details.source))
                }),
                ..Default::default()
            },
        );
        crate::kernel::with_source(ChangeSource::Mouse, || {
            assert!(instance.open(Default::default(), cx));
        });
        crate::kernel::with_source(ChangeSource::Agent, || {
            assert!(instance.close(Default::default(), cx));
        });
        assert_eq!(
            sources.take(),
            [ChangeSource::Programmatic, ChangeSource::Agent]
        );
    });
}

struct Fixture(CollapsibleController, Rc<RefCell<Vec<bool>>>);
impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let settled = self.1.clone();
        Collapsible::new()
            .controller(self.0.clone())
            .on_open_change_complete(move |open| settled.borrow_mut().push(open))
            .child(CollapsibleTrigger::new().child("Details"))
            .child(CollapsiblePanel::new().child("Contents"))
    }
}

#[gpui::test]
fn mounted_controller_opens_and_closes_without_settling_on_mount(cx: &mut TestAppContext) {
    let controller = create_collapsible_controller();
    let settled = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, _| Fixture(controller.clone(), settled.clone()));
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    visual.update(|_, cx| {
        assert!(settled.borrow().is_empty());
        assert!(controller.open(Default::default(), cx));
        assert!(controller.is_open());
    });
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    visual.update(|_, cx| {
        assert!(controller.close(Default::default(), cx));
        assert!(!controller.is_open());
    });
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    assert_eq!(*settled.borrow(), [true, false]);
}

struct ControlledFixture {
    controller: CollapsibleController,
    open: bool,
    disabled: bool,
    changes: Rc<RefCell<Vec<bool>>>,
}
impl Render for ControlledFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let changes = self.changes.clone();
        Collapsible::new()
            .controller(self.controller.clone())
            .open(self.open)
            .disabled(self.disabled)
            .on_open_change(|_, details| {
                if details.reason == CollapsibleOpenChangeReason::FindInPage {
                    details.cancel();
                }
            })
            .on_open_change_complete(move |open| changes.borrow_mut().push(open))
            .child(CollapsibleTrigger::new().child("Details"))
            .child(CollapsiblePanel::new().keep_mounted(true).child("Contents"))
    }
}

#[gpui::test]
fn controlled_completion_runs_after_delivery_and_veto_does_not_settle(cx: &mut TestAppContext) {
    let controller = create_collapsible_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, visual) = cx.add_window_view(|_, _| ControlledFixture {
        controller: controller.clone(),
        open: false,
        disabled: true,
        changes: changes.clone(),
    });
    visual.simulate_accessibility_activation();
    visual.update(|window, cx| controller.focus(window, cx));
    visual.simulate_keystrokes("enter");
    visual.update(|window, cx| {
        let api = controller.0.instance().unwrap();
        assert!(
            api.context
                .element("trigger", None)
                .unwrap()
                .focus()
                .is_focused(window)
        );
        assert!(!controller.is_open());
        assert!(!controller.open(
            CollapsibleChangeOptions {
                reason: Some(CollapsibleOpenChangeReason::FindInPage),
                event: None,
            },
            cx
        ));
        assert!(controller.open(Default::default(), cx));
        assert!(!controller.is_open());
        assert!(changes.borrow().is_empty());
    });
    view.update(visual, |view, cx| {
        view.open = true;
        cx.notify();
    });
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    assert!(controller.is_open());
    assert_eq!(*changes.borrow(), [true]);
}

#[gpui::test]
fn disclosure_space_activation_follows_the_authored_role(cx: &mut TestAppContext) {
    struct Details(CollapsibleController, bool);
    impl Render for Details {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let keep_link = self.1;
            Collapsible::new()
                .controller(self.0.clone())
                .child(CollapsibleTrigger::new().render(move |mut props, _, _, _| {
                    if keep_link {
                        props.attrs_mut().role = Some(Role::Link);
                    }
                    props.apply(gpui::div().child("Details"))
                }))
                .child(CollapsiblePanel::new().child("More"))
        }
    }
    for keep_link in [true, false] {
        let controller = create_collapsible_controller();
        let (_, cx) = cx.add_window_view(|_, _| Details(controller.clone(), keep_link));
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| controller.focus(window, cx));
        crate::testing::settle(cx);
        let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let role = if keep_link { "Link" } else { "Button" };
        assert!(
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|n| n["aria"]["role"] == role),
            "{tree}"
        );
        cx.simulate_keystrokes("space");
        assert!(!controller.is_open());
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        assert_eq!(controller.is_open(), !keep_link);
    }
}

#[gpui::test]
fn collapsible_disabling_guards_the_trigger_and_agent_and_recovers(app: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use serde_json::json;
    struct Details {
        controller: CollapsibleController,
        inherited: bool,
        disabled: bool,
        requests: Rc<RefCell<Vec<(bool, ChangeSource, CollapsibleOpenChangeReason)>>>,
    }
    impl Render for Details {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let disabled = self.disabled;
            let requests = self.requests.clone();
            FieldSet::new().disabled(disabled && self.inherited).child(
                Collapsible::new()
                    .controller(self.controller.clone())
                    .disabled(disabled && !self.inherited)
                    .on_open_change(move |open, details| {
                        requests
                            .borrow_mut()
                            .push((open, details.source, details.reason))
                    })
                    .child(CollapsibleTrigger::new().child("Details").render(
                        move |mut props, state, _, _| {
                            assert_eq!(state.disabled, disabled);
                            assert_eq!(props.attrs_mut().disabled, disabled);
                            props.apply(gpui::div().size(gpui::px(40.)).child("Details"))
                        },
                    ))
                    .child(CollapsiblePanel::new().child("More")),
            )
        }
    }
    for inherited in [false, true] {
        let controller = create_collapsible_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = app.add_window_view(|_, _| Details {
            controller: controller.clone(),
            inherited,
            disabled: true,
            requests: requests.clone(),
        });
        crate::testing::settle(cx);
        let binding = cx.new(|_| controller.clone());
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(8);
            agent.track(&binding, Access::Interactive, cx);
            agent
        });
        let step = |action: &str, arg| AgentStep {
            r#ref: "collapsible".into(),
            action: action.into(),
            args: vec![arg],
        };
        for disabled in [true, false, true] {
            view.update(cx, |view, cx| {
                view.disabled = disabled;
                cx.notify();
            });
            crate::testing::settle(cx);
            requests.borrow_mut().clear();
            let trigger = controller
                .0
                .instance()
                .unwrap()
                .context
                .element("trigger", None)
                .unwrap();
            cx.simulate_click(trigger.bounds().unwrap().center(), gpui::Modifiers::none());
            crate::testing::settle(cx);
            assert_eq!(controller.is_open(), !disabled);
            agent.update(cx, |agent, cx| {
                let snapshot = agent.snapshot(cx);
                assert_eq!(snapshot.len(), 1);
                let state = &snapshot[0].state;
                assert_eq!(state.properties["disabled"], disabled);
                assert_eq!(state.properties["open"], !disabled);
                let press = step("press", json!("Details"));
                if disabled {
                    assert!(state.actions.is_empty());
                    assert!(agent.act(&[step("setOpen", json!(true))], cx).is_err());
                    assert!(agent.act(&[press], cx).is_err());
                    assert!(requests.borrow().is_empty());
                } else {
                    assert_eq!(state.actions, ["setOpen", "press"]);
                    assert_eq!(state.properties["buttons"], json!(["Details"]));
                    assert!(agent.act(&[step("press", json!("Unknown"))], cx).is_err());
                    agent.act(&[press], cx).unwrap();
                    assert!(!controller.is_open());
                    let closed = agent.snapshot(cx);
                    assert!(!closed[0].state.properties.contains_key("buttons"));
                    let sole = AgentStep {
                        r#ref: "collapsible".into(),
                        action: "press".into(),
                        args: vec![],
                    };
                    agent.act(&[sole], cx).unwrap();
                    assert!(controller.is_open());
                    agent.act(&[step("press", json!("details"))], cx).unwrap();
                    assert!(!controller.is_open());
                    for open in [true, false] {
                        agent.act(&[step("setOpen", json!(open))], cx).unwrap();
                        assert_eq!(controller.is_open(), open);
                    }
                    use CollapsibleOpenChangeReason::{Imperative, TriggerPress};
                    assert_eq!(
                        *requests.borrow(),
                        [
                            (true, ChangeSource::Mouse, TriggerPress),
                            (false, ChangeSource::Agent, TriggerPress),
                            (true, ChangeSource::Agent, TriggerPress),
                            (false, ChangeSource::Agent, TriggerPress),
                            (true, ChangeSource::Agent, Imperative),
                            (false, ChangeSource::Agent, Imperative),
                        ]
                    );
                }
            });
        }
    }
}
