use super::{button, example_field};
use crate::shared::log;
use gpui::{App, Context, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::number_input::{
    NumberInput, NumberInputChanged, NumberInputController, create_number_input_controller,
};

struct Servings {
    value: Option<f64>,
    controller: NumberInputController,
    changes: Option<Subscription>,
}

impl Render for Servings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.changes.is_none() {
            let view = cx.weak_entity();
            window.defer(cx, move |_, cx| {
                let _ = view.update(cx, |view, cx| {
                    if let Some(binding) = view.controller.binding() {
                        view.changes = Some(cx.subscribe(&binding, |view, _, event: &NumberInputChanged, cx| {
                            view.value = event.0;
                            log(format!("Value {}", display(event.0)));
                            cx.notify();
                        }));
                    }
                });
            });
        }
        let reset = cx.weak_entity();
        let clear = reset.clone();
        div().flex().flex_col().gap(px(8.))
            .child(div().flex().gap(px(8.))
                .child(button("reset-servings", "Reset to 4", move |_, _, cx| {
                    let _ = reset.update(cx, |view, cx| {
                        view.value = Some(4.);
                        cx.notify();
                    });
                }))
                .child(button("clear-servings", "Clear", move |_, _, cx| {
                    let _ = clear.update(cx, |view, cx| {
                        view.value = None;
                        cx.notify();
                    });
                })))
            .child(example_field("Servings",
                NumberInput::new().controller(self.controller.clone()).value(self.value).min(1.).max(12.)
                    .on_value_commit(|value, _| log(format!("Committed {}", display(value)))),
                None))
    }
}

fn display(value: Option<f64>) -> String {
    value.map_or_else(|| "empty".into(), |value| value.to_string())
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("servings", cx, |_, _| Servings {
        value: Some(4.), controller: create_number_input_controller(), changes: None,
    })
}
