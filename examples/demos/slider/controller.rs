use super::slider;
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    slider::{Slider, create_slider_controller},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_slider_controller());
    let controller = state.read(cx).clone();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .gap_2()
                .children(["Mute", "Louder", "Read", "Focus"].map(|label| {
                    let controller = controller.clone();
                    styles::button(Button::new(), false).child(label).on_click(
                        move |_, window, cx| {
                            let current =
                                controller.get_value().map_or(0., |value| value.as_ref()[0]);
                            match label {
                                "Mute" => {
                                    controller.set_value(0., Default::default(), cx);
                                }
                                "Louder" => {
                                    controller.set_value(
                                        (current + 10.).min(100.),
                                        Default::default(),
                                        cx,
                                    );
                                }
                                "Read" => log(format!("Volume is {current}")),
                                _ => controller.focus(None, window, cx),
                            }
                        },
                    )
                })),
        )
        .child(slider(
            "Volume",
            Slider::new()
                .controller(&controller)
                .default_value(40.)
                .on_value_change(|value, details| {
                    log(format!(
                        "Volume {} ({:?})",
                        value.as_ref()[0],
                        details.reason
                    ))
                }),
            &["Volume"],
        ))
}
