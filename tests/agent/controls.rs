use super::*;

fn action(target: &str, name: &str, args: Value) -> Value {
    json!({"steps":[{"ref":target,"action":name,"args":args}]})
}

#[gpui::test]
fn vetoed_agent_clear_stops_the_batch(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{agent::AgentSwitch, kernel::ChangeSource, text::TextInput};

    let (note, cx) = cx.add_window_view(|window, cx| {
        let mut input = TextInput::new("Note", window, cx).with_default_value("Draft");
        input.on_value_change(|_, details| {
            if details.source == ChangeSource::Agent {
                details.cancel();
            }
        });
        input
    });
    let saved = cx.new(|cx| AgentSwitch::new("Saved", Default::default(), cx));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&note, Access::Interactive, cx);
        agent.track(&saved, Access::Interactive, cx);
        agent
    });
    let request = json!({"steps":[
        {"ref":"Note","action":"clear"},
        {"ref":"Saved","action":"setChecked","args":[true]}
    ]});
    agent.update(cx, |agent, cx| {
        let result = agent.call("act", &request, cx);
        assert_eq!(result["error"]["step"], 0, "{result}");
        let message = result["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("clear on Note") && message.contains("still \"Draft\""),
            "{result}"
        );
        assert_eq!(note.read(cx).value(), "Draft");
        assert!(!saved.read(cx).checked());
    });
}

#[gpui::test]
fn agent_checkbox_veto_and_explicit_submission_values(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::{AgentCheckbox, AgentSwitch, ToggleOptions},
        forms::CheckedState,
        kernel::{Cause, ChangeSource},
    };

    cx.update(|cx| {
        let terms = cx.new(|cx| {
            AgentCheckbox::new("Terms", Default::default(), cx)
                .on_checked_change(|_| Cause::current().source != Some(ChangeSource::Agent))
        });
        let banner = cx.new(|cx| {
            AgentSwitch::new(
                "Banner",
                ToggleOptions {
                    default_checked: Some(true),
                    ..Default::default()
                },
                cx,
            )
        });
        let beta = cx.new(|cx| {
            AgentCheckbox::new(
                "Beta",
                ToggleOptions {
                    value: Some("beta".into()),
                    ..Default::default()
                },
                cx,
            )
        });
        let agent = cx.new(|cx| {
            let mut agent = Agent::default();
            agent.track(&terms, Access::Interactive, cx);
            agent.track(&banner, Access::Interactive, cx);
            agent.track(&beta, Access::Interactive, cx);
            agent
        });
        agent.update(cx, |agent, cx| {
            let snapshot = agent.call("snapshot", &json!({}), cx);
            let find = |name: &str| {
                snapshot
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|entry| entry["label"] == name)
                    .unwrap()
            };
            assert_eq!(find("Terms")["checked"], false);
            assert_eq!(find("Banner")["checked"], true);
            assert!(find("Terms").get("value").is_none());
            assert!(find("Banner").get("value").is_none());
            assert_eq!(find("Beta")["checked"], false);
            assert_eq!(find("Beta")["value"], "beta");
            let result = agent.call(
                "act",
                &json!({"steps":[
                    {"ref":"Terms","action":"setChecked","args":[true]},
                    {"ref":"Beta","action":"setChecked","args":[true]}
                ]}),
                cx,
            );
            assert_eq!(result["error"]["step"], 0, "{result}");
            assert_eq!(terms.read(cx).checked(), CheckedState::Unchecked);
            assert_eq!(beta.read(cx).checked(), CheckedState::Unchecked);
        });
        assert!(terms.update(cx, |terms, cx| terms.set_checked(CheckedState::Checked, cx)));
    });
}

struct NativeAccordion {
    controller: gpui_ui_sdk::accordion::AccordionController,
    disabled_trigger: bool,
}

impl gpui::Render for NativeAccordion {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::ParentElement as _;
        use gpui_ui_sdk::{
            accordion::{Accordion, AccordionItem, AccordionTrigger},
            kernel::ChangeSource,
        };
        Accordion::new()
            .controller(self.controller.clone())
            .multiple(true)
            .on_value_change(|_, details| {
                if details.source == ChangeSource::Agent {
                    details.cancel();
                }
            })
            .child(
                AccordionItem::new().value("refunds").child(
                    AccordionTrigger::new()
                        .disabled(self.disabled_trigger)
                        .child("Refunds"),
                ),
            )
    }
}

#[gpui::test]
fn agent_accordion_reports_veto_and_accepts_already_open_section(cx: &mut TestAppContext) {
    use gpui_ui_sdk::accordion::{AccordionAgentBinding, create_accordion_controller};

    let controller = create_accordion_controller();
    let (_, cx) = cx.add_window_view(|_, _| NativeAccordion {
        controller: controller.clone(),
        disabled_trigger: false,
    });
    cx.run_until_parked();
    let binding = cx.new(|_| AccordionAgentBinding::new("Questions", controller.clone()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[0]["label"], "Questions");
        let request = action("Questions", "open", json!(["refunds"]));
        let refused = agent.call("act", &request, cx);
        assert_eq!(refused["error"]["step"], 0, "{refused}");
        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains("still []"),
            "{refused}"
        );
        assert!(controller.get_value().is_empty());
        assert!(controller.open("refunds", Default::default(), cx));
        let accepted = agent.call("act", &request, cx);
        assert_eq!(accepted["ok"], true, "{accepted}");
        assert_eq!(controller.get_value(), ["refunds"]);
    });
}

