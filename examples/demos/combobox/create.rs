use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{
        Combobox, ComboboxCreateProps, ComboboxOptions, ComboboxParts, ComboboxSelection,
        create_combobox_controller,
    },
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let mut options = ComboboxOptions::default().on_value_change(|selection, details| {
            log(format!("{selection:?} ({:?})", details.reason))
        });
        options.controller = Some(controller.clone());
        options.label = Some("Labels".into());
        options.placeholder = Some("Add or create a label…".into());
        options.items = [
            ("Bug", "Bug"),
            ("Feature", "Feature"),
            ("Documentation", "Documentation"),
            ("Design", "Design"),
            ("Performance", "Performance"),
            ("Security", "Security"),
            ("Testing", "Testing"),
        ]
        .into_iter()
        .map(|(value, label)| ListItem::new(value, label).into())
        .collect::<Vec<_>>()
        .into();
        options.multiple = true;
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Bug".into()]));
        let executor = cx.background_executor().clone();

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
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
                create: Some((
                    ComboboxCreateProps {
                        min_length: 2,
                        on_create: Rc::new(move |query| {
                            let executor = executor.clone();
                            Box::pin(async move {
                                executor.timer(std::time::Duration::from_millis(800)).await;
                                if query.chars().count() > 20 {
                                    Err("Labels are 20 characters at most.".into())
                                } else {
                                    Ok(Some(query.into()))
                                }
                            })
                        }),
                    },
                    Rc::new(move |state| {
                        div()
                            .p_2()
                            .map(|row| styles::search_option(row, state.highlighted))
                            .child(if state.pending {
                                format!("Creating “{}”…", state.query)
                            } else {
                                format!("Create “{}”", state.query)
                            })
                            .when_some(state.error, |row, error| {
                                row.child(div().text_sm().child(error))
                            })
                    }),
                )),
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Labels").child(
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
