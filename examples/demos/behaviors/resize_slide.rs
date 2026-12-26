use super::manipulation_pads::{Mode, pad};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    pad(
        window,
        cx,
        "resize-slide",
        Mode::Resize {
            step: 4.0,
            aspect: true,
        },
    )
}
