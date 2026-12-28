use super::*;
use crate::kernel::define_primitive;
use gpui::{Context, IntoElement, Render, TestAppContext, prelude::*};

#[gpui::test]
fn single_multiple_locked_and_controlled_values(cx: &mut TestAppContext) {
    let factory = define_primitive::<AccordionApi>();
    cx.update(|cx| {
        let instance = factory.create(
            "accordion",
            AccordionOptions {
                collapsible: false,
                ..Default::default()
            },
        );
        let cause = AccordionChangeOptions::default;
        assert!(instance.open("a", cause(), cx));
        assert!(!instance.close("a", cause(), cx));
        assert!(instance.open("b", cause(), cx));
        assert_eq!(instance.get_value(), vec!["b"]);
        instance.set_options(AccordionOptions {
            multiple: true,
            ..Default::default()
        });
        assert!(instance.open("a", cause(), cx));
        assert_eq!(instance.get_value(), vec!["b", "a"]);
        assert!(!instance.set_value(vec!["b".into(), "a".into()], cause(), cx));
        instance.set_options(AccordionOptions {
            value: Some(vec!["b".into()]),
            ..Default::default()
        });
        assert!(instance.set_value(vec!["a".into(), "b".into()], cause(), cx));
        assert_eq!(instance.get_value(), vec!["b"]);
        instance.set_options(AccordionOptions {
            value: Some(vec!["a".into()]),
            ..Default::default()
        });
        assert_eq!(instance.get_value(), vec!["a"]);
    });
}

struct Fixture(AccordionController, Rc<RefCell<Vec<&'static str>>>);
impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let requests = self.1.clone();
        Accordion::new()
            .controller(self.0.clone())
            .on_value_change(move |_, _| requests.borrow_mut().push("root"))
            .child(
                AccordionItem::new()
                    .value("a")
                    .on_open_change({
                        let requests = self.1.clone();
                        move |open, details| {
                            requests.borrow_mut().push("a");
                            if !open {
                                details.cancel();
                            }
                        }
                    })
                    .child(AccordionHeader::new().child(AccordionTrigger::new().child("First")))
                    .child(AccordionPanel::new().child("Panel A")),
            )
            .child(
                AccordionItem::new()
                    .value("b")
                    .child(AccordionTrigger::new().child("Second"))
                    .child(AccordionPanel::new().child("Panel B")),
            )
    }
}

#[gpui::test]
fn mounted_controller_calls_item_before_root_and_respects_veto(cx: &mut TestAppContext) {
    let controller = create_accordion_controller();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, _| Fixture(controller.clone(), requests.clone()));
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    visual.update(|_, cx| {
        assert!(controller.open("a", Default::default(), cx));
        assert!(!controller.open("b", Default::default(), cx));
        assert_eq!(controller.get_value(), vec!["a"]);
    });
    assert_eq!(*requests.borrow(), ["a", "root", "a"]);
}

struct KeysFixture(AccordionController);
impl Render for KeysFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Accordion::new()
            .multiple(true)
            .controller(self.0.clone())
            .children([("one", false), ("two words", true), ("three", false)].map(
                |(key, disabled)| {
                    AccordionItem::new()
                        .value(key)
                        .disabled(disabled)
                        .child(AccordionHeader::new().child(AccordionTrigger::new().child(key)))
                        .child(AccordionPanel::new().child(key))
                },
            ))
    }
}

#[gpui::test]
fn mounted_keys_open_enabled_items_and_leave_a_disabled_trigger_focusable(cx: &mut TestAppContext) {
    let control = create_accordion_controller();
    let (_, visual) = cx.add_window_view(|_, _| KeysFixture(control.clone()));
    visual.simulate_accessibility_activation();
    visual.update(|window, cx| control.focus(Some("two words"), window, cx));
    visual.simulate_keystrokes("enter");
    visual.update(|window, _| {
        let api = control.0.instance().unwrap();
        assert!(
            api.context
                .element("trigger", Some("two words"))
                .unwrap()
                .focus()
                .is_focused(window)
        );
        assert!(!control.is_open("two words"));
        assert!(api.context.element("panel", Some("two words")).is_none());
    });
    visual.update(|window, cx| control.focus(None, window, cx));
    visual.simulate_keystrokes("enter");
    assert!(control.is_open("one"));
    visual.update(|_, cx| {
        assert!(control.open_all(Default::default(), cx));
        assert_eq!(
            control.get_value(),
            vec![SharedString::from("one"), "three".into()]
        );
        assert!(control.close_all(Default::default(), cx));
        assert!(control.get_value().is_empty());
    });
}

