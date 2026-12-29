use super::{export, view, viewport};
use crate::shared::styles::{self, row, stack};
use gpui::{App, Window, div, img, prelude::*, px, rgb};
use gpui_ui_sdk::{
    button::Button,
    image::{CropImageOptions, CropImageShape},
    image_cropper::{ImageCropperMode, ImageCropperOptions, ImageCropperRotate, ImageCropperZoom},
    slider::{Slider, SliderControl, SliderThumb, SliderTrack},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let avatar = window.use_state(cx, |_, _| None);
    let cropper = window.use_state(cx, |_, cx| {
        view(
            "Profile photo",
            ImageCropperOptions {
                mode: ImageCropperMode::Frame,
                aspect_ratio: Some(1.0),
                shape: CropImageShape::Circle,
                max_zoom: 4.0,
                ..Default::default()
            },
            move |parts, _, cx| {
                let state = parts.state();
                let zoom = ImageCropperZoom::bind(parts);
                let async_app = cx.to_async();
                let avatar_image = avatar.read(cx).clone();
                stack()
                    .child(viewport(parts, true))
                    .child(
                        row()
                            .child(
                                Slider::new()
                                    .value(state.zoom)
                                    .min(1.0)
                                    .max(4.0)
                                    .step(0.01)
                                    .disabled(state.disabled || state.crop.is_none())
                                    .on_value_change({
                                        let zoom = zoom.clone();
                                        let async_app = async_app.clone();
                                        move |values, details| {
                                            let event=details.event.clone();
                                            let Some(value) = values.as_ref().first().copied()
                                            else {
                                                return;
                                            };
                                            let zoom = zoom.clone();
                                            async_app
                                                .spawn(async move |cx| {
                                                    cx.update(|cx| {
                                                        zoom.input(value,event,cx);
                                                    })
                                                })
                                                .detach();
                                        }
                                    })
                                    .on_value_commit(move |_, details| {
                                        let event=details.event.clone();
                                        let zoom = zoom.clone();
                                        async_app
                                            .spawn(async move |cx| cx.update(|cx| zoom.commit(event,cx)))
                                            .detach();
                                    })
                                    .w(px(104.0))
                                    .child(
                                        SliderControl::new()
                                            .w_full()
                                            .h_7()
                                            .flex()
                                            .items_center()
                                            .child(
                                                SliderTrack::new()
                                                    .relative()
                                                    .w_full()
                                                    .h_1()
                                                    .rounded_full()
                                                    .bg(rgb(0xd4d4d4))
                                                    .child(
                                                        SliderThumb::new()
                                                            .aria_label("Zoom")
                                                            .size_4()
                                                            .rounded_full()
                                                            .bg(rgb(0x171717)),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(ImageCropperRotate::bind(
                                parts,
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(0xa2a2a0))
                                    .child("Rotate"),
                            )),
                    )
                    .child(
                        row()
                            .child(
                                Button::new()
                                    .id("save-avatar")
                                    .map(|button| styles::button(button, false))
                                    .on_click({
                                        let avatar = avatar.clone();
                                        move |_, _, cx| {
                                            avatar.write(
                                                cx,
                                                state.crop.and_then(|crop| {
                                                    export(
                                                        crop,
                                                        CropImageOptions {
                                                            width: Some(128.0),
                                                            shape: CropImageShape::Circle,
                                                            ..Default::default()
                                                        },
                                                    )
                                                }),
                                            );
                                        }
                                    })
                                    .child("Save Avatar"),
                            )
                            .children(avatar_image.map(|image| {
                                div()
                                    .id("saved-avatar")
                                    .debug_selector(|| "saved-avatar".to_owned())
                                    .role(gpui::Role::Image)
                                    .aria_label("Your new avatar")
                                    .size(px(40.0))
                                    .child(img(image).size_full())
                            })),
                    )
                    .into_any_element()
            },
            cx,
        )
    });
    div().h(px(310.0)).child(cropper)
}
