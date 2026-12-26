// Adapted from UI SDK's message history example (Apache-2.0).
use crate::shared::log;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::input::editor::{Textarea, TextareaOptions, TextareaShortcut};
use std::cell::RefCell;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let earlier = [
            "Can you review the launch post?",
            "Agenda for Thursday:\n1. Docs\n2. Launch video\n3. Changelog",
            "Ship it.",
        ]
        .map(str::to_owned);
        let sent = RefCell::new(Vec::from(earlier));
        let mut editor = Textarea::new(
            TextareaOptions {
                label: "Message".into(),
                placeholder: "Write a message…".into(),
                rows: 3,
                submit_shortcut: Some(TextareaShortcut::Enter),
                ..Default::default()
            },
            cx,
        );
        editor.set_history(sent.borrow().iter());
        // Textarea's submit callback receives its context while the editor is borrowed.
        // Defer the clear and history write until that callback returns.
        let entity = cx.weak_entity();
        editor.on_submit(move |details, window, cx| {
            let message = details.value.trim();
            if !message.is_empty() {
                log(format!("Sent “{message}”"));
                sent.borrow_mut().push(message.to_owned());
                let values = sent.borrow().clone();
                let entity = entity.clone();
                window.defer(cx, move |window, cx| {
                    let _ = entity.update(cx, |editor, cx| {
                        editor.set_history(values);
                        editor.clear(window, cx);
                    });
                });
            }
        });
        editor
    })
}
