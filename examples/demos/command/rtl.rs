use super::variant;
use crate::shared::styles;
use gpui::{App, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let items = [
            ("calendar", "التقويم"),
            ("search", "البحث"),
            ("settings", "الإعدادات"),
            ("profile", "الملف الشخصي"),
        ]
        .into_iter()
        .map(|(key, label)| variant::command(key, label).into())
        .collect();
        Command::new(
            "ابحث عن أمر",
            CommandOptions {
                items,
                ..Default::default()
            },
            window,
            cx,
        )
        .input(
            CommandInput::new(move |_, editor| {
                div()
                    .text_right()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.line)
                    .child(editor)
            })
            .placeholder(|_| "ابحث…".into()),
        )
        .empty(CommandEmpty::new(|state| {
            if !state.empty {
                return div();
            }
            div().text_right().p_3().child(
                div()
                    .id("empty")
                    .role(Role::Label)
                    .aria_label("لا توجد نتائج.")
                    .child("لا توجد نتائج."),
            )
        }))
        .list(CommandList::new(|_| div().p_1()))
        .item(move |props, state| {
            div()
                .text_right()
                .px_2()
                .h(px(32.))
                .line_height(px(32.))
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.option_fill))
                .child(props.label.clone())
        })
    });
    variant::frame(command)
}
