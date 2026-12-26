//! Upstream `components/carousel/carousel.ts`.
//!
//! ```
//! # use gpui_ui_sdk::carousel::{Carousel, CarouselOptions};
//! let carousel = Carousel::new(CarouselOptions::default());
//! ```
//!
//! The app supplies slide layout and styles. GPUI measures the parts and
//! supplies a native scroll handle and pointer binding in place of CSS scroll
//! snapping and DOM pointer capture.

use crate::drag_and_drop::DragBinding;
use crate::kernel::{
    Attrs, ChangeDetails, Controller, Focusable, InputEvent, Primitive, PrimitiveContext, PropKind,
    PropSchema, SlotDefinition, SlotFactory, StatePatch, Subscription, create_controller,
};
use crate::parts::{PartElement, PartSpec, Root, RootPart};
use gpui::{App, Role, SharedString, Window};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

mod looping;
mod parts;
use looping::{LoopView, Slide, Track};
pub use parts::*;

/// Alignment of a page in the viewport.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CarouselAlign {
    /// The start edge.
    #[default]
    #[doc(alias = "start")]
    Start,
    /// Centered.
    #[doc(alias = "center")]
    Center,
    /// The trailing edge.
    #[doc(alias = "end")]
    End,
}

/// Axis along which the items travel.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CarouselOrientation {
    /// Items travel along the horizontal axis.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Items travel along the vertical axis.
    #[doc(alias = "vertical")]
    Vertical,
}

/// A fixed number of items per page, or as many as fit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CarouselSlidesPerPage {
    /// A fixed count, with zero treated as one.
    Fixed(usize),
    /// Fit as many measured slides as the viewport shows.
    Auto,
}

impl Default for CarouselSlidesPerPage {
    fn default() -> Self {
        Self::Fixed(1)
    }
}

/// Why the page state changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CarouselPageChangeReason {
    /// An API or controller request.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
    /// An indicator or item press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Keyboard navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The Next part was pressed.
    #[doc(alias = "next-press")]
    NextPress,
    /// The Previous part was pressed.
    #[doc(alias = "previous-press")]
    PreviousPress,
    /// Native scrolling.
    #[doc(alias = "scroll")]
    Scroll,
    /// A drag or swipe.
    #[doc(alias = "swipe")]
    Swipe,
    /// The page disappeared after layout.
    #[doc(alias = "content-resize")]
    ContentResize,
    /// The interval elapsed.
    #[doc(alias = "timeout")]
    Timeout,
}

/// Overrides carried with a change.
#[derive(Clone, Debug, Default)]
pub struct CarouselPageOptions {
    /// Reason for the change.
    pub reason: Option<CarouselPageChangeReason>,
    /// Event behind the change.
    pub event: Option<InputEvent>,
}

/// Why the playing state changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CarouselPlayingChangeReason {
    /// An API or controller request.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
    /// An indicator or item press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Keyboard navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The Next part was pressed.
    #[doc(alias = "next-press")]
    NextPress,
    /// The Previous part was pressed.
    #[doc(alias = "previous-press")]
    PreviousPress,
    /// Native scrolling.
    #[doc(alias = "scroll")]
    Scroll,
    /// A drag or swipe.
    #[doc(alias = "swipe")]
    Swipe,
    /// Focus entered the carousel.
    #[doc(alias = "focus-in")]
    FocusIn,
    /// The play toggle was pressed.
    #[doc(alias = "toggle-press")]
    TogglePress,
}

/// Overrides carried with a change.
#[derive(Clone, Debug, Default)]
pub struct CarouselPlayingOptions {
    /// Reason for the change.
    pub reason: Option<CarouselPlayingChangeReason>,
    /// Event behind the change.
    pub event: Option<InputEvent>,
}

type PageChange = Rc<dyn Fn(usize, &mut ChangeDetails<CarouselPageChangeReason, InputEvent>)>;
type PlayingChange = Rc<dyn Fn(bool, &mut ChangeDetails<CarouselPlayingChangeReason, InputEvent>)>;

