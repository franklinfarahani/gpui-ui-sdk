use super::{PaneAxis, PaneContent, button};
use crate::agent::{Control, State};
use crate::motion::gesture::{VelocityTracker, create_velocity_tracker, rubber_band};
use gpui::accesskit::{Action, Live, Role};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, EventEmitter,
    FocusHandle, Focusable, GlobalElementId, InspectorElementId, InteractiveElement, IntoElement,
    KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, ScrollEvent, ScrollSource, SharedString,
    StatefulInteractiveElement, Style, Styled, Subscription, Task, TouchPhase, WeakEntity, Window,
    canvas, div, point, px, size,
};
use serde_json::{Value, json};
use std::{cell::Cell, num::NonZeroUsize, ops::Range, rc::Rc, time::Duration};
use web_time::Instant;

/// A named slide that renders actual GPUI content.
#[derive(Debug)]
pub struct CarouselSlide {
    /// Accessible slide title.
    pub label: SharedString,
    /// The slide's native element or view factory.
    pub content: PaneContent,
}

impl CarouselSlide {
    /// Creates a slide from its title and content.
    pub fn new(label: impl Into<SharedString>, content: PaneContent) -> Self {
        Self {
            label: label.into(),
            content,
        }
    }
}

/// Alignment of a short final carousel page.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CarouselAlign {
    /// Align to the leading end.
    #[default]
    Start,
    /// Center the slides.
    Center,
    /// Align to the trailing end.
    End,
}

/// The current carousel page changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CarouselPageChanged(pub usize);

/// Why the page or rotation state changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CarouselChangeReason {
    /// Navigation through the Previous control.
    PreviousPress,
    /// Navigation through the Next control.
    NextPress,
    /// Activation of a page indicator.
    ItemPress,
    /// Keyboard or directional accessibility navigation.
    ListNavigation,
    /// Navigation through a pointer drag or touch swipe.
    Swipe,
    /// Navigation through a wheel or trackpad scroll.
    Scroll,
    /// The autoplay timer elapsed.
    Timeout,
    /// Slides or page grouping changed.
    ContentResize,
    /// Activation of the rotation toggle.
    TogglePress,
    /// Keyboard focus entered the carousel.
    FocusIn,
    /// Navigation or rotation initiated by the controller.
    #[default]
    Imperative,
}

impl CarouselChangeReason {
    fn stops_rotation(self) -> bool {
        matches!(
            self,
            Self::PreviousPress
                | Self::NextPress
                | Self::ItemPress
                | Self::ListNavigation
                | Self::Swipe
                | Self::Scroll
        )
    }
}

/// The selected page and the reason it changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CarouselPageChangedWithReason {
    /// Zero-based selected page.
    pub page: usize,
    /// Cause of the change.
    pub reason: CarouselChangeReason,
}

/// The rotation state and the reason it changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CarouselPlayingChanged {
    /// Whether rotation is enabled.
    pub playing: bool,
    /// Cause of the change.
    pub reason: CarouselChangeReason,
}

/// A carousel with orientation-aware paging, indicators, and optional autoplay.
pub struct Carousel {
    label: SharedString,
    axis: PaneAxis,
    slides: Vec<CarouselSlide>,
    per_page: NonZeroUsize,
    auto_pages: Option<Vec<Range<usize>>>,
    slide_revision: usize,
    allow_page_change: Option<Box<dyn Fn(usize) -> bool>>,
    duration: Duration,
    transition: Option<PageTransition>,
    extent: Rc<Cell<Pixels>>,
    page: usize,
    looping: bool,
    rtl: bool,
    align: CarouselAlign,
    focus: FocusHandle,
    indicator_focus: Vec<FocusHandle>,
    slide_focus: Vec<FocusHandle>,
    previous_focus: FocusHandle,
    next_focus: FocusHandle,
    gesture: Option<PointerGesture>,
    wheel: Option<WheelGesture>,
    hovered: bool,
    interval: Duration,
    playing: bool,
    autoplay: Option<Task<()>>,
    deadline: Option<Instant>,
    remaining: Duration,
    inactive: bool,
    hidden: bool,
    focus_subscription: Option<Subscription>,
    activation_subscription: Option<Subscription>,
    visibility_subscription: Option<Subscription>,
}

impl std::fmt::Debug for Carousel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Carousel")
            .field("label", &self.label)
            .field("axis", &self.axis)
            .field("slides", &self.slides)
            .field("per_page", &self.per_page)
            .field("auto_pages", &self.auto_pages)
            .field("slide_revision", &self.slide_revision)
            .field("duration", &self.duration)
            .field("transition", &self.transition)
            .field("extent", &self.extent)
            .field("page", &self.page)
            .field("looping", &self.looping)
            .field("rtl", &self.rtl)
            .field("align", &self.align)
            .field("focus", &self.focus)
            .field("indicator_focus", &self.indicator_focus)
            .field("slide_focus", &self.slide_focus)
            .field("previous_focus", &self.previous_focus)
            .field("next_focus", &self.next_focus)
            .field("gesture", &self.gesture)
            .field("wheel", &self.wheel)
            .field("hovered", &self.hovered)
            .field("interval", &self.interval)
            .field("playing", &self.playing)
            .field("autoplay", &self.autoplay)
            .field("deadline", &self.deadline)
            .field("remaining", &self.remaining)
            .field("inactive", &self.inactive)
            .field("hidden", &self.hidden)
            .field("focus_subscription", &self.focus_subscription)
            .field("activation_subscription", &self.activation_subscription)
            .field("visibility_subscription", &self.visibility_subscription)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<CarouselPageChanged> for Carousel {}
impl EventEmitter<CarouselPageChangedWithReason> for Carousel {}
impl EventEmitter<CarouselPlayingChanged> for Carousel {}

