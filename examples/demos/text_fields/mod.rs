use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldDescription, FieldError, FieldLabel},
    form::Form,
    input::{Input, InputGroup, InputGroupClear, InputType, Textarea, TextareaController},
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

fn field(label: &'static str, part: impl IntoElement) -> Field {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(part)
}

fn input_style(input: Input) -> Input {
    input
        .w_full()
        .px(px(7.))
        .h(px(31.))
        .border_1()
        .rounded_md()
        .border_color(styles::colors().line)
}

fn textarea_style(input: Textarea) -> Textarea {
    input
        .w_full()
        .min_h(px(64.))
        .max_h(px(140.))
        .px(px(7.))
        .py(px(4.))
        .border_1()
        .rounded_md()
        .border_color(styles::colors().line)
}

pub(crate) mod input {
    use super::*;

    example_list!(
        ("basic", basic),
        ("rtl", |_, _| styles::stack()
            .child(field(
                "الاسم الكامل",
                input_style(Input::new().placeholder("ليلى حسن"))
            ))
            .child(
                InputGroup::new()
                    .flex()
                    .flex_row_reverse()
                    .gap(px(6.))
                    .child(
                        Input::new()
                            .r#type(InputType::Search)
                            .aria_label("بحث")
                            .default_value("حسن")
                    )
                    .child(InputGroupClear::new().aria_label("مسح البحث").child("×"))
            )
            .into_any_element()),
    );

    fn basic(_: &mut Window, _: &mut App) -> AnyElement {
        field(
            "Website",
            InputGroup::new()
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(6.))
                .h(px(34.))
                .rounded_md()
                .border_1()
                .border_color(styles::colors().line)
                .child("https://")
                .child(
                    Input::new()
                        .flex_1()
                        .placeholder("example.com")
                        .default_value("hollisgrant.com")
                        .on_value_change(|value, details, _, _| {
                            let text = if value.is_empty() {
                                "Empty".into()
                            } else {
                                format!("“{value}”")
                            };
                            log(format!("{text} ({:?})", details.reason));
                        }),
                )
                .child(
                    InputGroupClear::new()
                        .aria_label("Clear website")
                        .px(px(6.))
                        .child("×"),
                ),
        )
        .name("website")
        .child(FieldDescription::new().child("Shown on your public profile."))
        .into_any_element()
    }
}

pub(crate) mod textarea {
    use super::*;

    example_list!(
        ("auto-resize", |_, _| field(
            "Notes",
            textarea_style(
                Textarea::new()
                    .auto_resize(true)
                    .placeholder("Add notes for the delivery driver…")
            )
        )
        .into_any_element()),
        ("basic", |_, _| field(
            "Message",
            textarea_style(Textarea::new().placeholder("Type your message here…"))
        )
        .into_any_element()),
        ("button", send),
        ("controlled", controlled),
        ("disabled", |_, _| field(
            "Reply",
            textarea_style(
                Textarea::new()
                    .default_value("Replies are closed for this thread.")
                    .disabled(true)
            )
        )
        .into_any_element()),
        ("field", |_, _| field(
            "Feedback",
            textarea_style(Textarea::new().placeholder("What could we do better?"))
        )
        .name("feedback")
        .child(FieldDescription::new().child("Only the product team can see this."))
        .into_any_element()),
        ("invalid", |_, _| field(
            "Review",
            textarea_style(Textarea::new().default_value("Great."))
        )
        .invalid(true)
        .child(styles::field_error(
            FieldError::new()
                .r#match(true)
                .child("Write at least 20 characters.")
        ))
        .into_any_element()),
        ("rtl", |_, _| field(
            "ملاحظاتك",
            textarea_style(
                Textarea::new()
                    .auto_resize(true)
                    .placeholder("أخبرنا برأيك…")
            )
        )
        .into_any_element()),
    );

    fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
        let current = window.use_keyed_state("bio-text", cx, |_, _| {
            SharedString::from("Product designer in Lisbon. I write about type and interfaces.")
        });
        let value = current.read(cx).clone();
        let count = value.encode_utf16().count();
        field(
            "Bio",
            textarea_style(Textarea::new().value(value).on_value_change(
                move |next, details, _, cx| {
                    if next.encode_utf16().count() > 160 {
                        details.cancel();
                    } else {
                        current.update(cx, |current, cx| {
                            *current = next.clone();
                            cx.notify();
                        });
                    }
                },
            )),
        )
        .name("bio")
        .child(FieldDescription::new().child(format!("{count} / 160 characters")))
        .into_any_element()
    }

    fn send(window: &mut Window, cx: &mut App) -> AnyElement {
        let message = window
            .use_keyed_state("reply-controller", cx, |_, _| TextareaController::default())
            .read(cx)
            .clone();
        let clear = message.clone();
        Form::new()
            .flex()
            .flex_col()
            .gap(px(8.))
            .on_submit(move |data, window, cx| {
                let text = data
                    .get("message")
                    .and_then(gpui_ui_sdk::forms::FormValue::as_text)
                    .map_or("", |text| text.as_str());
                log(format!("Sent: {text}"));
                clear.clear(Default::default(), window, cx);
            })
            .child(
                field(
                    "Message",
                    textarea_style(
                        Textarea::new()
                            .controller(&message)
                            .required(true)
                            .placeholder("Write a reply to Hollis Grant…"),
                    ),
                )
                .name("message"),
            )
            .child(
                styles::button(Button::new().r#type(ButtonType::Submit), true)
                    .child("Send Message"),
            )
            .into_any_element()
    }
}

pub(crate) mod password_input;
