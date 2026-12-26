use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    field("PIN").child(code(
        OtpInput::new().text_align(OtpInputTextAlign::Center),
        4,
        4,
    ))
}
