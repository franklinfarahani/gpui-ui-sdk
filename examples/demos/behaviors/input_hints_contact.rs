// Adapted from UI SDK's contact-and-shipping hints example (Apache-2.0).
use super::hint_fields::{button, field_with_initial, submit, text};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    form::Form,
    forms::{EnterKeyHint, InputHintKind, InputHintOptions, input_hints},
    input::Textarea,
};

#[derive(Default)]
struct Delivery {
    address: Option<[SharedString; 7]>,
    saved: bool,
}

impl Render for Delivery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let change = cx.weak_entity();
        let [name, email, phone, street, city, postal, notes] =
            self.address.clone().unwrap_or_default();
        styles::stack().child(if self.saved {
            styles::stack()
                .child(
                    div()
                        .id("delivery-saved")
                        .role(gpui::Role::Status)
                        .aria_label("Delivering to")
                        .child("Delivering to"),
                )
                .child(name)
                .child(street)
                .child(format!("{city}, {postal}"))
                .child(format!("{email} · {phone}"))
                .children((!notes.is_empty()).then(|| format!("“{notes}”")))
                .child(button("Edit Address", move |_, cx| {
                    let _ = change.update(cx, |this, cx| {
                        this.saved = false;
                        cx.notify();
                    });
                }))
                .into_any_element()
        } else {
            let notes_hint = input_hints(
                InputHintKind::Message,
                InputHintOptions {
                    enter: Some(EnterKeyHint::Enter),
                },
            );
            Form::new()
                .id("delivery-details")
                .flex()
                .flex_col()
                .gap_2()
                .child("Delivery details")
                .children(
                    [
                        (
                            "Full name",
                            "name",
                            "Robin Hale",
                            InputHintKind::Name,
                            name,
                            true,
                        ),
                        (
                            "Email",
                            "email",
                            "robin@example.com",
                            InputHintKind::Email,
                            email,
                            true,
                        ),
                        (
                            "Phone",
                            "phone",
                            "555 0142",
                            InputHintKind::Tel,
                            phone,
                            false,
                        ),
                        (
                            "Street address",
                            "street",
                            "12 Orchard Lane",
                            InputHintKind::Name,
                            street,
                            true,
                        ),
                        (
                            "City",
                            "city",
                            "Maple Hill",
                            InputHintKind::Name,
                            city,
                            true,
                        ),
                        (
                            "Postal code",
                            "postal",
                            "A1B 2C3",
                            InputHintKind::PostalCode,
                            postal,
                            true,
                        ),
                    ]
                    .map(
                        |(label, key, placeholder, kind, initial, required)| {
                            field_with_initial(
                                label,
                                key,
                                placeholder,
                                kind,
                                None,
                                required,
                                initial,
                            )
                        },
                    ),
                )
                .child(
                    Field::new()
                        .child(FieldLabel::new().child("Delivery notes"))
                        .child(
                            Textarea::new()
                                .name("notes")
                                .default_value(notes)
                                .aria_description(format!(
                                    "Return: {:?}",
                                    notes_hint.enter_key_hint.unwrap_or(EnterKeyHint::Enter)
                                ))
                                .placeholder("Leave it by the side gate.")
                                .border_1()
                                .border_color(colors.line)
                                .h_16(),
                        ),
                )
                .child(submit("Save Address"))
                .on_submit(move |data, _, cx| {
                    let _ = change.update(cx, |this, cx| {
                        this.address = Some(
                            [
                                "name", "email", "phone", "street", "city", "postal", "notes",
                            ]
                            .map(|key| text(data, key)),
                        );
                        this.saved = true;
                        cx.notify();
                    });
                })
                .into_any_element()
        })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Delivery::default())
}
