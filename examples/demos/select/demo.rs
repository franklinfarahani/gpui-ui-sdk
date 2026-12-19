use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const ROLES: [(&str, &str); 4] = [
    ("viewer", "Viewer"),
    ("commenter", "Commenter"),
    ("editor", "Editor"),
    ("admin", "Admin"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Role"))
        .child(
            Select::new()
                .placeholder("Select a role")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(ROLES.map(|(value, label)| {
                            SelectItem::new(value).map(styles::item).child(label).child(
                                SelectItemIndicator::new()
                                    .map(styles::item_indicator)
                                    .child(check_icon()),
                            )
                        })),
                ),
        )
}
