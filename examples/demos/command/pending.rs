use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let executor = cx.background_executor().clone();
        let items = vec!["Deploy to production".into(), "Sync with server".into()];
        Command::new(
            "Search commands…",
            CommandOptions {
                items,
                on_action: Some(std::rc::Rc::new(move |key, _| {
                    let key = key.to_string();
                    let wait = executor.timer(std::time::Duration::from_secs(2));
                    Box::pin(async move {
                        wait.await;
                        if key == "Sync with server" {
                            crate::shared::log("Sync failed");
                            Err("Try again".into())
                        } else {
                            crate::shared::log("Deployed");
                            Ok(())
                        }
                    })
                })),
                pending_announcement: Some("Running command".into()),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(CommandInput::new(move |_, editor| {
            div()
                .p_3()
                .border_b_1()
                .border_color(colors.line)
                .child(editor)
        }))
        .empty(CommandEmpty::new(|_| {
            div().p_4().child("No results found.")
        }))
        .item(move |props, state| {
            div()
                .px_2()
                .h(px(32.))
                .flex()
                .items_center()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.surface_2))
                .when(state.disabled, |row| row.opacity(0.5))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(props.label.clone())
                        .when(state.pending, |d| d.child("Running…"))
                        .children(state.error.clone()),
                )
        })
    });
    div()
        .w(px(360.))
        .max_w_full()
        .bg(colors.paper)
        .border_1()
        .border_color(colors.line)
        .rounded_lg()
        .child(command)
}
