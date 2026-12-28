use super::*;
use gpui::{
    AppContext as _, Context, IntoElement, ParentElement, Render, Styled, TestAppContext, px,
};
use std::cell::Cell;

struct Example {
    controller: ToolbarController,
    vertical: bool,
    rtl: bool,
    disabled: bool,
    group_disabled: bool,
    unavailable: bool,
    field: Option<Entity<crate::text::TextInput>>,
    presses: Rc<Cell<usize>>,
}

impl Example {
    fn new(controller: ToolbarController) -> Self {
        Self {
            controller,
            vertical: false,
            rtl: false,
            disabled: false,
            group_disabled: false,
            unavailable: false,
            field: None,
            presses: Rc::default(),
        }
    }
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let orientation = if self.vertical {
            ToolbarOrientation::Vertical
        } else {
            ToolbarOrientation::Horizontal
        };
        let presses = self.presses.clone();
        let group = ToolbarGroup::new()
            .disabled(self.group_disabled)
            .child(
                ToolbarButton::new()
                    .key("bold")
                    .disabled(self.unavailable)
                    .focusable_when_disabled(false)
                    .child("Bold")
                    .on_press(move |_, _, _| presses.set(presses.get() + 1)),
            )
            .child(ToolbarLink::new().key("help").child("Help"));
        let group = if let Some(input) = &self.field {
            group.child(ToolbarInput::new().key("query").editor(input.clone()))
        } else {
            group
        };
        Toolbar::new()
            .id("example-toolbar")
            .aria_label("Editor commands")
            .controller(self.controller.clone())
            .orientation(orientation)
            .rtl(self.rtl)
            .disabled(self.disabled)
            .flex()
            .gap(px(5.))
            .child(group)
            .child(ToolbarSeparator::new())
            .child(ToolbarButton::new().key("undo").child("Undo"))
    }
}

fn state(controller: &ToolbarController) -> ToolbarStore {
    controller.0.instance().unwrap().get()
}

fn handle(controller: &ToolbarController, slot: &'static str, key: &str) -> gpui::FocusHandle {
    controller
        .0
        .instance()
        .unwrap()
        .context()
        .parts()
        .get(slot, key)
        .unwrap()
        .focus()
        .clone()
}

