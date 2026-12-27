// Adapted from UI SDK's announce example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, ClipboardItem, Context, Render, Task, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    platform::{AnnounceOptions, announce, prepare_announcements},
};
use std::time::Duration;

const COMMAND: &str = "npm add @ui-sdk/core";

#[derive(Default)]
struct CopyCommand {
    copied: bool,
    reset: Option<Task<()>>,
}

impl Render for CopyCommand {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        styles::stack()
            .child(
                div()
                    .font_family(crate::shared::MONO_FONT)
                    .text_sm()
                    .child(COMMAND),
            )
            .child(
                styles::button(Button::new(), false)
                    .aria_label("Copy command")
                    .child(if self.copied { "Copied" } else { "Copy" })
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(COMMAND.into()));
                        announce(
                            "Copied",
                            AnnounceOptions {
                                window: Some(window.window_handle()),
                                ..Default::default()
                            },
                            cx,
                        );
                        let _ = view.update(cx, |this, cx| {
                            this.copied = true;
                            this.reset = Some(cx.spawn(async move |view, cx| {
                                cx.background_executor()
                                    .timer(Duration::from_millis(1500))
                                    .await;
                                let _ = view.update(cx, |this, cx| {
                                    this.copied = false;
                                    cx.notify();
                                });
                            }));
                            cx.notify();
                        });
                    }),
            )
            .child(prepare_announcements(window, cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| CopyCommand::default())
}
