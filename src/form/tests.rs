mod agent_disabled;
mod checkable;
mod placement;
mod submit;

use super::*;
use crate::{
    button::{Button, ButtonType},
    checkbox::{Checkbox, CheckboxGroup, CheckboxIndicator},
    field::{
        Field, FieldDescription, FieldError, FieldLabel, FieldSet, FieldSetLegend, ValidityKey,
    },
    forms::CheckedState,
    input::{Input, InputGroup, InputGroupClear, InputType},
    label::Label,
    select::{Select, SelectContent, SelectController, SelectItem, SelectTrigger, SelectValue},
};
use gpui::{Context, Modifiers, Render, TestAppContext, VisualTestContext, px};
use std::cell::RefCell;

type Log = Rc<RefCell<Vec<String>>>;
type Build = Box<dyn Fn(&Log) -> AnyElement>;

struct Page(Build, Log);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child((self.0)(&self.1))
    }
}

fn mount<E: IntoElement>(
    cx: &mut TestAppContext,
    build: impl Fn(&Log) -> E + 'static,
) -> (&mut VisualTestContext, Log) {
    let log = Log::default();
    let heard = log.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        Page(Box::new(move |log| build(log).into_any_element()), heard)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (cx, log)
}

fn submitted(log: &Log) -> impl Fn(&FormData, &mut Window, &mut App) + 'static {
    let log = log.clone();
    move |data, _, _| {
        let entries: Vec<String> = data
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        log.borrow_mut()
            .push(format!("submitted {}", entries.join("&")));
    }
}

#[gpui::test]
fn a_second_editor_blocks_implicit_submit_without_a_default_button(cx: &mut TestAppContext) {
    use crate::{
        number_input::{NumberInput, NumberInputControl},
        otp_input::{OtpInput, OtpInputControl},
    };
    for second in ["none", "number", "otp"] {
        let input = crate::input::create_input_controller();
        let control = input.clone();
        let (cx, log) = mount(cx, move |log| {
            let form = Form::new()
                .on_submit(submitted(log))
                .child(Input::new().name("q").controller(&control));
            match second {
                "number" => form.child(NumberInput::new().child(NumberInputControl::new())),
                "otp" => form.child(OtpInput::new().child(OtpInputControl::new())),
                _ => form,
            }
        });
        cx.update(|window, cx| input.focus(window, cx));
        cx.simulate_keystrokes("a enter");
        cx.run_until_parked();
        assert_eq!(input.get_value().as_ref(), "a");
        if second == "none" {
            assert_eq!(*log.borrow(), ["submitted q=a"]);
        } else {
            assert!(log.borrow().is_empty(), "second={second}");
        }
    }
}

/// Clicks near the top left of what `selector` tags, where its control is.
fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} shows"));
    let at = bounds.origin + gpui::point(px(3.), px(3.));
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn tagged(name: &'static str, element: impl IntoElement) -> impl IntoElement {
    div().debug_selector(move || name.into()).child(element)
}

/// An error that says its message, and shows `name` while it shows.
fn error(name: &'static str, error: FieldError) -> FieldError {
    error.with_state(move |error, state| {
        let message = state.message.clone();
        error.child(div().debug_selector(move || name.into()).child(message))
    })
}

fn select(name: &'static str, items: &[&'static str]) -> Select {
    Select::new()
        .id(name)
        .name(name)
        .child(
            SelectTrigger::new()
                .w(px(80.))
                .h(px(20.))
                .child(SelectValue::new()),
        )
        .child(
            SelectContent::new().children(
                items
                    .iter()
                    .map(|item| SelectItem::new(*item).h(px(20.)).child(*item)),
            ),
        )
}

fn button(tag: &'static str, kind: ButtonType) -> impl IntoElement {
    tagged(
        tag,
        Button::new()
            .id(tag)
            .r#type(kind)
            .form("news")
            .w(px(40.))
            .h(px(20.))
            .child(tag),
    )
}

#[gpui::test]
fn cached_form_members_keep_submission_and_validation_in_tree_order(cx: &mut TestAppContext) {
    use gpui::AppContext;
    struct Row(&'static str, bool, usize);
    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.2 += 1;
            Input::new()
                .id(self.0)
                .aria_label(self.0)
                .name("item")
                .required(true)
                .default_value(if self.1 { "" } else { self.0 })
        }
    }
    struct Rows {
        inputs: [gpui::Entity<Row>; 3],
        form: FormController,
        log: Log,
    }
    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Form::new()
                .controller(&self.form)
                .on_submit(submitted(&self.log))
                .flex()
                .flex_col()
                .children(self.inputs.iter().cloned().map(|input| {
                    input.cached(gpui::StyleRefinement::default().w(px(150.)).h(px(40.)))
                }))
        }
    }
    for empty in [false, true] {
        let form = FormController::new();
        let log = Log::default();
        let mut view = crate::testing::mount(cx, |_, cx| Rows {
            inputs: ["A", "middle", "B"].map(|name| cx.new(|_| Row(name, empty, 0))),
            form: form.clone(),
            log: log.clone(),
        });
        view.settle();
        for (first, second) in [("A", "B"), ("B", "A")] {
            if first == "A" {
                let [a, _, b] = view.read(|view, _, _| view.inputs.clone());
                let old = view.read(|_, _, cx| (a.read(cx).2, b.read(cx).2));
                a.update(view.context(), |_, cx| cx.notify());
                view.settle();
                view.read(|_, _, cx| {
                    assert!(a.read(cx).2 > old.0);
                    assert_eq!(b.read(cx).2, old.1);
                });
            }
            view.context().update(|window, cx| form.submit(window, cx));
            view.settle();
            if empty {
                assert!(log.borrow().is_empty());
                let tree = view.accessibility_tree().unwrap();
                let focused = tree["gpui_focus"].as_str().unwrap();
                assert_eq!(tree["nodes"][focused]["aria"]["label"], first);
            } else {
                assert_eq!(
                    log.take(),
                    [format!("submitted item={first}&item=middle&item={second}")]
                );
            }
            view.context().update(|window, cx| window.blur(cx));
            let root = view.root().clone();
            root.update(view.context(), |view, cx| {
                view.inputs.swap(0, 2);
                cx.notify();
            });
            view.settle();
        }
    }
}

#[gpui::test]
fn cached_and_ordinary_controls_submit_in_tree_order(cx: &mut TestAppContext) {
    use gpui::AppContext;
    struct Cached;
    impl Render for Cached {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Input::new().name("item").default_value("cached")
        }
    }
    let cached = cx.new(|_| Cached);
    let form = FormController::new();
    let submit = form.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new()
            .controller(&form)
            .on_submit(submitted(log))
            .child(Input::new().name("item").default_value("before"))
            .child(
                cached
                    .clone()
                    .cached(gpui::StyleRefinement::default().w(px(150.)).h(px(40.))),
            )
            .child(Input::new().name("item").default_value("after"))
    });
    for _ in 0..2 {
        crate::testing::settle(cx);
        cx.update(|window, cx| submit.submit(window, cx));
        assert_eq!(log.take(), ["submitted item=before&item=cached&item=after"]);
    }
}

