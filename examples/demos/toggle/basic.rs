use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::toggle::Toggle;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .p_3()
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Q3 Roadmap"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted)
                        .child("Edited by Hollis Grant"),
                ),
        )
        .child(
            Toggle::new()
                .aria_label("Star")
                .render(move |props, state, _, _| {
                    props.apply(
                        div()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .bg(colors.paper)
                            .focus_visible(styles::search_focus)
                            .px_2()
                            .text_xl()
                            .child(if state.pressed { "★" } else { "☆" }),
                    )
                }),
        )
}
