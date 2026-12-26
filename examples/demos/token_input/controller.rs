use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    text::{Token, TokenPatch},
    token_input::{
        TokenInput, TokenInputEditor, TokenInputOptions, TokenSegment,
        create_token_input_controller,
    },
};
use std::time::Duration;

fn action(label: &'static str) -> Button {
    Button::new()
        .id(label)
        .map(|button| styles::button(button, false))
        .child(label)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_token_input_controller())
        .read(cx)
        .clone();
    let line = styles::colors().line;
    let editor = window.use_state(cx, |window, cx| {
        TokenInput::bind(
            "Message",
            TokenInputOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            Default::default(),
            window,
            cx,
        )
    });
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child("Message")
        .child(
            div()
                .border_1()
                .border_color(line)
                .rounded_md()
                .p_3()
                .child(TokenInputEditor(editor.clone())),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(action("Attach file").on_click({
                    let editor = editor.clone();
                    move |_, window, cx| {
                        let timer = cx.background_executor().timer(Duration::from_millis(700));
                        editor.update(cx, |editor, cx| {
                            editor.insert_pending_token(
                                Token {
                                    r#type: "file".into(),
                                    value: "src/routes.ts".into(),
                                    label: "Loading routes.ts…".into(),
                                    ..Default::default()
                                },
                                async move {
                                    timer.await;
                                    Ok(TokenPatch {
                                        label: Some("routes.ts".into()),
                                        ..Default::default()
                                    })
                                },
                                cx,
                            );
                        });
                        controller_focus(&editor, window, cx);
                    }
                }))
                .child(action("Show full path").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        if let Some(token) =
                            controller
                                .get_value(cx)
                                .into_iter()
                                .find_map(|segment| match segment {
                                    TokenSegment::Token(token) => Some(token),
                                    TokenSegment::Text(_) => None,
                                })
                        {
                            log(&token.value);
                            controller.update_token(
                                &token.id,
                                TokenPatch {
                                    label: Some(token.value),
                                    ..Default::default()
                                },
                                cx,
                            );
                        }
                    }
                }))
                .child(action("Remove first").on_click({
                    let editor = editor.clone();
                    move |_, _, cx| {
                        editor.update(cx, |editor, cx| {
                            if let Some(TokenSegment::Token(token)) = editor
                                .value()
                                .into_iter()
                                .find(|part| matches!(part, TokenSegment::Token(_)))
                            {
                                editor.remove_token(&token.id, cx);
                            }
                        })
                    }
                }))
                .child(action("Undo").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.undo(cx);
                    }
                }))
                .child(action("Clear").on_click(move |_, _, cx| {
                    controller.clear(Default::default(), cx);
                })),
        )
}

fn controller_focus(editor: &gpui::Entity<TokenInput>, window: &mut Window, cx: &mut App) {
    gpui_ui_sdk::token_input::TokenInputApi::new(editor.clone()).focus(true, window, cx);
}