#[gpui::test]
fn only_explicit_no_validate_skips_the_form_constraint_check(cx: &mut TestAppContext) {
    let cases = [None, Some(false), Some(true)];
    let controllers = cases.map(|_| FormController::new());
    let mounted = controllers.clone();
    let (cx, log) = mount(cx, move |log| {
        div().children(cases.into_iter().enumerate().map(|(index, no_validate)| {
            let form = Form::new()
                .id(format!("form-{index}"))
                .controller(&mounted[index])
                .on_submit(submitted(log))
                .child(Input::new().name(format!("name-{index}")).required(true));
            match no_validate {
                Some(no_validate) => form.no_validate(no_validate),
                None => form,
            }
        }))
    });

    for (no_validate, controller) in cases.into_iter().zip(controllers) {
        cx.update(|window, cx| controller.submit(window, cx));
        if no_validate == Some(true) {
            assert_eq!(log.take(), ["submitted name-2="]);
        } else {
            assert!(log.borrow().is_empty());
        }
    }
}

#[gpui::test]
fn a_form_validates_submits_and_resets_its_controls(cx: &mut TestAppContext) {
    let country = SelectController::new();
    let frequency = SelectController::new();
    let (country_, frequency_) = (country.clone(), frequency.clone());
    let (cx, log) = mount(cx, move |log| {
        div()
            .child(
                Form::new()
                    .id("news")
                    .on_submit(submitted(log))
                    .child(
                        Field::new()
                            .child(FieldLabel::new().child("Country"))
                            .child(
                                select("country", &["au", "br"])
                                    .required(true)
                                    .controller(&country_),
                            )
                            .child(error("country-error", FieldError::new())),
                    )
                    .child(
                        Field::new().child(
                            select("topics", &["Design", "Sales"])
                                .multiple()
                                .default_value(["Design"]),
                        ),
                    ),
            )
            .child(
                select("frequency", &["Daily", "Weekly"])
                    .form("news")
                    .default_value("Weekly")
                    .controller(&frequency_),
            )
            .child(button("save", ButtonType::Submit))
            .child(button("reset", ButtonType::Reset))
    });
    assert!(!shows(cx, "country-error"));
    click(cx, "save");
    assert!(
        log.borrow().is_empty(),
        "a required select blocks the submit"
    );
    assert!(shows(cx, "country-error"));
    // The first invalid control takes focus: a key on it opens its list.
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(country.is_open());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    cx.update(|window, cx| country.set_value(Some("au".into()), Default::default(), window, cx));
    cx.update(|window, cx| {
        frequency.set_value(Some("Daily".into()), Default::default(), window, cx)
    });
    cx.run_until_parked();
    assert!(!shows(cx, "country-error"), "a valid value hides the error");
    click(cx, "save");
    assert_eq!(
        *log.borrow(),
        ["submitted country=au&topics=Design&frequency=Daily"]
    );

    click(cx, "reset");
    assert_eq!(country.get_value(), None);
    assert_eq!(frequency.get_value(), Some("Weekly".into()));
    assert!(!shows(cx, "country-error"), "a reset hides errors");
}

#[gpui::test]
fn field_errors_match_the_problem_and_enter_submits(cx: &mut TestAppContext) {
    let (cx, log) = mount(cx, |log| {
        Form::new()
            .id("news")
            .on_submit(submitted(log))
            .child(
                Field::new()
                    .name("email")
                    .child(FieldLabel::new().child("Email"))
                    .child(tagged(
                        "email",
                        Input::new()
                            .r#type(InputType::Email)
                            .required(true)
                            .w(px(100.))
                            .h(px(20.)),
                    ))
                    .child(FieldDescription::new().with_state(|description, state| {
                        description.child(if state.valid {
                            "Looks good."
                        } else {
                            "We'll send a link."
                        })
                    }))
                    .child(error(
                        "missing",
                        FieldError::new().r#match(ValidityKey::ValueMissing),
                    ))
                    .child(error(
                        "mismatch",
                        FieldError::new().r#match(ValidityKey::TypeMismatch),
                    )),
            )
            .child(button("save", ButtonType::Submit))
    });
    click(cx, "email");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(log.borrow().is_empty());
    assert!(shows(cx, "missing"));
    assert!(!shows(cx, "mismatch"));
    cx.simulate_input("hollis");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!shows(cx, "missing"));
    assert!(shows(cx, "mismatch"));
    cx.simulate_input("@example.com");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["submitted email=hollis@example.com"]);
}

#[gpui::test]
fn checkboxes_toggle_submit_and_follow_their_group(cx: &mut TestAppContext) {
    let (cx, log) = mount(cx, |log| {
        Form::new()
            .id("news")
            .on_submit(submitted(log))
            .child(tagged(
                "terms",
                Label::new()
                    .child(
                        Checkbox::new()
                            .name("terms")
                            .required(true)
                            .size(px(10.))
                            .child(CheckboxIndicator::new().size(px(4.))),
                    )
                    .child("Accept terms"),
            ))
            .child(
                CheckboxGroup::new()
                    .name("apples")
                    .default_value(["fuji"])
                    .child(tagged("all", Checkbox::new().parent(true).size(px(10.))))
                    .child(tagged(
                        "fuji",
                        Checkbox::new().id("fuji").value("fuji").size(px(10.)),
                    ))
                    .child(tagged(
                        "gala",
                        Checkbox::new().id("gala").value("gala").size(px(10.)),
                    ))
                    .child(
                        Checkbox::new()
                            .id("honey")
                            .value("honey")
                            .disabled(true)
                            .size(px(10.)),
                    ),
            )
            .child(button("save", ButtonType::Submit))
    });
    click(cx, "save");
    assert!(
        log.borrow().is_empty(),
        "a required checkbox blocks the submit"
    );
    assert!(!shows(cx, "checkbox-indicator"));
    // The label's text toggles it.
    let label = cx.debug_bounds("terms").unwrap();
    cx.simulate_click(
        gpui::point(label.right() - px(2.), label.center().y),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert!(shows(cx, "checkbox-indicator"));
    click(cx, "save");
    assert_eq!(*log.borrow(), ["submitted terms=on&apples=fuji"]);

    // A mixed parent checks the rest that aren't disabled.
    click(cx, "all");
    click(cx, "save");
    assert_eq!(
        log.borrow()[1],
        "submitted terms=on&apples=fuji&apples=gala"
    );
    click(cx, "all");
    click(cx, "save");
    assert_eq!(log.borrow()[2], "submitted terms=on");

    // Space toggles, Enter submits.
    click(cx, "gala");
    cx.simulate_keystrokes("space");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(log.borrow()[3], "submitted terms=on");
}

#[gpui::test]
fn a_field_set_disables_its_fields_and_a_group_clears_its_input(cx: &mut TestAppContext) {
    let checked = Rc::new(std::cell::Cell::new(CheckedState::Unchecked));
    let seen = checked.clone();
    let (cx, log) = mount(cx, move |log| {
        let (seen, values) = (seen.clone(), log.clone());
        div()
            .child(
                FieldSet::new()
                    .disabled(true)
                    .child(FieldSetLegend::new().child("Shipping"))
                    .child(
                        Field::new().child(tagged(
                            "off",
                            Checkbox::new()
                                .size(px(10.))
                                .on_checked_change(move |checked, _, _, _| seen.set(*checked)),
                        )),
                    ),
            )
            .child(
                InputGroup::new()
                    .child(tagged(
                        "site",
                        Input::new()
                            .default_value("example.com")
                            .w(px(100.))
                            .h(px(20.))
                            .on_value_change(move |value, details, _, _| {
                                values
                                    .borrow_mut()
                                    .push(format!("{value} {}", details.reason.as_str()))
                            }),
                    ))
                    .child(InputGroupClear::new().size(px(10.)).child("x")),
            )
    });
    click(cx, "off");
    assert_eq!(
        checked.get(),
        CheckedState::Unchecked,
        "the set disables it"
    );
    click(cx, "input-clear");
    assert_eq!(*log.borrow(), [" clear-press"]);
    assert!(!shows(cx, "input-clear"), "it shows while there is text");
    click(cx, "site");
    cx.simulate_input("a");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(log.borrow()[2], " clear-press");
}

#[gpui::test]
fn editor_adapter_submits_through_its_current_composed_owner(cx: &mut TestAppContext) {
    use crate::text::{TextEditorAdapter, text_field_adapter};
    let input = crate::input::create_input_controller();
    let control = input.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new().on_submit(submitted(log)).child(
            Input::new()
                .controller(&control)
                .name("title")
                .default_value("Draft")
                .required(true),
        )
    });
    let editor = text_field_adapter(&input.editor().unwrap());
    cx.update(|window, cx| editor.submit(window, cx));
    assert_eq!(*log.borrow(), ["submitted title=Draft"]);
    cx.update(|window, cx| assert!(input.clear(Default::default(), window, cx)));
    cx.update(|window, cx| editor.submit(window, cx));
    assert_eq!(
        log.borrow().len(),
        1,
        "empty required field vetoes the next submit"
    );
    cx.update(|window, cx| assert!(input.is_focused(window, cx)));
}