#[gpui::test]
fn agent_accordion_refuses_a_disabled_section(cx: &mut TestAppContext) {
    use gpui_ui_sdk::accordion::{AccordionAgentBinding, create_accordion_controller};

    let controller = create_accordion_controller();
    let (_, cx) = cx.add_window_view(|_, _| NativeAccordion {
        controller: controller.clone(),
        disabled_trigger: true,
    });
    cx.run_until_parked();
    let binding = cx.new(|_| AccordionAgentBinding::new("Settings", controller.clone()));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[0]["disabledItems"], json!(["refunds"]));
        let refused = agent.call("act", &action("Settings", "open", json!(["refunds"])), cx);
        assert_eq!(refused["ok"], false, "{refused}");
        assert!(controller.get_value().is_empty());
    });
}

#[gpui::test]
fn agent_cropper_edits_report_the_complete_crop_and_reject_bad_input(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{image_cropper::*, kernel::ChangeSource};
    let (cropper, cx) = cx.add_window_view(|_, cx| {
        let mut cropper = ImageCropper::new(
            "Avatar",
            ImageCropperOptions {
                on_crop_change: Some(std::rc::Rc::new(|crop, details| {
                    if details.reason == ImageCropperCropChangeReason::Imperative {
                        assert_eq!(details.source, ChangeSource::Agent);
                        if crop.flip_x {
                            details.cancel()
                        }
                    }
                })),
                ..Default::default()
            },
            cx,
        );
        cropper
            .set_image(image::DynamicImage::new_rgba8(400, 300), cx)
            .unwrap();
        cropper
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&cropper, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(
            snapshot[0]["actions"],
            json!(["setCrop", "rotate", "flip", "setZoom"])
        );
        assert_eq!(snapshot[0]["crop"]["width"], 320.);
        assert!(snapshot[0].get("zoom").is_none());
        let crop = json!({"x":10,"y":20,"width":100,"height":50});
        let mut act = |name, args| agent.call("act", &action("Avatar", name, args), cx);
        let first = act("setCrop", json!([crop]));
        assert_eq!(first["steps"][0]["changes"].as_array().unwrap().len(), 1);
        assert_eq!(first["steps"][0]["changes"][0]["key"], "crop");
        assert_eq!(act("setCrop", json!([crop]))["steps"][0]["result"], false);
        let rotated = act("rotate", json!([]));
        let value = &rotated["steps"][0]["changes"][0]["value"];
        assert_eq!(value["rotation"], 90);
        assert_eq!(value["x"], 230.);
        let flipped = act("flip", json!(["vertical"]));
        let value = &flipped["steps"][0]["changes"][0]["value"];
        assert_eq!(value["flipY"], true);
        assert_eq!(value["y"], 290.);
        assert_eq!(act("flip", json!([]))["ok"], false);
        assert_eq!(act("setCrop", json!([{"x":0}]))["ok"], false);
        assert_eq!(act("rotate", json!([0]))["ok"], false);
        assert_eq!(agent.call("snapshot", &json!({}), cx)[0]["crop"], *value);
    });
}

#[gpui::test]
fn agent_cropper_reports_an_unchanged_zoom_as_success(cx: &mut TestAppContext) {
    use gpui_ui_sdk::image_cropper::ImageCropper;

    let (cropper, cx) = cx.add_window_view(|_, cx| {
        let mut cropper = ImageCropper::new("Avatar", Default::default(), cx);
        cropper
            .set_image(image::DynamicImage::new_rgba8(450, 300), cx)
            .unwrap();
        cropper
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&cropper, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let request = action("Avatar", "setZoom", json!([1.5]));
        let changed = agent.call("act", &request, cx);
        assert_eq!(changed["ok"], true, "{changed}");
        let unchanged = agent.call("act", &request, cx);
        assert_eq!(unchanged["ok"], true, "{unchanged}");
        assert!(
            unchanged["steps"][0]["result"]
                .as_str()
                .unwrap()
                .contains("already zoom 1.5"),
            "{unchanged}"
        );
    });
}

#[gpui::test]
fn agent_rejects_a_custom_action_that_reports_no_change(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let counter = cx.new(|_| 0);
        let agent = cx.new(|cx| {
            let mut agent = Agent::default();
            agent.bind(
                &counter,
                ("counter", "Counter"),
                Access::Interactive,
                |value| State {
                    value: json!(value),
                    actions: vec!["bump"],
                    ..Default::default()
                },
                |count, _, args, cx| {
                    if args != [json!(1)] {
                        return Err("changed nothing".into());
                    }
                    *count += 1;
                    cx.notify();
                    Ok(())
                },
                cx,
            );
            agent
        });
        agent.update(cx, |agent, cx| {
            let unchanged = agent.call("act", &action("Counter", "bump", json!([99])), cx);
            assert_eq!(unchanged["ok"], false, "{unchanged}");
            assert!(
                unchanged["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("changed nothing"),
                "{unchanged}"
            );
            assert_eq!(*counter.read(cx), 0);
            let changed = agent.call("act", &action("Counter", "bump", json!([1])), cx);
            assert_eq!(changed["ok"], true, "{changed}");
            assert_eq!(*counter.read(cx), 1);
        });
    });
}

