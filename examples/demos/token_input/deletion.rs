use crate::shared::styles;
use gpui::{App, Context, Entity, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    text::Token,
    token_input::{TokenDeletion, TokenInput, TokenInputEditor, TokenInputOptions, TokenSegment},
};

struct Deletion(Entity<TokenInput>);

fn editor(mode: TokenDeletion, window: &mut Window, cx: &mut App) -> Entity<TokenInput> {
    cx.new(|cx| {
        TokenInput::bind(
            "Message",
            TokenInputOptions {
                token_deletion: Some(mode),
                default_value: vec![
                    TokenSegment::Text("Open ".into()),
                    TokenSegment::Token(Token {
                        r#type: "file".into(),
                        value: "routes.ts".into(),
                        label: "routes.ts".into(),
                        ..Default::default()
                    }),
                ],
                ..Default::default()
            },
            Default::default(),
            window,
            cx,
        )
        .with_token_deletion(mode, |_| "@".into())
    })
}

impl Render for Deletion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        let line = styles::colors().line;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex().gap_2().children(
                    [
                        ("Remove token", TokenDeletion::Whole),
                        ("Select first", TokenDeletion::Select),
                        ("Restore text", TokenDeletion::Revert),
                    ]
                    .into_iter()
                    .map(move |(label, mode)| {
                        let weak = weak.clone();
                        Button::new()
                            .id(label)
                            .map(|button| styles::button(button, false))
                            .child(label)
                            .on_click(move |_, window, cx| {
                                _ = weak.update(cx, |view, cx| {
                                    view.0 = editor(mode, window, cx);
                                    cx.notify();
                                });
                            })
                    }),
                ),
            )
            .child(
                div()
                    .border_1()
                    .border_color(line)
                    .rounded_md()
                    .p_3()
                    .child(TokenInputEditor(self.0.clone())),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        Deletion(editor(TokenDeletion::Whole, window, cx))
    })
}