/// Carousel root options.
#[derive(Clone)]
pub struct CarouselOptions {
    /// Controlled one-based page.
    pub page: Option<usize>,
    /// Initial uncontrolled page.
    #[doc(alias = "defaultPage")]
    pub default_page: usize,
    /// Controlled rotation.
    pub playing: Option<bool>,
    /// Initial uncontrolled rotation.
    #[doc(alias = "defaultPlaying")]
    pub default_playing: bool,
    /// Requests a page.
    #[doc(alias = "onPageChange")]
    pub on_page_change: Option<PageChange>,
    /// Reports the selected page when scrolling comes to rest.
    #[doc(alias = "onPageChangeComplete")]
    pub on_page_change_complete: Option<Rc<dyn Fn(usize)>>,
    /// Requests a rotation change.
    #[doc(alias = "onPlayingChange")]
    pub on_playing_change: Option<PlayingChange>,
    /// Time between rotations.
    pub interval: Duration,
    /// Slide axis.
    pub orientation: CarouselOrientation,
    /// Reads horizontal pages from right to left and mirrors the arrow keys.
    /// Lay out the items in right-to-left order inside the content.
    pub rtl: bool,
    /// Page alignment.
    pub align: CarouselAlign,
    /// How many items a page holds.
    #[doc(alias = "slidesPerPage")]
    pub slides_per_page: CarouselSlidesPerPage,
    /// Whether navigation wraps.
    pub r#loop: bool,
    /// Allows a fast swipe to pass multiple pages.
    #[doc(alias = "skipSnaps")]
    pub skip_snaps: bool,
    /// Keeps the final scroll offset after a drag.
    #[doc(alias = "dragFree")]
    pub drag_free: bool,
    /// Allows native scroll input and dragging.
    pub drag: bool,
    /// Treats the slides as regular content.
    pub disabled: bool,
    /// Controls the root from outside.
    pub controller: Option<CarouselController>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl CarouselOptions {
    fn horizontal_rtl(&self) -> bool {
        self.rtl && self.orientation == CarouselOrientation::Horizontal
    }
}

impl Default for CarouselOptions {
    fn default() -> Self {
        Self {
            page: Default::default(),
            default_page: 1,
            playing: Default::default(),
            default_playing: Default::default(),
            on_page_change: Default::default(),
            on_page_change_complete: Default::default(),
            on_playing_change: Default::default(),
            interval: Duration::from_secs(5),
            orientation: Default::default(),
            rtl: false,
            align: Default::default(),
            slides_per_page: Default::default(),
            r#loop: Default::default(),
            skip_snaps: Default::default(),
            drag_free: Default::default(),
            drag: true,
            disabled: Default::default(),
            controller: Default::default(),
            debug: Default::default(),
        }
    }
}

impl std::fmt::Debug for CarouselOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CarouselOptions")
            .field("page", &self.page)
            .field("orientation", &self.orientation)
            .field("rtl", &self.rtl)
            .finish_non_exhaustive()
    }
}

/// State exposed by the root.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselState {
    /// One-based page.
    pub page: usize,
    /// Current page count after measuring.
    #[doc(alias = "pageCount")]
    pub page_count: Option<usize>,
    /// Whether rotation is active.
    pub playing: bool,
    /// Slide axis.
    pub orientation: CarouselOrientation,
    /// Whether the next page is available.
    #[doc(alias = "canNext")]
    pub can_next: bool,
    /// Whether the previous page is available.
    #[doc(alias = "canPrevious")]
    pub can_previous: bool,
}

/// State exposed by the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselViewportState {
    /// Slide axis.
    pub orientation: CarouselOrientation,
    /// Whether a pointer is dragging the slides.
    pub dragging: bool,
}

/// State exposed by the content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselContentState {
    /// Slide axis.
    pub orientation: CarouselOrientation,
}

/// State exposed by the indicator group.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselIndicatorGroupState {
    /// One-based page.
    pub page: usize,
    /// Current page count after measuring.
    #[doc(alias = "pageCount")]
    pub page_count: Option<usize>,
}

/// State exposed by an indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselIndicatorState {
    /// One-based page.
    pub page: usize,
    /// Whether this indicator represents the active page.
    pub selected: bool,
}

/// State exposed by an item.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselItemState {
    /// Zero-based index, or -1 before measuring.
    pub index: isize,
    /// Whether the item belongs to the selected page.
    pub active: bool,
    /// Whether at least half the item is visible.
    #[doc(alias = "inView")]
    pub in_view: bool,
}

/// State exposed by the play toggle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselPlayToggleState {
    /// Whether rotation is active.
    pub playing: bool,
    /// Whether rotation is temporarily paused.
    pub paused: bool,
}

/// State exposed by each step control.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselStepState {
    /// Whether a press would have no effect.
    pub disabled: bool,
}

/// State exposed by Previous.
pub type CarouselPreviousState = CarouselStepState;
/// State exposed by Next.
pub type CarouselNextState = CarouselStepState;

/// Props shared by controls.
#[derive(Clone, Debug, Default)]
pub struct CarouselControlProps {
    /// Connects this control to an external carousel.
    pub controller: Option<CarouselController>,
}

/// Props of an indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarouselIndicatorProps {
    /// Explicit page, or infer from traversal order.
    pub page: Option<usize>,
}

/// The carousel's underlying primitive.
#[derive(Debug)]
pub struct CarouselPrimitive;

impl CarouselPrimitive {
    /// The option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        CarouselApi::options()
    }

    /// The carousel's slot definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<CarouselApi> {
        CarouselApi::slots()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Measurement {
    items: Vec<(SharedString, f32, f32)>,
    pages: Vec<Page>,
    track: Option<(Track, LoopView)>,
    extent: f32,
}

#[derive(Clone, Copy, Debug)]
struct Transition {
    start: Instant,
    target: f32,
    page: usize,
    spring: crate::motion::Spring,
}

#[derive(Debug, Default)]
struct RotationClock {
    next: u64,
    deadline: Option<Instant>,
    remaining: Option<Duration>,
}