#[gpui::test]
fn password_parts_restore_masking_and_report_submission_and_reset(cx: &mut TestAppContext) {
    use crate::password_input::*;
    let handle = create_password_input_controller();
    let controller = handle.clone();
    let form = FormController::new();
    let target = form.clone();
    let (cx, log) = mount(cx, move |log| {
        let reasons = log.clone();
        Form::new()
            .controller(&target)
            .on_submit(submitted(log))
            .child(
                PasswordInput::new()
                    .with_options(PasswordInputOptions {
                        default_value: Some("secret".into()),
                        name: Some("pin".into()),
                        on_visible_change: Some(Rc::new(move |_, d, _, _| {
                            reasons.borrow_mut().push(format!("{:?}", d.reason))
                        })),
                        ..Default::default()
                    })
                    .controller(&controller)
                    .child(PasswordInputControl::new().w(px(120.)).h(px(30.)))
                    .child(PasswordInputToggle::new().size(px(20.)).child("Show")),
            )
    });
    assert!(!handle.is_visible());
    assert_eq!(handle.get_value().as_ref(), "secret");
    click(cx, "password-input-toggle");
    assert!(handle.is_visible());
    cx.update(|w, c| {
        form.submit(w, c);
        assert!(!handle.is_visible());
        assert!(handle.set_value("changed", Default::default(), w, c));
        assert!(handle.toggle_visible(Default::default(), w, c));
        form.reset(w, c);
    });
    assert!(!handle.is_visible());
    assert_eq!(handle.get_value().as_ref(), "secret");
    assert_eq!(
        *log.borrow(),
        [
            "TogglePress",
            "FormSubmit",
            "submitted pin=secret",
            "Imperative",
            "Reset"
        ]
    );
}

#[gpui::test]
fn password_keyboard_toggle_keeps_focus_and_disabled_submit_masks_it(cx: &mut TestAppContext) {
    use crate::{
        kernel::{ChangeSource, InputEvent},
        password_input::*,
    };

    type Visibility = (
        bool,
        PasswordInputVisibleChangeReason,
        ChangeSource,
        Option<gpui::KeyboardButton>,
    );

    #[derive(Default)]
    struct CredentialForm {
        password: PasswordInputController,
        form: FormController,
        disabled: bool,
        visibility: Rc<RefCell<Vec<Visibility>>>,
        submitted_empty: Rc<RefCell<Vec<bool>>>,
    }

    impl Render for CredentialForm {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let visibility = self.visibility.clone();
            let submitted_empty = self.submitted_empty.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted_empty
                        .borrow_mut()
                        .push(data.iter().next().is_none())
                })
                .child(
                    PasswordInput::new()
                        .controller(&self.password)
                        .name("passcode")
                        .default_value("placeholder-secret")
                        .disabled(self.disabled)
                        .on_visible_change(move |visible, details, _, _| {
                            let key = match &details.event {
                                Some(InputEvent::Click(gpui::ClickEvent::Keyboard(event))) => {
                                    Some(event.button)
                                }
                                None => None,
                                event => panic!("unexpected visibility event: {event:?}"),
                            };
                            visibility.borrow_mut().push((
                                *visible,
                                details.reason,
                                details.source,
                                key,
                            ));
                        })
                        .child(
                            PasswordInputControl::new()
                                .aria_label("Passcode")
                                .w(px(120.))
                                .h(px(30.)),
                        )
                        .child(
                            PasswordInputToggle::new()
                                .aria_label("Reveal passcode")
                                .child("Reveal"),
                        ),
                )
        }
    }

    let mut view = crate::testing::mount(cx, |_, _| CredentialForm::default());
    let (password, form, visibility, submitted_empty) = view.read(|fixture, _, _| {
        (
            fixture.password.clone(),
            fixture.form.clone(),
            fixture.visibility.clone(),
            fixture.submitted_empty.clone(),
        )
    });
    assert!(!password.is_visible());
    view.context().update(|window, cx| {
        window.activate_window();
        password.focus(window, cx);
    });
    view.settle();
    let editor = view
        .context()
        .update(|window, cx| window.focused(cx).unwrap());
    view.keys("tab");
    assert!(!view.read(|_, window, _| editor.is_focused(window)));
    view.keys("shift-tab");
    assert!(view.read(|_, window, _| editor.is_focused(window)));
    view.keys("tab");
    assert_eq!(password.get_value().as_ref(), "placeholder-secret");
    let toggle = view
        .context()
        .update(|window, cx| window.focused(cx).unwrap());
    let tree = view.accessibility_tree().unwrap();
    let focus = tree["gpui_focus"].as_str().unwrap();
    assert_eq!(tree["nodes"][focus]["aria"]["label"], "Reveal passcode");

    view.keys("enter");
    assert!(password.is_visible());
    assert!(view.read(|_, window, _| toggle.is_focused(window)));
    assert_eq!(
        visibility.borrow().as_slice(),
        [(
            true,
            PasswordInputVisibleChangeReason::TogglePress,
            ChangeSource::Keyboard,
            Some(gpui::KeyboardButton::Enter),
        )]
    );
    assert!(submitted_empty.borrow().is_empty());

    let root = view.root().clone();
    root.update(view.context(), |fixture, cx| {
        fixture.disabled = true;
        cx.notify();
    });
    view.settle();
    assert!(
        password.is_visible(),
        "the retained field is still revealed before submit"
    );
    view.context().update(|window, cx| form.submit(window, cx));
    view.settle();
    assert_eq!(submitted_empty.borrow().as_slice(), [true]);
    assert!(!password.is_visible());
    assert_eq!(
        visibility.borrow()[1..],
        [(
            false,
            PasswordInputVisibleChangeReason::FormSubmit,
            ChangeSource::Programmatic,
            None,
        )]
    );
    let tree = view.accessibility_tree().unwrap();
    assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
        let aria = &node["aria"];
        aria["label"] == "Passcode" && aria["role"] == "PasswordInput" && aria["value"].is_null()
    }));
}

