use super::slider;
use crate::shared::{log, styles};
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{button::Button, kernel::ChangeReason, slider::Slider};

const INITIAL: [f64; 2] = [0.3, 0.7];
struct Temperature([f64; 2]);

impl Render for Temperature {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let reset = view.clone();
        let app = cx.to_async();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div().flex().child(
                    styles::button(Button::new().aria_label("Reset"), false)
                        .child("Reset")
                        .on_click(move |_, _, cx| {
                            let _ = reset.update(cx, |view, cx| {
                                view.0 = INITIAL;
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(slider(
                "Temperature",
                Slider::new()
                    .value(self.0)
                    .max(1.)
                    .step(0.1)
                    .on_value_change(move |value, details| {
                        let view = view.clone();
                        let [minimum, maximum] = [value.as_ref()[0], value.as_ref()[1]];
                        let reason = details.reason;
                        app.spawn(async move |cx| {
                            cx.update(|cx| {
                                let _ = view.update(cx, |view, cx| {
                                    view.0 = [minimum, maximum];
                                    log(format!(
                                        "{minimum} – {maximum} ({})",
                                        ChangeReason::from(reason).as_str()
                                    ));
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                    }),
                &["Minimum temperature", "Maximum temperature"],
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("slider-controlled", cx, |_, _| Temperature(INITIAL))
}
