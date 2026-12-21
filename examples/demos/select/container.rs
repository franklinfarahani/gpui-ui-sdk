use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const FONTS: [(&str, &str); 4] = [
    ("inter", "Inter"),
    ("geist", "Geist"),
    ("source-serif", "Source Serif"),
    ("geist-mono", "Geist Mono"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    // GPUI paints deferred elements in the same window, including over the card.
    styles::stack()
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Font"))
                .child(
                    Select::new()
                        .default_value("inter")
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectContent::new()
                                .map(styles::content)
                                .children(FONTS.map(|(value, label)| {
                                    SelectItem::new(value).map(styles::item).child(label).child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                                })),
                        ),
                ),
        )
        .child(
            gpui::div()
                .w_full()
                .h_32()
                .rounded_lg()
                .border_1()
                .border_color(styles::colors().line),
        )
}
