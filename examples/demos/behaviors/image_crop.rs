// Adapted from UI SDK's crop_image utility example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, RenderImage, Window, div, img, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    image::{CropImageOptions, CropImageShape, ImageCrop, ImageRotation, ImageSource, crop_image},
};
use image::{DynamicImage, Frame, Rgba, RgbaImage};
use std::sync::Arc;

const ROTATIONS: [(u16, ImageRotation); 4] = [
    (0, ImageRotation::Deg0),
    (90, ImageRotation::Deg90),
    (180, ImageRotation::Deg180),
    (270, ImageRotation::Deg270),
];

struct Crop {
    source: DynamicImage,
    rotation: ImageRotation,
    flipped: bool,
    circle: bool,
    preview: Option<Arc<RenderImage>>,
    output: Option<Arc<RenderImage>>,
    status: String,
}

fn source() -> DynamicImage {
    const QUARTERS: [Rgba<u8>; 4] = [
        Rgba([0xef, 0x44, 0x44, 255]),
        Rgba([0x22, 0xc5, 0x5e, 255]),
        Rgba([0x3b, 0x82, 0xf6, 255]),
        Rgba([0xea, 0xb3, 0x08, 255]),
    ];
    RgbaImage::from_fn(400, 300, |x, y| {
        QUARTERS[usize::from(x >= 200) + usize::from(y >= 150) * 2]
    })
    .into()
}

fn render_image(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut pixels = image::load_from_memory(bytes).ok()?.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

impl Crop {
    fn region(&self, width: f64, height: f64) -> ImageCrop {
        ImageCrop {
            x: 0.,
            y: 0.,
            width,
            height,
            rotation: self.rotation,
            flip_x: self.flipped,
            flip_y: false,
        }
    }

    fn refresh(&mut self) {
        let (w, h) = if matches!(self.rotation, ImageRotation::Deg90 | ImageRotation::Deg270) {
            (300., 400.)
        } else {
            (400., 300.)
        };
        self.preview = crop_image(
            ImageSource::Decoded(&self.source),
            self.region(w, h),
            CropImageOptions {
                width: Some(w * 0.5),
                ..Default::default()
            },
        )
        .ok()
        .and_then(|file| render_image(&file.bytes));
    }

    fn crop(&mut self) {
        match crop_image(
            ImageSource::Decoded(&self.source),
            self.region(150., 150.),
            CropImageOptions {
                width: Some(96.),
                shape: if self.circle {
                    CropImageShape::Circle
                } else {
                    CropImageShape::Rectangle
                },
                ..Default::default()
            },
        ) {
            Ok(file) => {
                self.output = render_image(&file.bytes);
                self.status = format!(
                    "{}, {}, {} bytes · 96 × 96",
                    file.name,
                    file.r#type,
                    file.bytes.len()
                );
                log(self.status.clone());
            }
            Err(error) => self.status = error.to_string(),
        }
    }
}

impl Render for Crop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let choices = styles::row()
            .flex_wrap()
            .children(ROTATIONS.map(|(degrees, rotation)| {
                let label = format!("Turn {degrees}°");
                styles::button(Button::new(), self.rotation == rotation)
                    .aria_label(label.clone())
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rotation = rotation;
                        this.refresh();
                        cx.notify();
                    }))
            }));
        let toggles = styles::row().children(
            [("Flip", self.flipped), ("Circle", self.circle)].map(|(label, checked)| {
                let owner = cx.weak_entity();
                styles::row()
                    .child(
                        Checkbox::new()
                            .aria_label(label)
                            .checked(checked)
                            .map(styles::checkbox)
                            .child(
                                CheckboxIndicator::new()
                                    .map(styles::checkbox_indicator)
                                    .child(styles::check_icon()),
                            )
                            .on_checked_change(move |checked, _, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    if label == "Flip" {
                                        this.flipped = *checked == true.into();
                                        this.refresh();
                                    } else {
                                        this.circle = *checked == true.into();
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(label)
            }),
        );
        let preview = self.preview.clone().map(|image| {
            let turned = matches!(self.rotation, ImageRotation::Deg90 | ImageRotation::Deg270);
            let (width, height) = if turned { (150., 200.) } else { (200., 150.) };
            div()
                .id("crop-source")
                .w(px(width + 2.))
                .h(px(height + 2.))
                .role(gpui::Role::Image)
                .aria_label("Four colored quarters")
                .relative()
                .border_1()
                .border_color(colors.line)
                .child(img(image).object_fit(gpui::ObjectFit::Contain))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size(px(75.))
                        .border_2()
                        .border_color(colors.paper),
                )
        });
        styles::stack()
            .id("image-utility")
            .debug_selector(|| "image-utility".to_owned())
            .child(choices)
            .child(toggles)
            .children(preview)
            .child(
                styles::row()
                    .child(
                        div()
                            .w(px(82.))
                            .debug_selector(|| "crop-utility-action".to_owned())
                            .child(
                                styles::button(Button::new(), true)
                                    .w_full()
                                    .aria_label("Crop")
                                    .child("Crop")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.crop();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .children(self.output.clone().map(|image| {
                        div()
                            .id("crop-utility-output")
                            .debug_selector(|| "crop-utility-output".to_owned())
                            .role(gpui::Role::Image)
                            .aria_label("The cropped image")
                            .child(
                                img(image)
                                    .size(px(96.))
                                    .object_fit(gpui::ObjectFit::Contain),
                            )
                    })),
            )
            .child(
                div()
                    .id("crop-file-information")
                    .role(gpui::Role::Status)
                    .aria_label(self.status.clone())
                    .child(self.status.clone()),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let mut view = Crop {
            source: source(),
            rotation: ImageRotation::Deg0,
            flipped: false,
            circle: false,
            preview: None,
            output: None,
            status: String::new(),
        };
        view.refresh();
        view
    })
}
