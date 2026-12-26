use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    lists::ListEntry,
    lists::{ListItem},
    select::*,
};

fn plans() -> Vec<ListEntry> {
    vec![
        ListItem::new("free", "Free").into(),
        ListItem::new("pro", "Pro").into(),
        ListItem::new("team", "Team").into(),
        ListEntry::Separator,
        ListEntry::Group {
            label: "Contact sales".into(),
            items: vec![
                ListItem::new("enterprise", "Enterprise"),
                ListItem::new("education", "Education").disabled(true),
            ],
        },
    ]
}

fn item(item: &ListItem) -> SelectItem {
    SelectItem::new(item.value.clone())
        .map(styles::item)
        .disabled(item.disabled)
        .child(item.label.clone())
        .child(
            SelectItemIndicator::new()
                .map(styles::item_indicator)
                .child(check_icon()),
        )
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Plan"))
        .child(
            Select::new()
                .items(plans())
                .default_value("pro")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(SelectContent::new().map(styles::content).children(
                    plans().iter().map(|entry| match entry {
                        ListEntry::Item(data) => item(data).into_any_element(),
                        ListEntry::Separator => SelectSeparator::new()
                            .map(styles::separator)
                            .into_any_element(),
                        ListEntry::Group { label, items } => SelectGroup::new()
                            .map(styles::group)
                            .child(
                                SelectGroupLabel::new()
                                    .map(styles::group_label)
                                    .child(label.clone()),
                            )
                            .children(items.iter().map(item))
                            .into_any_element(),
                    }),
                )),
        )
}
