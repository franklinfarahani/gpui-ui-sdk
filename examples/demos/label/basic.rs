// Adapted from UI SDK's Label example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    label::Label,
    radio::{Radio, RadioGroup, RadioIndicator},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Label::new()
                .html_for("shipping-speed")
                .child("Shipping speed"),
        )
        .child(
            RadioGroup::new()
                .id("shipping-speed")
                .default_value("standard")
                .flex()
                .flex_col()
                .gap_1()
                .children(
                    [
                        ("standard", "Standard"),
                        ("express", "Express"),
                        ("overnight", "Overnight"),
                    ]
                    .map(|(key, label)| {
                        Label::new().child(
                            Radio::new(key)
                                .aria_label(label)
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(RadioIndicator::new().size_3().rounded_full().bg(colors.ink))
                                .child(label),
                        )
                    }),
                ),
        )
}