#[gpui::test]
fn toolbar_reports_roles_orientation_and_disabled_groups_follow_root(cx: &mut TestAppContext) {
    let controller = create_toolbar_controller();
    let (view, cx) = cx.add_window_view(|_, _| Example::new(controller.clone()));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    assert_eq!(
        state(&controller).root.orientation,
        ToolbarOrientation::Horizontal
    );
    view.update(cx, |view, cx| {
        view.vertical = true;
        view.group_disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        state(&controller).root.orientation,
        ToolbarOrientation::Vertical
    );
    let members = state(&controller).members;
    assert_eq!(
        members.get("help").map(|m| &m.rules),
        Some(&Rules {
            disabled: true,
            focusable: true
        })
    );
    assert_eq!(
        members.get("bold").map(|m| &m.rules),
        Some(&Rules {
            disabled: true,
            focusable: false
        })
    );
    assert!(!members["undo"].rules.disabled);
    cx.update(|window, _| {
        let tree = window.debug_a11y_tree_json().unwrap();
        let json: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = json["nodes"].as_object().unwrap();
        assert!(
            nodes.values().any(|node| node["aria"]["role"] == "Toolbar"
                && node["aria"]["orientation"] == "Vertical"),
            "{tree}"
        );
        assert!(
            nodes.values().any(|node| node["aria"]["role"] == "Splitter"
                && node["aria"]["orientation"] == "Horizontal"),
            "{tree}"
        );
    });
    view.update(cx, |view, cx| {
        view.disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        state(&controller)
            .members
            .values()
            .all(|member| member.rules.disabled)
    );
}

#[gpui::test]
fn toolbar_bindings_notify_only_the_affected_member_at_every_size(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, define_primitive, subscribe};

    cx.add_empty_window().update(|window, cx| {
        for n in [10, 500, 2000] {
            let toolbar =
                define_primitive::<ToolbarApi>().create("toolbar", ToolbarOptions::default());
            let heard = Rc::new(RefCell::new(Vec::new()));
            let buttons = (0..n)
                .map(|i| {
                    let key: SharedString = format!("b{i}").into();
                    let props = Rc::new(ToolbarButtonProps {
                        key: key.clone(),
                        ..Default::default()
                    });
                    let part = toolbar
                        .part::<_, ToolbarButtonState>(
                            "button",
                            BaseSlotProps::default(),
                            props.clone(),
                            cx,
                        )
                        .unwrap();
                    let subscription = subscribe(&part, {
                        let heard = heard.clone();
                        move |_| heard.borrow_mut().push(i)
                    });
                    let button = PartContext {
                        handle: toolbar.context().parts().ensure("button", &key, cx),
                        props,
                        instance: toolbar.clone(),
                        around: Scope::default(),
                    };
                    (button, subscription)
                })
                .collect::<Vec<_>>();
            for (i, (button, _)) in buttons.iter().enumerate() {
                ToolbarButtonPart::bind(button, "Button".into(), window, cx);
                assert_eq!(heard.take(), [i], "binding {i} of {n}");
            }
            ToolbarButtonPart::bind(&buttons[1].0, "Updated".into(), window, cx);
            assert_eq!(heard.take(), [1]);
            ToolbarButtonPart::bind(&buttons[1].0, "Updated".into(), window, cx);
            assert!(heard.borrow().is_empty());
            update_segment(&toolbar, "b1".into(), false, true);
            assert_eq!(heard.take(), [1]);
            assert!(toolbar.get().members["b1"].button_label.is_none());
        }
    });
}

#[gpui::test]
fn toolbar_moves_tab_stop_when_command_becomes_disabled(cx: &mut TestAppContext) {
    let controller = create_toolbar_controller();
    let (view, cx) = cx.add_window_view(|_, _| Example::new(controller.clone()));
    cx.run_until_parked();
    assert_eq!(state(&controller).stop.as_deref(), Some("bold"));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let _subscriptions = cx.update(|_, cx| {
        let toolbar = controller.0.instance().unwrap();
        [("button", "bold"), ("link", "help"), ("button", "undo")].map(|(slot, key)| {
            let props = toolbar
                .context()
                .parts()
                .get(slot, key)
                .unwrap()
                .props::<ToolbarButtonProps>()
                .unwrap();
            let part = toolbar
                .part::<_, ToolbarState>(slot, Default::default(), props, cx)
                .unwrap();
            let heard = heard.clone();
            crate::kernel::subscribe(&part, move |update| {
                heard.borrow_mut().push((key, update.changed.clone()))
            })
        })
    });
    view.update(cx, |view, cx| {
        view.unavailable = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(state(&controller).stop.as_deref(), Some("help"));
    assert_eq!(
        heard.take(),
        [
            ("bold", vec!["members"]),
            ("bold", vec!["stop"]),
            ("help", vec!["stop"]),
        ]
    );
    crate::testing::settle(cx);
    cx.update(|window, cx| window.focus_next(cx));
    cx.update(|window, _| {
        assert!(
            handle(&controller, "link", "help").is_focused(window),
            "tab"
        )
    });
    cx.simulate_keystrokes("right");
    cx.update(|window, _| {
        assert!(
            handle(&controller, "button", "undo").is_focused(window),
            "first right"
        )
    });
    assert_eq!(
        heard.take(),
        [("help", vec!["stop"]), ("undo", vec!["stop"])]
    );
    cx.simulate_keystrokes("right");
    cx.update(|window, _| {
        assert!(
            handle(&controller, "link", "help").is_focused(window),
            "second right"
        )
    });
    assert_eq!(
        heard.take(),
        [("undo", vec!["stop"]), ("help", vec!["stop"])]
    );
}

#[gpui::test]
fn disabled_toolbar_button_without_focus_never_claims_the_stop(cx: &mut TestAppContext) {
    struct Availability(ToolbarController, bool);
    impl Render for Availability {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let disabled = !self.1;
            Toolbar::new()
                .id("availability")
                .controller(self.0.clone())
                .child(
                    ToolbarButton::new()
                        .key("disabled-button")
                        .disabled(true)
                        .focusable_when_disabled(false)
                        .child("Disabled button")
                        .render(|mut props, state, _, _| {
                            let attrs = props.attrs_mut();
                            assert_eq!(attrs.role, Some(Role::Button));
                            assert!(attrs.disabled && state.disabled);
                            props.apply(gpui::div())
                        }),
                )
                .child(ToolbarGroup::new().disabled(disabled).child(
                    ToolbarLink::new().key("link").child("Link").render(
                        move |mut props, state, _, _| {
                            let attrs = props.attrs_mut();
                            assert_eq!(attrs.role, Some(Role::Link));
                            assert_eq!(attrs.disabled, disabled);
                            assert_eq!(state.disabled, disabled);
                            props.apply(gpui::div())
                        },
                    ),
                ))
                .child(ToolbarButton::new().key("enabled").child("Enabled"))
        }
    }

    let controller = create_toolbar_controller();
    let mut view = crate::testing::mount(cx, |_, _| Availability(controller.clone(), false));
    assert!(
        !state(&controller).members["disabled-button"]
            .rules
            .focusable
    );
    assert_eq!(state(&controller).stop.as_deref(), Some("enabled"));
    assert_eq!(
        view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
        1
    );
    view.context().update(|window, cx| window.focus_next(cx));
    assert!(view.read(|_, window, _| handle(&controller, "button", "enabled").is_focused(window)));

    let root = view.root().clone();
    root.update(view.context(), |view, cx| {
        view.1 = true;
        cx.notify();
    });
    view.settle();
    view.keys("left");
    assert!(view.read(|_, window, _| handle(&controller, "link", "link").is_focused(window)));
    assert_eq!(
        view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
        1
    );
}

#[gpui::test]
fn toolbar_keeps_disabled_controls_reachable_without_activating_them(cx: &mut TestAppContext) {
    let controller = create_toolbar_controller();
    let presses = Rc::new(Cell::new(0));
    let (view, cx) = cx.add_window_view(|_, _| {
        let mut view = Example::new(controller.clone());
        view.presses = presses.clone();
        view
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(
            handle(&controller, "button", "bold").is_rendered(window),
            "bold rendered"
        );
        controller.focus(window, cx);
        assert!(
            handle(&controller, "button", "bold").is_focused(window),
            "bold focused"
        );
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(presses.get(), 1);
    view.update(cx, |view, cx| {
        view.group_disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| handle(&controller, "button", "undo").focus(window, cx));
    crate::testing::settle(cx);
    cx.simulate_keystrokes("left");
    crate::testing::settle(cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    cx.update(|window, _| assert!(handle(&controller, "link", "help").is_focused(window)));
    assert_eq!(presses.get(), 1);
}

#[gpui::test]
fn toolbar_only_leaves_a_field_at_a_caret_boundary(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let controller = create_toolbar_controller();
    let mut view = crate::testing::mount(cx, |window, cx| {
        let mut view = Example::new(controller.clone());
        view.field = Some(cx.new(|cx| crate::text::TextInput::new("Search", window, cx)));
        view
    });
    view.keys("tab right right");
    assert!(view.read(|fixture, window, cx| {
        fixture
            .field
            .as_ref()
            .unwrap()
            .read(cx)
            .focus()
            .is_focused(window)
    }));
    view.type_text("ab");
    assert_eq!(
        view.read(|fixture, _, cx| fixture.field.as_ref().unwrap().read(cx).value().to_owned()),
        "ab"
    );
    view.keys("left");
    assert!(view.read(|fixture, window, cx| {
        fixture
            .field
            .as_ref()
            .unwrap()
            .read(cx)
            .focus()
            .is_focused(window)
    }));
    view.keys("left");
    assert!(view.read(|fixture, _, cx| fixture.field.as_ref().unwrap().read(cx).caret_at_start()));
    view.keys("left");
    assert!(view.read(|_, window, _| handle(&controller, "link", "help").is_focused(window)));
    let field = view.read(|fixture, _, _| fixture.field.clone().unwrap());
    view.keys("right");
    field.update_in(view.context(), |input, window, cx| {
        input.set_selected_text_range(0..2, window, cx);
    });
    view.keys("left");
    assert!(view.read(|_, window, cx| {
        let input = field.read(cx);
        input.focus().is_focused(window) && input.caret_at_start()
    }));
    view.keys("right");
    assert!(view.read(|_, window, cx| {
        let input = field.read(cx);
        input.focus().is_focused(window) && !input.caret_at_start() && !input.caret_at_end()
    }));
    view.keys("right right");
    assert!(view.read(|_, window, _| handle(&controller, "button", "undo").is_focused(window)));
}

#[gpui::test]
fn toolbar_keeps_the_stop_when_a_focused_key_changes_part(cx: &mut TestAppContext) {
    struct Swap(ToolbarController, bool);
    impl Render for Swap {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let member = if self.1 {
                ToolbarLink::new()
                    .key("swap")
                    .id("swap-link")
                    .child("Replacement")
                    .into_any_element()
            } else {
                ToolbarButton::new()
                    .key("swap")
                    .id("swap-button")
                    .child("Original")
                    .into_any_element()
            };
            Toolbar::new()
                .id("swap-toolbar")
                .controller(self.0.clone())
                .flex()
                .child(member)
                .child(ToolbarButton::new().key("next").child("Next"))
        }
    }
    let controller = create_toolbar_controller();
    let mut view = crate::testing::mount(cx, |_, _| Swap(controller.clone(), false));
    view.context()
        .update(|window, cx| handle(&controller, "button", "swap").focus(window, cx));
    let root = view.root().clone();
    root.update(view.context(), |view, cx| {
        view.1 = true;
        cx.notify();
    });
    view.settle();
    let replacement = controller
        .0
        .instance()
        .unwrap()
        .context()
        .parts()
        .get("link", "swap")
        .expect("replacement toolbar link mounted with preserved key");
    assert!(view.read(|_, window, _| replacement.focus().is_focused(window)));
    assert!(state(&controller).members.contains_key("swap"));
    assert!(state(&controller).members["swap"].button_label.is_none());
    assert_eq!(
        view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
        1
    );
}

#[gpui::test]
fn toolbar_rebinds_a_focused_input_key_to_its_replacement(cx: &mut TestAppContext) {
    let controller = create_toolbar_controller();
    let mut view = crate::testing::mount(cx, |window, cx| {
        let mut toolbar = Example::new(controller.clone());
        toolbar.field =
            Some(cx.new(|cx| crate::text::TextInput::new("Original search", window, cx)));
        toolbar
    });
    view.keys("tab right right");
    assert!(view.read(|fixture, window, cx| {
        fixture
            .field
            .as_ref()
            .unwrap()
            .read(cx)
            .focus()
            .is_focused(window)
    }));

    let root = view.root().clone();
    view.context().update(|window, cx| {
        let input = cx.new(|cx| crate::text::TextInput::new("Replacement search", window, cx));
        root.update(cx, |toolbar, cx| {
            toolbar.field = Some(input);
            cx.notify();
        });
    });
    view.settle();
    assert!(view.read(|fixture, window, cx| {
        fixture
            .field
            .as_ref()
            .unwrap()
            .read(cx)
            .focus()
            .is_focused(window)
    }));
    view.type_text("result");
    assert!(
        view.read(|fixture, _, cx| fixture.field.as_ref().unwrap().read(cx).value() == "result")
    );
    assert_eq!(
        view.accessibility_tree().unwrap()["frame"]["tab_stop_count"],
        1
    );
}

#[gpui::test]
fn toolbar_agent_presses_buttons_by_text(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use serde_json::json;

    let controller = create_toolbar_controller();
    let presses = Rc::new(Cell::new(0));
    let (view, visual) = cx.add_window_view(|_, _| {
        let mut view = Example::new(controller.clone());
        view.presses = presses.clone();
        view
    });
    crate::testing::settle(visual);
    let owner = visual.update(|window, cx| {
        cx.new(|_| ToolbarAgent::new("Editor commands", controller.clone(), window))
    });
    let agent = cx.update(|cx| cx.new(|_| Agent::new(16)));
    let press = |text| AgentStep {
        r#ref: "Editor commands".into(),
        action: "press".into(),
        args: vec![json!(text)],
    };
    agent.update(cx, |agent, cx| {
        agent.track(&owner, Access::Interactive, cx);
        let snapshot = agent.snapshot(cx);
        assert_eq!(
            snapshot[0].state.properties["buttons"],
            json!(["Bold", "Undo"])
        );
        assert_eq!(snapshot[0].state.actions, ["press"]);
        agent
            .act(&[press("Bold")], cx)
            .expect("press Bold by its text");
        assert!(agent.act(&[press("help")], cx).is_err());
    });
    assert_eq!(presses.get(), 1);
    view.update(cx, |view, cx| {
        view.group_disabled = true;
        cx.notify();
    });
    cx.run_until_parked();
    agent.update(cx, |agent, cx| {
        assert!(agent.act(&[press("Bold")], cx).is_err())
    });
    assert_eq!(presses.get(), 1);
}

#[gpui::test]
fn toolbar_root_and_fieldset_disable_pointer_and_agent_actions(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use serde_json::json;

    struct Availability {
        controller: ToolbarController,
        root_disabled: bool,
        fieldset_disabled: bool,
        editor: Entity<crate::text::TextInput>,
        button_disabled: Rc<Cell<bool>>,
        presses: Rc<Cell<usize>>,
    }

    impl Render for Availability {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let disabled = self.root_disabled || self.fieldset_disabled;
            let presses = self.presses.clone();
            let button_disabled = self.button_disabled.clone();
            FieldSet::new().disabled(self.fieldset_disabled).child(
                Toolbar::new()
                    .id("tracked-toolbar")
                    .aria_label("Document tools")
                    .controller(self.controller.clone())
                    .disabled(self.root_disabled)
                    .child(
                        ToolbarButton::new()
                            .key("bold")
                            .child("Bold")
                            .on_press(move |_, _, _| presses.set(presses.get() + 1))
                            .render(move |mut props, state, _, _| {
                                assert_eq!(props.attrs_mut().disabled, state.disabled);
                                button_disabled.set(state.disabled);
                                props.apply(gpui::div().size(px(32.)).child("Bold"))
                            }),
                    )
                    .child(
                        ToolbarInput::new()
                            .key("size")
                            .editor(self.editor.clone())
                            .with_state(move |input, state| {
                                assert_eq!(state.disabled, disabled);
                                input
                            }),
                    ),
            )
        }
    }

    let controller = create_toolbar_controller();
    let presses = Rc::new(Cell::new(0));
    let button_disabled = Rc::new(Cell::new(false));
    let (view, visual) = cx.add_window_view(|window, cx| Availability {
        editor: cx.new(|cx| crate::text::TextInput::new("Size", window, cx)),
        controller: controller.clone(),
        root_disabled: false,
        fieldset_disabled: false,
        button_disabled: button_disabled.clone(),
        presses: presses.clone(),
    });
    crate::testing::settle(visual);
    let owner = visual.update(|window, cx| {
        cx.new(|_| ToolbarAgent::new("Document tools", controller.clone(), window))
    });
    let agent = visual.new(|_| Agent::new(16));
    agent.update(visual, |agent, cx| {
        agent.track(&owner, Access::Interactive, cx)
    });

    for (root_disabled, fieldset_disabled) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        let disabled = root_disabled || fieldset_disabled;
        view.update(visual, |view, cx| {
            view.root_disabled = root_disabled;
            view.fieldset_disabled = fieldset_disabled;
            cx.notify();
        });
        crate::testing::settle(visual);
        assert_eq!(button_disabled.get(), disabled);
        let editor = visual.update(|_, cx| view.read(cx).editor.clone());
        editor.update_in(visual, |input, window, cx| {
            use gpui::EntityInputHandler;
            let len = input.value().len();
            input.replace_text_in_range(None, "1", window, cx);
            assert_eq!(input.value().len(), len + usize::from(!disabled));
        });
        let before = presses.get();
        let bounds = controller
            .0
            .instance()
            .unwrap()
            .context()
            .parts()
            .get("button", "bold")
            .unwrap()
            .bounds()
            .unwrap();
        visual.simulate_click(bounds.center(), gpui::Modifiers::none());
        crate::testing::settle(visual);
        assert_eq!(presses.get(), before + usize::from(!disabled));

        agent.update(visual, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            assert_eq!(snapshot[0].state.properties["disabled"], disabled);
            if disabled {
                assert!(snapshot[0].state.actions.is_empty());
            } else {
                assert_eq!(snapshot[0].state.actions, ["press"]);
            }
            let result = agent.act(
                &[AgentStep {
                    r#ref: "Document tools".into(),
                    action: "press".into(),
                    args: vec![json!("Bold")],
                }],
                cx,
            );
            assert_eq!(result.is_err(), disabled);
        });
        assert_eq!(presses.get(), before + 2 * usize::from(!disabled));
    }
}

struct ToolPalette {
    controller: ToolbarController,
    checked: Rc<Cell<&'static str>>,
    disabled: bool,
}

impl Render for ToolPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui::{StatefulInteractiveElement as _, div};
        let id = cx.entity_id();
        let choices = ToolbarGroup::new().aria_label("Drawing mode").children(
            ["select", "draw", "erase"].map(|mode| {
                let checked = self.checked.clone();
                let active = checked.get() == mode;
                ToolbarButton::new()
                    .key(mode)
                    .aria_label(mode)
                    .on_press(move |_, _, cx| {
                        checked.set(mode);
                        cx.notify(id);
                    })
                    .render(move |props, _, _, _| {
                        props
                            .apply(div().child(mode))
                            .role(Role::RadioButton)
                            .aria_toggled(active.into())
                    })
            }),
        );
        Toolbar::new()
            .id("tools")
            .controller(self.controller.clone())
            .disabled(self.disabled)
            .child(ToolbarButton::new().key("undo").child("Undo"))
            .child(choices)
            .child(ToolbarButton::new().key("redo").child("Redo"))
    }
}