#[gpui::test]
fn password_controlled_visibility_and_canceled_proposals_do_not_leak(cx: &mut TestAppContext) {
    use crate::password_input::*;
    let handle = create_password_input_controller();
    let controller = handle.clone();
    let (cx, log) = mount(cx, move |log| {
        let log = log.clone();
        PasswordInput::new()
            .with_options(PasswordInputOptions {
                visible: Some(true),
                value: Some("private".into()),
                read_only: true,
                on_visible_change: Some(Rc::new(move |_, d, _, _| {
                    log.borrow_mut().push(format!("{:?}", d.reason))
                })),
                on_value_change: Some(Rc::new(|_, d, _, _| d.cancel())),
                ..Default::default()
            })
            .controller(&controller)
            .child(PasswordInputControl::new().w(px(120.)).h(px(30.)))
            .child(PasswordInputToggle::new().size(px(20.)).child("Hide"))
    });
    click(cx, "password-input-toggle");
    assert_eq!(*log.borrow(), ["TogglePress"]);
    assert!(handle.is_visible());
    cx.update(|w, c| assert!(!handle.clear(Default::default(), w, c)));
    assert_eq!(handle.get_value().as_ref(), "private");
    assert!(!format!("{handle:?}").contains("private"));
}

#[gpui::test]
fn textarea_controller_and_submit_shortcut_share_the_current_editor(cx: &mut TestAppContext) {
    use crate::input::{Textarea, TextareaController, TextareaShortcut};
    let handle = TextareaController::default();
    let controller = handle.clone();
    let (cx, log) = mount(cx, move |log| {
        let log = log.clone();
        Textarea::new()
            .default_value("original")
            .auto_resize(true)
            .controller(&controller)
            .w(px(180.))
            .submit_shortcut(TextareaShortcut::Enter)
            .on_submit(move |text, details, _, _| {
                log.borrow_mut()
                    .push(format!("{} {text}", details.event.keystroke.key))
            })
    });
    cx.update(|w, c| {
        assert_eq!(handle.get_value().as_ref(), "original");
        assert!(handle.set_value("edited", Default::default(), w, c));
        handle.focus(w, c);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["enter edited"]);
    cx.update(|w, c| assert!(handle.clear(Default::default(), w, c)));
    assert!(handle.get_value().is_empty());
}

#[gpui::test]
fn textarea_shortcut_validates_after_the_editor_releases_its_lease(cx: &mut TestAppContext) {
    use crate::input::{Textarea, TextareaController, TextareaShortcut};
    let handle = TextareaController::default();
    let controller = handle.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new().on_submit(submitted(log)).child(
            Textarea::new()
                .name("message")
                .controller(&controller)
                .required(true)
                .submit_shortcut(TextareaShortcut::Enter),
        )
    });
    cx.update(|w, c| handle.focus(w, c));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(log.borrow().is_empty());
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["submitted message=hello"]);
}

#[gpui::test]
fn textarea_shortcut_submits_even_with_two_single_line_fields(cx: &mut TestAppContext) {
    use crate::input::{Textarea, TextareaController, TextareaShortcut};
    let handle = TextareaController::default();
    let controller = handle.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new()
            .on_submit(submitted(log))
            .child(Input::new().name("a"))
            .child(Input::new().name("b"))
            .child(
                Textarea::new()
                    .controller(&controller)
                    .submit_shortcut(TextareaShortcut::ModEnter),
            )
    });
    cx.update(|w, c| handle.focus(w, c));
    cx.simulate_keystrokes("ctrl-enter");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["submitted a=&b="]);
}

#[gpui::test]
fn input_controller_observes_cancellation_and_controlled_values(cx: &mut TestAppContext) {
    let handle = crate::input::create_input_controller();
    let controller = handle.clone();
    let (cx, log) = mount(cx, move |log| {
        let log = log.clone();
        Input::new()
            .value("held")
            .controller(&controller)
            .on_value_change(move |v, d, _, _| {
                log.borrow_mut().push(format!("{} {v}", d.reason.as_str()));
                if v.is_empty() {
                    d.cancel();
                }
            })
    });
    cx.update(|w, c| {
        assert!(!handle.clear(Default::default(), w, c));
        assert!(handle.set_value("next", Default::default(), w, c));
        assert_eq!(handle.get_value().as_ref(), "held");
    });
    assert_eq!(*log.borrow(), ["imperative ", "imperative next"]);
}

#[gpui::test]
fn sibling_label_activates_the_control_with_its_explicit_id(cx: &mut TestAppContext) {
    let (cx, log) = mount(cx, |log| {
        let log = log.clone();
        div()
            .child(tagged(
                "caption",
                Label::new().html_for("address").child("Address"),
            ))
            .child(
                Input::new()
                    .id("address")
                    .on_value_change(move |text, _, _, _| log.borrow_mut().push(text.to_string())),
            )
    });
    click(cx, "caption");
    cx.simulate_input("A");
    cx.run_until_parked();
    assert_eq!(*log.borrow(), ["A"]);
}

#[gpui::test]
fn sibling_labels_resolve_reused_ids_in_their_own_window(cx: &mut TestAppContext) {
    let page = |log: &Log| {
        let log = log.clone();
        div()
            .child(tagged(
                "terms-label",
                Label::new().html_for("terms").child("Terms"),
            ))
            .child(
                Checkbox::new()
                    .id("terms")
                    .size(px(20.))
                    .on_checked_change(move |_, _, _, _| log.borrow_mut().push("changed".into())),
            )
    };
    let mut other = cx.clone();
    let (first, a) = mount(cx, page);
    let (second, b) = mount(&mut other, page);
    click(first, "terms-label");
    assert_eq!(*a.borrow(), ["changed"]);
    assert!(b.borrow().is_empty());
    click(second, "terms-label");
    assert_eq!(*b.borrow(), ["changed"]);
    assert_eq!(a.borrow().len(), 1);
}

#[gpui::test]
fn standalone_field_parts_and_field_set_description_project_their_own_state(
    cx: &mut TestAppContext,
) {
    use crate::field::{FieldControl, FieldSetDescription, FieldSetState};
    let (cx, _) = mount(cx, |_| {
        div()
            .child(FieldLabel::new().child("Name"))
            .child(FieldControl::new().label("Name"))
            .child(FieldDescription::new().child("Instructions"))
            .child(error("outside-default", FieldError::new()))
            .child(error("outside-visible", FieldError::new().r#match(true)))
            .child(FieldSet::new().disabled(true).child(
                FieldSetDescription::new().value("hint").with_state(
                    |part, state: &FieldSetState| {
                        assert!(state.disabled);
                        part.child("Disabled")
                    },
                ),
            ))
    });
    assert!(!shows(cx, "outside-default"));
    assert!(shows(cx, "outside-visible"));
}

#[gpui::test]
fn failed_button_actions_keep_the_error_until_the_next_press(cx: &mut TestAppContext) {
    let failed = Rc::new(std::cell::Cell::new(true));
    let (cx, log) = mount(cx, move |log| {
        let failed = failed.clone();
        let log = log.clone();
        tagged(
            "save-action",
            Button::new()
                .child("Save")
                .on_click(move |_, _, _| {
                    gpui::Task::ready(if failed.replace(false) {
                        Err("offline")
                    } else {
                        Ok(())
                    })
                })
                .with_state(move |button, state| {
                    log.borrow_mut()
                        .push(state.error.as_deref().unwrap_or("clear").to_owned());
                    button
                }),
        )
    });
    click(cx, "save-action");
    assert_eq!(log.borrow().last().unwrap(), "offline");
    click(cx, "save-action");
    assert_eq!(log.borrow().last().unwrap(), "clear");
}

#[gpui::test]
fn disabled_password_parts_share_required_state_and_ignore_toggle_presses(cx: &mut TestAppContext) {
    use crate::password_input::*;
    let handle = create_password_input_controller();
    let controller = handle.clone();
    let (cx, log) = mount(cx, move |log| {
        let log = log.clone();
        PasswordInput::new()
            .name("password")
            .auto_complete("new-password")
            .required(true)
            .disabled(true)
            .controller(&controller)
            .on_visible_change(move |_, _, _, _| log.borrow_mut().push("called".into()))
            .child(PasswordInputControl::new().with_state(|part, state| {
                assert!(state.disabled && state.required);
                part
            }))
            .child(
                PasswordInputToggle::new()
                    .size(px(24.))
                    .with_state(|part, state| {
                        assert!(state.disabled);
                        part.child("Show")
                    }),
            )
    });
    click(cx, "password-input-toggle");
    assert!(!handle.is_visible());
    assert!(log.borrow().is_empty());
}

#[gpui::test]
fn a_field_supplies_live_names_only_to_unnamed_controls(cx: &mut TestAppContext) {
    let name = Rc::new(std::cell::Cell::new("first"));
    let current = name.clone();
    let form = FormController::new();
    let target = form.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new()
            .controller(&target)
            .on_submit(submitted(log))
            .child(
                Field::new()
                    .name(current.get())
                    .child(Input::new().default_value("A")),
            )
            .child(
                Field::new()
                    .name(current.get())
                    .child(Input::new().name("first").default_value("B")),
            )
    });
    cx.update(|w, c| form.submit(w, c));
    name.set("second");
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|w, c| form.submit(w, c));
    assert_eq!(
        *log.borrow(),
        ["submitted first=A&first=B", "submitted second=A&first=B"]
    );
}

