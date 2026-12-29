//! Upstream: `image` in `@ui-sdk/core`, `packages/core/src/foundation/image/image.ts`.
//!
//! Upstream `cropImage(source, crop)` is:
//!
//! ```
//! # use gpui_ui_sdk::image::*;
//! # let photo = ::image::DynamicImage::new_rgba8(8, 8);
//! # let crop = ImageCrop { width: 4.0, height: 4.0, ..Default::default() };
//! let file = crop_image(ImageSource::Decoded(&photo), crop, CropImageOptions::default())?;
//! # Ok::<(), ::image::ImageError>(())
//! ```
//!
//! Forced adaptations:
//!
//! - `ImageRotation` `0 | 90 | 180 | 270` → variants `Deg0` to `Deg270`: a numeric
//!   union becomes an enum.
//! - `ImageSource`: Blob, File or canvas source → `Bytes`, `Path` or `Decoded`.
//!   [`crop_image_url`] loads a URL asynchronously with the application's HTTP
//!   client. Encoding covers PNG, JPEG and WebP; others fall back to PNG. Native
//!   crops use area filtering for reductions, bilinear interpolation for enlargement
//!   and approximate the canvas ellipse edge.
//! - `cropImage` returns a `File` → [`CroppedImage`] `{ bytes, r#type, name }`:
//!   no `File`.
//! - A thrown `RangeError` → [`crop_image`] returns an `ImageError`: Rust has no
//!   exceptions.
//! - Optional options → [`CropImageOptions`] implements `Default`, and `Option`
//!   fields mean upstream's default: Rust has no default parameters.
//! - `type` → `r#type`: a Rust keyword, kept as a raw identifier.
//!
//! Cut a region out of an image into a new file, like the crop an Image
//! Cropper hands back.

use std::{
    io::{self, Cursor},
    path::Path,
    time::Duration,
};

use ::image::{DynamicImage, ImageError, ImageFormat, RgbaImage, codecs::jpeg::JpegEncoder};
use futures_util::AsyncReadExt as _;
use gpui::{
    App, Task,
    http_client::{AsyncBody, HttpRequestExt as _, RedirectPolicy, Request},
};

pub(crate) fn load_image_url(url: String, cx: &App) -> Task<Result<DynamicImage, ImageError>> {
    const MAX_BYTES: u64 = 32 * 1024 * 1024;

    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let request = Request::get(url.as_str())
            .follow_redirects(RedirectPolicy::FollowAll)
            .timeout(Duration::from_secs(60))
            .body(AsyncBody::default())
            .map_err(|error| invalid(error.to_string()))?;
        if !matches!(request.uri().scheme_str(), Some("http" | "https"))
            || request.uri().host().is_none()
        {
            return Err(invalid("An image URL needs an HTTP or HTTPS origin."));
        }
        let response = client
            .send(request)
            .await
            .map_err(|error| invalid(error.to_string()))?;
        if !response.status().is_success() {
            return Err(invalid(format!(
                "Image request returned {}.",
                response.status()
            )));
        }
        let mut bytes = Vec::new();
        response
            .into_body()
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("The image response exceeds 32 MiB."));
        }
        ::image::load_from_memory(&bytes)
    })
}

/// A quarter turn clockwise, in degrees.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageRotation {
    /// `0`.
    #[default]
    Deg0,
    /// `90`.
    Deg90,
    /// `180`.
    Deg180,
    /// `270`.
    Deg270,
}

/// A region of an image, in the image's own pixels, as it shows after its
/// rotation and flips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageCrop {
    /// Pixels from the left edge of the turned image.
    pub x: f64,
    /// Pixels from the top edge of the turned image.
    pub y: f64,
    /// The region's width, in the image's own pixels.
    pub width: f64,
    /// The region's height, in the image's own pixels.
    pub height: f64,
    /// Turns the image clockwise before the region is taken. Defaults to `Deg0`.
    pub rotation: ImageRotation,
    /// Mirrors the turned image left to right. Defaults to `false`.
    #[doc(alias = "flipX")]
    pub flip_x: bool,
    /// Mirrors the turned image top to bottom. Defaults to `false`.
    #[doc(alias = "flipY")]
    pub flip_y: bool,
}

