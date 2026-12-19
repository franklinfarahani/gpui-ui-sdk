use gpui::{
    Context, EventEmitter, ImageAssetLoader, RenderImage, Resource, Role, SharedString, Task,
    Window, div, img, prelude::*, px, rgb,
};
use std::{sync::Arc, time::Duration};

/// The avatar image's load status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarStatus {
    /// There is no source.
    Idle,
    /// The first image is still loading.
    Loading,
    /// An image is displayed.
    Loaded,
    /// The source could not be loaded.
    Error,
}

/// Notification that the avatar entered a new load status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarStatusChanged(pub AvatarStatus);

/// An image with delayed fallback content and observable loading status.
#[derive(Debug)]
pub struct Avatar {
    label: SharedString,
    fallback: SharedString,
    source: Option<Resource>,
    image: Option<Arc<RenderImage>>,
    status: AvatarStatus,
    fallback_ready: bool,
    delay: Duration,
    _timer: Option<Task<()>>,
    size: gpui::Pixels,
}

impl Avatar {
    /// Creates an avatar backed by a GPUI path, URI, or embedded image resource.
    pub fn new(
        label: impl Into<SharedString>,
        fallback: impl Into<SharedString>,
        source: Option<Resource>,
        delay: Duration,
        _: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            fallback: fallback.into(),
            source,
            image: None,
            status: AvatarStatus::Idle,
            fallback_ready: delay.is_zero(),
            delay,
            _timer: None,
            size: px(40.),
        }
    }

    /// Sets the width and height of the avatar.
    #[must_use]
    pub fn size(mut self, size: gpui::Pixels) -> Self {
        self.size = size;
        self
    }

    /// Returns the latest image status.
    #[must_use]
    pub fn status(&self) -> AvatarStatus {
        self.status
    }

    /// Reports whether fallback content is currently shown.
    #[must_use]
    pub fn shows_fallback(&self) -> bool {
        self.image.is_none() && self.fallback_ready
    }

    /// Changes the image source while retaining a loaded image until the new source resolves.
    pub fn set_source(&mut self, source: Option<Resource>, cx: &mut Context<Self>) {
        if self.source != source {
            self.source = source;
            cx.notify();
        }
    }

    fn report(&mut self, status: AvatarStatus, cx: &mut Context<Self>) {
        if self.status != status {
            self.status = status;
            cx.emit(AvatarStatusChanged(status));
        }
    }
}

impl EventEmitter<AvatarStatusChanged> for Avatar {}

impl Render for Avatar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if !self.fallback_ready && self._timer.is_none() {
            let delay = self.delay;
            self._timer = Some(cx.spawn(async move |avatar, cx| {
                cx.background_executor().timer(delay).await;
                let _ = avatar.update(cx, |avatar, cx| {
                    avatar.fallback_ready = true;
                    cx.notify();
                });
            }));
        }

        if let Some(source) = &self.source {
            match window.use_asset::<ImageAssetLoader>(source, cx) {
                Some(Ok(image)) => {
                    self.image = Some(image);
                    self.report(AvatarStatus::Loaded, cx);
                }
                Some(Err(_)) => {
                    self.image = None;
                    self.report(AvatarStatus::Error, cx);
                }
                None if self.image.is_none() => self.report(AvatarStatus::Loading, cx),
                None => {}
            }
        } else {
            self.image = None;
            self.report(AvatarStatus::Idle, cx);
        }

        div()
            .id("avatar")
            .role(Role::Image)
            .aria_label(self.label.clone())
            .size(self.size)
            .rounded_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette.track))
            .when_some(self.image.clone(), |element, image| {
                element.child(img(image).size_full().object_fit(gpui::ObjectFit::Cover))
            })
            .when(self.shows_fallback(), |element| {
                element.child(self.fallback.clone())
            })
    }
}
