use crate::shared::log;
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::listbox::{
    Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};

fn value_choices(value: &gpui_ui_sdk::listbox::ListboxValue) -> Vec<String> {
    let values = match value {
        gpui_ui_sdk::listbox::ListboxValue::Single(item) => item.as_slice(),
        gpui_ui_sdk::listbox::ListboxValue::Multiple(values) => values,
    };
    if values.is_empty() {
        return vec!["Nothing".to_owned()];
    }
    values
        .iter()
        .filter_map(|value| value.get::<gpui::SharedString>())
        .map(ToString::to_string)
        .collect()
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = true;
    options.default_value = Some(ListboxValue::Multiple(vec![
        "cheese".into(),
        "onion".into(),
    ]));
    options = options.on_value_change(|value, details| {
        let labels: Vec<_> = value_choices(value);
        log(format!("{} ({:?})", labels.join(", "), details.reason));
    });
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
        )
}
