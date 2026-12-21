use gpui::{Bounds, Pixels, point, px, size};

use super::{ImageCrop, ImageCropperMode, ImageCropperOptions, ImageRotation, rect};

pub(super) fn turn(rotation: ImageRotation, clockwise: bool) -> ImageRotation {
    use ImageRotation::*;
    match (rotation, clockwise) {
        (Deg0, true) | (Deg180, false) => Deg90,
        (Deg90, true) | (Deg270, false) => Deg180,
        (Deg180, true) | (Deg0, false) => Deg270,
        _ => Deg0,
    }
}

pub(super) fn shown(rotation: ImageRotation, (width, height): (u32, u32)) -> (f64, f64) {
    match rotation {
        ImageRotation::Deg90 | ImageRotation::Deg270 => (height.into(), width.into()),
        _ => (width.into(), height.into()),
    }
}

/// The edge or corner that a resize operation moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageCropperHandlePosition {
    /// Top edge.
    #[doc(alias = "n")]
    N,
    /// Right edge.
    #[doc(alias = "e")]
    E,
    /// Bottom edge.
    #[doc(alias = "s")]
    S,
    /// Left edge.
    #[doc(alias = "w")]
    W,
    /// Top-right corner.
    #[doc(alias = "ne")]
    Ne,
    /// Top-left corner.
    #[doc(alias = "nw")]
    Nw,
    /// Bottom-right corner.
    #[doc(alias = "se")]
    Se,
    /// Bottom-left corner.
    #[doc(alias = "sw")]
    Sw,
}

impl ImageCropperHandlePosition {
    pub(super) const ALL: [Self; 8] = [
        Self::N,
        Self::E,
        Self::S,
        Self::W,
        Self::Ne,
        Self::Nw,
        Self::Se,
        Self::Sw,
    ];

    pub(super) fn axes(self) -> (f64, f64) {
        use ImageCropperHandlePosition::*;
        match self {
            N => (0.0, -1.0),
            E => (1.0, 0.0),
            S => (0.0, 1.0),
            W => (-1.0, 0.0),
            Ne => (1.0, -1.0),
            Nw => (-1.0, -1.0),
            Se => (1.0, 1.0),
            Sw => (-1.0, 1.0),
        }
    }
}

pub(super) fn largest((width, height): (f64, f64), aspect: Option<f64>) -> (f64, f64) {
    aspect.map_or((width, height), |ratio| {
        let width = width.min(height * ratio);
        (width, width / ratio)
    })
}

fn least(shown: (f64, f64), options: &ImageCropperOptions, aspect: Option<f64>) -> (f64, f64) {
    let (width, height) = largest(shown, aspect);
    let min_width = options.min_width.max(1.0);
    let min_height = options.min_height.max(1.0);
    let max_zoom = options.max_zoom.max(1.0);
    if let Some(ratio) = aspect {
        let least_width = min_width
            .max(min_height * ratio)
            .max(width / max_zoom)
            .min(width);
        (least_width, least_width / ratio)
    } else {
        (
            min_width.max(width / max_zoom).min(width),
            min_height.max(height / max_zoom).min(height),
        )
    }
}