impl Carousel {
    /// Creates a single-slide-per-page carousel.
    pub fn new(
        label: impl Into<SharedString>,
        axis: PaneAxis,
        slides: Vec<CarouselSlide>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            axis,
            slides,
            per_page: NonZeroUsize::MIN,
            auto_pages: None,
            slide_revision: 0,
            allow_page_change: None,
            duration: Duration::from_millis(250),
            transition: None,
            extent: Rc::new(Cell::new(px(0.))),
            page: 0,
            looping: false,
            rtl: false,
            align: CarouselAlign::Start,
            focus: cx.focus_handle().tab_stop(true),
            indicator_focus: Vec::new(),
            slide_focus: Vec::new(),
            previous_focus: cx.focus_handle().tab_stop(true),
            next_focus: cx.focus_handle().tab_stop(true),
            gesture: None,
            wheel: None,
            hovered: false,
            interval: Duration::from_secs(5),
            playing: false,
            autoplay: None,
            deadline: None,
            remaining: Duration::ZERO,
            inactive: false,
            hidden: false,
            focus_subscription: None,
            activation_subscription: None,
            visibility_subscription: None,
        }
    }

    /// Returns the zero-based selected page.
    #[must_use]
    pub fn page(&self) -> usize {
        self.page
    }

    /// Returns the number of pages.
    pub fn page_count(&self) -> usize {
        self.auto_pages
            .as_ref()
            .map_or_else(|| self.slides.len().div_ceil(self.per_page.get()), Vec::len)
    }

    fn page_range(&self, page: usize) -> Range<usize> {
        if let Some(pages) = self.auto_pages.as_ref() {
            return pages.get(page).cloned().unwrap_or(0..0);
        }
        let first = page * self.per_page.get();
        first
            ..first
                .saturating_add(self.per_page.get())
                .min(self.slides.len())
    }

    fn select_page(&mut self, page: usize, reason: CarouselChangeReason, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.restart_rotation(cx);
            cx.emit(CarouselPageChanged(page));
            cx.emit(CarouselPageChangedWithReason { page, reason });
            cx.notify();
        }
    }

    fn update_auto_pages(&mut self, pages: Vec<Range<usize>>, cx: &mut Context<Self>) {
        if self.auto_pages.as_ref().is_some_and(|old| old != &pages) {
            let first = self.page_range(self.page).start;
            let page = pages
                .iter()
                .position(|range| range.contains(&first))
                .unwrap_or_else(|| pages.len().saturating_sub(1));
            self.auto_pages = Some(pages);
            self.transition = None;
            self.gesture = None;
            self.wheel = None;
            self.refresh_rotation(cx);
            self.select_page(page, CarouselChangeReason::ContentResize, cx);
            cx.notify();
        }
    }

    /// Replaces the slides and keeps the current page when it remains valid.
    pub fn set_slides(&mut self, slides: Vec<CarouselSlide>, cx: &mut Context<Self>) {
        self.slide_revision = self.slide_revision.wrapping_add(1);
        self.slides = slides;
        self.transition = None;
        self.gesture = None;
        self.wheel = None;
        if let Some(pages) = &mut self.auto_pages {
            pages.retain_mut(|range| {
                range.end = range.end.min(self.slides.len());
                range.start < range.end
            });
        }
        self.refresh_rotation(cx);
        self.select_page(
            self.page.min(self.page_count().saturating_sub(1)),
            CarouselChangeReason::ContentResize,
            cx,
        );
        cx.notify();
    }

    /// Changes grouping while keeping the current page's first slide in view.
    pub fn set_slides_per_page(&mut self, count: NonZeroUsize, cx: &mut Context<Self>) {
        let first = self.page_range(self.page).start;
        self.per_page = count;
        self.slide_revision = self.slide_revision.wrapping_add(1);
        self.auto_pages = None;
        self.transition = None;
        self.gesture = None;
        self.wheel = None;
        self.refresh_rotation(cx);
        self.select_page(first / count, CarouselChangeReason::ContentResize, cx);
        cx.notify();
    }

    /// Fits as many slides per page as their native main-axis sizes allow.
    pub fn set_intrinsic_grouping(&mut self, cx: &mut Context<Self>) {
        if self.auto_pages.is_none() {
            self.auto_pages = Some(
                (0..self.page_count())
                    .map(|page| self.page_range(page))
                    .collect(),
            );
            self.transition = None;
            self.gesture = None;
            self.wheel = None;
            self.refresh_rotation(cx);
            cx.notify();
        }
    }

    /// Sets page transition duration. A zero duration switches pages immediately.
    pub fn set_transition_duration(&mut self, duration: Duration, cx: &mut Context<Self>) {
        self.duration = duration;
        self.transition = None;
        self.gesture = None;
        self.wheel = None;
        self.refresh_rotation(cx);
        cx.notify();
    }

    /// Sets alignment within each page.
    pub fn set_align(&mut self, align: CarouselAlign, cx: &mut Context<Self>) {
        self.align = align;
        cx.notify();
    }

    /// Controls whether user navigation wraps from the last page to the first.
    pub fn set_looping(&mut self, looping: bool, cx: &mut Context<Self>) {
        self.looping = looping;
        cx.notify();
    }

    /// Sets the horizontal reading direction. Vertical navigation is unchanged.
    pub fn set_rtl(&mut self, rtl: bool, cx: &mut Context<Self>) {
        if self.rtl != rtl {
            self.rtl = rtl;
            self.transition = None;
            self.gesture = None;
            self.wheel = None;
            self.refresh_rotation(cx);
            cx.notify();
        }
    }

    /// Whether the carousel can page toward the start.
    #[must_use]
    pub fn can_previous(&self) -> bool {
        self.page_count() > 1 && (self.looping || self.page > 0)
    }

    /// Whether the carousel can page toward the end.
    #[must_use]
    pub fn can_next(&self) -> bool {
        self.page_count() > 1 && (self.looping || self.page + 1 < self.page_count())
    }

    fn physical_direction(&self) -> isize {
        if self.rtl && self.axis == PaneAxis::Horizontal {
            -1
        } else {
            1
        }
    }

    /// Sets a guard that can refuse navigation to a proposed page.
    pub fn set_page_change_guard(&mut self, guard: impl Fn(usize) -> bool + 'static) {
        self.allow_page_change = Some(Box::new(guard));
    }

    /// Removes the page navigation guard.
    pub fn clear_page_change_guard(&mut self) {
        self.allow_page_change = None;
    }

    fn permitted_page(&self, page: usize) -> usize {
        if page != self.page
            && self
                .allow_page_change
                .as_ref()
                .is_some_and(|guard| !guard(page))
        {
            self.page
        } else {
            page
        }
    }

    /// Navigates to a page, clamping to the current page range.
    pub fn go_to(&mut self, page: usize, cx: &mut Context<Self>) {
        self.go_to_with_reason(page, CarouselChangeReason::Imperative, cx);
    }

    /// Navigates to a page and returns whether the selected page changed.
    pub fn go_to_with_reason(
        &mut self,
        page: usize,
        reason: CarouselChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let page = page.min(self.page_count().saturating_sub(1));
        let direction = if page < self.page { -1 } else { 1 };
        self.navigate(page, direction, reason, cx)
    }

    fn navigate(
        &mut self,
        page: usize,
        direction: isize,
        reason: CarouselChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if reason.stops_rotation() {
            self.set_playing_with_reason(false, reason, cx);
        }
        let page = self.permitted_page(page);
        let now = cx.background_executor().now();
        let (mut from, velocity) = self.position(now);
        let dragged = self.gesture.take().is_some_and(|gesture| gesture.active);
        let wheeling = self.wheel.take().is_some();
        if page != self.page {
            if self.looping && (page as isize - self.page as isize).signum() != direction {
                from -= direction as f32 * self.page_count() as f32;
            }
            self.start_transition(from, velocity, page, now, cx);
            self.select_page(page, reason, cx);
            return true;
        }
        if dragged || wheeling {
            self.start_transition(from, velocity, page, now, cx);
            self.refresh_rotation(cx);
        }
        false
    }

    fn position(&self, now: Instant) -> (f32, f32) {
        if let Some(gesture) = &self.gesture {
            (gesture.position, 0.)
        } else if let Some(wheel) = &self.wheel {
            (wheel.position, 0.)
        } else if let Some(transition) = self.transition {
            transition.sample(now, self.duration)
        } else {
            (self.page as f32, 0.)
        }
    }

    fn start_transition(
        &mut self,
        from: f32,
        velocity: f32,
        page: usize,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        let target = page as f32;
        self.transition =
            (!self.duration.is_zero() && !cx.reduce_motion() && (from != target || velocity != 0.))
                .then_some(PageTransition {
                    from,
                    target,
                    velocity,
                    start: now,
                });
        cx.notify();
    }

    /// Moves one page forward.
    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.next_with_reason(CarouselChangeReason::Imperative, cx);
    }

    /// Moves one page back.
    pub fn previous(&mut self, cx: &mut Context<Self>) {
        self.previous_with_reason(CarouselChangeReason::Imperative, cx);
    }

    /// Moves forward and returns whether the selected page changed.
    pub fn next_with_reason(
        &mut self,
        reason: CarouselChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        self.move_by(1, reason, cx)
    }

    /// Moves back and returns whether the selected page changed.
    pub fn previous_with_reason(
        &mut self,
        reason: CarouselChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        self.move_by(-1, reason, cx)
    }

    /// Sets the autoplay delay. A zero interval leaves the current delay in place.
    pub fn set_interval(&mut self, interval: Duration, cx: &mut Context<Self>) {
        if !interval.is_zero() {
            self.interval = interval;
            self.restart_rotation(cx);
        }
    }

    /// Whether rotation is enabled, including while it is temporarily paused.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Starts or stops rotation. Hover and window deactivation pause its timer.
    pub fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        self.set_playing_with_reason(playing, CarouselChangeReason::Imperative, cx);
    }

    /// Starts or stops rotation and reports the cause to subscribers.
    pub fn set_playing_with_reason(
        &mut self,
        playing: bool,
        reason: CarouselChangeReason,
        cx: &mut Context<Self>,
    ) {
        if self.playing != playing {
            self.playing = playing;
            self.restart_rotation(cx);
            cx.emit(CarouselPlayingChanged { playing, reason });
            cx.notify();
        }
    }

    fn restart_rotation(&mut self, cx: &mut Context<Self>) {
        self.autoplay = None;
        self.deadline = None;
        self.remaining = self.interval;
        self.refresh_rotation(cx);
    }

    fn refresh_rotation(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if !self.playing
            || self.page_count() < 2
            || self.hovered
            || self.inactive
            || self.hidden
            || self.wheel.is_some()
            || self.gesture.is_some()
        {
            if let Some(deadline) = self.deadline.take() {
                self.remaining = deadline.saturating_duration_since(now);
            }
            self.autoplay = None;
        } else if self.autoplay.is_none() {
            let delay = self.remaining;
            self.deadline = now.checked_add(delay);
            let timer = cx.background_executor().timer(delay);
            self.autoplay = Some(cx.spawn(async move |entity, cx| {
                timer.await;
                let _ = entity.update(cx, |carousel, cx| {
                    carousel.autoplay = None;
                    carousel.deadline = None;
                    if carousel.page_count() > 1 {
                        carousel.navigate(
                            (carousel.page + 1) % carousel.page_count(),
                            1,
                            CarouselChangeReason::Timeout,
                            cx,
                        );
                    }
                    if carousel.autoplay.is_none() {
                        carousel.restart_rotation(cx);
                    }
                });
            }));
        }
    }

    fn pointer_down(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        if self.page_count() < 2 || self.extent.get() <= px(0.) || self.gesture.is_some() {
            return;
        }

        let now = cx.background_executor().now();
        let (position, velocity) = self.position(now);
        let active = position != self.page as f32 || velocity != 0.;
        self.transition = None;
        self.wheel = None;
        let along = self.axis.coordinate(point);
        let mut velocity = create_velocity_tracker(Default::default());
        velocity.add(0., f64::from(f32::from(along)));
        self.gesture = Some(PointerGesture {
            origin: point,
            anchor: along,
            anchor_position: position,
            position,
            active,
            moved: false,
            started: now,
            velocity,
        });
        self.refresh_rotation(cx);
        cx.notify();
    }

    fn pointer_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let extent = f32::from(self.extent.get());
        if !event.dragging() || extent <= 0. {
            self.finish_pointer(true, cx);
            return;
        }

        let count = self.page_count();
        let direction = self.physical_direction() as f32;
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let delta = event.position - gesture.origin;
        let along = self.axis.coordinate(delta);
        let across = match self.axis {
            PaneAxis::Horizontal => delta.y,
            PaneAxis::Vertical => delta.x,
        };
        let slop = px(4.);
        if !gesture.active && along.abs().max(across.abs()) >= slop {
            if across.abs() > along.abs() {
                self.gesture = None;
                self.refresh_rotation(cx);
                return;
            }
            gesture.active = true;
            gesture.anchor += slop * f32::from(along).signum();
        }
        gesture.moved |= along.abs().max(across.abs()) >= slop;
        let now = cx.background_executor().now();
        let coordinate = self.axis.coordinate(event.position);
        gesture.velocity.add(
            now.saturating_duration_since(gesture.started).as_secs_f64() * 1000.,
            f64::from(f32::from(coordinate)),
        );
        if !gesture.active {
            return;
        }

        let position =
            gesture.anchor_position + f32::from(gesture.anchor - coordinate) * direction / extent;
        gesture.position = if self.looping {
            position
        } else {
            let edge = position.clamp(0., (count - 1) as f32);
            let overshoot = position - edge;
            edge + (rubber_band(f64::from(overshoot.abs()), 1.) as f32).copysign(overshoot)
        };
        cx.notify();
        cx.stop_propagation();
    }

    fn finish_pointer(&mut self, cancelled: bool, cx: &mut Context<Self>) -> bool {
        let gesture = self.gesture.take();
        self.refresh_rotation(cx);
        let Some(gesture) = gesture.filter(|gesture| gesture.active) else {
            return false;
        };
        let count = self.page_count();
        let now = cx.background_executor().now();
        let extent = f32::from(self.extent.get());
        let choose_page = gesture.moved && !cancelled && extent > 0.;
        let speed = if choose_page {
            -gesture
                .velocity
                .velocity(now.saturating_duration_since(gesture.started).as_secs_f64() * 1000.)
                as f32
                * 1000.
                * self.physical_direction() as f32
        } else {
            0.
        };
        let position = gesture.position;
        let target = if !choose_page {
            self.page as f32
        } else if speed.abs() < 500. {
            (position - 0.5).ceil()
        } else if speed > 0. {
            (position + 0.5 / extent).floor() + 1.
        } else {
            (position - 0.5 / extent).ceil() - 1.
        };
        let target = if self.looping {
            if choose_page {
                target
            } else {
                position + page_offset(self.page, position, count, true)
            }
        } else {
            target.clamp(0., (count - 1) as f32)
        };
        let proposed = (target as isize).rem_euclid(count as isize) as usize;
        if choose_page {
            self.set_playing_with_reason(false, CarouselChangeReason::Swipe, cx);
        }
        let page = self.permitted_page(proposed);
        let target = if page == proposed {
            target
        } else {
            position + page_offset(page, position, count, self.looping)
        };
        self.start_transition(
            position - (target - page as f32),
            if choose_page { speed / extent } else { 0. },
            page,
            now,
            cx,
        );
        self.select_page(page, CarouselChangeReason::Swipe, cx);
        gesture.moved
    }

    fn wheel_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if self.gesture.as_ref().is_some_and(|gesture| gesture.active) {
            return;
        }
        let mut delta = event.delta.pixel_delta(px(40.));
        if event.modifiers.shift && delta.x == px(0.) {
            delta.x = delta.y;
            delta.y = px(0.);
        }
        let along = self.axis.coordinate(delta);
        let across = match self.axis {
            PaneAxis::Horizontal => delta.y,
            PaneAxis::Vertical => delta.x,
        };
        let ending = matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        let on_axis = along != px(0.)
            && (event.source == ScrollSource::Pointer || along.abs() > across.abs());
        let ongoing = self
            .wheel
            .as_ref()
            .filter(|wheel| wheel.source == event.source);
        if self.page_count() < 2 || !(on_axis || ending && ongoing.is_some()) {
            return;
        }
        let now = cx.background_executor().now();
        let extent = f32::from(self.extent.get());
        if extent <= 0. {
            return;
        }
        let count = self.page_count();
        let previous = self.position(now).0;
        let position = previous - f32::from(along) * self.physical_direction() as f32 / extent;
        let position = if self.looping {
            position
        } else {
            position.clamp(0., (count - 1) as f32)
        };
        if position == previous && self.transition.is_none() && ongoing.is_none() {
            return;
        }
        let cancellation = event.touch_phase == TouchPhase::Cancelled;
        let touch_held = event.source == ScrollSource::Touch
            && !ending
            && (event.touch_phase == TouchPhase::Started
                || ongoing.is_some_and(|wheel| wheel.touch_held));
        self.transition = None;
        self.gesture = None;
        let reason = if event.source == ScrollSource::Touch {
            CarouselChangeReason::Swipe
        } else {
            CarouselChangeReason::Scroll
        };
        self.wheel = Some(WheelGesture {
            position,
            source: event.source,
            touch_held,
            _settle: (!touch_held).then(|| {
                cx.spawn(async move |carousel, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;
                    let _ = carousel.update(cx, |this, cx| {
                        this.wheel = None;
                        let count = this.page_count();
                        if count == 0 {
                            return;
                        }
                        let nearest = position.round() as isize;
                        let page = if cancellation {
                            this.page
                        } else if this.looping {
                            nearest.rem_euclid(count as isize) as usize
                        } else {
                            nearest.clamp(0, count as isize - 1) as usize
                        };
                        if page != this.page {
                            this.set_playing_with_reason(false, reason, cx);
                        }
                        let page = this.permitted_page(page);
                        let from = if this.looping {
                            position
                                - ((position - page as f32) / count as f32).round() * count as f32
                        } else {
                            position
                        };
                        this.start_transition(from, 0., page, cx.background_executor().now(), cx);
                        this.select_page(page, reason, cx);
                        this.refresh_rotation(cx);
                    });
                })
            }),
        });
        self.refresh_rotation(cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn move_by(
        &mut self,
        direction: isize,
        reason: CarouselChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let count = self.page_count();
        if count == 0 {
            return false;
        }
        let next = if self.looping {
            self.page.checked_add_signed(direction).unwrap_or(count - 1) % count
        } else {
            self.page.saturating_add_signed(direction)
        };
        self.navigate(next.min(count - 1), direction, reason, cx)
    }
}

