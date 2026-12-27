use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, Div, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{
        Field, FieldDescription, FieldError, FieldLabel, FieldSet, FieldSetLegend, ValidityKey,
    },
    form::{Form, FormData},
};

macro_rules! example_list {
    ($(($name:literal, $example:expr)),+ $(,)?) => {
        const EXAMPLES: &[(&str, Example)] = &[$(($name, $example)),+];
        pub(crate) fn names() -> Vec<String> {
            EXAMPLES.iter().map(|(name, _)| (*name).into()).collect()
        }
        pub(crate) fn example(name: &str) -> Option<Example> {
            EXAMPLES.iter().find(|(id, _)| *id == name).map(|(_, example)| *example)
        }
    };
}

fn button(text: &'static str) -> Button {
    styles::button(Button::new().id(text), false).child(text)
}

fn form_buttons(label: &'static str, reset: bool) -> Div {
    styles::row()
        .child(styles::button(Button::new().r#type(ButtonType::Submit), true).child(label))
        .children(reset.then(|| button("Reset").r#type(ButtonType::Reset)))
}

fn submission(data: &FormData) {
    let entries = data
        .iter()
        .filter_map(|(key, value)| {
            crate::shared::form_text(value).map(|value| format!("{key}={value}"))
        })
        .collect::<Vec<_>>();
    log(if entries.is_empty() {
        "Submitted nothing".into()
    } else {
        format!("Submitted {}", entries.join("&"))
    });
}

pub(crate) mod checkbox;
pub(crate) mod radio;
pub(crate) mod switch;
