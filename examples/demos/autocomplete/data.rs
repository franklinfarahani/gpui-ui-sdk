use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::{ListEntry, ListItem},
};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let groups = [
        ("Orchard", ["Apple", "Pear", "Peach"]),
        ("Berries", ["Blueberry", "Blackberry", "Raspberry"]),
        ("Tropical", ["Banana", "Mango", "Papaya"]),
    ];
    let options = AutocompleteOptions {
        items: groups
            .into_iter()
            .map(|(label, names)| ListEntry::Group {
                label: label.into(),
                items: names
                    .into_iter()
                    .map(|name| ListItem::new(name, name))
                    .collect(),
            })
            .collect::<Vec<_>>()
            .into(),
        open_on_focus: true,
        label: Some("Fruit".into()),
        ..Default::default()
    };
    cx.new(|cx| {
        let mut view = Autocomplete::new(options, cx);
        view.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    div().flex().flex_col().gap_2().child("Fruit").child(
                        input
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md()
                            .px_3()
                            .py_2(),
                    )
                }),
                group_label: Rc::new(|label| {
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(label)
                }),
                content: Rc::new(move || {
                    div()
                        .p_2()
                        .max_h(px(230.))
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .rounded_md()
                }),
                ..Default::default()
            },
            cx,
        );
        view
    })
}