#[gpui::test]
fn agent_reports_the_max_only_number_limit(cx: &mut TestAppContext) {
    use gpui::{IntoElement, ParentElement as _, Render};
    use gpui_ui_sdk::number_input::{
        NumberInput, NumberInputControl, NumberInputOptions, create_number_input_controller,
    };

    struct Seats(gpui_ui_sdk::number_input::NumberInputController);
    impl Render for Seats {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            NumberInput::from_options(NumberInputOptions {
                controller: Some(self.0.clone()),
                default_value: Some(Some(10.)),
                max: Some(10.),
                ..Default::default()
            })
            .child(NumberInputControl::new().aria_label("Seats"))
        }
    }
    let controller = create_number_input_controller();
    let (_, cx) = cx.add_window_view(|_, _| Seats(controller.clone()));
    cx.run_until_parked();
    let binding = controller.binding().unwrap();
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let result = agent.call("act", &action("Seats", "setValue", json!([11])), cx);
        assert_eq!(result["ok"], false, "{result}");
        assert!(
            result["error"]["message"]
                .as_str()
                .unwrap()
                .contains("10 or less, not 11"),
            "{result}"
        );
        assert_eq!(binding.read(cx).value(), Some(10.));
    });
}

#[gpui::test]
fn grouped_input_agent_tracks_placeholder_and_clears_one_field_by_label(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::input::{
        Input, InputController, InputGroup, InputGroupClear, TextAgentBinding,
        create_input_controller,
    };
    struct Website(InputController, &'static str);
    impl Render for Website {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            InputGroup::new()
                .child(
                    Input::new()
                        .controller(&self.0)
                        .aria_label("Website")
                        .placeholder(self.1),
                )
                .child(
                    InputGroupClear::new()
                        .aria_label("Clear website")
                        .child("Clear"),
                )
        }
    }
    let input = create_input_controller();
    let (view, cx) = cx.add_window_view(|_, _| Website(input.clone(), "Name or email"));
    cx.run_until_parked();
    let binding = cx
        .update(|window, cx| cx.new(|_| TextAgentBinding::input("Website", input.clone(), window)));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    let snapshot = |cx: &mut gpui::VisualTestContext| {
        agent.update(cx, |agent, cx| {
            let fields = agent.call("snapshot", &json!({}), cx);
            assert_eq!(fields.as_array().unwrap().len(), 1);
            let field = &fields[0];
            assert_eq!(field["component"], "input");
            assert_eq!(field["label"], "Website");
            assert_eq!(field["actions"], json!(["setValue", "clear"]));
            field.clone()
        })
    };
    assert_eq!(snapshot(cx)["placeholder"], "Name or email");
    let act = |name, args, cx: &mut gpui::VisualTestContext| {
        agent.update(cx, |agent, cx| {
            let result = agent.call("act", &action("Website", name, args), cx);
            assert_eq!(result["ok"], true, "{result}");
        });
        cx.run_until_parked();
    };
    act("setValue", json!(["example.com"]), cx);
    let filled = snapshot(cx);
    assert_eq!(filled["value"], "example.com");
    assert!(filled.get("placeholder").is_none());
    assert!(cx.debug_bounds("input-clear").is_some());
    view.update(cx, |view, cx| {
        view.1 = "URL";
        cx.notify();
    });
    cx.run_until_parked();
    act("clear", json!([]), cx);
    assert!(input.get_value().is_empty());
    assert!(cx.debug_bounds("input-clear").is_none());
    assert_eq!(snapshot(cx)["placeholder"], "URL");
}