#[gpui::test]
fn segmented_toolbar_arrows_roam_and_activation_checks(cx: &mut TestAppContext) {
    let controller = create_toolbar_controller();
    let checked = Rc::new(Cell::new("draw"));
    let mut view = crate::testing::mount(cx, |_, _| ToolPalette {
        controller: controller.clone(),
        checked: checked.clone(),
        disabled: false,
    });
    view.keys("tab");
    assert!(view.read(|_, window, _| handle(&controller, "button", "undo").is_focused(window)));
    view.keys("right");
    assert!(view.read(|_, window, _| handle(&controller, "button", "select").is_focused(window)));
    assert_eq!(checked.get(), "draw");
    view.keys("space right right");
    assert!(view.read(|_, window, _| handle(&controller, "button", "erase").is_focused(window)));
    assert_eq!(checked.get(), "select");
    view.keys("enter right left");
    assert_eq!(checked.get(), "erase");
    assert!(view.read(|_, window, _| handle(&controller, "button", "erase").is_focused(window)));
    assert_eq!(state(&controller).stop.as_deref(), Some("erase"));
}

#[gpui::test]
fn disabled_segmented_toolbar_allows_focus_without_activation(cx: &mut TestAppContext) {
    let controller = create_toolbar_controller();
    let checked = Rc::new(Cell::new("draw"));
    let mut view = crate::testing::mount(cx, |_, _| ToolPalette {
        controller: controller.clone(),
        checked: checked.clone(),
        disabled: true,
    });
    view.keys("tab right space enter");
    assert!(view.read(|_, window, _| handle(&controller, "button", "select").is_focused(window)));
    assert_eq!(checked.get(), "draw");
    assert_eq!(state(&controller).stop.as_deref(), Some("select"));
}

