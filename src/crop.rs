//! Native image cropping and PNG, JPEG, and WebP export.

mod geometry;
mod image;

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use ::image::{DynamicImage, Frame, ImageError};
use geometry::Layout;
use gpui::{
    App, Bounds, Context, Corners, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, PinchEvent, Pixels, Point, Render, RenderImage, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, TouchPhase, Window, accesskit::Role,
    canvas, container_query, div, fill, point, px, rgb, rgba, size,
};

pub use geometry::ImageCropperHandlePosition;
pub use image::{
    CropImageOptions, CroppedImage, ImageCrop, ImageCropperShape, ImageRotation, ImageSource,
    crop_image,
};

/// How the selection and image move.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageCropperMode {
    /// Move or resize a selection over the full image.
    #[default]
    Box,
    /// Pan and zoom the image behind a fixed selection.
    Frame,
}

/// The axis mirrored after rotation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageCropperFlipDirection {
    /// Mirror from left to right.
    #[default]
    Horizontal,
    /// Mirror from top to bottom.
    Vertical,
}

/// Behavior and presentation settings for the native cropper.
#[derive(Clone, Copy, Debug)]
pub struct ImageCropperOptions {
    /// How the image and selection move.
    pub mode: ImageCropperMode,
    /// Outline of the selection.
    pub shape: ImageCropperShape,
    /// Fixed crop width divided by height.
    pub aspect_ratio: Option<f64>,
    /// Minimum width in image pixels.
    pub min_width: f64,
    /// Minimum height in image pixels.
    pub min_height: f64,
    /// Maximum magnification relative to the largest crop at its ratio.
    pub max_zoom: f64,
    /// Prevent interaction and programmatic crop changes.
    pub disabled: bool,
    /// Owner-controlled crop. Use `set_options` to accept a proposed crop.
    pub crop: Option<ImageCrop>,
    /// Crop for the first successfully loaded source.
    pub default_crop: Option<ImageCrop>,
    /// Paint the rule-of-thirds grid.
    pub grid: bool,
}

impl Default for ImageCropperOptions {
    fn default() -> Self {
        Self {
            mode: ImageCropperMode::Box,
            shape: ImageCropperShape::Rectangle,
            aspect_ratio: None,
            min_width: 1.0,
            min_height: 1.0,
            max_zoom: 10.0,
            disabled: false,
            crop: None,
            default_crop: None,
            grid: true,
        }
    }
}

impl ImageCropperOptions {
    fn aspect(self) -> Option<f64> {
        self.aspect_ratio
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
    }
}

/// The interaction that changed a crop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageCropperCropChangeReason {
    /// A source became available.
    ImageLoad,
    /// Pointer drag.
    Drag,
    /// Native pinch gesture.
    Pinch,
    /// Pointer wheel zoom.
    Wheel,
    /// Keyboard pan or resize.
    StepKey,
    /// Keyboard zoom.
    ZoomKey,
    /// Keyboard rotation.
    RotateKey,
    /// A zoom control changed.
    ZoomInput,
    /// A rotation control was pressed.
    RotatePress,
    /// A flip control was pressed.
    FlipPress,
    /// Crop limits or aspect ratio changed.
    AspectRatioChange,
    /// A caller set the crop.
    Imperative,
}

/// Emitted for each change to the current crop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropChanged {
    /// Crop after the change.
    pub crop: ImageCrop,
    /// Cause of the change.
    pub reason: ImageCropperCropChangeReason,
}

/// Emitted when an interaction ends with a changed crop or a crop is initialized.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropCommitted {
    /// Crop before the interaction, or the initial crop for an image-load commit.
    pub previous: ImageCrop,
    /// Crop after the interaction.
    pub crop: ImageCrop,
    /// Cause of the change.
    pub reason: ImageCropperCropChangeReason,
}

/// A crop change during a pointer drag, paired with its native mouse move.
#[derive(Clone, Debug)]
pub struct CropDragChanged {
    /// The crop change, also emitted as a standalone event.
    pub change: CropChanged,
    /// The last move with the drag button held, including when the crop is restored.
    pub event: MouseMoveEvent,
}

struct Drag {
    start: Point<Pixels>,
    crop: ImageCrop,
    handle: Option<ImageCropperHandlePosition>,
    latest: ImageCrop,
    last_move: Option<MouseMoveEvent>,
    scale: f64,
}

/// A focusable native image crop editor. Use its GPUI entity to drive it from
/// external controls and subscribe to crop changes and commits.
pub struct ImageCropper {
    label: SharedString,
    focus: FocusHandle,
    handles: [FocusHandle; 8],
    options: ImageCropperOptions,
    source: Option<DynamicImage>,
    source_stem: Option<String>,
    load_error: bool,
    loaded_once: bool,
    display: Option<Arc<RenderImage>>,
    crop: Option<ImageCrop>,
    drag: Option<Drag>,
    zoom_input_change: Option<(ImageCrop, ImageCrop)>,
    wheel_change: Option<(ImageCrop, ImageCrop)>,
    pinch_change: Option<(ImageCrop, ImageCrop)>,
    wheel_commit: Option<Task<()>>,
    activation: Option<Subscription>,
}

use ImageCropperCropChangeReason as Reason;

