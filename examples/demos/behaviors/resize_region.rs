use super::manipulation_pads::{Mode, pad};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    pad(
        window,
        cx,
        "resize-region",
        Mode::Resize {
            step: 2.0,
            aspect: false,
        },
    )
}
