use super::*;
use crate::shared::{log, styles};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldLabel},
    form::Form,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let root = window.use_state(cx, |_, cx| {
        picker(
            ColorPickerOptions {
                name: Some("brand".into()),
                default_value: Some("#f97316".into()),
                ..Default::default()
            },
            cx,
        )
    });
    Form::new()
        .on_submit(|data, _, _| {
            if let Some(brand) = data.get("brand") {
                log(format!("Submitted brand={brand}"));
            }
        })
        .child(
            stack()
                .child(
                    Field::new()
                        .child(FieldLabel::new().child("Brand color"))
                        .child(ColorPicker::bind(&root, |root, window, cx| {
                            stack().child(area(root, window, cx)).child(
                                row()
                                    .child(swatch(root, cx))
                                    .child(div().flex_1().child(slider(
                                        root,
                                        ColorChannel::Hue,
                                        window,
                                        cx,
                                    ))),
                            )
                        })),
                )
                .child(
                    row()
                        .child(
                            Button::new()
                                .r#type(ButtonType::Submit)
                                .map(|button| styles::button(button, true))
                                .child("Save"),
                        )
                        .child(
                            Button::new()
                                .r#type(ButtonType::Reset)
                                .map(|button| styles::button(button, false))
                                .child("Reset"),
                        ),
                ),
        )
}
