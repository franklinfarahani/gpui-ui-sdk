use crate::shared::styles;
use gpui::{App, Window, div, hsla, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    slider::{Slider, SliderControl, SliderIndicator, SliderThumb, SliderTrack, SliderValue},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Field::new().w_full().max_w(px(320.)).child(
        Slider::new()
            .default_value(60.)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(FieldLabel::new().child("Brightness"))
                    .child(
                        SliderValue::new()
                            .text_color(colors.muted)
                            .text_sm()
                            .with_state(|part, state| part.child(format!("{}%", state.text))),
                    ),
            )
            .child(
                SliderControl::new()
                    .mt_6()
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
                            .bg(colors.line)
                            .child(
                                SliderIndicator::new()
                                    .h_full()
                                    .rounded_full()
                                    .bg(colors.ink),
                            )
                            .child(
                                SliderThumb::new()
                                    .aria_label("Brightness")
                                    .size_4()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(colors.ink)
                                    .bg(colors.paper)
                                    .flex()
                                    .justify_center()
                                    .focus_visible(move |thumb| thumb.text_color(colors.ink))
                                    .with_state(move |thumb, state| {
                                        let color = if state.dragging {
                                            colors.ink.into()
                                        } else {
                                            hsla(0., 0., 0., 0.)
                                        };
                                        thumb.text_color(color).child(
                                            div()
                                                .absolute()
                                                .bottom_6()
                                                .text_xs()
                                                .whitespace_nowrap()
                                                .child(state.thumb_value.to_string()),
                                        )
                                    }),
                            ),
                    ),
            ),
    )
}