impl Control for Carousel {
    fn name(&self) -> (&str, &str) {
        ("carousel", &self.label)
    }

    fn inspect(&self) -> State {
        State {
            value: json!(self.page),
            properties: [
                ("page".into(), json!(self.page)),
                ("pageCount".into(), json!(self.page_count())),
                ("playing".into(), json!(self.playing)),
                (
                    "orientation".into(),
                    json!(match self.axis {
                        PaneAxis::Horizontal => "horizontal",
                        PaneAxis::Vertical => "vertical",
                    }),
                ),
                ("canPrevious".into(), json!(self.can_previous())),
                ("canNext".into(), json!(self.can_next())),
            ]
            .into(),
            actions: vec!["setPage", "next", "previous", "setPlaying", "play", "pause"],
            ..State::default()
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match (action, args) {
            ("setPage", [page]) => {
                let page = page
                    .as_u64()
                    .and_then(|page| usize::try_from(page).ok())
                    .filter(|&page| page < self.page_count())
                    .ok_or("Expected a carousel page index")?;
                if page != self.page
                    && !self.go_to_with_reason(page, CarouselChangeReason::Imperative, cx)
                {
                    return Err("Carousel page change was refused".into());
                }
            }
            ("next", []) => {
                if self.can_next() && !self.next_with_reason(CarouselChangeReason::Imperative, cx) {
                    return Err("Carousel page change was refused".into());
                }
            }
            ("previous", []) => {
                if self.can_previous()
                    && !self.previous_with_reason(CarouselChangeReason::Imperative, cx)
                {
                    return Err("Carousel page change was refused".into());
                }
            }
            ("setPlaying", [Value::Bool(playing)]) => self.set_playing(*playing, cx),
            ("play", []) => self.set_playing(true, cx),
            ("pause", []) => self.set_playing(false, cx),
            _ => return Err("Invalid carousel action or arguments".into()),
        }
        Ok(())
    }

    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        Control::apply(self, "setPage", std::slice::from_ref(value), cx)
    }
}

