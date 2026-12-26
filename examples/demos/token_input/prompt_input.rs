use super::composer::{files, show};
use crate::shared::log;
use gpui::{App, Task, Window, prelude::*};
use gpui_ui_sdk::{
    text::TokenPatch,
    token_input::{
        TokenCodec, TokenInput, TokenInputEditorProps, TokenInputOptions, TokenInputTokenRemove,
        create_token_input_controller, to_label, to_text,
    },
    trigger_menu::{TriggerArgument, TriggerBoundary, TriggerDefinition, TriggerMenuDataItem},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let mut search = TriggerMenuDataItem::new("search", "search");
        search.arguments = vec![TriggerArgument {
            hint: Some("<query>".into()),
            required: true,
            ..TriggerArgument::new("query")
        }];
        let mut skills = TriggerDefinition::new(
            "/",
            vec![
                search,
                TriggerMenuDataItem::new("review", "review"),
                TriggerMenuDataItem::new("summarize", "summarize"),
            ],
        );
        skills.boundary = TriggerBoundary::Start;
        skills.r#type = "skill".into();

        let controller = create_token_input_controller();
        let asynchronous = window.to_async(cx);
        let executor = cx.background_executor().clone();
        let pending = Rc::new(RefCell::new(None::<Task<()>>));
        let editor = cx.new(|cx| {
            let editor = TokenInput::bind(
                "Prompt",
                TokenInputOptions {
                    controller: Some(controller.clone()),
                    on_submit: Some(Rc::new(move |value, _| {
                        if pending.borrow().is_some() || to_label(value).trim().is_empty() {
                            return;
                        }
                        let timer = executor.timer(Duration::from_millis(1500));
                        let sent = to_text(value, TokenCodec::default());
                        let controller = controller.clone();
                        let completed = Rc::downgrade(&pending);
                        pending.replace(Some(asynchronous.spawn(async move |cx| {
                            timer.await;
                            _ = cx.update(|_, cx| {
                                log(format!("Sent {sent}"));
                                controller.clear(Default::default(), cx);
                            });
                            if let Some(completed) = completed.upgrade() {
                                completed.take();
                            }
                        })));
                    })),
                    ..Default::default()
                },
                TokenInputEditorProps {
                    placeholder: "Ask anything. Type @ or /".into(),
                },
                window,
                cx,
            );
            TokenInputTokenRemove::bind(editor, |_| "×")
        });
        let executor = cx.background_executor().clone();
        show(
            editor,
            vec![files(), skills],
            Some(Rc::new(move |details| {
                if details.trigger == "@" {
                    let timer = executor.timer(Duration::from_millis(800));
                    details.wait_until(async move {
                        timer.await;
                        Ok(TokenPatch::default())
                    });
                }
            })),
            window,
            cx,
        )
    })
}
