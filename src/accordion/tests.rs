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
            api.item_state(&api.get(), &"two words".into(), false),
            AccordionItemState {
                open: false,
                disabled: true,
                index: 1
            }
        );
        assert_eq!(
            api.item_state(&api.get(), &"three".into(), false),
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
        options.value = Some(vec!["a".into(), "veto".into()]);
        instance.set_options(options.clone());
        assert_eq!(instance.opened.borrow()["veto"], PanelOpening::Animate);
        options.value = Some(vec!["a".into()]);
        instance.set_options(options.clone());
        assert!(instance.open("late", find(), cx));
        instance.pending.borrow_mut().expire();
        options.value = Some(vec!["a".into(), "late".into()]);
        instance.set_options(options.clone());
        assert_eq!(instance.opened.borrow()["late"], PanelOpening::Animate);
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
fn synchronous_accordion_owner_echo_uses_the_search_reason(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mounted = Rc::new(RefCell::new(std::rc::Weak::<
            crate::kernel::PrimitiveInstance<AccordionApi>,
        >::new()));
        let instance = define_primitive::<AccordionApi>().create(
            "group",
            AccordionOptions {
                value: Some(vec![]),
                on_value_change: Some({
                    let mounted = mounted.clone();
                    Rc::new(move |value, _| {
                        mounted
                            .borrow()
                            .upgrade()
                            .unwrap()
                            .set_options(AccordionOptions {
                                value: Some(value.to_vec()),
                                ..Default::default()
                            });
                    })
                }),
                ..Default::default()
            },
        );
        mounted.replace(Rc::downgrade(&instance));
        assert!(instance.open(
            "a",
            AccordionChangeOptions {
                reason: Some(AccordionValueChangeReason::FindInPage),
                ..Default::default()
            },
            cx
        ));
        assert!(instance.is_open("a"));
        assert_eq!(instance.opened.borrow()["a"], PanelOpening::Instant);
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

#[gpui::test]
fn accordion_proposals_keep_item_order_cancellation_and_input_priority(cx: &mut TestAppContext) {
    use crate::kernel::{Cause, ChangeSource, with_source};
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let api = define_primitive::<AccordionApi>().create(
        "questions",
        AccordionOptions {
            default_value: vec!["a".into()],
            on_value_change: Some(Rc::new(move |next, details| {
                log.borrow_mut()
                    .push(("root", !next.is_empty(), details.source));
                if next.is_empty() {
                    details.cancel();
                    assert!(details.canceled());
                }
            })),
            ..Default::default()
        },
    );
    cx.update(|cx| {
        let _items = ["a", "b"].map(|key| {
            let log = events.clone();
            api.part::<_, AccordionItemState>(
                "item",
                Default::default(),
                Rc::new(AccordionItemProps {
                    value: Some(key.into()),
                    on_open_change: Some(Rc::new(move |open, details| {
                        log.borrow_mut().push((key, open, details.source));
                    })),
                    ..Default::default()
                }),
                cx,
            )
            .unwrap()
        });
        with_source(ChangeSource::Keyboard, || {
            assert!(api.open("b", Default::default(), cx))
        });
        assert_eq!(
            events.take(),
            [
                ("a", false, ChangeSource::Programmatic),
                ("b", true, ChangeSource::Programmatic),
                ("root", true, ChangeSource::Programmatic),
            ]
        );
        Cause {
            source: Some(ChangeSource::Agent),
            acting_for: Some(ChangeSource::Keyboard),
        }
        .run(|| assert!(!api.close("b", Default::default(), cx)));
        assert_eq!(
            events.take(),
            [
                ("b", false, ChangeSource::Keyboard),
                ("root", false, ChangeSource::Keyboard)
            ]
        );
        assert_eq!(api.get_value(), ["b"]);
    });
}

#[gpui::test]
fn accordion_notifies_each_changed_part_and_only_the_switched_items(cx: &mut TestAppContext) {
    use crate::kernel::{
        BaseSlotProps, Part, Subscription, attrs, bind, part_state, present, subscribe,
    };
    use std::cell::Cell;

    struct Watch {
        heard: Rc<Cell<bool>>,
        shown: Box<dyn Fn() -> String>,
        _listener: Subscription,
    }
    fn watch<P: 'static, S: std::fmt::Debug + 'static>(part: Part<AccordionApi, P, S>) -> Watch {
        let heard = Rc::new(Cell::new(false));
        let flag = heard.clone();
        let listener = subscribe(&part, move |_| flag.set(true));
        Watch {
            heard,
            _listener: listener,
            shown: Box::new(move || {
                format!(
                    "{} {} {:?} {:?} {}",
                    part.slot(),
                    part.key(),
                    part_state(&part),
                    attrs(&part),
                    present(&part)
                )
            }),
        }
    }
    let api = define_primitive::<AccordionApi>().create("a", AccordionOptions::default());
    cx.update(|cx| {
        let mut watches = vec![watch(
            api.part::<(), AccordionState>("root", Default::default(), Rc::new(()), cx)
                .unwrap(),
        )];
        let mut items = Vec::new();
        let mut panels = Vec::new();
        for key in ["a", "b", "c"] {
            let base = || BaseSlotProps {
                id: Some(key.into()),
            };
            let item = || {
                Rc::new(AccordionItemProps {
                    value: Some(key.into()),
                    ..Default::default()
                })
            };
            items.push(
                api.part::<_, AccordionItemState>("item", base(), item(), cx)
                    .unwrap(),
            );
            watches.push(watch(
                api.part::<_, AccordionItemState>("item", base(), item(), cx)
                    .unwrap(),
            ));
            Scope::default()
                .with(Rc::new(ItemScope {
                    root: api.clone(),
                    key: key.into(),
                }))
                .enter(|| {
                    watches.push(watch(
                        api.part::<_, AccordionHeaderState>("header", base(), Rc::new(()), cx)
                            .unwrap(),
                    ));
                    watches.push(watch(
                        api.part::<_, AccordionTriggerState>(
                            "trigger",
                            base(),
                            Rc::new(AccordionTriggerProps::default()),
                            cx,
                        )
                        .unwrap(),
                    ));
                    let panel = || Rc::new(AccordionPanelProps::default());
                    panels.push(
                        api.part::<_, AccordionPanelState>("panel", base(), panel(), cx)
                            .unwrap(),
                    );
                    watches.push(watch(
                        api.part::<_, AccordionPanelState>("panel", base(), panel(), cx)
                            .unwrap(),
                    ));
                });
        }
        let mut previous: Vec<_> = watches.iter().map(|w| (w.shown)()).collect();
        let mut check = |step: &str| {
            let mut count = 0;
            for (w, old) in watches.iter().zip(&mut previous) {
                let new = (w.shown)();
                if w.heard.replace(false) {
                    count += 1;
                } else {
                    assert_eq!(*old, new, "{step}");
                }
                *old = new;
            }
            count
        };
        assert!(api.open("c", Default::default(), cx));
        check("open before binding");
        let mut bound: Vec<_> = items.iter().map(bind).collect();
        check("bind items");
        let mut mounted: Vec<_> = panels.iter().map(bind).collect();
        check("mount panels");
        assert!(api.open("a", Default::default(), cx));
        assert_eq!(check("switch"), 9);
        assert!(present(&panels[2]) && !attrs(&panels[2]).hidden);
        api.finish_exit("c");
        check("exit finished");
        assert!(!present(&panels[2]));
        assert!(api.close("a", Default::default(), cx));
        check("close");
        drop(mounted.remove(1));
        assert_eq!(check("remove panel"), 2);
        mounted.push(bind(&panels[1]));
        assert_eq!(check("return panel"), 2);
        assert!(api.open("b", Default::default(), cx));
        assert!(api.close("b", Default::default(), cx));
        drop(mounted.pop());
        check("remove during exit");
        assert!(!present(&panels[1]));
        api.set_options(AccordionOptions {
            multiple: true,
            ..Default::default()
        });
        assert!(api.open_all(Default::default(), cx));
        assert_eq!(api.get_value(), ["a", "b", "c"]);
        check("open several");
        assert!(api.close_all(Default::default(), cx));
        check("close all");
        assert!(api.open("gone", Default::default(), cx));
        assert_eq!(check("unknown item"), 1);
        api.set_options(AccordionOptions {
            multiple: true,
            disabled: true,
            ..Default::default()
        });
        check("disable");
        drop(bound.remove(0));
        check("remove item");
        assert_eq!(part_state(&items[0]).index, -1);
        assert_eq!(part_state(&items[1]).index, 0);
    });
}

#[gpui::test]
fn accordion_live_order_locks_and_rendered_names_match_a_fresh_mount(cx: &mut TestAppContext) {
    struct Questions {
        order: Vec<&'static str>,
        open: &'static str,
        controller: AccordionController,
        snapshot: Rc<RefCell<HashMap<&'static str, (AccordionItemState, bool)>>>,
    }
    impl Render for Questions {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.snapshot.borrow_mut().clear();
            Accordion::new()
                .controller(self.controller.clone())
                .value([self.open])
                .collapsible(false)
                .children(self.order.iter().copied().map(|key| {
                    let snapshot = self.snapshot.clone();
                    AccordionItem::new()
                        .value(key)
                        .disabled(key == "c")
                        .child(
                            AccordionHeader::new()
                                .with_state(move |header, state| {
                                    assert_eq!(state.disabled, key == "c");
                                    header
                                })
                                .child(
                                    AccordionTrigger::new()
                                        .with_state(move |trigger, _| {
                                            trigger.child(format!("Question {key}"))
                                        })
                                        .render(move |mut props, state, _, _| {
                                            snapshot
                                                .borrow_mut()
                                                .insert(key, (*state, props.attrs_mut().disabled));
                                            props.apply(gpui::div())
                                        }),
                                ),
                        )
                        .child(AccordionPanel::new().with_state(move |panel, state| {
                            assert_eq!(state.disabled, key == "c");
                            panel.child("Answer")
                        }))
                }))
        }
    }

    let make = |order, open| Questions {
        order,
        open,
        controller: create_accordion_controller(),
        snapshot: Rc::default(),
    };
    let mut live = crate::testing::mount(cx, |_, _| make(vec!["a", "b", "c"], "a"));
    live.settle();
    let view = live.root().clone();
    let controller = view.read_with(live.context(), |v, _| v.controller.clone());
    for (order, open) in [
        (vec!["a", "b", "c"], "a"),
        (vec!["c", "b", "a"], "b"),
        (vec!["b", "c"], "c"),
        (vec![], "a"),
        (vec!["c", "a"], "a"),
    ] {
        view.update(live.context(), |v, cx| {
            v.order.clone_from(&order);
            v.open = open;
            cx.notify();
        });
        live.settle();
        let actual = view.read_with(live.context(), |v, _| v.snapshot.borrow().clone());
        let mut second = crate::testing::mount(cx, |_, _| make(order.clone(), open));
        let fresh = second.root().clone();
        second.settle();
        assert_eq!(
            actual,
            fresh.read_with(second.context(), |v, _| v.snapshot.borrow().clone())
        );
        let api = controller.0.instance().unwrap();
        assert_eq!(api.get().items, order);
        assert_eq!(actual.len(), order.len());
        for (index, key) in order.iter().enumerate() {
            let (state, disabled) = actual[key];
            assert_eq!(state.index, isize::try_from(index).unwrap());
            assert_eq!(state.disabled, *key == "c");
            assert_eq!(state.open, *key == open);
            assert_eq!(disabled, state.disabled || state.open);
        }
        let binding = AccordionAgentBinding::new("Questions", controller.clone());
        assert_eq!(
            crate::agent::Control::inspect(&binding).items,
            order
                .iter()
                .map(|key| format!("Question {key}"))
                .collect::<Vec<_>>()
        );
        live.context()
            .update(|_, cx| assert!(!controller.close(open, Default::default(), cx)));
    }
}

#[gpui::test]
fn accordion_pattern_probes_named_and_unnamed_mounted_triggers(cx: &mut TestAppContext) {
    use crate::testing::{Pattern, PatternNode, PatternSnapshot, check_pattern, mount};

    struct Shipping(AccordionController, bool);
    impl Render for Shipping {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Accordion::new().controller(self.0.clone()).children(
                [
                    (
                        "shipping",
                        if self.1 { "Shipping" } else { "" },
                        "Ships in a day.",
                    ),
                    ("returns", "Returns", "Within a month."),
                ]
                .map(|(key, label, text)| {
                    AccordionItem::new()
                        .value(key)
                        .child(AccordionHeader::new().child(AccordionTrigger::new().child(label)))
                        .child(AccordionPanel::new().child(text))
                }),
            )
        }
    }

    for named in [true, false] {
        let controller = create_accordion_controller();
        let mut view = mount(cx, |_, _| Shipping(controller.clone(), named));
        let result = check_pattern(&mut view, Pattern::Accordion, |view, _, _| {
            let Shipping(controller, _) = view;
            let api = controller.0.instance().unwrap();
            let mut snapshot = PatternSnapshot::default();
            for handle in elements(api.context(), "trigger") {
                let key = handle.key();
                let mut trigger = PatternNode::new(key.to_string(), Role::Button);
                trigger.name = handle.accessible_text.borrow().to_string();
                trigger.focus = Some(handle.focus().clone());
                trigger.expanded = Some(api.is_open(key));
                if api.context().parts().get("panel", key).is_some() {
                    let mut panel = PatternNode::new(format!("panel-{key}"), Role::Region);
                    panel.visible = api.context().element("panel", Some(key)).is_some();
                    trigger.controls.push(panel.id.clone());
                    snapshot.nodes.push(panel);
                }
                snapshot.nodes.push(trigger);
            }
            snapshot
        });
        if named {
            result.unwrap();
        } else {
            assert_eq!(
                result.unwrap_err().problems(),
                ["shipping (Button) needs an accessible name"]
            );
        }
        assert!(controller.get_value().is_empty());
    }
}

