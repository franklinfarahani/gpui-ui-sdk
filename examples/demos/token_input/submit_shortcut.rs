use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::token_input::*;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let editor = window.use_state(cx, |window, cx| {
        TokenInput::bind(
            "Message",
            TokenInputOptions {
                submit_shortcut: Some(TokenSubmitShortcut::ModEnter),
                on_submit: Some(Rc::new(|value, _| log(format!("Sent {}", to_label(value))))),
                ..Default::default()
            },
            TokenInputEditorProps {
                placeholder: "Write a message…".into(),
            },
            window,
            cx,
        )
    });
    div().flex().flex_col().gap_2().child("Message").child(
        div()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(styles::colors().line)
            .child(TokenInputEditor(editor)),
    )
}
