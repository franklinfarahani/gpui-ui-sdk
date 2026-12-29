// Adapted from UI SDK's Accordion deep-link example (Apache-2.0).
use super::{frame, item, root, row, section};
use crate::shared::styles;
use gpui::{App, Role, Window, div, prelude::*};
use gpui_ui_sdk::{
    accordion::{AccordionChangeOptions, AccordionValueChangeReason, create_accordion_controller},
    button::Button,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_accordion_controller());
    let controller = state.read(cx).clone();
    let links = [
        ("refunds", "Jump to the refund timeline"),
        ("returns", "Print a return label"),
    ];
    frame()
        .child(div().id("jump-to").role(Role::Navigation).aria_label("Jump to")
            .flex().flex_wrap().gap_2()
            .children(links.map(|(key, label)| {
                let controller = controller.clone();
                styles::button(Button::new().id(key), false)
                    .child(label)
                    .on_click(move |_, window, cx| {
                        controller.open(key, AccordionChangeOptions {
                            reason: Some(AccordionValueChangeReason::FindInPage),
                            ..Default::default()
                        }, cx);
                        controller.focus(Some(key), window, cx);
                    })
            })))
        .child(
            root().hidden_until_found(true).controller(controller)
                .child(section(row("returns"), "Returns", styles::stack()
                    .child("Return any unused item in its original packaging within 30 days.")
                    .child(div().id("return-label").child(
                        "To print a return label, open the order and choose Return. The label is free."
                    ))))
                .child(section(row("refunds"), "Refunds", styles::stack()
                    .child("Refunds go back to the card you paid with.")
                    .child(div().id("refund-timeline").child(
                        "Timeline: we inspect the item within 2 days of receiving it, and your bank shows the refund 5 to 7 business days later."
                    ))))
                .child(item("exchanges", "Exchanges",
                    "Start a return, choose Exchange and pick the new size. Shipping both ways is free."))
        )
}
