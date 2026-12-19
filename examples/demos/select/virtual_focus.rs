use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const PRIORITIES: [(&str, &str); 5] = [
    ("urgent", "Urgent"),
    ("high", "High"),
    ("medium", "Medium"),
    ("low", "Low"),
    ("none", "No priority"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Priority"))
        .child(
            Select::new()
                .virtual_focus(true)
                .default_value("none")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(PRIORITIES.map(|(value, label)| {
                            SelectItem::new(value)
                                .map(styles::item)
                                .child(label)
                                .child(
                                    SelectItemIndicator::new()
                                        .map(styles::item_indicator)
                                        .child(check_icon()),
                                )
                        })),
                ),
        )
}
