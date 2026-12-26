use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::button::Button;
use std::time::Duration;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Button::new()
        .on_click(|_, window, cx| {
            let wait = cx.background_executor().timer(Duration::from_secs(1));
            window.spawn(cx, async move |_| {
                wait.await;
                log("Couldn't save. Check your connection and try again.");
                Err::<(), _>("Couldn't save")
            })
        })
        .render(move |props, state, _, _| {
            let label = if state.pending {
                "Saving…"
            } else if state.error.is_some() {
                "Try Again"
            } else {
                "Save Changes"
            };
            props.apply(
                div()
                    .flex()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child(label),
            )
        })
}
