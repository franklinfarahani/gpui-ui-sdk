//! Upstream `components/avatar/avatar.ts`. Compose `Avatar::new()` with
//! `AvatarImage::new(resource)` and `AvatarFallback::new().child("AL")`.
//! The GPUI asset loader supplies completion in place of browser load events.
//! Unloaded images remain registered without drawing or taking layout space.
use crate::{
    kernel::{
        Cause, ChangeDetails, ChangeReason, EventDetails, PartContext, Primitive, PrimitiveContext,
        PrimitiveInstance, PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, dispatch,
    },
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, Empty, ImageAssetLoader, IntoElement, RenderImage, Resource, SharedString,
    Task, Window, img,
};
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
/// Status of the current image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarLoadingStatus {
    /// No image is mounted.
    #[default]
    #[doc(alias = "idle")]
    Idle,
    /// The initial image is pending.
    #[doc(alias = "loading")]
    Loading,
    /// An image is available.
    #[doc(alias = "loaded")]
    Loaded,
    /// Loading failed.
    #[doc(alias = "error")]
    Error,
}
/// Origin of a status transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarLoadingStatusChangeReason {
    /// Image became available.
    #[doc(alias = "image-load")]
    ImageLoad,
    /// Image failed or lacked a source.
    #[doc(alias = "image-error")]
    ImageError,
    /// Started loading or removed the image.
    #[doc(alias = "src-change")]
    SrcChange,
}
/// State shared by all avatar parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvatarState {
    /// Status of the image.
    #[doc(alias = "loadingStatus")]
    pub loading_status: AvatarLoadingStatus,
}
/// State of the image.
pub type AvatarImageState = AvatarState;
/// State of the fallback.
pub type AvatarFallbackState = AvatarState;
/// Fallback timing.
#[derive(Clone, Copy, Debug, Default)]
pub struct AvatarFallbackProps {
    /// The initial time from root mount until fallback content may appear.
    pub delay: Duration,
}
type Listener =
    Rc<dyn Fn(AvatarLoadingStatus, &mut ChangeDetails<AvatarLoadingStatusChangeReason>)>;
/// Root settings.
#[derive(Clone, Default)]
pub struct AvatarOptions {
    /// Cancellable status change.
    #[doc(alias = "onLoadingStatusChange")]
    pub on_loading_status_change: Option<Listener>,
    /// Enable diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for AvatarOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AvatarOptions")
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}
/// State retained between frames.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct AvatarStore {
    state: AvatarState,
    elapsed: bool,
}
/// Core avatar definition.
#[derive(Debug)]
pub struct AvatarPrimitive {
    context: PrimitiveContext<Self>,
    image: RefCell<Option<Arc<RenderImage>>>,
    observed: RefCell<Option<(Option<Resource>, AvatarLoadingStatus)>>,
    timer: OnceCell<Option<Task<()>>>,
}
impl AvatarPrimitive {
    /// The primitive's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default().with("onLoadingStatusChange", PropKind::Callback)
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(AvatarImagePart::slot())
            .slot(AvatarFallbackPart::slot())
    }
}
impl Primitive for AvatarPrimitive {
    const NAME: &'static str = "avatar";
    type Options = AvatarOptions;
    type State = AvatarStore;
    type Key = ();
    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn state(_: &AvatarOptions) -> AvatarStore {
        Default::default()
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        Self {
            context: c.clone(),
            image: Default::default(),
            observed: Default::default(),
            timer: Default::default(),
        }
    }
}
impl AvatarPrimitive {
    fn report(&self, status: AvatarLoadingStatus, cx: &mut App) -> bool {
        use AvatarLoadingStatus::*;
        use AvatarLoadingStatusChangeReason::*;
        let current = self.context.store().get().state.loading_status;
        if current == status {
            return true;
        }
        if current == Loaded && status == Loading {
            return false;
        }
        let (reason, source) = match status {
            Loaded => (ImageLoad, ChangeReason::ImageLoad),
            Error => (ImageError, ChangeReason::ImageError),
            _ => (SrcChange, ChangeReason::SrcChange),
        };
        let details = EventDetails {
            reason,
            event: None,
            source: source.source(None, Cause::current()),
        };
        if dispatch(&status, details, |s, d| {
            if let Some(cb) = &self.context.options().on_loading_status_change {
                cb(*s, d)
            }
        }) {
            return false;
        }
        self.context
            .store()
            .update(vec![()], false, |s| s.state.loading_status = status);
        self.context.notify(cx);
        true
    }
}
impl PartSpec for AvatarPrimitive {
    type Primitive = Self;
    type Props = ();
    type State = AvatarState;
    fn slot() -> SlotDefinition<Self, (), AvatarState> {
        SlotDefinition::<Self, (), _>::new("root", |s, _| s.state)
    }
}
impl RootPart for AvatarPrimitive {
    fn rendered(instance: &Rc<PrimitiveInstance<Self>>, _: &Scope, _: &mut Window, cx: &mut App) {
        if instance.timer.get().is_some() && instance.observed.borrow().is_none() {
            return;
        }
        let weak = Rc::downgrade(instance);
        cx.defer(move |cx| {
            let Some(instance) = weak.upgrade().filter(|i| !i.is_destroyed()) else {
                return;
            };
            // The fallback has supplied its initial props by the end of the frame.
            let parts = instance.context().parts();
            instance.timer.get_or_init(|| {
                let delay = parts
                    .get("fallback", "")
                    .and_then(|part| part.props::<AvatarFallbackProps>())
                    .map_or(Duration::ZERO, |props| props.delay);
                (!delay.is_zero()).then(|| {
                    let weak = weak.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(delay).await;
                        cx.update(|cx| {
                            if let Some(instance) = weak.upgrade().filter(|i| !i.is_destroyed()) {
                                instance
                                    .store()
                                    .update(vec![()], false, |s| s.elapsed = true);
                                instance.context().notify(cx);
                            }
                        });
                    })
                })
            });
            if parts.get("image", "").is_none() && instance.observed.take().is_some() {
                instance.image.take();
                instance.report(AvatarLoadingStatus::Idle, cx);
            }
        });
    }
}
/// The avatar root.
pub type Avatar = Root<AvatarPrimitive>;
impl Avatar {
    /// Creates the avatar.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
    /// Enables diagnostics for this root.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }

