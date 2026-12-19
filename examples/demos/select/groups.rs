use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const FONTS: [(&str, [(&str, &str); 2]); 3] = [
    ("Sans serif", [("inter", "Inter"), ("geist", "Geist")]),
    ("Serif", [("source-serif", "Source Serif"), ("lora", "Lora")]),
    (
        "Monospace",
        [
            ("geist-mono", "Geist Mono"),
            ("jetbrains-mono", "JetBrains Mono"),
        ],
    ),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let groups = FONTS.into_iter().enumerate().flat_map(|(index, (label, items))| {
        let separator = (index > 0).then(|| {
            SelectSeparator::new()
                .map(styles::separator)
                .into_any_element()
        });
        let group = SelectGroup::new()
            .map(styles::group)
            .child(SelectGroupLabel::new().map(styles::group_label).child(label))
            .children(items.map(|(value, label)| {
                SelectItem::new(value).map(styles::item).child(label).child(
                    SelectItemIndicator::new()
                        .map(styles::item_indicator)
                        .child(check_icon()),
                )
            }));
        separator.into_iter().chain([group.into_any_element()])
    });
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Font"))
        .child(
            Select::new()
                .placeholder("Select a font")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(SelectContent::new().map(styles::content).children(groups)),
        )
}
