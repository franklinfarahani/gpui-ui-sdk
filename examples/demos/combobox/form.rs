use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    combobox::{
        Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection, create_combobox_controller,
    },
    field::{Field, FieldLabel},
    form::Form,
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

fn combo(
    label: &'static str,
    placeholder: &'static str,
    items: impl IntoIterator<Item = ListItem>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Entity<Combobox> {
    let controller = create_combobox_controller();
    let mut options = ComboboxOptions::default()
        .controller(Some(controller.clone()))
        .required(label == "Country")
        .items(items.into_iter().map(Into::into).collect::<Vec<_>>().into());
    options.label = Some(label.into());
    options.placeholder = Some(placeholder.into());
    options.multiple = label == "Interests";
    if options.multiple {
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Design".into()]));
    }
    window.use_keyed_state(label, cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    let controller = controller.clone();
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
                                .py_1(),
                        )
                        .child(
                            Button::new()
                                .aria_label("Show choices")
                                .px_2()
                                .child("⌄")
                                .on_click(move |_, window, cx| {
                                    controller.focus(window, cx);
                                    controller.toggle(Default::default(), window, cx);
                                }),
                        )
                }),
                chips: Rc::new(|| div().flex().items_center().flex_wrap().gap_1()),
                chip: (label == "Interests").then_some(Rc::new(
                    move |state: gpui_ui_sdk::combobox::ComboboxChipState,
                          remove: gpui_ui_sdk::combobox::ComboboxChipRemove| {
                        let name = format!("Remove {}", state.label);
                        div()
                            .flex()
                            .gap_1()
                            .p_1()
                            .rounded_md()
                            .bg(styles::colors().surface_2)
                            .child(state.label)
                            .child(remove.bind(div().child("×"), name))
                    },
                ) as Rc<_>),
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
                        .when(state.selected, |item| item.child("✓"))
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let country = combo(
        "Country",
        "Search countries…",
        COUNTRIES
            .iter()
            .map(|&(key, label)| ListItem::new(key, label)),
        window,
        cx,
    );
    let interests = combo(
        "Interests",
        "Add interests…",
        ["Design", "Engineering", "Marketing", "Research", "Sales"]
            .map(|value| ListItem::new(value, value)),
        window,
        cx,
    );
    Form::new()
        .flex()
        .flex_col()
        .gap_3()
        .on_submit(|data, _, _| {
            let entries = data
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>();
            log(format!("Submitted {}", entries.join("&")));
        })
        .child(
            Field::new()
                .name("country")
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Country"))
                .child(Combobox::bind(&country)),
        )
        .child(
            Field::new()
                .name("interests")
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Interests"))
                .child(Combobox::bind(&interests)),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new()
                        .r#type(ButtonType::Submit)
                        .map(|button| styles::button(button, true))
                        .child("Submit"),
                )
                .child(
                    Button::new()
                        .r#type(ButtonType::Reset)
                        .map(|button| styles::button(button, false))
                        .child("Reset"),
                ),
        )
}
