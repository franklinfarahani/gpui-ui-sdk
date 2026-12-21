use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::listbox::ListboxActivation;
use gpui_ui_sdk::listbox::{
    Listbox, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
};
pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = true;
    options.default_value = Some(ListboxValue::Multiple(vec!["readme".into()]));
    options.activation = Some(ListboxActivation::Automatic);
    Listbox::with_options(options)
        .aria_label("Files")
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_1()
        .children(
            [
                ("readme", "README.md"),
                ("package", "package.json"),
                ("tsconfig", "tsconfig.json"),
                ("index", "index.ts"),
                ("styles", "styles.css"),
                ("logo", "logo.svg"),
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
