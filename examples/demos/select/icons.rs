use crate::shared::styles::{
    self, Icon, check_icon, text_align_center_icon, text_align_end_icon, text_align_start_icon,
    trigger_icon,
};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

fn item(value: &'static str, label: &'static str, icon: fn() -> Icon, mirror: bool) -> SelectItem {
    SelectItem::new(value)
        .map(styles::item)
        .child(SelectItemIcon::new(icon).mirror(mirror).map(styles::item_icon))
        .child(label)
        .child(
            SelectItemIndicator::new()
                .map(styles::item_indicator)
                .child(check_icon()),
        )
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(
            FieldLabel::new()
                .map(styles::field_label)
                .child("Text alignment"),
        )
        .child(
            Select::new()
                .default_value("start")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValueIcon::new().map(styles::value_icon))
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .child(item("start", "Start", text_align_start_icon, true))
                        .child(item("center", "Center", text_align_center_icon, false))
                        .child(item("end", "End", text_align_end_icon, true)),
                ),
        )
}
