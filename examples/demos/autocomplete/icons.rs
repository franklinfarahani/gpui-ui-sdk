use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts, lists::ListItem};
use std::rc::Rc;
pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();

    let field = cx.new(|cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: [
                    "Starred",
                    "Drafts",
                    "Replies",
                    "Attachments",
                    "Archived",
                    "Scheduled",
                ]
                .into_iter()
                .map(|word| ListItem::new(word, word).into())
                .collect::<Vec<_>>()
                .into(),
                label: Some("Search mail".into()),
                placeholder: Some("Search mail…".into()),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    div().flex().flex_col().gap_2().child("Search mail").child(
                        input
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md()
                            .px_3()
                            .py_2(),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .max_h(px(230.))
                        .p_1()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .rounded_md()
                }),
                empty: Rc::new(|| div().p_2().child("No matching folders.")),
                item: Rc::new(move |item| {
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .when(item.highlighted, |el| el.bg(colors.surface_2))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(match item.label.as_ref() {
                                    "Starred" => "☆",
                                    "Drafts" => "✎",
                                    "Replies" => "↩",
                                    "Attachments" => "⊞",
                                    "Archived" => "▤",
                                    _ => "◷",
                                })
                                .child(item.label),
                        )
                }),

                ..Default::default()
            },
            cx,
        );
        field
    });
    div().w(px(330.)).max_w_full().child(field)
}