#[gpui::test]
fn native_text_agent_reports_fieldset_disabling_and_read_only_required(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        field::FieldSet,
        input::{
            Input, InputController, TextAgentBinding, Textarea, TextareaController,
            create_input_controller,
        },
    };
    struct Editors {
        input: InputController,
        textarea: TextareaController,
        disabled_set: bool,
    }
    impl Render for Editors {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FieldSet::new()
                .disabled(self.disabled_set)
                .child(
                    Input::new()
                        .controller(&self.input)
                        .default_value("Kept")
                        .read_only(!self.disabled_set)
                        .required(!self.disabled_set),
                )
                .child(
                    Textarea::new()
                        .controller(&self.textarea)
                        .default_value("Kept")
                        .placeholder("Body text")
                        .read_only(!self.disabled_set)
                        .required(!self.disabled_set),
                )
        }
    }
    let input = create_input_controller();
    let textarea = TextareaController::default();
    let (view, cx) = cx.add_window_view(|_, _| Editors {
        input: input.clone(),
        textarea: textarea.clone(),
        disabled_set: true,
    });
    cx.run_until_parked();
    let (single, multiline) = cx.update(|window, cx| {
        (
            cx.new(|_| TextAgentBinding::input("Title", input.clone(), window)),
            cx.new(|_| TextAgentBinding::textarea("Body", textarea.clone(), window)),
        )
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&single, Access::Interactive, cx);
        agent.track(&multiline, Access::Interactive, cx);
        agent
    });
    for disabled in [true, false] {
        view.update(cx, |view, cx| {
            view.disabled_set = disabled;
            cx.notify();
        });
        cx.run_until_parked();
        agent.update(cx, |agent, cx| {
            let state = agent.call("snapshot", &json!({}), cx);
            assert_eq!(state.as_array().unwrap().len(), 2);
            for entry in state.as_array().unwrap() {
                assert_eq!(entry["disabled"], true, "{state}");
                assert!(entry.get("placeholder").is_none(), "{state}");
                assert_eq!(entry["readOnly"], !disabled, "{state}");
                assert_eq!(entry["required"], !disabled, "{state}");
                assert_eq!(entry["actions"], json!([]), "{state}");
                let request = action(
                    entry["label"].as_str().unwrap(),
                    "setValue",
                    json!(["Changed"]),
                );
                let result = agent.call("act", &request, cx);
                assert_eq!(result["ok"], false, "{result}");
            }
        });
        assert_eq!(input.get_value().as_ref(), "Kept");
        assert_eq!(textarea.get_value().as_ref(), "Kept");
    }
    cx.update(|window, cx| assert!(textarea.clear(Default::default(), window, cx)));
    cx.run_until_parked();
    agent.update(cx, |agent, cx| {
        let state = agent.call("snapshot", &json!({}), cx);
        let body = state
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["label"] == "Body")
            .unwrap();
        assert_eq!(body["value"], "");
        assert_eq!(body["placeholder"], "Body text");
    });
}

#[gpui::test]
fn native_select_agent_reports_disabled_fieldset_inheritance(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::field::FieldSet;

    struct Visibility(SelectController);
    impl Render for Visibility {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FieldSet::new().disabled(true).child(
                Select::new()
                    .controller(&self.0)
                    .items(["Private", "Public"].map(|label| {
                        gpui_ui_sdk::lists::ListItem::new(gpui::SharedString::from(label), label)
                    }))
                    .child(SelectTrigger::new().child(SelectValue::new()))
                    .child(SelectContent::new().children(
                        ["Private", "Public"].map(|label| SelectItem::new(label).child(label)),
                    )),
            )
        }
    }
    let controller = SelectController::new();
    let (_, cx) = cx.add_window_view(|_, _| Visibility(controller.clone()));
    cx.run_until_parked();
    let binding = cx.update(|window, cx| {
        cx.new(|cx| SelectBinding::new("Visibility", &controller, window, cx))
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let state = agent.call("snapshot", &json!({}), cx);
        assert_eq!(state[0]["label"], "Visibility");
        assert_eq!(state[0]["disabled"], true);
        assert_eq!(state[0]["actions"], json!([]));
        let result = agent.call(
            "act",
            &action("Visibility", "setValue", json!(["Public"])),
            cx,
        );
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(controller.get_value(), None);
    });
}

#[gpui::test]
fn native_field_agent_exposes_visible_error_text(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        field::{
            Field, FieldAgentBinding, FieldController, FieldError, FieldLabel,
            create_field_controller,
        },
        input::Input,
    };
    struct Email(FieldController);
    impl Render for Email {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Field::new()
                .controller(self.0.clone())
                .invalid(true)
                .child(FieldLabel::new().child("Email"))
                .child(Input::new())
                .child(FieldError::new().child("This email is already taken."))
        }
    }
    let controller = create_field_controller();
    let (_, cx) = cx.add_window_view(|_, _| Email(controller.clone()));
    cx.run_until_parked();
    let binding = cx.new(|_| FieldAgentBinding::new("Email", controller));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::ReadOnly, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let state = agent.call("snapshot", &json!({}), cx);
        assert_eq!(state[0]["component"], "field");
        assert_eq!(state[0]["errors"], json!(["This email is already taken."]));
    });
}

