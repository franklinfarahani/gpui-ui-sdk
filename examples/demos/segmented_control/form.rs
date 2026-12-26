// Adapted from UI SDK's Segmented Control form example (Apache-2.0).
use super::{choices, options};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldDescription, FieldLabel},
    form::Form,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let mut theme = options("system");
    theme.name = Some("theme".into());
    theme.required = true;
    let mut density = options("comfortable");
    density.name = Some("density".into());
    Form::new()
        .flex()
        .flex_col()
        .gap_2()
        .on_submit(|data, _, _| {
            let theme = data
                .get("theme")
                .map_or_else(String::new, ToString::to_string);
            let density = data
                .get("density")
                .map_or_else(String::new, ToString::to_string);
            log(format!("Saved theme={theme}, density={density}"));
        })
        .child(
            Field::new()
                .flex()
                .flex_col()
                .gap_1()
                .child(FieldLabel::new().child("Theme"))
                .child(choices(
                    theme,
                    "Theme",
                    &[("light", "Light"), ("dark", "Dark"), ("system", "System")],
                    None,
                ))
                .child(
                    FieldDescription::new()
                        .text_sm()
                        .child("Choose how the interface looks."),
                ),
        )
        .child(
            Field::new()
                .flex()
                .flex_col()
                .gap_1()
                .child(FieldLabel::new().child("Density"))
                .child(choices(
                    density,
                    "Density",
                    &[("compact", "Compact"), ("comfortable", "Comfortable")],
                    None,
                )),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(styles::button(Button::new().r#type(ButtonType::Submit), true).child("Save"))
                .child(
                    styles::button(Button::new().r#type(ButtonType::Reset), false).child("Reset"),
                ),
        )
}
