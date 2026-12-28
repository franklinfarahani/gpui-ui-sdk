use super::variant;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let query = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let write = query.clone();
        Command::new(
            "Search docs",
            CommandOptions {
                items: ["Composition", "Installation", "Styling"]
                    .into_iter()
                    .map(CommandEntry::from)
                    .collect(),
                on_action: Some(std::rc::Rc::new(|key, _| {
                    crate::shared::follow_fragment(&key.to_lowercase());
                    Box::pin(async { Ok(()) })
                })),
                on_query_change: Some(std::rc::Rc::new(move |value, _| {
                    *write.borrow_mut() = value.to_owned()
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(variant::input("Search docs…"))
        .list(CommandList::new(|_| div().p_1()))
        .item(move |props, state| {
            div()
                .px_2()
                .h(px(32.))
                .flex()
                .items_center()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.option_fill))
                .justify_between()
                .child(variant::matched(
                    &props.label,
                    &query.borrow(),
                    gpui::HighlightStyle {
                        font_weight: Some(gpui::FontWeight::MEDIUM),
                        ..Default::default()
                    },
                ))
                .when(state.highlighted, |row| {
                    row.child(styles::Icon("M20 4v7a4 4 0 0 1-4 4H4m5-5-5 5 5 5", 14.))
                })
        })
    });
    variant::frame(command)
}
