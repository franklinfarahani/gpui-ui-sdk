use super::{ScrollArea, area};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    scroll_area::{ScrollAreaScrollOptions, create_scroll_area_controller},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_scroll_area_controller());
    let controller = state.read(cx).clone();
    let start = controller.clone();
    let end = controller.clone();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    styles::button(Button::new().id("scroll-start"), false)
                        .child("Back to Top")
                        .on_click(move |_, window, cx| {
                            start.scroll_to_start(ScrollAreaScrollOptions::default(), window, cx);
                            log("Reached the top");
                        }),
                )
                .child(
                    styles::button(Button::new().id("scroll-end"), false)
                        .child("Jump to the End")
                        .on_click(move |_, window, cx| {
                            end.scroll_to_end(ScrollAreaScrollOptions::default(), window, cx);
                            log("Reached the end");
                        }),
                ),
        )
        .child(area(
            ScrollArea::new().controller(controller),
            false,
            true,
            true,
        ))
}
