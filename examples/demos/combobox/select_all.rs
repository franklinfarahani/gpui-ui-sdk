use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{
        Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection, create_combobox_controller,
    },
    lists::{ListEntry, ListItem},
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let mut options = ComboboxOptions::default().on_value_change(|selection, details| {
            log(format!("{selection:?} ({:?})", details.reason))
        });
        options.controller = Some(controller.clone());
        options.label = Some("Timezones".into());
        options.placeholder = Some("Add timezones…".into());
        options.items = vec![
            ListEntry::Group {
                label: "Americas".into(),
                items: vec![
                    ListItem::new("America/New_York", "New York"),
                    ListItem::new("America/Chicago", "Chicago"),
                    ListItem::new("America/Denver", "Denver"),
                    ListItem::new("America/Los_Angeles", "Los Angeles"),
                    ListItem::new("America/Sao_Paulo", "São Paulo"),
                ],
            },
            ListEntry::Group {
                label: "Europe".into(),
                items: vec![
                    ListItem::new("Europe/London", "London"),
                    ListItem::new("Europe/Paris", "Paris"),
                    ListItem::new("Europe/Berlin", "Berlin"),
                    ListItem::new("Europe/Madrid", "Madrid"),
                ],
            },
            ListEntry::Group {
                label: "Asia & Pacific".into(),
                items: vec![
                    ListItem::new("Asia/Tokyo", "Tokyo"),
                    ListItem::new("Asia/Singapore", "Singapore"),
                    ListItem::new("Asia/Kolkata", "Kolkata"),
                    ListItem::new("Australia/Sydney", "Sydney"),
                ],
            },
        ]
        .into();
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Europe/Paris".into()]));

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                group_label: Rc::new(move |label| {
                    div()
                        .px_2()
                        .text_sm()
                        .text_color(styles::colors().muted)
                        .child(label)
                }),
                chips: Rc::new(move || {
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_1()
                        .p_1()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .rounded_md()
                }),
                chip: Some(Rc::new(move |state, remove| {
                    let name = format!("Remove {}", state.label);
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(styles::colors().surface_2)
                        .child(state.label)
                        .child(remove.bind(div().child("×"), name))
                })),
                select_all: Some(Rc::new(move |state| {
                    div()
                        .flex()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .child("Select all")
                        .map(|row| styles::search_option(row, state.highlighted))
                        .when(state.checked || state.indeterminate, |item| {
                            item.child(if state.checked { "✓" } else { "−" })
                        })
                })),
                group_select_all: Some(Rc::new(move |group, state| {
                    let label = if state.checked {
                        format!("Clear {group}")
                    } else {
                        format!("Select all in {group}")
                    };
                    div()
                        .flex()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .child(label)
                        .when(state.disabled, |item| item.opacity(0.5))
                        .map(|row| styles::search_option(row, state.highlighted))
                        .when(state.checked || state.indeterminate, |item| {
                            item.child(if state.checked { "✓" } else { "−" })
                        })
                })),
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Timezones").child(
                        div()
                            .flex()
                            .items_center()
                            .border_1()
                            .rounded_md()
                            .border_color(styles::colors().input_edge)
                            .child(input.flex_1().min_w(px(60.)).px_2().py_2())
                            .child(
                                gpui_ui_sdk::button::Button::new()
                                    .aria_label("Show options")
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
                        .p_1()
                        .bg(styles::colors().paper)
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .rounded_md()
                }),
                empty: Some(Rc::new(|_| div().px_2().child("No options found."))),
                item: Rc::new(move |item| {
                    div()
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .when(item.disabled, |item| item.opacity(0.5))
                        .map(|row| styles::search_option(row, item.highlighted))
                        .child(item.label)
                        .when(item.selected, |item| item.child("✓"))
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    })
}
