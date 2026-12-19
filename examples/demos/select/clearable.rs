use crate::shared::{
    log,
    styles::{self, check_icon, row, trigger_icon, x_icon},
};
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};
use serde_json::json;

const PEOPLE: [(&str, &str); 5] = [
    ("hollis", "Hollis Grant"),
    ("ines", "Inès Moreau"),
    ("kofi", "Kofi Mensah"),
    ("wren", "Wren Takahashi"),
    ("tomasz", "Tomasz Wójcik"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Assignee"))
        .child(
            Select::new()
                .default_value("ines")
                .placeholder("Unassigned")
                .on_value_change(|value, details, _, _| {
                    let value = json!(value.as_deref());
                    log(format!("value: {value} ({})", details.reason.as_str()))
                })
                .child(
                    row()
                        .relative()
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value).pr(px(28.)))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectClear::new()
                                .map(styles::clear)
                                .aria_label("Clear assignee")
                                .child(x_icon()),
                        ),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(PEOPLE.map(|(value, label)| {
                            SelectItem::new(value).map(styles::item).child(label).child(
                                SelectItemIndicator::new()
                                    .map(styles::item_indicator)
                                    .child(check_icon()),
                            )
                        })),
                ),
        )
}
