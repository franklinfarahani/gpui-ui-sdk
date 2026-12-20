use super::*;
use crate::{
    button::{Button, ButtonType},
    checkbox::{Checkbox, CheckboxGroup, CheckboxIndicator},
    field::{Field, FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet},
    forms::CheckedState,
    input::{Input, InputClear, InputGroup, InputType},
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
            .kind(kind)
            .form("news")
            .w(px(40.))
            .h(px(20.))
            .child(tag),
    )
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

    cx.update(|window, cx| country.set_value(Some("au".into()), window, cx));
    cx.update(|window, cx| frequency.set_value(Some("Daily".into()), window, cx));
    cx.run_until_parked();
    assert!(!shows(cx, "country-error"), "a valid value hides the error");
    click(cx, "save");
    assert_eq!(
        *log.borrow(),
        ["submitted country=au&topics=Design&frequency=Daily"]
    );

    click(cx, "reset");
    assert_eq!(country.value(), None);
    assert_eq!(frequency.value(), Some("Weekly".into()));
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
                            .kind(InputType::Email)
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
                        FieldError::new().matches(ValidityKey::ValueMissing),
                    ))
                    .child(error(
                        "mismatch",
                        FieldError::new().matches(ValidityKey::TypeMismatch),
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
                    .child(FieldLegend::new().child("Shipping"))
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
                    .child(InputClear::new().size(px(10.)).child("x")),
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
