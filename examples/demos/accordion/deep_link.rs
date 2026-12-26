// Adapted from UI SDK's Accordion deep-link example (Apache-2.0).
use super::{Accordion, item};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    accordion::{AccordionChangeOptions, AccordionValueChangeReason, create_accordion_controller},
    button::Button,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_accordion_controller());
    let controller = state.read(cx).clone();
    styles::stack().children([("refunds","Jump to the refund timeline"),("returns","Print a return label")].map(|(key,label)|{
        let controller=controller.clone();
        styles::button(Button::new().id(key),false).child(label).on_click(move |_,window,cx| {
            controller.open(key,AccordionChangeOptions{reason:Some(AccordionValueChangeReason::FindInPage),..Default::default()},cx);
            controller.focus(Some(key),window,cx);
        })
    })).child(div().id("return-terms").max_h(gpui::px(200.)).overflow_y_scroll().child(
        Accordion::new().hidden_until_found(true).controller(controller)
        .child(item("returns","Returns","Return any unused item in its original packaging within 30 days. To print a return label, open the order and choose Return. The label is free."))
        .child(item("refunds","Refunds","Refunds go back to the card you paid with. Timeline: we inspect the item within 2 days of receiving it, and your bank shows the refund 5 to 7 business days later."))
        .child(item("exchanges","Exchanges","Start a return, choose Exchange and pick the new size. Shipping is free."))))
}
