use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{AnimationExt, App, Window, prelude::*};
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
                .default_value("editor")
                .on_open_change_complete(|open, _, _| {
                    crate::shared::log(if open {
                        "Finished opening"
                    } else {
                        "Finished closing"
                    })
                })
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new().map(styles::content).child(
                        gpui::div()
                            .children(ROLES.map(|(value, label)| {
                                SelectItem::new(value).map(styles::item).child(label).child(
                                    SelectItemIndicator::new()
                                        .map(styles::item_indicator)
                                        .child(check_icon()),
                                )
                            }))
                            .with_animation(
                                "open",
                                gpui::Animation::new(std::time::Duration::from_millis(150)),
                                |list, progress| list.opacity(progress),
                            ),
                    ),
                ),
        )
}