impl Focusable for Carousel {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Carousel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_subscription.is_none() {
            self.focus_subscription =
                Some(cx.on_focus_in(&self.focus, window, |this, window, cx| {
                    if window.last_input_was_keyboard() {
                        this.set_playing_with_reason(false, CarouselChangeReason::FocusIn, cx);
                    }
                }));
        }
        if self.activation_subscription.is_none() {
            self.activation_subscription =
                Some(cx.observe_window_activation(window, |this, window, cx| {
                    this.inactive = !window.is_window_active();
                    if this.inactive {
                        this.finish_pointer(true, cx);
                        this.wheel = None;
                        cx.notify();
                    }
                    this.refresh_rotation(cx);
                }));
        }
        if self.visibility_subscription.is_none() {
            self.hidden = !window.is_visible();
            self.refresh_rotation(cx);
            self.visibility_subscription = Some(cx.observe_window_visibility(
                window,
                |this, visibility, _, cx| {
                    this.hidden = !visibility.is_visible();
                    if this.hidden {
                        this.finish_pointer(true, cx);
                        this.wheel = None;
                        cx.notify();
                    }
                    this.refresh_rotation(cx);
                },
            ));
        }
        let axis = self.axis;
        let count = self.page_count();
        let active = self.page_range(self.page);
        let now = cx.background_executor().now();
        if let Some(transition) = self.transition {
            if now.saturating_duration_since(transition.start) >= self.duration
                || cx.reduce_motion()
            {
                self.transition = None;
            } else {
                window.request_animation_frame();
            }
        }
        let position = self.position(now).0;
        let moving = self.transition.is_some()
            || self.wheel.is_some()
            || self.gesture.as_ref().is_some_and(|gesture| gesture.active);
        let pointer_move = cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            this.pointer_move(event, cx);
        });
        let release = cx.listener(|this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left && this.finish_pointer(false, cx) {
                cx.stop_propagation();
            }
        });
        let observation = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        pointer_move(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        let viewport = axis
            .flex(div())
            .id("carousel-viewport")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(observation)
            .on_scroll(cx.listener(|this, event, _, cx| this.wheel_scroll(event, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if window.last_input_was_touch() {
                        return;
                    }
                    // GPUI prevents the default when it focuses a slide wrapper.
                    // Interactive descendants still own their pointer input.
                    let focused_slide = this
                        .slide_focus
                        .iter()
                        .any(|focus| focus.is_focused(window));
                    if !window.default_prevented() || focused_slide {
                        this.pointer_down(event.position, cx);
                    }
                }),
            );
        let intrinsic = self.auto_pages.is_some();
        self.slide_focus
            .resize_with(self.slides.len(), || cx.focus_handle());
        let slides = self
            .slides
            .iter()
            .enumerate()
            .filter_map(|(index, slide)| {
                if !intrinsic {
                    let visible = if moving {
                        page_offset(index / self.per_page, position, count, self.looping).abs()
                            <= 1.
                    } else {
                        active.contains(&index)
                    };
                    if !visible {
                        return None;
                    }
                }
                let slide_element = div()
                    .id(("slide", index))
                    .track_focus(&self.slide_focus[index])
                    .role(Role::Group)
                    .a11y_synthetic_children(|tree| {
                        tree.parent_node().set_role_description("slide");
                    })
                    .aria_label(format!(
                        "{} ({}/{})",
                        slide.label,
                        index + 1,
                        self.slides.len()
                    ))
                    .overflow_hidden()
                    .child(slide.content.render(window, cx));
                let slide_element = match (axis, intrinsic) {
                    (_, false) => slide_element.size_full(),
                    (PaneAxis::Horizontal, true) => slide_element.h_full(),
                    (PaneAxis::Vertical, true) => slide_element.w_full(),
                };
                Some((index, slide_element.into_any_element()))
            })
            .collect();
        let playing = self.playing;
        let viewport = viewport.child(
            axis.flex(div())
                .id("carousel-content")
                .role(Role::Group)
                .flex_1()
                .min_h_0()
                .min_w_0()
                .a11y_synthetic_children(move |tree| {
                    set_content_live(tree.parent_node(), playing);
                })
                .child(CarouselPages {
                    slides,
                    axis,
                    align: self.align,
                    rtl: self.physical_direction() < 0,
                    intrinsic,
                    slide_revision: self.slide_revision,
                    per_page: self.per_page,
                    active,
                    position,
                    moving,
                    count,
                    looping: self.looping,
                    extent: self.extent.clone(),
                    entity: cx.weak_entity(),
                }),
        );
        let rtl = self.physical_direction() < 0;
        let controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                button(
                    "previous",
                    "Previous page",
                    if rtl { "›" } else { "‹" },
                    self.can_previous(),
                    cx,
                    |this, cx| {
                        this.previous_with_reason(CarouselChangeReason::PreviousPress, cx);
                    },
                )
                .track_focus(&self.previous_focus)
                .a11y_synthetic_children({
                    let disabled = !self.can_previous();
                    move |tree| {
                        if disabled {
                            tree.parent_node().set_disabled();
                        }
                    }
                }),
            )
            .child(
                button(
                    "next",
                    "Next page",
                    if rtl { "‹" } else { "›" },
                    self.can_next(),
                    cx,
                    |this, cx| {
                        this.next_with_reason(CarouselChangeReason::NextPress, cx);
                    },
                )
                .track_focus(&self.next_focus)
                .a11y_synthetic_children({
                    let disabled = !self.can_next();
                    move |tree| {
                        if disabled {
                            tree.parent_node().set_disabled();
                        }
                    }
                }),
            )
            .child(button(
                "play",
                if playing {
                    "Stop rotation"
                } else {
                    "Start rotation"
                },
                if playing { "Pause" } else { "Play" },
                count > 1,
                cx,
                |this, cx| {
                    this.set_playing_with_reason(
                        !this.playing,
                        CarouselChangeReason::TogglePress,
                        cx,
                    );
                },
            ));
        self.indicator_focus
            .resize_with(count, || cx.focus_handle());
        let mut indicators = div()
            .id("carousel-indicators")
            .role(Role::TabList)
            .flex()
            .flex_wrap()
            .gap_2();
        for page in 0..count {
            indicators = indicators.child(
                button(
                    ("page", page),
                    format!("Page {} of {count}", page + 1),
                    (page + 1).to_string(),
                    true,
                    cx,
                    move |this, cx| {
                        this.go_to_with_reason(page, CarouselChangeReason::ItemPress, cx);
                    },
                )
                .role(Role::Tab)
                .track_focus(
                    &self.indicator_focus[page]
                        .clone()
                        .tab_stop(page == self.page),
                )
                .aria_selected(page == self.page)
                .when(page == self.page, |button| button.underline()),
            );
        }

        let mut root = div()
            .id("carousel")
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .role(Role::Region)
            .a11y_synthetic_children(|tree| {
                tree.parent_node().set_role_description("carousel");
            })
            .aria_label(self.label.clone())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                this.refresh_rotation(cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let indicator = this
                    .indicator_focus
                    .iter()
                    .position(|focus| focus.is_focused(window));
                let slide = this
                    .page_range(this.page)
                    .find(|&index| this.slide_focus[index].is_focused(window));
                if (indicator.is_none() && slide.is_none() && !this.focus.is_focused(window))
                    || window.default_prevented()
                {
                    return;
                }
                let key = &event.keystroke;
                if key.modifiers.control
                    || key.modifiers.alt
                    || key.modifiers.platform
                    || key.modifiers.shift
                {
                    return;
                }
                let reason = CarouselChangeReason::ListNavigation;
                let last = this.page_count().saturating_sub(1);
                if let Some(from) = indicator {
                    let rtl = if this.rtl { -1 } else { 1 };
                    let target = match key.key.as_str() {
                        "home" => 0,
                        "end" => last,
                        key => {
                            let step = match key {
                                "up" => -1,
                                "down" => 1,
                                "left" => -rtl,
                                "right" => rtl,
                                _ => return,
                            };
                            (from as isize + step).rem_euclid((last + 1) as isize) as usize
                        }
                    };
                    if target != from {
                        this.indicator_focus[target].focus(window, cx);
                        this.go_to_with_reason(target, reason, cx);
                    }
                } else {
                    let changed = match key.key.as_str() {
                        "home" => this.go_to_with_reason(0, reason, cx),
                        "end" => this.go_to_with_reason(last, reason, cx),
                        key => {
                            let Some(direction) = axis.direction(key) else {
                                return;
                            };
                            this.move_by(direction * this.physical_direction(), reason, cx)
                        }
                    };
                    if changed && let Some(index) = slide {
                        let target = this.page_range(this.page).start;
                        if index != target {
                            this.slide_focus[target].focus(window, cx);
                        }
                    }
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .child(viewport)
            .child(controls.child(indicators));
        let actions = match axis {
            PaneAxis::Horizontal => [Action::ScrollLeft, Action::ScrollRight],
            PaneAxis::Vertical => [Action::ScrollUp, Action::ScrollDown],
        };
        for (action, direction) in actions.into_iter().zip([-1, 1]) {
            let entity = cx.weak_entity();
            root = root.on_a11y_action(action, move |_, _, cx| {
                let _ = entity.update(cx, |this, cx| {
                    this.move_by(
                        direction * this.physical_direction(),
                        CarouselChangeReason::ListNavigation,
                        cx,
                    );
                });
            });
        }
        root
    }
}

