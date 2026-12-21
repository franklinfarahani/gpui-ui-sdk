use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts, create_combobox_controller},
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let controller = create_combobox_controller();
    let mut options = ComboboxOptions::default();
    options.controller = Some(controller.clone());
    options.label = Some("Item".into());
    options.placeholder = Some("Search 10,000 items…".into());
    options.items = (1..=10_000)
        .map(|index| ListItem::new(format!("item-{index}"), format!("Item {index}")).into())
        .collect::<Vec<_>>()
        .into();

    cx.new(|cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                virtualized_height: Some(px(288.)),
                input: Rc::new(move |input| {
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Item").child(
                        div()
                            .flex()
                            .items_center()
                            .border_1()
                            .rounded_md()
                            .border_color(colors.line)
                            .child(input.flex_1().min_w(px(60.)).px_2().py_2())
                            .child(
                                gpui_ui_sdk::button::Button::new()
                                    .aria_label("Show options")
                                    .px_2()
                                    .child("⌄")
                                    .on_click(move |_, window, cx| {
                                        controller.toggle(Default::default(), window, cx);
                                    }),
                            ),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .max_h(px(320.))
                        .p_1()
                        .bg(colors.paper)
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                }),
                empty: Rc::new(|| div().px_2().child("No items found.")),
                item: Rc::new(move |item| {
                    div()
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .when(item.highlighted, |item| item.bg(colors.surface_2))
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
