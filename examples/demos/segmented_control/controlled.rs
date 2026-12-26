// Adapted from UI SDK's controlled Segmented Control example (Apache-2.0).
use super::{choices, options};
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    segmented_control::{SegmentedControlController, create_segmented_control_controller},
};
use std::rc::Rc;

struct Owner {
    value: Option<SharedString>,
    controller: SegmentedControlController,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let app = cx.to_async();
        let mut options = options("week");
        options.value = Some(self.value.clone());
        options.controller = Some(self.controller.clone());
        options.on_value_change = Some(Rc::new(move |value, details| {
            let value = value.clone();
            let reason = gpui_ui_sdk::kernel::ChangeReason::from(details.reason);
            crate::shared::log(format!(
                "value: {} ({})",
                value.as_deref().unwrap_or("none"),
                reason.as_str()
            ));
            let view = view.clone();
            app.spawn(async move |cx| {
                _ = view.update(cx, |view, cx| {
                    view.value = value;
                    cx.notify();
                });
            })
            .detach();
        }));
        let controller = self.controller.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                crate::shared::styles::button(Button::new(), false)
                    .child("Show Month")
                    .on_click(move |_, _, cx| {
                        controller.set_value(Some("month".into()), Default::default(), cx);
                    }),
            )
            .child(choices(
                options,
                "Range",
                &[("day", "Day"), ("week", "Week"), ("month", "Month")],
                None,
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("segmented-owner", cx, |_, _| Owner {
        value: Some("week".into()),
        controller: create_segmented_control_controller(),
    })
}
