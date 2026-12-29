use crate::shared::styles;
use gpui::{Div, Pixels, div, prelude::*, px, relative, transparent_black};
use gpui_ui_sdk::waterfall::{
    WaterfallAxis, WaterfallAxisProps, WaterfallDataItem, WaterfallIndicator, WaterfallRowState,
    WaterfallTick, WaterfallTickProps,
};

pub(crate) fn width(viewport: Pixels) -> f32 {
    (f32::from(viewport) - 24.).clamp(0., 576.)
}

pub(super) fn indicator() -> WaterfallIndicator {
    WaterfallIndicator::with_props(())
        .flex()
        .with_state(|indicator, state| {
            indicator.child(if state.expanded {
                styles::chevron_down_icon()
            } else {
                styles::Icon("m9 6 6 6-6 6", 16.)
            })
        })
}

pub(super) fn focus_frame<E: Styled + InteractiveElement>(element: E) -> E {
    let ink = styles::colors().ink;
    element
        .rounded_md()
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(ink))
}

pub(super) fn axis(max_ticks: usize, viewport_width: Pixels, leading_width: f32) -> WaterfallAxis {
    let colors = styles::colors();
    // Match the stage cap and reserve one pixel at each edge of the row and bar.
    let axis_width = width(viewport_width) - leading_width - 4.;
    WaterfallAxis::with_props(WaterfallAxisProps { max_ticks })
        .relative()
        .h_5()
        .overflow_hidden()
        .with_state(move |axis, state| {
            axis.children(state.ticks.iter().enumerate().map(|(index, tick)| {
                let remaining = axis_width * (1. - tick.position as f32 / 100.);
                let show_label = match axis_width {
                    w if w < 128. => index == 0,
                    w if w < 256. => index.is_multiple_of(2),
                    _ => true,
                } && remaining >= 44.;
                WaterfallTick::with_props(WaterfallTickProps { time: tick.time })
                    .absolute()
                    .left(relative(tick.position as f32 / 100.))
                    .h_full()
                    .border_l_1()
                    .border_color(colors.line_faint)
                    .pl_1()
                    .text_xs()
                    .text_color(colors.muted)
                    .whitespace_nowrap()
                    .children(show_label.then(|| tick.label.clone()))
            }))
        })
}

pub(super) fn bar_frame(state: &WaterfallRowState) -> Div {
    let colors = styles::colors();
    focus_frame(div())
        .relative()
        .flex_1()
        .min_w_0()
        .self_stretch()
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(relative(state.start as f32 / 100.))
                .top(relative(0.5))
                .mt(px(-8.))
                .w(relative(state.size as f32 / 100.))
                .min_w(px(2.))
                .h_4()
                .rounded_sm()
                .bg(colors.ink),
        )
}

pub(super) fn span(
    value: &'static str,
    label: &'static str,
    start: f64,
    duration: f64,
) -> WaterfallDataItem {
    WaterfallDataItem {
        value: value.into(),
        label: label.into(),
        start,
        duration,
        children: None,
    }
}