impl ImageCropper {
    /// Creates an empty editor. Load a source with `set_source`.
    pub fn new(
        label: impl Into<SharedString>,
        options: ImageCropperOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            focus: cx.focus_handle().tab_stop(true),
            handles: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            options,
            source: None,
            source_stem: None,
            load_error: false,
            loaded_once: false,
            display: None,
            crop: None,
            drag: None,
            zoom_input_change: None,
            wheel_change: None,
            pinch_change: None,
            wheel_commit: None,
            activation: None,
        }
    }

    /// Loads a native image, clears the crop on failure, and returns the decode result.
    pub fn set_source(
        &mut self,
        source: ImageSource<'_>,
        cx: &mut Context<Self>,
    ) -> Result<(), ImageError> {
        match source.load() {
            Ok(image) => {
                self.set_image(image, cx)?;
                self.source_stem = source.stem().map(str::to_owned);
                Ok(())
            }
            Err(error) => {
                self.clear(cx);
                self.load_error = true;
                Err(error)
            }
        }
    }

    /// Replaces the image with decoded pixels and initializes the crop.
    pub fn set_image(
        &mut self,
        image: DynamicImage,
        cx: &mut Context<Self>,
    ) -> Result<(), ImageError> {
        self.clear(cx);
        let natural = (image.width(), image.height());
        if natural.0 == 0 || natural.1 == 0 {
            self.load_error = true;
            return Err(image::invalid("The source image is empty"));
        }
        self.source = Some(image);
        let controlled = self.options.crop.filter(|crop| crop.valid());
        let default = self
            .options
            .default_crop
            .filter(|crop| !self.loaded_once && crop.valid());
        self.loaded_once = true;
        let crop = controlled.or(default).map_or_else(
            || geometry::initial(natural, self.options),
            |crop| geometry::limit(crop, natural, self.options),
        );
        self.apply(crop, cx);
        if controlled.is_none() && default.is_none() {
            cx.emit(CropChanged {
                crop,
                reason: Reason::ImageLoad,
            });
            cx.emit(CropCommitted {
                previous: crop,
                crop,
                reason: Reason::ImageLoad,
            });
        }
        Ok(())
    }

    /// Clears the image and abandons any active interaction.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.source = None;
        self.source_stem = None;
        self.display = None;
        self.crop = None;
        self.drag = None;
        self.load_error = false;
        self.zoom_input_change = None;
        self.wheel_change = None;
        self.pinch_change = None;
        self.wheel_commit = None;
        cx.notify();
    }

    /// Returns true if the last source could not be loaded.
    pub fn has_error(&self) -> bool {
        self.load_error
    }

    /// Returns the crop as it appears after rotation and flips.
    pub fn crop(&self) -> Option<ImageCrop> {
        self.crop
    }

    /// Returns the current settings.
    pub fn options(&self) -> ImageCropperOptions {
        self.options
    }

    /// Updates the settings and fits the crop when the aspect or bounds change.
    pub fn set_options(&mut self, options: ImageCropperOptions, cx: &mut Context<Self>) {
        let previous = self.options;
        self.options = options;
        if options.disabled || previous.mode != options.mode {
            self.zoom_commit(cx);
            self.end_drag(cx);
            self.finish_pinch(false, cx);
            self.finish_wheel(cx);
        }
        if let Some((mut crop, natural)) = self.current() {
            if let Some(controlled) = options.crop.filter(|crop| crop.valid()) {
                self.apply(geometry::limit(controlled, natural, options), cx);
                cx.notify();
                return;
            }
            if previous.aspect() == options.aspect()
                && previous.min_width == options.min_width
                && previous.min_height == options.min_height
                && previous.max_zoom == options.max_zoom
            {
                cx.notify();
                return;
            }
            if let Some(ratio) = options.aspect()
                && options.aspect() != previous.aspect()
                && (crop.width / ratio - crop.height).abs() > 1.0
            {
                crop = geometry::fit(crop, natural, options, geometry::zoom_of(crop, natural));
            }
            self.step(
                geometry::limit(crop, natural, options),
                Reason::AspectRatioChange,
                cx,
            );
        }
        cx.notify();
    }

    /// Sets a crop within the image and configured size limits.
    pub fn set_crop(&mut self, crop: ImageCrop, cx: &mut Context<Self>) -> bool {
        if self.options.disabled || !crop.valid() {
            return false;
        }
        let Some((_, natural)) = self.current() else {
            return false;
        };
        self.step(
            geometry::limit(crop, natural, self.options),
            Reason::Imperative,
            cx,
        )
    }

    /// Returns magnification relative to the largest selection of the same ratio.
    pub fn zoom(&self) -> f64 {
        self.current()
            .map_or(1.0, |(crop, natural)| geometry::zoom_of(crop, natural))
    }

    /// Zooms about the selection's center, within the configured limits.
    pub fn set_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) -> bool {
        self.zoom_step(zoom, Reason::Imperative, cx)
    }

    /// Updates zoom while an external control is being adjusted.
    pub fn zoom_input(&mut self, zoom: f64, cx: &mut Context<Self>) -> bool {
        if self.options.disabled || !zoom.is_finite() || (self.zoom() - zoom).abs() < 1e-9 {
            return false;
        }
        let Some((crop, natural)) = self.current() else {
            return false;
        };
        self.finish_wheel(cx);
        self.finish_pinch(false, cx);
        self.end_drag(cx);
        let (first, latest) = self.zoom_input_change.unwrap_or((crop, crop));
        let target = geometry::zoom(crop, natural, self.options, zoom, None);
        if self.change(latest, target, Reason::ZoomInput, cx) {
            self.zoom_input_change = Some((first, target));
            true
        } else {
            false
        }
    }

    /// Commits the zoom changes made since the external control began adjusting.
    pub fn zoom_commit(&mut self, cx: &mut Context<Self>) {
        if let Some((first, latest)) = self.zoom_input_change.take() {
            self.commit(first, latest, Reason::ZoomInput, cx);
        }
    }

    /// Turns the displayed image by a quarter turn and carries the selection with it.
    pub fn rotate(&mut self, clockwise: bool, cx: &mut Context<Self>) -> bool {
        self.rotate_step(clockwise, Reason::RotatePress, cx)
    }

    /// Mirrors the displayed image and carries the selection with it.
    pub fn flip(&mut self, direction: ImageCropperFlipDirection, cx: &mut Context<Self>) -> bool {
        if self.options.disabled {
            return false;
        }
        let Some((mut crop, natural)) = self.current() else {
            return false;
        };
        let (width, height) = crop.rotation.shown(natural);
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
        self.step(crop, Reason::FlipPress, cx)
    }

    /// Moves the crop or a selected edge in image pixels, respecting the current limits.
    pub fn resize(
        &mut self,
        handle: Option<ImageCropperHandlePosition>,
        dx: f64,
        dy: f64,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.options.disabled || !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let Some((crop, natural)) = self.current() else {
            return false;
        };
        self.step(
            geometry::resize(crop, natural, self.options, handle, (dx, dy), false),
            Reason::Imperative,
            cx,
        )
    }

    /// Focuses the selection when an image is available and enabled.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if self.crop.is_some() && !self.options.disabled {
            self.focus.focus(window, cx);
        }
    }

    /// Returns true during a pointer drag.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Encodes the currently selected region. Pass the selection's shape to mask it.
    pub fn export(&self, options: CropImageOptions) -> Result<CroppedImage, ImageError> {
        let Some((image, crop)) = self.source.as_ref().zip(self.crop) else {
            return Err(image::invalid("There is no crop to export"));
        };
        let use_stem = options.name.as_deref().is_none_or(str::is_empty);
        let mut file = crop_image(ImageSource::Decoded(image), crop, options)?;
        if use_stem && let Some(stem) = &self.source_stem {
            let extension = match file.mime_type {
                "image/jpeg" => "jpg",
                "image/webp" => "webp",
                _ => "png",
            };
            file.name = format!("{stem}.{extension}");
        }
        Ok(file)
    }

    fn current(&self) -> Option<(ImageCrop, (u32, u32))> {
        let source = self.source.as_ref()?;
        Some((self.crop?, (source.width(), source.height())))
    }

    fn apply(&mut self, crop: ImageCrop, cx: &mut Context<Self>) {
        if self.crop == Some(crop) {
            return;
        }
        if self.crop.is_none_or(|previous| {
            (previous.rotation, previous.flip_x, previous.flip_y)
                != (crop.rotation, crop.flip_x, crop.flip_y)
        }) && let Some(source) = &self.source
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

    fn change(
        &mut self,
        previous: ImageCrop,
        crop: ImageCrop,
        reason: Reason,
        cx: &mut Context<Self>,
    ) -> bool {
        if previous == crop {
            return false;
        }
        if self.options.crop.is_none_or(|crop| !crop.valid()) {
            self.apply(crop, cx);
        }
        cx.emit(CropChanged { crop, reason });
        true
    }

    fn commit(&self, previous: ImageCrop, crop: ImageCrop, reason: Reason, cx: &mut Context<Self>) {
        if crop != previous {
            cx.emit(CropCommitted {
                previous,
                crop,
                reason,
            });
        }
    }

    fn step(&mut self, crop: ImageCrop, reason: Reason, cx: &mut Context<Self>) -> bool {
        self.zoom_commit(cx);
        self.finish_wheel(cx);
        self.finish_pinch(false, cx);
        self.end_drag(cx);
        let Some(previous) = self.crop else {
            return false;
        };
        if self.change(previous, crop, reason, cx) {
            self.commit(previous, crop, reason, cx);
            true
        } else {
            false
        }
    }

    fn finish_wheel(&mut self, cx: &mut Context<Self>) {
        self.wheel_commit = None;
        if let Some((previous, latest)) = self.wheel_change.take() {
            self.commit(previous, latest, Reason::Wheel, cx);
        }
    }

    fn zoom_step(&mut self, zoom: f64, reason: Reason, cx: &mut Context<Self>) -> bool {
        if self.options.disabled
            || !zoom.is_finite()
            || (self.zoom() - zoom).abs() <= self.zoom() * 1e-12
        {
            return false;
        }
        let Some((crop, natural)) = self.current() else {
            return false;
        };
        self.step(
            geometry::zoom(crop, natural, self.options, zoom, None),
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
        let shown = crop.rotation.shown(natural);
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
            rotation: crop.rotation.turn(clockwise),
            flip_x: crop.flip_y,
            flip_y: crop.flip_x,
        };
        if self.options.aspect().is_some() {
            next = geometry::fit(
                next,
                natural,
                self.options,
                geometry::zoom_of(crop, natural),
            );
        }
        self.step(next, reason, cx)
    }

    fn begin_drag(
        &mut self,
        event: &MouseDownEvent,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.options.disabled {
            return;
        }
        let Some((crop, natural)) = self.current() else {
            return;
        };
        let layout = geometry::layout(crop, natural, self.options, bounds);
        if layout.scale <= 0.0 {
            return;
        }
        let handle_index = (self.options.mode == ImageCropperMode::Box)
            .then(|| nearest_handle(layout.selection, event.position))
            .flatten();
        let target = match self.options.mode {
            ImageCropperMode::Box => layout.selection,
            ImageCropperMode::Frame => layout.image,
        };
        if handle_index.is_none() && !target.contains(&event.position) {
            return;
        }
        self.zoom_commit(cx);
        self.finish_wheel(cx);
        self.finish_pinch(false, cx);
        let (focus, handle) = handle_index.map_or((&self.focus, None), |index| {
            (
                &self.handles[index],
                Some(ImageCropperHandlePosition::ALL[index]),
            )
        });
        focus.focus(window, cx);
        self.drag = Some(Drag {
            start: event.position,
            crop,
            handle,
            latest: crop,
            last_move: None,
            scale: layout.scale,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn move_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.cancel_drag(cx);
            return;
        }
        let Some((_, natural)) = self.current() else {
            return;
        };
        let sign = if self.options.mode == ImageCropperMode::Frame {
            -1.0
        } else {
            1.0
        };
        let delta = event.position - drag.start;
        let delta = (
            sign * f64::from(delta.x) / drag.scale,
            sign * f64::from(delta.y) / drag.scale,
        );
        let crop = geometry::resize(
            drag.crop,
            natural,
            self.options,
            drag.handle,
            delta,
            event.modifiers.shift,
        );
        let previous = drag.latest;
        self.change_drag(previous, crop, event, cx);
        if let Some(drag) = &mut self.drag {
            drag.latest = crop;
            drag.last_move = Some(event.clone());
        }
        cx.stop_propagation();
    }

    fn change_drag(
        &mut self,
        previous: ImageCrop,
        crop: ImageCrop,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        if self.change(previous, crop, Reason::Drag, cx) {
            cx.emit(CropDragChanged {
                change: CropChanged {
                    crop,
                    reason: Reason::Drag,
                },
                event: event.clone(),
            });
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            self.commit(drag.crop, drag.latest, Reason::Drag, cx);
            cx.notify();
        }
    }

    fn cancel_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            if let Some(event) = &drag.last_move {
                self.change_drag(drag.latest, drag.crop, event, cx);
            }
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
        let layout = geometry::layout(crop, natural, self.options, bounds);
        if layout.scale <= 0.0 {
            return None;
        }
        let at = at - layout.image.origin;
        let at = (
            f64::from(at.x) / layout.scale,
            f64::from(at.y) / layout.scale,
        );
        let target = geometry::zoom(crop, natural, self.options, self.zoom() * factor, Some(at));
        Some((crop, target))
    }

    fn pinch(&mut self, event: &PinchEvent, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        match event.phase {
            TouchPhase::Cancelled | TouchPhase::Ended => {
                if self.pinch_change.is_some() {
                    self.finish_pinch(event.phase == TouchPhase::Cancelled, cx);
                    cx.stop_propagation();
                }
            }
            TouchPhase::Started | TouchPhase::Moved => {
                let factor = 1.0 + f64::from(event.delta);
                if let Some((crop, target)) = self.zoom_at_pointer(factor, event.position, bounds) {
                    self.zoom_commit(cx);
                    self.finish_wheel(cx);
                    let (first, latest) = self.pinch_change.unwrap_or((crop, crop));
                    if self.change(latest, target, Reason::Pinch, cx) {
                        self.pinch_change = Some((first, target));
                    }
                    cx.stop_propagation();
                }
            }
        }
    }

    fn finish_pinch(&mut self, cancel: bool, cx: &mut Context<Self>) {
        if let Some((first, latest)) = self.pinch_change.take() {
            if cancel {
                self.change(latest, first, Reason::Pinch, cx);
            } else {
                self.commit(first, latest, Reason::Pinch, cx);
            }
        }
    }

    fn wheel(&mut self, event: &ScrollEvent, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let delta = f64::from(event.delta.pixel_delta(px(16.0)).y).clamp(-50.0, 50.0);
        let Some((crop, next)) = self.zoom_at_pointer((delta * 0.01).exp(), event.position, bounds)
        else {
            return;
        };
        self.zoom_commit(cx);
        self.finish_pinch(false, cx);
        let (first, latest) = self.wheel_change.unwrap_or((crop, crop));
        if self.change(latest, next, Reason::Wheel, cx) {
            self.wheel_change = Some((first, next));
        }
        if self.wheel_change.is_some() {
            let timer = cx.background_executor().timer(Duration::from_millis(300));
            self.wheel_commit = Some(cx.spawn(async move |this, cx| {
                timer.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some((previous, latest)) = this.wheel_change.take() {
                        this.commit(previous, latest, Reason::Wheel, cx);
                    }
                });
            }));
        }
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
        let scale = geometry::layout(crop, natural, self.options, bounds).scale;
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
                self.options,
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

