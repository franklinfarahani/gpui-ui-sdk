use std::{
    io::{self, Cursor},
    path::Path,
};

use ::image::{
    DynamicImage, ImageError, ImageFormat, RgbaImage, codecs::jpeg::JpegEncoder,
    imageops::FilterType,
};

/// Clockwise quarter turns, applied before either flip.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageRotation {
    /// No rotation.
    #[default]
    Deg0,
    /// A clockwise quarter turn.
    Deg90,
    /// A half turn.
    Deg180,
    /// A counterclockwise quarter turn.
    Deg270,
}

impl ImageRotation {
    pub(super) fn turn(self, clockwise: bool) -> Self {
        use ImageRotation::*;
        match (self, clockwise) {
            (Deg0, true) | (Deg180, false) => Deg90,
            (Deg90, true) | (Deg270, false) => Deg180,
            (Deg180, true) | (Deg0, false) => Deg270,
            _ => Deg0,
        }
    }

    pub(super) fn shown(self, (width, height): (u32, u32)) -> (f64, f64) {
        match self {
            Self::Deg90 | Self::Deg270 => (height.into(), width.into()),
            _ => (width.into(), height.into()),
        }
    }
}

/// A region in image pixels, measured after rotation and flips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageCrop {
    /// Pixels from the left of the transformed image.
    pub x: f64,
    /// Pixels from the top of the transformed image.
    pub y: f64,
    /// Width in image pixels.
    pub width: f64,
    /// Height in image pixels.
    pub height: f64,
    /// Clockwise rotation.
    pub rotation: ImageRotation,
    /// Mirror the rotated image left to right.
    pub flip_x: bool,
    /// Mirror the rotated image top to bottom.
    pub flip_y: bool,
}

impl ImageCrop {
    /// Creates an untransformed crop.
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
            ..Self::default()
        }
    }

    pub(super) fn valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .into_iter()
            .all(f64::is_finite)
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// The selection outline or exported alpha mask.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageCropperShape {
    /// Keep all pixels in the crop rectangle.
    #[default]
    Rectangle,
    /// Keep the ellipse inscribed in the crop rectangle.
    Circle,
}

/// Input for decoding or cropping a native image.
pub enum ImageSource<'a> {
    /// A loaded image.
    Decoded(&'a DynamicImage),
    /// PNG or JPEG bytes with an optional source filename.
    Bytes(&'a [u8], Option<&'a str>),
    /// A local image file.
    Path(&'a Path),
}

impl ImageSource<'_> {
    /// Decodes the source into owned pixels.
    pub fn load(&self) -> Result<DynamicImage, ImageError> {
        match self {
            Self::Decoded(image) => Ok((*image).clone()),
            Self::Bytes(bytes, _) => ::image::load_from_memory(bytes),
            Self::Path(path) => ::image::ImageReader::open(path)?
                .with_guessed_format()?
                .decode(),
        }
    }

    pub(super) fn stem(&self) -> Option<&str> {
        match self {
            Self::Path(path) => path.file_stem()?.to_str(),
            Self::Bytes(_, Some(name)) => Path::new(name).file_stem()?.to_str(),
            _ => None,
        }
    }
}

/// Settings for encoding a crop.
#[derive(Clone, Debug, Default)]
pub struct CropImageOptions {
    /// MIME type. Unsupported types fall back to PNG.
    pub mime_type: Option<String>,
    /// JPEG or WebP quality from zero to one. WebP is lossless when omitted.
    /// The WebAssembly target supports only lossless WebP.
    pub quality: Option<f32>,
    /// Output width. With height alone, preserves the crop ratio.
    pub width: Option<u32>,
    /// Output height. With width alone, preserves the crop ratio.
    pub height: Option<u32>,
    /// Output mask.
    pub shape: ImageCropperShape,
    /// Explicit output filename.
    pub name: Option<String>,
}

/// Encoded image with its actual MIME type and filename.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CroppedImage {
    /// Encoded file data.
    pub bytes: Vec<u8>,
    /// MIME type of the encoded bytes.
    pub mime_type: &'static str,
    /// Suggested output filename.
    pub name: String,
}

pub(super) fn transform(image: &DynamicImage, crop: ImageCrop) -> RgbaImage {
    let mut pixels = match crop.rotation {
        ImageRotation::Deg0 => image.to_rgba8(),
        ImageRotation::Deg90 => image.rotate90().into_rgba8(),
        ImageRotation::Deg180 => image.rotate180().into_rgba8(),
        ImageRotation::Deg270 => image.rotate270().into_rgba8(),
    };
    if crop.flip_x {
        ::image::imageops::flip_horizontal_in_place(&mut pixels);
    }
    if crop.flip_y {
        ::image::imageops::flip_vertical_in_place(&mut pixels);
    }
    pixels
}

pub(super) fn invalid(message: &'static str) -> ImageError {
    io::Error::new(io::ErrorKind::InvalidInput, message).into()
}

fn dimension(value: f64) -> Result<u32, ImageError> {
    if !value.is_finite() || value > f64::from(u32::MAX) {
        return Err(invalid("Crop dimensions are too large"));
    }
    Ok(value.round().max(1.0) as u32)
}

fn buffer(width: u32, height: u32) -> Result<RgbaImage, ImageError> {
    let bytes = usize::try_from(u64::from(width) * u64::from(height))
        .ok()
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| invalid("Crop dimensions are too large"))?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(bytes)
        .map_err(|_| invalid("Crop dimensions are too large"))?;
    pixels.resize(bytes, 0);
    RgbaImage::from_raw(width, height, pixels).ok_or_else(|| invalid("Invalid crop dimensions"))
}

