//! Bottom following from `foundation/lists/stick-to-bottom.ts`.
//!
//! Call [`create_stick_to_bottom`], connect the viewport's handle, and report
//! measured layout and reader scrolling. GPUI supplies measurements during
//! layout in place of browser mutation and resize observers.

use super::ScrollBehavior;
use gpui::{App, ScrollHandle, Window, px};
use std::fmt;
use std::rc::{Rc, Weak};
use web_time::Instant;

type Listener = Rc<dyn Fn(StickToBottomState)>;

/// Initial follow mode, end tolerance and change hook.
#[derive(Clone)]
pub struct StickToBottomOptions {
    /// Number of pixels considered near the bottom.
    pub threshold: f64,
    /// Whether to start following.
    pub initial: bool,
    /// Runs after the observable state changes.
    #[doc(alias = "onChange")]
    pub on_change: Option<Listener>,
}

impl Default for StickToBottomOptions {
    fn default() -> Self {
        Self {
            threshold: 24.0,
            initial: true,
            on_change: None,
        }
    }
}

impl fmt::Debug for StickToBottomOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StickToBottomOptions")
            .field("threshold", &self.threshold)
            .field("initial", &self.initial)
            .finish_non_exhaustive()
    }
}

/// Creates a tracker. Connect it to a viewport to apply its calculated scroll offsets.
#[must_use]
#[doc(alias = "createStickToBottom")]
pub fn create_stick_to_bottom(options: StickToBottomOptions) -> StickToBottom {
    let mut tracker = StickToBottom::new(options.initial, options.threshold);
    tracker.on_change = options.on_change;
    tracker
}

impl fmt::Debug for StickToBottom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StickToBottom")
            .field("state", &self.state)
            .field("offset", &self.offset)
            .finish_non_exhaustive()
    }
}

impl StickToBottom {
    /// Binds a viewport. A paused tracker adopts its current position.
    /// Connect `None` when the viewport unmounts.
    pub fn connect(&mut self, handle: Option<ScrollHandle>) {
        self.motion = None;
        self.handle = handle;
        self.prepend_distance = None;
        self.has_layout = false;
        self.extent = 0.;
        self.viewport = 0.;
        self.offset = 0.;
        let Some(handle) = &self.handle else { return };
        self.offset = -f64::from(handle.offset().y);
        let viewport = f64::from(handle.bounds().size.height);
        if viewport > 0. {
            self.resize(viewport + f64::from(handle.max_offset().y), viewport, 0.);
        }
    }

    /// Virtualizer supplies the active axis, measured extent and visible anchor.
    pub(super) fn attach_virtual(&mut self, offset: f64, extent: f64, viewport: f64) -> f64 {
        self.connect(None);
        self.offset = offset;
        self.resize(extent, viewport, 0.)
    }

    /// Observes state changes while the returned callback handle is retained.
    #[must_use]
    pub fn subscribe(&mut self, listener: impl Fn(StickToBottomState) + 'static) -> Listener {
        let listener: Listener = Rc::new(listener);
        self.listeners.push(Rc::downgrade(&listener));
        listener
    }

    fn apply_offset(&self) {
        if let Some(handle) = &self.handle {
            let mut point = handle.offset();
            point.y = px(-(self.offset as f32));
            handle.set_offset(point);
        }
    }

    fn emit(&mut self, previous: StickToBottomState) {
        if self.state == previous {
            return;
        }
        if let Some(on_change) = &self.on_change {
            on_change(self.state);
        }
        self.listeners.retain(|listener| {
            let Some(listener) = listener.upgrade() else {
                return false;
            };
            listener(self.state);
            true
        });
    }
}

/// The observable state of a bottom-following scroll area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickToBottomState {
    /// New content is brought into view automatically.
    pub following: bool,
    /// The viewport is within the configured distance of the end.
    #[doc(alias = "atBottom")]
    pub at_bottom: bool,
    /// Content arrived below the viewport while following was paused.
    pub unseen: bool,
}

struct BottomMotion {
    start: f64,
    started: Option<Instant>,
}