#[gpui::test]
fn radio_group_inherits_live_field_name_and_disabled_state(cx: &mut TestAppContext) {
    use crate::radio::{Radio, RadioGroup, create_radio_group_controller};
    let group = create_radio_group_controller();
    let radio = group.clone();
    let disabled = Rc::new(std::cell::Cell::new(true));
    let current = disabled.clone();
    let form = FormController::new();
    let target = form.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new()
            .controller(&target)
            .on_submit(submitted(log))
            .child(
                Field::new().name("plan").disabled(current.get()).child(
                    RadioGroup::new()
                        .controller(&radio)
                        .default_value("basic")
                        .child(Radio::new("basic").child("Basic"))
                        .child(tagged("pro", Radio::new("pro").size(px(30.)).child("Pro"))),
                ),
            )
            .child(
                Field::new().name("ignored").child(
                    RadioGroup::new()
                        .name("own")
                        .default_value("a")
                        .child(Radio::new("a")),
                ),
            )
    });
    click(cx, "pro");
    cx.update(|w, c| form.submit(w, c));
    disabled.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.update(|w, c| form.submit(w, c));
    cx.update(|w, c| group.focus(w, c));
    cx.simulate_keystrokes("right");
    assert_eq!(group.get_value().as_deref(), Some("pro"));
    cx.update(|w, c| form.submit(w, c));
    assert_eq!(
        *log.borrow(),
        [
            "submitted own=a",
            "submitted plan=basic&own=a",
            "submitted plan=pro&own=a"
        ]
    );
}

#[gpui::test]
fn fieldset_disabling_is_live_and_independent_of_button_type(cx: &mut TestAppContext) {
    let disabled = Rc::new(std::cell::Cell::new(true));
    let current = disabled.clone();
    let (cx, log) = mount(cx, move |log| {
        let log = log.clone();
        FieldSet::new().disabled(current.get()).child(tagged(
            "live-button",
            Button::new()
                .r#type(ButtonType::Button)
                .child("Apply")
                .on_click(move |_, _, _| log.borrow_mut().push("pressed".into())),
        ))
    });
    click(cx, "live-button");
    assert!(log.borrow().is_empty());
    disabled.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    click(cx, "live-button");
    assert_eq!(*log.borrow(), ["pressed"]);
}

#[gpui::test]
fn a_moved_button_wrapper_leaves_its_disabled_fieldset(cx: &mut TestAppContext) {
    use gpui::AppContext;
    use std::cell::Cell;

    struct Wrapper {
        rendered: Rc<Cell<Option<(gpui::EntityId, bool)>>>,
        activations: Rc<Cell<usize>>,
    }
    impl Render for Wrapper {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let id = cx.entity_id();
            let rendered = self.rendered.clone();
            let activations = self.activations.clone();
            tagged(
                "moving-button",
                Button::new()
                    .id("apply")
                    .w(px(80.))
                    .h(px(28.))
                    .child("Apply")
                    .with_state(move |button, state| {
                        rendered.set(Some((id, state.disabled)));
                        button
                    })
                    .on_click(move |_, _, _| activations.set(activations.get() + 1)),
            )
        }
    }

    struct Reparenting {
        wrapper: gpui::Entity<Wrapper>,
        inside: bool,
    }
    impl Render for Reparenting {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    FieldSet::new()
                        .id("disabled-container")
                        .disabled(true)
                        .children(self.inside.then(|| self.wrapper.clone())),
                )
                .children((!self.inside).then(|| self.wrapper.clone()))
        }
    }

    let rendered = Rc::new(Cell::new(None));
    let activations = Rc::new(Cell::new(0));
    let mut page = crate::testing::mount(cx, |_, cx| Reparenting {
        wrapper: cx.new(|_| Wrapper {
            rendered: rendered.clone(),
            activations: activations.clone(),
        }),
        inside: true,
    });
    let wrapper = page.read(|view, _, _| view.wrapper.entity_id());
    assert_eq!(rendered.get(), Some((wrapper, true)));
    click(page.context(), "moving-button");
    assert_eq!(activations.get(), 0);

    rendered.set(None);
    page.root().clone().update(page.context(), |view, cx| {
        view.inside = false;
        cx.notify();
    });
    page.settle();
    // The wrapper entity stays alive. GPUI can recreate the keyed Button part
    // because the element IDs used for state include their ancestors.
    assert_eq!(rendered.get(), Some((wrapper, false)));
    click(page.context(), "moving-button");
    assert_eq!(activations.get(), 1);
}

#[gpui::test]
fn dropping_an_invalid_override_waits_for_a_new_submit_to_show_native_errors(
    cx: &mut TestAppContext,
) {
    let form = FormController::new();
    let owner = form.clone();
    let override_invalid = Rc::new(std::cell::Cell::new(false));
    let current = override_invalid.clone();
    let (cx, log) = mount(cx, move |log| {
        let log = log.clone();
        let field = Field::new().id("user");
        let field = if current.get() {
            field.invalid(true)
        } else {
            field
        };
        Form::new().controller(&owner).child(
            field
                .with_state(move |host, state| {
                    log.borrow_mut()
                        .push(format!("{}/{}", state.invalid, state.valid));
                    host
                })
                .child(Input::new().required(true))
                .child(error("problem", FieldError::new()))
                .child(error(
                    "missing",
                    FieldError::new().r#match(ValidityKey::ValueMissing),
                )),
        )
    });
    for (controlled, submit, invalid, missing) in [
        (false, true, true, true),
        (true, false, true, false),
        (false, false, false, false),
        (false, true, true, true),
    ] {
        override_invalid.set(controlled);
        log.borrow_mut().clear();
        cx.update(|window, _| window.refresh());
        crate::testing::settle(cx);
        if submit {
            cx.update(|window, cx| form.submit(window, cx));
            crate::testing::settle(cx);
        }
        assert_eq!(log.borrow().last(), Some(&format!("{invalid}/false")));
        assert_eq!(shows(cx, "problem"), invalid);
        assert_eq!(shows(cx, "missing"), missing);
    }
}

