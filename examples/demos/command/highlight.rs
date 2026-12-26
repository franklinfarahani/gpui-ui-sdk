use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let query = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let write = query.clone();
        let items = [
            "Calendar",
            "Search Emoji",
            "Calculator",
            "Profile",
            "Billing",
            "Settings",
        ]
        .map(|label| {
            CommandDataItem {
                disabled: label == "Calculator",
                ..CommandDataItem::new(label)
            }
            .into()
        })
        .into();
        Command::new(
            "Search commands…",
            CommandOptions {
                items,
                on_query_change: Some(std::rc::Rc::new(move |value, _| {
                    *write.borrow_mut() = value.to_owned()
                })),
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
                    div().flex().children(
                        CommandItemText::state(
                            &props.label,
                            &query.borrow(),
                            gpui_ui_sdk::text::MatchMode::Fuzzy,
                        )
                        .segments
                        .into_iter()
                        .map(|(segment, matched)| {
                            div()
                                .when(matched, |d| d.font_weight(gpui::FontWeight::BOLD))
                                .child(segment)
                        }),
                    ),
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
