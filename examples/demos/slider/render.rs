use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::slider::{Slider, SliderControl, SliderThumb, SliderTrack};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Slider::new()
        .default_value(60.)
        .w_full()
        .max_w(gpui::px(320.))
        .child(
            SliderControl::new()
                .w_full()
                .h_10()
                .flex()
                .items_center()
                .child(
                    SliderTrack::new()
                        .relative()
                        .w_full()
                        .h_1()
                        .bg(colors.line)
                        .child(
                            SliderThumb::new()
                                .aria_label("Brightness")
                                .h_6()
                                .min_w_8()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .bg(colors.paper)
                                .flex()
                                .justify_center()
                                .items_center()
                                .with_state(|thumb, state| {
                                    thumb.child(
                                        gpui::div()
                                            .absolute()
                                            .bottom_6()
                                            .child(format!("{}%", state.thumb_value)),
                                    )
                                }),
                        ),
                ),
        )
}
