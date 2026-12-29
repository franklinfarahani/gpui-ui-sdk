use super::shared::{axis, bar_frame, focus_frame, width};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px, relative};
use gpui_ui_sdk::waterfall::{
    Waterfall, WaterfallBar, WaterfallCell, WaterfallColumnHeader, WaterfallDataItem,
    WaterfallHeaderRow, WaterfallMark, WaterfallOptions, WaterfallRow, WaterfallRowHeader,
    WaterfallRowProps, WaterfallTimeProps,
};
use std::rc::Rc;

const REQUESTS: [(&str, &str, f64, f64, &str); 6] = [
    ("document", "/", 0.0, 182.0, "14 kB"),
    ("styles", "app.css", 190.0, 96.0, "8 kB"),
    ("script", "app.js", 192.0, 410.0, "212 kB"),
    ("font", "inter.woff2", 300.0, 220.0, "48 kB"),
    ("user", "api/user", 610.0, 240.0, "1 kB"),
    ("avatar", "avatar.png", 860.0, 150.0, "36 kB"),
];

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let narrow = width(window.viewport_size().width) < 480.;
    Waterfall::with_options(WaterfallOptions {
        items: REQUESTS
            .map(|(value, label, start, duration, _)| WaterfallDataItem {
                value: value.into(),
                label: label.into(),
                start,
                duration,
                children: None,
            })
            .into(),
        get_bar_label: Some(Rc::new(|item, details| {
            let size = REQUESTS
                .iter()
                .find(|row| row.0 == item.value.as_ref())
                .map_or("", |row| row.4);
            format!(
                "{size}, starts at {}, takes {}",
                details.start, details.duration
            )
            .into()
        })),
        ..Default::default()
    })
    .aria_label("Network requests")
    .w_full()
    .text_sm()
    .child(
        WaterfallHeaderRow::with_props(())
            .flex()
            .items_center()
            .px(px(1.))
            .border_b_1()
            .border_color(colors.line)
            .child(
                WaterfallColumnHeader::with_props(())
                    .flex_none()
                    .w_24()
                    .child("Name"),
            )
            .child(
                WaterfallColumnHeader::with_props(())
                    .flex_none()
                    .w(px(56.))
                    .child("Size"),
            )
            .child(
                WaterfallColumnHeader::with_props(())
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_10()
                    .px(px(1.))
                    .aria_label("Timeline")
                    .child(axis(5, window.viewport_size().width, 152.))
                    .child(
                        WaterfallMark::with_props(WaterfallTimeProps { time: 620. }).render(
                            move |props, state, _, _| {
                                props.apply(
                                    div()
                                        .absolute()
                                        .top_10()
                                        .h(px(28. * REQUESTS.len() as f32))
                                        .left(relative(state.position as f32 / 100.))
                                        .text_xs()
                                        .whitespace_nowrap()
                                        .w(px(1.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .children(
                                            (0..REQUESTS.len() * 4).map(|_| {
                                                div().w_full().h(px(3.)).bg(colors.danger)
                                            }),
                                        )
                                        .text_color(colors.danger)
                                        .when(state.outside, |mark| mark.hidden())
                                        .child(
                                            div()
                                                .absolute()
                                                .bottom(relative(1.))
                                                .when(narrow, |label| label.right_0())
                                                .when(!narrow, |label| label.left_1())
                                                .child("DOMContentLoaded"),
                                        ),
                                )
                            },
                        ),
                    ),
            ),
    )
    .children(REQUESTS.map(|(value, label, _, _, size)| {
        WaterfallRow::with_props(WaterfallRowProps {
            value: value.into(),
        })
        .map(focus_frame)
        .flex()
        .items_center()
        .h_7()
        .with_state(move |row, state| row.when(state.selected, |row| row.bg(colors.surface_2)))
        .child(
            WaterfallRowHeader::with_props(())
                .map(focus_frame)
                .self_stretch()
                .flex_none()
                .w_24()
                .flex()
                .items_center()
                .truncate()
                .child(label),
        )
        .child(
            WaterfallCell::with_props(())
                .map(focus_frame)
                .self_stretch()
                .flex_none()
                .w(px(56.))
                .flex()
                .items_center()
                .text_color(colors.muted)
                .child(size),
        )
        .child(
            WaterfallBar::with_props(()).render(|props, state, _, _| props.apply(bar_frame(state))),
        )
    }))
}
