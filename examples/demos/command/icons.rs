use crate::shared::styles;
use gpui::{Div, div, prelude::*, px};

pub(super) fn icon(value: &str) -> Div {
    let path = match value {
        "search" => "M19 11a8 8 0 1 0-16 0 8 8 0 0 0 16 0Zm-2 6 4 4",
        "calendar" => {
            "M5 5h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM8 3v4m8-4v4M3 10h18"
        }
        "emoji" => "M22 12a10 10 0 1 0-20 0 10 10 0 0 0 20 0ZM8 14a5 5 0 0 0 8 0M9 10h.01m6 0h.01",
        "calculator" => {
            "M7 3h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Zm1 5h8m-7 4h.01m6 0h.01m-6 4h.01m6 0h.01"
        }
        "profile" => "M16 8a4 4 0 1 0-8 0 4 4 0 0 0 8 0ZM5 21v-1a5 5 0 0 1 5-5h4a5 5 0 0 1 5 5v1",
        "billing" => {
            "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM2 10h20M6 15h3"
        }
        "settings" => {
            "m10 3-.6 2.2-1.7 1-2.3-.6-2 3.4L5 10.7v2.6l-1.6 1.7 2 3.4 2.3-.6 1.7 1 .6 2.2h4l.6-2.2 1.7-1 2.3.6 2-3.4-1.6-1.7v-2.6l1.6-1.7-2-3.4-2.3.6-1.7-1L14 3Zm5 9a3 3 0 1 0-6 0 3 3 0 0 0 6 0Z"
        }
        _ => return div(),
    };

    div()
        .size(px(16.))
        .flex_none()
        .text_color(styles::colors().muted)
        .child(styles::Icon(path, 16.))
}
