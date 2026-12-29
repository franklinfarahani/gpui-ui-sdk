use super::shared::{axis, bar_frame, focus_frame, indicator, span};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    waterfall::{
        Waterfall, WaterfallAxisProps, WaterfallBar, WaterfallColumnHeader, WaterfallHeaderRow,
        WaterfallOptions, WaterfallRow, WaterfallRowHeader, WaterfallRowProps,
        visible_waterfall_rows,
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let viewport_width = window.viewport_size().width;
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
                            .px(px(1.))
                            .border_b_1()
                            .border_color(colors.line)
                            .child(WaterfallColumnHeader::with_props(()).w_40().child("Span"))
                            .child(
                                WaterfallColumnHeader::with_props(())
                                    .aria_label("Timeline")
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(1.))
                                    .child(axis(
                                        WaterfallAxisProps::default().max_ticks,
                                        viewport_width,
                                        160.,
                                    )),
                            ),
                    )
                    .children(rows.into_iter().map(|row| {
                        WaterfallRow::with_props(WaterfallRowProps {
                            value: row.item.value.clone(),
                        })
                        .map(focus_frame)
                        .flex()
                        .h_7()
                        .items_center()
                        .with_state(move |row, state| {
                            row.when(state.selected, |row| row.bg(colors.surface_2))
                        })
                        .child(
                            WaterfallRowHeader::with_props(())
                                .map(focus_frame)
                                .self_stretch()
                                .flex_none()
                                .truncate()
                                .w_40()
                                .flex()
                                .items_center()
                                .gap_1()
                                .pl(gpui::px((row.level.saturating_sub(1) * 8) as f32))
                                .when(row.item.children.is_some(), |header| {
                                    header.child(indicator())
                                })
                                .child(row.item.label.clone()),
                        )
                        .child(
                            WaterfallBar::with_props(())
                                .render(|props, state, _, _| props.apply(bar_frame(state))),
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
