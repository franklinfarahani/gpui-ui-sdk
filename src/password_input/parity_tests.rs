use super::*;
use crate::form::{Form, FormController};
use crate::input::Input;
use crate::{
    agent::{Agent, Observation, observe},
    page::AgentStep,
};
use gpui::{
    Context, KeyDownEvent, Keystroke, ParentElement, Render, Styled, TestAppContext,
    WindowVisibility, div, px,
};
use std::cell::Cell;

#[derive(Default)]
struct VisibilityFixture {
    controller: PasswordInputController,
    default_visible: bool,
    visible: Option<bool>,
    veto_visibility: bool,
    visibility_requests: Rc<RefCell<Vec<(bool, VisibleReason)>>>,
    value_requests: Rc<RefCell<Vec<(SharedString, InputValueChangeReason)>>>,
    filled: Rc<Cell<bool>>,
    shown: Rc<Cell<bool>>,
}

impl Render for VisibilityFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let visibility_requests = self.visibility_requests.clone();
        let value_requests = self.value_requests.clone();
        let filled = self.filled.clone();
        let shown = self.shown.clone();
        let veto = self.veto_visibility;
        PasswordInput::new()
            .with_options(PasswordInputOptions {
                controller: Some(self.controller.clone()),
                default_visible: self.default_visible,
                visible: self.visible,
                default_value: Some("example-password".into()),
                ..Default::default()
            })
            .on_visible_change(move |visible, details, _, _| {
                visibility_requests
                    .borrow_mut()
                    .push((*visible, details.reason));
                if veto {
                    details.cancel();
                }
            })
            .on_value_change(move |value, details, _, _| {
                value_requests
                    .borrow_mut()
                    .push((value.clone(), details.reason));
            })
            .with_state(move |part, state| {
                filled.set(state.filled);
                shown.set(state.visible);
                part
            })
            .child(PasswordInputControl::new().w(px(120.)).h(px(28.)))
            .child(
                PasswordInputToggle::new()
                    .aria_label("Show password")
                    .size(px(24.)),
            )
    }
}

fn assert_visibility(page: &mut crate::testing::Mounted<VisibilityFixture>, visible: bool) {
    assert_eq!(page.read(|fixture, _, _| fixture.shown.get()), visible);
    let tree = page
        .accessibility_tree()
        .expect("the password has an accessibility tree");
    let toggle = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["label"] == "Show password")
        .expect("the native password visibility toggle is mounted");
    assert_eq!(toggle["aria"]["role"], "Button");
    assert_eq!(
        toggle["aria"]["toggled"],
        if visible { "True" } else { "False" }
    );
    let role = if visible {
        "TextInput"
    } else {
        "PasswordInput"
    };
    assert!(
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| node["aria"]["role"] == role)
    );
}

#[gpui::test]
fn password_default_visible_sets_the_initial_native_toggle_state(cx: &mut TestAppContext) {
    let mut page = crate::testing::mount(cx, |_, _| VisibilityFixture {
        default_visible: true,
        ..Default::default()
    });
    let (controller, requests) =
        page.read(|view, _, _| (view.controller.clone(), view.visibility_requests.clone()));
    assert!(controller.is_visible());
    assert_visibility(&mut page, true);
    assert!(requests.borrow().is_empty());
}

#[gpui::test]
fn password_controller_reports_visibility_reasons_and_accepts_clear(cx: &mut TestAppContext) {
    let mut page = crate::testing::mount(cx, |_, _| VisibilityFixture::default());
    let (controller, visibility, values, filled) = page.read(|view, _, _| {
        (
            view.controller.clone(),
            view.visibility_requests.clone(),
            view.value_requests.clone(),
            view.filled.clone(),
        )
    });
    assert!(!controller.is_visible());
    assert_visibility(&mut page, false);
    assert_eq!(controller.get_value().as_ref(), "example-password");
    assert!(filled.get());
    page.context().update(|window, cx| {
        assert!(controller.toggle_visible(Default::default(), window, cx));
        assert!(controller.is_visible());
        assert!(controller.set_visible(
            false,
            ChangeOptions {
                reason: Some(VisibleReason::TogglePress),
                event: None,
            },
            window,
            cx,
        ));
        assert!(!controller.is_visible());
        assert!(controller.clear(Default::default(), window, cx));
        assert!(controller.get_value().is_empty());
    });
    page.settle();
    assert!(!filled.get());
    assert_eq!(
        visibility.borrow().as_slice(),
        &[
            (true, VisibleReason::Imperative),
            (false, VisibleReason::TogglePress)
        ]
    );
    assert_eq!(
        values.borrow().as_slice(),
        &[(SharedString::default(), InputValueChangeReason::Imperative)]
    );
}