#[gpui::test]
fn toolbar_disabled_fields_are_read_only_or_removed_from_focus(cx: &mut TestAppContext) {
    struct Fields {
        controller: ToolbarController,
        read_only: Entity<crate::text::TextInput>,
        unavailable: Entity<crate::text::TextInput>,
    }

    impl Render for Fields {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Toolbar::new()
                .id("fields")
                .controller(self.controller.clone())
                .child(ToolbarButton::new().key("first").child("First"))
                .child(
                    ToolbarInput::new()
                        .key("read-only")
                        .disabled(true)
                        .editor(self.read_only.clone()),
                )
                .child(
                    ToolbarInput::new()
                        .key("unavailable")
                        .disabled(true)
                        .focusable_when_disabled(false)
                        .editor(self.unavailable.clone()),
                )
                .child(ToolbarButton::new().key("last").child("Last"))
        }
    }

    let controller = create_toolbar_controller();
    let mut view = crate::testing::mount(cx, |window, cx| Fields {
        controller: controller.clone(),
        read_only: cx.new(|cx| crate::text::TextInput::new("Read only", window, cx)),
        unavailable: cx.new(|cx| crate::text::TextInput::new("Unavailable", window, cx)),
    });
    view.keys("tab right");
    assert!(view.read(|view, window, cx| view.read_only.read(cx).focus().is_focused(window)));
    view.type_text("attempted edit");
    assert!(view.read(|view, _, cx| view.read_only.read(cx).value().is_empty()));
    assert!(!view.read(|view, window, cx| view.unavailable.read(cx).focus().is_rendered(window)));
    view.keys("right");
    assert!(view.read(|_, window, _| handle(&controller, "button", "last").is_focused(window)));
}

