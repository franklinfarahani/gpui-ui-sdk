use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    number::NumberOrientation,
    slider::{Slider, SliderControl, SliderIndicator, SliderThumb, SliderTrack},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .justify_center()
        .gap_8()
        .child(channel("Bass", 50.))
        .child(channel("Treble", 25.))
}

fn channel(label: &'static str, value: f64) -> impl IntoElement {
    let colors = styles::colors();
    Field::new()
        .flex()
        .flex_col()
        .gap_2()
        .items_center()
        .child(
            Slider::new()
                .orientation(NumberOrientation::Vertical)
                .default_value(value)
                .child(
                    SliderControl::new()
                        .w_5()
                        .h(px(160.))
                        .flex()
                        .justify_center()
                        .child(
                            SliderTrack::new()
                                .relative()
                                .w(px(2.))
                                .h_full()
                                .rounded_full()
                                .bg(colors.line)
                                .child(
                                    SliderIndicator::new()
                                        .w_full()
                                        .bg(colors.ink)
                                        .rounded_full(),
                                )
                                .child(
                                    SliderThumb::new()
                                        .aria_label(label)
                                        .size_4()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(colors.ink)
                                        .bg(colors.paper)
                                        .focus_visible(move |thumb| thumb.bg(colors.ink)),
                                ),
                        ),
                ),
        )
        .child(FieldLabel::new().child(label))
}