#[gpui::test]
fn password_visibility_veto_keeps_the_native_toggle_unpressed(cx: &mut TestAppContext) {
    let mut page = crate::testing::mount(cx, |_, _| VisibilityFixture {
        veto_visibility: true,
        ..Default::default()
    });
    let (controller, requests) =
        page.read(|view, _, _| (view.controller.clone(), view.visibility_requests.clone()));
    page.context().update(|window, cx| {
        assert!(!controller.toggle_visible(Default::default(), window, cx));
    });
    assert!(!controller.is_visible());
    assert_visibility(&mut page, false);
    assert_eq!(
        requests.borrow().as_slice(),
        &[(true, VisibleReason::Imperative)]
    );
}

#[gpui::test]
fn password_controlled_visibility_waits_for_the_retained_owner(cx: &mut TestAppContext) {
    let mut page = crate::testing::mount(cx, |_, _| VisibilityFixture {
        visible: Some(false),
        ..Default::default()
    });
    let (controller, requests) =
        page.read(|view, _, _| (view.controller.clone(), view.visibility_requests.clone()));
    page.context().update(|window, cx| {
        assert!(controller.set_value("retained-edit", Default::default(), window, cx));
        assert!(controller.toggle_visible(Default::default(), window, cx));
    });
    assert!(!controller.is_visible());
    assert_visibility(&mut page, false);
    page.root().clone().update(page.context(), |view, cx| {
        view.visible = Some(true);
        cx.notify();
    });
    page.settle();
    assert!(controller.is_visible());
    assert_visibility(&mut page, true);
    assert_eq!(controller.get_value().as_ref(), "retained-edit");
    assert_eq!(
        requests.borrow().as_slice(),
        &[(true, VisibleReason::Imperative)]
    );
}

#[gpui::test]
fn password_clear_preserves_the_initiating_key_and_respects_veto(cx: &mut TestAppContext) {
    let controller = create_password_input_controller();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let cancel = Rc::new(Cell::new(true));
    let owner = controller.clone();
    let calls = heard.clone();
    let veto = cancel.clone();
    struct Host(
        PasswordInputController,
        Rc<RefCell<Vec<KeyDownEvent>>>,
        Rc<Cell<bool>>,
    );

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let heard = self.1.clone();
            let cancel = self.2.clone();
            PasswordInput::new()
                .controller(&self.0)
                .default_value("placeholder-secret")
                .on_value_change(move |next, details, _, _| {
                    assert!(next.is_empty());
                    assert_eq!(details.reason, InputValueChangeReason::ClearPress);
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    let Some(InputEvent::Key(event)) = &details.event else {
                        panic!("clear lost its original keyboard event");
                    };
                    heard.borrow_mut().push(event.clone());
                    if cancel.get() {
                        details.cancel();
                    }
                })
                .child(PasswordInputControl::new())
        }
    }

    let mut page = crate::testing::mount(cx, |_, _| Host(owner, calls, veto));
    let key = KeyDownEvent {
        keystroke: Keystroke::parse("shift-backspace").unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    let clear = |window: &mut Window, cx: &mut App| {
        controller.clear(
            InputChangeOptions {
                reason: Some(InputValueChangeReason::ClearPress),
                event: Some(InputEvent::Key(key.clone())),
            },
            window,
            cx,
        )
    };
    assert!(!page.context().update(clear));
    assert!(!controller.get_value().is_empty());
    cancel.set(false);
    assert!(page.context().update(clear));
    assert!(controller.get_value().is_empty());
    assert!(!page.context().update(clear));
    assert_eq!(heard.borrow().as_slice(), &[key.clone(), key]);
}

#[derive(Default)]
struct PasswordForm {
    controller: PasswordInputController,
    submit: FormController,
    sibling: bool,
    visible: Option<bool>,
    seen: Rc<RefCell<Vec<VisibleReason>>>,
    submitted: Rc<Cell<usize>>,
}

impl Render for PasswordForm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let submitted = self.submitted.clone();
        let seen = self.seen.clone();
        Form::new()
            .controller(&self.submit)
            .on_submit(move |data, _, _| {
                assert!(
                    data.get("passcode")
                        .and_then(crate::forms::FormValue::as_text)
                        .is_some()
                );
                submitted.set(submitted.get() + 1);
            })
            .child(
                PasswordInput::new()
                    .with_options(PasswordInputOptions {
                        controller: Some(self.controller.clone()),
                        default_value: Some("placeholder-secret".into()),
                        default_visible: true,
                        visible: self.visible,
                        name: Some("passcode".into()),
                        ..Default::default()
                    })
                    .on_visible_change(move |visible, details, _, _| {
                        if !visible {
                            seen.borrow_mut().push(details.reason);
                        }
                    })
                    .child(PasswordInputControl::new().w(px(120.)).h(px(28.))),
            )
            .children(self.sibling.then(|| Input::new().name("other")))
    }
}

