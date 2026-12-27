// Adapted from UI SDK's checkout input hints example (Apache-2.0).
use super::hint_fields::{button, field_with_input, submit, text};
use crate::shared::styles;
use gpui::{
    App, Context, EntityInputHandler, FocusHandle, Focusable, KeyDownEvent, Render, Role,
    SharedString, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::keep_focus,
    form::Form,
    forms::{EnterKeyHint, InputHintKind},
    input::{Input, InputController},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
enum Mask {
    Card,
    Expiry,
    Code,
}

impl Mask {
    fn autocomplete(self) -> &'static str {
        match self {
            Self::Card => "cc-number",
            Self::Expiry => "cc-exp",
            Self::Code => "cc-csc",
        }
    }

    fn bind(self, input: Input, controller: InputController, forward: Rc<Cell<bool>>) -> Input {
        input
            .auto_complete(self.autocomplete())
            .on_value_change(move |raw, details, window, cx| {
                let Some(editor) = controller.editor() else {
                    return;
                };
                let delete = forward.replace(false) && raw.len() < controller.get_value().len();
                editor.update(cx, |editor, cx| {
                    if editor.is_composing() || editor.value() != raw.as_ref() {
                        return;
                    }
                    let Some(selection) = editor.selected_text_range(false, window, cx) else {
                        return;
                    };
                    let (value, caret) = self.group(raw, selection.range.start, delete);
                    if value != raw.as_ref() {
                        // Only the corrected value should reach the form through its editor observer.
                        details.cancel();
                        editor.set_controlled_value(Some(&value), cx);
                        editor.set_controlled_value(None, cx);
                    }
                    editor.set_selected_text_range(caret..caret, window, cx);
                });
            })
    }

    // Map the native UTF-16 caret by the number of preceding ASCII digits.
    // The formatted result contains only ASCII, so its byte and UTF-16 offsets agree.
    fn group(self, raw: &str, start: usize, forward: bool) -> (String, usize) {
        let (limit, size, separator) = match self {
            Self::Card => (16, 4, " "),
            Self::Expiry => (4, 2, " / "),
            Self::Code => (4, 4, ""),
        };
        let before = raw
            .encode_utf16()
            .take(start)
            .filter(|c| (48..=57).contains(c))
            .count();
        let mut value = String::new();
        let mut caret = 0;
        for (index, digit) in raw
            .bytes()
            .filter(u8::is_ascii_digit)
            .take(limit)
            .enumerate()
        {
            if index > 0 && index % size == 0 {
                value.push_str(separator);
                if forward && index == before {
                    caret = value.len();
                }
            }
            value.push(char::from(digit));
            if index < before {
                caret = value.len();
            }
        }
        (value, caret)
    }
}

struct Checkout {
    fields: [InputController; 5],
    thanks: FocusHandle,
    forward: Rc<Cell<bool>>,
    receipt: Option<SharedString>,
    error: Option<&'static str>,
}

impl Checkout {
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.forward.set(event.keystroke.key == "delete");
        if event.keystroke.key != "enter" || window.default_prevented() {
            return;
        }
        for pair in self.fields.windows(2) {
            if let Some(editor) = pair[0].editor()
                && editor.read(cx).focus_handle(cx).is_focused(window)
                && !editor.read(cx).is_composing()
            {
                window.prevent_default();
                cx.stop_propagation();
                pair[1].focus(window, cx);
                return;
            }
        }
    }

    fn payment(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let fields = [
            (
                "Email",
                "email",
                "robin@example.com",
                InputHintKind::Email,
                None,
            ),
            (
                "Card number",
                "card",
                "1234 1234 1234 1234",
                InputHintKind::Numeric,
                Some(Mask::Card),
            ),
            (
                "Expiry",
                "expiry",
                "MM / YY",
                InputHintKind::Numeric,
                Some(Mask::Expiry),
            ),
            (
                "Security code",
                "code",
                "123",
                InputHintKind::Numeric,
                Some(Mask::Code),
            ),
            (
                "Postal code",
                "postal",
                "A1B 2C3",
                InputHintKind::PostalCode,
                None,
            ),
        ];
        let [email, card, expiry, code, postal] = std::array::from_fn(|index| {
            let (label, name, placeholder, kind, mask) = fields[index];
            let enter = if index + 1 == fields.len() {
                EnterKeyHint::Done
            } else {
                EnterKeyHint::Next
            };
            let controller = self.fields[index].clone();
            let forward = self.forward.clone();
            field_with_input(
                label,
                name,
                placeholder,
                kind,
                Some(enter),
                true,
                move |input| {
                    let input = input.controller(&controller);
                    match mask {
                        Some(mask) => mask.bind(input, controller, forward),
                        None => input,
                    }
                },
            )
        });
        div().capture_key_down(cx.listener(Self::key_down)).child(
            Form::new()
                .id("payment")
                .flex()
                .flex_col()
                .gap_2()
                .child(email)
                .child(card)
                .child(div().flex().flex_wrap().gap_2().children(
                    [expiry, code, postal].map(|field| div().flex_1().min_w(px(88.)).child(field)),
                ))
                .children(self.error.map(|message| {
                    div()
                        .id("payment-error")
                        .role(Role::Status)
                        .aria_label(message)
                        .child(message)
                }))
                .child(submit("Pay $48.00"))
                .on_submit(move |data, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        let error = if text(data, "card").len() != 19 {
                            Some((1, "Enter the 16 digits on the card."))
                        } else if text(data, "expiry").len() != 7 {
                            Some((2, "Enter the expiry month and year."))
                        } else if !matches!(text(data, "code").len(), 3 | 4) {
                            Some((3, "Enter the security code."))
                        } else {
                            None
                        };
                        this.error = error.map(|(_, message)| message);
                        if let Some((index, _)) = error {
                            this.fields[index].focus(window, cx);
                        } else {
                            this.receipt = Some(text(data, "email"));
                            let thanks = this.thanks.clone();
                            keep_focus(move |_, _| Some(thanks.clone()), window, cx);
                        }
                        cx.notify();
                    });
                }),
        )
    }
}

impl Render for Checkout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let summary = styles::stack()
            .child("Order summary")
            .child("Linen apron · $32.00")
            .child("Oak spoons · $16.00")
            .child("Shipping · Free")
            .child("Total · $48.00");
        styles::stack()
            .child(summary)
            .child(if let Some(receipt) = &self.receipt {
                let message = SharedString::from(format!("We sent a receipt to {receipt}."));
                styles::stack()
                    .child(
                        div()
                            .id("payment-received")
                            .role(Role::Heading)
                            .track_focus(&self.thanks)
                            .aria_label("Payment received")
                            .child("Payment received"),
                    )
                    .child(
                        div()
                            .id("receipt")
                            .role(Role::Status)
                            .aria_label(message.clone())
                            .child(message),
                    )
                    .child(button("Start Over", move |window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.receipt = None;
                            let email = this.fields[0].clone();
                            keep_focus(
                                move |_, cx| Some(email.editor()?.read(cx).focus_handle(cx)),
                                window,
                                cx,
                            );
                            cx.notify();
                        });
                    }))
                    .into_any_element()
            } else {
                self.payment(cx).into_any_element()
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Checkout {
        fields: Default::default(),
        thanks: cx.focus_handle().tab_stop(false),
        forward: Rc::default(),
        receipt: None,
        error: None,
    })
}
