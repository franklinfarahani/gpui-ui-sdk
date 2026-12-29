use super::*;
use crate::kernel::{ChangeDetails, ChangeOptions, CommitDetails};
use gpui::{EntityId, WeakEntity};
use std::{cell::RefCell, fmt};

/// Cause and input event overrides for an imperative cropper operation.
#[derive(Clone, Debug, Default)]
pub struct ImageCropperChangeOptions {
    /// Overrides the operation's default reason.
    pub reason: Option<Reason>,
    /// Native input that caused the operation.
    pub event: Option<InputEvent>,
}

impl From<ChangeOptions<Reason, InputEvent>> for ImageCropperChangeOptions {
    fn from(options: ChangeOptions<Reason, InputEvent>) -> Self {
        Self {
            reason: options.reason,
            event: options.event,
        }
    }
}

/// Details of a cancellable crop proposal.
pub type ImageCropperCropChangeDetails = ChangeDetails<Reason, InputEvent>;
/// Details of a completed crop edit.
pub type ImageCropperCropCommitDetails = CommitDetails<Reason, InputEvent>;
/// Callback that can cancel a crop proposal.
pub type ImageCropperChange = Rc<dyn Fn(ImageCrop, &mut ImageCropperCropChangeDetails)>;
/// Callback for a completed crop edit.
pub type ImageCropperCommit = Rc<dyn Fn(ImageCrop, &ImageCropperCropCommitDetails)>;

/// An attachable external cropper control.
#[derive(Clone, Debug, Default)]
pub struct ImageCropperController(Rc<RefCell<Option<WeakEntity<ImageCropper>>>>);

impl PartialEq for ImageCropperController {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Creates an external control. Pass it to the root as `controller`.
#[must_use]
#[doc(alias = "createImageCropperController")]
pub fn create_image_cropper_controller() -> ImageCropperController {
    ImageCropperController::default()
}

/// The imperative API of one cropper.
#[derive(Clone, Debug)]
pub struct ImageCropperApi(WeakEntity<ImageCropper>);

macro_rules! operations {
    () => {
        /// Reads the crop after rotation and flips.
        #[must_use]
        #[doc(alias = "getCrop")]
        pub fn get_crop(&self, cx: &App) -> Option<ImageCrop> {
            self.owner()?.upgrade()?.read(cx).crop()
        }

        /// Reads the magnification relative to the largest crop at its ratio.
        #[must_use]
        #[doc(alias = "getZoom")]
        pub fn get_zoom(&self, cx: &App) -> f64 {
            self.owner()
                .and_then(|owner| owner.upgrade())
                .map_or(1.0, |owner| owner.read(cx).zoom())
        }

        /// Requests a crop, limited by source bounds and crop constraints.
        #[doc(alias = "setCrop")]
        pub fn set_crop(
            &self,
            crop: ImageCrop,
            options: ImageCropperChangeOptions,
            cx: &mut App,
        ) -> bool {
            self.write(options, cx, |owner, reason, cx| {
                owner.set_crop_with(crop, reason, cx)
            })
        }

        /// Zooms around the center of the selection.
        #[doc(alias = "setZoom")]
        pub fn set_zoom(
            &self,
            zoom: f64,
            options: ImageCropperChangeOptions,
            cx: &mut App,
        ) -> bool {
            self.write(options, cx, |owner, reason, cx| {
                owner.zoom_step(zoom, reason, cx)
            })
        }

        /// Rotates by one quarter turn.
        pub fn rotate(
            &self,
            clockwise: bool,
            options: ImageCropperChangeOptions,
            cx: &mut App,
        ) -> bool {
            self.write(options, cx, |owner, reason, cx| {
                owner.rotate_step(clockwise, reason, cx)
            })
        }

        /// Mirrors the source and the crop along the given axis.
        pub fn flip(
            &self,
            direction: ImageCropperFlipDirection,
            options: ImageCropperChangeOptions,
            cx: &mut App,
        ) -> bool {
            self.write(options, cx, |owner, reason, cx| {
                owner.flip_with(direction, reason, cx)
            })
        }

        /// Moves native focus to the crop selection.
        pub fn focus(&self, window: &mut Window, cx: &mut App) {
            if let Some(owner) = self.owner().and_then(|owner| owner.upgrade()) {
                owner.update(cx, |owner, cx| owner.focus(window, cx));
            }
        }

        fn write(
            &self,
            options: ImageCropperChangeOptions,
            cx: &mut App,
            edit: impl FnOnce(&mut ImageCropper, Reason, &mut Context<ImageCropper>) -> bool,
        ) -> bool {
            self.owner()
                .and_then(|owner| {
                    owner
                        .update(cx, |owner, cx| {
                            owner.with_event(options.event, |owner| {
                                edit(owner, options.reason.unwrap_or(Reason::Imperative), cx)
                            })
                        })
                        .ok()
                })
                .unwrap_or(false)
        }
    };
}

impl ImageCropperController {
    fn owner(&self) -> Option<WeakEntity<ImageCropper>> {
        self.0.borrow().clone()
    }

