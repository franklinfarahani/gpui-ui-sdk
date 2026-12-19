use crate::shared::styles::{self, check_icon, hint, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const COUNTRIES: [(&str, &str, &str); 15] = [
    ("ar", "Argentina", "+54"),
    ("au", "Australia", "+61"),
    ("at", "Austria", "+43"),
    ("be", "Belgium", "+32"),
    ("br", "Brazil", "+55"),
    ("ca", "Canada", "+1"),
    ("dk", "Denmark", "+45"),
    ("fr", "France", "+33"),
    ("de", "Germany", "+49"),
    ("gr", "Greece", "+30"),
    ("ie", "Ireland", "+353"),
    ("jp", "Japan", "+81"),
    ("es", "Spain", "+34"),
    ("se", "Sweden", "+46"),
    ("ch", "Switzerland", "+41"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Country"))
        .child(
            Select::new()
                .default_value("fr")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(COUNTRIES.map(|(value, label, code)| {
                            SelectItem::new(value)
                                .label(label)
                                .map(styles::item)
                                .child(label)
                                .child(hint().ml_auto().child(code))
                                .child(
                                    SelectItemIndicator::new()
                                        .map(styles::item_indicator)
                                        .child(check_icon()),
                                )
                        })),
                ),
        )
}
