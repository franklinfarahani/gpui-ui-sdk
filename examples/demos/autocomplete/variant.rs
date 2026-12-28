use crate::shared::{search_popup::SearchPopup, styles};
use gpui::{Div, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{ComboboxItemState, ComboboxItemTextState, ComboboxParts},
    lists::{ListData, ListItem},
};
use std::rc::Rc;

pub(super) const FRUITS: [&str; 15] = [
    "Apple",
    "Apricot",
    "Avocado",
    "Banana",
    "Blackberry",
    "Blueberry",
    "Cherry",
    "Grape",
    "Lemon",
    "Mango",
    "Orange",
    "Peach",
    "Pear",
    "Pineapple",
    "Strawberry",
];

pub(super) fn fruits() -> ListData {
    FRUITS
        .into_iter()
        .map(|fruit| ListItem::new(fruit, fruit).into())
        .collect()
}

pub(super) fn fruit_parts(label: &'static str) -> ComboboxParts {
    ComboboxParts {
        empty: Some(Rc::new(|_| div().p_2().child("No fruits found."))),
        ..search_parts(label)
    }
}

pub(super) fn search_parts(label: &'static str) -> ComboboxParts {
    search_parts_with_header(label, 0.)
}

pub(super) fn search_parts_with_header(label: &'static str, header_height: f32) -> ComboboxParts {
    let popup = SearchPopup::default();
    let anchor = popup.clone();
    ComboboxParts {
        input: Rc::new(move |input| {
            let anchor = anchor.clone();
            div()
                .flex()
                .flex_col()
                .debug_selector(|| "autocomplete-field".into())
                .gap_2()
                .on_children_prepainted(move |children, window, _| {
                    if let Some(field) = children.last() {
                        anchor.measure_with_clearance(field, window, px(12. + header_height));
                    }
                })
                .when(!label.is_empty(), |column| column.child(label))
                .child(
                    input
                        .w_full()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .rounded_md()
                        .px_3()
                        .py_2()
                        .focus_visible(styles::search_focus),
                )
        }),
        content: Rc::new(move || {
            popup
                .content()
                .debug_selector(|| "autocomplete-popup".into())
        }),
        group_label: Rc::new(|label| {
            div()
                .px_2()
                .text_sm()
                .text_color(styles::colors().muted)
                .child(label)
        }),
        separator: Rc::new(|| div().my_1().h(px(1.)).bg(styles::colors().line_faint)),
        item: Rc::new(|item| {
            div()
                .px_3()
                .py_2()
                .rounded_md()
                .map(|row| styles::search_option(row, item.highlighted))
                .when(item.disabled, |row| row.opacity(0.5))
                .child(item.label)
        }),
        ..Default::default()
    }
}

// The example stylesheet gives both strong and mark an underline.
pub(super) fn matched_row(
    item: ComboboxItemState,
    text: ComboboxItemTextState,
    strong: bool,
) -> Div {
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .flex()
        .map(|row| styles::search_option(row, item.highlighted))
        .children(text.segments.into_iter().map(|(segment, matched)| {
            div()
                .when(matched, |run| {
                    run.underline()
                        .when(strong, |run| run.font_weight(gpui::FontWeight::BOLD))
                })
                .child(segment)
        }))
}