/// Tracks bottom following independently from the scroll area rendering it.
pub struct StickToBottom {
    state: StickToBottomState,
    threshold: f64,
    offset: f64,
    extent: f64,
    viewport: f64,
    prepend_distance: Option<f64>,
    has_layout: bool,
    motion: Option<BottomMotion>,
    on_change: Option<Listener>,
    listeners: Vec<Weak<dyn Fn(StickToBottomState)>>,
    handle: Option<ScrollHandle>,
}

impl Default for StickToBottom {
    fn default() -> Self {
        Self::new(true, 24.0)
    }
}

impl StickToBottom {
    /// Creates a tracker with the initial follow mode and bottom tolerance.
    #[must_use]
    pub(crate) fn new(initial: bool, threshold: f64) -> Self {
        Self {
            state: StickToBottomState {
                following: initial,
                at_bottom: true,
                unseen: false,
            },
            threshold: threshold.max(0.0),
            offset: 0.0,
            extent: 0.0,
            viewport: 0.0,
            prepend_distance: None,
            has_layout: false,
            motion: None,
            on_change: None,
            listeners: vec![],
            handle: None,
        }
    }

    /// Returns the current following, bottom, and unseen flags.
    #[must_use]
    pub fn get(&self) -> StickToBottomState {
        self.state
    }

    fn end(&self) -> f64 {
        (self.extent - self.viewport).max(0.0)
    }

    fn update_bottom(&mut self) {
        self.state.at_bottom = self.end() - self.offset <= self.threshold;
        if self.state.at_bottom {
            self.state.unseen = false;
        }
    }

    /// Stops following without moving the viewport.
    pub fn release(&mut self) {
        let previous = self.state;
        self.motion = None;
        self.state.following = false;
        self.emit(previous);
    }

    /// Records the next extent change as growth above the viewport.
    pub fn prepend(&mut self) {
        // A native scroll can arrive before the owner's scroll callback.
        // The old extent is still authoritative until the next measurement.
        let (offset, viewport) =
            self.handle
                .as_ref()
                .map_or((self.offset, self.viewport), |handle| {
                    let height = f64::from(handle.bounds().size.height);
                    (
                        -f64::from(handle.offset().y),
                        if height > 0. { height } else { self.viewport },
                    )
                });
        self.prepend_distance = Some(self.extent - viewport - offset);
    }

    /// Resumes following and returns the current offset. Auto and Instant jump
    /// immediately. For Smooth, call [`Self::animate`] at the start of render.
    #[doc(alias = "scrollToBottom")]
    pub fn scroll_to_bottom(&mut self, behavior: ScrollBehavior) -> f64 {
        let previous = self.state;
        self.state.following = true;
        self.motion = None;
        let end = self.end();
        let start = self.handle.as_ref().map_or(self.offset, |handle| {
            (-f64::from(handle.offset().y)).clamp(0., end)
        });
        if behavior == ScrollBehavior::Smooth && start < end {
            self.offset = start;
            self.motion = Some(BottomMotion {
                start,
                started: None,
            });
        } else {
            self.offset = end;
            self.apply_offset();
        }
        self.update_bottom();
        self.emit(previous);
        self.offset
    }

    pub(super) fn animating(&self) -> bool {
        self.motion.is_some()
    }

    /// Advances the jump, requests the next GPUI frame and returns the current
    /// offset. Connected handles move automatically. Virtualizer drives this itself.
    pub fn animate(&mut self, window: &Window, cx: &App) -> f64 {
        if self.animating()
            && let Some(handle) = &self.handle
        {
            self.scrolled(-f64::from(handle.offset().y));
        }
        let end = self.end();
        let Some(motion) = &mut self.motion else {
            return self.offset;
        };
        let now = cx.background_executor().now();
        let started = *motion.started.get_or_insert(now);
        let progress = now.saturating_duration_since(started).as_secs_f64() / 0.2;
        let next = if progress >= 1. || cx.reduce_motion() || end <= self.offset {
            self.motion = None;
            end
        } else {
            window.request_animation_frame();
            end + (motion.start - end) * (1. - progress).powi(3)
        };
        self.positioned(next);
        self.apply_offset();
        self.offset
    }

    pub(crate) fn positioned(&mut self, offset: f64) {
        let previous = self.state;
        self.offset = offset.clamp(0.0, self.end());
        self.update_bottom();
        self.emit(previous);
    }

