use super::variant::{fruit_parts, fruits};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions, create_autocomplete_controller},
    button::Button,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_autocomplete_controller())
        .read(cx)
        .clone();
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: fruits(),
                label: Some("Fruit".into()),
                controller: Some(controller.clone()),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Fruit"), cx);
        field
    });

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(action("Open", "autocomplete-open").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        drop(controller.open(Default::default(), window, cx));
                    }
                }))
                .child(action("Type “Pea”", "autocomplete-type").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        controller.set_value("Pea", Default::default(), window, cx);
                    }
                }))
                .child(action("Clear", "autocomplete-clear").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        controller.clear(Default::default(), window, cx);
                    }
                }))
                .child(
                    action("Focus", "autocomplete-focus")
                        .on_click(move |_, window, cx| controller.focus(window, cx)),
                ),
        )
        .child(field)
}

fn action(label: &'static str, selector: &'static str) -> Button {
    styles::button(Button::new(), false)
        .child(div().debug_selector(move || selector.into()).child(label))
}
