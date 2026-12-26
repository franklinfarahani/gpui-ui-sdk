// Adapted from UI SDK's checkout input hints example (Apache-2.0).
use super::hint_fields::{button, field, submit, text};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    form::Form,
    forms::{EnterKeyHint, InputHintKind},
};

#[derive(Default)]
struct Checkout {
    receipt: Option<SharedString>,
    error: Option<&'static str>,
}

fn digits(text: &str) -> usize {
    text.bytes().filter(u8::is_ascii_digit).count()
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
                styles::stack()
                    .child(
                        div()
                            .id("payment-received")
                            .role(gpui::Role::Status)
                            .aria_label("Payment received")
                            .child("Payment received"),
                    )
                    .child(format!("We sent a receipt to {receipt}."))
                    .child(button("Start Over", move |_, cx| {
                        let _ = view.update(cx, |this, cx| {
                            *this = Self::default();
                            cx.notify();
                        });
                    }))
                    .into_any_element()
            } else {
                Form::new()
                    .id("payment")
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(field(
                        "Email",
                        "email",
                        "robin@example.com",
                        InputHintKind::Email,
                        Some(EnterKeyHint::Next),
                        true,
                    ))
                    .child(field(
                        "Card number",
                        "card",
                        "1234 1234 1234 1234",
                        InputHintKind::Numeric,
                        Some(EnterKeyHint::Next),
                        true,
                    ))
                    .child(field(
                        "Expiry",
                        "expiry",
                        "MM / YY",
                        InputHintKind::Numeric,
                        Some(EnterKeyHint::Next),
                        true,
                    ))
                    .child(field(
                        "Security code",
                        "code",
                        "123",
                        InputHintKind::Numeric,
                        Some(EnterKeyHint::Next),
                        true,
                    ))
                    .child(field(
                        "Postal code",
                        "postal",
                        "A1B 2C3",
                        InputHintKind::PostalCode,
                        Some(EnterKeyHint::Done),
                        true,
                    ))
                    .children(self.error.map(|message| {
                        div()
                            .id("payment-error")
                            .role(gpui::Role::Status)
                            .aria_label(message)
                            .child(message)
                    }))
                    .child(submit("Pay $48.00"))
                    .on_submit(move |data, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.error = if digits(&text(data, "card")) != 16 {
                                Some("Enter the 16 digits on the card.")
                            } else if digits(&text(data, "expiry")) != 4 {
                                Some("Enter the expiry month and year.")
                            } else if !matches!(digits(&text(data, "code")), 3 | 4) {
                                Some("Enter the security code.")
                            } else {
                                None
                            };
                            if this.error.is_none() {
                                this.receipt = Some(text(data, "email"));
                            }
                            cx.notify();
                        });
                    })
                    .into_any_element()
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Checkout::default())
}