/// The shape `crop_image` keeps.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CropImageShape {
    /// `"rectangle"`: every pixel of the crop.
    #[default]
    #[doc(alias = "rectangle")]
    Rectangle,
    /// `"circle"`: the ellipse inside the crop.
    #[doc(alias = "circle")]
    Circle,
}

/// Options for `crop_image`.
#[derive(Clone, Debug, Default)]
pub struct CropImageOptions {
    /// The file's type. A type that can't be written writes PNG, which the
    /// returned file's `type` says. Defaults to `"image/png"`.
    pub r#type: Option<String>,
    /// From 0 to 1, for JPEG and WebP. Left out, JPEG uses 0.92 and WebP is
    /// lossless. On WebAssembly a lossy WebP request falls back to PNG.
    pub quality: Option<f64>,
    /// The output's width in pixels. Left out, it follows `height` at the
    /// crop's ratio, or the crop's own width.
    pub width: Option<f64>,
    /// The output's height in pixels. Left out, it follows `width` at the
    /// crop's ratio, or the crop's own height.
    pub height: Option<f64>,
    /// `Circle` keeps the ellipse inside the crop and leaves the corners
    /// transparent, which PNG and WebP keep and JPEG fills with black.
    /// Defaults to `Rectangle`.
    pub shape: CropImageShape,
    /// The file's name. Left out, it's the source file's name with the new
    /// extension, or `"image"` and the extension.
    pub name: Option<String>,
}

/// What `crop_image` reads: an image file or decoded pixels.
#[derive(Debug)]
pub enum ImageSource<'a> {
    /// Decoded pixels, like anything a canvas draws.
    Decoded(&'a DynamicImage),
    /// An encoded image with its file name, like a `Blob` or a `File`.
    Bytes(&'a [u8], Option<&'a str>),
    /// An image file on disk, in place of a URL.
    Path(&'a Path),
}

/// The file `crop_image` returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CroppedImage {
    /// The encoded file.
    pub bytes: Vec<u8>,
    /// The type the bytes were written in.
    pub r#type: &'static str,
    /// The file's name.
    pub name: String,
}

impl ImageSource<'_> {
    pub(crate) fn load(&self) -> Result<DynamicImage, ImageError> {
        match self {
            Self::Decoded(image) => Ok((*image).clone()),
            Self::Bytes(bytes, _) => ::image::load_from_memory(bytes),
            Self::Path(path) => ::image::ImageReader::open(path)?
                .with_guessed_format()?
                .decode(),
        }
    }

    /// The source file's name without its extension, when it has a name.
    pub(crate) fn stem(&self) -> Option<&str> {
        let name = match self {
            Self::Bytes(_, Some(name)) => *name,
            Self::Path(path) => path.file_name()?.to_str()?,
            _ => return None,
        };
        if name.is_empty() {
            return None;
        }
        Some(name.rfind('.').map_or(name, |dot| &name[..dot]))
    }
}