#[gpui::test]
fn explicit_validity_does_not_claim_valid_or_hide_a_forced_error(cx: &mut TestAppContext) {
    let (cx, _) = mount(cx, |_| {
        Field::new()
            .invalid(false)
            .child(Input::new().required(true))
            .child(FieldLabel::new().with_state(|label, state| {
                assert!(!state.valid && !state.invalid);
                label.child("Email")
            }))
            .child(error("default-error", FieldError::new()))
            .child(error("forced-error", FieldError::new().r#match(true)))
    });
    assert!(shows(cx, "forced-error"));
    assert!(!shows(cx, "default-error"));
}

#[gpui::test]
fn a_sibling_label_follows_a_changed_target_and_can_return(cx: &mut TestAppContext) {
    let id = Rc::new(std::cell::Cell::new("one"));
    let target = id.clone();
    let (cx, log) = mount(cx, move |log| {
        let a = log.clone();
        let b = log.clone();
        div()
            .child(tagged(
                "choose",
                Label::new().html_for(target.get()).child("Choose"),
            ))
            .child(
                Checkbox::new()
                    .id("one")
                    .size(px(20.))
                    .on_checked_change(move |_, _, _, _| a.borrow_mut().push("one".into())),
            )
            .child(
                Checkbox::new()
                    .id("two")
                    .size(px(20.))
                    .on_checked_change(move |_, _, _, _| b.borrow_mut().push("two".into())),
            )
    });
    for name in ["one", "two", "missing", "one"] {
        id.set(name);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        click(cx, "choose");
    }
    assert_eq!(*log.borrow(), ["one", "two", "one"]);
}

#[gpui::test]
fn controlled_text_fields_propose_their_explicit_defaults_on_form_reset(cx: &mut TestAppContext) {
    use crate::input::Textarea;
    use crate::password_input::{PasswordInput, PasswordInputControl};
    let form = FormController::new();
    let target = form.clone();
    let (cx, log) = mount(cx, move |log| {
        let input = log.clone();
        let password = log.clone();
        let area = log.clone();
        Form::new()
            .controller(&target)
            .child(
                Input::new()
                    .value("Grace")
                    .default_value("Ada")
                    .on_value_change(move |v, d, _, _| {
                        input
                            .borrow_mut()
                            .push(format!("{} {v}", d.reason.as_str()));
                    }),
            )
            .child(
                PasswordInput::new()
                    .value("changed")
                    .default_value("initial")
                    .on_value_change(move |v, d, _, _| {
                        password
                            .borrow_mut()
                            .push(format!("{} {v}", d.reason.as_str()));
                    })
                    .child(PasswordInputControl::new()),
            )
            .child(
                Textarea::new()
                    .value("B")
                    .default_value("A")
                    .on_value_change(move |v, d, _, _| {
                        area.borrow_mut().push(format!("{} {v}", d.reason.as_str()));
                    }),
            )
    });
    cx.update(|w, c| form.reset(w, c));
    assert_eq!(*log.borrow(), ["reset Ada", "reset initial", "reset A"]);
}

#[gpui::test]
fn checkbox_group_focus_follows_the_current_order_after_reordering(cx: &mut TestAppContext) {
    use crate::checkbox::create_checkbox_group_controller;
    let reversed = Rc::new(std::cell::Cell::new(false));
    let order = reversed.clone();
    let group = create_checkbox_group_controller();
    let target = group.clone();
    let (cx, log) = mount(cx, move |log| {
        let names = if order.get() { ["b", "a"] } else { ["a", "b"] };
        CheckboxGroup::new()
            .controller(&target)
            .child(Checkbox::new().value("off").disabled(true))
            .children(names.into_iter().map(|name| {
                let log = log.clone();
                Checkbox::new()
                    .id(name)
                    .value(name)
                    .size(px(20.))
                    .on_checked_change(move |_, _, _, _| log.borrow_mut().push(name.into()))
            }))
    });
    for reverse in [false, true] {
        reversed.set(reverse);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.update(|w, c| group.focus(w, c));
        cx.run_until_parked();
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        cx.run_until_parked();
    }
    assert_eq!(*log.borrow(), ["a", "b"]);
}

#[gpui::test]
fn password_toggle_without_a_pointer_uses_the_programmatic_press(cx: &mut TestAppContext) {
    use crate::{
        kernel::{BaseSlotProps, define_primitive, press},
        password_input::*,
    };
    let api =
        define_primitive::<PasswordInputApi>().create("password", PasswordInputOptions::default());
    let (cx, _) = mount(cx, |_| div());
    cx.update(|window, cx| {
        let part = api
            .part::<_, PasswordInputState>("toggle", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        press(&part).unwrap()(window, cx);
        assert!(api.is_visible());
    });
}

#[gpui::test]
fn fields_read_state_built_labels_hints_and_errors_on_each_render(cx: &mut TestAppContext) {
    use crate::field::FieldControl;
    for initial in [false, true] {
        let invalid = Rc::new(std::cell::Cell::new(initial));
        let current = invalid.clone();
        let (cx, log) = mount(cx, move |log| {
            let log = log.clone();
            Field::new()
                .invalid(current.get())
                .child(FieldLabel::new().child("Email").with_state(|part, state| {
                    if state.invalid {
                        part.child(" address")
                    } else {
                        part
                    }
                }))
                .child(FieldDescription::new().with_state(|part, state| {
                    part.child(if state.invalid {
                        "Use email format"
                    } else {
                        "Notifications"
                    })
                }))
                .child(FieldError::new().with_state(|part, _| part.child("Enter an address")))
                .child(
                    FieldControl::new()
                        .label("   ")
                        .described_by("Work")
                        .render(move |mut props, state, _, _| {
                            let attrs = props.attrs_mut();
                            assert_eq!(attrs.invalid, state.invalid);
                            log.borrow_mut().push(format!(
                                "{} / {}",
                                attrs.label.as_deref().unwrap_or_default(),
                                attrs.description.as_deref().unwrap_or_default()
                            ));
                            props.apply(div())
                        }),
                )
        });
        for value in [initial, !initial, initial] {
            invalid.set(value);
            log.borrow_mut().clear();
            cx.update(|window, _| window.refresh());
            crate::testing::settle(cx);
            assert_eq!(
                log.borrow().last().map(String::as_str),
                Some(if value {
                    "Email address / Work. Use email format. Enter an address"
                } else {
                    "Email / Work. Notifications"
                })
            );
        }
    }
}

#[gpui::test]
fn a_control_announces_its_own_description_before_the_fields(cx: &mut TestAppContext) {
    use crate::field::FieldControl;
    let (_, log) = mount(cx, |log| {
        let log = log.clone();
        Field::new()
            .child(FieldDescription::new().child("Group hint"))
            .child(FieldControl::new().described_by("Own hint").render(
                move |mut props, _, _, _| {
                    if let Some(text) = props.attrs_mut().description.clone() {
                        log.borrow_mut().push(text.to_string());
                    }
                    props.apply(div())
                },
            ))
    });
    assert_eq!(
        log.borrow().last().map(String::as_str),
        Some("Own hint. Group hint")
    );
}

#[gpui::test]
fn fieldset_changes_reach_checkbox_and_radio_groups(cx: &mut TestAppContext) {
    let disabled = Rc::new(std::cell::Cell::new(true));
    let next = disabled.clone();
    let (cx, log) = mount(cx, move |log| {
        let (a, b, c) = (log.clone(), log.clone(), log.clone());
        FieldSet::new()
            .disabled(next.get())
            .child(Checkbox::new().with_state(move |part, s| {
                a.borrow_mut().push(format!("check {}", s.disabled));
                part
            }))
            .child(CheckboxGroup::new().with_state(move |part, s| {
                b.borrow_mut().push(format!("checks {}", s.disabled));
                part
            }))
            .child(crate::radio::RadioGroup::new().with_state(move |part, s| {
                c.borrow_mut().push(format!("radio {}", s.disabled));
                part
            }))
    });
    for value in [true, false] {
        disabled.set(value);
        log.borrow_mut().clear();
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        for part in ["check", "checks", "radio"] {
            assert!(
                log.borrow().contains(&format!("{part} {value}")),
                "{:?}",
                log.borrow()
            );
        }
    }
}

#[gpui::test]
fn text_controller_writes_share_typed_options_and_keep_the_originating_event(
    cx: &mut TestAppContext,
) {
    use crate::{
        forms::InputValueChangeReason,
        input::{InputChangeOptions, InputDetails, Textarea, TextareaController},
        kernel::{ChangeSource, InputEvent},
        password_input::{PasswordInput, PasswordInputControl, create_password_input_controller},
    };
    let input = crate::input::create_input_controller();
    let area = TextareaController::default();
    let password = create_password_input_controller();
    let (input_handle, area_handle, password_handle) =
        (input.clone(), area.clone(), password.clone());
    let (cx, log) = mount(cx, move |log| {
        let observe = |field| {
            let log = log.clone();
            move |value: &gpui::SharedString,
                  details: &mut InputDetails,
                  _: &mut gpui::Window,
                  _: &mut gpui::App| {
                assert_eq!(
                    details.source,
                    if details.reason == InputValueChangeReason::Imperative {
                        ChangeSource::Programmatic
                    } else {
                        ChangeSource::Keyboard
                    },
                );
                let Some(InputEvent::Key(event)) = &details.event else {
                    panic!("missing originating key event");
                };
                assert_eq!(event.keystroke.key, "escape");
                log.borrow_mut()
                    .push(format!("{field} {}", details.reason.as_str()));
                if value.is_empty() {
                    details.cancel();
                }
            }
        };
        div()
            .child(
                Input::new()
                    .controller(&input_handle)
                    .on_value_change(observe("input")),
            )
            .child(
                Textarea::new()
                    .controller(&area_handle)
                    .on_value_change(observe("textarea")),
            )
            .child(
                PasswordInput::new()
                    .controller(&password_handle)
                    .on_value_change(observe("password"))
                    .child(PasswordInputControl::new()),
            )
    });
    let options = |reason| InputChangeOptions {
        reason: Some(reason),
        event: Some(InputEvent::Key(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("escape").unwrap(),
            is_held: false,
            prefer_character_input: false,
        })),
    };
    cx.update(|window, cx| {
        let set = options(InputValueChangeReason::Imperative);
        let clear = options(InputValueChangeReason::ClearPress);
        assert!(input.set_value("input", set.clone(), window, cx));
        assert!(area.set_value("area", set.clone(), window, cx));
        assert!(password.set_value("secret", set.clone(), window, cx));
        assert!(!input.set_value("input", set.clone(), window, cx));
        assert!(!area.set_value("area", set.clone(), window, cx));
        assert!(!password.set_value("secret", set, window, cx));
        assert!(!input.clear(clear.clone(), window, cx));
        assert!(!area.clear(clear.clone(), window, cx));
        assert!(!password.clear(clear, window, cx));
    });
    assert_eq!(input.get_value().as_ref(), "input");
    assert_eq!(area.get_value().as_ref(), "area");
    assert_eq!(password.get_value().as_ref(), "secret");
    assert_eq!(
        *log.borrow(),
        [
            "input imperative",
            "textarea imperative",
            "password imperative",
            "input clear-press",
            "textarea clear-press",
            "password clear-press",
        ],
    );
}

struct ExplicitOwner {
    form: FormController,
    name: &'static str,
    value: &'static str,
    log: Log,
}

impl Render for ExplicitOwner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(
                Input::new()
                    .name("original")
                    .form("shared-owner")
                    .default_value(self.value),
            )
            .child(
                Input::new()
                    .name("replacement")
                    .form("renamed-owner")
                    .default_value(self.value),
            )
            .child(
                Form::new()
                    .id(self.name)
                    .controller(&self.form)
                    .on_submit(submitted(&self.log)),
            )
    }
}

