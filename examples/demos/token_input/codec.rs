use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{inputs::TokenSegment, text::Token, token_input::*};
use std::rc::Rc;

fn parse(text: &str) -> TokenInputValue {
    let mut result = Vec::new();
    let mut start = 0;
    for (offset, _) in text.match_indices("<@") {
        let Some((name, _)) = text[offset + 2..].split_once('>') else {
            break;
        };
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        {
            continue;
        }
        if start < offset {
            result.push(TokenSegment::Text(text[start..offset].into()));
        }
        result.push(TokenSegment::Token(Token {
            r#type: "mention".into(),
            value: name.into(),
            label: format!("@{name}"),
            ..Default::default()
        }));
        start = offset + name.len() + 3;
    }
    if start < text.len() {
        result.push(TokenSegment::Text(text[start..].into()));
    }
    result
}
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let chat = TokenCodec {
        format: |token| format!("<@{}>", token.value),
        parse,
        escape: None,
    };
    let editor = cx.new(|cx| {
        TokenInput::bind(
            "Message",
            TokenInputOptions {
                codec: chat,
                default_value: from_text("Ping <@hollis> and <@ines> about the launch", chat),
                on_value_change: Some(Rc::new(move |value, _| {
                    log(to_text(value, chat));
                    true
                })),
                ..Default::default()
            },
            Default::default(),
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