fn set_content_live(node: &mut gpui::accesskit::Node, playing: bool) {
    node.set_live(if playing { Live::Off } else { Live::Polite });
}

#[derive(Debug)]
struct PointerGesture {
    origin: Point<Pixels>,
    anchor: Pixels,
    anchor_position: f32,
    position: f32,
    active: bool,
    moved: bool,
    started: Instant,
    velocity: VelocityTracker,
}

#[derive(Debug)]
struct WheelGesture {
    position: f32,
    source: ScrollSource,
    touch_held: bool,
    _settle: Option<Task<()>>,
}

#[derive(Debug, Clone, Copy)]
struct PageTransition {
    from: f32,
    target: f32,
    velocity: f32,
    start: Instant,
}

impl PageTransition {
    fn sample(self, now: Instant, duration: Duration) -> (f32, f32) {
        let seconds = now.saturating_duration_since(self.start).as_secs_f32();
        if seconds >= duration.as_secs_f32() {
            return (self.target, 0.);
        }
        let rate = 9. / duration.as_secs_f32();
        let displacement = self.from - self.target;
        let slope = self.velocity + rate * displacement;
        let decay = (-rate * seconds).exp();
        let offset = displacement + slope * seconds;
        (
            self.target + offset * decay,
            (slope - rate * offset) * decay,
        )
    }
}

struct CarouselPages {
    slides: Vec<(usize, AnyElement)>,
    axis: PaneAxis,
    align: CarouselAlign,
    rtl: bool,
    intrinsic: bool,
    slide_revision: usize,
    per_page: NonZeroUsize,
    active: Range<usize>,
    position: f32,
    moving: bool,
    count: usize,
    looping: bool,
    extent: Rc<Cell<Pixels>>,
    entity: WeakEntity<Carousel>,
}

impl Element for CarouselPages {
    type RequestLayoutState = ();
    type PrepaintState = Vec<usize>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            flex_grow: 1.,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<usize> {
        let axis = self.axis;
        let extent = axis.dimension(bounds.size);
        self.extent.set(extent);
        let fixed = extent / self.per_page.get() as f32;
        let main = if self.intrinsic {
            AvailableSpace::MaxContent
        } else {
            AvailableSpace::Definite(fixed)
        };
        let space = match axis {
            PaneAxis::Horizontal => size(main, AvailableSpace::Definite(bounds.size.height)),
            PaneAxis::Vertical => size(AvailableSpace::Definite(bounds.size.width), main),
        };
        let lengths: Vec<_> = self
            .slides
            .iter_mut()
            .map(|(_, slide)| {
                let measured = axis.dimension(slide.layout_as_root(space, window, cx));
                if self.intrinsic { measured } else { fixed }
            })
            .collect();
        let mut position = self.position;
        let mut count = self.count;
        let pages = if self.intrinsic {
            let pages = fit_pages(&lengths, extent);
            count = pages.len();
            let page = pages
                .iter()
                .position(|range| range.contains(&self.active.start))
                .unwrap_or_else(|| count.saturating_sub(1));
            if pages.get(page) != Some(&self.active) {
                position = page as f32;
            }
            let entity = self.entity.clone();
            if entity
                .upgrade()
                .is_some_and(|entity| entity.read(cx).auto_pages.as_ref() != Some(&pages))
            {
                let measured_pages = pages.clone();
                let slide_revision = self.slide_revision;
                window.on_next_frame(move |_, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        if this.slide_revision == slide_revision {
                            this.update_auto_pages(measured_pages, cx);
                        }
                    });
                });
            }
            Some(pages)
        } else {
            None
        };

        let mut visible = Vec::new();
        let mut slot = 0;
        for page in 0..count {
            let range = pages.as_ref().map_or_else(
                || page * self.per_page.get()..(page + 1) * self.per_page.get(),
                |pages| pages[page].clone(),
            );
            let first = slot;
            while slot < self.slides.len() && range.contains(&self.slides[slot].0) {
                slot += 1;
            }
            let offset = page_offset(page, position, count, self.looping);
            if offset.abs() > 1. || (!self.moving && offset != 0.) {
                continue;
            }
            if first == slot {
                continue;
            }
            let spare = extent - lengths[first..slot].iter().copied().sum::<Pixels>();
            let mut start = extent * offset
                + match self.align {
                    CarouselAlign::Start => px(0.),
                    CarouselAlign::Center => spare / 2.,
                    CarouselAlign::End => spare,
                };
            for index in first..slot {
                let translation = match axis {
                    PaneAxis::Horizontal if self.rtl => {
                        point(extent - start - lengths[index], px(0.))
                    }
                    PaneAxis::Horizontal => point(start, px(0.)),
                    PaneAxis::Vertical => point(px(0.), start),
                };
                self.slides[index]
                    .1
                    .prepaint_at(bounds.origin + translation, window, cx);
                visible.push(index);
                start += lengths[index];
            }
        }
        visible
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        visible: &mut Vec<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for &index in visible.iter() {
            self.slides[index].1.paint(window, cx);
        }
    }
}

