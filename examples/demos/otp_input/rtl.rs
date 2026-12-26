use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    field("رمز التحقق")
        .items_end()
        .child(code(OtpInput::new(), 6, 6))
}