impl RotationClock {
    fn wait(&mut self, now: Instant) {
        if let Some(deadline) = self.deadline.take() {
            self.remaining = Some(deadline.saturating_duration_since(now));
            self.next = self.next.wrapping_add(1);
        }
    }

    fn begin(&mut self, now: Instant, interval: Duration) -> Option<(u64, Duration)> {
        if self.deadline.is_some() {
            return None;
        }
        let delay = self.remaining.take().unwrap_or(interval);
        self.deadline = Some(now + delay);
        self.next = self.next.wrapping_add(1);
        Some((self.next, delay))
    }

    fn expire(&mut self, token: u64) -> bool {
        token == self.next && self.deadline.take().is_some()
    }

    fn reset(&mut self) {
        self.next = self.next.wrapping_add(1);
        self.deadline = None;
        self.remaining = None;
    }
}

/// Actions and state readers for a carousel.
#[derive(Debug)]
pub struct CarouselApi {
    context: PrimitiveContext<Self>,
    geometry: RefCell<Measurement>,
    pending_measure: Cell<bool>,
    motion: Cell<Option<Transition>>,
    visual_page: Cell<usize>,
    rotation: Cell<usize>,
    offsets: RefCell<std::collections::HashMap<SharedString, f32>>,
    drag: Cell<Option<(f32, usize)>>,
    binding: std::cell::OnceCell<DragBinding>,
    paused: Cell<bool>,
    clock: RefCell<RotationClock>,
    first_mount: Cell<bool>,
    wheel_task: RefCell<Option<gpui::Task<()>>>,
}

impl Primitive for CarouselApi {
    const NAME: &'static str = "carousel";
    type Options = CarouselOptions;
    type State = CarouselState;
    type Key = &'static str;
    fn options() -> PropSchema {
        PropSchema::default()
            .with("page", PropKind::Number)
            .with("defaultPage", PropKind::Number)
            .with("playing", PropKind::Boolean)
            .with("defaultPlaying", PropKind::Boolean)
            .with("onPageChange", PropKind::Callback)
            .with("onPageChangeComplete", PropKind::Callback)
            .with("onPlayingChange", PropKind::Callback)
            .with("interval", PropKind::Number)
            .with("orientation", PropKind::String)
            .with("align", PropKind::String)
            .with("slidesPerPage", PropKind::Value)
            .with("loop", PropKind::Boolean)
            .with("skipSnaps", PropKind::Boolean)
            .with("dragFree", PropKind::Boolean)
            .with("drag", PropKind::Boolean)
            .with("disabled", PropKind::Boolean)
            .with("debug", PropKind::Boolean)
            .with("controller", PropKind::Value)
    }
    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options.controller.as_ref().map(|control| control.0.clone())
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(<Self as PartSpec>::slot())
            .slot(ViewportPart::slot())
            .slot(ContentPart::slot())
            .slot(ItemPart::slot())
            .slot(NextPart::slot())
            .slot(PreviousPart::slot())
            .slot(PlayTogglePart::slot())
            .slot(IndicatorPart::slot())
            .slot(IndicatorGroupPart::slot())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("page", o.page.is_some(), o.default_page != 1);
        visit("playing", o.playing.is_some(), o.default_playing);
    }

    fn state(options: &Self::Options) -> Self::State {
        project(
            options,
            CarouselState {
                page: options.default_page.max(1),
                playing: options.default_playing,
                ..Default::default()
            },
        )
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            geometry: RefCell::default(),
            pending_measure: Cell::new(false),
            motion: Cell::new(None),
            visual_page: Cell::new(0),
            rotation: Cell::new(0),
            offsets: RefCell::default(),
            drag: Cell::new(None),
            binding: std::cell::OnceCell::new(),
            paused: Cell::new(false),
            clock: RefCell::default(),
            first_mount: Cell::new(true),
            wheel_task: RefCell::default(),
        }
    }
    fn project(options: &Self::Options, state: &Self::State) -> StatePatch<Self::State, Self::Key> {
        state_patch(project(options, *state))
    }
}

