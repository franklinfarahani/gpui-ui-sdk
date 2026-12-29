//! Composable image cropping from `components/image-cropper/image-cropper.ts`.
//!
//! Give [`ImageCropper`] an [`ImageCropperOptions::src`] file path, or supply
//! already decoded pixels. GPUI measures parts directly and uses native
//! focus and input events in place of browser layout and DOM events.

mod api;
mod geometry;
mod parts;
pub use api::*;
pub use parts::*;

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

fn configured_image_url(source: &Path) -> Option<&str> {
    source.to_str().filter(|source| {
        source.split_once("://").is_some_and(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
        })
    })
}

fn same_configured_source(previous: Option<&Path>, current: Option<&Path>) -> bool {
    match (previous, current) {
        (Some(previous), Some(current)) => {
            match (
                configured_image_url(previous),
                configured_image_url(current),
            ) {
                (None, None) => previous == current,
                (previous, current) => previous == current,
            }
        }
        (None, None) => true,
        _ => false,
    }
}

use ::image::{DynamicImage, Frame, ImageError};
use geometry::Layout;
use gpui::{
    AnyElement, App, Bounds, Context, Corners, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, PinchEvent, Pixels,
    Point, Render, RenderImage, ScrollEvent, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, TouchDragEvent, TouchPhase, Window, accesskit::Role, canvas,
    container_query, div, point, px,
};

use crate::kernel::{ChangeSource, EventDetails, InputEvent, dispatch, with_source};

use crate::image::{self, CropImageShape, ImageSource};
pub use crate::image::{ImageCrop, ImageRotation};

pub use geometry::ImageCropperHandlePosition;

/// The selection's shape: `"rectangle"` or `"circle"`, the same values as
/// `CropImageOptions::shape`.
pub type ImageCropperShape = CropImageShape;

fn rect(x: f64, y: f64, width: f64, height: f64) -> ImageCrop {
    ImageCrop {
        x,
        y,
        width,
        height,
        ..ImageCrop::default()
    }
}

fn finite(crop: ImageCrop) -> bool {
    [crop.x, crop.y, crop.width, crop.height]
        .into_iter()
        .all(f64::is_finite)
}

fn valid(crop: ImageCrop) -> bool {
    finite(crop) && crop.width > 0.0 && crop.height > 0.0
}

/// How the selection and image move.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageCropperMode {
    /// Move or resize a selection over the full image.
    #[default]
    #[allow(non_camel_case_types)]
    r#box,
    /// Pan and zoom the image behind a fixed selection.
    #[doc(alias = "frame")]
    Frame,
}

/// The axis mirrored after rotation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageCropperFlipDirection {
    /// Mirror from left to right.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Mirror from top to bottom.
    #[doc(alias = "vertical")]
    Vertical,
}

/// Behavior and presentation settings for the native cropper.
#[derive(Clone)]
pub struct ImageCropperOptions {
    /// Local image path or an HTTP(S) URL passed as a native path string.
    /// An HTTP(S) source loads through the app's HTTP client.
    pub src: Option<PathBuf>,
    /// Controller attached to this cropper.
    pub controller: Option<ImageCropperController>,
    /// Marks the primitive for diagnostic tracing.
    pub debug: bool,
    /// Receives cancellable crop proposals.
    #[doc(alias = "onCropChange")]
    pub on_crop_change: Option<ImageCropperChange>,
    /// Receives completed crop changes.
    #[doc(alias = "onCropCommit")]
    pub on_crop_commit: Option<ImageCropperCommit>,
    /// How the image and selection move.
    pub mode: ImageCropperMode,
    /// Outline of the selection.
    pub shape: ImageCropperShape,
    /// Fixed crop width divided by height.
    #[doc(alias = "aspectRatio")]
    pub aspect_ratio: Option<f64>,
    /// Minimum width in image pixels.
    #[doc(alias = "minWidth")]
    pub min_width: f64,
    /// Minimum height in image pixels.
    #[doc(alias = "minHeight")]
    pub min_height: f64,
    /// Maximum magnification relative to the largest crop at its ratio.
    #[doc(alias = "maxZoom")]
    pub max_zoom: f64,
    /// Prevent interaction and programmatic crop changes.
    pub disabled: bool,
    /// Owner-controlled crop. Use `set_options` to accept a proposed crop.
    pub crop: Option<ImageCrop>,
    /// Crop for the first successfully loaded source.
    #[doc(alias = "defaultCrop")]
    pub default_crop: Option<ImageCrop>,
}

impl Default for ImageCropperOptions {
    fn default() -> Self {
        Self {
            src: None,
            controller: None,
            debug: false,
            on_crop_change: None,
            on_crop_commit: None,
            mode: ImageCropperMode::r#box,
            shape: ImageCropperShape::Rectangle,
            aspect_ratio: None,
            min_width: 1.0,
            min_height: 1.0,
            max_zoom: 10.0,
            disabled: false,
            crop: None,
            default_crop: None,
        }
    }
}

impl ImageCropperOptions {
    fn aspect(&self) -> Option<f64> {
        self.aspect_ratio
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
    }
}

/// The interaction that changed a crop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageCropperCropChangeReason {
    /// A source became available.
    #[doc(alias = "image-load")]
    ImageLoad,
    /// Pointer drag.
    #[doc(alias = "drag")]
    Drag,
    /// Native pinch gesture.
    #[doc(alias = "pinch")]
    Pinch,
    /// Pointer wheel zoom.
    #[doc(alias = "wheel")]
    Wheel,
    /// Keyboard pan or resize.
    #[doc(alias = "step-key")]
    StepKey,
    /// Keyboard zoom.
    #[doc(alias = "zoom-key")]
    ZoomKey,
    /// Keyboard rotation.
    #[doc(alias = "rotate-key")]
    RotateKey,
    /// A zoom control changed.
    #[doc(alias = "zoom-input")]
    ZoomInput,
    /// A rotation control was pressed.
    #[doc(alias = "rotate-press")]
    RotatePress,
    /// A flip control was pressed.
    #[doc(alias = "flip-press")]
    FlipPress,
    /// A new aspect ratio requires a fitted crop.
    #[doc(alias = "aspect-ratio-change")]
    AspectRatioChange,
    /// A caller set the crop.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Emitted for each change to the current crop.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CropChanged {
    /// Crop after the change.
    pub crop: ImageCrop,
    /// Cause of the change.
    pub reason: ImageCropperCropChangeReason,
}

/// Emitted when an interaction ends with a changed crop or a crop is initialized.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CropCommitted {
    /// Crop before the interaction, or the initial crop for an image-load commit.
    pub previous: ImageCrop,
    /// Crop after the interaction.
    pub crop: ImageCrop,
    /// Cause of the change.
    pub reason: ImageCropperCropChangeReason,
}

#[derive(Debug)]
struct Drag {
    started: bool,
    start: Point<Pixels>,
    crop: ImageCrop,
    handle: Option<ImageCropperHandlePosition>,
    last_move: Option<InputEvent>,
    pan: bool,
    touch: bool,
    scale: f64,
}

// A freshly supplied buffer has no stable source identity.
enum CropFor {
    Configured(Option<PathBuf>),
    Pixels,
}

struct Pinch {
    crop: ImageCrop,
    anchor: (f64, f64),
    selection: Bounds<Pixels>,
    factor: f64,
    last: PinchEvent,
}

type CropperRenderer = Rc<dyn Fn(&ImageCropperParts, &mut Window, &mut App) -> AnyElement>;

/// A focusable native image crop editor. Use its GPUI entity to drive it from
/// external controls and subscribe to crop changes and commits.
pub struct ImageCropper {
    render_parts: Option<CropperRenderer>,
    label: SharedString,
    focus: FocusHandle,
    handles: [FocusHandle; 8],
    options: ImageCropperOptions,
    source: Option<DynamicImage>,
    loading: Option<Task<()>>,
    event: Option<InputEvent>,
    load_error: bool,
    crop_for: CropFor,
    display: Option<Arc<RenderImage>>,
    crop: Option<ImageCrop>,
    drag: Option<Drag>,
    // A controlled owner may not have echoed the last accepted proposal by release.
    start: Option<ImageCrop>,
    changed: Option<ImageCrop>,
    pinch_change: Option<Pinch>,
    wheel_commit: Option<Task<()>>,
    activation: Option<Subscription>,
}

use ImageCropperCropChangeReason as Reason;

fn agent_crop(value: &serde_json::Value) -> Result<ImageCrop, String> {
    let edge = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .ok_or("A crop has a number for each of x, y, width and height.")
    };
    let flip = |key: &str| {
        value
            .get(key)
            .map_or(Ok(false), |v| v.as_bool().ok_or("Expected a boolean flip."))
    };
    let rotation = match value.get("rotation").map(serde_json::Value::as_f64) {
        None | Some(Some(0.)) => ImageRotation::Deg0,
        Some(Some(90.)) => ImageRotation::Deg90,
        Some(Some(180.)) => ImageRotation::Deg180,
        Some(Some(270.)) => ImageRotation::Deg270,
        _ => return Err("Expected a quarter turn in degrees.".into()),
    };
    Ok(ImageCrop {
        x: edge("x")?,
        y: edge("y")?,
        width: edge("width")?,
        height: edge("height")?,
        rotation,
        flip_x: flip("flipX")?,
        flip_y: flip("flipY")?,
    })
}

