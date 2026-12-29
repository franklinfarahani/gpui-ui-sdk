use crate::{
    field::{Field, FieldLabel},
    form::{Form, FormController, FormData},
    forms::FormValue,
    input::{
        Input, InputController, Textarea, TextareaController, TextareaShortcut,
        TextareaSubmitDetails,
    },
};
use gpui::{
    Context, EntityInputHandler, IntoElement, ParentElement, Render, TestAppContext, Window,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct SubmitForm {
    title: InputController,
    body: TextareaController,
    shortcut: Option<TextareaShortcut>,
    override_submit: bool,
    submitted: Rc<RefCell<Vec<FormData>>>,
    callbacks: Rc<RefCell<Vec<(String, TextareaSubmitDetails)>>>,
}

impl Render for SubmitForm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut body = Textarea::new().controller(&self.body);
        if let Some(shortcut) = self.shortcut {
            body = body.submit_shortcut(shortcut);
        }
        if self.override_submit {
            let callbacks = self.callbacks.clone();
            body = body.on_submit(move |value, details, _, _| {
                callbacks
                    .borrow_mut()
                    .push((value.to_owned(), details.clone()));
            });
        }

        let submitted = self.submitted.clone();
        Form::new()
            .on_submit(move |data, _, _| submitted.borrow_mut().push(data.clone()))
            .child(
                Field::new()
                    .name("title")
                    .child(FieldLabel::new().child("Title"))
                    .child(Input::new().required(true).controller(&self.title)),
            )
            .child(
                Field::new()
                    .name("body")
                    .child(FieldLabel::new().child("Body"))
                    .child(body),
            )
    }
}

#[gpui::test]
fn fieldsubmit_routes_enter_and_mod_enter_through_form_validation(cx: &mut TestAppContext) {
    let mut page = crate::testing::mount(cx, |_, _| SubmitForm::default());
    let (title, body, submitted, callbacks) = page.read(|view, _, _| {
        (
            view.title.clone(),
            view.body.clone(),
            view.submitted.clone(),
            view.callbacks.clone(),
        )
    });
    page.context().update(|window, cx| {
        crate::platform::set_platform(cx, crate::platform::ShortcutPlatform::Other);
        body.focus(window, cx);
    });
    // Without a shortcut or with plain Enter configured, Ctrl+Enter
    // must not start validation and move focus to the empty title.
    let check_modified_enter = |page: &mut crate::testing::Mounted<SubmitForm>| {
        let before = body.get_value();
        page.keys("ctrl-enter");
        assert!(submitted.borrow().is_empty());
        page.context().update(|window, cx| {
            assert!(!title.is_focused(window, cx));
            body.set_value(before, Default::default(), window, cx);
        });
        page.settle();
    };
    check_modified_enter(&mut page);
    page.context().simulate_input("draft");
    page.keys("enter");
    assert_eq!(body.get_value().as_ref(), "draft\n");
    assert!(submitted.borrow().is_empty());

    let root = page.root().clone();
    root.update(page.context(), |view, cx| {
        view.shortcut = Some(TextareaShortcut::Enter);
        cx.notify();
    });
    page.settle();
    check_modified_enter(&mut page);
    page.keys("shift-enter");
    assert_eq!(body.get_value().as_ref(), "draft\n\n");
    assert!(submitted.borrow().is_empty());

    page.keys("enter");
    assert_eq!(body.get_value().as_ref(), "draft\n\n");
    assert!(submitted.borrow().is_empty());
    page.context()
        .update(|window, cx| assert!(title.is_focused(window, cx)));

    let editor = title.editor().expect("the title editor is mounted");
    editor.update_in(page.context(), |editor, window, cx| {
        editor.replace_and_mark_text_in_range(None, "T", None, window, cx);
    });
    page.keys("enter");
    assert!(submitted.borrow().is_empty());
    editor.update_in(page.context(), |editor, window, cx| {
        editor.replace_text_in_range(None, "Title", window, cx);
    });
    page.keys("shift-enter");
    assert!(submitted.borrow().is_empty());
    page.keys("enter");

    let assert_submission = |index, body: &str| {
        let forms = submitted.borrow();
        let data: &FormData = &forms[index];
        let entries: Vec<_> = data
            .iter()
            .map(|(name, value)| (name.as_ref(), value.clone()))
            .collect();
        assert_eq!(
            entries,
            [
                ("title", FormValue::Text("Title".into())),
                ("body", FormValue::Text(body.into())),
            ]
        );
    };
    assert_eq!(submitted.borrow().len(), 1);
    assert_submission(0, "draft\n\n");

    root.update(page.context(), |view, cx| {
        view.shortcut = Some(TextareaShortcut::ModEnter);
        cx.notify();
    });
    page.settle();
    page.context().update(|window, cx| body.focus(window, cx));
    page.keys("enter");
    assert_eq!(body.get_value().as_ref(), "draft\n\n\n");
    assert_eq!(submitted.borrow().len(), 1);

    let mod_enter = page.read(|_, _, cx| {
        if crate::platform::is_apple(cx) {
            "cmd-enter"
        } else {
            "ctrl-enter"
        }
    });
    page.keys(mod_enter);
    assert_eq!(body.get_value().as_ref(), "draft\n\n\n");
    assert_eq!(submitted.borrow().len(), 2);
    assert_submission(1, "draft\n\n\n");

    root.update(page.context(), |view, cx| {
        view.override_submit = true;
        cx.notify();
    });
    page.settle();
    page.keys(mod_enter);
    assert_eq!(submitted.borrow().len(), 2);
    let callbacks = callbacks.borrow();
    assert_eq!(callbacks.len(), 1);
    assert_eq!(callbacks[0].0, "draft\n\n\n");
    assert_eq!(callbacks[0].1.event.keystroke.key, "enter");
}