    /// Observes an offset produced by reader input or an external controller.
    pub fn scrolled(&mut self, offset: f64) {
        if !offset.is_finite() {
            return;
        }
        if !self.has_layout {
            self.offset = offset.max(0.);
            return;
        }
        // GPUI stores the offset as f32. Ignore the frame we just wrote.
        if self.animating() {
            if offset as f32 == self.offset as f32 {
                return;
            }
            self.motion = None;
        }
        let before = self.state;
        let previous = self.offset;
        self.offset = offset.clamp(0.0, self.end());
        self.update_bottom();
        if self.offset != previous {
            if self.state.at_bottom {
                self.state.following = true;
            } else if self.offset < previous - 1.0 {
                self.state.following = false;
            }
        }
        self.emit(before);
    }

    /// Updates layout and returns the offset to apply. Anchor movement is the
    /// change in content coordinates of the same visible row across layouts.
    pub fn resize(&mut self, extent: f64, viewport: f64, anchor_movement: f64) -> f64 {
        if !extent.is_finite() || !viewport.is_finite() || !anchor_movement.is_finite() {
            return self.offset;
        }
        let previous = self.state;
        let change = extent.max(0.0) - self.extent;
        self.extent = extent.max(0.0);
        self.viewport = viewport.max(0.0);
        if change != 0.0
            && let Some(distance) = self.prepend_distance.take()
        {
            self.motion = None;
            self.offset = self.extent - self.viewport - distance;
        } else if self.state.following {
            if !self.animating() {
                self.offset = self.end();
            }
        } else {
            self.offset += anchor_movement;
            self.state.unseen |= self.has_layout && change > anchor_movement;
        }
        self.has_layout = true;
        self.offset = self.offset.clamp(0.0, self.end());
        self.update_bottom();
        self.apply_offset();
        self.emit(previous);
        self.offset
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;

    #[test]
    fn stick_to_bottom_observers_receive_only_state_changes() {
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observer = changes.clone();
        let mut tracker = create_stick_to_bottom(StickToBottomOptions::default());
        let subscription = tracker.subscribe(move |state| observer.borrow_mut().push(state));
        tracker.resize(400.0, 100.0, 0.0);
        assert!(changes.borrow().is_empty());
        tracker.scrolled(80.0);
        assert_eq!(changes.borrow().last(), Some(&tracker.get()));
        assert_eq!(changes.borrow().len(), 1);
        tracker.scrolled(70.0);
        assert_eq!(changes.borrow().len(), 1);
        drop(subscription);
        tracker.scroll_to_bottom(ScrollBehavior::Auto);
        assert_eq!(changes.borrow().len(), 1);
    }

    #[test]
    fn paused_anchor_can_move_up_while_new_content_arrives_below() {
        let mut log = StickToBottom::default();
        assert_eq!(log.resize(200.0, 50.0, 0.0), 150.0);
        log.scrolled(75.0);
        assert_eq!(log.resize(210.0, 50.0, -15.0), 60.0);
        assert_eq!(
            log.get(),
            StickToBottomState {
                following: false,
                at_bottom: false,
                unseen: true,
            }
        );
        assert_eq!(log.scroll_to_bottom(ScrollBehavior::Auto), 160.0);
        assert!(!log.get().unseen);
    }

    #[test]
    fn prepend_keeps_the_recorded_distance_when_the_viewport_also_resizes() {
        let mut log = StickToBottom::new(false, 0.0);
        log.resize(200.0, 50.0, 0.0);
        log.scrolled(75.0);
        log.prepend();
        assert_eq!(log.resize(240.0, 60.0, 0.0), 105.0);
        assert!(!log.get().unseen);
    }

    #[test]
    fn explicit_prepend_retains_view_without_marking_unseen() {
        let mut log = StickToBottom::new(false, 0.0);
        log.resize(200.0, 50.0, 0.0);
        log.prepend();
        assert_eq!(log.resize(225.0, 50.0, 0.0), 25.0);
        assert!(!log.get().unseen);
    }

    #[test]
    fn reader_can_pause_following_and_resume_after_unseen_growth() {
        let mut log = StickToBottom::default();
        assert_eq!(log.resize(500., 100., 0.), 400.);
        log.scrolled(200.);
        assert_eq!(
            log.get(),
            StickToBottomState {
                following: false,
                at_bottom: false,
                unseen: false
            }
        );
        assert_eq!(log.scroll_to_bottom(ScrollBehavior::Auto), 400.);
        assert!(log.get().following);

        log.release();
        assert_eq!(
            log.get(),
            StickToBottomState {
                following: false,
                at_bottom: true,
                unseen: false
            }
        );
        assert_eq!(log.resize(600., 100., 0.), 400.);
        assert_eq!(
            log.get(),
            StickToBottomState {
                following: false,
                at_bottom: false,
                unseen: true
            }
        );
        log.scrolled(500.);
        assert_eq!(
            log.get(),
            StickToBottomState {
                following: true,
                at_bottom: true,
                unseen: false
            }
        );
    }

    #[test]
    fn prepend_after_row_insertion_keeps_the_old_first_visible_row() {
        let mut log = StickToBottom::new(false, 0.);
        let mut rows: Vec<_> = (0..10).collect();
        log.resize(rows.len() as f64 * 50., 100., 0.);
        log.scrolled(200.);
        let first_visible = rows[4];

        rows.splice(..0, [-3, -2, -1]);
        log.prepend();
        let offset = log.resize(rows.len() as f64 * 50., 100., 0.);
        let row_index = rows.iter().position(|row| *row == first_visible).unwrap();
        assert_eq!(row_index as f64 * 50. - offset, 0.);
        assert!(!log.get().unseen);

        rows.push(10);
        let offset = log.resize(rows.len() as f64 * 50., 100., 0.);
        assert_eq!(row_index as f64 * 50. - offset, 0.);
        assert!(log.get().unseen);
    }

    #[gpui::test]
    fn smooth_follow_tracks_growth_and_stops_on_reader_input(cx: &mut gpui::TestAppContext) {
        use gpui::{Context, IntoElement, Render};
        use std::time::Duration;

        struct Log(StickToBottom);
        impl Render for Log {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                self.0.animate(window, cx);
                gpui::Empty
            }
        }
        let handle = ScrollHandle::new();
        let mut log = create_stick_to_bottom(StickToBottomOptions {
            initial: false,
            ..Default::default()
        });
        log.connect(Some(handle.clone()));
        log.resize(500., 100., 0.);
        log.scroll_to_bottom(ScrollBehavior::Smooth);
        assert!(log.get().following);
        assert!(!log.get().at_bottom);
        assert_eq!(handle.offset().y, px(0.));
        let (view, visual) = cx.add_window_view(|_, _| Log(log));
        visual.run_until_parked();
        let frame = |visual: &mut gpui::VisualTestContext, ms| {
            visual.executor().advance_clock(Duration::from_millis(ms));
            visual.update(|window, cx| window.draw(cx).clear(cx));
            visual.run_until_parked();
            -f64::from(handle.offset().y)
        };
        let midway = frame(visual, 100);
        assert!((1.0..400.).contains(&midway));
        view.update(visual, |Log(log), _| {
            log.scrolled(midway);
            assert_eq!(log.resize(610., 100., 0.), midway);
        });
        assert_eq!(frame(visual, 100), 510.);
        view.update(visual, |Log(log), cx| {
            assert!(log.get().at_bottom);
            handle.set_offset(gpui::point(px(0.), px(-100.)));
            log.scrolled(100.);
            log.scroll_to_bottom(ScrollBehavior::Smooth);
            cx.notify();
        });
        visual.run_until_parked();
        assert!((175.0..510.).contains(&frame(visual, 100)));
        handle.set_offset(gpui::point(px(0.), px(-175.)));
        assert_eq!(frame(visual, 200), 175.);
        view.update(visual, |Log(log), cx| {
            assert!(!log.get().following);
            assert_eq!(log.resize(710., 100., 0.), 175.);
            assert!(log.get().unseen);
            cx.set_reduce_motion(true);
            log.scroll_to_bottom(ScrollBehavior::Smooth);
            cx.notify();
        });
        assert_eq!(frame(visual, 0), 610.);
        view.read_with(visual, |Log(log), _| assert!(!log.get().unseen));
    }

