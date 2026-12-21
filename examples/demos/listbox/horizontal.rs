use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::listbox::{
    Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = false;
    options.default_value = Some(ListboxValue::Single(Some("m".into())));
    options.orientation = gpui::Orientation::Horizontal;
    options.r#loop = false;
    Listbox::with_options(options)
        .aria_label("Size")
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_1()
        .flex()
        .gap_1()
        .children(
            [
                ("xs", "XS"),
                ("s", "S"),
                ("m", "M"),
                ("l", "L"),
                ("xl", "XL"),
            ]
            .map(|(value, label)| {
                ListboxItem::new(value)
                    .disabled(value == "xl")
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