#[gpui::test]
fn explicit_form_ids_resolve_in_the_controls_own_window(cx: &mut TestAppContext) {
    let first_log = Log::default();
    let second_log = Log::default();
    let first_controller = FormController::new();
    let second_controller = FormController::new();
    let mut first = crate::testing::mount(cx, |_, _| ExplicitOwner {
        form: first_controller.clone(),
        name: "shared-owner",
        value: "first",
        log: first_log.clone(),
    });
    let mut second = crate::testing::mount(cx, |_, _| ExplicitOwner {
        form: second_controller.clone(),
        name: "shared-owner",
        value: "second",
        log: second_log.clone(),
    });
    // Both explicit controls appear before their forms, and the other window
    // has already registered the same ID before the first redraws.
    first.settle();
    second.settle();
    first
        .context()
        .update(|window, cx| first_controller.submit(window, cx));
    second
        .context()
        .update(|window, cx| second_controller.submit(window, cx));
    assert_eq!(*first_log.borrow(), ["submitted original=first"]);
    assert_eq!(*second_log.borrow(), ["submitted original=second"]);
}

#[gpui::test]
fn renaming_a_form_releases_old_explicit_controls_and_associates_new_ones(cx: &mut TestAppContext) {
    let form = FormController::new();
    let log = Log::default();
    let mut view = crate::testing::mount(cx, |_, _| ExplicitOwner {
        form: form.clone(),
        name: "shared-owner",
        value: "Ada",
        log: log.clone(),
    });
    view.settle();
    view.context().update(|window, cx| form.submit(window, cx));
    let root = view.root().clone();
    root.update(view.context(), |view, cx| {
        view.name = "renamed-owner";
        cx.notify();
    });
    view.settle();
    view.context().update(|window, cx| {
        form.submit(window, cx);
        let scope = Scope::for_window(window);
        assert!(form_of(Some(&"shared-owner".into()), &scope).is_none());
    });
    assert_eq!(
        *log.borrow(),
        ["submitted original=Ada", "submitted replacement=Ada"]
    );
}

