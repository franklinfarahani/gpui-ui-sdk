use super::trace::span;
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, relative};
use gpui_ui_sdk::{
    button::Button,
    waterfall::{
        Waterfall, WaterfallAxis, WaterfallAxisProps, WaterfallBar, WaterfallColumnHeader,
        WaterfallHeaderRow, WaterfallIndicator, WaterfallOptions, WaterfallRow, WaterfallRowHeader,
        WaterfallRowProps, WaterfallTick, WaterfallTickProps, visible_waterfall_rows,
    },
};
use std::rc::Rc;

const FULL: [f64; 2] = [0., 1200.];

fn zoomed([start, end]: [f64; 2], factor: f64) -> [f64; 2] {
    let center = (start + end) / 2.;
    let half = ((end - start) * factor / 2.).min(FULL[1] / 2.);
    let from = (center - half).clamp(FULL[0], FULL[1] - half * 2.);
    [from, from + half * 2.]
}

struct Zoom {
    range: [f64; 2],
    expanded: Vec<SharedString>,
}

impl Render for Zoom {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let items = vec![gpui_ui_sdk::waterfall::WaterfallDataItem {
            children: Some(vec![
                span("session", "session", 20., 80.),
                span("metrics", "metrics", 110., 640.),
                span("alerts", "alerts", 110., 260.),
                span("html", "stream html", 760., 420.),
            ]),
            ..span("render", "render /dashboard", 0., 1200.)
        }];
        let rows = visible_waterfall_rows(&items, &self.expanded);
        let options = WaterfallOptions {
            items: items.clone(),
            range: Some(self.range),
            expanded: Some(self.expanded.clone()),
            default_value: Some("metrics".into()),
            on_expanded_change: Some({
                let owner = cx.weak_entity();
                Rc::new(move |keys, _, _, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        view.expanded = keys.clone();
                        cx.notify();
                    });
                })
            }),
            ..Default::default()
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div().flex().gap_2().children(
                    [
                        ("Zoom In", Some(0.5)),
                        ("Zoom Out", Some(2.)),
                        ("Reset", None),
                    ]
                    .map(|(label, factor)| {
                        Button::new()
                            .map(|button| styles::button(button, false))
                            .child(label)
                            .on_click(cx.listener(
                                move |view, _: &gpui_ui_sdk::kernel::ActionDetails, _, cx| {
                                    view.range =
                                        factor.map_or(FULL, |factor| zoomed(view.range, factor));
                                    cx.notify();
                                },
                            ))
                    }),
                ),
            )
            .child(
                Waterfall::with_options(options)
                    .aria_label("Dashboard render")
                    .w_full()
                    .text_sm()
                    .child(
                        WaterfallHeaderRow::with_props(())
                            .flex()
                            .border_b_1()
                            .border_color(colors.line)
                            .child(WaterfallColumnHeader::with_props(()).w_32().child("Span"))
                            .child(
                                WaterfallColumnHeader::with_props(())
                                    .aria_label("Timeline")
                                    .flex_1()
                                    .child(
                                        WaterfallAxis::with_props(WaterfallAxisProps::default())
                                            .with_state(|axis, state| {
                                                axis.relative().h_5().children(
                                                    state.ticks.iter().map(|tick| {
                                                        WaterfallTick::with_props(
                                                            WaterfallTickProps { time: tick.time },
                                                        )
                                                        .absolute()
                                                        .left(relative(tick.position as f32 / 100.))
                                                        .text_xs()
                                                        .child(tick.label.clone())
                                                    }),
                                                )
                                            }),
                                    ),
                            ),
                    )
                    .children(rows.into_iter().map(|row| {
                        WaterfallRow::with_props(WaterfallRowProps {
                            value: row.item.value.clone(),
                        })
                        .flex()
                        .h_7()
                        .items_center()
                        .with_state(move |row, state| {
                            row.when(state.selected, |row| row.bg(colors.surface_2))
                        })
                        .child(
                            WaterfallRowHeader::with_props(())
                                .w_32()
                                .flex()
                                .items_center()
                                .gap_1()
                                .pl(gpui::px((row.level.saturating_sub(1) * 8) as f32))
                                .when(row.item.children.is_some(), |header| {
                                    header.child(WaterfallIndicator::with_props(()).with_state(
                                        |indicator, state| {
                                            indicator.child(if state.expanded {
                                                "⌄"
                                            } else {
                                                "›"
                                            })
                                        },
                                    ))
                                })
                                .child(row.item.label.clone()),
                        )
                        .child(
                            WaterfallBar::with_props(()).render(move |props, state, _, _| {
                                props.apply(
                                    div().relative().h_4().flex_1().child(
                                        div()
                                            .absolute()
                                            .left(relative(state.start as f32 / 100.))
                                            .w(relative(state.size as f32 / 100.))
                                            .h_4()
                                            .rounded_sm()
                                            .bg(colors.ink),
                                    ),
                                )
                            }),
                        )
                    })),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Zoom {
        range: FULL,
        expanded: vec!["render".into()],
    })
}