#[gpui::test]
fn native_tree_agent_names_the_root_and_queries_hidden_items_and_paths(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        lists::TreeItemData,
        tree::{Tree, TreeAgentBinding, TreeMode, TreeOptions, create_tree_controller},
    };

    struct Trees([TreeOptions; 3]);
    impl Render for Trees {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div().children(
                self.0
                    .iter()
                    .cloned()
                    .zip(["files", "paths", "one-tree"])
                    .map(|(options, id)| Tree::with_options(options).id(id)),
            )
        }
    }
    let [files, paths, one] = std::array::from_fn(|_| create_tree_controller());
    let item = |value: &str, label: &str| TreeItemData {
        value: value.to_owned().into(),
        label: label.to_owned().into(),
        ..Default::default()
    };
    let (_, cx) = cx.add_window_view(|_, _| {
        Trees([
            TreeOptions {
                controller: Some(files.clone()),
                mode: TreeMode::Single,
                items: vec![
                    TreeItemData {
                        children: Some(vec![item("src/index.ts", "index.ts")]),
                        ..item("src", "Source")
                    },
                    item("README.md", "README.md"),
                ],
                ..Default::default()
            },
            TreeOptions {
                controller: Some(paths.clone()),
                paths: vec!["src/agent.ts".into(), "README.md".into()],
                ..Default::default()
            },
            TreeOptions {
                controller: Some(one.clone()),
                items: vec![item("src", "Source")],
                ..Default::default()
            },
        ])
    });
    cx.run_until_parked();
    let bindings = [
        ("Files", files.clone()),
        ("Paths", paths),
        ("Single tree", one),
    ]
    .map(|(label, controller)| cx.new(|_| TreeAgentBinding::new(label, controller)));
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        for binding in &bindings {
            agent.track(binding, Access::Interactive, cx);
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        let snapshot = agent.call("snapshot", &json!({}), cx);
        assert_eq!(snapshot[2]["label"], "Single tree");
        for (label, term, value, item) in [
            ("Files", "index", "src/index.ts", "index.ts"),
            ("Paths", "agent", "src/agent.ts", "agent.ts"),
        ] {
            let result = agent.call("query", &json!({"within":label,"text":term}), cx);
            assert_eq!(result[0]["label"], label, "{result}");
            assert_eq!(
                result[0]["items"],
                json!([{"value":value,"label":item}]),
                "{result}"
            );
        }
        let result = agent.call("act", &action("Files", "setValue", json!(["index.ts"])), cx);
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(
            files.get_value(),
            [gpui::SharedString::from("src/index.ts")]
        );
        let result = agent.call("act", &action("Files", "setValue", json!(["index"])), cx);
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(
            files.get_value(),
            [gpui::SharedString::from("src/index.ts")]
        );
    });
}

#[gpui::test]
fn native_navigation_menu_agent_cannot_open_a_disabled_trigger(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::navigation_menu::{
        NavigationMenu, NavigationMenuBinding, NavigationMenuController, NavigationMenuItem,
        NavigationMenuItemProps, NavigationMenuList, NavigationMenuOptions, NavigationMenuTrigger,
        NavigationMenuTriggerProps, create_navigation_menu_controller,
    };
    struct Nav(NavigationMenuController);
    impl Render for Nav {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            NavigationMenu::with_options(NavigationMenuOptions {
                controller: Some(self.0.clone()),
                ..Default::default()
            })
            .child(
                NavigationMenuList::with_props(()).child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some("billing".into()),
                    })
                    .child(
                        NavigationMenuTrigger::with_props(NavigationMenuTriggerProps {
                            disabled: true,
                            ..Default::default()
                        })
                        .child("Billing"),
                    ),
                ),
            )
        }
    }
    let controller = create_navigation_menu_controller();
    let (_, cx) = cx.add_window_view(|_, _| Nav(controller.clone()));
    cx.run_until_parked();
    let binding = cx.update(|window, cx| {
        cx.new(|_| NavigationMenuBinding::new("Settings", &controller, window))
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&binding, Access::Interactive, cx);
        agent
    });
    agent.update(cx, |agent, cx| {
        let result = agent.call(
            "act",
            &action("Settings", "setValue", json!(["billing"])),
            cx,
        );
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(controller.get_value(), None);
    });
}

