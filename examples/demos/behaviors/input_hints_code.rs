// Adapted from UI SDK's sign-in code example (Apache-2.0).
use super::hint_fields::{button, field, submit, text};
use crate::shared::styles;
use gpui::{
    App, Context, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    accesskit::Role, div, prelude::*,
};
use gpui_ui_sdk::{
    form::Form,
    forms::{EnterKeyHint, InputHintKind},
};

#[derive(Default, PartialEq, Eq)]
enum Step {
    #[default]
    Phone,
    Code,
    Done,
}

#[derive(Default)]
struct SignIn {
    step: Step,
    phone: SharedString,
    invalid: bool,
}

impl Render for SignIn {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let back = view.clone();
        styles::stack().child(match self.step {
            Step::Phone => Form::new()
                .id("get-code")
                .flex()
                .flex_col()
                .gap_2()
                .on_submit(move |data, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.phone = text(data, "phone");
                        this.step = Step::Code;
                        this.invalid = false;
                        cx.notify();
                    });
                })
                .child("Sign in")
                .child(field(
                    "Phone number",
                    "phone",
                    "555 0142",
                    InputHintKind::Tel,
                    Some(EnterKeyHint::Go),
                    true,
                ))
                .child("We'll text you a code to sign in.")
                .child(submit("Send Code"))
                .into_any_element(),
            Step::Code => Form::new()
                .id("verify-code")
                .flex()
                .flex_col()
                .gap_2()
                .on_submit(move |data, _, cx| {
                    let code = text(data, "code");
                    let _ = view.update(cx, |this, cx| {
                        this.invalid = code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit());
                        if !this.invalid {
                            this.step = Step::Done;
                        }
                        cx.notify();
                    });
                })
                .child("Enter your code")
                .child(field(
                    "Verification code",
                    "code",
                    "000000",
                    InputHintKind::OneTimeCode,
                    Some(EnterKeyHint::Done),
                    true,
                ))
                .child(format!("We sent 6 digits to {}.", self.phone))
                .when(self.invalid, |form| {
                    form.child(
                        div()
                            .id("verify-error")
                            .role(Role::Status)
                            .aria_label("Enter the 6 digits from the message.")
                            .child("Enter the 6 digits from the message."),
                    )
                })
                .child(submit("Verify"))
                .child(button("Use a Different Number", move |_, cx| {
                    let _ = back.update(cx, |this, cx| {
                        this.step = Step::Phone;
                        cx.notify();
                    });
                }))
                .into_any_element(),
            Step::Done => styles::stack()
                .child(
                    div()
                        .id("signed-in")
                        .role(Role::Status)
                        .aria_label("You're signed in")
                        .child("You're signed in"),
                )
                .child("Welcome back.")
                .child(button("Sign Out", move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        *this = Self::default();
                        cx.notify();
                    });
                }))
                .into_any_element(),
        })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| SignIn::default())
}
