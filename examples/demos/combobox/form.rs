use super::{
    multi,
    variant::{countries, search_parts},
};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    combobox::{Combobox, ComboboxOptions, ComboboxSelection},
    field::{Field, FieldDescription, FieldError, FieldLabel, ValidityKey},
    form::Form,
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let country = window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().required(true).items(countries());
        options.placeholder = Some("Search countries…".into());
        let mut parts = search_parts("", Some("Show countries"));
        parts.empty = Some(Rc::new(|_| div().p_2().child("No countries found.")));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo
    });
    let interests = multi::control("Interests", window, cx, |options, _, _, _| {
        options.placeholder = Some("Add interests…".into());
        options.items = ["Design", "Engineering", "Marketing", "Research", "Sales"]
            .into_iter()
            .map(|value| ListItem::new(value, value).into())
            .collect();
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Design".into()]));
    });
    Form::new()
        .flex()
        .flex_col()
        .gap_3()
        .on_submit(|data, _, _| {
            let entries = data
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>();
            log(format!("Submitted {}", entries.join("&")));
        })
        .child(
            Field::new()
                .name("country")
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Country"))
                .child(Combobox::bind(&country))
                .child(
                    FieldDescription::new()
                        .text_sm()
                        .child("Where we ship your order."),
                )
                .child(
                    FieldError::new()
                        .r#match(ValidityKey::ValueMissing)
                        .text_color(styles::colors().danger)
                        .child("Choose a country."),
                ),
        )
        .child(
            Field::new()
                .name("interests")
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Interests"))
                .child(interests),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new()
                        .r#type(ButtonType::Submit)
                        .map(|button| styles::button(button, true))
                        .child("Submit"),
                )
                .child(
                    Button::new()
                        .r#type(ButtonType::Reset)
                        .map(|button| styles::button(button, false))
                        .child("Reset"),
                ),
        )
}
