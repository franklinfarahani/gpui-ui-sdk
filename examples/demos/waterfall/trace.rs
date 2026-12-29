use super::shared::{axis, bar_frame, focus_frame, indicator, span};
use crate::shared::{log, styles};
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    waterfall::{
        Waterfall, WaterfallAxisProps, WaterfallBar, WaterfallChangeOptions, WaterfallColumnHeader,
        WaterfallController, WaterfallDataItem, WaterfallHeaderRow, WaterfallOptions, WaterfallRow,
        WaterfallRowHeader, WaterfallRowProps, create_waterfall_controller, visible_waterfall_rows,
    },
};
use std::rc::Rc;

fn trace() -> Vec<WaterfallDataItem> {
    vec![WaterfallDataItem {
        children: Some(vec![
            span("auth", "auth.verify", 12., 64.),
            WaterfallDataItem {
                children: Some(vec![
                    span("cart-db", "db.query carts", 96., 140.),
                    span("prices", "pricing.quote", 240., 136.),
                ]),
                ..span("cart", "cart.load", 80., 310.)
            },
            WaterfallDataItem {
                children: Some(vec![
                    span("fraud", "fraud.score", 410., 120.),
                    span("gateway", "gateway.capture", 540., 310.),
                ]),
                ..span("payment", "payments.charge", 400., 470.)
            },
            span("email", "email.enqueue", 880., 30.),
        ]),
        ..span("checkout", "POST /checkout", 0., 920.)
    }]
}

struct Trace {
    controller: WaterfallController,
    expanded: Vec<SharedString>,
    value: Option<SharedString>,
}

impl Render for Trace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let viewport_width = window.viewport_size().width;
        let items = trace();
        let rows = visible_waterfall_rows(&items, &self.expanded);
        let options = WaterfallOptions {
            items: items.clone(),
            controller: Some(self.controller.clone()),
            expanded: Some(self.expanded.clone()),
            value: Some(self.value.clone()),
            format: Some(Rc::new(|ms| format!("{ms}ms"))),
            on_expanded_change: Some({
                let owner = cx.weak_entity();
                Rc::new(move |value, _, _, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        view.expanded = value.clone();
                        cx.notify();
                    });
                })
            }),
            on_value_change: Some({
                let owner = cx.weak_entity();
                Rc::new(move |value, _, _, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        view.value = value.clone();
                        log(format!("Selected {}", value.as_deref().unwrap_or("null")));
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
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new()
                            .map(|button| styles::button(button, false))
                            .child("Expand All")
                            .on_click({
                                let controller = self.controller.clone();
                                move |_, window, cx| {
                                    controller.expand_all(
                                        WaterfallChangeOptions::default(),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                    .child(
                        Button::new()
                            .map(|button| styles::button(button, false))
                            .child("Collapse All")
                            .on_click({
                                let controller = self.controller.clone();
                                move |_, window, cx| {
                                    controller.collapse_all(
                                        WaterfallChangeOptions::default(),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    ),
            )
            .child(
                Waterfall::with_options(options)
                    .aria_label("Checkout trace")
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
                        let has_children = row.item.children.is_some();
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
                                .when(has_children, |head| head.child(indicator()))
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
    window.use_state(cx, |_, _| Trace {
        controller: create_waterfall_controller(),
        expanded: vec!["checkout".into()],
        value: None,
    })
}