#[gpui::test]
async fn agent_acknowledges_a_checkbox_removed_by_its_change_callback(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, Render, Window};
    use gpui_ui_sdk::{
        agent::{AgentCheckbox, ToggleOptions},
        forms::CheckedState,
    };
    use std::{cell::RefCell, rc::Rc};

    struct Host;
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
        }
    }

    let (_, cx) = cx.add_window_view(|_, _| Host);
    let mounted = Rc::new(RefCell::new(None));
    let remove = mounted.clone();
    let checkbox = cx.new(|cx| {
        AgentCheckbox::new(
            "Water the plants",
            ToggleOptions {
                checked: Some(CheckedState::Unchecked),
                ..Default::default()
            },
            cx,
        )
        .on_checked_change(move |_| {
            remove.borrow_mut().take();
            true
        })
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        agent.track(&checkbox, Access::Interactive, cx);
        agent
    });
    mounted.borrow_mut().replace(checkbox);
    let task = cx.update(|window, cx| {
        agent.update(cx, |agent, cx| {
            agent.call_in(
                "act",
                &action("Water the plants", "setChecked", json!([true])),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert!(mounted.borrow().is_none());
    let result = task.await;
    assert_eq!(result["ok"], true, "{result}");
    agent.read_with(cx, |agent, cx| assert!(agent.snapshot(cx).is_empty()));
}

#[gpui::test]
fn inherited_disabling_removes_toggle_group_agent_actions_and_refuses_writes(
    cx: &mut TestAppContext,
) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        field::FieldSet,
        focus::Item,
        toggle::{
            Toggle, ToggleGroup, ToggleGroupAgentBinding, ToggleGroupController,
            ToggleGroupOptions, ToggleOptions, create_toggle_group_controller,
        },
        toolbar::Toolbar,
    };
    struct Format {
        toolbar: bool,
        disabled: bool,
        controller: ToggleGroupController,
    }
    impl Render for Format {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let group = ToggleGroup::with_options(ToggleGroupOptions {
                controller: Some(self.controller.clone()),
                multiple: true,
                ..Default::default()
            })
            .aria_label("Format")
            .child(
                Toggle::with_options(ToggleOptions {
                    value: Some("bold".into()),
                    ..Default::default()
                })
                .child("Bold"),
            );
            if self.toolbar {
                Toolbar::new()
                    .disabled(self.disabled)
                    .child(group)
                    .into_any_element()
            } else {
                FieldSet::new()
                    .disabled(self.disabled)
                    .child(group)
                    .into_any_element()
            }
        }
    }
    for toolbar in [false, true] {
        let controller = create_toggle_group_controller();
        let (view, cx) = cx.add_window_view(|_, _| Format {
            toolbar,
            disabled: true,
            controller: controller.clone(),
        });
        let binding = cx.new(|_| {
            ToggleGroupAgentBinding::new(
                "Format",
                controller.clone(),
                [(
                    "bold".into(),
                    Item {
                        label: "Bold".into(),
                        disabled: false,
                    },
                )],
            )
        });
        let agent = cx.new(|cx| {
            let mut agent = Agent::default();
            agent.track(&binding, Access::Interactive, cx);
            agent
        });
        for (disabled, requested, expected) in [
            (true, json!(["bold"]), json!([])),
            (false, json!(["bold"]), json!(["bold"])),
            (true, json!([]), json!(["bold"])),
        ] {
            view.update(cx, |view, cx| {
                view.disabled = disabled;
                cx.notify();
            });
            gpui_ui_sdk::testing::settle(cx);
            agent.update(cx, |agent, cx| {
                let page = agent.snapshot(cx);
                assert_eq!(page.len(), 1);
                assert_eq!(page[0].state.properties["disabled"], disabled);
                assert_eq!(page[0].state.actions.is_empty(), disabled);
                let result = agent.act(&[step("Format", "setValue", requested)], cx);
                assert_eq!(result.is_err(), disabled, "toolbar={toolbar}: {result:?}");
                assert_eq!(json!(controller.get_value()), expected);
            });
        }
    }
}

#[gpui::test]
fn native_toggle_group_agent_checks_marks_and_disabled_members_in_sets(cx: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        focus::Item,
        toggle::{
            Toggle, ToggleGroup, ToggleGroupAgentBinding, ToggleGroupController,
            ToggleGroupOptions, ToggleOptions, create_toggle_group_controller,
        },
    };
    struct Format(ToggleGroupController);
    impl Render for Format {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            ToggleGroup::with_options(ToggleGroupOptions {
                controller: Some(self.0.clone()),
                multiple: true,
                ..Default::default()
            })
            .children(["bold", "publish", "locked"].map(|key| {
                Toggle::with_options(ToggleOptions {
                    value: Some(key.into()),
                    disabled: key == "locked",
                    ..Default::default()
                })
                .id(key)
                .child(key)
            }))
        }
    }
    let controller = create_toggle_group_controller();
    let (_, cx) = cx.add_window_view(|_, _| Format(controller.clone()));
    cx.run_until_parked();
    let binding = cx.new(|_| {
        ToggleGroupAgentBinding::new(
            "Format",
            controller.clone(),
            ["bold", "publish", "locked"].map(|key| {
                (
                    key.into(),
                    Item {
                        label: key.to_owned(),
                        disabled: false,
                    },
                )
            }),
        )
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        let ref_id = agent.track(&binding, Access::Interactive, cx);
        agent
            .confirm_item(
                &ref_id,
                json!("publish"),
                Some("Publishes the post".into()),
                cx,
            )
            .unwrap();
        agent
    });
    agent.update(cx, |agent, cx| {
        let both = step("Format", "setValue", json!(["bold", "publish"]));
        let denied = agent.act(std::slice::from_ref(&both), cx).unwrap_err();
        assert!(denied.message.contains("Needs a person"), "{denied:?}");
        let invalid = agent
            .act(&[step("Format", "setValue", json!(["locked"]))], cx)
            .unwrap_err();
        assert!(invalid.message.contains("disabled"), "{invalid:?}");
        assert!(controller.get_value().is_empty());
        agent
            .act_with(
                &[both],
                |info, _| info.confirm.as_deref() == Some("Publishes the post"),
                cx,
            )
            .unwrap();
        assert_eq!(controller.get_value(), ["bold", "publish"]);
    });
}