impl crate::agent::Control for ImageCropper {
    fn name(&self) -> (&str, &str) {
        ("image-cropper", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        let mut state = crate::agent::State::default();
        let crop = self.crop.map(|crop| {
            let rotation = match crop.rotation {
                ImageRotation::Deg0 => 0,
                ImageRotation::Deg90 => 90,
                ImageRotation::Deg180 => 180,
                ImageRotation::Deg270 => 270,
            };
            serde_json::json!({"x":crop.x,"y":crop.y,"width":crop.width,"height":crop.height,
                "rotation":rotation,"flipX":crop.flip_x,"flipY":crop.flip_y})
        });
        state
            .properties
            .insert("crop".into(), crop.unwrap_or_default());
        state.properties.insert("zoom".into(), self.zoom().into());
        if self.options.disabled {
            state.properties.insert("disabled".into(), true.into());
        } else if self.current().is_some() {
            state
                .actions
                .extend(["setCrop", "rotate", "flip", "setZoom"]);
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (crop, natural) = self
            .current()
            .filter(|_| !self.options.disabled)
            .ok_or("The cropper is unavailable")?;
        let done = match (action, args) {
            ("setCrop", [value]) => {
                let next = geometry::limit(agent_crop(value)?, natural, &self.options);
                next == crop || self.step(next, Reason::Imperative, cx)
            }
            ("rotate", []) => self.rotate_step(true, Reason::Imperative, cx),
            ("rotate", [direction]) => {
                let clockwise = match direction.as_f64() {
                    Some(1.) => true,
                    Some(-1.) => false,
                    _ => return Err("Expected 1 or -1 for rotation.".into()),
                };
                self.rotate_step(clockwise, Reason::Imperative, cx)
            }
            ("flip", []) => self.flip_with(
                ImageCropperFlipDirection::Horizontal,
                Reason::Imperative,
                cx,
            ),
            ("flip", [direction]) => {
                let axis = match direction.as_str() {
                    Some("horizontal") => ImageCropperFlipDirection::Horizontal,
                    Some("vertical") => ImageCropperFlipDirection::Vertical,
                    _ => return Err("Expected horizontal or vertical.".into()),
                };
                self.flip_with(axis, Reason::Imperative, cx)
            }
            ("setZoom", [zoom]) => {
                let zoom = zoom.as_f64().ok_or("Expected a zoom level")?;
                let target = geometry::zoom(crop, natural, &self.options, zoom, None);
                crop == target || self.step(target, Reason::Imperative, cx)
            }
            _ => {
                return Err("Expected setCrop, rotate, flip or setZoom with its arguments.".into());
            }
        };
        if done {
            Ok(())
        } else {
            Err("Crop change was refused".into())
        }
    }
}

impl ImageCropper {
    /// Creates an empty editor. Load a source with `set_source`.
    pub fn new(
        label: impl Into<SharedString>,
        options: ImageCropperOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut cropper = Self {
            render_parts: None,
            label: label.into(),
            focus: cx.focus_handle().tab_stop(true),
            handles: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            crop: options
                .crop
                .or(options.default_crop)
                .filter(|crop| valid(*crop)),
            crop_for: CropFor::Configured(options.src.clone()),
            options,
            source: None,
            loading: None,
            event: None,
            load_error: false,

            display: None,
            drag: None,
            start: None,
            changed: None,
            pinch_change: None,
            wheel_commit: None,
            activation: None,
        };
        cropper.attach_controller(cx);
        cropper.load_configured_source(cx);
        cropper
    }

    /// Loads a native image. A failed load leaves the previous crop inert.
    ///
    /// # Errors
    ///
    /// Returns an [`ImageError`] when the source can't be read or decoded, or
    /// when the image is empty.
    pub fn set_source(
        &mut self,
        source: ImageSource<'_>,
        cx: &mut Context<Self>,
    ) -> Result<(), ImageError> {
        match source.load() {
            Ok(image) => self.set_image(image, cx),
            Err(error) => {
                self.clear(cx);
                self.load_error = true;
                Err(error)
            }
        }
    }

    /// Replaces the image with decoded pixels and initializes the crop.
    ///
    /// # Errors
    ///
    /// Returns an [`ImageError`] when the image has zero width or height.
    pub fn set_image(
        &mut self,
        image: DynamicImage,
        cx: &mut Context<Self>,
    ) -> Result<(), ImageError> {
        self.loaded(image, CropFor::Pixels, cx)
    }

    fn loaded(
        &mut self,
        image: DynamicImage,
        source: CropFor,
        cx: &mut Context<Self>,
    ) -> Result<(), ImageError> {
        self.clear(cx);
        let natural = (image.width(), image.height());
        if natural.0 == 0 || natural.1 == 0 {
            self.load_error = true;
            return Err(image::invalid("The source image is empty"));
        }
        self.source = Some(image);
        let same_source = match (&self.crop_for, &source) {
            (CropFor::Configured(old), CropFor::Configured(new)) => {
                same_configured_source(old.as_deref(), new.as_deref())
            }
            (CropFor::Configured(None), CropFor::Pixels) => true,
            _ => false,
        };
        self.crop_for = source;
        if let Some(crop) = self
            .options
            .crop
            .filter(|crop| valid(*crop))
            .or(self.crop.filter(|_| same_source))
            .or(self
                .options
                .default_crop
                .filter(|crop| self.crop.is_none() && valid(*crop)))
        {
            self.apply(crop, cx);
            return Ok(());
        }
        let crop = geometry::initial(natural, &self.options);
        if self.crop == Some(crop) || self.proposed(crop, Reason::ImageLoad) {
            if let Some(previous) = self.crop {
                self.apply(previous, cx);
            }
            return Ok(());
        }
        self.apply(crop, cx);
        self.committed(crop, Reason::ImageLoad);
        #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
        cx.emit(CropChanged {
            crop,
            reason: Reason::ImageLoad,
        });
        #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
        cx.emit(CropCommitted {
            previous: crop,
            crop,
            reason: Reason::ImageLoad,
        });
        Ok(())
    }

    /// A replacement keeps the last crop readable while its geometry is unavailable.
    fn clear(&mut self, cx: &mut Context<Self>) {
        self.loading = None;
        self.source = None;
        self.display = None;
        self.end_drag(cx);
        self.finish_pinch(false, cx);
        self.load_error = false;
        self.start = None;
        self.changed = None;
        self.wheel_commit = None;
        cx.notify();
    }

    /// Returns the crop as it appears after rotation and flips.
    #[must_use]
    fn crop(&self) -> Option<ImageCrop> {
        self.crop
    }

    /// Returns the current settings.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
    fn options(&self) -> ImageCropperOptions {
        self.options.clone()
    }

    /// Synchronizes owner state and schedules a fit for a new aspect ratio.
    pub fn set_options(&mut self, options: ImageCropperOptions, cx: &mut Context<Self>) {
        let previous = std::mem::replace(&mut self.options, options);
        if previous.controller != self.options.controller {
            if let Some(controller) = &previous.controller {
                controller.detach(cx.entity_id());
            }
            self.attach_controller(cx);
        }
        if !same_configured_source(previous.src.as_deref(), self.options.src.as_deref()) {
            self.load_configured_source(cx);
        }
        if self.options.disabled {
            self.end_drag(cx);
            self.finish_pinch(false, cx);
        }
        if let Some(crop) = self.options.crop.filter(|crop| valid(*crop)) {
            self.apply(crop, cx);
        }
        if self.options.aspect().is_some() && previous.aspect() != self.options.aspect() {
            let owner = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = owner.update(cx, Self::fit_aspect);
            });
        }
        cx.notify();
    }

    fn fit_aspect(&mut self, cx: &mut Context<Self>) {
        let Some((crop, natural)) = self.current() else {
            return;
        };
        let Some(ratio) = self.options.aspect() else {
            return;
        };
        if !self.options.disabled && (crop.width / ratio - crop.height).abs() > 1.0 {
            let next = geometry::fit(
                crop,
                natural,
                &self.options,
                geometry::zoom_of(crop, natural),
            );
            self.step(next, Reason::AspectRatioChange, cx);
        }
    }

    /// Sets a crop within the image and configured size limits.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
    fn set_crop(&mut self, crop: ImageCrop, cx: &mut Context<Self>) -> bool {
        self.set_crop_with(crop, Reason::Imperative, cx)
    }

    fn set_crop_with(&mut self, crop: ImageCrop, reason: Reason, cx: &mut Context<Self>) -> bool {
        if self.options.disabled || !finite(crop) {
            return false;
        }
        let Some((_, natural)) = self.current() else {
            return false;
        };
        self.step(geometry::limit(crop, natural, &self.options), reason, cx)
    }

    /// Returns magnification relative to the largest selection of the same ratio.
    fn zoom(&self) -> f64 {
        self.current()
            .map_or(1.0, |(crop, natural)| geometry::zoom_of(crop, natural))
    }

