use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, relative};
use gpui_ui_sdk::waterfall::{
    Waterfall, WaterfallAxis, WaterfallAxisProps, WaterfallBar, WaterfallCell,
    WaterfallColumnHeader, WaterfallDataItem, WaterfallHeaderRow, WaterfallMark, WaterfallOptions,
    WaterfallRow, WaterfallRowHeader, WaterfallRowProps, WaterfallTimeProps,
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

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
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
            .border_b_1()
            .border_color(colors.line)
            .child(WaterfallColumnHeader::with_props(()).w_24().child("Name"))
            .child(
                WaterfallColumnHeader::with_props(())
                    .w(gpui::px(56.))
                    .child("Size"),
            )
            .child(
                WaterfallColumnHeader::with_props(())
                    .relative()
                    .flex_1()
                    .h_10()
                    .aria_label("Timeline")
                    .child(
                        WaterfallAxis::with_props(WaterfallAxisProps { max_ticks: 5 }).render(
                            move |props, state, _, _| {
                                props.apply(
                                    div()
                                        .relative()
                                        .w_full()
                                        .text_xs()
                                        .text_color(colors.muted)
                                        .children(state.ticks.iter().map(|tick| {
                                            div()
                                                .absolute()
                                                .left(relative(tick.position as f32 / 100.))
                                                .child(tick.label.clone())
                                        })),
                                )
                            },
                        ),
                    )
                    .child(
                        WaterfallMark::with_props(WaterfallTimeProps { time: 620. }).render(
                            move |props, state, _, _| {
                                props.apply(
                                    div()
                                        .absolute()
                                        .top_4()
                                        .left(relative(state.position as f32 / 100.))
                                        .text_xs()
                                        .text_color(colors.muted)
                                        .child("DOMContentLoaded"),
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
        .flex()
        .items_center()
        .h_7()
        .child(WaterfallRowHeader::with_props(()).w_24().child(label))
        .child(
            WaterfallCell::with_props(())
                .w(gpui::px(56.))
                .text_color(colors.muted)
                .child(size),
        )
        .child(
            WaterfallBar::with_props(()).render(move |props, state, _, _| {
                props.apply(
                    div().relative().flex_1().h_4().child(
                        div()
                            .absolute()
                            .left(relative(state.start as f32 / 100.))
                            .w(relative(state.size as f32 / 100.))
                            .h_4()
                            .bg(colors.ink)
                            .rounded_sm(),
                    ),
                )
            }),
        )
    }))
}
