// Adapted from UI SDK’s Accordion expand-all example (Apache-2.0).
use super::item;
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::accordion::AccordionValueChangeReason;
use gpui_ui_sdk::{accordion::create_accordion_controller, button::Button};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_state(cx, |_, _| create_accordion_controller());
    let controller = state.read(cx).clone();
    let expand = controller.clone();
    let collapse = controller.clone();
    let scroll = window
        .use_state(cx, |_, _| gpui::ScrollHandle::new())
        .read(cx)
        .clone();
    let pressed = window
        .use_state(cx, |_, _| Rc::new(Cell::new(None)))
        .read(cx)
        .clone();
    let app = window.to_async(cx);
    let weeks = [
        (
            "week-1",
            "Week 1: Foundations",
            "Set up your editor, meet the command line and write your first script.",
        ),
        (
            "week-2",
            "Week 2: Data and types",
            "Strings, numbers, lists and objects, and how to tell them apart when a program runs.",
        ),
        (
            "week-3",
            "Week 3: Control flow",
            "Conditions, loops and functions. The project this week is a small text adventure.",
        ),
        (
            "week-4",
            "Week 4: Working with files",
            "Read and write files, parse CSV and JSON, and handle the errors that come with them.",
        ),
        (
            "week-5",
            "Week 5: Final project",
            "Build a tool you'll use yourself, then present it to the group in a five-minute demo.",
        ),
    ];
    super::frame()
        .child(
            styles::row()
                .flex_wrap()
                .child(
                    styles::button(Button::new().id("expand-sections"), false)
                        .child("Expand all")
                        .on_click(move |_, _, cx| {
                            let _ = expand.open_all(Default::default(), cx);
                        }),
                )
                .child(
                    styles::button(Button::new().id("collapse-sections"), false)
                        .child("Collapse all")
                        .on_click(move |_, _, cx| {
                            let _ = collapse.close_all(Default::default(), cx);
                        }),
                ),
        )
        .child(
            super::root()
                .id("weeks")
                .multiple(true)
                .controller(controller)
                .max_h(gpui::px(210.))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .children(
                    weeks
                        .into_iter()
                        .enumerate()
                        .map(|(index, (key, title, text))| {
                            let request = pressed.clone();
                            let settled = pressed.clone();
                            let reveal = scroll.clone();
                            let app = app.clone();
                            item(key, title, text)
                                .on_open_change(move |open, details| {
                                    if open
                                        && details.reason
                                            == AccordionValueChangeReason::TriggerPress
                                    {
                                        request.set(Some(index));
                                    } else if request.get() == Some(index) {
                                        request.set(None);
                                    }
                                })
                                .on_open_change_complete(move |open| {
                                    if open && settled.get() == Some(index) {
                                        settled.set(None);
                                        reveal.scroll_to_item(index);
                                        // GPUI applies the scroll request in the next prepaint.
                                        app.spawn(async move |cx| {
                                            let _ = cx.update(|window, _| window.refresh());
                                        })
                                        .detach();
                                    }
                                })
                        }),
                ),
        )
}