/// Cuts, optionally resizes and masks, then encodes a region of the source.
/// Rejects requests exceeding 512 MiB of crop and resize pixel buffers.
pub fn crop_image(
    source: ImageSource<'_>,
    crop: ImageCrop,
    options: CropImageOptions,
) -> Result<CroppedImage, ImageError> {
    if !crop.valid() {
        return Err(invalid(
            "A crop needs finite coordinates and positive dimensions",
        ));
    }
    let image = match &source {
        ImageSource::Decoded(image) => transform(image, crop),
        _ => transform(&source.load()?, crop),
    };
    let ratio = crop.width / crop.height;
    let width = options.width.map(f64::from).unwrap_or_else(|| {
        options
            .height
            .map_or(crop.width, |height| f64::from(height) * ratio)
    });
    let height = options.height.map(f64::from).unwrap_or(width / ratio);
    let (width, height) = (dimension(width)?, dimension(height)?);

    let (cw, ch) = (dimension(crop.width)?, dimension(crop.height)?);
    let pixels = |w: u32, h: u32| u128::from(w) * u128::from(h);
    let workspace = if (width, height) == (cw, ch) {
        0
    } else {
        16 * pixels(cw, height) + 4 * pixels(width, height)
    };
    if 4 * pixels(cw, ch) + workspace > 512 * 1024 * 1024 {
        return Err(invalid("Crop and resize buffers exceed 512 MiB"));
    }
    let mut region = buffer(cw, ch)?;
    let step_x = crop.width / f64::from(region.width());
    let step_y = crop.height / f64::from(region.height());
    let aligned = step_x == 1.0 && step_y == 1.0 && crop.x.fract() == 0.0 && crop.y.fract() == 0.0;
    let image_width = f64::from(image.width());
    let image_height = f64::from(image.height());
    for (column, row, output) in region.enumerate_pixels_mut() {
        let source_x = crop.x + (f64::from(column) + 0.5) * step_x;
        let source_y = crop.y + (f64::from(row) + 0.5) * step_y;
        if (0.0..image_width).contains(&source_x) && (0.0..image_height).contains(&source_y) {
            let x = (source_x - 0.5).clamp(0.0, image_width - 1.0) as f32;
            let y = (source_y - 0.5).clamp(0.0, image_height - 1.0) as f32;
            if aligned {
                *output = *image.get_pixel(source_x as u32, source_y as u32);
            } else if let Some(pixel) = ::image::imageops::interpolate_bilinear(&image, x, y) {
                *output = pixel;
            }
        }
    }
    let mut output = if region.dimensions() == (width, height) {
        region
    } else {
        ::image::imageops::resize(&region, width, height, FilterType::Lanczos3)
    };

    if options.shape == ImageCropperShape::Circle {
        let rx = f64::from(width) / 2.0;
        let ry = f64::from(height) / 2.0;
        for (x, y, pixel) in output.enumerate_pixels_mut() {
            let x = (f64::from(x) + 0.5 - rx) / rx;
            let y = (f64::from(y) + 0.5 - ry) / ry;
            let radius = x.hypot(y);
            let gradient = (x / rx).hypot(y / ry);
            let coverage = if gradient == 0.0 {
                1.0
            } else {
                ((1.0 - radius) * radius / gradient + 0.5).clamp(0.0, 1.0)
            };
            pixel[3] = (f64::from(pixel[3]) * coverage).round() as u8;
        }
    }

    let mut bytes = Vec::new();
    let (mime_type, extension) = if options.mime_type.as_deref() == Some("image/jpeg") {
        let quality = options
            .quality
            .filter(|quality| quality.is_finite())
            .unwrap_or(0.92);
        let rgb = ::image::ImageBuffer::from_fn(width, height, |x, y| {
            let [r, g, b, a] = output.get_pixel(x, y).0.map(u16::from);
            ::image::Rgb([
                (r * a / 255) as u8,
                (g * a / 255) as u8,
                (b * a / 255) as u8,
            ])
        });
        JpegEncoder::new_with_quality(&mut bytes, (quality.clamp(0.0, 1.0) * 100.0).round() as u8)
            .encode_image(&rgb)?;
        ("image/jpeg", "jpg")
    } else if options.mime_type.as_deref() == Some("image/webp") {
        match options.quality.filter(|q| q.is_finite()) {
            #[cfg(target_family = "wasm")]
            Some(_) => return Err(invalid("Lossy WebP encoding is unavailable on WebAssembly")),
            #[cfg(not(target_family = "wasm"))]
            Some(quality) => {
                let encoder = webp::Encoder::from_rgba(output.as_raw(), width, height);
                let encoded = encoder
                    .encode_simple(false, quality.clamp(0., 1.) * 100.)
                    .map_err(|_| invalid("WebP encoding failed"))?;
                bytes.extend_from_slice(&encoded);
            }
            None => DynamicImage::ImageRgba8(output)
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::WebP)?,
        }
        ("image/webp", "webp")
    } else {
        DynamicImage::ImageRgba8(output)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
        ("image/png", "png")
    };
    let name = options
        .name
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("{}.{extension}", source.stem().unwrap_or("image")));
    Ok(CroppedImage {
        bytes,
        mime_type,
        name,
    })
}
