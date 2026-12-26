// Adapted from UI SDK's input hints example (Apache-2.0).
use super::hint_fields::field;
use crate::shared::styles;
use gpui::{App, IntoElement, ParentElement, Window};
use gpui_ui_sdk::forms::{EnterKeyHint, InputHintKind};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    styles::stack().children(
        [
            (
                "Email",
                "email",
                InputHintKind::Email,
                Some(EnterKeyHint::Next),
            ),
            (
                "Phone",
                "phone",
                InputHintKind::Tel,
                Some(EnterKeyHint::Next),
            ),
            (
                "Verification code",
                "code",
                InputHintKind::OneTimeCode,
                Some(EnterKeyHint::Done),
            ),
            ("Search", "search", InputHintKind::Search, None),
            ("Message", "message", InputHintKind::Message, None),
        ]
        .map(|(label, name, kind, enter)| field(label, name, "", kind, enter, false)),
    )
}