fn project(options: &CarouselOptions, mut state: CarouselState) -> CarouselState {
    state.orientation = options.orientation;
    state.playing = options.playing.unwrap_or(state.playing);
    state.page = options
        .page
        .unwrap_or(state.page)
        .clamp(1, state.page_count.unwrap_or(usize::MAX).max(1));
    state.can_next = !options.disabled
        && state
            .page_count
            .is_none_or(|count| count > 1 && (options.r#loop || state.page < count));
    state.can_previous = !options.disabled
        && state.page_count.map_or(state.page > 1, |count| {
            count > 1 && (options.r#loop || state.page > 1)
        });
    state
}

fn state_patch(state: CarouselState) -> StatePatch<CarouselState, &'static str> {
    let mut patch: StatePatch<CarouselState, &'static str> = StatePatch::default();
    patch.set("page", |s| &mut s.page, state.page);
    patch.set("page_count", |s| &mut s.page_count, state.page_count);
    patch.set("playing", |s| &mut s.playing, state.playing);
    patch.set("orientation", |s| &mut s.orientation, state.orientation);
    patch.set("can_next", |s| &mut s.can_next, state.can_next);
    patch.set("can_previous", |s| &mut s.can_previous, state.can_previous);
    patch
}

type ChangeListener<T, R> = dyn Fn(T, &mut ChangeDetails<R, InputEvent>);

fn canceled<T: Copy, R>(
    value: T,
    reason: R,
    event: Option<InputEvent>,
    callback: Option<&ChangeListener<T, R>>,
) -> bool {
    use crate::kernel::{ChangeSource, EventDetails, dispatch};
    let source = event
        .as_ref()
        .map_or(ChangeSource::Programmatic, InputEvent::source);
    dispatch(
        &value,
        EventDetails {
            reason,
            event,
            source,
        },
        |_, details| {
            if let Some(call) = callback {
                call(value, details);
            }
        },
    )
}

impl CarouselApi {
    /// The current one-based page.
    #[must_use]
    #[doc(alias = "getPage")]
    pub fn get_page(&self) -> usize {
        self.context.store().get().page
    }

    /// The measured number of pages.
    #[must_use]
    #[doc(alias = "getPageCount")]
    pub fn get_page_count(&self) -> Option<usize> {
        self.context.store().get().page_count
    }

    /// The current progress through the page offsets.
    #[must_use]
    #[doc(alias = "getProgress")]
    pub fn get_progress(&self) -> f32 {
        let geometry = self.geometry.borrow();
        if let Some((track, view)) = &geometry.track {
            let rtl = self.context.options().horizontal_rtl();
            let pages = track.pages(*view, self.rotation.get());
            if let Some((_, origin)) = if rtl { pages.last() } else { pages.first() } {
                let direction = if rtl { -1. } else { 1. };
                return (direction * (self.position() - origin) / track.length()).rem_euclid(1.);
            }
        }
        let Some((_, end)) = geometry.pages.last() else {
            return 0.;
        };
        let Some((_, start)) = geometry.pages.first() else {
            return 0.;
        };
        if (end - start).abs() < f32::EPSILON {
            return 0.;
        }
        ((self.position() - start) / (end - start)).clamp(0., 1.)
    }

    /// Whether paging forward is possible.
    #[must_use]
    #[doc(alias = "canNext")]
    pub fn can_next(&self) -> bool {
        self.context.store().get().can_next
    }

    /// Whether paging backward is possible.
    #[must_use]
    #[doc(alias = "canPrevious")]
    pub fn can_previous(&self) -> bool {
        self.context.store().get().can_previous
    }

    /// Whether autoplay is enabled.
    #[must_use]
    #[doc(alias = "isPlaying")]
    pub fn is_playing(&self) -> bool {
        self.context.store().get().playing
    }

    /// Listens for changes to carousel state.
    pub fn subscribe(&self, listener: impl Fn() + 'static) -> Subscription {
        self.context.store().subscribe(move |_| listener())
    }

    /// Requests a page and scrolls to it.
    #[doc(alias = "setPage")]
    pub fn set_page(&self, page: usize, options: CarouselPageOptions, cx: &mut App) -> bool {
        let current = self.context.options();
        let page = page.clamp(1, self.get_page_count().unwrap_or(usize::MAX).max(1));
        if current.disabled || page == self.get_page() {
            return false;
        }
        let reason = options.reason.unwrap_or_default();
        let event = options.event;
        if canceled(
            page,
            reason,
            event.clone(),
            current.on_page_change.as_deref(),
        ) {
            return false;
        }
        if let Some(reason) = playing_reason(reason) {
            self.pause(
                CarouselPlayingOptions {
                    reason: Some(reason),
                    event,
                },
                cx,
            );
        }
        if current.page.is_none() {
            self.clock.borrow_mut().reset();
            self.write_page(page);
            if current.drag_free
                && matches!(
                    reason,
                    CarouselPageChangeReason::Scroll | CarouselPageChangeReason::Swipe
                )
            {
                self.visual_page.set(page);
                if reason != CarouselPageChangeReason::Swipe {
                    self.complete_page(page);
                }
            } else {
                self.animate_to(page, cx);
            }
        }
        self.context.notify(cx);
        true
    }

    /// Pages forward.
    pub fn next(&self, options: CarouselPageOptions, cx: &mut App) -> bool {
        if !self.can_next() {
            return false;
        }
        let page = if self.get_page_count() == Some(self.get_page()) {
            1
        } else {
            self.get_page() + 1
        };
        self.set_page(page, options, cx)
    }

    /// Pages backward.
    pub fn previous(&self, options: CarouselPageOptions, cx: &mut App) -> bool {
        if !self.can_previous() {
            return false;
        }
        let page = if self.get_page() == 1 {
            self.get_page_count().unwrap_or(1)
        } else {
            self.get_page() - 1
        };
        self.set_page(page, options, cx)
    }

    /// Requests a change to autoplay.
    #[doc(alias = "setPlaying")]
    pub fn set_playing(
        &self,
        playing: bool,
        options: CarouselPlayingOptions,
        cx: &mut App,
    ) -> bool {
        let current = self.context.options();
        if current.disabled
            || self.is_playing() == playing
            || canceled(
                playing,
                options.reason.unwrap_or_default(),
                options.event,
                current.on_playing_change.as_deref(),
            )
        {
            return false;
        }
        self.clock.borrow_mut().reset();
        if current.playing.is_none() {
            let mut state = self.context.store().get();
            state.playing = playing;
            self.context.store().set(state_patch(state), false);
        }
        self.context.notify(cx);
        true
    }

    /// Starts autoplay.
    pub fn play(&self, options: CarouselPlayingOptions, cx: &mut App) -> bool {
        self.set_playing(true, options, cx)
    }

    /// Stops autoplay.
    pub fn pause(&self, options: CarouselPlayingOptions, cx: &mut App) -> bool {
        self.set_playing(false, options, cx)
    }

    fn write_page(&self, page: usize) {
        let mut state = self.context.store().get();
        state.page = page;
        self.context
            .store()
            .set(state_patch(project(&self.context.options(), state)), false);
    }

    fn scroll_handle(&self) -> Option<gpui::ScrollHandle> {
        self.context
            .parts()
            .all("viewport")
            .first()
            .map(|part| part.scroll().clone())
    }

    fn scalar(&self, point: gpui::Point<gpui::Pixels>) -> f32 {
        let px = match self.context.options().orientation {
            CarouselOrientation::Horizontal => point.x,
            CarouselOrientation::Vertical => point.y,
        };
        px.into()
    }

    fn position(&self) -> f32 {
        self.scroll_handle()
            .as_ref()
            .map_or(0., |scroll| -self.scalar(scroll.offset()))
    }

    fn set_position(&self, position: f32) {
        let Some(scroll) = self.scroll_handle() else {
            return;
        };
        let clamped = gpui::px(position.clamp(0., self.scalar(scroll.max_offset()).max(0.)));
        let offset = match self.context.options().orientation {
            CarouselOrientation::Horizontal => gpui::point(-clamped, gpui::px(0.)),
            CarouselOrientation::Vertical => gpui::point(gpui::px(0.), -clamped),
        };
        scroll.set_offset(offset);
    }

    fn current_pages(&self) -> Vec<Page> {
        let geometry = self.geometry.borrow();
        geometry.track.as_ref().map_or_else(
            || geometry.pages.clone(),
            |(track, view)| {
                let mut pages = track.pages(*view, self.rotation.get());
                if self.context.options().horizontal_rtl() {
                    pages.reverse();
                }
                pages
            },
        )
    }

    fn target(&self, page: usize) -> Option<f32> {
        self.current_pages()
            .get(page.saturating_sub(1))
            .map(|(_, offset)| *offset)
    }

    fn rotate(&self, to: Option<(usize, f32)>, lazy: bool) {
        let at = self.position();
        let first = self.rotation.get();
        let geometry = self.geometry.borrow();
        let Some((track, view)) = &geometry.track else {
            return;
        };
        if let Some((leader, delta)) = track.rotate(*view, at, first, to, lazy)
            && leader != first
        {
            self.rotation.set(leader);
            *self.offsets.borrow_mut() = track
                .place(leader)
                .iter()
                .zip(&geometry.items)
                .filter(|(slide, _)| slide.size > 0.)
                .map(|(slide, (key, left, _))| (key.clone(), (slide.start - left) / slide.size))
                .collect();
            self.set_position(at + delta);
        }
    }

    fn item_shift(&self, key: &SharedString) -> f32 {
        self.offsets.borrow().get(key).copied().unwrap_or(0.)
    }

    fn scroll_to(&self, page: usize) {
        self.motion.set(None);
        self.visual_page.set(page);
        if let Some(offset) = self.target(page) {
            self.set_position(offset);
        }
        self.rotate(None, false);
    }

    fn complete_page(&self, page: usize) {
        if let Some(done) = &self.context.options().on_page_change_complete {
            done(page);
        }
    }

    fn animate_to(&self, page: usize, cx: &mut App) {
        self.wheel_task.borrow_mut().take();
        let before = self.visual_page.get();
        let limit = self.get_page_count().unwrap_or(0);
        let heading = if before == 1 && page == limit {
            -1.
        } else if before == limit && page == 1 || page > before {
            1.
        } else {
            -1.
        };
        let (physical_index, heading) = if self.context.options().horizontal_rtl() {
            (limit.saturating_sub(page), -heading)
        } else {
            (page.saturating_sub(1), heading)
        };
        self.rotate(Some((physical_index, heading)), true);
        let Some(target) = self.target(page) else {
            return;
        };
        self.visual_page.set(page);
        let from = self.position();
        if cx.reduce_motion() || (from - target).abs() < 0.5 {
            self.scroll_to(page);
            self.complete_page(page);
        } else {
            self.motion.set(Some(Transition {
                start: cx.background_executor().now(),
                target,
                page,
                spring: crate::motion::solve_spring(0.34, 1., f64::from(from - target), 0.),
            }));
        }
    }

    fn on_frame(&self, cx: &mut App) {
        self.measure(cx);
        let page = self.get_page();
        if page != self.visual_page.get() && self.get_page_count().is_some() {
            self.animate_to(page, cx);
        }
        if let Some(transition) = self.motion.get() {
            let time = cx
                .background_executor()
                .now()
                .saturating_duration_since(transition.start)
                .as_secs_f64()
                * 1000.;
            let left = transition.spring.position(time) as f32;
            if time > 150. && left.abs() < 0.5 || time >= 600. {
                self.set_position(transition.target);
                self.motion.set(None);
                self.rotate(None, false);
                self.complete_page(transition.page);
            } else {
                self.set_position(transition.target + left);
            }
            self.context.notify(cx);
        }
    }

    fn measure(&self, cx: &mut App) {
        let Some(viewport) = self
            .context
            .parts()
            .all("viewport")
            .first()
            .and_then(|part| Some((part.bounds()?, part.props::<CarouselViewportProps>()?)))
        else {
            return;
        };
        let (viewport, padding) = viewport;
        // GPUI may apply a new scroll offset after prepaint. Read both origins
        // from the same layout so a pending scroll cannot merge distinct pages.
        let content_origin = self
            .context
            .parts()
            .first("content")
            .and_then(|part| part.bounds())
            .map_or_else(
                || self.scalar(viewport.origin) - self.position(),
                |bounds| self.scalar(bounds.origin),
            );
        let extent = self.scalar(gpui::point(viewport.size.width, viewport.size.height));
        let mut items: Vec<_> = self
            .context
            .parts()
            .all("item")
            .into_iter()
            .filter_map(|part| {
                let bounds = part.bounds()?;
                let len = self.scalar(gpui::point(bounds.size.width, bounds.size.height));
                let shift = self.item_shift(part.key()) * len;
                let start = (self.scalar(bounds.origin) - content_origin - shift).round();
                Some((part.key().clone(), start, start + len.round()))
            })
            .collect();
        items.sort_by(|a, b| a.1.total_cmp(&b.1));
        let options = self.context.options();
        let maximum = self
            .scroll_handle()
            .map_or(0., |scroll| self.scalar(scroll.max_offset()).max(0.));
        let rtl = options.horizontal_rtl();
        let align = match (rtl, options.align) {
            (true, CarouselAlign::Start) => CarouselAlign::End,
            (true, CarouselAlign::End) => CarouselAlign::Start,
            (_, align) => align,
        };
        let view = LoopView {
            extent: (extent - padding.start - padding.end).max(0.),
            padding_start: if rtl { padding.end } else { padding.start },
            max: maximum,
            per_page: options.slides_per_page,
            align,
            rtl,
        };
        let slides = measured_slides(&items);
        let track = if options.r#loop {
            Track::measure(&slides, 0)
                .filter(|track| track.fits(view))
                .map(|track| (track, view))
        } else {
            None
        };
        let mut pages = track.as_ref().map_or_else(
            || measured_pages(&items, view),
            |(track, view)| track.pages(*view, 0),
        );
        if rtl {
            pages.reverse();
        }
        let measured = Measurement {
            items,
            pages,
            extent,
            track,
        };
        if *self.geometry.borrow() == measured {
            return;
        }
        let mut state = self.context.store().get();
        state.page_count = Some(measured.pages.len());
        self.rotation.set(0);
        self.offsets.borrow_mut().clear();
        self.geometry.replace(measured);
        let projected = project(&options, state);
        if projected.page != state.page
            && options.page.is_none()
            && let Some(done) = &options.on_page_change_complete
        {
            done(projected.page);
        }
        self.context.store().set(state_patch(projected), false);
        self.scroll_to(projected.page);
        self.context.notify(cx);
    }

    fn nearest(&self) -> Option<usize> {
        nearest_page(&self.current_pages(), self.position())
    }

    fn release_drag(&self, velocity: f64, cx: &mut App) {
        let options = self.context.options();
        let pages = self.current_pages();
        let from = self.position();
        let maximum = self
            .scroll_handle()
            .map_or(0., |s| self.scalar(s.max_offset()).max(0.));
        let Some((page, target)) = release_target(
            &pages,
            from,
            maximum,
            velocity,
            options.skip_snaps,
            options.drag_free,
        ) else {
            return;
        };
        let changed = self.set_page(
            page,
            CarouselPageOptions {
                reason: Some(CarouselPageChangeReason::Swipe),
                event: None,
            },
            cx,
        );
        if self.get_page() != page {
            self.scroll_to(self.get_page());
        } else if options.drag_free {
            if cx.reduce_motion() || (from - target).abs() < 0.5 {
                self.set_position(target);
                self.complete_page(page);
            } else {
                self.motion.set(Some(Transition {
                    start: cx.background_executor().now(),
                    target,
                    page,
                    spring: crate::motion::solve_spring(
                        crate::motion::SHEET_PHYSICS.ios.response,
                        1.,
                        f64::from(from - target),
                        velocity,
                    ),
                }));
            }
        } else if !changed {
            self.animate_to(page, cx);
        }
    }

    fn settle_scroll(&self, reason: CarouselPageChangeReason, cx: &mut App) {
        if let Some(nearest) = self.nearest()
            && !self.set_page(
                nearest,
                CarouselPageOptions {
                    reason: Some(reason),
                    event: None,
                },
                cx,
            )
            && !self.context.options().drag_free
        {
            self.scroll_to(self.get_page());
        }
    }
}

type Page = (std::ops::Range<usize>, f32);

fn measured_slides(items: &[(SharedString, f32, f32)]) -> Vec<Slide> {
    items
        .iter()
        .map(|(_, left, right)| Slide {
            start: *left,
            size: right - left,
        })
        .collect()
}

fn group_ranges(
    slides: &[Slide],
    extent: f32,
    per_page: CarouselSlidesPerPage,
) -> Vec<std::ops::Range<usize>> {
    let mut groups = Vec::new();
    let mut first = 0;
    while first < slides.len() {
        let end = match per_page {
            CarouselSlidesPerPage::Fixed(count) => {
                first.saturating_add(count.max(1)).min(slides.len())
            }
            CarouselSlidesPerPage::Auto => {
                let bound = slides[first].start + extent + 0.5;
                let mut end = first + 1;
                while end < slides.len() && slides[end].start + slides[end].size <= bound {
                    end += 1;
                }
                end
            }
        };
        groups.push(first..end);
        first = end;
    }
    groups
}

fn physical_groups(slides: &[Slide], view: LoopView) -> Vec<std::ops::Range<usize>> {
    if !view.rtl {
        return group_ranges(slides, view.extent, view.per_page);
    }
    let reflected: Vec<_> = slides
        .iter()
        .rev()
        .map(|slide| Slide {
            start: -slide.start - slide.size,
            size: slide.size,
        })
        .collect();
    group_ranges(&reflected, view.extent, view.per_page)
        .into_iter()
        .rev()
        .map(|range| slides.len() - range.end..slides.len() - range.start)
        .collect()
}

fn page_target(
    slides: &[Slide],
    range: &std::ops::Range<usize>,
    extent: f32,
    align: CarouselAlign,
) -> f32 {
    let left = slides[range.start].start;
    let last = slides[range.end - 1];
    let right = last.start + last.size;
    match align {
        CarouselAlign::Start => left,
        CarouselAlign::Center => (left + right - extent) / 2.,
        CarouselAlign::End => right - extent,
    }
}

fn measured_pages(items: &[(SharedString, f32, f32)], view: LoopView) -> Vec<Page> {
    let slides = measured_slides(items);
    let mut output: Vec<Page> = Vec::new();
    for range in physical_groups(&slides, view) {
        let target = (page_target(&slides, &range, view.extent, view.align) - view.padding_start)
            .clamp(0., view.max);
        if let Some((previous, position)) = output.last_mut()
            && (target - *position).abs() < 1.
        {
            previous.end = range.end;
        } else {
            output.push((range, target));
        }
    }
    output
}

// A loop's page numbers stay in document order while its physical offsets rotate.
fn release_target(
    pages: &[Page],
    from: f32,
    maximum: f32,
    velocity: f64,
    skip: bool,
    free: bool,
) -> Option<(usize, f32)> {
    if free {
        let target =
            (from + crate::motion::project_distance(velocity, 0.998) as f32).clamp(0., maximum);
        return Some((nearest_page(pages, target)?, target));
    }
    let physics = crate::motion::SHEET_PHYSICS.ios;
    let mut order: Vec<_> = pages
        .iter()
        .enumerate()
        .map(|(i, (_, pos))| (i + 1, *pos))
        .collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    let offsets: Vec<_> = order.iter().map(|(_, pos)| f64::from(*pos)).collect();
    let index = crate::motion::choose_snap_target(
        f64::from(from),
        velocity,
        &offsets,
        physics.projection_rate,
        physics.min_fling_velocity,
        skip,
    )?;
    order.get(index).copied()
}

fn nearest_page(pages: &[(std::ops::Range<usize>, f32)], position: f32) -> Option<usize> {
    pages
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (a.1 - position).abs().total_cmp(&(b.1 - position).abs()))
        .map(|(index, _)| index + 1)
}