#[test]
fn accordion_schema_exposes_options_and_inherited_item_keys() {
    let factory = define_primitive::<AccordionApi>();
    let schema = crate::kernel::schema_of(&factory);
    assert_eq!(schema.options.fields.len(), 10);
    assert_eq!(schema.slots["item"].fields.len(), 4);
    for (slot, fields) in [("header", 1), ("trigger", 2), ("panel", 3)] {
        let props = &schema.slots[slot].fields;
        assert_eq!(props.len(), fields);
        assert!(matches!(
            props["value"],
            PropSpec::From {
                kind: PropKind::String,
                from: "item",
                ..
            }
        ));
    }
}

#[gpui::test]
fn retained_panel_builds_its_custom_content_even_while_closed(cx: &mut TestAppContext) {
    struct Draft(AccordionController, Rc<RefCell<Vec<bool>>>);
    impl Render for Draft {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            Accordion::new()
                .controller(self.0.clone())
                .keep_mounted(true)
                .child(
                    AccordionItem::new()
                        .value("reply")
                        .child(AccordionTrigger::new().child("Reply"))
                        .child(AccordionPanel::new().render(move |props, state, _, _| {
                            log.borrow_mut().push(state.open);
                            props.apply(gpui::div().child("Draft"))
                        })),
                )
        }
    }
    let controller = create_accordion_controller();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut view = crate::testing::mount(cx, |_, _| Draft(controller.clone(), log.clone()));
    for open in [false, true, false] {
        if controller.is_open("reply") != open {
            view.context()
                .update(|_, cx| assert!(controller.toggle("reply", Default::default(), cx)));
        }
        view.settle();
        assert_eq!(log.take().last(), Some(&open));
        assert_eq!(controller.0.instance().unwrap().get().panels, ["reply"]);
    }
    // An open and close in one frame never starts a native transition.
    view.context().update(|_, cx| {
        assert!(controller.open("reply", Default::default(), cx));
        assert!(controller.close("reply", Default::default(), cx));
    });
    view.settle();
    assert!(controller.0.instance().unwrap().get().exiting.is_empty());
}

