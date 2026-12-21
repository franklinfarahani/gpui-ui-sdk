use super::{button, example_field, formatted};
use crate::shared::log;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{number::NumberStyle, number_input::{NumberInput, create_number_input_controller}};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_number_input_controller());
    let controller = state.read(cx).clone();
    let less = controller.clone();
    let more = controller.clone();
    let reset = controller.clone();
    let read = controller.clone();
    let focus = controller.clone();
    div().flex().flex_col().gap(px(8.))
        .child(div().flex().flex_wrap().gap(px(4.))
            .child(button("zoom-down", "Zoom Out", move |_, _, cx| { less.decrement(true, Default::default(), cx); }))
            .child(button("zoom-up", "Zoom In", move |_, _, cx| { more.increment(true, Default::default(), cx); }))
            .child(button("zoom-reset", "Actual Size", move |_, _, cx| { reset.set_value(Some(100.), Default::default(), cx); }))
            .child(button("zoom-read", "Read", move |_, _, _| log(format!("Zoom {:?}", read.get_value()))))
            .child(button("zoom-focus", "Focus", move |_, window, cx| focus.focus(window, cx))))
        .child(example_field("Zoom",
            NumberInput::new().controller(controller).default_value(100.).min(10.).max(400.).step(10.)
                .format(formatted(NumberStyle::Unit("percent".into()))), None))
}