pub(crate) fn transform(image: &DynamicImage, crop: ImageCrop) -> RgbaImage {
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

pub(crate) fn invalid(message: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ImageError {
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

fn output_size(crop: ImageCrop, options: &CropImageOptions) -> Result<(u32, u32), ImageError> {
    let ratio = crop.width / crop.height;
    let width = options
        .width
        .unwrap_or_else(|| options.height.map_or(crop.width, |height| height * ratio));
    let height = options.height.unwrap_or(width / ratio);
    Ok((dimension(width)?, dimension(height)?))
}

fn validate_crop_area(crop: ImageCrop) -> Result<(), ImageError> {
    if crop.width.is_finite() && crop.height.is_finite() && crop.width > 0.0 && crop.height > 0.0 {
        Ok(())
    } else {
        Err(invalid("A crop needs a width and a height above 0."))
    }
}

fn sample_image(image: &RgbaImage, x: f64, y: f64, step_x: f64, step_y: f64) -> ::image::Rgba<u8> {
    // Average each output pixel's source area. A footprint of one source pixel
    // gives bilinear interpolation when enlarging. Shrinking needs the wider
    // footprint so fine features between sample centers still contribute.
    let footprint = |center: f64, step: f64, extent: u32| {
        let radius = step.max(1.) * 0.5;
        let start = (center - radius).max(0.);
        let end = (center + radius).min(f64::from(extent));
        (start as u32..end.ceil() as u32).map(move |i| {
            let left = f64::from(i);
            (i, end.min(left + 1.) - start.max(left))
        })
    };
    let columns = footprint(x, step_x, image.width());
    let mut weighted = [0.0; 4];
    let mut area = 0.;
    for (row, wy) in footprint(y, step_y, image.height()) {
        for (column, wx) in columns.clone() {
            let pixel = image.get_pixel(column, row);
            // Weight premultiplied colors so transparent pixels cannot tint their neighbors.
            let alpha = f64::from(pixel[3]) * wx * wy;
            for i in 0..3 {
                weighted[i] += f64::from(pixel[i]) * alpha;
            }
            weighted[3] += alpha;
            area += wx * wy;
        }
    }
    let alpha = (weighted[3] / area).round() as u8;
    if alpha == 0 {
        return ::image::Rgba([0; 4]);
    }
    let channel = |i: usize| (weighted[i] / weighted[3]).round() as u8;
    ::image::Rgba([channel(0), channel(1), channel(2), alpha])
}

fn draw_crop(
    image: &RgbaImage,
    crop: ImageCrop,
    (width, height): (u32, u32),
) -> Result<RgbaImage, ImageError> {
    // The canvas clips the transformed source to the requested output. Sampling the
    // source directly keeps pixels next to a crop edge available for filtering.
    if u64::from(width) * u64::from(height) > 128 * 1024 * 1024 {
        return Err(invalid("The crop buffer exceeds 512 MiB"));
    }
    let mut output = buffer(width, height)?;
    let step_x = crop.width / f64::from(width);
    let step_y = crop.height / f64::from(height);
    let image_width = f64::from(image.width());
    let image_height = f64::from(image.height());
    let (x, y) = if crop.x.is_finite() && crop.y.is_finite() {
        (crop.x, crop.y)
    } else {
        // Canvas ignores translate() if either coordinate is non-finite.
        (image_width / 2.0, image_height / 2.0)
    };
    for (column, row, pixel) in output.enumerate_pixels_mut() {
        let source_x = x + (f64::from(column) + 0.5) * step_x;
        let source_y = y + (f64::from(row) + 0.5) * step_y;
        if (0.0..image_width).contains(&source_x) && (0.0..image_height).contains(&source_y) {
            *pixel = sample_image(image, source_x, source_y, step_x, step_y);
        }
    }
    Ok(output)
}

fn clip_ellipse(output: &mut RgbaImage) {
    let rx = f64::from(output.width()) / 2.0;
    let ry = f64::from(output.height()) / 2.0;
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
        if pixel[3] == 0 {
            *pixel = ::image::Rgba([0; 4]);
        }
    }
}

fn encode(
    output: RgbaImage,
    r#type: &str,
    quality: Option<f64>,
) -> Result<(Vec<u8>, &'static str), ImageError> {
    // Like a canvas, a quality outside 0 to 1 means the default.
    let quality = quality.filter(|quality| (0.0..=1.0).contains(quality));
    let requested_type = r#type.to_ascii_lowercase();
    let r#type = requested_type.as_str();
    #[cfg(target_family = "wasm")]
    let r#type = if r#type == "image/webp" && quality.is_some() {
        "image/png"
    } else {
        r#type
    };
    let mut bytes = Vec::new();
    let (width, height) = output.dimensions();
    let written = match r#type {
        "image/jpeg" => {
            let rgb = ::image::ImageBuffer::from_fn(width, height, |x, y| {
                let [r, g, b, a] = output.get_pixel(x, y).0.map(u16::from);
                ::image::Rgb([
                    (r * a / 255) as u8,
                    (g * a / 255) as u8,
                    (b * a / 255) as u8,
                ])
            });
            let quality = (quality.unwrap_or(0.92) * 100.0).round() as u8;
            JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(&rgb)?;
            "image/jpeg"
        }
        #[cfg(not(target_family = "wasm"))]
        "image/webp" if let Some(quality) = quality => {
            let encoded = webp::Encoder::from_rgba(output.as_raw(), width, height)
                .encode_simple(false, (quality * 100.0) as f32)
                .map_err(|_| invalid("WebP encoding failed"))?;
            bytes.extend_from_slice(&encoded);
            "image/webp"
        }
        "image/webp" => {
            DynamicImage::ImageRgba8(output)
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::WebP)?;
            "image/webp"
        }
        _ => {
            DynamicImage::ImageRgba8(output)
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
            "image/png"
        }
    };
    Ok((bytes, written))
}