fn page_offset(page: usize, position: f32, count: usize, looping: bool) -> f32 {
    let offset = page as f32 - position;
    if looping && count > 1 {
        let count = count as f32;
        offset - (offset / count).round() * count
    } else {
        offset
    }
}

fn fit_pages(lengths: &[Pixels], extent: Pixels) -> Vec<Range<usize>> {
    let mut pages = Vec::new();
    let mut start = 0;
    let mut used = px(0.);
    for (index, &length) in lengths.iter().enumerate() {
        if index > start && used + length > extent + px(0.5) {
            pages.push(start..index);
            start = index;
            used = px(0.);
        }
        used += length;
    }
    if start < lengths.len() {
        pages.push(start..lengths.len());
    }
    pages
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "panes")))]
mod tests {
    use super::*;
    use gpui::{Modifiers, ScrollDelta, TestAppContext};
    use std::{cell::Cell, rc::Rc};

    fn press_enter(cx: &mut gpui::VisualTestContext) {
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
    }

    fn three_slides(cx: &mut Context<Carousel>) -> Carousel {
        let slides =
            ["A", "B", "C"].map(|label| CarouselSlide::new(label, PaneContent::new(|_, _| div())));
        Carousel::new("Slides", PaneAxis::Horizontal, slides.into(), cx)
    }