impl EventEmitter<CropChanged> for ImageCropper {}
impl EventEmitter<CropDragChanged> for ImageCropper {}
impl EventEmitter<CropCommitted> for ImageCropper {}

impl Focusable for ImageCropper {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn handle_point(selection: Bounds<Pixels>, handle: ImageCropperHandlePosition) -> Point<Pixels> {
    let (x, y) = handle.axes();
    point(
        selection.center().x + selection.size.width * (x as f32 / 2.0),
        selection.center().y + selection.size.height * (y as f32 / 2.0),
    )
}

fn nearest_handle(selection: Bounds<Pixels>, pointer: Point<Pixels>) -> Option<usize> {
    ImageCropperHandlePosition::ALL
        .iter()
        .enumerate()
        .filter_map(|(index, handle)| {
            let delta = handle_point(selection, *handle) - pointer;
            let distance = f64::from(delta.x).hypot(f64::from(delta.y));
            (distance <= 9.0).then_some((index, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

fn outline(builder: &mut PathBuilder, bounds: Bounds<Pixels>, shape: ImageCropperShape) {
    match shape {
        ImageCropperShape::Rectangle => {
            builder.move_to(bounds.origin);
            builder.line_to(point(bounds.right(), bounds.top()));
            builder.line_to(point(bounds.right(), bounds.bottom()));
            builder.line_to(point(bounds.left(), bounds.bottom()));
        }
        ImageCropperShape::Circle => {
            let radii = point(bounds.size.width / 2.0, bounds.size.height / 2.0);
            let left = point(bounds.left(), bounds.center().y);
            let right = point(bounds.right(), bounds.center().y);
            builder.move_to(left);
            builder.arc_to(radii, px(0.0), false, true, right);
            builder.arc_to(radii, px(0.0), false, true, left);
        }
    }
    builder.close();
}

fn paint_selection(
    window: &mut Window,
    viewport: Bounds<Pixels>,
    selection: Bounds<Pixels>,
    options: ImageCropperOptions,
    focus: bool,
    active: Option<usize>,
) {
    let mut shade = PathBuilder::fill();
    outline(&mut shade, viewport, ImageCropperShape::Rectangle);
    outline(&mut shade, selection, options.shape);
    if let Ok(path) = shade.build() {
        window.paint_path(path, rgba(crate::theme::media::MASK));
    }
    let accent = if focus {
        rgb(crate::theme::media::FOCUS)
    } else {
        rgb(crate::theme::media::HANDLE)
    };
    let mut stroke = PathBuilder::stroke(px(1.5));
    outline(&mut stroke, selection, options.shape);
    if let Ok(path) = stroke.build() {
        window.paint_path(path, accent);
    }
    if options.grid {
        let mut grid = PathBuilder::stroke(px(1.0));
        for fraction in [-1.0_f32 / 3.0, 1.0 / 3.0] {
            let center = selection.center();
            let rx = selection.size.width / 2.0;
            let ry = selection.size.height / 2.0;
            let extent = if options.shape == ImageCropperShape::Circle {
                (1.0 - fraction * fraction).sqrt()
            } else {
                1.0
            };
            let x = center.x + rx * fraction;
            let y = center.y + ry * fraction;
            grid.move_to(point(x, center.y - ry * extent));
            grid.line_to(point(x, center.y + ry * extent));
            grid.move_to(point(center.x - rx * extent, y));
            grid.line_to(point(center.x + rx * extent, y));
        }
        if let Ok(path) = grid.build() {
            window.paint_path(path, rgba(crate::theme::media::GUIDE));
        }
    }
    if options.mode == ImageCropperMode::Box && !options.disabled {
        for (index, handle) in ImageCropperHandlePosition::ALL.into_iter().enumerate() {
            let center = handle_point(selection, handle);
            let radius = if active == Some(index) {
                px(4.5)
            } else {
                px(3.0)
            };
            let bounds = Bounds::new(
                point(center.x - radius, center.y - radius),
                size(radius * 2.0, radius * 2.0),
            );
            window.paint_quad(fill(
                bounds,
                if active == Some(index) {
                    rgb(crate::theme::media::FOCUS)
                } else {
                    rgb(crate::theme::media::HANDLE)
                },
            ));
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
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let active = self
            .handles
            .iter()
            .position(|handle| handle.is_focused(window));
        let focused = self.focus.is_focused(window) || active.is_some();
        let options = self.options;
        let enabled = self.crop.is_some() && !options.disabled;
        let current = self.current();
        let display = self.display.clone();
        let mouse_move =
            cx.listener(|this, event: &MouseMoveEvent, _, cx| this.move_drag(event, cx));
        let release = cx.listener(|this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left {
                this.end_drag(cx);
            }
        });
        let viewport = canvas(
            {
                let bounds = bounds.clone();
                move |viewport, _, _| bounds.set(viewport)
            },
            move |viewport, (), window, _| {
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        mouse_move(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
                let Some(((crop, natural), display)) = current.zip(display) else {
                    return;
                };
                let Layout {
                    image,
                    selection,
                    scale,
                } = geometry::layout(crop, natural, options, viewport);
                if scale <= 0.0 {
                    return;
                }
                let _ = window.paint_image(viewport, image, Corners::default(), display, 0, false);
                paint_selection(window, viewport, selection, options, focused, active);
            },
        )
        .size_full();

        let mut root = div()
            .id("image-cropper")
            .relative()
            .overflow_hidden()
            .w_full()
            .h(px(320.0))
            .bg(rgb(crate::theme::media::CANVAS))
            .debug_selector(|| "image-cropper-viewport".to_owned())
            .track_focus(&self.focus.clone().tab_stop(enabled))
            .role(Role::Group)
            .aria_label(self.label.clone())
            .aria_description("Arrow keys move the crop. Plus and minus zoom. R rotates.")
            .on_key_down(cx.listener({
                let bounds = bounds.clone();
                move |this, event, window, cx| {
                    if this.focus.is_focused(window) {
                        this.key(event, None, bounds.get(), cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener({
                    let bounds = bounds.clone();
                    move |this, event, window, cx| this.begin_drag(event, bounds.get(), window, cx)
                }),
            )
            .on_pinch(cx.listener({
                let bounds = bounds.clone();
                move |this, event, _, cx| this.pinch(event, bounds.get(), cx)
            }))
            .on_scroll(cx.listener({
                let bounds = bounds.clone();
                move |this, event, _, cx| this.wheel(event, bounds.get(), cx)
            }))
            .child(viewport);
        if let Some((crop, natural)) = current
            && enabled
            && options.mode == ImageCropperMode::Box
        {
            let labels = [
                "Top",
                "Right",
                "Bottom",
                "Left",
                "Top right",
                "Top left",
                "Bottom right",
                "Bottom left",
            ];
            let handles = ImageCropperHandlePosition::ALL
                .into_iter()
                .enumerate()
                .map(|(index, handle)| {
                    let bounds = bounds.clone();
                    let element = div()
                        .id(("crop-handle", index))
                        .absolute()
                        .size(px(16.0))
                        .track_focus(&self.handles[index])
                        .tab_stop(true)
                        .role(Role::Group)
                        .aria_label(format!("{} resize handle", labels[index]))
                        .aria_description(
                            "Use the arrow keys to resize. Hold Shift for a larger step.",
                        )
                        .on_key_down(cx.listener(move |this, event, _, cx| {
                            this.key(event, Some(handle), bounds.get(), cx);
                        }));
                    (handle, element)
                })
                .collect::<Vec<_>>();
            root = root.child(
                container_query(move |size, _, _| {
                    let viewport = Bounds::new(point(px(0.0), px(0.0)), size);
                    let selection = geometry::layout(crop, natural, options, viewport).selection;
                    div()
                        .relative()
                        .size_full()
                        .children(handles.into_iter().map(|(handle, element)| {
                            let location = handle_point(selection, handle);
                            element.left(location.x - px(8.0)).top(location.y - px(8.0))
                        }))
                })
                .absolute()
                .top(px(0.0))
                .left(px(0.0)),
            );
        }
        root
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "crop")))]
mod tests {
    use super::*;
    use ::image::{Rgba, RgbaImage};
    use gpui::TestAppContext;

    #[test]
    fn exports_rotated_then_flipped_pixels() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| {
            Rgba([(x + y * 3) as u8, 30, 200, 255])
        }));
        let crop = ImageCrop {
            rotation: ImageRotation::Deg90,
            flip_x: true,
            ..ImageCrop::new(0.0, 1.0, 2.0, 2.0)
        };
        let file = crop_image(
            ImageSource::Decoded(&source),
            crop,
            CropImageOptions::default(),
        )
        .unwrap();
        assert_eq!(file.name, "image.png");
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgba8();
        assert_eq!(pixels.dimensions(), (2, 2));
        assert_eq!(
            pixels.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>(),
            [1, 4, 2, 5]
        );
    }

    #[test]
    fn clockwise_export_uses_turned_coordinates() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| {
            Rgba([(x + y * 3) as u8, 0, 0, 255])
        }));
        let crop = ImageCrop {
            rotation: ImageRotation::Deg90,
            ..ImageCrop::new(0.0, 0.0, 2.0, 3.0)
        };
        let file = crop_image(ImageSource::Decoded(&source), crop, Default::default()).unwrap();
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgba8();
        assert_eq!(pixels.dimensions(), (2, 3));
        assert_eq!(
            pixels.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>(),
            [3, 0, 4, 1, 5, 2]
        );
    }

    #[test]
    fn export_samples_fractional_crop_coordinates() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(2, 1, |x, _| {
            Rgba([(x * 255) as u8, 0, 0, 255])
        }));
        let file = crop_image(
            ImageSource::Decoded(&source),
            ImageCrop::new(0.5, 0.0, 1.0, 1.0),
            CropImageOptions::default(),
        )
        .unwrap();
        let output = ::image::load_from_memory(&file.bytes).unwrap().into_rgba8();
        assert!((127..=128).contains(&output.get_pixel(0, 0)[0]));
    }

    #[test]
    fn circle_masks_corners_and_exports_both_native_formats() {
        let source =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(16, 8, Rgba([255, 255, 255, 255])));
        let crop = ImageCrop::new(0.0, 0.0, 16.0, 8.0);
        let options = CropImageOptions {
            width: Some(32),
            shape: ImageCropperShape::Circle,
            ..CropImageOptions::default()
        };
        let png = crop_image(ImageSource::Decoded(&source), crop, options.clone()).unwrap();
        let pixels = ::image::load_from_memory(&png.bytes).unwrap().into_rgba8();
        assert_eq!(pixels.dimensions(), (32, 16));
        assert_eq!(pixels.get_pixel(0, 0)[3], 0);
        assert_eq!(pixels.get_pixel(16, 8)[3], 255);
        let jpeg = crop_image(
            ImageSource::Bytes(&png.bytes, Some("photo.png")),
            ImageCrop::new(0.0, 0.0, 32.0, 16.0),
            CropImageOptions {
                mime_type: Some("image/jpeg".into()),
                ..options
            },
        )
        .unwrap();
        assert_eq!(jpeg.name, "photo.jpg");
        assert_eq!(jpeg.mime_type, "image/jpeg");
        let rgb = ::image::load_from_memory(&jpeg.bytes).unwrap().into_rgb8();
        assert!(rgb.get_pixel(0, 0)[0] < 20);
        assert!(rgb.get_pixel(16, 8)[0] > 235);
    }

    fn make_cropper(options: ImageCropperOptions, cx: &mut Context<ImageCropper>) -> ImageCropper {
        let mut cropper = ImageCropper::new("Photo crop", options, cx);
        cropper
            .set_image(DynamicImage::new_rgb8(100, 80), cx)
            .unwrap();
        cropper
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
    fn frame_pinch_keeps_the_selection_still_and_cancellation_restores_the_crop(
        cx: &mut TestAppContext,
    ) {
        let options = ImageCropperOptions {
            mode: ImageCropperMode::Frame,
            aspect_ratio: Some(1.7),
            ..ImageCropperOptions::default()
        };
        let (cropper, cx) = cx.add_window_view(|_, cx| make_cropper(options, cx));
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
            geometry::layout(initial, (100, 80), options, viewport).selection,
            geometry::layout(zoomed, (100, 80), options, viewport).selection,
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
    }

    #[gpui::test]
    fn controlled_crop_commits_a_proposal_without_moving_the_selection(cx: &mut TestAppContext) {
        let initial = ImageCrop::new(20.0, 20.0, 50.0, 40.0);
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "crop")))]
mod parity_tests {
    use super::*;
    use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext};
    use std::cell::RefCell;

    #[test]
    fn export_crops_at_native_size_with_source_basename() {
        let source = DynamicImage::ImageRgba8(::image::RgbaImage::from_fn(100, 50, |x, y| {
            ::image::Rgba([x as u8, y as u8, 0, 255])
        }));
        let mut encoded = std::io::Cursor::new(Vec::new());
        source
            .write_to(&mut encoded, ::image::ImageFormat::Png)
            .unwrap();
        let file = crop_image(
            ImageSource::Bytes(encoded.get_ref(), Some("beach.jpeg")),
            ImageCrop::new(10.0, 20.0, 50.0, 25.0),
            CropImageOptions::default(),
        )
        .unwrap();
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgba8();
        assert_eq!(pixels.dimensions(), (50, 25));
        assert_eq!(pixels.get_pixel(0, 0).0, [10, 20, 0, 255]);
        assert_eq!(pixels.get_pixel(49, 24).0, [59, 44, 0, 255]);
        assert_eq!(
            (file.name.as_str(), file.mime_type),
            ("beach.png", "image/png")
        );
    }

    #[test]
    fn webp_quality_changes_the_encoded_image() {
        let source = DynamicImage::ImageRgb8(::image::ImageBuffer::from_fn(96, 96, |x, y| {
            ::image::Rgb([(x * 3) as u8, (y * 3) as u8, (x * y) as u8])
        }));
        let encode = |quality| {
            crop_image(
                ImageSource::Decoded(&source),
                ImageCrop::new(0., 0., 96., 96.),
                CropImageOptions {
                    mime_type: Some("image/webp".into()),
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

    #[test]
    fn webp_export_scales_to_requested_width_and_preserves_ratio() {
        let source = DynamicImage::ImageRgb8(::image::RgbImage::from_fn(100, 50, |x, y| {
            ::image::Rgb(match (x, y) {
                (0..20, 0..20) => [255, 0, 0],
                (20..40, 0..20) => [0, 255, 0],
                _ => [0, 0, 255],
            })
        }));
        let file = crop_image(
            ImageSource::Decoded(&source),
            ImageCrop::new(0.0, 0.0, 40.0, 20.0),
            CropImageOptions {
                width: Some(400),
                mime_type: Some("image/webp".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.name.as_str(), file.mime_type),
            ("image.webp", "image/webp")
        );
        assert_eq!(
            ::image::guess_format(&file.bytes).unwrap(),
            ::image::ImageFormat::WebP
        );
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgb8();
        assert_eq!(pixels.dimensions(), (400, 200));
        let [r, g, b] = pixels.get_pixel(100, 100).0;
        assert!(r > 240 && g < 15 && b < 15);
        let [r, g, b] = pixels.get_pixel(300, 100).0;
        assert!(r < 15 && g > 240 && b < 15);
    }

    #[test]
    fn circle_export_clips_to_the_output_circle() {
        let source = DynamicImage::ImageRgba8(::image::RgbaImage::from_pixel(
            100,
            50,
            ::image::Rgba([40, 80, 120, 255]),
        ));
        let file = crop_image(
            ImageSource::Decoded(&source),
            ImageCrop::new(0.0, 0.0, 50.0, 50.0),
            CropImageOptions {
                width: Some(200),
                shape: ImageCropperShape::Circle,
                ..Default::default()
            },
        )
        .unwrap();
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgba8();
        assert_eq!(pixels.dimensions(), (200, 200));
        for (x, y) in [(0, 0), (199, 0), (0, 199), (199, 199), (20, 20)] {
            assert_eq!(pixels.get_pixel(x, y)[3], 0);
        }
        for (x, y) in [(100, 100), (1, 100), (198, 100), (100, 1), (100, 198)] {
            assert_eq!(pixels.get_pixel(x, y).0, [40, 80, 120, 255]);
        }
    }

    #[test]
    fn export_falls_back_to_png_for_an_unsupported_format() {
        let source = DynamicImage::new_rgb8(10, 10);
        let file = crop_image(
            ImageSource::Decoded(&source),
            ImageCrop::new(0.0, 0.0, 10.0, 10.0),
            CropImageOptions {
                mime_type: Some("image/avif".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (file.name.as_str(), file.mime_type),
            ("image.png", "image/png")
        );
        assert_eq!(
            ::image::guess_format(&file.bytes).unwrap(),
            ::image::ImageFormat::Png
        );
    }

    #[test]
    fn export_rejects_zero_area() {
        assert!(
            crop_image(
                ImageSource::Decoded(&DynamicImage::new_rgb8(10, 10)),
                ImageCrop::new(0.0, 0.0, 0.0, 10.0),
                CropImageOptions::default(),
            )
            .is_err()
        );
    }

    #[test]
    fn horizontal_flip_mirrors_exported_pixels() {
        let source = DynamicImage::ImageRgba8(::image::RgbaImage::from_fn(3, 2, |x, y| {
            ::image::Rgba([(x + y * 3) as u8, 0, 0, 255])
        }));
        let crop = ImageCrop {
            flip_x: true,
            ..ImageCrop::new(0.0, 0.0, 3.0, 2.0)
        };
        let file = crop_image(ImageSource::Decoded(&source), crop, Default::default()).unwrap();
        let pixels = ::image::load_from_memory(&file.bytes).unwrap().into_rgba8();
        assert_eq!(
            pixels.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>(),
            [2, 1, 0, 5, 4, 3]
        );
    }

    #[test]
    fn box_fits_the_image_and_frame_fits_the_crop() {
        let crop = ImageCrop::new(100.0, 50.0, 200.0, 200.0);
        let bounds = Bounds::new(point(px(10.0), px(10.0)), size(px(400.0), px(400.0)));
        let natural = (400, 200);
        let in_box = geometry::layout(crop, natural, ImageCropperOptions::default(), bounds);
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
            ImageCropperOptions {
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
            ..ImageCrop::new(0.0, 0.0, 100.0, 50.0)
        };
        let (cropper, cx) = cx.add_window_view(|_, cx| {
            let mut view = ImageCropper::new(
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
                ..ImageCrop::new(250.0, 0.0, 50.0, 100.0)
            })
        );
        cx.update(|window, cx| cropper.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("shift-r");
        assert_eq!(cropper.read_with(cx, |view, _| view.crop()), Some(initial));
    }

    #[gpui::test]
    fn image_initialization_emits_change_then_commit(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            ImageCropper::new(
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
        let expected = ImageCrop::new(80.0, 30.0, 240.0, 240.0);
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
    fn default_crop_applies_when_set_before_first_load(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| ImageCropper::new("Photo", Default::default(), cx));
        cropper.update(cx, |view, cx| {
            let given = ImageCrop::new(17.0, 23.0, 100.0, 50.0);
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
            let mut view = ImageCropper::new(
                "Photo",
                ImageCropperOptions {
                    default_crop: Some(ImageCrop::new(10.0, 10.0, 50.0, 50.0)),
                    ..Default::default()
                },
                cx,
            );
            view.set_image(DynamicImage::new_rgb8(400, 300), cx)
                .unwrap();
            view.clear(cx);
            assert_eq!(view.crop(), None);
            view.set_image(DynamicImage::new_rgb8(200, 100), cx)
                .unwrap();
            assert_eq!(view.crop(), Some(ImageCrop::new(20.0, 10.0, 160.0, 80.0)));
            view
        });
    }

    #[gpui::test]
    fn range_readback_preserves_crop_and_waits_for_commit(cx: &mut TestAppContext) {
        let cropper = cx.new(|cx| {
            ImageCropper::new(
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
            let mut view = ImageCropper::new(
                "Photo",
                ImageCropperOptions {
                    default_crop: Some(ImageCrop::new(10.0, 10.0, 100.0, 100.0)),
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
            assert_eq!(commits[index].crop, ImageCrop::new(x, y, 100.0, 100.0));
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn disabling_a_drag_or_pan_commits_at_its_last_position(cx: &mut TestAppContext) {
        for mode in [ImageCropperMode::Box, ImageCropperMode::Frame] {
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                let mut view = ImageCropper::new(
                    "Photo",
                    ImageCropperOptions {
                        mode,
                        default_crop: Some(ImageCrop::new(100.0, 100.0, 100.0, 100.0)),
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
            if mode == ImageCropperMode::Box {
                start = geometry::layout(
                    initial,
                    (400, 300),
                    cropper.read_with(cx, |view, _| view.options()),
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
        let mut view = ImageCropper::new("Photo", options, cx);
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
                ImageCrop::new(700.0, -50.0, 400.0, 20.0),
                ImageCrop::new(700.0, 0.0, 100.0, 100.0),
            ),
            (
                ImageCrop::new(0.0, 0.0, 400.0, 200.0),
                ImageCrop::new(0.0, 0.0, 200.0, 200.0),
            ),
            (
                ImageCrop::new(100.0, 100.0, 200.0, 200.0),
                ImageCrop::new(100.0, 100.0, 200.0, 200.0),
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
            (Some(2.0), ImageCrop::new(0.0, 600.0, 337.0, 200.0)),
            (None, ImageCrop::new(1000.0, 0.0, 200.5, 100.0)),
        ] {
            let crop = geometry::limit(
                requested,
                (800, 600),
                ImageCropperOptions {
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
            ImageCropperOptions {
                mode: ImageCropperMode::Frame,
                aspect_ratio: Some(1.0),
                ..Default::default()
            },
        );
        assert_eq!(frame, ImageCrop::new(50.0, 0.0, 300.0, 300.0));
        let selection = geometry::initial(
            (400, 300),
            ImageCropperOptions {
                min_width: 380.0,
                ..Default::default()
            },
        );
        assert_eq!((selection.width, selection.height), (380.0, 285.0));
    }

    #[gpui::test]
    fn focused_handle_arrows_move_only_its_edges_and_respect_ratio(cx: &mut TestAppContext) {
        for (aspect_ratio, handle, key, expected) in [
            (
                None,
                6,
                "shift-right",
                ImageCrop::new(100.0, 100.0, 110.0, 100.0),
            ),
            (
                Some(1.0),
                5,
                "shift-left",
                ImageCrop::new(90.0, 90.0, 110.0, 110.0),
            ),
        ] {
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                loaded_cropper(
                    (400, 300),
                    ImageCropperOptions {
                        aspect_ratio,
                        default_crop: Some(ImageCrop::new(100.0, 100.0, 100.0, 100.0)),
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
            assert_eq!(view.crop(), Some(ImageCrop::new(125.0, 75.0, 150.0, 150.0)));
            assert!(view.set_zoom(8.0, cx));
            assert_eq!(
                view.crop(),
                Some(ImageCrop::new(150.0, 100.0, 100.0, 100.0))
            );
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
                    default_crop: Some(ImageCrop::new(10.0, 20.0, 100.0, 50.0)),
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
                    crop: Some(ImageCrop::new(0.0, 0.0, 100.0, 100.0)),
                    ..Default::default()
                },
                cx,
            )
        });
        cropper.update(cx, |view, cx| {
            let mut options = view.options();
            options.crop.as_mut().unwrap().x = 40.0;
            view.set_options(options, cx);
            assert_eq!(view.crop(), options.crop);
        });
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
        let expected = ImageCrop::new(80.0, 30.0, 240.0, 240.0);
        cropper.update(cx, |view, cx| {
            view.set_options(
                ImageCropperOptions {
                    aspect_ratio: Some(1.0),
                    ..view.options()
                },
                cx,
            );
            assert_eq!(view.crop(), Some(expected));
        });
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
        for mode in [ImageCropperMode::Box, ImageCropperMode::Frame] {
            let (cropper, cx) = cx.add_window_view(|_, cx| {
                let mut view = ImageCropper::new(
                    "Photo",
                    ImageCropperOptions {
                        mode,
                        default_crop: Some(ImageCrop::new(100.0, 100.0, 100.0, 100.0)),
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
            let drag_changes = Rc::new(RefCell::new(Vec::new()));
            let (_change, _commit, _drag_change) = cx.update(|_, cx| {
                let changes = changes.clone();
                let commits = commits.clone();
                let drag_changes = drag_changes.clone();
                (
                    cx.subscribe(&cropper, move |_, event: &CropChanged, _| {
                        changes.borrow_mut().push(*event)
                    }),
                    cx.subscribe(&cropper, move |_, _: &CropCommitted, _| {
                        commits.set(commits.get() + 1)
                    }),
                    cx.subscribe(&cropper, move |_, event: &CropDragChanged, _| {
                        drag_changes.borrow_mut().push(event.clone());
                    }),
                )
            });
            let viewport = cx.debug_bounds("image-cropper-viewport").unwrap();
            let initial = cropper.read_with(cx, |view, _| view.crop().unwrap());
            let start = geometry::layout(
                initial,
                (400, 300),
                cropper.read_with(cx, |view, _| view.options()),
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
                let restored = events.last().unwrap();
                assert_eq!(restored.change, *changes.borrow().last().unwrap());
                assert_eq!(restored.event.position, last_move);
                assert_eq!(restored.event.pressed_button, Some(MouseButton::Left));
                assert_eq!(restored.event.modifiers, last_modifiers);
                assert_eq!(commits.get(), 0);
                cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
            }
        }
    }
}