#[gpui::test]
fn password_reset_masks_uncontrolled_visibility_and_proposes_hiding_when_controlled(
    cx: &mut TestAppContext,
) {
    for (visible, initially_shown, remains_shown) in [
        (None, true, false),
        (Some(false), false, false),
        (Some(true), true, true),
    ] {
        let mut page = crate::testing::mount(cx, |_, _| PasswordForm {
            visible,
            ..Default::default()
        });
        let (controller, form, seen) = page.read(|view, _, _| {
            (
                view.controller.clone(),
                view.submit.clone(),
                view.seen.clone(),
            )
        });
        assert_eq!(controller.is_visible(), initially_shown);
        page.context().update(|window, cx| {
            assert!(controller.set_value("edited", Default::default(), window, cx));
            form.reset(window, cx);
        });
        page.settle();
        let expected = if initially_shown {
            &[VisibleReason::Reset][..]
        } else {
            &[]
        };
        assert_eq!(seen.borrow().as_slice(), expected);
        assert_eq!(controller.is_visible(), remains_shown);
        assert_eq!(controller.get_value().as_ref(), "placeholder-secret");
    }
}

#[gpui::test]
fn native_password_enter_respects_implicit_submit_and_masks_on_submit_reset_and_hide(
    cx: &mut TestAppContext,
) {
    let mut page = crate::testing::mount(cx, |_, _| PasswordForm {
        sibling: true,
        ..Default::default()
    });
    let (controller, form, reasons, submitted) = page.read(|view, _, _| {
        (
            view.controller.clone(),
            view.submit.clone(),
            view.seen.clone(),
            view.submitted.clone(),
        )
    });
    let root = page.root().clone();
    page.context()
        .update(|window, cx| controller.focus(window, cx));
    page.keys("enter");
    assert_eq!(submitted.get(), 0);
    assert!(controller.is_visible());

    root.update(page.context(), |view, cx| {
        view.sibling = false;
        cx.notify();
    });
    page.settle();
    page.keys("enter");
    assert_eq!(submitted.get(), 1);
    assert!(!controller.is_visible());

    page.context().update(|window, cx| {
        assert!(controller.set_visible(true, Default::default(), window, cx));
        form.reset(window, cx);
    });
    assert!(!controller.is_visible());

    page.context().update(|window, cx| {
        assert!(controller.set_visible(true, Default::default(), window, cx));
    });
    page.context()
        .simulate_visibility_change(WindowVisibility::Hidden);
    page.settle();
    assert!(!controller.is_visible());
    assert_eq!(
        *reasons.borrow(),
        [
            VisibleReason::FormSubmit,
            VisibleReason::Reset,
            VisibleReason::PageHide
        ]
    );
}

#[gpui::test]
fn tracked_password_rejects_agent_writes_and_revocation_stops_redacted_notifications(
    cx: &mut TestAppContext,
) {
    struct Password(PasswordInputController);

    impl Render for Password {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(
                PasswordInput::new()
                    .controller(&self.0)
                    .child(PasswordInputControl::new().w(px(120.)).h(px(28.))),
            )
        }
    }

    let controller = create_password_input_controller();
    let mut page = crate::testing::mount(cx, |_, _| Password(controller.clone()));
    let editor = controller
        .0
        .instance()
        .unwrap()
        .editor
        .borrow()
        .clone()
        .unwrap();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (agent, id, _subscription) = page.context().update(|window, cx| {
        let agent = cx.new(|_| Agent::new(4));
        let id = agent.update(cx, |agent, cx| {
            agent.track_password(&editor, "Passcode", cx)
        });
        let changes = changes.clone();
        let subscription = observe(
            &agent,
            Observation::Committed,
            move |change, _| {
                changes.borrow_mut().push(change.clone());
            },
            cx,
        );
        controller.focus(window, cx);
        (agent, id, subscription)
    });
    page.context().simulate_input("example");
    page.settle();
    {
        let changes = changes.borrow();
        assert_eq!(changes.len(), "example".len());
        for change in changes.iter() {
            assert_eq!(change.previous, "[redacted]");
            assert_eq!(change.value, "[redacted]");
        }
    }
    let attempts = Cell::new(0);
    agent.update(page.context(), |agent, cx| {
        let step = AgentStep {
            r#ref: id.clone(),
            action: "setValue".into(),
            args: vec![serde_json::json!("replacement")],
        };
        assert!(
            agent
                .act_with(
                    &[step],
                    |_, _| {
                        attempts.set(attempts.get() + 1);
                        true
                    },
                    cx
                )
                .is_err()
        );
        assert_eq!(agent.snapshot(cx)[0].state.value, "[redacted]");
        assert!(agent.history().0.is_empty());
        agent.remove(&id, cx);
        assert!(agent.snapshot(cx).is_empty());
    });
    assert_eq!(attempts.get(), 0);
    page.context().simulate_input("x");
    page.settle();
    assert_eq!(changes.borrow().len(), "example".len());
    agent.update(page.context(), |agent, _| {
        assert!(agent.history().0.is_empty())
    });
}