    #[gpui::test]
    fn carousel_agent_actions_and_rotation_follow_page_lifecycle(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.update(|window, _| window.activate_window());
        cx.simulate_mouse_move(point(px(-1.), px(-1.)), None, Modifiers::default());
        view.update(cx, |view, cx| {
            assert_eq!(view.inspect().properties["canPrevious"], false);
            assert_eq!(view.inspect().properties["canNext"], true);
            assert!(view.apply("setPage", &[json!(1.5)], cx).is_err());
            assert_eq!(view.page(), 0);
            view.apply("setPage", &[json!(2)], cx).unwrap();
            assert_eq!(view.inspect().properties["canPrevious"], true);
            assert_eq!(view.inspect().properties["canNext"], false);
            view.apply("previous", &[], cx).unwrap();
            assert_eq!(view.inspect().value, 1);
            view.set_page_change_guard(|_| false);
            for direction in ["next", "previous"] {
                assert!(view.apply(direction, &[], cx).is_err());
            }
            assert_eq!(view.inspect().value, 1);
            view.clear_page_change_guard();
            view.set_interval(Duration::from_secs(1), cx);
            view.apply("play", &[], cx).unwrap();
            assert_eq!(view.inspect().properties["playing"], true);
            view.set_slides(three_slides(cx).slides.into_iter().take(1).collect(), cx);
            assert_eq!(view.page(), 0);
            assert!(view.autoplay.is_none());
        });
        clock.advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        cx.simulate_mouse_move(point(px(-1.), px(-1.)), None, Modifiers::default());
        view.update(cx, |view, cx| view.set_slides(three_slides(cx).slides, cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(
                view.autoplay.is_some(),
                "playing={}, hovered={}, inactive={}, hidden={}, pages={}",
                view.playing,
                view.hovered,
                view.inactive,
                view.hidden,
                view.page_count()
            );
        });
        cx.run_until_parked();
        cx.deactivate_window();
        view.read_with(cx, |view, _| {
            assert!(view.inactive);
            assert!(view.autoplay.is_none());
        });
        clock.advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        cx.simulate_visibility_change(gpui::WindowVisibility::Hidden);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        clock.advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        cx.simulate_visibility_change(gpui::WindowVisibility::Visible);
        cx.run_until_parked();
        cx.simulate_mouse_move(point(px(-1.), px(-1.)), None, Modifiers::default());
        view.read_with(cx, |view, _| {
            assert!(
                view.autoplay.is_some(),
                "playing={}, hovered={}, inactive={}, hidden={}",
                view.playing,
                view.hovered,
                view.inactive,
                view.hidden
            );
        });
        clock.advance_clock(Duration::from_millis(1001));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert_eq!(view.page(), 1);
            view.apply("pause", &[], cx).unwrap();
            assert_eq!(view.inspect().properties["playing"], false);
        });
    }

    #[gpui::test]
    fn pointer_ownership_prevents_autoplay_outside_slide(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        view.update(cx, |view, cx| {
            view.set_interval(Duration::from_secs(1), cx);
            view.set_playing(true, cx);
            view.pointer_down(point(px(100.), px(30.)), cx);
            view.hovered = false;
            view.refresh_rotation(cx);
            assert!(view.gesture.is_some());
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_secs(3));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert!(view.gesture.is_some());
            assert!(view.autoplay.is_none());
            view.finish_pointer(true, cx);
            assert!(view.autoplay.is_some());
        });
    }

    #[gpui::test]
    fn rotation_resumes_after_both_pauses_with_time_left(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.simulate_mouse_move(point(px(-1.), px(-1.)), None, Modifiers::default());
        let advance = |cx: &mut gpui::VisualTestContext, millis| {
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(millis));
            cx.run_until_parked();
        };
        view.update(cx, |view, cx| {
            view.set_interval(Duration::from_secs(1), cx);
            view.set_playing(true, cx);
        });
        advance(cx, 600);
        cx.simulate_mouse_move(point(px(40.), px(40.)), None, Modifiers::default());
        view.update(cx, |view, cx| {
            view.inactive = true;
            view.refresh_rotation(cx);
        });
        cx.simulate_mouse_move(point(px(-1.), px(-1.)), None, Modifiers::default());
        advance(cx, 5000);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        view.update(cx, |view, cx| {
            view.inactive = false;
            view.refresh_rotation(cx);
        });
        view.read_with(cx, |view, _| {
            assert!(
                view.autoplay.is_some(),
                "playing {}, hovered {}, inactive {}",
                view.playing,
                view.hovered,
                view.inactive
            );
            assert_eq!(view.remaining, Duration::from_millis(400));
        });
        advance(cx, 399);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        advance(cx, 1);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
        advance(cx, 1000);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 2);
        view.update(cx, |view, cx| view.set_playing(false, cx));
        advance(cx, 3000);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 2);
    }

    #[gpui::test]
    fn navigation_guard_preserves_page_and_controller_navigation_resets_rotation(
        app: &mut TestAppContext,
    ) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.simulate_mouse_move(point(px(-1.), px(-1.)), None, Modifiers::default());
        let advance = |cx: &mut gpui::VisualTestContext, millis| {
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(millis));
            cx.run_until_parked();
        };
        view.update(cx, |view, cx| {
            assert!(!view.can_previous());
            assert!(view.can_next());
            view.set_page_change_guard(|_| false);
            view.go_to(2, cx);
            assert_eq!(view.page(), 0);
            view.clear_page_change_guard();
            view.set_interval(Duration::from_secs(1), cx);
            view.set_playing(true, cx);
        });
        advance(cx, 900);
        view.update(cx, |view, cx| {
            view.next(cx);
            assert!(view.can_previous());
            assert!(view.is_playing());
        });
        view.read_with(cx, |view, _| {
            assert!(
                view.autoplay.is_some(),
                "playing {}, hovered {}, inactive {}",
                view.playing,
                view.hovered,
                view.inactive
            );
            assert_eq!(view.deadline.unwrap() - clock.now(), Duration::from_secs(1));
        });
        advance(cx, 999);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
        advance(cx, 1);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 2);
    }

    #[gpui::test]
    fn rtl_keyboard_uses_physical_arrows_and_stops_rotation(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        view.update(cx, |view, cx| view.set_rtl(true, cx));
        cx.update(|window, app| {
            view.read(app).focus_handle(app).focus(window, app);
            window.draw(app).clear(app);
        });
        view.update(cx, |view, cx| view.set_playing(true, cx));
        cx.simulate_keystrokes("left");
        view.read_with(cx, |view, _| {
            assert_eq!(view.page(), 1);
            assert!(!view.is_playing());
        });
        cx.simulate_keystrokes("right");
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
    }

    #[gpui::test]
    fn indicators_expose_selected_tabs_and_follow_keyboard_focus(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.simulate_accessibility_activation();
        cx.update(|window, app| {
            window.draw(app).clear(app);
            let indicator = view.read(app).indicator_focus[0].clone();
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("Region") && tree.contains("\"role_description\": \"carousel\""));
            assert!(tree.contains("Group") && tree.contains("\"role_description\": \"slide\""));
            let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            for (page, selected) in [(1, true), (2, false), (3, false)] {
                let node = nodes
                    .values()
                    .find(|node| node["aria"]["label"] == format!("Page {page} of 3"))
                    .unwrap();
                assert_eq!(node["aria"]["role"], "Tab");
                assert_eq!(node["aria"]["selected"], selected);
            }
            view.read(app).next_focus.clone().focus(window, app);
            window.focus_next(app); // Rotation control.
            window.focus_next(app); // Selected indicator.
            assert!(indicator.is_focused(window));
        });
        cx.simulate_keystrokes("right");
        cx.update(|window, app| {
            let view = view.read(app);
            assert_eq!(view.page(), 1);
            assert!(view.indicator_focus[1].is_focused(window));
        });
        for (key, expected) in [("up", 0), ("left", 2), ("down", 0)] {
            cx.simulate_keystrokes(key);
            cx.update(|window, app| {
                let view = view.read(app);
                assert_eq!(view.page(), expected);
                assert!(view.indicator_focus[expected].is_focused(window));
            });
        }
    }

    #[gpui::test]
    fn carousel_controller_and_controls_report_matching_reasons(app: &mut TestAppContext) {
        use CarouselChangeReason::{Imperative, NextPress, PreviousPress};
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        let page = Rc::new(Cell::new(None));
        let playing = Rc::new(Cell::new(None));
        let _subscriptions = view.update(cx, |_, cx| {
            let observed_page = page.clone();
            let observed_playing = playing.clone();
            [
                cx.subscribe(
                    &view,
                    move |_, _, event: &CarouselPageChangedWithReason, _| {
                        observed_page.set(Some((event.page, event.reason)));
                    },
                ),
                cx.subscribe(&view, move |_, _, event: &CarouselPlayingChanged, _| {
                    observed_playing.set(Some((event.playing, event.reason)));
                }),
            ]
        });
        view.update(cx, |view, cx| {
            view.set_playing(true, cx);
            view.next(cx);
            assert!(view.is_playing());
        });
        assert_eq!(page.get(), Some((1, Imperative)));
        cx.update(|window, app| {
            view.read(app).next_focus.clone().focus(window, app);
            window.draw(app).clear(app);
        });
        press_enter(cx);
        assert_eq!(page.get(), Some((2, NextPress)));
        assert_eq!(playing.get(), Some((false, NextPress)));

        view.update(cx, |view, cx| {
            assert!(view.previous_with_reason(PreviousPress, cx));
        });
        assert_eq!(page.get(), Some((1, PreviousPress)));
        view.update(cx, |view, cx| {
            assert!(view.previous_with_reason(PreviousPress, cx));
            assert!(!view.previous_with_reason(Imperative, cx));
        });
        assert_eq!(page.get(), Some((0, PreviousPress)));
    }

    #[gpui::test]
    fn carousel_unavailable_control_stays_in_tab_order(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.simulate_accessibility_activation();
        cx.update(|window, app| {
            view.read(app).focus_handle(app).focus(window, app);
            window.draw(app).clear(app);
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("Unavailable"));
            window.focus_next(app);
            assert!(view.read(app).previous_focus.is_focused(window));
        });
        press_enter(cx);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        cx.update(|window, app| {
            window.focus_next(app);
            assert!(view.read(app).next_focus.is_focused(window));
        });
        press_enter(cx);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
    }

    #[gpui::test]
    fn carousel_live_region_is_polite_only_outside_rotation(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.simulate_accessibility_activation();
        let tree = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, app| {
                window.draw(app).clear(app);
                window.debug_a11y_tree_json().unwrap()
            })
        };
        let mut content = gpui::accesskit::Node::new(Role::Group);
        for (playing, expected) in [
            (false, Live::Polite),
            (true, Live::Off),
            (false, Live::Polite),
        ] {
            view.update(cx, |view, cx| view.set_playing(playing, cx));
            assert!(tree(cx).contains("carousel-content"));
            view.read_with(cx, |view, _| {
                set_content_live(&mut content, view.is_playing())
            });
            assert_eq!(content.live(), Some(expected));
        }
    }

    #[test]
    fn oversized_slides_get_their_own_page() {
        let widths = [40., 60.4, 120., 35., 45.].map(px);
        assert_eq!(fit_pages(&widths, px(100.)), [0..2, 2..3, 3..5]);
    }

    #[gpui::test]
    fn intrinsic_layout_groups_by_width_and_animates_navigation(app: &mut TestAppContext) {
        let clock = app.executor();
        let origin = Rc::new(Cell::new(px(0.)));
        let observed = origin.clone();
        let (view, cx) = app.add_window_view(|_, cx| {
            let slides = [0.4, 0.45, 0.65, 0.3]
                .into_iter()
                .enumerate()
                .map(|(index, fraction)| {
                    let observed = observed.clone();
                    CarouselSlide::new(
                        format!("Slide {}", index + 1),
                        PaneContent::new(move |window, _| {
                            let origin = observed.clone();
                            let width = window.viewport_size().width * fraction;
                            div().w(width).h_full().relative().child(
                                canvas(
                                    move |bounds, _, _| {
                                        if index == 2 {
                                            origin.set(bounds.origin.x);
                                        }
                                    },
                                    |_, (), _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                        }),
                    )
                })
                .collect();
            let mut carousel = Carousel::new("Slides", PaneAxis::Horizontal, slides, cx);
            carousel.set_intrinsic_grouping(cx);
            carousel
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
            window.simulate_next_frame(app);
        });
        assert_eq!(view.read_with(cx, |view, _| view.page_count()), 2);
        view.update(cx, |view, cx| view.next(cx));
        cx.update(|window, app| window.draw(app).clear(app));
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
        assert!(origin.get() > px(0.));
        clock.advance_clock(Duration::from_millis(250));
        cx.update(|window, app| {
            window.simulate_next_frame(app);
            window.draw(app).clear(app);
        });
        assert_eq!(origin.get(), px(0.));
    }

    #[gpui::test]
    fn selecting_slide_text_does_not_drag_the_carousel(app: &mut TestAppContext) {
        use gpui::AppContext;
        let (view, cx) = app.add_window_view(|window, cx| {
            let field = cx.new(|cx| {
                crate::text::TextInput::new("Name", window, cx)
                    .with_default_value("Choose this text")
            });
            let first = CarouselSlide::new(
                "A",
                PaneContent::new(move |_, _| {
                    div()
                        .debug_selector(|| "slide-field".into())
                        .child(field.clone())
                }),
            );
            let second = CarouselSlide::new("B", PaneContent::new(|_, _| div()));
            Carousel::new("Slides", PaneAxis::Horizontal, vec![first, second], cx)
        });
        let bounds = cx.debug_bounds("slide-field").unwrap();
        let start = bounds.origin + gpui::point(px(90.), px(10.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(
            start - gpui::point(px(70.), px(0.)),
            MouseButton::Left,
            Default::default(),
        );
        assert!(view.read_with(cx, |view, _| view.gesture.is_none()));
    }

    #[gpui::test]
    fn pointer_drag_tracks_the_axis_and_only_selects_on_release(app: &mut TestAppContext) {
        let clock = app.executor();
        for axis in [PaneAxis::Horizontal, PaneAxis::Vertical] {
            let painted = Rc::new(Cell::new(px(0.)));
            let (view, cx) = app.add_window_view(|_, cx| {
                let slides = ["A", "B", "C"].map(|label| {
                    let painted = painted.clone();
                    CarouselSlide::new(
                        label,
                        PaneContent::new(move |_, _| {
                            let painted = painted.clone();
                            canvas(
                                move |bounds, _, _| {
                                    if label == "A" {
                                        painted.set(axis.coordinate(bounds.origin));
                                    }
                                },
                                |_, (), _, _| {},
                            )
                            .size_full()
                        }),
                    )
                });
                Carousel::new("Slides", axis, slides.into(), cx)
            });
            let changed = Rc::new(Cell::new(None));
            let _sub = view.update(cx, |_, cx| {
                let changed = changed.clone();
                cx.subscribe(
                    &view,
                    move |_, _, event: &CarouselPageChangedWithReason, _| {
                        changed.set(Some((event.page, event.reason)));
                    },
                )
            });
            let draw = |cx: &mut gpui::VisualTestContext| {
                cx.update(|window, app| window.draw(app).clear(app));
            };
            draw(cx);
            let start = point(px(90.), px(90.));
            let position = |along, across| match axis {
                PaneAxis::Horizontal => point(px(along), px(across)),
                PaneAxis::Vertical => point(px(across), px(along)),
            };
            let press = |cx: &mut gpui::VisualTestContext| {
                cx.simulate_event(MouseDownEvent {
                    position: start,
                    ..Default::default()
                });
            };
            let drag = |cx: &mut gpui::VisualTestContext, position| {
                cx.simulate_event(MouseMoveEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                });
            };
            let release = |cx: &mut gpui::VisualTestContext, position| {
                cx.simulate_event(MouseUpEvent {
                    position,
                    ..Default::default()
                });
            };
            press(cx);
            drag(cx, position(89., 50.));
            drag(cx, position(20., 50.));
            release(cx, position(20., 50.));
            assert_eq!(changed.get(), None);
            assert_eq!(painted.get(), px(0.));

            press(cx);
            clock.advance_clock(Duration::from_millis(20));
            drag(cx, position(70., 90.));
            draw(cx);
            assert!((painted.get() - px(-16.)).abs() < px(0.01));
            assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
            assert_eq!(changed.get(), None);
            release(cx, position(70., 90.));
            assert_eq!(changed.get(), Some((1, CarouselChangeReason::Swipe)));
            assert_eq!(view.read_with(cx, |view, _| view.page()), 1);

            clock.advance_clock(Duration::from_millis(20));
            draw(cx);
            let before = painted.get();
            press(cx);
            clock.advance_clock(Duration::from_millis(50));
            draw(cx);
            assert!((painted.get() - before).abs() < px(0.01));
            drag(cx, position(100., 90.));
            draw(cx);
            let (caught, extent) = view.read_with(cx, |view, _| {
                (
                    view.gesture.as_ref().map(|gesture| gesture.position),
                    view.extent.get(),
                )
            });
            assert!(
                (painted.get() - before - px(10.)).abs() < px(0.01),
                "before {before:?}, after {:?}, position {caught:?}, extent {extent:?}",
                painted.get()
            );
            cx.simulate_event(MouseMoveEvent {
                position: position(100., 90.),
                ..Default::default()
            });
            assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
            clock.advance_clock(Duration::from_millis(250));
            draw(cx);
            assert!(view.read_with(cx, |view, _| view.gesture.is_none()));
        }
    }

    #[gpui::test]
    fn cancelled_touch_pan_springs_back_without_selecting_a_page(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| {
            let slides = ["A", "B", "C"]
                .map(|label| CarouselSlide::new(label, PaneContent::new(|_, _| div())));
            Carousel::new("Slides", PaneAxis::Horizontal, slides.into(), cx)
        });
        cx.update(|window, app| window.draw(app).clear(app));
        let extent = view.read_with(cx, |view, _| view.extent.get());
        let send = |cx: &mut gpui::VisualTestContext, x, phase| {
            cx.simulate_event(gpui::TouchEvent {
                id: gpui::TouchId(1),
                phase,
                position: point(x, px(40.)),
                ..Default::default()
            });
        };
        send(cx, extent * 0.9, TouchPhase::Started);
        send(cx, extent * 0.1, TouchPhase::Moved);
        let held = view.read_with(cx, |view, _| view.position(clock.now()).0);
        assert!(held > 0.5);
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |view, _| view.position(clock.now()).0),
            held
        );
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        send(cx, extent * 0.1, TouchPhase::Cancelled);
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        clock.advance_clock(Duration::from_millis(250));
        assert_eq!(
            view.read_with(cx, |view, _| view.position(clock.now()).0),
            0.
        );
    }

    #[gpui::test]
    fn wheel_snaps_after_the_last_event_and_releases_a_caught_edge(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| three_slides(cx));
        cx.update(|window, app| window.draw(app).clear(app));
        let width = view.read_with(cx, |view, _| view.extent.get());
        let wheel = |cx: &mut gpui::VisualTestContext, delta| {
            cx.simulate_event(ScrollEvent {
                position: point(px(40.), px(40.)),
                delta: ScrollDelta::Pixels(point(delta, px(0.))),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            });
        };
        let advance = |cx: &mut gpui::VisualTestContext, millis| {
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(millis));
            cx.run_until_parked();
        };
        wheel(cx, -width * 0.4);
        advance(cx, 60);
        wheel(cx, -width * 0.2);
        advance(cx, 119);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        advance(cx, 1);
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);

        view.update(cx, |view, cx| view.go_to(2, cx));
        advance(cx, 20);
        wheel(cx, -width * 3.);
        assert_eq!(
            view.read_with(cx, |view, _| view.position(clock.now()).0),
            2.
        );
        advance(cx, 120);
        view.read_with(cx, |view, _| {
            assert!(view.wheel.is_none());
            assert_eq!(view.position(clock.now()).0, 2.);
        });
    }

    #[gpui::test]
    fn wheel_catches_only_the_matching_carousel_axis(app: &mut TestAppContext) {
        let clock = app.executor();
        for (axis, shift) in [
            (PaneAxis::Horizontal, false),
            (PaneAxis::Horizontal, true),
            (PaneAxis::Vertical, false),
        ] {
            let origin = Rc::new(Cell::new(px(0.)));
            let observed = origin.clone();
            let (view, cx) = app.add_window_view(|_, cx| {
                let slides = ["A", "B", "C"].map(|label| {
                    let observed = observed.clone();
                    CarouselSlide::new(
                        label,
                        PaneContent::new(move |_, _| {
                            let observed = observed.clone();
                            canvas(
                                move |bounds, _, _| {
                                    if label == "B" {
                                        observed.set(axis.coordinate(bounds.origin));
                                    }
                                },
                                |_, (), _, _| {},
                            )
                            .size_full()
                        }),
                    )
                });
                Carousel::new("Slides", axis, slides.into(), cx)
            });
            view.update(cx, |carousel, cx| carousel.go_to(1, cx));
            let draw = |cx: &mut gpui::VisualTestContext| {
                cx.update(|window, cx| {
                    window.simulate_next_frame(cx);
                    window.draw(cx).clear(cx);
                })
            };
            draw(cx);
            clock.advance_clock(Duration::from_millis(50));
            draw(cx);
            let before = origin.get();
            assert!(before > px(0.));
            let send = |cx: &mut gpui::VisualTestContext, delta, shift| {
                cx.simulate_event(ScrollEvent {
                    position: point(px(30.), px(30.)),
                    delta: ScrollDelta::Pixels(delta),
                    modifiers: Modifiers {
                        shift,
                        ..Default::default()
                    },
                    ..Default::default()
                });
            };
            send(cx, point(px(0.), px(-40.)), axis == PaneAxis::Vertical);
            clock.advance_clock(Duration::from_millis(50));
            draw(cx);
            assert!(origin.get() < before);
            let caught = origin.get();
            let delta = if axis == PaneAxis::Horizontal && !shift {
                point(px(-40.), px(0.))
            } else {
                point(px(0.), px(-40.))
            };
            send(cx, delta, shift);
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(50));
            cx.run_until_parked();
            draw(cx);
            assert!((origin.get() - (caught - px(40.))).abs() < px(0.01));
            assert_eq!(view.read_with(cx, |carousel, _| carousel.page()), 1);
            let extent = view.read_with(cx, |carousel, _| carousel.extent.get());
            let delta = delta * (f32::from(extent) * 0.75 / 40.);
            send(cx, delta, shift);
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(119));
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |carousel, _| carousel.page()), 1);
            clock.advance_clock(Duration::from_millis(1));
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |carousel, _| carousel.page()), 2);
        }
    }
}