#[gpui::test]
fn disabled_select_and_listbox_reset_in_form_order_without_submitting_hidden_values(
    cx: &mut TestAppContext,
) {
    use crate::listbox::{
        Listbox, ListboxChangeOptions, ListboxItem, ListboxOptions, ListboxValue,
        ListboxValueChangeReason, create_listbox_controller,
    };
    use crate::select::{SelectChangeOptions, SelectValueChangeReason};
    use std::cell::Cell;

    for explicit in [false, true] {
        let form = FormController::new();
        let select_api: SelectController = SelectController::new();
        let list_api = create_listbox_controller();
        let disabled = Rc::new(Cell::new(false));
        let observed = disabled.clone();
        let submit = form.clone();
        let select_control = select_api.clone();
        let list_control = list_api.clone();
        let (cx, log) = mount(cx, move |log| {
            let disabled_here = observed.get() && explicit;
            let reset_log = log.clone();
            let select_on_reset = select_control.clone();
            let list_on_reset = list_control.clone();
            let mut list_options = ListboxOptions::default();
            list_options.default_value = Some(ListboxValue::Single(Some("b".into())));
            Form::new()
                .controller(&submit)
                .on_submit(submitted(log))
                .on_reset(move |_, _| {
                    assert_eq!(select_on_reset.get_value().as_deref(), Some("c"));
                    assert_eq!(
                        list_on_reset.get_value(),
                        Some(ListboxValue::Single(Some("c".into())))
                    );
                    reset_log.borrow_mut().push("before reset".into());
                })
                .child(
                    FieldSet::new()
                        .disabled(observed.get() && !explicit)
                        .child(
                            select("select", &["a", "b", "c"])
                                .controller(&select_control)
                                .default_value("b")
                                .required(true)
                                .disabled(disabled_here),
                        )
                        .child(
                            Listbox::with_options(list_options)
                                .name("list")
                                .required(true)
                                .controller(list_control.clone())
                                .disabled(disabled_here)
                                .children(["a", "b", "c"].map(ListboxItem::new)),
                        ),
                )
        });
        cx.update(|window, cx| {
            assert!(select_api.set_value(Some("c".into()), Default::default(), window, cx));
            assert!(list_api.set_value(
                ListboxValue::Single(Some("c".into())),
                Default::default(),
                cx
            ));
        });
        disabled.set(true);
        cx.update(|window, _| window.refresh());
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(!select_api.set_value(
                Some("a".into()),
                SelectChangeOptions {
                    reason: Some(SelectValueChangeReason::Restore),
                    event: None,
                },
                window,
                cx,
            ));
            assert!(!list_api.set_value(
                ListboxValue::Single(Some("a".into())),
                ListboxChangeOptions {
                    reason: Some(ListboxValueChangeReason::Restore),
                    event: None,
                },
                cx
            ));
            for value in ["a", "c"] {
                assert!(list_api.set_value(
                    ListboxValue::Single(Some(value.into())),
                    ListboxChangeOptions {
                        reason: Some(ListboxValueChangeReason::Reset),
                        event: None,
                    },
                    cx,
                ));
            }
            form.submit(window, cx);
            form.reset(window, cx);
        });
        assert_eq!(select_api.get_value().as_deref(), Some("b"));
        assert_eq!(
            list_api.get_value(),
            Some(ListboxValue::Single(Some("b".into())))
        );

        disabled.set(false);
        cx.update(|window, _| window.refresh());
        crate::testing::settle(cx);
        cx.update(|window, cx| form.submit(window, cx));
        assert_eq!(
            *log.borrow(),
            ["submitted ", "before reset", "submitted select=b&list=b"]
        );
    }
}

#[gpui::test]
fn required_choice_groups_validate_once_and_unnamed_radios_do_not_submit(cx: &mut TestAppContext) {
    use crate::radio::{Radio, RadioGroup, create_radio_group_controller};

    let form = FormController::new();
    let submit = form.clone();
    let radio = create_radio_group_controller();
    let radio_part = radio.clone();
    let checkboxes = crate::checkbox::create_checkbox_group_controller();
    let checks_part = checkboxes.clone();
    let (cx, log) = mount(cx, move |log| {
        Form::new()
            .controller(&submit)
            .on_submit(submitted(log))
            .child(
                RadioGroup::new()
                    .required(true)
                    .controller(&radio_part)
                    .child(Radio::new("r1").disabled(true))
                    .child(Radio::new("r2")),
            )
            .child(
                CheckboxGroup::new()
                    .required(true)
                    .name("letters")
                    .controller(&checks_part)
                    .child(Checkbox::new().value("a"))
                    .child(Checkbox::new().value("b")),
            )
    });

    let submit_with_invalid_count = |window: &mut Window, cx: &mut App, expected| {
        let owner = form.0.instance().unwrap();
        let invalid = owner
            .controls
            .live()
            .into_iter()
            .filter(|control| {
                control.validates() && control.validity().has(ValidityKey::ValueMissing)
            })
            .count();
        assert_eq!(invalid, expected);
        form.submit(window, cx);
    };

    cx.update(|window, cx| submit_with_invalid_count(window, cx, 2));
    assert!(log.borrow().is_empty());
    press_space(cx);
    assert_eq!(radio.get_value().as_deref(), Some("r2"));
    cx.update(|window, cx| submit_with_invalid_count(window, cx, 1));
    assert!(log.borrow().is_empty());
    press_space(cx);
    assert_eq!(checkboxes.get_value(), [SharedString::from("a")]);
    cx.update(|window, cx| submit_with_invalid_count(window, cx, 0));
    assert_eq!(*log.borrow(), ["submitted letters=a"]);
}

fn press_space(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("space");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    cx.run_until_parked();
}

#[gpui::test]
fn form_submission_retains_native_file_paths_and_in_memory_bytes(cx: &mut TestAppContext) {
    use crate::{
        file_input::{
            FileInput, FileInputDropzone, FileInputPasteTarget, FileInputTrigger, SelectedFile,
        },
        forms::FormValue,
    };
    use std::path::PathBuf;

    let disk = SelectedFile {
        path: PathBuf::from("native-project/report.txt"),
        relative_path: Some(PathBuf::from("reports/report.txt")),
        mime_type: "text/plain".into(),
        size: 4,
    };
    let selected = disk.clone();
    let form = FormController::new();
    let captured = Rc::new(RefCell::new(None));
    let mut page = crate::testing::mount(cx, |_, _| {
        let target = form.clone();
        let received = captured.clone();
        let selected = selected.clone();
        Page(
            Box::new(move |_| {
                let received = received.clone();
                Form::new()
                    .controller(&target)
                    .on_submit(move |data, _, _| {
                        received.replace(Some(data.clone()));
                    })
                    .child(
                        FileInput::new()
                            .name("docs")
                            .default_value(vec![selected.clone()])
                            .multiple(true)
                            .child(
                                FileInputDropzone::new()
                                    .paste_target(FileInputPasteTarget::Document),
                            )
                            .child(FileInputTrigger::new().child("Files")),
                    )
                    .child(Input::new().name("docs").default_value("report"))
                    .into_any_element()
            }),
            Log::default(),
        )
    });
    page.keys("tab");
    page.context().update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem {
            entries: vec![gpui::ClipboardEntry::Image(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                vec![4, 5, 6],
            ))],
        });
    });
    page.keys("ctrl-v");
    page.context().update(|window, cx| form.submit(window, cx));
    let data = captured.borrow();
    let data = data.as_ref().unwrap();
    let entries = data.get_all("docs");
    assert_eq!(entries.len(), 3);
    assert_eq!(data.get("docs"), Some(entries[0]));
    assert_eq!(data.get("absent"), None);
    assert_eq!(entries[2], &FormValue::Text("report".into()));
    assert!(
        data.iter()
            .map(|(_, value)| value)
            .eq(entries.iter().copied())
    );
    assert_eq!(entries[0], &FormValue::File(disk));
    let FormValue::FileBytes(image) = entries[1] else {
        panic!("clipboard capture lost its in-memory payload");
    };
    assert_eq!(image.mime_type.as_ref(), "image/png");
    assert_eq!(image.bytes.as_ref(), &[4, 5, 6]);
}
