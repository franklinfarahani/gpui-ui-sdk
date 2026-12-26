//! Mounted GPUI fixtures for the public cell range and grid navigation behaviors.

mod native;
#[cfg(all(debug_assertions, any(not(sdk_focus), sdk_focus = "selection")))]
pub(crate) use native::CellRangeGrid;
