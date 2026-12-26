use crate::shared::styles;
use gpui::{Div, SharedString, Styled as _, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    combobox::{ComboboxController, ComboboxItemState, ComboboxParts},
    lists::{ListData, ListItem},
};

pub(super) fn countries() -> ListData {
    [
        ("au", "Australia", "oz"),
        ("ca", "Canada", "canadien"),
        ("de", "Germany", "deutschland"),
        ("jp", "Japan", "nippon"),
        ("nz", "New Zealand", "aotearoa"),
        ("no", "Norway", "norge"),
        ("es", "Spain", "españa"),
        ("se", "Sweden", "sverige"),
        ("rs", "Serbia", "srbija"),
        ("vn", "Vietnam", "việt nam"),
    ]
    .into_iter()
    .map(|(id, name, keyword)| {
        let mut item = ListItem::new(id, name);
        item.keywords.push(keyword.into());
        item.into()
    })
    .collect::<Vec<_>>()
    .into()
}

pub(super) fn parts(label: &'static str, controller: ComboboxController) -> ComboboxParts {
    ComboboxParts {
        input: std::rc::Rc::new(move |input| {
            let input = input.focus_visible(styles::search_focus);
            let controller = controller.clone();
            div().flex().flex_col().gap_2().child(label).child(
                div()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(styles::colors().input_edge)
                    .child(input.flex_1().px_3().py_2())
                    .child(action("Show options").on_click(move |_, window, cx| {
                        controller.focus(window, cx);
                        controller.toggle(Default::default(), window, cx);
                    })),
            )
        }),
        content: std::rc::Rc::new(move || {
            div()
                .max_h(px(220.))
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(styles::colors().input_edge)
                .bg(styles::colors().paper)
        }),
        item: std::rc::Rc::new(|item| row(&item).child(item.label)),
        empty: std::rc::Rc::new(|| div().p_2().child("No matches.")),
        ..Default::default()
    }
}

pub(super) fn row(state: &ComboboxItemState) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .justify_between()
        .rounded_md()
        .px_3()
        .py_2()
        .map(|row| styles::search_option(row, state.highlighted))
}

pub(super) fn action(label: impl Into<SharedString>) -> Button {
    Button::new().px_2().py_1().child(label.into())
}
