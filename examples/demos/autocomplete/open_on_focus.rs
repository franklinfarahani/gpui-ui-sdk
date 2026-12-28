use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::*,
    combobox::ComboboxParts,
    lists::{ListEntry, ListItem},
};
use std::rc::Rc;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: vec![ListEntry::Group {
                    label: "Recent searches".into(),
                    items: [
                        "react hooks",
                        "tailwind grid",
                        "web components",
                        "vue v-model",
                    ]
                    .into_iter()
                    .map(|word| ListItem::new(word, word))
                    .collect(),
                }]
                .into(),
                label: Some("Search".into()),
                placeholder: Some("Search…".into()),
                open_on_focus: true,
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div().child(
                        div()
                            .id("recent-search-input")
                            .debug_selector(|| "recent-search-input".into())
                            .child(
                                input
                                    .border_1()
                                    .border_color(styles::colors().input_edge)
                                    .rounded_md()
                                    .px_3()
                                    .py_2(),
                            ),
                    )
                }),
                group_label: Rc::new(|label| div().px_3().py_1().text_sm().child(label)),
                content: Rc::new(move || {
                    div()
                        .max_h(px(230.))
                        .p_1()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .bg(styles::colors().paper)
                        .rounded_md()
                }),
                empty: Some(Rc::new(|_| div().p_2().child("No results."))),
                item: Rc::new(move |item| {
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .map(|row| styles::search_option(row, item.highlighted))
                        .child(item.label)
                }),

                ..Default::default()
            },
            cx,
        );
        field
    });
    div().w(px(330.)).max_w_full().child(field)
}

#[cfg(test)]
#[gpui::test]
fn focusing_the_empty_field_reveals_recent_suggestions(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("autocomplete/open-on-focus", cx);
    assert!(crate::tests::nodes("ListBox", view).is_empty());
    crate::tests::press("tab", view);
    assert_eq!(crate::tests::focused(view)["label"], "Search");
    // GPUI dispatches focus-in after painting the frame that moved focus.
    view.update(|w, _| w.refresh());
    view.run_until_parked();
    assert_eq!(
        crate::tests::nodes("Heading", view)[0]["label"],
        "Recent searches"
    );
    let options = crate::tests::nodes("ListBoxOption", view);
    assert_eq!(
        options
            .iter()
            .map(|row| row["label"].as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>(),
        [
            "react hooks",
            "tailwind grid",
            "web components",
            "vue v-model"
        ]
        .into_iter()
        .collect()
    );
    crate::tests::press("escape", view);
    assert!(crate::tests::nodes("ListBox", view).is_empty());
}
