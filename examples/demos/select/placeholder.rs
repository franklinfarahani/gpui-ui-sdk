use crate::shared::styles::{self, check_icon, stack, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const SIZES: [&str; 5] = ["Extra small", "Small", "Medium", "Large", "Extra large"];

const WRAPS: [&str; 3] = ["Paper", "Ribbon", "Box"];

fn field(label: &'static str, select: Select, items: &'static [&'static str]) -> Field {
    Field::new()
        .id(label)
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(
            select
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(items.iter().map(|item| {
                            SelectItem::new(*item)
                                .map(styles::item)
                                .child(*item)
                                .child(
                                    SelectItemIndicator::new()
                                        .map(styles::item_indicator)
                                        .child(check_icon()),
                                )
                        })),
                ),
        )
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    stack()
        .child(field(
            "Size",
            Select::new().placeholder("Select a size"),
            &SIZES,
        ))
        .child(field("Gift wrap", Select::new(), &WRAPS))
}
