use super::variant;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let query = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let write = query.clone();
        let mut items = variant::suggestions();
        items.extend(variant::settings(false));
        Command::new(
            "Search commands",
            CommandOptions {
                items: items.into_iter().map(Into::into).collect(),
                on_query_change: Some(std::rc::Rc::new(move |value, _| {
                    *write.borrow_mut() = value.to_owned()
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(variant::search("Try “prf” or “emo”…"))
        .empty(variant::empty())
        .list(CommandList::new(|_| div().p_1()))
        .item(move |props, state| {
            div()
                .px_2()
                .h(px(32.))
                .flex()
                .items_center()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.option_fill))
                .gap_2()
                .when(state.disabled, |row| row.opacity(0.45))
                .when(!state.highlighted && !query.borrow().is_empty(), |row| {
                    row.text_color(colors.muted)
                })
                .child(CommandItemIcon::default().bind(|_| super::icons::icon(&props.value)))
                .child(variant::matched(
                    &props.label,
                    &query.borrow(),
                    gpui::HighlightStyle {
                        font_weight: Some(gpui::FontWeight::SEMIBOLD),
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.),
                            color: None,
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                ))
        })
    });
    variant::frame(command)
}