    /// Zooms about the selection's center, within the configured limits.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
    fn set_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) -> bool {
        self.zoom_step(zoom, Reason::Imperative, cx)
    }

    /// Updates zoom while an external control is being adjusted.
    fn zoom_input(&mut self, zoom: f64, cx: &mut Context<Self>) -> bool {
        if self.options.disabled || !zoom.is_finite() || (self.zoom() - zoom).abs() < 1e-9 {
            return false;
        }
        let Some((crop, natural)) = self.current() else {
            return false;
        };
        self.start.get_or_insert(crop);
        let target = geometry::zoom(crop, natural, &self.options, zoom, None);
        self.change(target, Reason::ZoomInput, cx)
    }

    fn zoom_commit(&mut self, cx: &mut Context<Self>) {
        self.commit(Reason::ZoomInput, cx);
    }

    /// Turns the displayed image by a quarter turn and carries the selection with it.
    fn rotate(&mut self, clockwise: bool, cx: &mut Context<Self>) -> bool {
        self.rotate_step(clockwise, Reason::RotatePress, cx)
    }

    /// Mirrors the displayed image and carries the selection with it.
    fn flip(&mut self, direction: ImageCropperFlipDirection, cx: &mut Context<Self>) -> bool {
        self.flip_with(direction, Reason::FlipPress, cx)
    }

    fn flip_with(
        &mut self,
        direction: ImageCropperFlipDirection,
        reason: Reason,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.options.disabled {
            return false;
        }
        let Some((mut crop, natural)) = self.current() else {
            return false;
        };
        let (width, height) = geometry::shown(crop.rotation, natural);
        match direction {
            ImageCropperFlipDirection::Horizontal => {
                crop.x = width - crop.x - crop.width;
                crop.flip_x = !crop.flip_x;
            }
            ImageCropperFlipDirection::Vertical => {
                crop.y = height - crop.y - crop.height;
                crop.flip_y = !crop.flip_y;
            }
        }
        self.step(crop, reason, cx)
    }

    /// Focuses the selection when an image is available and enabled.
    fn focus(&self, window: &mut Window, cx: &mut App) {
        if self.current().is_some() && !self.options.disabled {
            self.focus.focus(window, cx);
        }
    }

    /// Returns true during a pointer drag.
    fn is_dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.started) || self.pinch_change.is_some()
    }

    fn current(&self) -> Option<(ImageCrop, (u32, u32))> {
        let source = self.source.as_ref()?;
        Some((self.crop?, (source.width(), source.height())))
    }

    fn apply(&mut self, crop: ImageCrop, cx: &mut Context<Self>) {
        if self.crop == Some(crop) && self.display.is_some() {
            return;
        }
        if (self.display.is_none()
            || self.crop.is_none_or(|previous| {
                (previous.rotation, previous.flip_x, previous.flip_y)
                    != (crop.rotation, crop.flip_x, crop.flip_y)
            }))
            && let Some(source) = &self.source
        {
            let mut pixels = image::transform(source, crop);
            for pixel in pixels.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            self.display = Some(Arc::new(RenderImage::new([Frame::new(pixels)])));
        }
        self.crop = Some(crop);
        cx.notify();
    }

    fn start_from(&mut self, crop: ImageCrop) {
        self.start = Some(crop);
        self.changed = None;
    }

    fn change(&mut self, crop: ImageCrop, reason: Reason, cx: &mut Context<Self>) -> bool {
        if self.crop == Some(crop) || self.proposed(crop, reason) {
            return false;
        }
        if self.options.crop.is_none_or(|crop| !valid(crop)) {
            self.apply(crop, cx);
        }
        self.changed = Some(crop);
        #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
        cx.emit(CropChanged { crop, reason });
        true
    }

    fn commit(&mut self, reason: Reason, _cx: &mut Context<Self>) {
        let (Some(previous), Some(crop)) = (self.start.take(), self.changed.take().or(self.crop))
        else {
            return;
        };
        if crop != previous {
            self.committed(crop, reason);
            #[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
            _cx.emit(CropCommitted {
                previous,
                crop,
                reason,
            });
        }
    }

    fn step(&mut self, crop: ImageCrop, reason: Reason, cx: &mut Context<Self>) -> bool {
        let Some(previous) = self.crop else {
            return false;
        };
        self.start_from(previous);
        let changed = self.change(crop, reason, cx);
        self.commit(reason, cx);
        changed
    }

    fn zoom_step(&mut self, zoom: f64, reason: Reason, cx: &mut Context<Self>) -> bool {
        if self.options.disabled || !zoom.is_finite() {
            return false;
        }
        let Some((crop, natural)) = self.current() else {
            return false;
        };
        self.step(
            geometry::zoom(crop, natural, &self.options, zoom, None),
            reason,
            cx,
        )
    }

    fn rotate_step(&mut self, clockwise: bool, reason: Reason, cx: &mut Context<Self>) -> bool {
        if self.options.disabled {
            return false;
        }
        let Some((crop, natural)) = self.current() else {
            return false;
        };
        let shown = geometry::shown(crop.rotation, natural);
        let (x, y) = if clockwise {
            (shown.1 - crop.y - crop.height, crop.x)
        } else {
            (crop.y, shown.0 - crop.x - crop.width)
        };
        let mut next = ImageCrop {
            x,
            y,
            width: crop.height,
            height: crop.width,
            rotation: geometry::turn(crop.rotation, clockwise),
            flip_x: crop.flip_y,
            flip_y: crop.flip_x,
        };
        if self.options.aspect().is_some() {
            next = geometry::fit(
                next,
                natural,
                &self.options,
                geometry::zoom_of(crop, natural),
            );
        } else {
            next = geometry::rounded(next, geometry::shown(next.rotation, natural));
        }
        self.step(next, reason, cx)
    }

    fn begin_drag(
        &mut self,
        start: Point<Pixels>,
        bounds: Bounds<Pixels>,
        handle: Option<ImageCropperHandlePosition>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.options.disabled || self.drag.is_some() || self.pinch_change.is_some() {
            return;
        }
        let Some((crop, natural)) = self.current() else {
            return;
        };
        let scale = geometry::layout(crop, natural, &self.options, bounds).scale;
        if scale <= 0.0 {
            return;
        }
        let pan = self.options.mode == ImageCropperMode::Frame;
        if pan {
            self.start_from(crop);
        }
        let focus = handle
            .and_then(|handle| {
                ImageCropperHandlePosition::ALL
                    .iter()
                    .position(|position| *position == handle)
            })
            .map_or(&self.focus, |index| &self.handles[index]);
        focus.focus(window, cx);
        self.drag = Some(Drag {
            started: pan,
            pan,
            touch: matches!(self.event, Some(InputEvent::TouchDrag(_))),
            start,
            crop,
            handle,
            last_move: None,
            scale,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn touch_drag(
        &mut self,
        event: &TouchDragEvent,
        bounds: Bounds<Pixels>,
        handles: &[Option<Bounds<Pixels>>; 8],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.phase == TouchPhase::Started {
            let Some((crop, natural)) = self.current() else {
                return;
            };
            if self.drag.is_some() || window.default_prevented() {
                return;
            }
            let start = event.start_position;
            let handle = if self.options.mode == ImageCropperMode::r#box {
                let hit = handles
                    .iter()
                    .rposition(|b| b.is_some_and(|rect| rect.contains(&start)));
                if hit.is_none()
                    && !geometry::layout(crop, natural, &self.options, bounds)
                        .selection
                        .contains(&start)
                {
                    return;
                }
                hit.map(|i| ImageCropperHandlePosition::ALL[i])
            } else {
                None
            };
            self.with_event(Some(InputEvent::TouchDrag(event.clone())), |owner| {
                owner.begin_drag(start, bounds, handle, window, cx)
            });
            if self.drag.is_some() {
                window.prevent_default()
            }
        } else if self
            .drag
            .as_ref()
            .is_some_and(|d| d.touch && d.start == event.start_position)
        {
            match event.phase {
                TouchPhase::Moved => self.drag_to(
                    event.position,
                    false,
                    InputEvent::TouchDrag(event.clone()),
                    cx,
                ),
                TouchPhase::Ended => self
                    .with_event(Some(InputEvent::TouchDrag(event.clone())), |owner| {
                        owner.end_drag(cx)
                    }),
                TouchPhase::Cancelled => {
                    if let Some(drag) = &mut self.drag {
                        drag.last_move = Some(InputEvent::TouchDrag(event.clone()));
                    }
                    self.cancel_drag(cx)
                }
                TouchPhase::Started => unreachable!(),
            }
            cx.stop_propagation();
        }
    }

    fn move_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.drag.as_ref().is_none_or(|drag| drag.touch) {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.cancel_drag(cx);
        } else {
            self.drag_to(
                event.position,
                event.modifiers.shift,
                InputEvent::MouseMove(event.clone()),
                cx,
            );
        }
    }

    fn drag_to(
        &mut self,
        position: Point<Pixels>,
        shift: bool,
        event: InputEvent,
        cx: &mut Context<Self>,
    ) {
        let Some((_, natural)) = self.current() else {
            return;
        };
        let Some(drag) = &mut self.drag else { return };
        let delta = position - drag.start;
        if !drag.started && !crate::drag_and_drop::is_drag(delta) {
            return;
        }
        let sign = if drag.pan { -1. } else { 1. };
        let next = geometry::resize(
            drag.crop,
            natural,
            &self.options,
            drag.handle,
            (
                sign * f64::from(delta.x) / drag.scale,
                sign * f64::from(delta.y) / drag.scale,
            ),
            shift,
        );
        drag.last_move = Some(event.clone());
        if !drag.started {
            drag.started = true;
            let from = drag.crop;
            self.start_from(from);
            cx.notify();
        }
        self.with_event(Some(event), |owner| owner.change(next, Reason::Drag, cx));
        cx.stop_propagation();
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take()
            && drag.started
        {
            self.commit(Reason::Drag, cx);
            cx.notify();
        }
    }

    fn cancel_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take()
            && drag.started
        {
            self.with_event(drag.last_move, |owner| {
                owner.change(drag.crop, Reason::Drag, cx);
                owner.commit(Reason::Drag, cx);
            });
            cx.notify();
        }
    }

    fn zoom_at_pointer(
        &self,
        factor: f64,
        at: Point<Pixels>,
        bounds: Bounds<Pixels>,
    ) -> Option<(ImageCrop, ImageCrop)> {
        if self.options.disabled
            || self.options.mode != ImageCropperMode::Frame
            || self.drag.is_some()
            || !factor.is_finite()
            || factor <= 0.0
        {
            return None;
        }
        let (crop, natural) = self.current()?;
        let layout = geometry::layout(crop, natural, &self.options, bounds);
        if layout.scale <= 0.0 {
            return None;
        }
        let at = at - layout.image.origin;
        let at = (
            f64::from(at.x) / layout.scale,
            f64::from(at.y) / layout.scale,
        );
        let target = geometry::zoom(crop, natural, &self.options, self.zoom() * factor, Some(at));
        Some((crop, target))
    }

    fn pinch(&mut self, event: &PinchEvent, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if matches!(event.phase, TouchPhase::Cancelled | TouchPhase::Ended) {
            if let Some(pinch) = &mut self.pinch_change {
                pinch.last = event.clone();
                self.finish_pinch(event.phase == TouchPhase::Cancelled, cx);
                cx.stop_propagation();
            }
            return;
        }
        let Some((crop, natural)) = self.current() else {
            return;
        };
        let factor = 1. + f64::from(event.delta);
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        if self.pinch_change.is_none() {
            if self.options.disabled
                || self.options.mode != ImageCropperMode::Frame
                || self.drag.is_some()
            {
                return;
            }
            let layout = geometry::layout(crop, natural, &self.options, bounds);
            if layout.scale <= 0. {
                return;
            }
            let at = event.position - layout.image.origin;
            self.start_from(crop);
            self.pinch_change = Some(Pinch {
                crop,
                anchor: (
                    f64::from(at.x) / layout.scale,
                    f64::from(at.y) / layout.scale,
                ),
                selection: layout.selection,
                factor: 1.,
                last: event.clone(),
            });
            cx.notify();
        }
        // GPUI reports incremental magnification. Keep the initial image point
        // under the moving center even while the owner has not echoed a crop.
        let Some(pinch) = &mut self.pinch_change else {
            return;
        };
        pinch.last = event.clone();
        pinch.factor *= factor;
        let zoomed = geometry::zoom(
            pinch.crop,
            natural,
            &self.options,
            geometry::zoom_of(pinch.crop, natural) * pinch.factor,
            Some(pinch.anchor),
        );
        let scale = f64::from(pinch.selection.size.width) / zoomed.width;
        let middle = event.position - pinch.selection.origin;
        let pan = (
            pinch.anchor.0 - f64::from(middle.x) / scale - zoomed.x,
            pinch.anchor.1 - f64::from(middle.y) / scale - zoomed.y,
        );
        let target = geometry::resize(zoomed, natural, &self.options, None, pan, false);
        self.with_event(Some(InputEvent::Pinch(event.clone())), |owner| {
            owner.change(target, Reason::Pinch, cx)
        });
        cx.stop_propagation();
    }

    fn finish_pinch(&mut self, cancel: bool, cx: &mut Context<Self>) {
        if let Some(pinch) = self.pinch_change.take() {
            self.with_event(Some(InputEvent::Pinch(pinch.last)), |owner| {
                if cancel {
                    owner.change(pinch.crop, Reason::Pinch, cx);
                }
                owner.commit(Reason::Pinch, cx);
            });
            cx.notify();
        }
    }

    fn wheel(&mut self, event: &ScrollEvent, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let delta = f64::from(event.delta.pixel_delta(px(16.0)).y).clamp(-50.0, 50.0);
        let Some((crop, next)) = self.zoom_at_pointer((delta * 0.01).exp(), event.position, bounds)
        else {
            return;
        };
        self.start.get_or_insert(crop);
        let event = InputEvent::Scroll(event.clone());
        self.with_event(Some(event.clone()), |owner| {
            owner.change(next, Reason::Wheel, cx)
        });
        let timer = cx.background_executor().timer(Duration::from_millis(300));
        self.wheel_commit = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |owner, cx| {
                owner.with_event(Some(event), |owner| owner.commit(Reason::Wheel, cx))
            });
        }));
        cx.stop_propagation();
    }

    fn key(
        &mut self,
        event: &gpui::KeyDownEvent,
        handle: Option<ImageCropperHandlePosition>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some((crop, natural)) = self.current() else {
            return;
        };
        let modifiers = event.keystroke.modifiers;
        if self.options.disabled
            || modifiers.alt
            || modifiers.control
            || modifiers.platform
            || modifiers.function
        {
            return;
        }
        let (dx, dy) = match event.keystroke.key.as_str() {
            "escape" if self.drag.is_some() => {
                self.cancel_drag(cx);
                cx.stop_propagation();
                return;
            }
            "left" => (-1.0, 0.0),
            "right" => (1.0, 0.0),
            "up" => (0.0, -1.0),
            "down" => (0.0, 1.0),
            key @ ("+" | "=" | "-" | "_") => {
                let factor = if matches!(key, "+" | "=") { 1.25 } else { 0.8 };
                self.zoom_step(self.zoom() * factor, Reason::ZoomKey, cx);
                cx.stop_propagation();
                return;
            }
            "r" | "R" => {
                self.rotate_step(!modifiers.shift, Reason::RotateKey, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        if let Some(handle) = handle {
            let (x, y) = handle.axes();
            if (dx != 0.0 && x == 0.0) || (dy != 0.0 && y == 0.0) {
                return;
            }
        }
        let scale = geometry::layout(crop, natural, &self.options, bounds).scale;
        let unit = if scale > 0.0 {
            scale.recip().round().max(1.0)
        } else {
            1.0
        };
        let step = if modifiers.shift { unit * 10.0 } else { unit };
        self.step(
            geometry::resize(
                crop,
                natural,
                &self.options,
                handle,
                (dx * step, dy * step),
                false,
            ),
            Reason::StepKey,
            cx,
        );
        cx.stop_propagation();
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
impl gpui::EventEmitter<CropChanged> for ImageCropper {}
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
impl gpui::EventEmitter<CropCommitted> for ImageCropper {}

impl Focusable for ImageCropper {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl std::fmt::Debug for ImageCropper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageCropper")
            .field("label", &self.label)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl ImageCropper {
    /// Supplies an app-owned composition and styles for the cropper parts.
    #[must_use]
    pub fn with_render(
        mut self,
        render: impl Fn(&ImageCropperParts, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.render_parts = Some(Rc::new(render));
        self
    }

    /// Current shared state of the cropper and its parts.
    #[must_use]
    pub fn state(&self) -> ImageCropperState {
        ImageCropperState {
            crop: self.crop,
            zoom: self.zoom(),
            loading: self.source.is_none() && !self.load_error,
            error: self.load_error,
            dragging: self.is_dragging(),
            mode: self.options.mode,
            shape: self.options.shape,
            disabled: self.options.disabled,
        }
    }
}

impl Render for ImageCropper {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel_drag(cx);
                    this.finish_pinch(true, cx);
                }
            }));
        }
        let parts = ImageCropperParts::new(self, cx);
        let content = self
            .render_parts
            .as_ref()
            .map(|render| render(&parts, window, cx));
        div()
            .id("image-cropper")
            .size_full()
            .role(Role::Group)
            .children(content)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
fn mounted_cropper(
    label: &str,
    options: ImageCropperOptions,
    cx: &mut Context<ImageCropper>,
) -> ImageCropper {
    ImageCropper::new(label, options, cx).with_render(|parts, _, _| {
        let selection = div().children(ImageCropperHandlePosition::ALL.into_iter().filter_map(
            |position| {
                ImageCropperHandle::bind(
                    parts,
                    ImageCropperHandleProps { position },
                    div().size(px(16.)).ml(px(-8.)).mt(px(-8.)),
                )
            },
        ));
        ImageCropperViewport::bind(
            parts,
            div()
                .w_full()
                .h(px(320.))
                .child(ImageCropperImage::render(parts))
                .child(ImageCropperSelection::bind(parts, selection)),
        )
        .into_any_element()
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn mounted_configured_url_load_reports_decode_error_and_recovers(cx: &mut TestAppContext) {
        use gpui::http_client::{AsyncBody, FakeHttpClient, Response};
        use std::io::Cursor;

        let mut encoded = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(100, 80)
            .write_to(&mut encoded, ::image::ImageFormat::Png)
            .unwrap();
        let bytes = encoded.into_inner();
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(move |request| {
                let bytes = bytes.clone();
                async move {
                    assert_eq!(request.uri().host(), Some("example.com"));
                    let body = if request.uri().path() == "/photo.png" {
                        bytes
                    } else {
                        b"invalid image".to_vec()
                    };
                    Ok(Response::new(AsyncBody::from(body)))
                }
            }));
        });
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            let view = mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    src: Some("https://example.com/bad.png".into()),
                    ..Default::default()
                },
                cx,
            );
            assert!(view.state().loading);
            assert!(view.state().crop.is_none());
            view
        });
        cx.run_until_parked();
        cropper.update(cx, |view, cx| {
            assert!(view.state().error);
            assert!(!view.state().loading);
            assert!(view.state().crop.is_none());
            let mut options = view.options();
            options.src = Some("https://example.com/photo.png".into());
            view.set_options(options, cx);
            assert!(view.state().loading);
            assert!(!view.state().error);
        });
        cx.run_until_parked();
        cropper.read_with(cx, |view, _| {
            assert!(!view.state().loading);
            assert!(!view.state().error);
            assert_eq!(view.state().crop, Some(rect(10., 8., 80., 64.)));
        });
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn configured_url_replacement_preserves_repeated_slashes(cx: &mut TestAppContext) {
        use gpui::http_client::{AsyncBody, FakeHttpClient, Response};
        use std::io::Cursor;
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut encoded = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(100, 80)
            .write_to(&mut encoded, ::image::ImageFormat::Png)
            .unwrap();
        let bytes = encoded.into_inner();
        let first_started = Arc::new(AtomicBool::new(false));
        cx.update(|cx| {
            let first_started = first_started.clone();
            cx.set_http_client(FakeHttpClient::create(move |request| {
                let bytes = bytes.clone();
                let first_started = first_started.clone();
                async move {
                    match request.uri().path() {
                        "/a/photo.png" => {
                            first_started.store(true, Ordering::Relaxed);
                            std::future::pending().await
                        }
                        "/a//photo.png" => Ok(Response::new(AsyncBody::from(bytes))),
                        path => panic!("unexpected image path: {path}"),
                    }
                }
            }));
        });
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    src: Some("https://example.com/a/photo.png".into()),
                    ..Default::default()
                },
                cx,
            )
        });
        cx.run_until_parked();
        assert!(first_started.load(Ordering::Relaxed));
        cropper.update(cx, |view, cx| {
            assert!(view.state().loading);
            let mut options = view.options();
            options.src = Some("https://example.com/a//photo.png".into());
            view.set_options(options, cx);
        });
        cx.run_until_parked();
        cropper.read_with(cx, |view, _| {
            assert!(!view.state().loading);
            assert!(!view.state().error);
            assert_eq!(view.state().crop, Some(rect(10., 8., 80., 64.)));
        });
    }

    #[gpui::test]
    fn configured_source_replacement_discards_stale_load_and_recovers_after_error(
        cx: &mut TestAppContext,
    ) {
        use gpui::AppContext;

        let photo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples/demos/image_cropper/photo.png");
        let missing = photo.join("missing.png");
        let cropper = cx.new(|cx| {
            let mut cropper = ImageCropper::new(
                "Photo",
                ImageCropperOptions {
                    src: Some(photo.clone()),
                    ..Default::default()
                },
                cx,
            );
            let mut options = cropper.options();
            options.src = Some(missing);
            cropper.set_options(options, cx);
            cropper
        });
        cx.run_until_parked();
        cropper.update(cx, |cropper, cx| {
            assert!(cropper.load_error);
            assert!(cropper.loading.is_none());
            assert!(cropper.crop().is_none());
            let mut options = cropper.options();
            options.src = Some(photo);
            cropper.set_options(options, cx);
            assert!(!cropper.load_error);
            assert!(cropper.loading.is_some());
        });
        cx.run_until_parked();
        cropper.read_with(cx, |cropper, _| {
            assert!(!cropper.load_error);
            assert!(cropper.loading.is_none());
            assert!(cropper.crop().is_some());
        });
    }

    #[gpui::test]
    fn controller_proposals_use_native_reason_and_can_be_vetoed(cx: &mut TestAppContext) {
        use gpui::AppContext;
        let controller = create_image_cropper_controller();
        let committed = Rc::new(std::cell::RefCell::new(Vec::new()));
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = changes.clone();
        let saved = committed.clone();
        let cropper = cx.new(|cx| {
            let mut cropper = ImageCropper::new(
                "Photo",
                ImageCropperOptions {
                    controller: Some(controller.clone()),
                    on_crop_change: Some(Rc::new(move |_, details| {
                        observed.borrow_mut().push(details.reason);
                        if details.reason == Reason::ZoomKey {
                            details.cancel();
                        }
                    })),
                    on_crop_commit: Some(Rc::new(move |_, details| {
                        saved.borrow_mut().push(details.reason)
                    })),
                    ..Default::default()
                },
                cx,
            );
            cropper
                .set_image(DynamicImage::new_rgb8(100, 80), cx)
                .unwrap();
            cropper
        });
        cx.update(|app| {
            let initial = controller.get_crop(app);
            assert!(!controller.set_zoom(
                2.0,
                ImageCropperChangeOptions {
                    reason: Some(Reason::ZoomKey),
                    event: None,
                },
                app
            ));
            assert_eq!(controller.get_crop(app), initial);
            assert!(controller.set_zoom(2.0, ImageCropperChangeOptions::default(), app));
            assert_ne!(ImageCropper::api(&cropper).get_crop(app), initial);
        });
        assert_eq!(
            *changes.borrow(),
            [Reason::ImageLoad, Reason::ZoomKey, Reason::Imperative]
        );
        assert_eq!(*committed.borrow(), [Reason::ImageLoad, Reason::Imperative]);
    }

    #[gpui::test]
    fn controller_replacement_and_zoom_binding_keep_the_cause_and_input(cx: &mut TestAppContext) {
        use gpui::AppContext;
        let first = create_image_cropper_controller();
        let second = create_image_cropper_controller();
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let cropper = cx.new(|cx| {
            make_cropper(
                ImageCropperOptions {
                    controller: Some(first.clone()),
                    ..Default::default()
                },
                cx,
            )
        });
        let zoom = cropper.update(cx, |view, cx| {
            view.set_options(
                ImageCropperOptions {
                    controller: Some(second.clone()),
                    on_crop_change: Some(Rc::new({
                        let events = events.clone();
                        move |_, d| {
                            events
                                .borrow_mut()
                                .push((d.reason, d.source, d.event.is_some()))
                        }
                    })),
                    on_crop_commit: Some(Rc::new({
                        let events = events.clone();
                        move |_, d| {
                            events
                                .borrow_mut()
                                .push((d.reason, d.source, d.event.is_some()))
                        }
                    })),
                    ..view.options()
                },
                cx,
            );
            ImageCropperZoom::bind(&ImageCropperParts::new(view, cx))
        });
        cx.update(|cx| {
            assert!(first.get_crop(cx).is_none());
            assert!(!first.set_zoom(2., Default::default(), cx));
            assert!(second.set_zoom(
                2.,
                ImageCropperChangeOptions {
                    event: Some(InputEvent::Scroll(Default::default())),
                    reason: None
                },
                cx
            ));
            assert!(zoom.input(3., Some(InputEvent::Scroll(Default::default())), cx));
            assert_eq!(events.borrow().len(), 3);
            zoom.commit(Some(InputEvent::MouseUp(Default::default())), cx);
            zoom.commit(None, cx);
        });
        assert_eq!(
            *events.borrow(),
            [
                (Reason::Imperative, ChangeSource::Programmatic, true),
                (Reason::Imperative, ChangeSource::Programmatic, true),
                (Reason::ZoomInput, ChangeSource::Mouse, true),
                (Reason::ZoomInput, ChangeSource::Mouse, true),
            ]
        );
        drop(cropper);
        cx.run_until_parked();
        cx.update(|cx| assert!(!second.rotate(true, Default::default(), cx)));
    }

    fn make_cropper(options: ImageCropperOptions, cx: &mut Context<ImageCropper>) -> ImageCropper {
        let mut cropper = mounted_cropper("Photo crop", options, cx);
        cropper
            .set_image(DynamicImage::new_rgb8(100, 80), cx)
            .unwrap();
        cropper
    }

    #[gpui::test]
    fn controller_crop_exports_turned_pixels_with_the_actual_media_type(cx: &mut TestAppContext) {
        let controller = create_image_cropper_controller();
        let source = DynamicImage::ImageRgba8(::image::RgbaImage::from_fn(4, 3, |x, y| {
            ::image::Rgba([x as u8 * 31, y as u8 * 47, 0, 255])
        }));
        let (_view, cx) = cx.add_window_view(|_, cx| {
            let mut view = mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                cx,
            );
            view.set_source(ImageSource::Decoded(&source), cx).unwrap();
            view
        });
        let crop = ImageCrop {
            rotation: ImageRotation::Deg90,
            ..rect(1., 2., 2., 2.)
        };
        let actual = cx.update(|_, cx| {
            assert!(controller.set_crop(crop, Default::default(), cx));
            controller.get_crop(cx).unwrap()
        });
        assert_eq!(actual, crop);
        let mut bytes = std::io::Cursor::new(Vec::new());
        source
            .write_to(&mut bytes, ::image::ImageFormat::Png)
            .unwrap();
        let file = image::crop_image(
            ImageSource::Bytes(bytes.get_ref(), Some("source.original.png")),
            actual,
            image::CropImageOptions {
                r#type: Some("image/unavailable".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.name.as_str(), file.r#type),
            ("source.original.png", "image/png")
        );
        let output = ::image::load_from_memory(&file.bytes).unwrap().to_rgba8();
        assert_eq!(output.dimensions(), (2, 2));
        assert_eq!(output.get_pixel(0, 0).0, [62, 47, 0, 255]);
        assert_eq!(output.get_pixel(1, 1).0, [93, 0, 0, 255]);
    }

    #[gpui::test]
    fn keyboard_moves_zooms_rotates_and_resizes(cx: &mut TestAppContext) {
        let (cropper, cx) =
            cx.add_window_view(|_, cx| make_cropper(ImageCropperOptions::default(), cx));
        let initial = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        cx.update(|window, cx| cropper.read(cx).focus_handle(cx).focus(window, cx));

        cx.simulate_keystrokes("right down");
        let moved = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        assert_eq!((moved.x, moved.y), (initial.x + 1.0, initial.y + 1.0));
        cx.simulate_keystrokes("=");
        let zoomed = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        assert!(zoomed.width < moved.width);
        cx.simulate_keystrokes("r");
        let rotated = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        assert_eq!(rotated.rotation, ImageRotation::Deg90);
        assert_eq!(rotated.width, zoomed.height);

        cx.update(|window, cx| cropper.read(cx).handles[1].clone().focus(window, cx));
        cx.simulate_keystrokes("right");
        let sized = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        assert_eq!(sized.x, rotated.x);
        assert_eq!(sized.width, rotated.width + 1.0);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn dragging_outside_the_viewport_commits_once(cx: &mut TestAppContext) {
        let (cropper, cx) =
            cx.add_window_view(|_, cx| make_cropper(ImageCropperOptions::default(), cx));
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let commits = commits.clone();
            cx.subscribe(&cropper, move |_, event: &CropCommitted, _| {
                commits.borrow_mut().push(*event)
            })
        });
        let viewport = cx.debug_bounds("image-cropper-viewport").unwrap();
        let start = viewport.center();
        let end = point(viewport.right() + px(20.0), start.y);
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        assert!(commits.borrow().is_empty());
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        let changes = commits.borrow();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].reason, Reason::Drag);
        assert_eq!(changes[0].crop.x, 20.0);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn frame_wheel_keeps_its_anchor_and_commits_with_the_last_event(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let changes = events.clone();
        let commits = events.clone();
        let options = ImageCropperOptions {
            mode: ImageCropperMode::Frame,
            aspect_ratio: Some(1.7),
            on_crop_change: Some(Rc::new(move |crop, details| {
                if details.reason == Reason::Wheel {
                    changes
                        .borrow_mut()
                        .push((false, crop, (**details).clone()));
                }
            })),
            on_crop_commit: Some(Rc::new(move |crop, details| {
                if details.reason == Reason::Wheel {
                    commits.borrow_mut().push((true, crop, details.clone()));
                }
            })),
            ..ImageCropperOptions::default()
        };
        let (cropper, cx) = cx.add_window_view(|_, cx| make_cropper(options.clone(), cx));
        let viewport = cx.debug_bounds("image-cropper-viewport").unwrap();
        let initial = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        let layout = geometry::layout(initial, (100, 80), &options, viewport);
        let at = point(
            layout.selection.left() + layout.selection.size.width * 0.25,
            layout.selection.center().y,
        );
        let image_x = |layout: Layout| f64::from(at.x - layout.image.left()) / layout.scale;
        let expected_x = image_x(layout);
        cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
        for (delta, pause) in [(20., 150), (31., 299)] {
            cx.simulate_event(ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(delta))),
                ..Default::default()
            });
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(pause));
            cx.run_until_parked();
            assert!(events.borrow().iter().all(|(committed, _, _)| !committed));
        }
        let latest = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        assert!(latest.width < initial.width);
        let layout = geometry::layout(latest, (100, 80), &options, viewport);
        assert!((image_x(layout) - expected_x).abs() < 1., "{latest:?}");
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        let events = events.borrow();
        assert_eq!(events.len(), 3);
        assert_eq!(events[2].1, latest);
        for ((committed, _, details), (expected_commit, expected_delta)) in
            events.iter().zip([(false, 20.), (false, 31.), (true, 31.)])
        {
            assert_eq!(*committed, expected_commit);
            assert_eq!(details.source, ChangeSource::Mouse);
            let Some(InputEvent::Scroll(event)) = &details.event else {
                panic!("expected wheel event: {details:?}");
            };
            assert_eq!(event.position, at);
            assert_eq!(event.delta.pixel_delta(px(16.)).y, px(expected_delta));
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn frame_pinch_keeps_the_selection_still_and_cancellation_restores_the_crop(
        cx: &mut TestAppContext,
    ) {
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let proposals = events.clone();
        let commits = events.clone();
        let options = ImageCropperOptions {
            mode: ImageCropperMode::Frame,
            aspect_ratio: Some(1.7),
            on_crop_change: Some(Rc::new(move |_, details| {
                if details.reason == Reason::Pinch {
                    let Some(InputEvent::Pinch(event)) = &details.event else {
                        panic!("missing pinch event");
                    };
                    proposals
                        .borrow_mut()
                        .push((false, event.phase, details.source));
                }
            })),
            on_crop_commit: Some(Rc::new(move |_, details| {
                if details.reason == Reason::Pinch {
                    let Some(InputEvent::Pinch(event)) = &details.event else {
                        panic!("missing pinch event");
                    };
                    commits
                        .borrow_mut()
                        .push((true, event.phase, details.source));
                }
            })),
            ..ImageCropperOptions::default()
        };
        let (cropper, cx) = cx.add_window_view(|_, cx| make_cropper(options.clone(), cx));
        let initial = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        let viewport = cx.debug_bounds("image-cropper-viewport").unwrap();
        let at = viewport.center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
        cx.simulate_event(PinchEvent {
            position: at,
            delta: 0.3,
            phase: TouchPhase::Started,
            ..PinchEvent::default()
        });
        let zoomed = cropper.read_with(cx, |cropper, _| cropper.crop().unwrap());
        assert!(zoomed.width < initial.width);
        assert_eq!(
            geometry::layout(initial, (100, 80), &options, viewport).selection,
            geometry::layout(zoomed, (100, 80), &options, viewport).selection,
        );
        cx.simulate_event(PinchEvent {
            position: at,
            phase: TouchPhase::Cancelled,
            ..PinchEvent::default()
        });
        assert_eq!(
            cropper.read_with(cx, |cropper, _| cropper.crop()),
            Some(initial)
        );
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            cx.simulate_event(PinchEvent {
                position: at,
                delta: 0.3,
                phase,
                ..PinchEvent::default()
            });
        }
        assert_eq!(
            events.borrow().as_slice(),
            [
                (false, TouchPhase::Started, ChangeSource::Touch),
                (false, TouchPhase::Cancelled, ChangeSource::Touch),
                (false, TouchPhase::Started, ChangeSource::Touch),
                (true, TouchPhase::Ended, ChangeSource::Touch),
            ]
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn touch_moves_and_resizes_a_box_and_pans_a_frame(cx: &mut TestAppContext) {
        for (mode, resize) in [
            (ImageCropperMode::r#box, false),
            (ImageCropperMode::r#box, true),
            (ImageCropperMode::Frame, false),
        ] {
            let commits = Rc::new(std::cell::Cell::new(0));
            let options = ImageCropperOptions {
                mode,
                default_crop: Some(rect(100., 100., 100., 100.)),
                on_crop_commit: Some(Rc::new({
                    let commits = commits.clone();
                    move |_, details| {
                        assert_eq!(details.source, ChangeSource::Touch);
                        assert!(
                            matches!(&details.event,Some(InputEvent::TouchDrag(e)) if e.phase == TouchPhase::Ended)
                        );
                        commits.set(commits.get() + 1);
                    }
                })),
                ..Default::default()
            };
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                let mut view = mounted_cropper("Photo", options.clone(), cx);
                view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                    .unwrap();
                view
            });
            let bounds = cx.debug_bounds("image-cropper-viewport").unwrap();
            let crop = options.default_crop.unwrap();
            let selection = geometry::layout(crop, (400, 300), &options, bounds).selection;
            let mut start = selection.center();
            if resize {
                start.x = selection.right();
            }
            let end = start + point(px(20.), px(0.));
            for phase in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended] {
                cx.simulate_event(TouchDragEvent {
                    phase,
                    start_position: start,
                    position: if phase == TouchPhase::Started {
                        start
                    } else {
                        end
                    },
                });
            }
            let next = cropper.read_with(cx, |v, _| v.crop().unwrap());
            assert_eq!(commits.get(), 1, "{mode:?} resize={resize}");
            if resize {
                assert!(next.width > crop.width);
                assert_eq!(next.x, crop.x)
            } else if mode == ImageCropperMode::Frame {
                assert!(next.x < crop.x)
            } else {
                assert!(next.x > crop.x)
            }
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn moving_pinch_center_pans_and_release_outside_settles(cx: &mut TestAppContext) {
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            make_cropper(
                ImageCropperOptions {
                    mode: ImageCropperMode::Frame,
                    ..Default::default()
                },
                cx,
            )
        });
        let bounds = cx.debug_bounds("image-cropper-viewport").unwrap();
        let at = bounds.center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
        cx.simulate_event(PinchEvent {
            phase: TouchPhase::Started,
            delta: 1.,
            position: at,
            ..Default::default()
        });
        let first = cropper.read_with(cx, |v, _| v.crop().unwrap());
        cx.simulate_event(PinchEvent {
            phase: TouchPhase::Moved,
            delta: 0.,
            position: at + point(px(40.), px(0.)),
            ..Default::default()
        });
        let next = cropper.read_with(cx, |v, _| v.crop().unwrap());
        assert!(next.x < first.x);
        assert_eq!(next.width, first.width);
        let outside = point(at.x, bounds.bottom() + px(10.));
        cx.simulate_mouse_move(outside, None, gpui::Modifiers::default());
        cx.simulate_event(PinchEvent {
            phase: TouchPhase::Ended,
            position: outside,
            ..Default::default()
        });
        assert!(!cropper.read_with(cx, |v, _| v.state().dragging));
    }

    #[gpui::test]
    fn controlled_crop_commits_a_proposal_without_moving_the_selection(cx: &mut TestAppContext) {
        let initial = rect(20.0, 20.0, 50.0, 40.0);
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            make_cropper(
                ImageCropperOptions {
                    crop: Some(initial),
                    ..ImageCropperOptions::default()
                },
                cx,
            )
        });
        let proposal = Rc::new(Cell::new(None));
        let _subscription = cx.update(|window, cx| {
            cropper.read(cx).focus_handle(cx).focus(window, cx);
            let proposal = proposal.clone();
            cx.subscribe(&cropper, move |_, event: &CropCommitted, _| {
                proposal.set(Some(event.crop))
            })
        });
        cx.simulate_keystrokes("right");
        let next: ImageCrop = proposal.get().unwrap();
        assert_eq!(next.x, initial.x + 1.0);
        assert_eq!(
            cropper.read_with(cx, |cropper, _| cropper.crop()),
            Some(initial)
        );
        cropper.update(cx, |cropper, cx| {
            cropper.set_options(
                ImageCropperOptions {
                    crop: Some(next),
                    ..cropper.options()
                },
                cx,
            );
        });
        assert_eq!(
            cropper.read_with(cx, |cropper, _| cropper.crop()),
            Some(next)
        );
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "image_cropper")))]
mod parity_tests {
    use super::*;
    use gpui::size;
    use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext};
    use std::cell::RefCell;

    #[test]
    fn box_fits_the_image_and_frame_fits_the_crop() {
        let crop = rect(100.0, 50.0, 200.0, 200.0);
        let bounds = Bounds::new(point(px(10.0), px(10.0)), size(px(400.0), px(400.0)));
        let natural = (400, 200);
        let in_box = geometry::layout(crop, natural, &ImageCropperOptions::default(), bounds);
        assert_eq!(in_box.scale, 1.0);
        assert_eq!(
            in_box.image,
            Bounds::new(point(px(10.0), px(110.0)), size(px(400.0), px(200.0)))
        );
        assert_eq!(
            in_box.selection,
            Bounds::new(point(px(110.0), px(160.0)), size(px(200.0), px(200.0)))
        );
        let in_frame = geometry::layout(
            crop,
            natural,
            &ImageCropperOptions {
                mode: ImageCropperMode::Frame,
                aspect_ratio: Some(1.0),
                ..Default::default()
            },
            bounds,
        );
        assert_eq!(in_frame.scale, 2.0);
        assert_eq!(in_frame.selection, bounds);
        assert_eq!(in_frame.image.origin, point(px(-190.0), px(-90.0)));
    }

    #[gpui::test]
    fn quarter_turn_carries_crop_and_swaps_flip_axes(cx: &mut TestAppContext) {
        let initial = ImageCrop {
            flip_x: true,
            ..rect(0.0, 0.0, 100.0, 50.0)
        };
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            let mut view = mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    default_crop: Some(initial),
                    ..Default::default()
                },
                cx,
            );
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            view
        });
        cropper.update(cx, |view, cx| {
            assert!(view.rotate(true, cx));
        });
        assert_eq!(
            cropper.read_with(cx, |view, _| view.crop()),
            Some(ImageCrop {
                rotation: ImageRotation::Deg90,
                flip_y: true,
                ..rect(250.0, 0.0, 50.0, 100.0)
            })
        );
        cx.update(|window, cx| cropper.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("shift-r");
        assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(initial));
    }

    #[gpui::test]
    fn image_initialization_emits_change_then_commit(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    aspect_ratio: Some(1.0),
                    ..Default::default()
                },
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let _change = cx.update(|cx| {
            cx.subscribe(&cropper, {
                let events = events.clone();
                move |_, event: &CropChanged, _| {
                    events.borrow_mut().push((false, event.reason, event.crop))
                }
            })
        });
        let _commit = cx.update(|cx| {
            cx.subscribe(&cropper, {
                let events = events.clone();
                move |_, event: &CropCommitted, _| {
                    events.borrow_mut().push((true, event.reason, event.crop))
                }
            })
        });
        assert_eq!(cropper.read_with(cx, |view, _| view.crop()), None);
        cropper.update(cx, |view, cx| {
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap()
        });
        let expected = rect(80.0, 30.0, 240.0, 240.0);
        assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(expected));
        assert_eq!(
            *events.borrow(),
            [
                (false, Reason::ImageLoad, expected),
                (true, Reason::ImageLoad, expected),
            ]
        );
    }

    #[gpui::test]
    fn owner_crop_recovers_after_vetoing_the_image_load_crop(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    on_crop_change: Some(Rc::new(|_, details| details.cancel())),
                    ..Default::default()
                },
                cx,
            )
        });

        cropper.update(cx, |view, cx| {
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            assert_eq!(view.crop(), None);

            let given = rect(17.0, 23.0, 100.0, 80.0);
            view.set_options(
                ImageCropperOptions {
                    crop: Some(given),
                    ..view.options()
                },
                cx,
            );
            assert_eq!(view.crop(), Some(given));
            assert!(view.display.is_some());
        });
    }

    #[gpui::test]
    fn default_crop_applies_when_set_before_first_load(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| mounted_cropper("Photo", Default::default(), cx));
        cropper.update(cx, |view, cx| {
            let given = rect(17.0, 23.0, 100.0, 50.0);
            view.set_options(
                ImageCropperOptions {
                    default_crop: Some(given),
                    ..view.options()
                },
                cx,
            );
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            assert_eq!(view.crop(), Some(given));
        });
    }

    #[gpui::test]
    fn replacement_image_starts_a_fresh_crop(cx: &mut TestAppContext) {
        cx.new(|cx| {
            let mut view = mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    default_crop: Some(rect(10.0, 10.0, 50.0, 50.0)),
                    ..Default::default()
                },
                cx,
            );
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            view.clear(cx);
            assert_eq!(view.crop(), Some(rect(10., 10., 50., 50.)));
            assert!(view.state().loading);
            view.set_image(DynamicImage::new_rgb8(200, 100), cx)
                .unwrap();
            assert_eq!(view.crop(), Some(rect(20.0, 10.0, 160.0, 80.0)));
            view
        });
    }

    #[gpui::test]
    fn range_readback_preserves_crop_and_waits_for_commit(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    mode: ImageCropperMode::Frame,
                    aspect_ratio: Some(2.0),
                    max_zoom: 5.0,
                    ..Default::default()
                },
                cx,
            )
        });
        cropper.update(cx, |view, cx| {
            view.set_image(DynamicImage::new_rgb8(1280, 840), cx)
                .unwrap()
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let commits = Rc::new(RefCell::new(Vec::new()));
        let _change = cx.update(|cx| {
            cx.subscribe(&cropper, {
                let changes = changes.clone();
                move |_, event: &CropChanged, _| changes.borrow_mut().push(*event)
            })
        });
        let _commit = cx.update(|cx| {
            cx.subscribe(&cropper, {
                let commits = commits.clone();
                move |_, event: &CropCommitted, _| commits.borrow_mut().push(*event)
            })
        });
        for adjustment in 0..12 {
            let (before, adjusted) = cropper.update(cx, |view, cx| {
                let before = view.crop().unwrap();
                assert!(view.zoom_input(view.zoom() + 0.05, cx));
                assert!(view.zoom_input(view.zoom() + 0.05, cx));
                (before, view.crop().unwrap())
            });
            assert_eq!(commits.borrow().len(), adjustment);
            assert_eq!(changes.borrow().last().unwrap().crop, adjusted);
            cropper.update(cx, |view, cx| view.zoom_commit(cx));
            assert_eq!(
                commits.borrow()[adjustment],
                CropCommitted {
                    previous: before,
                    crop: adjusted,
                    reason: Reason::ZoomInput
                }
            );
            let change_count = changes.borrow().len();
            cropper.update(cx, |view, cx| {
                let readback = format!("{:.14}", view.zoom()).parse().unwrap();
                assert!(!view.zoom_input(readback, cx));
                assert_eq!(view.crop(), Some(adjusted));
            });
            assert_eq!(changes.borrow().len(), change_count);
        }
    }

    #[gpui::test]
    fn arrows_commit_each_step_and_shift_moves_ten_times_as_far(cx: &mut TestAppContext) {
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            let mut view = mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    default_crop: Some(rect(10.0, 10.0, 100.0, 100.0)),
                    ..Default::default()
                },
                cx,
            );
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            view
        });
        let commits = Rc::new(RefCell::new(Vec::new()));
        let _commit = cx.update(|window, cx| {
            cropper.read(cx).focus_handle(cx).focus(window, cx);
            let commits = commits.clone();
            cx.subscribe(&cropper, move |_, event: &CropCommitted, _| {
                commits.borrow_mut().push(*event)
            })
        });
        for (index, (key, x, y)) in [
            ("right", 11.0, 10.0),
            ("shift-down", 11.0, 20.0),
            ("shift-left", 1.0, 20.0),
            ("shift-left", 0.0, 20.0),
        ]
        .into_iter()
        .enumerate()
        {
            cx.simulate_keystrokes(key);
            let commits = commits.borrow();
            assert_eq!(commits.len(), index + 1);
            assert_eq!(commits[index].reason, Reason::StepKey);
            assert_eq!(commits[index].crop, rect(x, y, 100.0, 100.0));
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn disabling_a_drag_or_pan_commits_at_its_last_position(cx: &mut TestAppContext) {
        for mode in [ImageCropperMode::r#box, ImageCropperMode::Frame] {
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                let mut view = mounted_cropper(
                    "Photo",
                    ImageCropperOptions {
                        mode,
                        default_crop: Some(rect(100.0, 100.0, 100.0, 100.0)),
                        ..Default::default()
                    },
                    cx,
                );
                view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                    .unwrap();
                view
            });
            let commits = Rc::new(RefCell::new(Vec::new()));
            let _commit = cx.update(|_, cx| {
                let commits = commits.clone();
                cx.subscribe(&cropper, move |_, event: &CropCommitted, _| {
                    commits.borrow_mut().push(*event)
                })
            });
            let viewport = cx.debug_bounds("image-cropper-viewport").unwrap();
            let initial = cropper.read_with(cx, |view, _| view.crop().unwrap());
            let mut start = viewport.center();
            if mode == ImageCropperMode::r#box {
                start = geometry::layout(
                    initial,
                    (400, 300),
                    &cropper.read_with(cx, |view, _| view.options()),
                    viewport,
                )
                .selection
                .center();
            }
            let held_at = point(start.x + px(20.0), start.y);
            let released_at = point(start.x + px(55.0), start.y);
            let modifiers = Modifiers::default();
            cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
            cx.simulate_mouse_move(held_at, MouseButton::Left, modifiers);
            let held = cropper.read_with(cx, |view, _| view.crop().unwrap());
            assert_ne!(initial, held);
            assert!(commits.borrow().is_empty());
            cropper.update(cx, |view, cx| {
                view.set_options(
                    ImageCropperOptions {
                        disabled: true,
                        ..view.options()
                    },
                    cx,
                )
            });
            assert_eq!(
                *commits.borrow(),
                [CropCommitted {
                    previous: initial,
                    crop: held,
                    reason: Reason::Drag
                }]
            );
            cx.simulate_mouse_move(released_at, MouseButton::Left, modifiers);
            cx.simulate_mouse_up(released_at, MouseButton::Left, modifiers);
            assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(held));
            assert_eq!(commits.borrow().len(), 1);
        }
    }

    fn loaded_cropper(
        size: (u32, u32),
        options: ImageCropperOptions,
        cx: &mut Context<ImageCropper>,
    ) -> ImageCropper {
        let mut view = mounted_cropper("Photo", options, cx);
        view.set_image(DynamicImage::new_rgb8(size.0, size.1), cx)
            .unwrap();
        view
    }

    #[gpui::test]
    fn set_crop_applies_limits_and_commits_the_result(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            loaded_cropper(
                (800, 600),
                ImageCropperOptions {
                    aspect_ratio: Some(1.0),
                    min_width: 100.0,
                    min_height: 100.0,
                    ..Default::default()
                },
                cx,
            )
        });
        let commits = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|cx| {
            let commits = commits.clone();
            cx.subscribe(&cropper, move |_, event: &CropCommitted, _| {
                commits.borrow_mut().push(*event)
            })
        });
        for (requested, expected) in [
            (
                rect(700.0, -50.0, 400.0, 20.0),
                rect(700.0, 0.0, 100.0, 100.0),
            ),
            (rect(0.0, 0.0, 400.0, 200.0), rect(0.0, 0.0, 200.0, 200.0)),
            (
                rect(100.0, 100.0, 200.0, 200.0),
                rect(100.0, 100.0, 200.0, 200.0),
            ),
        ] {
            assert!(cropper.update(cx, |view, cx| view.set_crop(requested, cx)));
            assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(expected));
            let event = *commits.borrow().last().unwrap();
            assert_eq!((event.crop, event.reason), (expected, Reason::Imperative));
        }
    }

    #[gpui::test]
    fn invalid_and_identical_requests_emit_no_change(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            loaded_cropper(
                (4032, 3024),
                ImageCropperOptions {
                    aspect_ratio: Some(16.0 / 9.0),
                    ..Default::default()
                },
                cx,
            )
        });
        let changes = Rc::new(Cell::new(0));
        let _subscription = cx.update(|cx| {
            let changes = changes.clone();
            cx.subscribe(&cropper, move |_, _: &CropChanged, _| {
                changes.set(changes.get() + 1)
            })
        });
        cropper.update(cx, |view, cx| {
            let before = view.crop().unwrap();
            assert!(!view.set_crop(before, cx));
            assert!(!view.set_crop(
                ImageCrop {
                    width: f64::NAN,
                    ..before
                },
                cx
            ));
            assert_eq!(view.crop(), Some(before));
        });
        assert_eq!(changes.get(), 0);
    }

    #[test]
    fn rounded_crops_stay_inside_the_image() {
        for (aspect_ratio, requested) in [
            (Some(2.0), rect(0.0, 600.0, 337.0, 200.0)),
            (None, rect(1000.0, 0.0, 200.5, 100.0)),
        ] {
            let crop = geometry::limit(
                requested,
                (800, 600),
                &ImageCropperOptions {
                    aspect_ratio,
                    ..Default::default()
                },
            );
            assert!(crop.y + crop.height <= 600.0);
            assert!(crop.x + crop.width <= 800.0);
        }
    }

    #[test]
    fn initial_frame_is_largest_and_box_respects_minimum() {
        let frame = geometry::initial(
            (400, 300),
            &ImageCropperOptions {
                mode: ImageCropperMode::Frame,
                aspect_ratio: Some(1.0),
                ..Default::default()
            },
        );
        assert_eq!(frame, rect(50.0, 0.0, 300.0, 300.0));
        let selection = geometry::initial(
            (400, 300),
            &ImageCropperOptions {
                min_width: 380.0,
                ..Default::default()
            },
        );
        assert_eq!((selection.width, selection.height), (380.0, 285.0));
    }

    #[gpui::test]
    fn focused_handle_arrows_move_only_its_edges_and_respect_ratio(cx: &mut TestAppContext) {
        for (aspect_ratio, handle, key, expected) in [
            (None, 6, "shift-right", rect(100.0, 100.0, 110.0, 100.0)),
            (Some(1.0), 5, "shift-left", rect(90.0, 90.0, 110.0, 110.0)),
        ] {
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                loaded_cropper(
                    (400, 300),
                    ImageCropperOptions {
                        aspect_ratio,
                        default_crop: Some(rect(100.0, 100.0, 100.0, 100.0)),
                        ..Default::default()
                    },
                    cx,
                )
            });
            cx.update(|window, cx| cropper.read(cx).handles[handle].clone().focus(window, cx));
            cx.simulate_keystrokes(key);
            assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(expected));
            cx.update(|window, cx| cropper.read(cx).handles[1].clone().focus(window, cx));
            cx.simulate_keystrokes("up");
            assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(expected));
        }
    }

    #[gpui::test]
    fn zoom_stays_centered_and_clamps_to_its_limits(cx: &mut TestAppContext) {
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            loaded_cropper(
                (400, 300),
                ImageCropperOptions {
                    aspect_ratio: Some(1.0),
                    max_zoom: 3.0,
                    ..Default::default()
                },
                cx,
            )
        });
        cropper.update(cx, |view, cx| {
            assert_eq!(view.zoom(), 1.25);
            assert!(view.set_zoom(2.0, cx));
            assert_eq!(view.crop(), Some(rect(125.0, 75.0, 150.0, 150.0)));
            assert!(view.set_zoom(8.0, cx));
            assert_eq!(view.crop(), Some(rect(150.0, 100.0, 100.0, 100.0)));
        });
        cx.update(|window, cx| cropper.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("-");
        assert_eq!(cropper.read_with(cx, |view, _| view.zoom()), 2.4);
        cropper.update(cx, |view, cx| {
            assert!(view.set_zoom(0.5, cx));
            assert_eq!(view.zoom(), 1.0);
        });
    }

    #[gpui::test]
    fn fixed_ratio_turn_preserves_zoom_subject_to_minimum(cx: &mut TestAppContext) {
        for (min_width, zoom, size) in [(1.0, 2.0, (150.0, 113.0)), (100.0, 4.0, (100.0, 75.0))] {
            let cropper = cx.new(|cx| {
                loaded_cropper(
                    (400, 300),
                    ImageCropperOptions {
                        aspect_ratio: Some(4.0 / 3.0),
                        min_width,
                        ..Default::default()
                    },
                    cx,
                )
            });
            cropper.update(cx, |view, cx| {
                assert!(view.set_zoom(zoom, cx));
                assert!(view.rotate(true, cx));
                let crop = view.crop().unwrap();
                assert_eq!(crop.rotation, ImageRotation::Deg90);
                assert_eq!((crop.width, crop.height), size);
                assert!(crop.x + crop.width <= 300.0);
                assert!((view.zoom() - zoom.min(3.0)).abs() < 0.05);
            });
        }
    }

    #[gpui::test]
    fn flip_mirrors_selection_across_each_image_axis(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            loaded_cropper(
                (400, 300),
                ImageCropperOptions {
                    default_crop: Some(rect(10.0, 20.0, 100.0, 50.0)),
                    ..Default::default()
                },
                cx,
            )
        });
        cropper.update(cx, |view, cx| {
            assert!(view.flip(ImageCropperFlipDirection::Horizontal, cx));
            let horizontal = view.crop().unwrap();
            assert_eq!(
                (horizontal.x, horizontal.y, horizontal.flip_x),
                (290.0, 20.0, true)
            );
            assert!(view.flip(ImageCropperFlipDirection::Vertical, cx));
            let both = view.crop().unwrap();
            assert_eq!((both.x, both.y, both.flip_y), (290.0, 230.0, true));
        });
    }

    #[gpui::test]
    fn changed_owner_crop_is_applied_through_options(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            loaded_cropper(
                (400, 300),
                ImageCropperOptions {
                    crop: Some(rect(0.0, 0.0, 100.0, 100.0)),
                    ..Default::default()
                },
                cx,
            )
        });
        cropper.update(cx, |view, cx| {
            let mut options = view.options();
            options.crop.as_mut().unwrap().x = 40.0;
            let expected = options.crop;
            view.set_options(options, cx);
            assert_eq!(view.crop(), expected);
        });
    }

    #[gpui::test]
    fn owner_crop_survives_loading_and_ratio_proposals(cx: &mut TestAppContext) {
        let given = rect(2.25, 4., 120., 60.);
        let commits = Rc::new(RefCell::new(Vec::new()));
        let cropper = cx.new(|cx| {
            let commits = commits.clone();
            let mut view = mounted_cropper(
                "Photo",
                ImageCropperOptions {
                    crop: Some(given),
                    min_width: 200.,
                    on_crop_commit: Some(Rc::new(move |crop, details| {
                        commits.borrow_mut().push((crop, details.reason));
                    })),
                    ..Default::default()
                },
                cx,
            );
            assert_eq!(view.crop(), Some(given));
            assert!(view.state().loading);
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            assert_eq!(view.crop(), Some(given));
            assert!(view.display.is_some());
            view
        });
        cropper.update(cx, |view, cx| {
            view.set_options(
                ImageCropperOptions {
                    aspect_ratio: Some(1.),
                    ..view.options()
                },
                cx,
            );
            assert!(commits.borrow().is_empty());
        });
        assert_eq!(
            *commits.borrow(),
            [(rect(0., 0., 200., 200.), Reason::AspectRatioChange)]
        );
        cropper.update(cx, |view, cx| {
            assert_eq!(view.crop(), Some(given));
            view.set_options(
                ImageCropperOptions {
                    crop: None,
                    src: Some("missing-image.png".into()),
                    ..view.options()
                },
                cx,
            );
            assert!(view.state().loading);
            assert_eq!(view.crop(), Some(given));
            assert!(!view.rotate(true, cx));
        });
        cx.run_until_parked();
        cropper.read_with(cx, |view, _| {
            assert!(view.state().error);
            assert_eq!(view.crop(), Some(given));
        });
    }

    #[gpui::test]
    fn live_limits_apply_to_the_next_edit_only(cx: &mut TestAppContext) {
        let given = rect(2.25, 4., 120., 60.);
        let cropper = cx.new(|cx| {
            loaded_cropper(
                (400, 300),
                ImageCropperOptions {
                    default_crop: Some(given),
                    ..Default::default()
                },
                cx,
            )
        });
        cropper.update(cx, |view, cx| {
            view.set_options(
                ImageCropperOptions {
                    min_width: 200.,
                    ..view.options()
                },
                cx,
            );
        });
        cropper.update(cx, |view, cx| {
            assert_eq!(view.crop(), Some(given));
            assert!(view.set_crop(rect(given.x, given.y, 0., -2.), cx));
            assert_eq!(view.crop(), Some(rect(2., 4., 200., 30.)));
        });
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn vetoing_escape_commits_the_last_accepted_drag_with_its_move(cx: &mut TestAppContext) {
        let given = rect(100., 100., 100., 100.);
        let commits = Rc::new(RefCell::new(Vec::new()));
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            let commits = commits.clone();
            loaded_cropper(
                (400, 300),
                ImageCropperOptions {
                    mode: ImageCropperMode::Frame,
                    default_crop: Some(given),
                    on_crop_change: Some(Rc::new(move |crop, d| {
                        if crop == given {
                            d.cancel()
                        }
                    })),
                    on_crop_commit: Some(Rc::new(move |crop, d| {
                        let Some(InputEvent::MouseMove(event)) = &d.event else {
                            panic!("expected the last pointer move")
                        };
                        commits.borrow_mut().push((crop, event.position));
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        let start = cx.debug_bounds("image-cropper-viewport").unwrap().center();
        let end = start + point(px(20.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_keystrokes("escape");
        let held = cropper.read_with(cx, |view, _| view.crop().unwrap());
        assert_ne!(given, held);
        assert_eq!(*commits.borrow(), [(held, end)]);
    }

    #[gpui::test]
    fn aspect_ratio_change_fits_about_center_and_reports_reason(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| loaded_cropper((400, 300), Default::default(), cx));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|cx| {
            let changes = changes.clone();
            cx.subscribe(&cropper, move |_, event: &CropChanged, _| {
                changes.borrow_mut().push(*event)
            })
        });
        let expected = rect(80.0, 30.0, 240.0, 240.0);
        cropper.update(cx, |view, cx| {
            view.set_options(
                ImageCropperOptions {
                    aspect_ratio: Some(1.0),
                    ..view.options()
                },
                cx,
            );
            assert_ne!(view.crop(), Some(expected));
        });
        assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(expected));
        assert_eq!(
            &*changes.borrow(),
            &[CropChanged {
                crop: expected,
                reason: Reason::AspectRatioChange
            }]
        );
    }

    #[gpui::test]
    fn disabled_cropper_ignores_keyboard_and_controls(cx: &mut TestAppContext) {
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            loaded_cropper(
                (400, 300),
                ImageCropperOptions {
                    disabled: true,
                    ..Default::default()
                },
                cx,
            )
        });
        let before = cropper.read_with(cx, |view, _| view.crop());
        cx.update(|window, cx| {
            window.focus_next(cx);
            assert!(window.focused(cx).is_none());
            cropper.read(cx).focus_handle(cx).focus(window, cx);
        });
        cx.simulate_keystrokes("right");
        cropper.update(cx, |view, cx| {
            assert!(!view.rotate(true, cx));
            assert!(!view.flip(ImageCropperFlipDirection::Horizontal, cx));
            assert!(!view.set_zoom(2.0, cx));
            assert_eq!(view.crop(), before);
        });
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn interrupted_pointer_gestures_restore_crop_without_commit(cx: &mut TestAppContext) {
        for mode in [ImageCropperMode::r#box, ImageCropperMode::Frame] {
            let drag_changes = Rc::new(RefCell::new(Vec::new()));
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                let mut view = mounted_cropper(
                    "Photo",
                    ImageCropperOptions {
                        on_crop_change: Some(Rc::new({
                            let moves = drag_changes.clone();
                            move |crop, details| {
                                let Some(InputEvent::MouseMove(event)) = &details.event else {
                                    panic!("expected the pointer move")
                                };
                                moves.borrow_mut().push((
                                    CropChanged {
                                        crop,
                                        reason: details.reason,
                                    },
                                    event.clone(),
                                ));
                            }
                        })),
                        mode,
                        default_crop: Some(rect(100.0, 100.0, 100.0, 100.0)),
                        ..Default::default()
                    },
                    cx,
                );
                view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                    .unwrap();
                view
            });
            let changes = Rc::new(RefCell::new(Vec::new()));
            let commits = Rc::new(Cell::new(0));
            let (_change, _commit) = cx.update(|_, cx| {
                let changes = changes.clone();
                let commits = commits.clone();
                (
                    cx.subscribe(&cropper, move |_, event: &CropChanged, _| {
                        changes.borrow_mut().push(*event)
                    }),
                    cx.subscribe(&cropper, move |_, _: &CropCommitted, _| {
                        commits.set(commits.get() + 1)
                    }),
                )
            });
            let viewport = cx.debug_bounds("image-cropper-viewport").unwrap();
            let initial = cropper.read_with(cx, |view, _| view.crop().unwrap());
            let start = geometry::layout(
                initial,
                (400, 300),
                &cropper.read_with(cx, |view, _| view.options()),
                viewport,
            )
            .selection
            .center();
            let end = point(start.x + px(20.0), start.y);
            let modifiers = Modifiers::default();
            let interrupts: [fn(&mut VisualTestContext, Point<Pixels>, Modifiers); 3] = [
                |cx: &mut gpui::VisualTestContext, _, _| {
                    cx.simulate_keystrokes("escape");
                },
                |cx: &mut gpui::VisualTestContext, end, modifiers| {
                    cx.simulate_mouse_move(end, None, modifiers)
                },
                |cx: &mut gpui::VisualTestContext, _, _| cx.deactivate_window(),
            ];
            for interrupt in interrupts {
                cx.update(|window, _| window.activate_window());
                cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
                cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
                assert_ne!(cropper.read_with(cx, |view, _| view.crop()), Some(initial));
                let last_move = point(end.x + px(1.0), end.y);
                let last_modifiers = Modifiers {
                    shift: true,
                    ..modifiers
                };
                cx.simulate_mouse_move(last_move, MouseButton::Left, last_modifiers);
                interrupt(cx, end, modifiers);
                assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(initial));
                assert_eq!(
                    changes.borrow().last(),
                    Some(&CropChanged {
                        crop: initial,
                        reason: Reason::Drag
                    })
                );
                let events = drag_changes.borrow();
                let (change, restored) = events.last().unwrap();
                assert_eq!(change, changes.borrow().last().unwrap());
                assert_eq!(restored.position, last_move);
                assert_eq!(restored.pressed_button, Some(MouseButton::Left));
                assert_eq!(restored.modifiers, last_modifiers);
                assert_eq!(commits.get(), 0);
                cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
            }
        }
    }
}
