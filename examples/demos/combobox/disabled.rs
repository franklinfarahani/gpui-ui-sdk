use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    combobox::{
        Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection, create_combobox_controller,
    },
    lists::ListItem,
};
use std::rc::Rc;

const COUNTRIES: &[(&str, &str)] = &[
    ("ar", "Argentina"),
    ("au", "Australia"),
    ("at", "Austria"),
    ("be", "Belgium"),
    ("br", "Brazil"),
    ("ca", "Canada"),
    ("cl", "Chile"),
    ("dk", "Denmark"),
    ("fi", "Finland"),
    ("fr", "France"),
    ("de", "Germany"),
    ("gr", "Greece"),
    ("jp", "Japan"),
    ("nl", "Netherlands"),
    ("es", "Spain"),
    ("se", "Sweden"),
    ("ch", "Switzerland"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    div().flex().flex_col().gap_3().children(
        [
            ("Billing country", true, false),
            ("Shipping from", false, true),
            ("Shipping to", false, false),
        ]
        .map(|(label, disabled, read_only)| {
            let controller = create_combobox_controller();
            let mut options = ComboboxOptions::default()
                .controller(Some(controller.clone()))
                .disabled(disabled)
                .read_only(read_only)
                .items(
                    COUNTRIES
                        .iter()
                        .map(|&(key, name)| ListItem::new(key, name).disabled(key == "dk").into())
                        .collect::<Vec<_>>()
                        .into(),
                );
            options.label = Some(label.into());
            options.placeholder = Some("Search countries…".into());
            if disabled || read_only {
                options.default_value = Some(ComboboxSelection::Single(Some("fr".into())));
            }
            window.use_keyed_state(label, cx, |_, cx| {
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(
                    ComboboxParts {
                        input: Rc::new(move |input| {
                            let input = input.focus_visible(styles::search_focus);
                            let controller = controller.clone();
                            div().flex().flex_col().gap_2().child(label).child(
                                div()
                                    .flex()
                                    .items_center()
                                    .child(
                                        input
                                            .flex_1()
                                            .border_1()
                                            .border_color(styles::colors().input_edge)
                                            .rounded_md()
                                            .px_2()
                                            .py_1()
                                            .when(disabled, |item| item.opacity(0.5)),
                                    )
                                    .child(
                                        Button::new()
                                            .aria_label("Show countries")
                                            .disabled(disabled || read_only)
                                            .px_2()
                                            .child("⌄")
                                            .on_click(move |_, window, cx| {
                                                controller.focus(window, cx);
                                                controller.toggle(Default::default(), window, cx);
                                            }),
                                    ),
                            )
                        }),
                        content: Rc::new(move || {
                            div()
                                .max_h(px(260.))
                                .border_1()
                                .border_color(styles::colors().input_edge)
                                .bg(styles::colors().paper)
                                .p_1()
                                .rounded_md()
                        }),
                        item: Rc::new(move |state| {
                            div()
                                .px_2()
                                .py_1()
                                .map(|row| styles::search_option(row, state.highlighted))
                                .when(state.disabled, |item| item.opacity(0.5))
                                .child(state.label)
                        }),
                        empty: Some(Rc::new(|_| div().child("No countries found."))),
                        ..Default::default()
                    },
                    cx,
                );
                combo
            })
        }),
    )
}