    #[gpui::test]
    fn mounted_connect_reads_current_scroll_bounds_and_resume_moves_to_the_end(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{
            Context, InteractiveElement, IntoElement, ParentElement, Render,
            StatefulInteractiveElement, Styled, Window, div,
        };

        struct Log(ScrollHandle);
        impl Render for Log {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("log")
                    .h(px(100.))
                    .w(px(200.))
                    .overflow_y_scroll()
                    .track_scroll(&self.0)
                    .child(div().h(px(500.)).flex_none())
            }
        }
        let handle = ScrollHandle::new();
        let (_, visual) = cx.add_window_view(|_, _| Log(handle.clone()));
        visual.run_until_parked();
        let mut log = create_stick_to_bottom(StickToBottomOptions::default());
        log.connect(Some(handle.clone()));
        assert_eq!(handle.offset().y, px(-400.));
        log.release();
        handle.set_offset(gpui::point(px(0.), px(-200.)));
        log.scrolled(200.);
        assert!(!log.get().following);
        assert!(!log.get().at_bottom);
        log.scroll_to_bottom(ScrollBehavior::Auto);
        assert!(log.get().following);
        assert_eq!(handle.offset().y, px(-400.));
    }

    #[test]
    fn reconnect_does_not_use_the_previous_viewports_extent_before_layout() {
        let mut log = create_stick_to_bottom(StickToBottomOptions::default());
        log.resize(500., 100., 0.);
        log.connect(None);
        let next = ScrollHandle::new();
        log.connect(Some(next.clone()));
        log.scroll_to_bottom(ScrollBehavior::Auto);
        assert_eq!(next.offset().y, px(0.));
        assert_eq!(log.resize(150., 100., 0.), 50.);
        assert_eq!(next.offset().y, px(-50.));
    }

    #[test]
    fn connected_prepend_samples_the_handle_before_the_scroll_event() {
        let handle = ScrollHandle::new();
        let mut log = create_stick_to_bottom(StickToBottomOptions {
            initial: false,
            ..Default::default()
        });
        log.connect(Some(handle.clone()));
        log.resize(500., 100., 0.);
        handle.set_offset(gpui::point(px(-8.), px(-100.)));
        log.scrolled(100.);
        handle.set_offset(gpui::point(px(-8.), px(-250.)));
        log.prepend();
        assert_eq!(log.resize(800., 100., 0.), 550.);
        assert_eq!(handle.offset(), gpui::point(px(-8.), px(-550.)));
        assert!(!log.get().following);
        assert!(!log.get().unseen);
    }

    #[test]
    fn paused_connect_preserves_the_reader_position_and_disconnect_drops_the_old_anchor() {
        let mut log = create_stick_to_bottom(StickToBottomOptions {
            initial: false,
            ..Default::default()
        });
        let handle = ScrollHandle::new();
        handle.set_offset(gpui::point(px(0.), px(-125.)));
        log.connect(Some(handle.clone()));
        assert_eq!(handle.offset().y, px(-125.));
        log.scrolled(125.);
        assert_eq!(log.resize(500., 100., 0.), 125.);
        assert!(!log.get().following);
        assert!(!log.get().unseen);
        log.prepend();
        log.connect(None);
        let next = ScrollHandle::new();
        next.set_offset(gpui::point(px(0.), px(-70.)));
        log.connect(Some(next.clone()));
        assert_eq!(log.resize(800., 100., 0.), 70.);
        assert!(!log.get().unseen);
        assert_eq!(handle.offset().y, px(-125.));
        assert_eq!(log.scroll_to_bottom(ScrollBehavior::Auto), 700.);
        assert_eq!(next.offset().y, px(-700.));
    }

    #[test]
    fn prepend_uses_last_measured_extent() {
        for (new_extent, expected) in [(800., 400.), (820., 420.)] {
            let mut log = StickToBottom::new(false, 0.);
            log.resize(500., 100., 0.);
            log.scrolled(100.);
            log.prepend();
            assert_eq!(log.resize(new_extent, 100., 0.), expected);
        }
    }
}
