use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    lists::ListEntry,
    lists::{ListItem},
    select::*,
};

const SIZE_GROUPS: [(&str, &[&str]); 2] = [
    ("Common", &["Small", "Medium", "Large"]),
    ("Extended", &["Extra small", "Extra large"]),
];

fn size_groups() -> Vec<ListEntry> {
    SIZE_GROUPS
        .map(|(label, items)| ListEntry::Group {
            label: label.into(),
            items: items
                .iter()
                .map(|size| ListItem::new(*size, *size))
                .collect(),
        })
        .into()
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Size"))
        .child(
            Select::new()
                .items(size_groups())
                .name("size")
                .default_value("Medium")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(SIZE_GROUPS.map(|(label, items)| {
                            SelectGroup::new()
                                .map(styles::group)
                                .child(
                                    SelectGroupLabel::new()
                                        .map(styles::group_label)
                                        .child(label),
                                )
                                .children(items.iter().map(|size| {
                                    SelectItem::new(*size).map(styles::item).child(*size).child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                                }))
                        })),
                ),
        )
}