#[gpui::test]
fn named_item_state_contains_disabled_and_current_index(cx: &mut TestAppContext) {
    let control = create_accordion_controller();
    let (_, visual) = cx.add_window_view(|_, _| KeysFixture(control.clone()));
    visual.simulate_accessibility_activation();
    visual.update(|_, _| {
        let api = control.0.instance().unwrap();
        assert_eq!(
            api.item_state("two words", false),
            AccordionItemState {
                open: false,
                disabled: true,
                index: 1
            }
        );
        assert_eq!(
            api.item_state("three", false),
            AccordionItemState {
                open: false,
                disabled: false,
                index: 2
            }
        );
    });
}

#[gpui::test]
fn equal_accordion_values_stay_quiet_and_disabled_changes_reach_triggers(cx: &mut TestAppContext) {
    let mut options = AccordionOptions {
        value: Some(vec!["a".into()]),
        ..Default::default()
    };
    let instance = define_primitive::<AccordionApi>().create("group", options.clone());
    let updates = Rc::new(std::cell::Cell::new(0));
    let seen = updates.clone();
    let _watch = instance.subscribe(move || seen.set(seen.get() + 1));
    instance.set_options(options.clone());
    assert_eq!(updates.get(), 0);
    options.disabled = true;
    instance.set_options(options.clone());
    assert!(instance.item_disabled("a"));
    assert_eq!(updates.get(), 1);
    options.value = Some(vec!["b".into()]);
    instance.set_options(options);
    assert!(instance.is_open("b"));
    assert_eq!(updates.get(), 2);
    cx.run_until_parked();
}

#[gpui::test]
fn accordion_search_reason_applies_only_to_the_accepted_opening(cx: &mut TestAppContext) {
    let reason = Rc::new(std::cell::Cell::new(None));
    let requests = reason.clone();
    let mut options = AccordionOptions {
        multiple: true,
        value: Some(vec![]),
        on_value_change: Some(Rc::new(move |next, details| {
            requests.set(Some(details.reason));
            if next.iter().any(|key| key == "veto") {
                details.cancel();
            }
        })),
        ..Default::default()
    };
    let instance = define_primitive::<AccordionApi>().create("group", options.clone());
    let find = || AccordionChangeOptions {
        reason: Some(AccordionValueChangeReason::FindInPage),
        ..Default::default()
    };
    cx.update(|cx| {
        assert!(instance.open("a", find(), cx));
        options.value = Some(vec!["a".into()]);
        instance.set_options(options.clone());
        assert_eq!(instance.opened.borrow()["a"], PanelOpening::Instant);
        assert!(!instance.open("veto", find(), cx));
        assert!(instance.open("replaced-by-owner", find(), cx));
        options.value = Some(vec!["a".into(), "b".into()]);
        instance.set_options(options);
        assert_eq!(instance.opened.borrow()["b"], PanelOpening::Animate);
        assert_eq!(instance.opened.borrow()["a"], PanelOpening::Instant);
        assert!(instance.toggle(
            "a",
            AccordionChangeOptions {
                reason: Some(AccordionValueChangeReason::TriggerPress),
                ..Default::default()
            },
            cx
        ));
        assert_eq!(reason.get(), Some(AccordionValueChangeReason::TriggerPress));
    });
}

#[gpui::test]
fn accordion_renders_only_open_regions_and_marks_their_triggers_expanded(cx: &mut TestAppContext) {
    struct Regions;
    impl Render for Regions {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Accordion::new().default_value(["first item"]).children(
                ["first item", "closed", "kept", "find"].map(|key| {
                    AccordionItem::new()
                        .value(key)
                        .child(
                            AccordionTrigger::new()
                                .aria_label(key)
                                .child(gpui::div().child(key)),
                        )
                        .child(
                            AccordionPanel::new()
                                .keep_mounted(key == "kept")
                                .hidden_until_found(key == "find")
                                .child("Content"),
                        )
                }),
            )
        }
    }
    let (_, cx) = cx.add_window_view(|_, _| Regions);
    cx.simulate_accessibility_activation();
    let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    assert_eq!(
        nodes
            .values()
            .filter(|n| n["aria"]["role"] == "Region")
            .count(),
        1
    );
    let region = nodes
        .values()
        .find(|n| n["aria"]["role"] == "Region")
        .unwrap();
    assert_eq!(region["aria"]["label"], "first item");
    for key in ["first item", "closed", "kept", "find"] {
        let trigger = nodes
            .values()
            .find(|n| n["aria"]["role"] == "Button" && n["aria"]["label"] == key)
            .unwrap();
        assert_eq!(trigger["aria"]["expanded"], key == "first item");
    }
}