    operations!();

    pub(super) fn detach(&self, id: EntityId) {
        let mut attachment = self.0.borrow_mut();
        if attachment
            .as_ref()
            .is_some_and(|owner| owner.entity_id() == id)
        {
            *attachment = None;
        }
    }
}

impl ImageCropperApi {
    fn owner(&self) -> Option<WeakEntity<ImageCropper>> {
        Some(self.0.clone())
    }

    operations!();
}

impl fmt::Debug for ImageCropperOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageCropperOptions")
            .field("src", &self.src)
            .field("mode", &self.mode)
            .field("shape", &self.shape)
            .field("disabled", &self.disabled)
            .field("crop", &self.crop)
            .finish_non_exhaustive()
    }
}

impl ImageCropper {
    /// Returns an imperative handle to this cropper.
    #[must_use]
    pub fn api(entity: &gpui::Entity<Self>) -> ImageCropperApi {
        ImageCropperApi(entity.downgrade())
    }

    pub(super) fn attach_controller(&self, cx: &Context<Self>) {
        if let Some(controller) = &self.options.controller {
            *controller.0.borrow_mut() = Some(cx.entity().downgrade());
        }
    }

    pub(super) fn load_configured_source(&mut self, cx: &mut Context<Self>) {
        self.clear(cx);
        let Some(path) = self.options.src.clone() else {
            return;
        };
        let decode = match super::configured_image_url(&path) {
            Some(url) => image::load_image_url(url.to_owned(), cx),
            None => cx
                .background_executor()
                .spawn(async move { ImageSource::Path(&path).load() }),
        };
        self.finish_source_load(decode, cx);
    }

    pub(super) fn finish_source_load(
        &mut self,
        decode: Task<Result<DynamicImage, ImageError>>,
        cx: &mut Context<Self>,
    ) {
        self.loading = Some(cx.spawn(async move |owner, cx| {
            let result = decode.await;
            let _ = owner.update(cx, |owner, cx| {
                owner.loading.take();
                match result {
                    Ok(image) => {
                        let source = CropFor::Configured(owner.options.src.clone());
                        let _ = owner.loaded(image, source, cx);
                    }
                    Err(_) => {
                        owner.load_error = true;
                        cx.notify();
                    }
                }
            });
        }));
    }

    pub(super) fn with_event<R>(
        &mut self,
        event: Option<InputEvent>,
        edit: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let previous = std::mem::replace(&mut self.event, event);
        let result = edit(self);
        self.event = previous;
        result
    }

    fn interaction(&self, reason: Reason) -> EventDetails<Reason, InputEvent> {
        let event = self.event.clone();
        let cause = crate::kernel::Cause::current();
        let source = if cause.source == Some(ChangeSource::Agent) {
            cause.acting_for.unwrap_or(ChangeSource::Agent)
        } else if matches!(reason, Reason::Imperative | Reason::ImageLoad) {
            ChangeSource::Programmatic
        } else {
            event
                .as_ref()
                .map(InputEvent::source)
                .or(cause.source)
                .unwrap_or(ChangeSource::Programmatic)
        };
        EventDetails {
            reason,
            event,
            source,
        }
    }

    pub(super) fn proposed(&self, crop: ImageCrop, reason: Reason) -> bool {
        if self.options.debug {
            eprintln!("image-cropper: {reason:?} {crop:?}");
        }
        self.options.on_crop_change.as_ref().is_some_and(|change| {
            dispatch(&crop, self.interaction(reason), |crop, details| {
                change(*crop, details)
            })
        })
    }

    pub(super) fn committed(&self, crop: ImageCrop, reason: Reason) {
        if let Some(commit) = &self.options.on_crop_commit {
            let details = self.interaction(reason);
            with_source(details.source, || commit(crop, &details));
        }
    }
}
