//! Port of `foundation/focus` from `@ui-sdk/core`.
//!
//! Bind native `FocusHandle`s to a grid or roving group, and route native
//! key events to the group. GPUI uses rendered focus handles and binding
//! guards for DOM elements and cleanup functions. Right-to-left layout is
//! supplied by the caller because GPUI has no computed text direction.
//!
//! A custom roving group can navigate by physical position with
//! `options.r#move = Some(std::rc::Rc::new(spatial_move(None)))`.

mod grid;
mod recovery;
mod roving;
mod spatial;

pub use self::grid::*;
pub use crate::navigation::{GridNavigation, Item, Orientation};
pub use recovery::*;
pub use roving::*;
pub use spatial::*;

/// A zero-based grid location.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct GridCell {
    /// Row index.
    pub row: usize,
    /// Column index.
    pub col: usize,
}

impl GridCell {
    /// Creates a zero-based location.
    #[must_use]
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }
}

// A pending focus move can finish if focus is still on its origin or has
// fallen off the rendered tree. Never pull focus back from another control.
fn fulfill_move(origin: Option<&gpui::FocusHandle>, window: &gpui::Window, cx: &gpui::App) -> bool {
    window.focused(cx).map_or_else(
        || origin.is_none_or(|origin| !origin.is_rendered(window)),
        |active| origin == Some(&active) || !active.is_rendered(window),
    )
}

pub(crate) fn navigation_key(key: &str) -> Option<crate::navigation::NavigationKey> {
    use crate::navigation::NavigationKey::*;
    Some(match key {
        "up" => Up,
        "down" => Down,
        "left" => Left,
        "right" => Right,
        "home" => Home,
        "end" => End,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        _ => return None,
    })
}
