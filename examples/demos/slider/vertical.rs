use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    number::NumberOrientation,
    slider::{Slider, SliderControl, SliderIndicator, SliderThumb, SliderTrack, SliderValue},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .gap_4()
        .child(channel("Bass", 50.))
        .child(channel("Treble", 25.))
}

fn channel(label: &'static str, value: f64) -> impl IntoElement {
    let colors = styles::colors();
    Slider::new()
        .orientation(NumberOrientation::Vertical)
        .default_value(value)
        .flex()
        .flex_col()
        .gap_2()
        .items_center()
        .child(div().child(label))
        .child(
            SliderControl::new()
                .w_8()
                .h(px(120.))
                .flex()
                .justify_center()
                .child(
                    SliderTrack::new()
                        .relative()
                        .w_1()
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
        )
        .child(SliderValue::new().with_state(|part, state| part.child(state.text.clone())))
}
