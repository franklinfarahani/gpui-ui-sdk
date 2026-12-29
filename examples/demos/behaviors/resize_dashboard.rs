use super::manipulation_pads::{Mode, pad};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    pad(
        window,
        cx,
        "resize-dashboard",
        Mode::Resize {
            step: 16.0,
            aspect: false,
        },
    )
}
