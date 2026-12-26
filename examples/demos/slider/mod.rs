use crate::shared::{log, styles};
use gpui::{Div, div, prelude::*, px};
use gpui_ui_sdk::slider::{
    Slider, SliderControl, SliderIndicator, SliderThumb, SliderTrack, SliderValue,
};

demos!(
    basic, commit, controlled, controller, disabled, edge, field, form, format, large_step,
    min_steps, multiple, range, render, rtl, step, vertical
);

pub(crate) fn slider(label: &'static str, root: Slider, thumbs: &[&'static str]) -> Div {
    let colors = styles::colors();
    div().w_full().max_w(px(320.)).child(
        root.w_full()
            .child(
                div().flex().justify_between().child(label).child(
                    SliderValue::new().with_state(|part, state| part.child(state.text.clone())),
                ),
            )
            .child(
                SliderControl::new()
                    .w_full()
                    .h_8()
                    .flex()
                    .items_center()
                    .child(
                        SliderTrack::new()
                            .relative()
                            .w_full()
                            .h_1()
                            .rounded_full()
                            .bg(colors.line)
                            .child(
                                SliderIndicator::new()
                                    .h_full()
                                    .rounded_full()
                                    .bg(colors.ink),
                            )
                            .children(thumbs.iter().enumerate().map(|(index, name)| {
                                SliderThumb::new()
                                    .index(index)
                                    .aria_label(*name)
                                    .size_4()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(colors.ink)
                                    .bg(colors.paper)
                                    .focus_visible(move |thumb| thumb.bg(colors.ink))
                            })),
                    ),
            ),
    )
}
