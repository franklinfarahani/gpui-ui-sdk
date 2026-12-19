use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const LANGUAGES: [(&str, &str); 5] = [
    ("ar", "العربية"),
    ("en", "الإنجليزية"),
    ("fr", "الفرنسية"),
    ("es", "الإسبانية"),
    ("de", "الألمانية"),
];

// GPUI has no `dir`, so the demo mirrors its own layout: rows run from the
// right, text aligns right, and the check sits at the start of the row.
pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .items_end()
        .text_right()
        .child(FieldLabel::new().map(styles::field_label).child("اللغة"))
        .child(
            Select::new()
                .placeholder("اختر لغة")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .flex_row_reverse()
                        .pl(px(7.))
                        .pr(px(9.))
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(SelectContent::new().map(styles::content).children(
                    LANGUAGES.map(|(value, label)| {
                        SelectItem::new(value)
                            .map(styles::item)
                            .flex_row_reverse()
                            .pl(px(29.))
                            .pr(px(9.))
                            .child(label)
                            .child(
                                SelectItemIndicator::new()
                                    .absolute()
                                    .left(px(9.))
                                    .child(check_icon()),
                            )
                    }),
                )),
        )
}
