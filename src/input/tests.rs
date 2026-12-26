use super::*;
use crate::{
    field::{Field, FieldSet},
    form::{Form, FormController},
};
use gpui::{Context, Render, TestAppContext, div, prelude::*};

#[gpui::test]
fn input_releases_the_removed_field_and_follows_the_remaining_fieldset(cx: &mut TestAppContext) {
    struct Host {
        controller: InputController,
        form: FormController,
        submitted: Rc<RefCell<Vec<Option<SharedString>>>>,
        showing: bool,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let submitted = self.submitted.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.borrow_mut().push(
                        data.get("user")
                            .and_then(crate::forms::FormValue::as_text)
                            .cloned(),
                    );
                })
                .child(FieldSet::new().disabled(self.disabled).child(
                    Field::new().name("user").children(self.showing.then(|| {
                        Input::new()
                            .controller(&self.controller)
                            .default_value("Ada")
                            .read_only(true)
                            .required(true)
                    })),
                ))
        }
    }

    let controller = create_input_controller();
    let form = FormController::new();
    let submitted = Rc::new(RefCell::new(Vec::new()));
    let (host, cx) = cx.add_window_view(|_, _| Host {
        controller: controller.clone(),
        form: form.clone(),
        submitted: submitted.clone(),
        showing: true,
        disabled: true,
    });
    crate::testing::settle(cx);
    let state = controller.0.instance().unwrap().input_state();
    assert!(state.filled && state.disabled && state.read_only && state.required);

    host.update(cx, |host, cx| {
        host.disabled = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert!(!controller.0.instance().unwrap().input_state().disabled);
    cx.update(|window, cx| form.submit(window, cx));
    assert_eq!(*submitted.borrow(), [Some("Ada".into())]);

    host.update(cx, |host, cx| {
        host.showing = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        assert!(!controller.clear(Default::default(), window, cx));
        form.submit(window, cx);
    });
    assert_eq!(*submitted.borrow(), [Some("Ada".into()), None]);
}

#[gpui::test]
fn repaint_preserves_an_unobserved_edit_and_rolls_back_a_canceled_one(cx: &mut TestAppContext) {
    struct Host(InputController);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Input::new()
                .id("repaint-input")
                .controller(&self.0)
                .on_value_change(|value, details, _, _| {
                    if value.ends_with('x') {
                        details.cancel();
                    }
                })
        }
    }

    let controller = InputController::new();
    let (_, cx) = cx.add_window_view(|_, _| Host(controller.clone()));
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        window.activate_window();
        controller.focus(window, cx);
    });
    crate::testing::settle(cx);
    for (keys, expected) in [("pear", "pear"), ("x", "pear"), ("s", "pears")] {
        cx.update(|window, cx| {
            for key in keys.chars() {
                assert!(window.dispatch_keystroke(
                    gpui::Keystroke {
                        key: key.to_string(),
                        key_char: Some(key.to_string()),
                        modifiers: Default::default(),
                    },
                    cx,
                ));
                window.refresh();
                window.draw(cx).clear(cx);
            }
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value().as_ref(), expected);
        cx.update(|_, cx| {
            assert_eq!(controller.editor().unwrap().read(cx).value(), expected);
        });
    }
}

#[gpui::test]
fn mounted_input_write_results_and_slot_states_follow_live_fieldset(cx: &mut TestAppContext) {
    use crate::field::{FieldSetDescription, FieldSetLegend};
    #[derive(Default)]
    struct Fixture {
        controller: InputController,
        disabled: bool,
        states: Rc<RefCell<[bool; 3]>>,
        input: Rc<RefCell<InputState>>,
        textarea: Rc<RefCell<InputState>>,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let root = self.states.clone();
            let legend = root.clone();
            let description = root.clone();
            let input = self.input.clone();
            let textarea = self.textarea.clone();
            div()
                .child(
                    FieldSet::new()
                        .disabled(self.disabled)
                        .with_state(move |part, state| {
                            root.borrow_mut()[0] = state.disabled;
                            part
                        })
                        .child(FieldSetLegend::new().with_state(move |part, state| {
                            legend.borrow_mut()[1] = state.disabled;
                            part.child("Account")
                        }))
                        .child(FieldSetDescription::new().with_state(move |part, state| {
                            description.borrow_mut()[2] = state.disabled;
                            part.child("Contact details")
                        }))
                        .child(
                            Input::new()
                                .controller(&self.controller)
                                .required(true)
                                .with_state(move |part, state| {
                                    *input.borrow_mut() = state.clone();
                                    part
                                }),
                        ),
                )
                .child(
                    Textarea::new()
                        .value("")
                        .read_only(true)
                        .with_state(move |part, state| {
                            *textarea.borrow_mut() = state.clone();
                            part
                        }),
                )
        }
    }
    let mut page = crate::testing::mount(cx, |_, _| Fixture::default());
    let controller = page.read(|view, _, _| {
        assert_eq!(
            *view.textarea.borrow(),
            InputState {
                read_only: true,
                ..Default::default()
            }
        );
        assert_eq!(
            *view.input.borrow(),
            InputState {
                required: true,
                ..Default::default()
            }
        );
        view.controller.clone()
    });
    page.context().update(|window, cx| {
        assert!(controller.set_value("a", Default::default(), window, cx));
        assert!(!controller.set_value("a", Default::default(), window, cx));
        assert!(controller.clear(Default::default(), window, cx));
        assert!(!controller.clear(Default::default(), window, cx));
        assert!(controller.set_value("Ada", Default::default(), window, cx));
    });
    let root = page.root().clone();
    for disabled in [true, false] {
        root.update(page.context(), |view, cx| {
            view.disabled = disabled;
            cx.notify();
        });
        page.settle();
        page.read(|view, _, _| {
            assert_eq!(*view.states.borrow(), [disabled; 3]);
            assert_eq!(
                *view.input.borrow(),
                InputState {
                    required: true,
                    disabled,
                    filled: true,
                    read_only: false
                }
            );
        });
    }
}

#[gpui::test]
fn group_clear_takes_a_tab_stop_and_returns_focus_to_the_input(cx: &mut TestAppContext) {
    struct Host(InputController);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            InputGroup::new()
                .child(Input::new().controller(&self.0).default_value("Website"))
                .child(
                    InputGroupClear::new()
                        .aria_label("Clear website")
                        .child("Clear"),
                )
        }
    }
    let controller = InputController::new();
    let (_, cx) = cx.add_window_view(|_, _| Host(controller.clone()));
    crate::testing::settle(cx);
    cx.simulate_accessibility_activation();
    let input = cx.update(|window, cx| {
        window.activate_window();
        controller.focus(window, cx);
        window.focused(cx).unwrap()
    });
    cx.update(|window, cx| {
        window.focus_next(cx);
        assert!(!input.is_focused(window));
    });
    crate::testing::settle(cx);
    cx.update(|window, _| {
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let focus = tree["gpui_focus"].as_str().unwrap();
        assert_eq!(tree["nodes"][focus]["aria"]["label"], "Clear website");
    });
    cx.simulate_keystrokes("space");
    assert_eq!(controller.get_value().as_ref(), "Website");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    crate::testing::settle(cx);
    assert!(controller.get_value().is_empty());
    cx.update(|window, _| assert!(input.is_focused(window)));
}