#[gpui::test]
fn native_popover_agent_distinguishes_close_veto_from_already_closed(cx: &mut TestAppContext) {
    use gpui::{AnyWindowHandle, Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        agent::Control,
        kernel::ChangeSource,
        popover::{
            Popover, PopoverContent, PopoverController, PopoverOptions, create_popover_controller,
        },
    };
    use std::rc::Rc;

    struct Cards([Popover; 2]);
    impl Render for Cards {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            gpui::div().children(self.0.iter().filter_map(|root| {
                PopoverContent::bind(
                    root,
                    cx.focus_handle(),
                    Default::default(),
                    window,
                    cx,
                    |_| gpui::div().child("Popover content"),
                )
            }))
        }
    }
    struct Card {
        label: &'static str,
        controller: PopoverController,
        window: AnyWindowHandle,
    }
    impl Control for Card {
        fn name(&self) -> (&str, &str) {
            ("popover", self.label)
        }

        fn inspect(&self) -> State {
            State {
                actions: vec!["close"],
                properties: [("open".into(), json!(self.controller.is_open()))].into(),
                ..Default::default()
            }
        }

        fn apply(&mut self, _: &str, _: &[Value], cx: &mut Context<Self>) -> Result<(), String> {
            if !self.controller.is_open() {
                return Ok(());
            }
            let closed = self
                .window
                .update(cx, |_, window, cx| {
                    self.controller.close(Default::default(), None, window, cx)
                })
                .map_err(|error| error.to_string())?;
            closed
                .then_some(())
                .ok_or_else(|| "Popover close was canceled".into())
        }
    }
    let controllers: [PopoverController; 2] = std::array::from_fn(|_| create_popover_controller());
    let (_, cx) = cx.add_window_view(|window, cx| {
        Cards(std::array::from_fn(|index| {
            Popover::new(
                PopoverOptions {
                    controller: Some(controllers[index].clone()),
                    default_open: index == 0,
                    on_open_change: Some(Rc::new(|_, details| {
                        if details.source == ChangeSource::Agent {
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        }))
    });
    cx.run_until_parked();
    let cards = cx.update(|window, cx| {
        ["Share", "Invite"].map(|label| {
            cx.new(|_| Card {
                label,
                controller: controllers[usize::from(label == "Invite")].clone(),
                window: window.window_handle(),
            })
        })
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default();
        for card in &cards {
            agent.track(card, Access::Interactive, cx);
        }
        agent
    });
    agent.update(cx, |agent, cx| {
        assert!(controllers[0].is_open());
        assert!(!controllers[1].is_open());
        let denied = agent.call("act", &action("Share", "close", json!([])), cx);
        assert_eq!(denied["ok"], false, "{denied}");
        assert!(
            denied["error"]["message"]
                .as_str()
                .unwrap()
                .contains("still true"),
            "{denied}"
        );
        assert!(controllers[0].is_open());
        let already_closed = agent.call("act", &action("Invite", "close", json!([])), cx);
        assert_eq!(already_closed["ok"], true, "{already_closed}");
    });
}

#[gpui::test]
async fn popup_agent_refuses_a_button_disabled_by_its_native_fieldset(cx: &mut TestAppContext) {
    use gpui::{IntoElement as _, ParentElement as _, Styled as _, Task, px};
    use gpui_ui_sdk::{
        button::Button,
        field::FieldSet,
        overlays::{OverlayHost, Placement, Popup, PopupAgentButton, PopupControl},
    };
    use std::{cell::Cell, rc::Rc};

    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    let disabled = Rc::new(Cell::new(false));
    let presses = Rc::new(Cell::new(0));
    let show_disabled = disabled.clone();
    let count = presses.clone();
    let control = cx.new(|_| {
        PopupControl::new("Tom Becker", &host, move || {
            let disabled = show_disabled.clone();
            let available = disabled.clone();
            let count = count.clone();
            let popup =
                Popup::new(
                    "Actions",
                    Placement::new(Default::default()),
                    move |_, _| {
                        let disabled = disabled.clone();
                        FieldSet::new()
                            .disabled(true)
                            .w(px(120.))
                            .h(px(80.))
                            .child(Button::new().child("Remove").with_state(
                                move |button, state| {
                                    disabled.set(state.disabled);
                                    button
                                },
                            ))
                            .into_any_element()
                    },
                )
                .agent_button(
                    PopupAgentButton::new("Remove", move |_, _, _| {
                        count.set(count.get() + 1);
                        Task::ready(Ok(()))
                    })
                    .enabled_when(move |_, _| !available.get()),
                );
            Some(popup)
        })
    });
    let agent = cx.new(|cx| {
        let mut agent = Agent::default().with_overlay_host(&host);
        agent.track(&control, Access::Interactive, cx);
        agent
    });
    let open = cx.update(|window, cx| {
        agent.update(cx, |agent, cx| {
            agent.call_in("act", &action("Tom Becker", "press", json!([])), window, cx)
        })
    });
    assert_eq!(open.await["ok"], true);
    cx.run_until_parked();
    assert!(
        disabled.get(),
        "The button should inherit the FieldSet's disabled state"
    );
    let press = cx.update(|window, cx| {
        agent.update(cx, |agent, cx| {
            agent.call_in(
                "act",
                &action("Tom Becker", "press", json!(["Remove"])),
                window,
                cx,
            )
        })
    });
    let refused = press.await;
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("disabled"),
        "{refused}"
    );
    assert_eq!(presses.get(), 0);
}

#[gpui::test]
fn private_input_agents_follow_root_and_fieldset_disabling(app: &mut TestAppContext) {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        field::FieldSet,
        input::TextAgentBinding,
        kernel::ChangeSource,
        otp_input::{OTPInputController, OtpInput, OtpInputControl},
        password_input::{
            PasswordInput, PasswordInputControl, PasswordInputController, PasswordInputToggle,
        },
    };

    #[derive(Default)]
    struct Login {
        password: PasswordInputController,
        otp: OTPInputController,
        direct: bool,
        inherited: bool,
        read_only: bool,
    }
    impl Render for Login {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FieldSet::new()
                .disabled(self.inherited)
                .child(
                    PasswordInput::new()
                        .controller(&self.password)
                        .disabled(self.direct)
                        .read_only(self.read_only)
                        .on_value_change(|_, detail, _, _| {
                            assert_eq!(detail.source, ChangeSource::Agent)
                        })
                        .child(PasswordInputControl::new())
                        .child(PasswordInputToggle::new()),
                )
                .child(
                    OtpInput::new()
                        .controller(&self.otp)
                        .disabled(self.direct)
                        .read_only(self.read_only)
                        .on_value_change(|_, detail| assert_eq!(detail.source, ChangeSource::Agent))
                        .child(OtpInputControl::new()),
                )
        }
    }
    for password in [false, true] {
        let (view, cx) = app.add_window_view(|_, _| Login::default());
        let (secret, code) = view.read_with(cx, |v, _| (v.password.clone(), v.otp.clone()));
        let binding = cx.update(|window, cx| {
            cx.new(|_| {
                if password {
                    TextAgentBinding::password_input("Credential", secret.clone(), window)
                } else {
                    TextAgentBinding::otp_input("Credential", code.clone(), window)
                }
            })
        });
        let registry = |access, cx: &mut gpui::VisualTestContext| {
            cx.new(|cx| {
                let mut agent = Agent::new(5);
                agent.track(&binding, access, cx);
                agent
            })
        };
        let agent = registry(Access::Interactive, cx);
        let text = if password {
            "sample-password"
        } else {
            "483026"
        };
        let current = || {
            if password {
                secret.get_value()
            } else {
                code.get_value()
            }
        };
        let step = |action: &str, args| AgentStep {
            r#ref: "Credential".into(),
            action: action.into(),
            args,
        };
        let write = step("setValue", vec![json!(text)]);
        for (direct, inherited, read_only) in [
            (true, false, false),
            (false, false, false),
            (false, true, false),
            (false, false, true),
            (false, false, false),
        ] {
            view.update(cx, |v, cx| {
                v.direct = direct;
                v.inherited = inherited;
                v.read_only = read_only;
                cx.notify();
            });
            gpui_ui_sdk::testing::settle(cx);
            let locked = direct || inherited || read_only;
            agent.update(cx, |a, cx| {
                let snapshot = a.snapshot(cx);
                assert_eq!(snapshot.len(), 1);
                let state = &snapshot[0].state;
                assert_eq!(state.properties["disabled"], locked);
                assert_eq!(state.properties["readOnly"], read_only);
                assert_eq!(state.actions.is_empty(), locked);
                if password {
                    let result = a.act(&[step("toggleVisible", vec![])], cx);
                    assert_eq!(result.is_err(), locked);
                    assert_eq!(secret.is_visible(), !locked);
                }
                let outcome = a.act(std::slice::from_ref(&write), cx);
                assert_eq!(outcome.is_err(), locked, "{outcome:?}");
                assert!(!format!("{outcome:?}").contains(text));
                assert_eq!(current().as_ref(), if locked { "" } else { text });
                if !locked {
                    let snapshot = a.snapshot(cx);
                    assert_eq!(snapshot[0].state.value, "[redacted]");
                    if password {
                        assert_eq!(snapshot[0].state.properties["visible"], true);
                        a.act(&[step("setVisible", vec![json!(false)])], cx)
                            .unwrap();
                    }
                    assert!(!serde_json::to_string(&snapshot).unwrap().contains(text));
                    let guess = a.act(&[step("expect", vec![json!(text)])], cx).unwrap_err();
                    assert!(guess.message.contains("private"), "{guess:?}");
                    assert!(a.act(&[step("setValue", vec![json!(1)])], cx).is_err());
                    a.act(&[step("clear", vec![])], cx).unwrap();
                    assert!(current().is_empty());
                }
                assert!(a.history().0.is_empty());
            });
        }
        for access in [
            Access::ReadOnly,
            Access::Secret,
            Access::Confirm("Approve".into()),
        ] {
            registry(access.clone(), cx).update(cx, |a, cx| {
                assert!(a.act(std::slice::from_ref(&write), cx).is_err());
                assert!(current().is_empty());
                if let Access::Confirm(prompt) = &access {
                    a.act_with(
                        std::slice::from_ref(&write),
                        |info, _| info.confirm.as_ref() == Some(prompt),
                        cx,
                    )
                    .unwrap();
                    assert_eq!(current().as_ref(), text);
                    assert_eq!(a.snapshot(cx)[0].state.value, "[redacted]");
                    assert!(a.history().0.is_empty());
                }
            });
        }
    }
}