#[gpui::test]
fn a_retained_accordion_panel_returns_focus_to_its_trigger_when_closed(cx: &mut TestAppContext) {
    struct Retained(AccordionController, gpui::FocusHandle);
    impl Render for Retained {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Accordion::new()
                .default_value(["item"])
                .collapsible(true)
                .keep_mounted(true)
                .controller(self.0.clone())
                .child(
                    AccordionItem::new()
                        .value("item")
                        .child(AccordionTrigger::new().child("Item"))
                        .child(
                            AccordionPanel::new().child(
                                gpui::div()
                                    .id("retained-content")
                                    .track_focus(&self.1)
                                    .child("Content"),
                            ),
                        ),
                )
        }
    }
    let controller = create_accordion_controller();
    let (view, cx) =
        cx.add_window_view(|_, cx| Retained(controller.clone(), cx.focus_handle().tab_stop(true)));
    cx.update(|window, cx| {
        view.read(cx).1.clone().focus(window, cx);
        assert!(controller.close("item", Default::default(), cx));
    });
    crate::testing::settle(cx);
    cx.update(|window, _| {
        let root = controller.0.instance().unwrap();
        assert!(
            root.context
                .element("trigger", Some("item"))
                .unwrap()
                .focus()
                .is_focused(window)
        );
    });
}

#[gpui::test]
fn remounting_an_open_panel_does_not_report_a_transition(cx: &mut TestAppContext) {
    struct View {
        mounted: bool,
        open: bool,
        settled: Rc<std::cell::Cell<usize>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Accordion::new()
                .id("group")
                .value(self.open.then_some("item"))
                .when(self.mounted, |root| {
                    let settled = self.settled.clone();
                    root.child(
                        AccordionItem::new()
                            .value("item")
                            .on_open_change_complete(move |_| settled.set(settled.get() + 1))
                            .child(AccordionTrigger::new().child("Item"))
                            .child(AccordionPanel::new().child("Panel")),
                    )
                })
        }
    }
    let settled = Rc::new(std::cell::Cell::new(0));
    let (view, cx) = cx.add_window_view(|_, _| View {
        mounted: true,
        open: false,
        settled: settled.clone(),
    });
    for (mounted, open) in [(false, true), (true, true)] {
        view.update(cx, |view, cx| {
            view.mounted = mounted;
            view.open = open;
            cx.notify();
        });
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    assert_eq!(settled.get(), 0);
}

