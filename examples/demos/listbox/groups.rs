use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::listbox::{
    Listbox, ListboxGroup, ListboxGroupLabel, ListboxGroupLabelProps, ListboxItem,
    ListboxItemIndicator, ListboxOptions, ListboxSeparator, ListboxValue,
};

fn group(label: &'static str, rows: [(&'static str, &'static str); 3]) -> ListboxGroup {
    let colors = styles::colors();
    ListboxGroup::with_props(())
        .child(
            ListboxGroupLabel::with_props(ListboxGroupLabelProps::default())
                .text_sm()
                .text_color(colors.muted)
                .px_3()
                .py_1()
                .child(label),
        )
        .children(rows.map(|(value, label)| {
            ListboxItem::new(value)
                .flex()
                .justify_between()
                .px_3()
                .py_2()
                .with_state(move |part, state| {
                    part.when(state.highlighted, |part| part.bg(colors.surface_2))
                })
                .child(label)
                .child(ListboxItemIndicator::new(false).child("✓"))
        }))
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = true;
    options.default_value = Some(ListboxValue::Multiple(vec!["banana".into()]));
    Listbox::with_options(options)
        .aria_label("Produce")
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_1()
        .child(group(
            "Fruits",
            [
                ("apple", "Apple"),
                ("banana", "Banana"),
                ("orange", "Orange"),
            ],
        ))
        .child(
            ListboxSeparator::with_props(())
                .border_b_1()
                .border_color(colors.line)
                .my_1(),
        )
        .child(group(
            "Vegetables",
            [
                ("carrot", "Carrot"),
                ("broccoli", "Broccoli"),
                ("spinach", "Spinach"),
            ],
        ))
}
