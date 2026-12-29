use super::{options, view, viewport};
use crate::shared::styles::{self, row, stack};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    image_cropper::{ImageCropperFlip, ImageCropperFlipDirection, ImageCropperFlipProps},
};

const RATIOS: [(&str, Option<f64>); 3] = [
    ("Free", None),
    ("Square", Some(1.0)),
    ("Wide", Some(16.0 / 9.0)),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let selected = window.use_state(cx, |_, _| None::<f64>);
    let cropper = window.use_state(cx, |_, cx| {
        view(
            "Photo",
            options(None),
            |parts, _, _| {
                stack()
                    .child(viewport(parts, false))
                    .child(
                        row()
                            .child(ImageCropperFlip::bind(
                                parts,
                                Default::default(),
                                command("Flip"),
                            ))
                            .child(ImageCropperFlip::bind(
                                parts,
                                ImageCropperFlipProps {
                                    direction: ImageCropperFlipDirection::Vertical,
                                },
                                command("Flip Vertically"),
                            )),
                    )
                    .into_any_element()
            },
            cx,
        )
    });
    stack()
        .child(row().children(RATIOS.map(|(label, ratio)| {
            let active = *selected.read(cx) == ratio;
            let selected = selected.clone();
            let cropper = cropper.clone();
            Button::new()
                .id(label)
                .aria_label(label)
                .map(|button| styles::button(button, active))
                .aria_toggled(gpui::Toggled::from(active))
                .on_click(move |_, _, cx| {
                    selected.write(cx, ratio);
                    cropper.update(cx, |owner, cx| owner.set_options(options(ratio), cx));
                })
                .child(label)
        })))
        .child(cropper)
}

fn command(label: &'static str) -> gpui::Div {
    div()
        .px_2()
        .py_1()
        .rounded(px(4.))
        .border_1()
        .border_color(gpui::rgb(0xa2a2a0))
        .debug_selector(move || label.to_owned())
        .child(label)
}
