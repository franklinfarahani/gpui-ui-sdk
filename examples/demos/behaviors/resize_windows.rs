use super::manipulation_pads::{Mode, pad};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    pad(
        window,
        cx,
        "resize-windows",
        Mode::Resize {
            step: 1.0,
            aspect: false,
        },
    )
}
