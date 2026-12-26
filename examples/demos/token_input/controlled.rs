use super::composer::{draft, files, show};
use crate::shared::log;
use gpui::{App, WeakEntity, Window, prelude::*};
use gpui_ui_sdk::{
    kernel::UndoStackOptions,
    token_input::{TokenCodec, TokenInput, TokenInputOptions, TokenInputTokenRemove, to_text},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let owner = Rc::new(RefCell::new(None::<WeakEntity<TokenInput>>));
        let reference = owner.clone();
        let asynchronous = window.to_async(cx);
        let editor = cx.new(|cx| {
            let editor = TokenInput::bind(
                "Prompt",
                TokenInputOptions {
                    value: Some(draft()),
                    history: UndoStackOptions {
                        limit: 50,
                        group_delay: Duration::from_secs(1),
                    },
                    get_token_description: Some(Rc::new(|token| {
                        if token.r#type == "file" {
                            "attached file".into()
                        } else {
                            token.r#type.clone()
                        }
                    })),
                    on_value_change: Some(Rc::new(move |value, details| {
                        let removed = details
                            .removed
                            .iter()
                            .map(|token| token.label.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        let text = to_text(value, TokenCodec::default());
                        log(format!("{text} ({:?}, removed: {removed})", details.reason));
                        if let Some(editor) = reference.borrow().clone() {
                            let value = value.to_vec();
                            asynchronous
                                .spawn(async move |cx| {
                                    _ = cx.update(|_, cx| {
                                        _ = editor.update(cx, |editor, cx| {
                                            editor.set_controlled_value(value, cx);
                                        });
                                    });
                                })
                                .detach();
                        }
                    })),
                    ..Default::default()
                },
                Default::default(),
                window,
                cx,
            );
            TokenInputTokenRemove::bind(editor, |_| "×")
        });
        owner.replace(Some(editor.downgrade()));
        show(editor, vec![files()], None, window, cx)
    })
}
