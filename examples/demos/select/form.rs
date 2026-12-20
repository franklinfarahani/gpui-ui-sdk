use crate::shared::{
    log,
    styles::{self, check_icon, row, stack, trigger_icon},
};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldLabel},
    form::Form,
    select::*,
};

const COUNTRIES: [(&str, &str); 8] = [
    ("au", "Australia"),
    ("br", "Brazil"),
    ("ca", "Canada"),
    ("fr", "France"),
    ("de", "Germany"),
    ("jp", "Japan"),
    ("es", "Spain"),
    ("se", "Sweden"),
];

const TOPICS: [&str; 5] = ["Design", "Engineering", "Marketing", "Research", "Sales"];

const FREQUENCIES: [&str; 3] = ["Daily", "Weekly", "Monthly"];

fn trigger() -> SelectTrigger {
    SelectTrigger::new()
        .map(styles::trigger)
        .child(SelectValue::new().map(styles::value))
        .child(trigger_icon())
}

fn content<'a>(items: impl IntoIterator<Item = (&'a str, &'a str)>) -> SelectContent {
    SelectContent::new()
        .map(styles::content)
        .children(items.into_iter().map(|(value, label)| {
            SelectItem::new(value.to_owned())
                .map(styles::item)
                .child(label.to_owned())
                .child(
                    SelectItemIndicator::new()
                        .map(styles::item_indicator)
                        .child(check_icon()),
                )
        }))
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    stack()
        .child(
            Form::new()
                .id("select-newsletter")
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
                .on_submit(|data, _, _| {
                    let entries: Vec<_> = data
                        .iter()
                        .map(|(name, value)| format!("{name}={value}"))
                        .collect();
                    log(format!("Submitted {}", entries.join("&")))
                })
                .child(
                    Field::new()
                        .map(styles::field)
                        .child(FieldLabel::new().map(styles::field_label).child("Country"))
                        .child(
                            Select::new()
                                .name("country")
                                .auto_complete("country")
                                .required(true)
                                .placeholder("Select a country")
                                .child(trigger())
                                .child(content(COUNTRIES)),
                        ),
                )
                .child(
                    Field::new()
                        .map(styles::field)
                        .child(FieldLabel::new().map(styles::field_label).child("Topics"))
                        .child(
                            Select::new()
                                .multiple()
                                .name("topics")
                                .default_value(["Design"])
                                .child(trigger())
                                .child(content(TOPICS.map(|topic| (topic, topic)))),
                        ),
                ),
        )
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Frequency"))
                .child(
                    Select::new()
                        .name("frequency")
                        .form("select-newsletter")
                        .default_value("Weekly")
                        .child(trigger())
                        .child(content(FREQUENCIES.map(|frequency| (frequency, frequency)))),
                ),
        )
        .child(
            row()
                .child(
                    Button::new()
                        .r#type(ButtonType::Submit)
                        .form("select-newsletter")
                        .map(|button| styles::button(button, true))
                        .child("Save"),
                )
                .child(
                    Button::new()
                        .r#type(ButtonType::Reset)
                        .form("select-newsletter")
                        .map(|button| styles::button(button, false))
                        .child("Reset"),
                ),
        )
}
