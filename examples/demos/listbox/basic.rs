use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldDescription, FieldLabel},
    listbox::{
        Listbox, ListboxActivation, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
    },
};

const TOPICS: [(&str, &str); 5] = [
    ("comments", "Comments"),
    ("mentions", "Mentions"),
    ("reactions", "Reactions"),
    ("sign-ins", "New sign-ins"),
    ("billing", "Billing"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut options = ListboxOptions::default();
    options.multiple = true;
    options.activation = Some(ListboxActivation::Automatic);
    options.default_value = Some(ListboxValue::Multiple(vec!["mentions".into()]));
    Field::new()
        .flex()
        .flex_col()
        .gap_2()
        .child(FieldLabel::new().child("Email me about"))
        .child(
            Listbox::with_options(options)
                .aria_label("Email me about")
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .p_1()
                .children(TOPICS.map(|(value, label)| {
                    ListboxItem::new(value)
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .with_state(move |item, state| {
                            item.when(state.highlighted, |item| item.bg(colors.surface_2))
                        })
                        .child(label)
                        .child(ListboxItemIndicator::new(false).child("✓"))
                })),
        )
        .child(
            FieldDescription::new().child(
                div()
                    .text_sm()
                    .child("Hold Shift to select a range, or Ctrl or ⌘ to add one."),
            ),
        )
}