#[gpui::test]
fn rtl_toolbar_keeps_selections_and_marked_text_and_swaps_caret_edges(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let controller = create_toolbar_controller();
    let mut view = crate::testing::mount(cx, |window, cx| {
        let mut view = Example::new(controller.clone());
        view.rtl = true;
        view.field = Some(cx.new(|cx| crate::text::TextInput::new("Search", window, cx)));
        view
    });
    let field = view.read(|view, _, _| view.field.clone().unwrap());
    view.keys("tab left left");
    view.type_text("abcde");
    let focused = |view: &mut crate::testing::Mounted<Example>| {
        view.read(|_, window, cx| field.read(cx).focus().is_focused(window))
    };
    assert!(focused(&mut view));
    view.keys("home end right");
    assert!(focused(&mut view));
    field.update_in(view.context(), |input, window, cx| {
        input.set_selected_text_range(0..3, window, cx);
    });
    view.keys("right");
    assert!(focused(&mut view));
    view.keys("home right");
    assert!(view.read(|_, window, _| handle(&controller, "link", "help").is_focused(window)));
    view.keys("left end");
    field.update_in(view.context(), |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "候", None, window, cx);
    });
    view.keys("left");
    assert!(focused(&mut view));
    field.update_in(view.context(), |input, window, cx| {
        input.unmark_text(window, cx)
    });
    view.keys("end left");
    assert!(view.read(|_, window, _| handle(&controller, "button", "undo").is_focused(window)));
}

