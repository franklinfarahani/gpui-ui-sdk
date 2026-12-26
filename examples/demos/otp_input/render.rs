use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    code(OtpInput::new().aria_label("Invite code"), 5, 5)
}
