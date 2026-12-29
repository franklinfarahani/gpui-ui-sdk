use gpui::{App, BoxShadow, Div, RenderImage, div, prelude::*, px, relative, rgb, rgba};
use gpui_ui_sdk::{
    image::{CropImageOptions, ImageCrop, ImageSource, crop_image},
    image_cropper::{
        ImageCropper, ImageCropperGrid, ImageCropperHandle, ImageCropperHandlePosition as Position,
        ImageCropperHandleProps, ImageCropperImage, ImageCropperOptions, ImageCropperParts,
        ImageCropperSelection, ImageCropperViewport,
    },
};
use std::sync::Arc;

demos!(basic, aspect_ratio, avatar);

const PHOTO: &[u8] = include_bytes!("photo.png");
const PHOTO_RATIO: f32 = 32. / 21.;
const POSITIONS: [Position; 8] = [
    Position::Nw,
    Position::N,
    Position::Ne,
    Position::E,
    Position::Se,
    Position::S,
    Position::Sw,
    Position::W,
];

fn options(aspect_ratio: Option<f64>) -> ImageCropperOptions {
    ImageCropperOptions {
        aspect_ratio,
        min_width: 64.0,
        min_height: 64.0,
        ..Default::default()
    }
}

fn view(
    label: &str,
    options: ImageCropperOptions,
    render: impl Fn(&ImageCropperParts, &mut gpui::Window, &mut App) -> gpui::AnyElement + 'static,
    cx: &mut gpui::Context<ImageCropper>,
) -> ImageCropper {
    let mut cropper = ImageCropper::new(label, options, cx).with_render(render);
    let photo = image::load_from_memory(PHOTO).expect("bundled PNG");
    cropper.set_image(photo, cx).expect("non-empty PNG");
    cropper
}

fn viewport(parts: &ImageCropperParts, frame: bool) -> impl IntoElement {
    let mut selection = div().border_1().border_color(rgb(0xffffff)).shadow(vec![
        BoxShadow::new(px(0.), px(0.), rgba(0x00000080).into()).spread_radius(px(600.)),
    ]);
    if frame {
        selection = selection.rounded_full();
    } else if parts.state().dragging {
        selection = selection.child(ImageCropperGrid::bind(parts, grid()));
    }
    if !frame {
        selection = selection.children(POSITIONS.into_iter().filter_map(|position| {
            ImageCropperHandle::bind(
                parts,
                ImageCropperHandleProps { position },
                div()
                    .size(px(10.0))
                    .ml(px(-5.0))
                    .mt(px(-5.0))
                    .rounded(px(2.0))
                    .bg(rgb(0xffffff)),
            )
        }));
    }
    ImageCropperViewport::bind(
        parts,
        div()
            .w_full()
            .aspect_ratio(if frame { 1. } else { PHOTO_RATIO })
            .rounded(px(6.0))
            .bg(rgb(if frame { 0x0a0a0a } else { 0xe5e5e5 }))
            .child(
                div()
                    .id("crop-source")
                    .absolute()
                    .size_full()
                    .role(gpui::Role::Image)
                    .aria_label("Mountains at sunset")
                    .child(ImageCropperImage::render(parts)),
            )
            .child(ImageCropperSelection::bind(parts, selection)),
    )
}

fn grid() -> Div {
    div()
        .children([1.0 / 3.0, 2.0 / 3.0].map(|at| {
            div()
                .absolute()
                .left(relative(at))
                .h_full()
                .w(px(1.))
                .bg(rgba(0xffffff99))
        }))
        .children([1.0 / 3.0, 2.0 / 3.0].map(|at| {
            div()
                .absolute()
                .top(relative(at))
                .w_full()
                .h(px(1.))
                .bg(rgba(0xffffff99))
        }))
}

fn export(crop: ImageCrop, options: CropImageOptions) -> Option<Arc<RenderImage>> {
    let file = crop_image(ImageSource::Bytes(PHOTO, Some("photo.png")), crop, options).ok()?;
    let mut pixels = image::load_from_memory(&file.bytes).ok()?.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}