fn slide_in_view(left: f32, right: f32, position: f32, extent: f32) -> bool {
    let visible = right.min(position + extent) - left.max(position);
    visible >= (right - left).min(extent) * 0.5 - 0.5
}

fn playing_reason(reason: CarouselPageChangeReason) -> Option<CarouselPlayingChangeReason> {
    use CarouselPageChangeReason as Page;
    use CarouselPlayingChangeReason as Playing;
    Some(match reason {
        Page::ItemPress => Playing::ItemPress,
        Page::ListNavigation => Playing::ListNavigation,
        Page::NextPress => Playing::NextPress,
        Page::PreviousPress => Playing::PreviousPress,
        Page::Scroll => Playing::Scroll,
        Page::Swipe => Playing::Swipe,
        Page::Imperative | Page::Timeout | Page::ContentResize => return None,
    })
}

/// Controller shared between a root and external controls.
#[derive(Clone, Debug, Default)]
pub struct CarouselController(Controller<CarouselApi>);

/// Creates a controller to supply to the root and its external controls.
#[must_use]
#[doc(alias = "createCarouselController")]
pub fn create_carousel_controller() -> CarouselController {
    CarouselController(create_controller())
}

impl CarouselController {
    /// The current one-based page.
    #[must_use]
    #[doc(alias = "getPage")]
    pub fn get_page(&self) -> usize {
        self.0.instance().map_or(1, |api| api.get_page())
    }
    /// The measured number of pages.
    #[must_use]
    #[doc(alias = "getPageCount")]
    pub fn get_page_count(&self) -> Option<usize> {
        self.0.instance().and_then(|api| api.get_page_count())
    }
    /// Current scroll progress.
    #[must_use]
    #[doc(alias = "getProgress")]
    pub fn get_progress(&self) -> f32 {
        self.0.instance().map_or(0., |api| api.get_progress())
    }
    /// Whether autoplay is enabled.
    #[must_use]
    #[doc(alias = "isPlaying")]
    pub fn is_playing(&self) -> bool {
        self.0.instance().is_some_and(|api| api.is_playing())
    }
    /// Whether paging forward is possible.
    #[must_use]
    #[doc(alias = "canNext")]
    pub fn can_next(&self) -> bool {
        self.0.instance().is_some_and(|api| api.can_next())
    }
    /// Whether paging backward is possible.
    #[must_use]
    #[doc(alias = "canPrevious")]
    pub fn can_previous(&self) -> bool {
        self.0.instance().is_some_and(|api| api.can_previous())
    }
    /// Requests a page.
    #[must_use]
    #[doc(alias = "setPage")]
    pub fn set_page(&self, page: usize, options: CarouselPageOptions, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.set_page(page, options, cx))
    }
    /// Pages forward.
    #[must_use]
    pub fn next(&self, options: CarouselPageOptions, cx: &mut App) -> bool {
        self.0.instance().is_some_and(|api| api.next(options, cx))
    }
    /// Pages backward.
    #[must_use]
    pub fn previous(&self, options: CarouselPageOptions, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.previous(options, cx))
    }
    /// Sets autoplay.
    #[must_use]
    #[doc(alias = "setPlaying")]
    pub fn set_playing(
        &self,
        playing: bool,
        options: CarouselPlayingOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.set_playing(playing, options, cx))
    }
    /// Starts autoplay.
    #[must_use]
    pub fn play(&self, options: CarouselPlayingOptions, cx: &mut App) -> bool {
        self.0.instance().is_some_and(|api| api.play(options, cx))
    }
    /// Stops autoplay.
    #[must_use]
    pub fn pause(&self, options: CarouselPlayingOptions, cx: &mut App) -> bool {
        self.0.instance().is_some_and(|api| api.pause(options, cx))
    }
    /// Listens for carousel state changes and attachment changes.
    pub fn subscribe(&self, listener: impl Fn() + 'static) -> Subscription {
        self.0.subscribe(listener)
    }
}

