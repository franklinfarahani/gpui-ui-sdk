// Adapted from UI SDK's Separator decorative example (Apache-2.0).
use super::line;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::button::Button;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_w(px(296.))
        .child(styles::button(Button::new(), true).child("Sign In with Passkey"))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(line().decorative(true).flex_1())
                .child("or")
                .child(line().decorative(true).flex_1()),
        )
        .child(styles::button(Button::new(), false).child("Email Me a Link"))
}