#[gpui::test]
fn accordion_closed_panel_retention_follows_live_root_and_panel_props(cx: &mut TestAppContext) {
    struct ClosedPanels {
        controller: AccordionController,
        findable: bool,
        override_findable: Option<bool>,
    }
    impl Render for ClosedPanels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Accordion::new()
                .controller(self.controller.clone())
                .hidden_until_found(self.findable)
                .child(
                    AccordionItem::new()
                        .value("reply")
                        .child(AccordionTrigger::new().child("Reply"))
                        .child(
                            AccordionPanel::with_props(AccordionPanelProps {
                                hidden_until_found: self.override_findable,
                                ..Default::default()
                            })
                            .child("Draft"),
                        ),
                )
        }
    }
    let controller = create_accordion_controller();
    let mut view = crate::testing::mount(cx, |_, _| ClosedPanels {
        controller: controller.clone(),
        findable: false,
        override_findable: None,
    });
    let root = view.root().clone();
    for (findable, panel, expected) in [
        (false, None, false),
        (true, None, true),
        (true, Some(false), false),
        (false, Some(true), true),
        (false, None, false),
    ] {
        root.update(view.context(), |view, cx| {
            view.findable = findable;
            view.override_findable = panel;
            cx.notify();
        });
        view.settle();
        let instance = controller.0.instance().unwrap();
        assert_eq!(instance.get().panels.contains(&"reply".into()), expected);
        assert!(!controller.is_open("reply"));
    }
}
