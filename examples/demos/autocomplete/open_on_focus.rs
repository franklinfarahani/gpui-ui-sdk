use super::variant::search_parts;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::*,
    combobox::ComboboxParts,
    lists::{ListEntry, ListItem},
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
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
                empty: Some(Rc::new(|_| div().p_2().child("No results."))),
                ..search_parts("")
            },
            cx,
        );
        field
    })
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
