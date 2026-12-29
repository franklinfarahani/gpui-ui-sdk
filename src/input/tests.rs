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

    let controller = create_input_controller();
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
fn textarea_reports_live_root_props_and_clears_while_disabled(cx: &mut TestAppContext) {
    struct Message {
        controller: TextareaController,
        constrained: bool,
        state: Rc<RefCell<TextareaState>>,
    }
    impl Render for Message {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let state = self.state.clone();
            let area = Textarea::new()
                .controller(&self.controller)
                .default_value("Hello")
                .with_state(move |part, current| {
                    *state.borrow_mut() = current.clone();
                    part
                });
            if self.constrained {
                area.disabled(true).read_only(true).required(true)
            } else {
                area
            }
        }
    }

    let controller = TextareaController::default();
    let state = Rc::new(RefCell::new(TextareaState::default()));
    let mut page = crate::testing::mount(cx, |_, _| Message {
        controller: controller.clone(),
        constrained: true,
        state: state.clone(),
    });
    assert_eq!(
        *state.borrow(),
        TextareaState {
            filled: true,
            disabled: true,
            read_only: true,
            required: true,
        }
    );
    page.context().update(|window, cx| {
        assert!(controller.clear(Default::default(), window, cx));
    });
    page.root().clone().update(page.context(), |view, cx| {
        view.constrained = false;
        cx.notify();
    });
    page.settle();
    assert_eq!(*state.borrow(), TextareaState::default());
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
fn history_yields_arrows_to_read_only_email_and_open_popup_inputs(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Host {
        controller: InputController,
        kind: InputType,
        read_only: bool,
        bubbled: Vec<String>,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .on_key_down(cx.listener(|host, event: &gpui::KeyDownEvent, _, _| {
                    host.bubbled.push(event.keystroke.key.clone());
                }))
                .child(
                    Input::new()
                        .controller(&self.controller)
                        .r#type(self.kind)
                        .read_only(self.read_only)
                        .default_value("draft"),
                )
        }
    }

    for (kind, read_only, popup, key) in [
        (InputType::Text, false, false, "shift-up"),
        (InputType::Text, false, false, "alt-up"),
        (InputType::Text, true, false, "up"),
        (InputType::Search, false, true, "up"),
        (InputType::Email, false, false, "up"),
    ] {
        let mut page = crate::testing::mount(cx, |_, _| Host {
            kind,
            read_only,
            ..Default::default()
        });
        let controller = page.read(|host, _, _| host.controller.clone());
        let editor = controller.editor().unwrap();
        editor.update(page.context(), |editor, _| {
            editor.set_history(["one", "two"]);
            editor.set_popup_expanded(popup);
        });
        page.context()
            .update(|window, cx| controller.focus(window, cx));
        page.keys(key);
        assert_eq!(
            controller.get_value().as_ref(),
            "draft",
            "{kind:?} {key} popup={popup}"
        );
        page.read(|host, _, _| assert_eq!(host.bubbled, ["up"]));

        let root = page.root().clone();
        root.update(page.context(), |host, cx| {
            host.read_only = false;
            host.kind = InputType::Url;
            cx.notify();
        });
        editor.update(page.context(), |editor, _| editor.set_popup_expanded(false));
        page.settle();
        assert_eq!(controller.editor(), Some(editor.clone()));
        page.keys("up");
        assert_eq!(controller.get_value().as_ref(), "two");
        editor.update(page.context(), |editor, _| editor.set_popup_expanded(true));
        page.keys("down");
        assert_eq!(controller.get_value().as_ref(), "two");
        page.read(|host, _, _| assert_eq!(host.bubbled, ["up", "down"]));
        editor.update(page.context(), |editor, _| editor.set_popup_expanded(false));
        page.keys("down");
        assert_eq!(controller.get_value().as_ref(), "draft");
    }
}

