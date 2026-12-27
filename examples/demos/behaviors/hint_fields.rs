use crate::shared::styles;
use gpui::{App, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldDescription, FieldLabel},
    form::FormData,
    forms::{EnterKeyHint, InputHintKind, InputHintOptions, InputMode, input_hints},
    input::{Input, InputType},
};

pub(crate) fn field(
    label: &'static str,
    name: &'static str,
    placeholder: &'static str,
    kind: InputHintKind,
    enter: Option<EnterKeyHint>,
    required: bool,
) -> impl IntoElement {
    field_with_initial(
        label,
        name,
        placeholder,
        kind,
        enter,
        required,
        SharedString::default(),
    )
}

pub(crate) fn field_with_initial(
    label: &'static str,
    name: &'static str,
    placeholder: &'static str,
    kind: InputHintKind,
    enter: Option<EnterKeyHint>,
    required: bool,
    initial: SharedString,
) -> impl IntoElement {
    field_with_input(label, name, placeholder, kind, enter, required, |input| {
        input.default_value(initial)
    })
}

pub(crate) fn field_with_input(
    label: &'static str,
    name: &'static str,
    placeholder: &'static str,
    kind: InputHintKind,
    enter: Option<EnterKeyHint>,
    required: bool,
    configure: impl FnOnce(Input) -> Input,
) -> impl IntoElement {
    let hints = input_hints(kind, InputHintOptions { enter });
    let keyboard = match hints.input_mode {
        Some(InputMode::Search) => "Search keys",
        Some(InputMode::Email) => "Email keys",
        Some(InputMode::Tel) => "Phone pad with + * #",
        Some(InputMode::Url) => "Web address keys",
        Some(InputMode::Numeric) => "Number pad",
        Some(InputMode::Decimal) => "Number pad with a decimal point",
        None => "Letter keys",
    };
    let input_type = match kind {
        InputHintKind::Email => InputType::Email,
        InputHintKind::Tel => InputType::Tel,
        InputHintKind::Search => InputType::Search,
        InputHintKind::Url => InputType::Url,
        _ => InputType::Text,
    };
    let description = if matches!(
        hints.input_mode,
        Some(InputMode::Tel | InputMode::Numeric | InputMode::Decimal)
    ) {
        keyboard.into()
    } else {
        let enter = match hints.enter_key_hint.unwrap_or(EnterKeyHint::Enter) {
            EnterKeyHint::Enter => "return or ⏎",
            EnterKeyHint::Next => "next or ›",
            EnterKeyHint::Previous => "previous or ‹",
            EnterKeyHint::Done => "done or ✓",
            EnterKeyHint::Go => "go or →",
            EnterKeyHint::Search => "search or →",
            EnterKeyHint::Send => "send or ↑",
        };
        format!("{keyboard} · Return says {enter}")
    };
    let colors = styles::colors();
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(
            div()
                .debug_selector(move || format!("hint-input-{name}"))
                .child(configure(
                    Input::new()
                        .name(name)
                        .required(required)
                        .r#type(input_type)
                        .auto_complete(hints.auto_complete.unwrap_or("off"))
                        .placeholder(placeholder)
                        .w_full()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .px_2()
                        .py_1(),
                )),
        )
        .child(FieldDescription::new().child(description))
}

pub(crate) fn submit(label: &'static str) -> Button {
    styles::button(Button::new().r#type(ButtonType::Submit), true)
        .aria_label(label)
        .child(label)
}

pub(crate) fn text(data: &FormData, key: &str) -> SharedString {
    data.get(key)
        .and_then(crate::shared::form_text)
        .map(SharedString::from)
        .unwrap_or_default()
}

pub(crate) fn button(
    label: &'static str,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    styles::button(Button::new(), false)
        .child(label)
        .on_click(move |_, window, cx| action(window, cx))
}
