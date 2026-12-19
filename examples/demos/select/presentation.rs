use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const STATUSES: [(&str, &str); 5] = [
    ("backlog", "Backlog"),
    ("todo", "Todo"),
    ("in-progress", "In Progress"),
    ("in-review", "In Review"),
    ("done", "Done"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Status"))
        .child(
            Select::new()
                .default_value("todo")
                .presentation(SelectPresentation::Sheet)
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(STATUSES.map(|(value, label)| {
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
