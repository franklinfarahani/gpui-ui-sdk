//! Measured scrolling, bottom following, wheel selection, and inline editing.

mod edit;
mod picker;
mod virtualizer;

pub use edit::*;
pub use picker::*;
pub use virtualizer::*;

use gpui::{Bounds, Pixels, Point, ScrollHandle, px};

/// The axis along which a native scroll binding reads sizes and offsets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAxis {
    /// Vertical scrolling.
    #[default]
    Vertical,
    /// Horizontal scrolling.
    Horizontal,
}

impl ScrollAxis {
    fn component(self, point: Point<Pixels>) -> Pixels {
        match self {
            Self::Vertical => point.y,
            Self::Horizontal => point.x,
        }
    }

    fn extent(self, bounds: Bounds<Pixels>) -> f64 {
        match self {
            Self::Vertical => f32::from(bounds.size.height).into(),
            Self::Horizontal => f32::from(bounds.size.width).into(),
        }
    }

    fn offset(self, handle: &ScrollHandle) -> f64 {
        f64::from(-f32::from(self.component(handle.offset())))
    }

    fn write(self, handle: &ScrollHandle, offset: f64) {
        let mut point = handle.offset();
        let value = px(-(offset as f32));
        match self {
            Self::Vertical => point.y = value,
            Self::Horizontal => point.x = value,
        }
        handle.set_offset(point);
    }
}

/// The observable state of a bottom-following scroll area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickToBottomState {
    /// New content is brought into view automatically.
    pub following: bool,
    /// The viewport is within the configured distance of the end.
    pub at_bottom: bool,
    /// Content arrived below the viewport while following was paused.
    pub unseen: bool,
}

/// Tracks bottom following independently from the scroll area rendering it.
#[derive(Clone, Debug)]
pub struct StickToBottom {
    state: StickToBottomState,
    threshold: f64,
    offset: f64,
    extent: f64,
    viewport: f64,
    prepend_distance: Option<f64>,
    has_layout: bool,
}

impl Default for StickToBottom {
    fn default() -> Self {
        Self::new(true, 24.0)
    }
}

impl StickToBottom {
    /// Creates a tracker with the initial follow mode and bottom tolerance.
    #[must_use]
    pub fn new(initial: bool, threshold: f64) -> Self {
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
        }
    }

    /// Returns the current following, bottom, and unseen flags.
    #[must_use]
    pub fn state(&self) -> StickToBottomState {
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
        self.state.following = false;
    }

    /// Records the next extent change as growth above the viewport.
    pub fn prepend(&mut self) {
        self.prepend_distance = Some(self.extent - self.viewport - self.offset);
    }

    /// Resumes following and returns the offset to apply.
    pub fn scroll_to_bottom(&mut self) -> f64 {
        self.state.following = true;
        self.offset = self.end();
        self.update_bottom();
        self.offset
    }

    fn positioned(&mut self, offset: f64) {
        self.offset = offset.clamp(0.0, self.end());
        self.update_bottom();
    }

    /// Observes an offset produced by reader input or an external controller.
    pub fn scrolled(&mut self, offset: f64) {
        if !offset.is_finite() {
            return;
        }
        let previous = self.offset;
        self.positioned(offset);
        if self.offset != previous {
            if self.state.at_bottom {
                self.state.following = true;
            } else if self.offset < previous - 1.0 {
                self.release();
            }
        }
    }

    /// Updates layout and returns the offset to apply. Anchor movement is the
    /// change in content coordinates of the same visible row across layouts.
    pub fn resize(&mut self, extent: f64, viewport: f64, anchor_movement: f64) -> f64 {
        if !extent.is_finite() || !viewport.is_finite() || !anchor_movement.is_finite() {
            return self.offset;
        }
        let change = extent.max(0.0) - self.extent;
        self.extent = extent.max(0.0);
        self.viewport = viewport.max(0.0);
        if change != 0.0
            && let Some(distance) = self.prepend_distance.take()
        {
            self.offset = self.extent - self.viewport - distance;
        } else if self.state.following {
            self.offset = self.end();
        } else {
            self.offset += anchor_movement;
            self.state.unseen |= self.has_layout && change > anchor_movement;
        }
        self.has_layout = true;
        self.offset = self.offset.clamp(0.0, self.end());
        self.update_bottom();
        self.offset
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "scroll")))]
mod tests {
    use super::*;

    #[test]
    fn paused_anchor_can_move_up_while_new_content_arrives_below() {
        let mut log = StickToBottom::default();
        assert_eq!(log.resize(200.0, 50.0, 0.0), 150.0);
        log.scrolled(75.0);
        assert_eq!(log.resize(210.0, 50.0, -15.0), 60.0);
        assert_eq!(
            log.state(),
            StickToBottomState {
                following: false,
                at_bottom: false,
                unseen: true,
            }
        );
        assert_eq!(log.scroll_to_bottom(), 160.0);
        assert!(!log.state().unseen);
    }

    #[test]
    fn prepend_keeps_the_recorded_distance_when_the_viewport_also_resizes() {
        let mut log = StickToBottom::new(false, 0.0);
        log.resize(200.0, 50.0, 0.0);
        log.scrolled(75.0);
        log.prepend();
        assert_eq!(log.resize(240.0, 60.0, 0.0), 105.0);
        assert!(!log.state().unseen);
    }

    #[test]
    fn explicit_prepend_retains_view_without_marking_unseen() {
        let mut log = StickToBottom::new(false, 0.0);
        log.resize(200.0, 50.0, 0.0);
        log.prepend();
        assert_eq!(log.resize(225.0, 50.0, 0.0), 25.0);
        assert!(!log.state().unseen);
    }

    #[test]
    fn reader_can_pause_following_and_resume_after_unseen_growth() {
        let mut log = StickToBottom::default();
        assert_eq!(log.resize(500., 100., 0.), 400.);
        log.scrolled(200.);
        assert_eq!(
            log.state(),
            StickToBottomState {
                following: false,
                at_bottom: false,
                unseen: false
            }
        );
        assert_eq!(log.scroll_to_bottom(), 400.);
        assert!(log.state().following);

        log.release();
        assert_eq!(
            log.state(),
            StickToBottomState {
                following: false,
                at_bottom: true,
                unseen: false
            }
        );
        assert_eq!(log.resize(600., 100., 0.), 400.);
        assert_eq!(
            log.state(),
            StickToBottomState {
                following: false,
                at_bottom: false,
                unseen: true
            }
        );
        log.scrolled(500.);
        assert_eq!(
            log.state(),
            StickToBottomState {
                following: true,
                at_bottom: true,
                unseen: false
            }
        );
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
