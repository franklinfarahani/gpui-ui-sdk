use super::manipulation_pads::{Mode, pad};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    pad(
        window,
        cx,
        "move-seating",
        Mode::Move {
            step: 16.0,
            scale: 1.0,
        },
    )
}
