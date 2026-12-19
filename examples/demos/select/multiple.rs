use crate::shared::{
    log,
    styles::{self, check_icon, trigger_icon},
};
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};
use serde_json::json;

const LANGUAGES: [(&str, &str); 6] = [
    ("en", "English"),
    ("fr", "French"),
    ("de", "German"),
    ("ja", "Japanese"),
    ("pt", "Portuguese"),
    ("es", "Spanish"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Languages"))
        .child(
            Select::new()
                .multiple()
                .default_value(["en", "ja"])
                .placeholder("Select languages")
                .on_value_change(|value, _, _, _| {
                    let value: Vec<&str> = value.iter().map(|value| value.as_ref()).collect();
                    log(format!("value: {}", json!(value)))
                })
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value).with_state(
                            |value, state| {
                                let count = state.labels.len();
                                value.child(if state.placeholder {
                                    SharedString::from("Select languages")
                                } else if count > 2 {
                                    format!("{} and {} more", state.labels[0], count - 1).into()
                                } else {
                                    state.label.clone()
                                })
                            },
                        ))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(LANGUAGES.map(|(value, label)| {
                            SelectItem::new(value).map(styles::item).child(label).child(
                                SelectItemIndicator::new()
                                    .map(styles::item_indicator)
                                    .child(check_icon()),
                            )
                        })),
                ),
        )
}
