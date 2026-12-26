use crate::shared::styles;
use gpui::{Animation, AnimationExt, App, Window, div, prelude::*, px};
use gpui_ui_sdk::button::Button;
use std::time::Duration;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    styles::button(Button::new().aria_label("Save"), true)
        .with_state(|button, state| {
            button
                .flex()
                .items_center()
                .gap_2()
                .child("Save")
                .child(div().w(px(16.)).when_else(
                    state.pending,
                    |icon| {
                        icon.child(div().with_animation(
                            "pending-save",
                            Animation::new(Duration::from_millis(650)).repeat(),
                            |mark, progress| {
                                let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
                                let index =
                                    (progress * frames.len() as f32) as usize % frames.len();
                                mark.child(frames[index])
                            },
                        ))
                    },
                    |icon| icon.child("→"),
                ))
        })
        .on_click(|_, _, cx| {
            let clock = cx.background_executor().clone();
            cx.background_executor().spawn(async move {
                clock.timer(Duration::from_millis(1500)).await;
                Ok::<_, String>(())
            })
        })
}
