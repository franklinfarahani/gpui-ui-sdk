//! Layout and interaction state for a native UI adapter.

use std::ops::Range;

/// A point or displacement on two axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Horizontal coordinate.
    pub x: f64,
    /// Vertical coordinate.
    pub y: f64,
}

impl Point {
    pub(crate) fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Alignment for an explicit scroll to a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAlign {
    /// Move the minimum distance to reveal the row or fill the viewport with it.
    #[default]
    Auto,
    /// Align the row's starting edge with the viewport's starting edge.
    Start,
    /// Center the row in the viewport.
    Center,
    /// Align the row's ending edge with the viewport's ending edge.
    End,
}

/// A fixed-row virtualizer for a single scroll axis.
#[derive(Clone, Debug)]
pub struct Virtualizer {
    count: usize,
    row_size: f64,
    viewport_size: f64,
    overscan: usize,
    offset: f64,
}

impl Virtualizer {
    /// Creates a virtualizer at offset zero. The row size must be positive,
    /// the viewport size nonnegative, and the content size finite.
    #[must_use]
    pub fn new(count: usize, row_size: f64, viewport_size: f64, overscan: usize) -> Option<Self> {
        if !row_size.is_finite()
            || row_size <= 0.0
            || !viewport_size.is_finite()
            || viewport_size < 0.0
            || !(row_size * count as f64).is_finite()
        {
            return None;
        }
        Some(Self {
            count,
            row_size,
            viewport_size,
            overscan,
            offset: 0.0,
        })
    }

    /// Total scrollable content extent in pixels, including rows outside the window.
    #[must_use]
    pub fn content_size(&self) -> f64 {
        self.count as f64 * self.row_size
    }

    /// Current scroll offset in pixels.
    #[must_use]
    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// Sets the offset, clamped to the scrollable extent. Returns whether it changed.
    pub fn set_offset(&mut self, offset: f64) -> bool {
        if !offset.is_finite() {
            return false;
        }
        let next = offset.clamp(0.0, (self.content_size() - self.viewport_size).max(0.0));
        let changed = self.offset != next;
        self.offset = next;
        changed
    }

    /// Updates the viewport extent and reclamps the current offset.
    /// Returns whether the supplied extent was valid.
    pub fn set_viewport_size(&mut self, size: f64) -> bool {
        if !size.is_finite() || size < 0.0 {
            return false;
        }
        self.viewport_size = size;
        self.set_offset(self.offset);
        true
    }

    /// The half-open render window, including overscan on each side.
    /// A zero-sized viewport includes its current row, if any.
    #[must_use]
    pub fn window(&self) -> Range<usize> {
        if self.count == 0 {
            return 0..0;
        }
        let first = ((self.offset / self.row_size) as usize).min(self.count - 1);
        let end =
            (((self.offset + self.viewport_size) / self.row_size).ceil() as usize).max(first + 1);
        first.saturating_sub(self.overscan)..end.saturating_add(self.overscan).min(self.count)
    }

    /// The row's position in content pixels, or `None` for an invalid index.
    #[must_use]
    pub fn row_start(&self, index: usize) -> Option<f64> {
        (index < self.count).then_some(index as f64 * self.row_size)
    }

    /// Scrolls to a row and returns whether the offset changed.
    pub fn scroll_to_row(&mut self, index: usize, align: ScrollAlign) -> bool {
        let Some(start) = self.row_start(index) else {
            return false;
        };
        let end_offset = start + self.row_size - self.viewport_size;
        let target = match align {
            ScrollAlign::Start => start,
            ScrollAlign::Center => start + (self.row_size - self.viewport_size) / 2.0,
            ScrollAlign::End => end_offset,
            ScrollAlign::Auto => self
                .offset
                .clamp(start.min(end_offset), start.max(end_offset)),
        };
        self.set_offset(target)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
mod tests;