#[gpui::test]
fn textarea_submits_the_current_value_before_the_next_frame(cx: &mut TestAppContext) {
    let body = TextareaController::default();
    let controller = body.clone();
    let (cx, log) = super::mount(cx, move |log| {
        let log = log.clone();
        Textarea::new()
            .default_value("previous")
            .controller(&controller)
            .submit_shortcut(TextareaShortcut::ModEnter)
            .on_submit(move |value, _, _, _| log.borrow_mut().push(value.to_owned()))
    });
    cx.update(|window, cx| body.focus(window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        crate::platform::set_platform(cx, crate::platform::ShortcutPlatform::Other);
        assert!(body.set_value("current", Default::default(), window, cx));
        assert!(window.dispatch_keystroke(gpui::Keystroke::parse("ctrl-enter").unwrap(), cx));
    });
    assert_eq!(*log.borrow(), ["current"]);
}

#[derive(Default)]
struct HistoryForm {
    form: FormController,
    input: InputController,
}

impl Render for HistoryForm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Form::new().controller(&self.form).child(
            Input::new()
                .name("query")
                .default_value("initial")
                .controller(&self.input),
        )
    }
}

#[gpui::test]
fn form_reset_restarts_history_and_recalls_the_reset_draft(cx: &mut TestAppContext) {
    let mut page = crate::testing::mount(cx, |_, _| HistoryForm::default());
    let (form, input) = page.read(|view, _, _| (view.form.clone(), view.input.clone()));
    let editor = input.editor().expect("the query editor is mounted");
    editor.update(page.context(), |editor, _| {
        editor.set_history(["one", "two"])
    });
    page.context().update(|window, cx| {
        input.focus(window, cx);
        assert!(input.set_value("draft", Default::default(), window, cx));
    });
    for (key, expected) in [("up", "two"), ("up", "one"), ("down", "two")] {
        page.keys(key);
        assert_eq!(input.get_value().as_ref(), expected);
    }

    page.context().update(|window, cx| form.reset(window, cx));
    page.settle();
    assert_eq!(input.get_value().as_ref(), "initial");
    for (key, expected) in [("down", "initial"), ("up", "two"), ("down", "initial")] {
        page.keys(key);
        assert_eq!(input.get_value().as_ref(), expected);
    }

    // The recalled entry may already be the default. Reset still ends recall.
    editor.update(page.context(), |editor, _| editor.set_history(["initial"]));
    page.context().update(|window, cx| {
        assert!(input.set_value("second draft", Default::default(), window, cx));
    });
    page.keys("up");
    assert_eq!(input.get_value().as_ref(), "initial");
    page.context().update(|window, cx| form.reset(window, cx));
    page.keys("down");
    assert_eq!(input.get_value().as_ref(), "initial");
}

#[gpui::test]
fn textarea_mod_enter_tracks_the_live_platform_override(cx: &mut TestAppContext) {
    use crate::platform::{ShortcutPlatform, set_platform};
    let mut page = crate::testing::mount(cx, |_, _| SubmitForm {
        shortcut: Some(TextareaShortcut::ModEnter),
        override_submit: true,
        ..SubmitForm::default()
    });
    let (body, callbacks) = page.read(|view, _, _| (view.body.clone(), view.callbacks.clone()));
    for (platform, ignored, accepted) in [
        (
            ShortcutPlatform::Apple,
            "ctrl-enter shift-cmd-enter",
            "cmd-enter",
        ),
        (
            ShortcutPlatform::Other,
            "cmd-enter shift-ctrl-enter",
            "ctrl-enter",
        ),
    ] {
        page.context().update(|window, cx| {
            set_platform(cx, platform);
            body.focus(window, cx);
        });
        page.keys(ignored);
        assert!(callbacks.borrow().is_empty());
        let value = body.get_value();
        page.keys(accepted);
        assert_eq!(body.get_value(), value);
        let mut calls = callbacks.borrow_mut();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls.pop().unwrap().1.event.keystroke.modifiers.platform,
            platform == ShortcutPlatform::Apple
        );
    }
}
