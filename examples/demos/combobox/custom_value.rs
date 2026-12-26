use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts, create_combobox_controller},
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let mut options = ComboboxOptions::default().on_value_change(|selection, details| {
            log(format!("{selection:?} ({:?})", details.reason))
        });
        options.controller = Some(controller.clone());
        options.label = Some("Job title".into());
        options.placeholder = Some("Type any title…".into());
        options.items = [
            ("Designer", "Designer"),
            ("Engineer", "Engineer"),
            ("Engineering manager", "Engineering manager"),
            ("Product manager", "Product manager"),
            ("Researcher", "Researcher"),
        ]
        .into_iter()
        .map(|(value, label)| ListItem::new(value, label).into())
        .collect::<Vec<_>>()
        .into();
        options.allow_custom_value = true;

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Job title").child(
                        div()
                            .flex()
                            .items_center()
                            .border_1()
                            .rounded_md()
                            .border_color(styles::colors().input_edge)
                            .child(input.flex_1().min_w(px(60.)).px_2().py_2())
                            .child(
                                gpui_ui_sdk::button::Button::new()
                                    .aria_label("Show options")
                                    .px_2()
                                    .child("⌄")
                                    .on_click(move |_, window, cx| {
                                        controller.focus(window, cx);
                                        controller.toggle(Default::default(), window, cx);
                                    }),
                            ),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .max_h(px(260.))
                        .p_1()
                        .bg(styles::colors().paper)
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .rounded_md()
                }),
                empty: Rc::new(|| div().px_2().child("No options found.")),
                item: Rc::new(move |item| {
                    div()
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .when(item.disabled, |item| item.opacity(0.5))
                        .map(|row| styles::search_option(row, item.highlighted))
                        .child(item.label)
                        .when(item.selected, |item| item.child("✓"))
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    })
}
