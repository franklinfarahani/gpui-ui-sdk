use super::variant::fruit_parts;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::autocomplete::{
    Autocomplete, AutocompleteGroup, AutocompleteGroupLabel, AutocompleteGroupLabelProps,
    AutocompleteItem, AutocompleteItemProps, AutocompleteOptions, AutocompleteSeparator,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let groups: [(&str, &[&str]); 3] = [
            (
                "Tree fruits",
                &["Apple", "Apricot", "Cherry", "Lemon", "Peach", "Pear"],
            ),
            (
                "Berries",
                &["Blackberry", "Blueberry", "Grape", "Strawberry"],
            ),
            ("Tropical", &["Avocado", "Banana", "Mango", "Pineapple"]),
        ];
        let mut items = Vec::new();
        for (label, fruits) in groups {
            if !items.is_empty() {
                items.push(AutocompleteSeparator.into());
            }
            items.push(
                AutocompleteGroup(
                    AutocompleteGroupLabel(AutocompleteGroupLabelProps {
                        group: Some(label.into()),
                    }),
                    fruits
                        .iter()
                        .map(|&fruit| {
                            AutocompleteItem(AutocompleteItemProps {
                                value: fruit.into(),
                                ..Default::default()
                            })
                        })
                        .collect(),
                )
                .into(),
            );
        }
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: items.into(),
                label: Some("Fruit".into()),
                placeholder: Some("e.g. Pear".into()),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Fruit"), cx);
        field
    });
    div().w(px(320.)).max_w_full().child(field)
}