    /// Observe or cancel status changes.
    #[must_use]
    #[doc(alias = "onLoadingStatusChange")]
    pub fn on_loading_status_change(
        self,
        f: impl Fn(AvatarLoadingStatus, &mut ChangeDetails<AvatarLoadingStatusChangeReason>) + 'static,
    ) -> Self {
        self.set(|o| o.on_loading_status_change = Some(Rc::new(f)))
    }
}
/// Image part definition.
#[derive(Debug)]
pub struct AvatarImagePart;
impl PartSpec for AvatarImagePart {
    type Primitive = AvatarPrimitive;
    type Props = Option<Resource>;
    type State = AvatarImageState;
    fn slot() -> SlotDefinition<AvatarPrimitive, Self::Props, AvatarImageState> {
        SlotDefinition::<AvatarPrimitive, _, _>::new("image", |s, _| s.state)
    }
    fn bind(
        p: &PartContext<AvatarPrimitive, Self::Props>,
        _: SharedString,
        w: &mut Window,
        cx: &mut App,
    ) {
        let api = &p.instance;
        let source = p.props.as_ref();
        let asset = source
            .as_ref()
            .map(|src| w.use_asset::<ImageAssetLoader>(src, cx));
        let (status, image) = match asset {
            Some(Some(Ok(image))) => (AvatarLoadingStatus::Loaded, Some(image)),
            Some(None) => (AvatarLoadingStatus::Loading, None),
            _ => (AvatarLoadingStatus::Error, None),
        };
        let observation = (source.clone(), status);
        if api.observed.borrow().as_ref() == Some(&observation) {
            return;
        }
        api.observed.replace(Some(observation));
        if api.report(status, cx) && status != AvatarLoadingStatus::Loading {
            api.image.replace(image);
        }
    }
    fn children(
        p: &PartContext<AvatarPrimitive, Self::Props>,
        _: &AvatarState,
    ) -> Option<AnyElement> {
        p.instance
            .image
            .borrow()
            .clone()
            .map(|image| img(image).into_any_element())
    }
    fn place(m: Mount<Self>, w: &mut Window, c: &mut App) -> AnyElement {
        if m.context().instance.get().state.loading_status == AvatarLoadingStatus::Loaded {
            m.build(w, c)
        } else {
            Empty.into_any_element()
        }
    }
}
/// Image backed by a GPUI resource.
pub type AvatarImage = PartElement<AvatarImagePart>;
impl AvatarImage {
    /// Loads a path, URI or embedded asset.
    #[must_use]
    pub fn new(source: impl Into<Resource>) -> Self {
        Self::with_props(Some(source.into()))
    }
}
/// Fallback part definition.
#[derive(Debug)]
pub struct AvatarFallbackPart;
impl PartSpec for AvatarFallbackPart {
    type Primitive = AvatarPrimitive;
    type Props = AvatarFallbackProps;
    type State = AvatarFallbackState;
    fn slot() -> SlotDefinition<AvatarPrimitive, Self::Props, AvatarState> {
        SlotDefinition::<AvatarPrimitive, AvatarFallbackProps, _>::new("fallback", |s, _| s.state)
            .props(PropSchema::default().with("delay", PropKind::Number))
            .present(|s, p| {
                s.state.loading_status != AvatarLoadingStatus::Loaded
                    && (p.props.delay.is_zero() || s.elapsed)
            })
    }
}
/// Content shown until the image loads.
pub type AvatarFallback = PartElement<AvatarFallbackPart>;
impl AvatarFallback {
    /// Shows fallback content immediately.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Wait before showing the fallback.
    #[must_use]
    pub fn delay(self, delay: Duration) -> Self {
        self.map_props(|p| p.delay = delay)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "avatar")))]