#[gpui::test]
fn input_controller_clear_and_veto_preserve_the_published_value(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Writer {
        input: InputController,
        requests: Rc<RefCell<Vec<SharedString>>>,
        owner: Option<&'static str>,
        veto_clear: bool,
    }
    impl Render for Writer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let requests = self.requests.clone();
            let veto_clear = self.veto_clear;
            Input::new()
                .controller(&self.input)
                .map(|input| match self.owner {
                    Some(value) => input.value(value),
                    None => input.default_value("Ada"),
                })
                .on_value_change(move |value, details, _, _| {
                    assert_eq!(details.reason, InputValueChangeReason::Imperative);
                    requests.borrow_mut().push(value.clone());
                    if value == "nope" || (value.is_empty() && veto_clear) {
                        details.cancel();
                    }
                })
        }
    }
    let mut page = crate::testing::mount(cx, |_, _| Writer::default());
    let controller = page.read(|view, _, _| view.input.clone());
    page.context().update(|window, cx| {
        assert_eq!(controller.get_value().as_ref(), "Ada");
        assert!(controller.set_value("Grace", Default::default(), window, cx));
        assert!(!controller.set_value("nope", Default::default(), window, cx));
        assert_eq!(controller.get_value().as_ref(), "Grace");
        assert!(controller.clear(Default::default(), window, cx));
        assert!(controller.get_value().is_empty());
    });
    page.settle();
    page.read(|view, _, _| {
        assert!(!controller.0.instance().unwrap().input_state().filled);
        assert_eq!(&*view.requests.borrow(), &["Grace", "nope", ""]);
    });

    let root = page.root().clone();
    root.update(page.context(), |view, cx| {
        view.veto_clear = true;
        view.requests.borrow_mut().clear();
        cx.notify();
    });
    page.settle();
    page.context().update(|window, cx| {
        assert!(controller.set_value("Ada", Default::default(), window, cx));
        assert!(!controller.clear(Default::default(), window, cx));
        assert_eq!(controller.get_value().as_ref(), "Ada");
    });

    let mut controlled = crate::testing::mount(cx, |_, _| Writer {
        owner: Some("Ada"),
        ..Default::default()
    });
    let controller = controlled.read(|view, _, _| view.input.clone());
    controlled.context().update(|window, cx| {
        assert!(controller.set_value("Grace", Default::default(), window, cx));
        assert_eq!(controller.get_value().as_ref(), "Ada");
    });
    let root = controlled.root().clone();
    root.update(controlled.context(), |view, cx| {
        view.owner = Some("");
        cx.notify();
    });
    controlled.settle();
    controlled.read(|view, _, _| {
        assert_eq!(&*view.requests.borrow(), &["Grace"]);
        assert!(controller.get_value().is_empty());
        assert!(!controller.0.instance().unwrap().input_state().filled);
    });
}

#[gpui::test]
fn input_group_clear_tracks_live_editability_and_reports_escape(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Group {
        input: InputController,
        disabled: bool,
        read_only: bool,
        requests: Rc<RefCell<Vec<InputValueChangeReason>>>,
    }
    impl Render for Group {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let requests = self.requests.clone();
            InputGroup::new()
                .child(Input::new()
                    .controller(&self.input)
                    .aria_label("Search")
                    .disabled(self.disabled)
                    .read_only(self.read_only)
                    .on_value_change(move |value, details, _, _| {
                        if details.reason == InputValueChangeReason::ClearPress {
                            assert!(value.is_empty());
                            assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                            assert!(matches!(&details.event, Some(InputEvent::Key(event)) if event.keystroke.key == "escape"));
                        }
                        requests.borrow_mut().push(details.reason);
                    }))
                .child(InputGroupClear::new().aria_label("Clear search").child("Clear"))
        }
    }
    let mut page = crate::testing::mount(cx, |_, _| Group::default());
    let controller = page.read(|view, _, _| view.input.clone());
    assert!(page.part("input-group").is_some());
    assert!(page.part("input-clear").is_none());
    page.context().update(|window, cx| {
        assert!(controller.set_value("Ada", Default::default(), window, cx));
    });
    page.settle();
    assert!(page.part("input-clear").is_some());
    let tree = page.accessibility_tree().unwrap();
    let clear = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["label"] == "Clear search")
        .unwrap();
    assert_eq!(clear["aria"]["role"], "Button", "{clear}");
    let root = page.root().clone();
    for (disabled, read_only) in [(true, false), (false, true), (false, false)] {
        root.update(page.context(), |group, cx| {
            group.disabled = disabled;
            group.read_only = read_only;
            cx.notify();
        });
        page.settle();
        assert_eq!(page.part("input-clear").is_some(), !disabled && !read_only);
        assert_eq!(controller.get_value().as_ref(), "Ada");
    }
    page.context()
        .update(|window, cx| controller.focus(window, cx));
    page.keys("escape");
    assert!(controller.get_value().is_empty());
    assert!(page.part("input-clear").is_none());
    page.read(|group, window, cx| {
        assert!(
            controller
                .editor()
                .unwrap()
                .read(cx)
                .focus()
                .is_focused(window)
        );
        assert_eq!(
            *group.requests.borrow(),
            [
                InputValueChangeReason::Imperative,
                InputValueChangeReason::ClearPress
            ]
        );
    });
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
    let controller = create_input_controller();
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

