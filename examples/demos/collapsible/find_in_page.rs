use super::{Collapsible, CollapsiblePanel, card};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    collapsible::{
        CollapsibleChangeOptions, CollapsibleOpenChangeReason, create_collapsible_controller,
    },
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_collapsible_controller());
    let controller = state.read(cx).clone();
    let reveal = controller.clone();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            styles::button(Button::new().id("find-cardamom"), false)
                .child("Find cardamom")
                .on_click(move |_, _, cx| {
                    let _ = reveal.open(
                        CollapsibleChangeOptions {
                            reason: Some(CollapsibleOpenChangeReason::FindInPage),
                            ..Default::default()
                        },
                        cx,
                    );
                }),
        )
        .child(card(
            Collapsible::new().controller(controller),
            "Ingredients",
            None,
            CollapsiblePanel::new().hidden_until_found(true).child(
                div()
                    .p_2()
                    .child("Flour, butter, brown sugar, eggs, a pinch of cardamom and sea salt."),
            ),
        ))
}
