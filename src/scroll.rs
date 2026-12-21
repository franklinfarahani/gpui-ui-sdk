//! Axis used to measure a native scroll handle.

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
    pub(crate) fn component(self, point: Point<Pixels>) -> Pixels {
        match self {
            Self::Vertical => point.y,
            Self::Horizontal => point.x,
        }
    }

    pub(crate) fn extent(self, bounds: Bounds<Pixels>) -> f64 {
        match self {
            Self::Vertical => f32::from(bounds.size.height).into(),
            Self::Horizontal => f32::from(bounds.size.width).into(),
        }
    }

    pub(crate) fn offset(self, handle: &ScrollHandle) -> f64 {
        f64::from(-f32::from(self.component(handle.offset())))
    }

    pub(crate) fn write(self, handle: &ScrollHandle, offset: f64) {
        let mut point = handle.offset();
        let value = px(-(offset as f32));
        match self {
            Self::Vertical => point.y = value,
            Self::Horizontal => point.x = value,
        }
        handle.set_offset(point);
    }
}