#[gpui::test]
fn field_surroundings_focus_on_text_but_not_a_button_removed_by_its_press(cx: &mut TestAppContext) {
    use crate::password_input::{PasswordInput, PasswordInputControl, PasswordInputController};
    use gpui::px;

    #[derive(Default)]
    struct Host {
        password: bool,
        removed: bool,
        input: InputController,
        secret: PasswordInputController,
        notes: TextareaController,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let root = cx.entity();
            let remove = (!self.removed).then(|| {
                div().child(
                    crate::button::Button::new()
                        .w(px(96.))
                        .h(px(28.))
                        .child(
                            div()
                                .id("remove-text")
                                .debug_selector(|| "remove-text".into())
                                .size_full()
                                .child("Remove"),
                        )
                        .on_click(move |_, _, cx| {
                            root.update(cx, |host, cx| {
                                host.removed = true;
                                cx.notify();
                            })
                        }),
                )
            });
            let caption = div()
                .id("caption")
                .debug_selector(|| "caption".into())
                .w(px(96.))
                .h(px(28.))
                .child("Account");
            let notes = Textarea::new()
                .controller(&self.notes)
                .aria_label("Notes")
                .w(px(160.))
                .h(px(52.));
            if self.password {
                PasswordInput::new()
                    .controller(&self.secret)
                    .flex()
                    .flex_col()
                    .children(remove)
                    .child(caption)
                    .child(PasswordInputControl::new().aria_label("Password"))
                    .child(notes)
                    .into_any_element()
            } else {
                InputGroup::new()
                    .flex()
                    .flex_col()
                    .children(remove)
                    .child(caption)
                    .child(Input::new().controller(&self.input).aria_label("Email"))
                    .child(notes)
                    .into_any_element()
            }
        }
    }

    for (password, touch) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut view = crate::testing::mount(cx, |_, _| Host {
            password,
            ..Default::default()
        });
        let value = |host: &Host| {
            if password {
                host.secret.get_value()
            } else {
                host.input.get_value()
            }
        };
        let press = |view: &mut crate::testing::Mounted<Host>, target| {
            let at = view.part(target).unwrap();
            if touch {
                crate::testing::tap(view.context(), at);
                view.settle();
            } else {
                view.click(at, Default::default());
            }
        };
        press(&mut view, "remove-text");
        assert!(view.part("remove-text").is_none());
        view.context().simulate_input("outside");
        view.settle();
        assert_eq!(
            view.read(|host, _, _| value(host)).as_str(),
            "",
            "password={password}"
        );
        press(&mut view, "caption");
        view.context().simulate_input("inside");
        view.settle();
        assert_eq!(
            view.read(|host, _, _| value(host)).as_str(),
            "inside",
            "password={password}"
        );
        let notes = view.part("textarea").unwrap();
        view.click(notes, Default::default());
        view.type_text("memo");
        assert_eq!(
            view.read(|host, _, _| host.notes.get_value()).as_str(),
            "memo"
        );
        assert_eq!(view.read(|host, _, _| value(host)).as_str(), "inside");
    }
}

