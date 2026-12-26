use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    field("Device code").child(slots(
        OtpInput::new()
            .input_mode(OtpInputMode::Text)
            .pattern(OTPInputPattern::Custom(std::rc::Rc::new(|c| {
                c.is_ascii_hexdigit()
            }))),
        6,
        6,
        true,
    ))
}