mod tests {
    use super::*;
    use crate::kernel::ChangeSource;
    use AvatarLoadingStatus::{Error, Idle, Loaded, Loading};
    use AvatarLoadingStatusChangeReason::{ImageError, ImageLoad, SrcChange};
    use gpui::{Context, Render, TestAppContext, prelude::*};
    #[derive(Default)]
    struct Profile {
        src: Option<Resource>,
        mount_empty_image: bool,
        delay: Duration,
        events: Rc<RefCell<Vec<AvatarLoadingStatus>>>,
    }
    impl Render for Profile {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.events.clone();
            Avatar::new()
                .on_loading_status_change(move |status, details| {
                    assert_eq!(
                        details.interaction.reason,
                        match status {
                            Loaded => ImageLoad,
                            Error => ImageError,
                            Loading | Idle => SrcChange,
                        }
                    );
                    assert_eq!(details.interaction.source, ChangeSource::Programmatic);
                    assert_eq!(details.interaction.event, None);
                    events.borrow_mut().push(status);
                })
                .when_some(self.src.clone(), |a, src| a.child(AvatarImage::new(src)))
                .when(self.mount_empty_image, |a| {
                    a.child(AvatarImage::with_props(None))
                })
                .child(AvatarFallback::new().delay(self.delay).child("AL"))
        }
    }
    #[gpui::test]
    fn avatar_delayed_fallback_starts_when_mounted(cx: &mut TestAppContext) {
        let clock = cx.executor().clone();
        let (view, cx) = cx.add_window_view(|_, _| Profile {
            delay: Duration::from_millis(600),
            ..Profile::default()
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(300));
        view.update(cx, |profile, cx| {
            profile.delay = Duration::from_millis(1_200);
            cx.notify();
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(299));
        assert!(cx.debug_bounds("avatar-fallback").is_none());
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-fallback").is_some());
    }

    #[gpui::test]
    fn avatar_uses_live_delay_for_presence_without_starting_a_new_timer(cx: &mut TestAppContext) {
        let clock = cx.executor().clone();
        let (view, cx) = cx.add_window_view(|_, _| Profile::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-fallback").is_some());
        view.update(cx, |profile, cx| {
            profile.delay = Duration::from_millis(600);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-fallback").is_none());
        clock.advance_clock(Duration::from_millis(601));
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-fallback").is_none());
        view.update(cx, |profile, cx| {
            profile.delay = Duration::ZERO;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-fallback").is_some());
    }

    #[gpui::test]
    fn avatar_distinguishes_an_absent_image_from_an_image_without_a_source(
        cx: &mut TestAppContext,
    ) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| Profile {
            events: events.clone(),
            ..Profile::default()
        });
        cx.run_until_parked();
        assert!(events.borrow().is_empty());
        assert!(cx.debug_bounds("avatar-fallback").is_some());
        assert!(cx.debug_bounds("avatar-image").is_none());
        view.update(cx, |profile, cx| {
            profile.mount_empty_image = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(*events.borrow(), [Error]);
        assert!(cx.debug_bounds("avatar-fallback").is_some());
        assert!(cx.debug_bounds("avatar-image").is_none());
        view.update(cx, |profile, cx| {
            profile.mount_empty_image = false;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(*events.borrow(), [Error, Idle]);
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn avatar_ignores_a_replaced_load_and_reuses_the_cached_result(cx: &mut TestAppContext) {
        use futures_channel::oneshot;
        use gpui::http_client::{AsyncBody, FakeHttpClient, Response};
        use std::sync::Mutex;

        let (finish, pending) = oneshot::channel::<()>();
        let pending = Mutex::new(Some(pending));
        let (finish_removed, removed) = oneshot::channel::<()>();
        let removed = Mutex::new(Some(removed));
        let image = include_bytes!("../examples/demos/image_cropper/photo.png");
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(move |request| {
                let pending = match request.uri().path() {
                    "/pending.png" => pending.lock().unwrap().take(),
                    "/removed.png" => removed.lock().unwrap().take(),
                    _ => None,
                };
                async move {
                    if let Some(pending) = pending {
                        let _ = pending.await;
                        Ok(Response::builder().status(404).body(AsyncBody::default())?)
                    } else {
                        Ok(Response::new(AsyncBody::from(image.to_vec())))
                    }
                }
            }));
        });
        let replacement = Resource::Uri("https://example.com/avatar.png".into());
        let events = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| Profile {
            src: Some(Resource::Uri("https://example.com/pending.png".into())),
            events: events.clone(),
            ..Profile::default()
        });
        cx.run_until_parked();
        assert_eq!(*events.borrow(), [AvatarLoadingStatus::Loading]);
        view.update(cx, |profile, cx| {
            profile.src = Some(replacement.clone());
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(events.borrow().last(), Some(&Loaded));
        let _ = finish.send(());
        cx.run_until_parked();
        assert!(!events.borrow().contains(&Error));

        let live_events = Rc::new(RefCell::new(Vec::new()));
        view.update(cx, |profile, cx| {
            profile.src = Some(Resource::Uri("https://example.com/removed.png".into()));
            profile.events = live_events.clone();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(*events.borrow(), [Loading, Loaded]);
        assert!(live_events.borrow().is_empty());
        assert!(cx.debug_bounds("avatar-image").is_some());
        assert!(cx.debug_bounds("avatar-fallback").is_none());

        view.update(cx, |profile, cx| {
            profile.src = None;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(*live_events.borrow(), [Idle]);
        assert!(cx.debug_bounds("avatar-image").is_none());
        assert!(cx.debug_bounds("avatar-fallback").is_some());
        let _ = finish_removed.send(());
        cx.run_until_parked();
        assert_eq!(*live_events.borrow(), [Idle]);
        view.update(cx, |profile, cx| {
            profile.src = Some(replacement);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(*live_events.borrow(), [Idle, Loaded]);
        assert!(cx.debug_bounds("avatar-image").is_some());
        assert!(cx.debug_bounds("avatar-fallback").is_none());
    }
    #[gpui::test]
    fn avatar_reads_asset_completion_and_preserves_image_during_source_change(
        cx: &mut TestAppContext,
    ) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("gpui-avatar-{}-{stamp}.png", std::process::id()));
        let pixel = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 80,
            224, 240, 31, 0, 6, 148, 2, 160, 93, 149, 114, 192, 0, 0, 0, 0, 73, 69, 78, 68, 174,
            66, 96, 130,
        ];
        std::fs::write(&path, pixel).unwrap();

        let events = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| Profile {
            src: Some(path.clone().into()),
            events: events.clone(),
            ..Profile::default()
        });
        cx.run_until_parked();
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        std::fs::remove_file(path).unwrap();
        assert_eq!(events.borrow().last(), Some(&Loaded));
        assert!(cx.debug_bounds("avatar-fallback").is_none());
        view.update(cx, |p, cx| {
            p.src = Some(Resource::Embedded("missing-replacement.png".into()));
            cx.notify()
        });
        cx.run_until_parked();
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        assert!(events.borrow().ends_with(&[Loaded, Error]), "{events:?}");
        assert!(cx.debug_bounds("avatar-fallback").is_some());
        view.update(cx, |p, cx| {
            p.src = None;
            cx.notify()
        });
        cx.run_until_parked();
        assert_eq!(events.borrow().last(), Some(&Idle));
    }
}
