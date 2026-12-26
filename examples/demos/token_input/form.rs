use super::composer::draft;
use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldLabel},
    form::Form,
    token_input::{TokenInput, TokenInputEditor, TokenInputOptions, TokenInputValue},
};

struct Example {
    editor: Entity<TokenInput>,
    disabled: bool,
    read_only: bool,
}

fn editor(
    value: TokenInputValue,
    read_only: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TokenInput> {
    cx.new(|cx| {
        let mut editor = TokenInput::bind(
            "Prompt",
            TokenInputOptions {
                default_value: draft(),
                name: Some("prompt".into()),
                required: true,
                ..Default::default()
            },
            Default::default(),
            window,
            cx,
        );
        editor.set_value(value, cx);
        editor.with_read_only(read_only)
    })
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new()
                            .map(|button| styles::button(button, self.disabled))
                            .child("Disabled")
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.disabled = !view.disabled;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new()
                            .map(|button| styles::button(button, self.read_only))
                            .child("Read-only")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.read_only = !view.read_only;
                                let value = view.editor.read(cx).value();
                                view.editor = editor(value, view.read_only, window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                Form::new()
                    .on_submit(|data, _, _| {
                        log(format!(
                            "Submitted {}",
                            data.get("prompt")
                                .and_then(gpui_ui_sdk::forms::FormValue::as_text)
                                .map_or("", |value| value.as_ref())
                        ));
                    })
                    .child(
                        Field::new()
                            .disabled(self.disabled)
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(FieldLabel::new().child("Prompt"))
                            .child(
                                div()
                                    .border_1()
                                    .border_color(colors.line)
                                    .rounded_md()
                                    .p_3()
                                    .child(TokenInputEditor(self.editor.clone())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .mt_3()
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
                    ),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Example {
        editor: editor(draft(), false, window, cx),
        disabled: false,
        read_only: false,
    })
}
