use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    label::Label,
    slider::{Slider, SliderControl, SliderThumb, SliderTrack},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(Label::new().html_for("volume").child("Volume"))
        .child(
            Slider::new()
                .id("volume")
                .default_value(75.)
                .w(px(200.))
                .child(
                    SliderControl::new().h_8().flex().items_center().child(
                        SliderTrack::new()
                            .relative()
                            .w_full()
                            .h_1()
                            .bg(colors.line)
                            .child(SliderThumb::new().size_4().rounded_full().bg(colors.ink)),
                    ),
                ),
        )
}
