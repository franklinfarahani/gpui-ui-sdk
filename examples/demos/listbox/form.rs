use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    form::Form,
    listbox::{Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = true;
    options.default_value = Some(ListboxValue::Multiple(vec!["cheese".into()]));
    Form::new()
        .id("pizza-order")
        .flex()
        .flex_col()
        .gap_3()
        .on_submit(|data, _, _| {
            let toppings: Vec<&str> = data
                .get_all("toppings")
                .into_iter()
                .filter_map(gpui_ui_sdk::forms::FormValue::as_text).map(AsRef::as_ref)
                .collect();
            log(format!("Ordered {}", toppings.join(", ")));
        })
        .child(
            Listbox::with_options(options)
                .aria_label("Toppings")
                .name("toppings")
                .required(true)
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
                            .px_3()
                            .py_2()
                            .flex()
                            .justify_between()
                            .with_state(move |item, state| {
                                item.when(state.highlighted, |item| item.bg(colors.surface_2))
                            })
                            .child(label)
                            .child(ListboxItemIndicator::new(false).child("✓"))
                    }),
                ),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    styles::button(Button::new().r#type(ButtonType::Reset), false).child("Reset"),
                )
                .child(
                    styles::button(Button::new().r#type(ButtonType::Submit), true).child("Order"),
                ),
        )
}
