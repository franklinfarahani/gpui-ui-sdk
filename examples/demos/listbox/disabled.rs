use crate::shared::styles;
use gpui::div;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::button::Button;
use gpui_ui_sdk::listbox::{
    Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = true;
    options.default_value = Some(ListboxValue::Multiple(vec!["basil".into()]));
    let disabled = window.use_state(cx, |_, _| false);
    let is_disabled = *disabled.read(cx);
    options.disabled = is_disabled;
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            Button::new()
                .map(|button| styles::button(button, false))
                .child(if is_disabled {
                    "Enable the List"
                } else {
                    "Disable the List"
                })
                .on_click(move |_, _, cx| {
                    disabled.update(cx, |disabled, cx| {
                        *disabled = !*disabled;
                        cx.notify();
                    })
                }),
        )
        .child(
            Listbox::with_options(options)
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
                            .disabled(value == "olive")
                            .px_3()
                            .py_2()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .rounded_md()
                            .with_state(move |item, state| {
                                item.when(state.highlighted, |item| item.bg(colors.surface_2))
                                    .when(state.disabled, |item| item.text_color(colors.muted))
                            })
                            .child(label)
                            .child(ListboxItemIndicator::new(false).child("✓"))
                    }),
                ),
        )
}