/// The unstyled carousel root.
pub type Carousel = Root<CarouselApi>;

impl PartSpec for CarouselApi {
    type Primitive = Self;
    type Props = ();
    type State = CarouselState;
    fn slot() -> SlotDefinition<Self, (), CarouselState> {
        SlotDefinition::new("root", |state, _| *state)
            .role(Role::Region)
            .focusable(|_, _| Focusable::Programmatic)
            .bind_native(|part, window, cx| {
                let weak = Rc::downgrade(&part.instance);
                let focus = window.on_focus_in(part.handle.focus(), cx, move |window, cx| {
                    if let Some(api) = weak.upgrade().filter(|_| window.last_input_was_keyboard()) {
                        api.pause(
                            CarouselPlayingOptions {
                                reason: Some(CarouselPlayingChangeReason::FocusIn),
                                event: None,
                            },
                            cx,
                        );
                    }
                });
                let weak = Rc::downgrade(&part.instance);
                let visibility = window.observe_window_visibility(move |visible, window, cx| {
                    if let Some(api) = weak.upgrade() {
                        if !visible.is_visible() {
                            api.clock.borrow_mut().wait(cx.background_executor().now());
                            api.motion.set(None);
                            if let Some(binding) = api.binding.get() {
                                binding.cancel(window, cx);
                            }
                        }
                        api.context.notify(cx);
                    }
                });
                Subscription::new(move || drop((focus, visibility)))
            })
    }
}
impl RootPart for CarouselApi {}

impl Carousel {
    /// Makes a carousel from its options.
    #[must_use]
    #[track_caller]
    pub fn new(options: CarouselOptions) -> Self {
        Self::make(options)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "carousel")))]
mod tests;
