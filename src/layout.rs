//! Layout and interaction state for a native UI adapter.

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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
mod tests;
