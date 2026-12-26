use crate::shared::{log, styles};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::button::Button;
use std::time::Duration;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    styles::button(Button::new().pending_announcement("Saving"), true)
        .child("Save")
        .on_click(|_, _, cx| {
            let clock = cx.background_executor().clone();
            log("Saving");
            cx.background_executor().spawn(async move {
                clock.timer(Duration::from_millis(1500)).await;
                Ok::<_, String>(())
            })
        })
}
