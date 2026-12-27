// Adapted from UI SDK's contact-and-shipping hints example (Apache-2.0).
use super::hint_fields::{button, field_with_input, submit, text};
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, Focusable, Render, Role, SharedString, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    field::{Field, FieldGroup, FieldLabel, FieldSet, FieldSetLegend},
    focus::keep_focus,
    form::Form,
    forms::{EnterKeyHint, InputHintKind, InputHintOptions, input_hints},
    input::{InputController, Textarea},
};

struct Delivery {
    address: [SharedString; 7],
    saved: bool,
    full_name: InputController,
    heading: FocusHandle,
}

impl Render for Delivery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let change = cx.weak_entity();
        let [name, email, phone, street, city, postal, notes] = self.address.clone();
        styles::stack().child(if self.saved {
            let locality = format!("{city}, {postal}");
            let contact = if phone.is_empty() {
                email
            } else {
                SharedString::from(format!("{email} · {phone}"))
            };
            styles::stack()
                .child(
                    div()
                        .id("delivery-saved")
                        .role(Role::Heading)
                        .track_focus(&self.heading)
                        .aria_label("Delivering to")
                        .child("Delivering to"),
                )
                .child(
                    div()
                        .id("saved-address")
                        .role(Role::Group)
                        .aria_label(format!("{name} · {street} · {locality}"))
                        .flex()
                        .flex_col()
                        .child(name)
                        .child(street)
                        .child(locality),
                )
                .child(
                    div()
                        .id("saved-contact")
                        .role(Role::Status)
                        .aria_label(contact.clone())
                        .child(contact),
                )
                .children((!notes.is_empty()).then(|| {
                    let notes = format!("“{notes}”");
                    div()
                        .id("saved-notes")
                        .role(Role::Status)
                        .aria_label(notes.clone())
                        .child(notes)
                }))
                .child(button("Edit Address", move |window, cx| {
                    let _ = change.update(cx, |this, cx| {
                        this.saved = false;
                        let full_name = this.full_name.clone();
                        keep_focus(
                            move |_, cx| Some(full_name.editor()?.read(cx).focus_handle(cx)),
                            window,
                            cx,
                        );
                        cx.notify();
                    });
                }))
                .into_any_element()
        } else {
            let full_name = self.full_name.clone();
            let [name, email, phone, street, city, postal] = [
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
            .map(|(label, key, placeholder, kind, initial, required)| {
                let full_name = full_name.clone();
                field_with_input(
                    label,
                    key,
                    placeholder,
                    kind,
                    None,
                    required,
                    move |input| {
                        let input = input.default_value(initial);
                        match key {
                            "name" => input.controller(&full_name),
                            "street" => input.auto_complete("address-line1"),
                            "city" => input.auto_complete("address-level2"),
                            _ => input,
                        }
                    },
                )
            });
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
                .child(
                    FieldSet::new()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(FieldSetLegend::new().child("Contact"))
                        .child(
                            FieldGroup::new()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .children([name, email, phone]),
                        ),
                )
                .child(
                    FieldSet::new()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(FieldSetLegend::new().child("Shipping address"))
                        .child(
                            FieldGroup::new()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(street)
                                .child(
                                    div().flex().flex_wrap().gap_2().children(
                                        [city, postal].map(|field| {
                                            div().flex_1().min_w(px(96.)).child(field)
                                        }),
                                    ),
                                )
                                .child(
                                    Field::new()
                                        .map(styles::field)
                                        .child(
                                            FieldLabel::new()
                                                .map(styles::field_label)
                                                .child("Delivery notes"),
                                        )
                                        .child(
                                            Textarea::new()
                                                .name("notes")
                                                .default_value(notes)
                                                .aria_description(format!(
                                                    "Return: {:?}",
                                                    notes_hint
                                                        .enter_key_hint
                                                        .unwrap_or(EnterKeyHint::Enter)
                                                ))
                                                .placeholder("Leave it by the side gate.")
                                                .w_full()
                                                .border_1()
                                                .border_color(colors.line)
                                                .h_16(),
                                        ),
                                ),
                        ),
                )
                .child(submit("Save Address"))
                .on_submit(move |data, window, cx| {
                    let _ = change.update(cx, |this, cx| {
                        this.address = [
                            "name", "email", "phone", "street", "city", "postal", "notes",
                        ]
                        .map(|key| text(data, key));
                        this.saved = true;
                        let heading = this.heading.clone();
                        keep_focus(move |_, _| Some(heading.clone()), window, cx);
                        cx.notify();
                    });
                })
                .into_any_element()
        })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Delivery {
        address: Default::default(),
        saved: false,
        full_name: InputController::default(),
        heading: cx.focus_handle().tab_stop(false),
    })
}
