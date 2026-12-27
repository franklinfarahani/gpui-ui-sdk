// Adapted from UI SDK's sign-in code example (Apache-2.0).
use super::hint_fields::{button, field_with_input, submit, text};
use crate::shared::styles;
use gpui::{
    App, Context, EntityInputHandler, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, accesskit::Role, div, prelude::*,
};
use gpui_ui_sdk::{
    field::FieldError,
    focus::keep_focus,
    form::Form,
    forms::{EnterKeyHint, InputHintKind},
    input::{Input, InputController},
};

const CODE_LENGTH: usize = 6;
const CODE_ERROR: &str = "Enter the 6 digits from the message.";

fn valid_code(code: &str) -> bool {
    code.len() == CODE_LENGTH && code.bytes().all(|c| c.is_ascii_digit())
}

fn byte_at_utf16_limit(text: &str, limit: usize) -> usize {
    let mut units = 0;
    for (index, character) in text.char_indices() {
        units += character.len_utf16();
        if units > limit {
            return index;
        }
    }
    text.len()
}

fn code_input(input: Input, controller: InputController, view: gpui::WeakEntity<SignIn>) -> Input {
    input
        .controller(&controller)
        .on_value_change(move |raw, details, window, cx| {
            let overflow = raw.encode_utf16().count().saturating_sub(CODE_LENGTH);
            if overflow == 0 {
                let _ = view.update(cx, |this, cx| {
                    if this.submitted {
                        cx.notify();
                    }
                });
                return;
            }
            let Some(editor) = controller.editor() else {
                return;
            };
            editor.update(cx, |editor, cx| {
                if editor.is_composing() || editor.value() != raw.as_ref() {
                    return;
                }
                let Some(selection) = editor.selected_text_range(false, window, cx) else {
                    return;
                };
                // Remove excess insertion before the caret, preserving the suffix.
                let caret = selection.range.end;
                let end = byte_at_utf16_limit(raw, caret);
                let start = byte_at_utf16_limit(raw, caret.saturating_sub(overflow));
                let prefix = &raw[..start];
                let value = format!("{prefix}{}", &raw[end..]);
                let caret = prefix.encode_utf16().count();
                details.cancel();
                editor.set_controlled_value(Some(&value), cx);
                editor.set_controlled_value(None, cx);
                editor.set_selected_text_range(caret..caret, window, cx);
            });
        })
}

#[derive(PartialEq, Eq)]
enum Step {
    Phone,
    Code,
    Done,
}

struct SignIn {
    step: Step,
    phone: SharedString,
    submitted: bool,
    phone_input: InputController,
    code_input: InputController,
    signed_in: FocusHandle,
}

impl SignIn {
    fn show(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.submitted = false;
        match self.step {
            Step::Phone | Step::Code => {
                let input = if self.step == Step::Phone {
                    self.phone_input.clone()
                } else {
                    self.code_input.clone()
                };
                keep_focus(
                    move |_, cx| Some(input.editor()?.read(cx).focus_handle(cx)),
                    window,
                    cx,
                );
            }
            Step::Done => {
                let target = self.signed_in.clone();
                keep_focus(move |_, _| Some(target.clone()), window, cx);
            }
        }
        cx.notify();
    }
}

impl Render for SignIn {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let back = view.clone();
        let code_view = view.clone();
        styles::stack().child(match self.step {
            Step::Phone => Form::new()
                .id("get-code")
                .flex()
                .flex_col()
                .gap_2()
                .on_submit(move |data, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.phone = text(data, "phone");
                        this.show(Step::Code, window, cx);
                    });
                })
                .child("Sign in")
                .child(field_with_input(
                    "Phone number",
                    "phone",
                    "555 0142",
                    InputHintKind::Tel,
                    Some(EnterKeyHint::Go),
                    true,
                    |input| {
                        input
                            .default_value(self.phone.clone())
                            .controller(&self.phone_input)
                    },
                ))
                .child("We'll text you a code to sign in.")
                .child(submit("Send Code"))
                .into_any_element(),
            Step::Code => Form::new()
                .id("verify-code")
                .flex()
                .flex_col()
                .gap_2()
                .no_validate(true)
                .on_submit(move |data, window, cx| {
                    let code = text(data, "code");
                    let _ = view.update(cx, |this, cx| {
                        if valid_code(&code) {
                            this.show(Step::Done, window, cx);
                        } else {
                            this.submitted = true;
                            this.code_input.focus(window, cx);
                            cx.notify();
                        }
                    });
                })
                .child("Enter your code")
                .child(
                    field_with_input(
                        "Verification code",
                        "code",
                        "000000",
                        InputHintKind::OneTimeCode,
                        Some(EnterKeyHint::Done),
                        true,
                        |input| code_input(input, self.code_input.clone(), code_view),
                    )
                    .invalid(self.submitted && !valid_code(&self.code_input.get_value()))
                    .child(
                        FieldError::new()
                            .child(CODE_ERROR)
                            .render(|props, _, _, _| {
                                div()
                                    .id("verify-error")
                                    .role(Role::Status)
                                    .aria_label(CODE_ERROR)
                                    .child(props.apply(div()))
                            }),
                    ),
                )
                .child(format!("We sent 6 digits to {}.", self.phone))
                .child(submit("Verify"))
                .child(button("Use a Different Number", move |window, cx| {
                    let _ = back.update(cx, |this, cx| this.show(Step::Phone, window, cx));
                }))
                .into_any_element(),
            Step::Done => styles::stack()
                .child(
                    div()
                        .id("signed-in")
                        .role(Role::Heading)
                        .track_focus(&self.signed_in)
                        .aria_label("You're signed in")
                        .child("You're signed in"),
                )
                .child("Welcome back.")
                .child(button("Sign Out", move |window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.phone = SharedString::default();
                        this.show(Step::Phone, window, cx);
                    });
                }))
                .into_any_element(),
        })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| SignIn {
        step: Step::Phone,
        phone: SharedString::default(),
        submitted: false,
        phone_input: InputController::default(),
        code_input: InputController::default(),
        signed_in: cx.focus_handle().tab_stop(false),
    })
}
