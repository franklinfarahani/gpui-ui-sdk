// Adapted from UI SDK's Field input example (Apache-2.0).
use super::{FieldDescription, Input, text_field};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    text_field("username", "Username", Input::new().placeholder("hollis")).child(
        FieldDescription::new()
            .text_sm()
            .child("Choose a unique username for your account."),
    )
}