#[gpui::test]
fn a_tap_on_clear_empties_the_group_and_returns_focus(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Host(InputController);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            InputGroup::new()
                .flex()
                .flex_col()
                .child(Input::new().controller(&self.0).default_value("fruit"))
                .child(InputGroupClear::new().aria_label("Clear").child("Clear"))
        }
    }

    let mut view = crate::testing::mount(cx, |_, _| Host::default());
    let at = view.part("input-clear").unwrap();
    crate::testing::tap(view.context(), at);
    view.settle();
    assert!(view.read(|host, _, _| host.0.get_value()).is_empty());
    view.type_text("herbs");
    assert_eq!(view.read(|host, _, _| host.0.get_value()).as_str(), "herbs");
}

#[gpui::test]
fn tapping_the_password_toggle_reveals_and_keeps_the_field_editable(cx: &mut TestAppContext) {
    use crate::password_input::{
        PasswordInput, PasswordInputControl, PasswordInputController, PasswordInputToggle,
    };
    #[derive(Default)]
    struct Host(PasswordInputController);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            PasswordInput::new()
                .controller(&self.0)
                .flex()
                .flex_col()
                .child(PasswordInputControl::new().aria_label("Password"))
                .child(
                    PasswordInputToggle::new()
                        .aria_label("Reveal password")
                        .child("Reveal"),
                )
        }
    }

    let mut view = crate::testing::mount(cx, |_, _| Host::default());
    for visible in [true, false] {
        let at = view.part("password-input-toggle").unwrap();
        crate::testing::tap(view.context(), at);
        view.settle();
        assert_eq!(view.read(|host, _, _| host.0.is_visible()), visible);
        let tree = view.accessibility_tree().unwrap();
        let focus = tree["gpui_focus"].as_str().unwrap();
        assert_eq!(tree["nodes"][focus]["aria"]["label"], "Password", "{tree}");
        view.type_text("x");
        view.settle();
        assert_eq!(
            view.read(|host, _, _| host.0.get_value()).as_str(),
            if visible { "x" } else { "xx" }
        );
    }
}

#[gpui::test]
fn standalone_input_reports_one_page_edit_after_composition(app: &mut TestAppContext) {
    use crate::{
        agent::Access,
        page::{create_agent, create_history},
    };
    use gpui::EntityInputHandler;
    struct Host(InputController);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Input::new().controller(&self.0)
        }
    }
    let controller = create_input_controller();
    let (_root, cx) = app.add_window_view(|_, _| Host(controller.clone()));
    crate::testing::settle(cx);
    let editor = controller.0.instance().unwrap().text().unwrap();
    let (history, _binding) = cx.update(|window, cx| {
        let page = create_agent(Default::default(), cx);
        let binding = cx.new(|_| TextAgentBinding::input("Status", controller.clone(), window));
        page.entity()
            .update(cx, |a, cx| a.track(&binding, Access::Interactive, cx));
        (create_history(&page, Default::default(), cx), binding)
    });
    for value in ["未", "日"] {
        editor.update_in(cx, |e, w, cx| {
            e.replace_and_mark_text_in_range(None, value, None, w, cx)
        });
        cx.run_until_parked();
        assert!(controller.get_value().is_empty());
        history.read_with(cx, |h, _| assert!(h.entries().is_empty()));
    }
    editor.update_in(cx, |e, w, cx| e.unmark_text(w, cx));
    cx.run_until_parked();
    assert_eq!(controller.get_value().as_ref(), "日");
    history.read_with(cx, |h, _| {
        assert_eq!(h.entries().len(), 1);
        assert_eq!(h.entries()[0].value, "日");
        assert_eq!(h.entries()[0].previous, "");
    });
}
