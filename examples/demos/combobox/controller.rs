use crate::shared::{log, styles};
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

fn action(label: &'static str) -> Button {
    Button::new()
        .id(label)
        .map(|button| styles::button(button, false))
        .child(label)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_combobox_controller())
        .read(cx)
        .clone();

    let options = ComboboxOptions::default()
        .controller(Some(controller.clone()))
        .items(
            COUNTRIES
                .iter()
                .map(|&(key, label)| ListItem::new(key, label).into())
                .collect::<Vec<_>>()
                .into(),
        );
    let mut options = options;
    options.label = Some("Country".into());
    options.placeholder = Some("Search countries…".into());
    let combo = window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div().flex().flex_col().gap_2().child("Country").child(
                        input
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .rounded_md()
                            .px_2()
                            .py_1(),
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
                        .child(state.label)
                }),
                empty: Rc::new(|| div().child("No countries found.")),
                ..Default::default()
            },
            cx,
        );
        combo
    });
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(action("Open and Wait").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        let closed = controller.open(Default::default(), window, cx);
                        let controller = controller.clone();
                        cx.spawn(async move |cx| {
                            let result = closed.await;
                            cx.update(|cx| {
                                log(format!(
                                    "Closed by {}, with {:?}",
                                    result.reason.as_str(),
                                    controller.get_value(cx)
                                ))
                            });
                        })
                        .detach();
                    }
                }))
                .child(action("Search “sw”").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        controller.focus(window, cx);
                        controller.set_query("sw", Default::default(), window, cx);
                        controller.set_open(true, Default::default(), window, cx);
                    }
                }))
                .child(action("Choose Germany").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.set_value(
                            ComboboxSelection::Single(Some("de".into())),
                            Default::default(),
                            cx,
                        );
                    }
                }))
                .child(action("Clear").on_click(move |_, window, cx| {
                    controller.clear(Default::default(), window, cx);
                })),
        )
        .child(combo)
}
