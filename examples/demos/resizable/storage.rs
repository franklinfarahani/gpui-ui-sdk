use super::{ResizableOptions, SplitStyle, details, named_split};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::resizable::ResizableStorage;
use std::{cell::RefCell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let storage = window.use_state(cx, |_, _| {
        let saved = Rc::new(RefCell::new(None));
        let read = saved.clone();
        ResizableStorage::new(
            move |_, _| read.borrow().clone(),
            move |key, value, _| {
                log(format!("Saved {key}: {value}"));
                saved.replace(Some(value));
                true
            },
        )
    });
    named_split(
        ResizableOptions {
            auto_save_id: Some("preview".into()),
            storage: Some(storage.read(cx).clone()),
            ..Default::default()
        },
        details(),
        ["Messages", "Conversation"],
        SplitStyle::Plain,
    )
}
