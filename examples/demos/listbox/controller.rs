use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    listbox::{
        Listbox, ListboxChangeOptions, ListboxItem, ListboxItemIndicator, ListboxOptions,
        ListboxValue, create_listbox_controller,
    },
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_listbox_controller())
        .read(cx)
        .clone();
    let colors = styles::colors();
    let mut options = ListboxOptions::default().on_value_change(|value, details| {
        if let ListboxValue::Multiple(values) = value {
            log(format!("{} selected ({:?})", values.len(), details.reason));
        }
    });
    options.multiple = true;
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new()
                        .map(|button| styles::button(button, false))
                        .child("Select All")
                        .on_click({
                            let controller = controller.clone();
                            move |_, _, cx| {
                                controller.select_all(ListboxChangeOptions::default(), cx);
                            }
                        }),
                )
                .child(
                    Button::new()
                        .map(|button| styles::button(button, false))
                        .child("Clear")
                        .on_click({
                            let controller = controller.clone();
                            move |_, _, cx| {
                                controller.clear(ListboxChangeOptions::default(), cx);
                            }
                        }),
                )
                .child(
                    Button::new()
                        .map(|button| styles::button(button, false))
                        .child("Focus")
                        .on_click({
                            let controller = controller.clone();
                            move |_, window, cx| controller.focus(window, cx)
                        }),
                ),
        )
        .child(
            Listbox::with_options(options)
                .controller(controller)
                .aria_label("Toppings")
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .p_1()
                .children(
                    [
                        ("basil", "Basil"),
                        ("cheese", "Extra cheese"),
                        ("mushroom", "Mushroom"),
                        ("olive", "Olive"),
                        ("onion", "Onion"),
                        ("pepper", "Pepper"),
                    ]
                    .map(|(value, label)| {
                        ListboxItem::new(value)
                            .flex()
                            .justify_between()
                            .px_3()
                            .py_2()
                            .with_state(move |item, state| {
                                item.when(state.highlighted, |item| item.bg(colors.surface_2))
                            })
                            .child(label)
                            .child(ListboxItemIndicator::new(false).child("✓"))
                    }),
                ),
        )
}
