// Adapted from UI SDK's virtualized Combobox example (Apache-2.0).
use super::variant::{row, search_parts};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions},
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default();
        options.label = Some("Item".into());
        options.placeholder = Some("Search 10,000 items…".into());
        options.items = (1..=10_000)
            .map(|index| ListItem::new(format!("item-{index}"), format!("Item {index}")).into())
            .collect();

        let mut parts = search_parts("Item", Some("Show items"));
        let content = parts.content.clone();
        parts.content = Rc::new(move || {
            content()
                .flex()
                .flex_col()
                .debug_selector(|| "virtual-options".into())
        });
        parts.virtualized_height = Some(px(288.));
        parts.empty = Some(Rc::new(|_| div().p_2().child("No items found.")));
        parts.item = Rc::new(|item| {
            row(&item)
                .h(px(32.))
                .py_0()
                .when(item.highlighted, |row| {
                    row.debug_selector(|| "virtual-current".into())
                })
                .child(item.label)
        });
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo
    })
}