#[gpui::test]
fn a_toolbar_input_without_a_caret_yields_arrows_to_the_group(cx: &mut TestAppContext) {
    struct Bare(ToolbarController);
    impl Render for Bare {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Toolbar::new()
                .controller(self.0.clone())
                .aria_label("Playback")
                .child(ToolbarInput::new().key("repeat").child("Repeat"))
                .child(ToolbarButton::new().key("play").child("Play"))
        }
    }
    let controller = create_toolbar_controller();
    let mut page = crate::testing::mount(cx, |_, _| Bare(controller.clone()));
    page.keys("tab");
    assert!(page.read(|_, w, _| handle(&controller, "input", "repeat").is_focused(w)));
    page.keys("right");
    assert!(page.read(|_, w, _| handle(&controller, "button", "play").is_focused(w)));
}

#[gpui::test]
fn toolbar_fields_keep_home_and_end_and_route_vertical_arrows_by_editor(cx: &mut TestAppContext) {
    use crate::input::{Textarea, TextareaController};
    let controller = create_toolbar_controller();
    let mut page = crate::testing::mount(cx, |window, cx| {
        let mut fixture = Example::new(controller.clone());
        fixture.vertical = true;
        fixture.field = Some(cx.new(|cx| crate::text::TextInput::new("Search", window, cx)));
        fixture
    });
    page.keys("tab down down");
    page.type_text("query");
    page.keys("home home");
    assert!(page.read(|fixture, window, cx| {
        let editor = fixture.field.as_ref().unwrap().read(cx);
        editor.focus().is_focused(window) && editor.caret_at_start()
    }));
    page.keys("end end");
    assert!(page.read(|fixture, window, cx| {
        let editor = fixture.field.as_ref().unwrap().read(cx);
        editor.focus().is_focused(window) && editor.caret_at_end()
    }));
    page.keys("up");
    assert!(page.read(|_, window, _| handle(&controller, "link", "help").is_focused(window)));
    page.keys("down down");
    assert!(page.read(|_, window, _| handle(&controller, "button", "undo").is_focused(window)));

    #[derive(Default)]
    struct Notes(TextareaController);
    impl Render for Notes {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Toolbar::new()
                .aria_label("Edit")
                .orientation(ToolbarOrientation::Vertical)
                .child(ToolbarButton::new().key("before").child("Before"))
                .child(
                    ToolbarInput::new().key("notes").child(
                        Textarea::new()
                            .controller(&self.0)
                            .aria_label("Notes")
                            .default_value("abc\ndef")
                            .w(px(180.))
                            .h(px(72.)),
                    ),
                )
                .child(ToolbarButton::new().key("after").child("After"))
        }
    }
    let mut notes = crate::testing::mount(cx, |_, _| Notes::default());
    let field = notes.read(|host, _, _| host.0.clone());
    notes.context().update(|window, cx| field.focus(window, cx));
    notes.settle();
    notes.keys("up home");
    notes.type_text("1");
    assert_eq!(field.get_value().as_str(), "1abc\ndef");
    notes.keys("down end");
    notes.type_text("2");
    assert_eq!(field.get_value().as_str(), "1abc\ndef2");
}
