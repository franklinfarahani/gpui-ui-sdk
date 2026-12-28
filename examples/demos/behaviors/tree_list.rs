// Adapted from UI SDK's tree behavior examples (Apache-2.0).
use crate::shared::styles;
use gpui::{Div, div, prelude::*, px};

pub(super) fn panel() -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(1.))
        .p(px(5.))
        .rounded_lg()
        .bg(styles::colors().surface_1)
        .shadow_sm()
}

pub(super) fn file_icon(branch: bool) -> impl IntoElement {
    styles::Icon(
        if branch {
            "M3 7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"
        } else {
            "M5 2H14L19 7V22H5ZM14 2V7H19"
        },
        16.,
    )
}