fn name_of(source: &ImageSource<'_>, r#type: &str, name: Option<String>) -> String {
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        return name;
    }
    let extension = match r#type {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        _ => r#type.split('/').nth(1).unwrap_or("png"),
    };
    format!("{}.{extension}", source.stem().unwrap_or("image"))
}

/// Cuts a region out of an image and returns it as a new image file. The
/// region is in the image's own pixels, after `rotation` and the flips, as
/// an Image Cropper hands it back.
///
/// # Errors
///
/// Returns an [`ImageError`] when the crop has no area, when the source can't
/// be read or decoded, when the crop or output size is too large (buffers
/// over 512 MiB), or when encoding fails.
///
/// ```no_run
/// # use gpui_ui_sdk::image::*;
/// # let photo: &[u8] = &[];
/// let avatar = crop_image(
///     ImageSource::Bytes(photo, Some("photo.jpg")),
///     ImageCrop { x: 120.0, y: 40.0, width: 600.0, height: 600.0, ..Default::default() },
///     CropImageOptions {
///         r#type: Some("image/webp".into()),
///         width: Some(256.0),
///         shape: CropImageShape::Circle,
///         ..Default::default()
///     },
/// );
/// ```
#[doc(alias = "cropImage")]
pub fn crop_image(
    source: ImageSource<'_>,
    crop: ImageCrop,
    options: CropImageOptions,
) -> Result<CroppedImage, ImageError> {
    validate_crop_area(crop)?;
    let loaded;
    let image = match &source {
        ImageSource::Decoded(image) => *image,
        _ => {
            loaded = source.load()?;
            &loaded
        }
    };
    if image.width() == 0 || image.height() == 0 {
        return Err(invalid("The source image has no pixels."));
    }
    let image = transform(image, crop);
    let size = output_size(crop, &options)?;
    let mut output = draw_crop(&image, crop, size)?;
    if options.shape == CropImageShape::Circle {
        clip_ellipse(&mut output);
    }
    let (bytes, r#type) = encode(
        output,
        options.r#type.as_deref().unwrap_or("image/png"),
        options.quality,
    )?;
    Ok(CroppedImage {
        bytes,
        r#type,
        name: name_of(&source, r#type, options.name),
    })
}

/// Loads and crops a caller-provided HTTP or HTTPS URL using the GPUI app's
/// HTTP client. By default the output is named `image` with its file extension.
///
/// The task returns an error if the request, decode, or crop fails.
pub fn crop_image_url(
    url: impl Into<String>,
    crop: ImageCrop,
    options: CropImageOptions,
    cx: &App,
) -> Task<Result<CroppedImage, ImageError>> {
    if let Err(error) = validate_crop_area(crop) {
        return Task::ready(Err(error));
    }
    let load = load_image_url(url.into(), cx);
    cx.background_executor().spawn(async move {
        let image = load.await?;
        crop_image(ImageSource::Decoded(&image), crop, options)
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image")))]
mod tests {
    use super::*;
    use ::image::{Rgb, RgbImage, Rgba};

    fn crop(x: f64, y: f64, width: f64, height: f64) -> ImageCrop {
        ImageCrop {
            x,
            y,
            width,
            height,
            ..ImageCrop::default()
        }
    }

    fn decode(file: &CroppedImage) -> RgbaImage {
        ::image::load_from_memory(&file.bytes).unwrap().into_rgba8()
    }

    // 100 by 50 like upstream's bitmap, with each pixel naming its own place.
    fn photo() -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_fn(100, 50, |x, y| {
            Rgba([x as u8, y as u8, 0, 255])
        }))
    }

    fn encoded(image: &DynamicImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn cuts_the_region_at_its_own_size_as_png_named_after_the_source() {
        let bytes = encoded(&photo());
        let file = crop_image(
            ImageSource::Bytes(&bytes, Some("beach.jpeg")),
            crop(10.0, 20.0, 50.0, 25.0),
            CropImageOptions::default(),
        )
        .unwrap();
        let pixels = decode(&file);
        assert_eq!(pixels.dimensions(), (50, 25));
        assert_eq!(pixels.get_pixel(0, 0).0, [10, 20, 0, 255]);
        assert_eq!(pixels.get_pixel(49, 24).0, [59, 44, 0, 255]);
        assert_eq!(
            (file.name.as_str(), file.r#type),
            ("beach.png", "image/png")
        );
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    async fn url_crop_uses_the_app_client_and_reports_http_errors(cx: &mut gpui::TestAppContext) {
        use gpui::http_client::{FakeHttpClient, Response};

        let bytes = encoded(&photo());
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(move |request| {
                let bytes = bytes.clone();
                async move {
                    assert_eq!(request.uri().host(), Some("example.com"));
                    let (status, bytes) = match request.uri().path() {
                        "/photo.jpg" => (200, bytes),
                        "/corrupt.jpg" => (200, vec![0, 1, 2]),
                        _ => (404, bytes),
                    };
                    Ok(Response::builder()
                        .status(status)
                        .body(AsyncBody::from(bytes))?)
                }
            }));
        });
        let run = |url| {
            cx.update(|cx| crop_image_url(url, crop(4.0, 8.0, 2.0, 3.0), Default::default(), cx))
        };
        let file = run("https://example.com/photo.jpg").await.unwrap();
        assert_eq!(file.name, "image.png");
        assert_eq!(decode(&file).get_pixel(0, 0).0, [4, 8, 0, 255]);
        assert!(
            run("https://example.com/missing.jpg")
                .await
                .unwrap_err()
                .to_string()
                .contains("404")
        );
        assert!(run("https://example.com/corrupt.jpg").await.is_err());
        assert!(run("file:///photo.jpg").await.is_err());

        let invalid_region = cx.update(|cx| {
            crop_image_url(
                "https://unused.invalid/photo.jpg",
                crop(0.0, 0.0, 0.0, 3.0),
                Default::default(),
                cx,
            )
        });
        assert!(
            invalid_region
                .await
                .unwrap_err()
                .to_string()
                .contains("A crop needs a width and a height above 0.")
        );
    }

    #[test]
    fn scales_to_an_output_width_keeping_the_crops_ratio() {
        let source = DynamicImage::ImageRgb8(RgbImage::from_fn(100, 50, |x, y| {
            Rgb(match (x, y) {
                (0..20, 0..20) => [255, 0, 0],
                (20..40, 0..20) => [0, 255, 0],
                _ => [0, 0, 255],
            })
        }));
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.0, 0.0, 40.0, 20.0),
            CropImageOptions {
                width: Some(400.0),
                r#type: Some("image/webp".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.name.as_str(), file.r#type),
            ("image.webp", "image/webp")
        );
        assert_eq!(
            ::image::guess_format(&file.bytes).unwrap(),
            ImageFormat::WebP
        );
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgb8();
        assert_eq!(pixels.dimensions(), (400, 200));
        let [r, g, b] = pixels.get_pixel(100, 100).0;
        assert!(r > 240 && g < 15 && b < 15);
        let [r, g, b] = pixels.get_pixel(300, 100).0;
        assert!(r < 15 && g > 240 && b < 15);
    }

    #[test]
    fn turns_the_image_before_taking_the_region_with_x_and_y_in_the_turned_image() {
        let file = crop_image(
            ImageSource::Decoded(&photo()),
            ImageCrop {
                rotation: ImageRotation::Deg90,
                ..crop(0.0, 0.0, 50.0, 100.0)
            },
            CropImageOptions::default(),
        )
        .unwrap();
        let pixels = decode(&file);
        assert_eq!(pixels.dimensions(), (50, 100));
        // The image's top-left corner lands at the top right, as a quarter turn clockwise puts it.
        assert_eq!(pixels.get_pixel(49, 0).0, [0, 0, 0, 255]);
        assert_eq!(pixels.get_pixel(0, 99).0, [99, 49, 0, 255]);
    }

    #[test]
    fn mirrors_the_turned_image() {
        let file = crop_image(
            ImageSource::Decoded(&photo()),
            ImageCrop {
                flip_x: true,
                ..crop(0.0, 0.0, 100.0, 50.0)
            },
            CropImageOptions::default(),
        )
        .unwrap();
        let pixels = decode(&file);
        assert_eq!(pixels.get_pixel(99, 0).0, [0, 0, 0, 255]);
        assert_eq!(pixels.get_pixel(0, 49).0, [99, 49, 0, 255]);
    }

    #[test]
    fn a_circle_clips_to_the_ellipse_inside_the_output() {
        let source =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(100, 50, Rgba([40, 80, 120, 255])));
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.0, 0.0, 50.0, 50.0),
            CropImageOptions {
                width: Some(200.0),
                shape: CropImageShape::Circle,
                ..Default::default()
            },
        )
        .unwrap();
        let pixels = decode(&file);
        assert_eq!(pixels.dimensions(), (200, 200));
        for (x, y) in [(0, 0), (199, 0), (0, 199), (199, 199), (20, 20)] {
            assert_eq!(pixels.get_pixel(x, y)[3], 0);
        }
        for (x, y) in [(100, 100), (1, 100), (198, 100), (100, 1), (100, 198)] {
            assert_eq!(pixels.get_pixel(x, y).0, [40, 80, 120, 255]);
        }
    }

    #[test]
    fn names_the_file_by_the_type_written() {
        let bytes = encoded(&DynamicImage::new_rgb8(10, 10));
        let file = crop_image(
            ImageSource::Bytes(&bytes, None),
            crop(0.0, 0.0, 10.0, 10.0),
            CropImageOptions {
                r#type: Some("image/avif".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.name.as_str(), file.r#type),
            ("image.png", "image/png")
        );
        assert_eq!(
            ::image::guess_format(&file.bytes).unwrap(),
            ImageFormat::Png
        );
    }

    #[test]
    fn a_crop_with_no_area_throws() {
        for (width, height) in [(0.0, 10.0), (10.0, -1.0), (f64::NAN, 10.0)] {
            assert!(
                crop_image(
                    ImageSource::Decoded(&DynamicImage::new_rgb8(10, 10)),
                    crop(0.0, 0.0, width, height),
                    CropImageOptions::default(),
                )
                .is_err()
            );
        }
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn path_sources_use_the_file_name_and_report_io_errors() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/demos/image_cropper/photo.png",
        ));
        let region = crop(0.0, 0.0, 1.0, 1.0);
        let file = crop_image(ImageSource::Path(path), region, Default::default()).unwrap();
        assert_eq!(
            (file.name.as_str(), file.r#type),
            ("photo.png", "image/png")
        );
        let directory = path.parent().unwrap();
        let error =
            crop_image(ImageSource::Path(directory), region, Default::default()).unwrap_err();
        assert!(matches!(error, ImageError::IoError(_)));
    }

    #[test]
    fn height_and_explicit_name_work_independently_of_source_and_format() {
        let source = DynamicImage::new_rgb8(4, 2);
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.0, 0.0, 4.0, 2.0),
            CropImageOptions {
                height: Some(3.4),
                name: Some("export".into()),
                r#type: Some("unsupported/type".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(decode(&file).dimensions(), (7, 3));
        assert_eq!((file.name.as_str(), file.r#type), ("export", "image/png"));
    }

    #[test]
    fn a_decoded_source_with_no_pixels_is_rejected() {
        for (width, height) in [(0, 10), (10, 0)] {
            let image = DynamicImage::new_rgb8(width, height);
            assert!(
                crop_image(
                    ImageSource::Decoded(&image),
                    crop(0.0, 0.0, 2.0, 2.0),
                    CropImageOptions::default(),
                )
                .is_err()
            );
        }
    }

    #[test]
    fn rotates_then_flips() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| {
            Rgba([(x + y * 3) as u8, 30, 200, 255])
        }));
        let crop = ImageCrop {
            rotation: ImageRotation::Deg90,
            flip_x: true,
            ..crop(0.0, 1.0, 2.0, 2.0)
        };
        let file = crop_image(ImageSource::Decoded(&source), crop, Default::default()).unwrap();
        assert_eq!(file.name, "image.png");
        let pixels = decode(&file);
        assert_eq!(pixels.dimensions(), (2, 2));
        assert_eq!(
            pixels.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>(),
            [1, 4, 2, 5]
        );
    }

    #[test]
    fn clockwise_crop_uses_turned_coordinates() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| {
            Rgba([(x + y * 3) as u8, 0, 0, 255])
        }));
        let crop = ImageCrop {
            rotation: ImageRotation::Deg90,
            ..crop(0.0, 0.0, 2.0, 3.0)
        };
        let file = crop_image(ImageSource::Decoded(&source), crop, Default::default()).unwrap();
        let pixels = decode(&file);
        assert_eq!(pixels.dimensions(), (2, 3));
        assert_eq!(
            pixels.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>(),
            [3, 0, 4, 1, 5, 2]
        );
    }

    #[test]
    fn horizontal_flip_mirrors_pixels() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| {
            Rgba([(x + y * 3) as u8, 0, 0, 255])
        }));
        let crop = ImageCrop {
            flip_x: true,
            ..crop(0.0, 0.0, 3.0, 2.0)
        };
        let file = crop_image(ImageSource::Decoded(&source), crop, Default::default()).unwrap();
        assert_eq!(
            decode(&file)
                .pixels()
                .map(|pixel| pixel[0])
                .collect::<Vec<_>>(),
            [2, 1, 0, 5, 4, 3]
        );
    }

    #[test]
    fn samples_fractional_crop_coordinates() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(2, 1, |x, _| {
            Rgba([(x * 255) as u8, 0, 0, 255])
        }));
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.5, 0.0, 1.0, 1.0),
            CropImageOptions::default(),
        )
        .unwrap();
        assert!((127..=128).contains(&decode(&file).get_pixel(0, 0)[0]));
    }

    #[test]
    fn scaled_crop_samples_across_the_crop_edge() {
        let source = DynamicImage::ImageRgba8(
            RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap(),
        );
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.0, 0.0, 1.0, 1.0),
            CropImageOptions {
                width: Some(4.0),
                height: Some(1.0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            decode(&file).into_raw(),
            [
                255, 0, 0, 255, 255, 0, 0, 255, 223, 0, 32, 255, 159, 0, 96, 255
            ],
        );
    }

    #[test]
    fn reduction_includes_detail_between_pixel_centers() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(8, 1, |x, _| {
            if x % 4 == 0 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 255, 0, 0])
            }
        }));
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0., 0., 8., 1.),
            CropImageOptions {
                width: Some(2.),
                height: Some(1.),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(decode(&file).into_raw(), [255, 0, 0, 64, 255, 0, 0, 64]);
    }

    #[test]
    fn fractional_sampling_does_not_bleed_hidden_rgb() {
        let source = DynamicImage::ImageRgba8(
            RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 0]).unwrap(),
        );
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.5, 0.0, 1.0, 1.0),
            CropImageOptions::default(),
        )
        .unwrap();
        assert_eq!(decode(&file).into_raw(), [255, 0, 0, 128]);
    }

    #[test]
    fn scaled_crop_leaves_pixels_outside_the_image_transparent() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255])));
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(-0.75, 0.0, 1.0, 1.0),
            CropImageOptions {
                width: Some(4.0),
                height: Some(1.0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            decode(&file).into_raw(),
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 255],
        );
    }

    #[test]
    fn image_type_matches_ascii_case_insensitively() {
        let file = crop_image(
            ImageSource::Decoded(&photo()),
            crop(0.0, 0.0, 1.0, 1.0),
            CropImageOptions {
                r#type: Some("IMAGE/JPEG".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.r#type, file.name.as_str()),
            ("image/jpeg", "image.jpg")
        );
        assert_eq!(
            ::image::guess_format(&file.bytes).unwrap(),
            ImageFormat::Jpeg
        );
    }

    #[test]
    fn jpeg_fills_circle_corners_with_black() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_pixel(16, 8, Rgba([255; 4])));
        let options = CropImageOptions {
            width: Some(32.0),
            shape: CropImageShape::Circle,
            ..CropImageOptions::default()
        };
        let png = crop_image(
            ImageSource::Decoded(&source),
            crop(0.0, 0.0, 16.0, 8.0),
            options.clone(),
        )
        .unwrap();
        let pixels = decode(&png);
        assert_eq!(pixels.dimensions(), (32, 16));
        assert_eq!(pixels.get_pixel(0, 0)[3], 0);
        assert_eq!(pixels.get_pixel(16, 8)[3], 255);
        let jpeg = crop_image(
            ImageSource::Bytes(&png.bytes, Some("photo.png")),
            crop(0.0, 0.0, 32.0, 16.0),
            CropImageOptions {
                r#type: Some("image/jpeg".into()),
                ..options
            },
        )
        .unwrap();
        assert_eq!(
            (jpeg.name.as_str(), jpeg.r#type),
            ("photo.jpg", "image/jpeg")
        );
        let rgb = ::image::load_from_memory(&jpeg.bytes).unwrap().into_rgb8();
        assert!(rgb.get_pixel(0, 0)[0] < 20);
        assert!(rgb.get_pixel(16, 8)[0] > 235);
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn webp_quality_changes_the_encoded_image() {
        let source = DynamicImage::ImageRgb8(RgbImage::from_fn(96, 96, |x, y| {
            Rgb([(x * 3) as u8, (y * 3) as u8, (x * y) as u8])
        }));
        let encode = |quality| {
            crop_image(
                ImageSource::Decoded(&source),
                crop(0., 0., 96., 96.),
                CropImageOptions {
                    r#type: Some("image/webp".into()),
                    quality: Some(quality),
                    ..Default::default()
                },
            )
            .unwrap()
            .bytes
        };
        let (low, high) = (encode(0.1), encode(0.9));
        assert!(low.len() < high.len());
        for bytes in [low, high] {
            assert_eq!(::image::load_from_memory(&bytes).unwrap().width(), 96);
        }
    }

    #[cfg(target_family = "wasm")]
    #[test]
    fn lossy_webp_requests_fall_back_to_png_on_wasm() {
        let source = DynamicImage::new_rgb8(2, 2);
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop(0.0, 0.0, 2.0, 2.0),
            CropImageOptions {
                r#type: Some("image/webp".into()),
                quality: Some(0.9),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.name.as_str(), file.r#type),
            ("image.png", "image/png")
        );
        assert_eq!(
            ::image::guess_format(&file.bytes).unwrap(),
            ImageFormat::Png
        );
    }

    #[test]
    fn names_follow_the_source_file_name_up_to_its_last_dot() {
        let bytes = encoded(&DynamicImage::new_rgb8(2, 2));
        for (source, expected) in [
            (Some("archive.tar.gz"), "archive.tar.png"),
            (Some("photo"), "photo.png"),
            (Some(""), "image.png"),
        ] {
            let file = crop_image(
                ImageSource::Bytes(&bytes, source),
                crop(0.0, 0.0, 2.0, 2.0),
                CropImageOptions::default(),
            )
            .unwrap();
            assert_eq!(file.name, expected);
        }
    }
}
