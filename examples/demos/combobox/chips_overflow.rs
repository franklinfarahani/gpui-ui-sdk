use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{
        Combobox, ComboboxChipsOverflowProps, ComboboxOptions, ComboboxParts, ComboboxSelection,
        create_combobox_controller,
    },
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let controller = create_combobox_controller();
    let mut options = ComboboxOptions::default();
    options.controller = Some(controller.clone());
    options.label = Some("Countries".into());
    options.placeholder = Some("Add…".into());
    options.items = [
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
    ]
    .into_iter()
    .map(|(value, label)| ListItem::new(value, label).into())
    .collect::<Vec<_>>()
    .into();
    options.multiple = true;
    options.default_value = Some(ComboboxSelection::Multiple(
        ["fr", "jp", "se", "de", "ch"]
            .into_iter()
            .map(Into::into)
            .collect(),
    ));
    cx.new(|cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                chips: Rc::new(move || {
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .p_1()
                        .border_1()
                        .border_color(colors.line)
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
                        .bg(colors.surface_2)
                        .child(state.label)
                        .child(remove.bind(div().child("×"), name))
                })),
                chips_overflow: Some(ComboboxChipsOverflowProps {
                    reserve: px(64.),
                    gap: px(4.),
                    render: Rc::new(move |state| {
                        div()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(colors.surface_2)
                            .child(format!("+{}", state.count))
                    }),
                }),
                input: Rc::new(move |input| {
                    let controller = controller.clone();
                    div().flex().flex_col().gap_2().child("Countries").child(
                        div()
                            .flex()
                            .items_center()
                            .border_1()
                            .rounded_md()
                            .border_color(colors.line)
                            .child(input.flex_1().min_w(px(60.)).px_2().py_2())
                            .child(
                                gpui_ui_sdk::button::Button::new()
                                    .aria_label("Show options")
                                    .px_2()
                                    .child("⌄")
                                    .on_click(move |_, window, cx| {
                                        controller.toggle(Default::default(), window, cx);
                                    }),
                            ),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .max_h(px(320.))
                        .p_1()
                        .bg(colors.paper)
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                }),
                empty: Rc::new(|| div().px_2().child("No countries found.")),
                item: Rc::new(move |item| {
                    div()
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .when(item.highlighted, |item| item.bg(colors.surface_2))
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
