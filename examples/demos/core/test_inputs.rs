// Adapted from UI SDK's input testing example (Apache-2.0).
use super::test_confirm_button::{
    Check, Target, after_frame, click, hover, key, results, snapshot, target, type_text,
};
use crate::shared::styles;
use gpui::{App, Context, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldError, FieldLabel, ValidityKey},
    form::Form,
    input::{Input, InputController},
};
use std::{cell::Cell, rc::Rc};

const EMAIL_ERROR: &str = "Enter an email address";

fn email_error_is_described(window: &Window) -> Option<bool> {
    let tree = snapshot(window)?;
    let Some(focus) = tree["gpui_focus"].as_str() else {
        return Some(false);
    };
    let aria = &tree["nodes"][focus]["aria"];
    Some(
        aria["role"] == "TextInput"
            && aria["label"] == "Email"
            && aria["description"]
                .as_str()
                .is_some_and(|description| description.contains(EMAIL_ERROR)),
    )
}

#[derive(Default)]
struct InputTest {
    search: InputController,
    search_target: Target,
    seat: Target,
    submit: Target,
    hovered: Rc<Cell<bool>>,
    checks: Vec<Check>,
}

impl Render for InputTest {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let runner = cx.weak_entity();
        let hovered = self.hovered.clone();
        let search = self.search.clone();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                styles::button(Button::new().id("run-input-tests"), true)
                    .focus_visible(styles::search_focus)
                    .child("Run the Tests")
                    .on_click(move |_, window, cx| {
                        let runner = runner.clone();
                        window.defer(cx, move |window, cx| {
                            let Ok((search, search_target, seat, submit, hovered)) =
                                runner.update(cx, |fixture, _| {
                                    (
                                        fixture.search.clone(),
                                        fixture.search_target.clone(),
                                        fixture.seat.clone(),
                                        fixture.submit.clone(),
                                        fixture.hovered.clone(),
                                    )
                                })
                            else {
                                return;
                            };
                            search.clear(Default::default(), window, cx);
                            if let Some(at) = search_target.get() {
                                click(window, cx, at);
                            }
                            search.focus(window, cx);
                            after_frame(window, move |window, cx| {
                                type_text(window, cx, "pear");
                                after_frame(window, move |window, cx| {
                                    let typed = search.get_value().as_ref() == "pear";
                                    key(window, cx, "escape");
                                    after_frame(window, move |window, cx| {
                                        let cleared = search.get_value().is_empty();
                                        hovered.set(false);
                                        if let Some(at) = seat.get() {
                                            hover(window, cx, at);
                                        }
                                        after_frame(window, move |window, cx| {
                                            let hovered_seat = hovered.get();
                                            if let Some(at) = submit.get() {
                                                click(window, cx, at);
                                            }
                                            after_frame(window, move |window, cx| {
                                                let announced = email_error_is_described(window);
                                                let _ = runner.update(cx, |fixture, cx| {
                                                    fixture.checks = vec![
                                                        ("Typing sets the query", Some(typed)),
                                                        ("Escape clears it", Some(cleared)),
                                                        (
                                                            "Hovering a seat marks it",
                                                            Some(hovered_seat),
                                                        ),
                                                        ("An empty email is announced", announced),
                                                    ];
                                                    cx.notify();
                                                });
                                            });
                                        });
                                    });
                                });
                            });
                        });
                    }),
            )
            .when(!self.checks.is_empty(), |fixture| {
                fixture.child(results(&self.checks))
            })
            .child(
                div()
                    .id("search-fixture")
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            search.clear(Default::default(), window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    })
                    .child(target(
                        Input::new()
                            .id("test-input-search")
                            .controller(&self.search)
                            .aria_label("Search")
                            .placeholder("Search")
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.input_edge)
                            .focus_visible(styles::search_focus),
                        self.search_target.clone(),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("seat-a1")
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .p_2()
                            .hover(move |style| style.bg(colors.surface_2))
                            .child("Seat A1"),
                    )
                    .child(target(
                        div()
                            .id("seat-a2")
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .p_2()
                            .hover(move |style| style.bg(colors.surface_2))
                            .on_hover(move |over, _, _| hovered.set(*over))
                            .child("Seat A2"),
                        self.seat.clone(),
                    )),
            )
            .child(
                Form::new()
                    .id("test-signup")
                    .on_submit(|_, _, _| crate::shared::log("Unexpected empty sign-up"))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        Field::new()
                            .name("email")
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(styles::field_label(FieldLabel::new()).child("Email"))
                            .child(
                                Input::new()
                                    .id("test-input-email")
                                    .required(true)
                                    .p_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(colors.input_edge)
                                    .focus_visible(styles::search_focus),
                            )
                            .child(
                                styles::field_error(FieldError::new())
                                    .r#match(ValidityKey::ValueMissing)
                                    .child(EMAIL_ERROR),
                            ),
                    )
                    .child(target(
                        styles::button(Button::new().r#type(ButtonType::Submit), true)
                            .focus_visible(styles::search_focus)
                            .child("Subscribe"),
                        self.submit.clone(),
                    )),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("input-test", cx, |_, _| InputTest::default())
}
