use super::manipulation_pads::{Mode, pad};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    pad(
        window,
        cx,
        "move-group",
        Mode::Move {
            step: 20.0,
            scale: 1.0,
        },
    )
}
