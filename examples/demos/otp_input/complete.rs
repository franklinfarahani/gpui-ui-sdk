use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    field("Verification code").child(code(
        OtpInput::new().on_value_commit(|value, details| {
            crate::shared::log(format!("Checking {value} ({})", reason(details.reason)))
        }),
        6,
        6,
    ))
}
