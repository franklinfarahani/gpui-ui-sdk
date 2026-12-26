use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    field("Recovery code").child(code(
        OtpInput::new().pattern(OTPInputPattern::Alphanumeric),
        8,
        4,
    ))
}