#[gpui::test]
fn animated_panel_waits_for_height_exit_and_cancels_a_reversed_close(cx: &mut TestAppContext) {
    use std::time::Duration;
    struct Animated(AccordionController, Rc<RefCell<Vec<bool>>>);
    impl Render for Animated {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let complete = self.1.clone();
            Accordion::new()
                .controller(self.0.clone())
                .default_value(["a"])
                .child(
                    AccordionItem::new()
                        .value("a")
                        .on_open_change_complete(move |open| complete.borrow_mut().push(open))
                        .child(AccordionTrigger::new().child("Question"))
                        .child(
                            AccordionPanel::with_props(AccordionPanelProps {
                                motion: Some(crate::motion::PresenceMotion {
                                    duration: Duration::from_millis(100),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            })
                            .child("Answer"),
                        ),
                )
        }
    }
    let clock = cx.executor();
    let controller = create_accordion_controller();
    let log = Rc::new(RefCell::new(vec![]));
    let (_, cx) = cx.add_window_view(|_, _| Animated(controller.clone(), log.clone()));
    cx.run_until_parked();
    assert!(log.borrow().is_empty());
    for reverse in [true, false] {
        cx.update(|_, cx| assert!(controller.close("a", Default::default(), cx)));
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert!(log.borrow().is_empty());
        if reverse {
            cx.update(|_, cx| assert!(controller.open("a", Default::default(), cx)));
            cx.run_until_parked();
        }
        clock.advance_clock(Duration::from_millis(110));
        cx.run_until_parked();
        assert_eq!(log.take(), [reverse]);
    }
}

#[gpui::test]
fn accordion_activates_a_custom_button_on_space_release(cx: &mut TestAppContext) {
    struct Links(AccordionController);
    impl Render for Links {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Accordion::new().controller(self.0.clone()).child(
                AccordionItem::new()
                    .value("first item")
                    .child(
                        AccordionTrigger::new()
                            .render(|props, _, _, _| props.apply(gpui::div().child("Details"))),
                    )
                    .child(AccordionPanel::new().child("More")),
            )
        }
    }
    let controller = create_accordion_controller();
    let (_, cx) = cx.add_window_view(|_, _| Links(controller.clone()));
    cx.update(|window, cx| controller.focus(Some("first item"), window, cx));
    cx.simulate_keystrokes("space");
    assert!(controller.get_value().is_empty());
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    assert_eq!(
        controller.get_value(),
        vec![SharedString::from("first item")]
    );
}

#[gpui::test]
fn accordion_root_and_fieldset_disable_the_trigger_and_agent(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use gpui::{Modifiers, px};
    use std::cell::Cell;

    struct Disclosure {
        controller: AccordionController,
        root_disabled: bool,
        fieldset_disabled: bool,
        trigger_disabled: Rc<Cell<Option<bool>>>,
    }

    impl Render for Disclosure {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let trigger_disabled = self.trigger_disabled.clone();
            FieldSet::new().disabled(self.fieldset_disabled).child(
                Accordion::new()
                    .controller(self.controller.clone())
                    .disabled(self.root_disabled)
                    .collapsible(true)
                    .child(
                        AccordionItem::new()
                            .value("a")
                            .child(AccordionHeader::new().child(
                                AccordionTrigger::new().aria_label("A").render(
                                    move |mut props, state, _, _| {
                                        assert_eq!(props.attrs_mut().disabled, state.disabled);
                                        trigger_disabled.set(Some(state.disabled));
                                        props.apply(gpui::div().size(px(32.)).child("A"))
                                    },
                                ),
                            ))
                            .child(AccordionPanel::new().child("Details")),
                    ),
            )
        }
    }

    let controller = create_accordion_controller();
    let trigger_disabled = Rc::new(Cell::new(None));
    let (view, cx) = cx.add_window_view(|_, _| Disclosure {
        controller: controller.clone(),
        root_disabled: false,
        fieldset_disabled: false,
        trigger_disabled: trigger_disabled.clone(),
    });
    cx.update(|window, _| window.activate_window());
    let binding = cx.new(|_| AccordionAgentBinding::new("Questions", controller.clone()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let step = |action: &str| AgentStep {
        r#ref: "Questions".into(),
        action: action.into(),
        args: vec![serde_json::json!("a")],
    };

    for (root_disabled, fieldset_disabled) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        let disabled = root_disabled || fieldset_disabled;
        trigger_disabled.set(None);
        view.update(cx, |view, cx| {
            view.root_disabled = root_disabled;
            view.fieldset_disabled = fieldset_disabled;
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(trigger_disabled.get(), Some(disabled));
        let bounds = controller
            .0
            .instance()
            .unwrap()
            .context()
            .parts()
            .get("trigger", "a")
            .unwrap()
            .bounds()
            .unwrap();
        cx.simulate_click(bounds.center(), Modifiers::none());
        crate::testing::settle(cx);
        assert_eq!(controller.get_value().is_empty(), disabled);

        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            let state = &snapshot[0].state;
            assert_eq!(state.properties["disabled"], disabled);
            if disabled {
                assert!(state.actions.is_empty());
                assert!(agent.act(&[step("open")], cx).is_err());
                assert!(controller.get_value().is_empty());
            } else {
                assert_eq!(controller.get_value(), [SharedString::from("a")]);
                assert!(state.actions.contains(&"close"));
                agent.act(&[step("close")], cx).unwrap();
                assert!(controller.get_value().is_empty());
            }
        });
    }
}