fn constrain(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

fn rounded(mut crop: ImageCrop, (width, height): (f64, f64)) -> ImageCrop {
    crop.width = constrain(crop.width.round(), 1.0, width);
    crop.height = constrain(crop.height.round(), 1.0, height);
    crop.x = constrain(crop.x.round(), 0.0, width - crop.width);
    crop.y = constrain(crop.y.round(), 0.0, height - crop.height);
    crop
}

pub(super) fn center(crop: ImageCrop) -> (f64, f64) {
    (crop.x + crop.width / 2.0, crop.y + crop.height / 2.0)
}

fn centered(mut crop: ImageCrop, (x, y): (f64, f64), shown: (f64, f64)) -> ImageCrop {
    crop.x = x - crop.width / 2.0;
    crop.y = y - crop.height / 2.0;
    rounded(crop, shown)
}

pub(super) fn initial(natural: (u32, u32), options: &ImageCropperOptions) -> ImageCrop {
    let shown = (f64::from(natural.0), f64::from(natural.1));
    let (width, height) = largest(shown, options.aspect());
    let (min_width, min_height) = least(shown, options, options.aspect());
    let inset = match options.mode {
        ImageCropperMode::r#box => 0.8_f64
            .max(min_width / width)
            .max(min_height / height)
            .min(1.0),
        ImageCropperMode::Frame => 1.0,
    };
    centered(
        rect(0.0, 0.0, width * inset, height * inset),
        (shown.0 / 2.0, shown.1 / 2.0),
        shown,
    )
}

pub(super) fn limit(
    mut crop: ImageCrop,
    natural: (u32, u32),
    options: &ImageCropperOptions,
) -> ImageCrop {
    let shown = shown(crop.rotation, natural);
    let aspect = options.aspect();
    let (min_width, min_height) = least(shown, options, aspect);
    let (width, height) = largest(shown, aspect);
    if let Some(ratio) = aspect {
        let on_ratio = (crop.width / ratio - crop.height).abs() <= 1.0;
        let target = if on_ratio {
            crop.width
        } else {
            crop.width.min(crop.height * ratio)
        };
        let next_width = constrain(target, min_width, width);
        if !on_ratio
            || next_width != crop.width
            || crop.height < min_height
            || crop.height > height + 0.5
        {
            crop.height = next_width / ratio;
        }
        crop.width = next_width;
    } else {
        crop.width = constrain(crop.width, min_width, width);
        crop.height = constrain(crop.height, min_height, height);
    }
    rounded(crop, shown)
}

pub(super) fn zoom_of(crop: ImageCrop, natural: (u32, u32)) -> f64 {
    let (width, height) = shown(crop.rotation, natural);
    (width / crop.width).min(height / crop.height)
}

pub(super) fn zoom(
    crop: ImageCrop,
    natural: (u32, u32),
    options: &ImageCropperOptions,
    zoom: f64,
    at: Option<(f64, f64)>,
) -> ImageCrop {
    let shown = shown(crop.rotation, natural);
    let ratio = options.aspect().unwrap_or(crop.width / crop.height);
    let (width, height) = largest(shown, Some(ratio));
    let (min_width, min_height) = least(shown, options, Some(ratio));
    let zoom = constrain(zoom, 1.0, (width / min_width).min(height / min_height));
    let (x, y) = at.unwrap_or_else(|| center(crop));
    let (width, height) = (width / zoom, height / zoom);
    rounded(
        ImageCrop {
            x: x - (x - crop.x) * width / crop.width,
            y: y - (y - crop.y) * height / crop.height,
            width,
            height,
            ..crop
        },
        shown,
    )
}

pub(super) fn fit(
    mut crop: ImageCrop,
    natural: (u32, u32),
    options: &ImageCropperOptions,
    previous_zoom: f64,
) -> ImageCrop {
    let shown = shown(crop.rotation, natural);
    let (x, y) = center(crop);
    let full = largest(shown, options.aspect());
    let least = least(shown, options, options.aspect());
    let zoom = constrain(previous_zoom, 1.0, (full.0 / least.0).min(full.1 / least.1));
    (crop.width, crop.height) = (full.0 / zoom, full.1 / zoom);
    centered(crop, (x, y), shown)
}

pub(super) fn resize(
    mut crop: ImageCrop,
    natural: (u32, u32),
    options: &ImageCropperOptions,
    handle: Option<ImageCropperHandlePosition>,
    (dx, dy): (f64, f64),
    keep_ratio: bool,
) -> ImageCrop {
    let shown = shown(crop.rotation, natural);
    let Some(handle) = handle else {
        crop.x += dx;
        crop.y += dy;
        return rounded(crop, shown);
    };
    let (horizontal, vertical) = handle.axes();
    let (center_x, center_y) = center(crop);
    let anchor_x = if horizontal < 0.0 {
        crop.x + crop.width
    } else {
        crop.x
    };
    let anchor_y = if vertical < 0.0 {
        crop.y + crop.height
    } else {
        crop.y
    };
    let room_x = if horizontal < 0.0 {
        anchor_x
    } else {
        shown.0 - anchor_x
    };
    let room_y = if vertical < 0.0 {
        anchor_y
    } else {
        shown.1 - anchor_y
    };
    let mut width = crop.width + horizontal * dx;
    let mut height = crop.height + vertical * dy;
    let aspect = options
        .aspect()
        .or_else(|| keep_ratio.then_some(crop.width / crop.height));
    let (min_width, min_height) = least(shown, options, aspect);
    if let Some(ratio) = aspect {
        if horizontal == 0.0
            || (vertical != 0.0
                && (height / crop.height - 1.0).abs() > (width / crop.width - 1.0).abs())
        {
            width = height * ratio;
        }
        let fit_x = if horizontal == 0.0 {
            2.0 * center_x.min(shown.0 - center_x)
        } else {
            room_x
        };
        let fit_y = if vertical == 0.0 {
            2.0 * center_y.min(shown.1 - center_y)
        } else {
            room_y
        };
        width = constrain(width, min_width, fit_x.min(fit_y * ratio).max(min_width));
        height = width / ratio;
    } else {
        width = constrain(width, min_width, room_x.max(min_width));
        height = constrain(height, min_height, room_y.max(min_height));
    }
    crop.x = if horizontal < 0.0 {
        anchor_x - width
    } else if horizontal > 0.0 {
        anchor_x
    } else {
        center_x - width / 2.0
    };
    crop.y = if vertical < 0.0 {
        anchor_y - height
    } else if vertical > 0.0 {
        anchor_y
    } else {
        center_y - height / 2.0
    };
    crop.width = width;
    crop.height = height;
    rounded(crop, shown)
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub image: Bounds<Pixels>,
    pub selection: Bounds<Pixels>,
    pub scale: f64,
}

pub(super) fn layout(
    crop: ImageCrop,
    natural: (u32, u32),
    options: &ImageCropperOptions,
    viewport: Bounds<Pixels>,
) -> Layout {
    let (width, height) = shown(crop.rotation, natural);
    let available = (
        f64::from(viewport.size.width),
        f64::from(viewport.size.height),
    );
    let middle = viewport.center();
    let (scale, frame) = match options.mode {
        ImageCropperMode::r#box => ((available.0 / width).min(available.1 / height), None),
        ImageCropperMode::Frame => {
            let ratio = options.aspect().unwrap_or(crop.width / crop.height);
            let (width, height) = largest(available, Some(ratio));
            (
                width / crop.width,
                Some(size(px(width as f32), px(height as f32))),
            )
        }
    };
    let scaled = |v: f64| px((v * scale) as f32);
    let image_size = size(scaled(width), scaled(height));
    let offset = point(scaled(crop.x), scaled(crop.y));
    let (image, selection) = if let Some(frame) = frame {
        let origin = point(middle.x - frame.width / 2.0, middle.y - frame.height / 2.0);
        (
            Bounds::new(origin - offset, image_size),
            Bounds::new(origin, frame),
        )
    } else {
        let origin = point(
            middle.x - image_size.width / 2.0,
            middle.y - image_size.height / 2.0,
        );
        (
            Bounds::new(origin, image_size),
            Bounds::new(
                origin + offset,
                size(scaled(crop.width), scaled(crop.height)),
            ),
        )
    };
    Layout {
        scale,
        image,
        selection,
    }
}
