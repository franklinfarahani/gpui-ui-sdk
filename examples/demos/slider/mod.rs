use crate::shared::{log, styles};
use gpui::{Div, div, prelude::*, px};
use gpui_ui_sdk::field::{Field, FieldLabel};
use gpui_ui_sdk::slider::{
    Slider, SliderControl, SliderIndicator, SliderThumb, SliderTrack, SliderValue,
};

demos!(
    basic, commit, controlled, controller, disabled, edge, field, form, format, large_step,
    min_steps, multiple, range, render, rtl, step, vertical
);

pub(crate) fn slider(label: &'static str, root: Slider, thumbs: &[&'static str]) -> Field {
    Field::new().w_full().max_w(px(320.)).child(horizontal(
        div().flex().child(FieldLabel::new().child(label)),
        root,
        thumbs,
    ))
}

fn horizontal(row: Div, root: Slider, thumbs: &[&'static str]) -> Slider {
    let colors = styles::colors();
    root.w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            row.justify_between().gap_4().child(
                SliderValue::new()
                    .text_sm()
                    .text_color(colors.muted)
                    .with_state(|part, state| part.child(state.text.clone())),
            ),
        )
        .child(
            SliderControl::new()
                .w_full()
                .h_5()
                .flex()
                .items_center()
                .child(
                    SliderTrack::new()
                        .relative()
                        .w_full()
                        .h(px(2.))
                        .rounded_full()
                        .with_state(move |track, state| {
                            track.bg(if state.disabled {
                                colors.line_faint
                            } else {
                                colors.line
                            })
                        })
                        .child(SliderIndicator::new().h_full().rounded_full().with_state(
                            move |indicator, state| {
                                indicator.bg(if state.disabled {
                                    colors.line
                                } else {
                                    colors.ink
                                })
                            },
                        ))
                        .children(thumbs.iter().enumerate().map(|(index, name)| {
                            SliderThumb::new()
                                .index(index)
                                .aria_label(*name)
                                .size_4()
                                .rounded_full()
                                .border_1()
                                .with_state(move |thumb, state| {
                                    thumb
                                        .when(!state.disabled, |thumb| {
                                            thumb.hover(move |style| style.bg(colors.tint))
                                        })
                                        .border_color(if state.disabled {
                                            colors.line
                                        } else {
                                            colors.ink
                                        })
                                        .bg(if state.dragging && !state.disabled {
                                            colors.tint
                                        } else {
                                            colors.paper
                                        })
                                })
                                .focus_visible(move |thumb| thumb.bg(colors.ink))
                        })),
                ),
        )
}
