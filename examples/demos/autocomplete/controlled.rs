use super::variant::{fruit_parts, fruits};
use crate::shared::log;
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::autocomplete::{Autocomplete, AutocompleteOptions};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Pending {
    value: Option<SharedString>,
    open: Option<bool>,
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let pending = Rc::new(RefCell::new(Pending::default()));
        let changes = pending.clone();
        window
            .observe(&cx.entity(), cx, move |field, window, cx| {
                let change = changes.take();
                if change.value.is_some() || change.open.is_some() {
                    field.update(cx, |field: &mut Autocomplete, cx| {
                        let value = change.value.unwrap_or_else(|| field.get_value(cx));
                        let open = change.open.unwrap_or_else(|| field.is_open(cx));
                        field.sync(Some(value), Some(open), window, cx);
                    });
                }
            })
            .detach();
        let field = cx.weak_entity();
        let window = window.to_async(cx);
        let label = "Fruit (12 characters at most)";
        let options = AutocompleteOptions {
            label: Some(label.into()),
            value: Some(SharedString::default()),
            open: Some(false),
            items: fruits(),
            debug: true,
            on_open_change_complete: Some(Rc::new(|open| {
                log(if open {
                    "opened and settled"
                } else {
                    "closed and settled"
                });
            })),
            ..Default::default()
        }
        .on_value_change({
            let pending = pending.clone();
            move |next, details| {
                if next.encode_utf16().count() > 12 {
                    details.cancel();
                    return;
                }
                pending.borrow_mut().value = Some(next.clone());
                log(format!("text: {}", details.reason.as_ref()));
            }
        })
        .on_open_change(move |next, details| {
            pending.borrow_mut().open = Some(*next);
            let action = if *next { "opened" } else { "closed" };
            log(format!("{action}: {}", details.reason.as_ref()));
            // Escape and outside presses can close without a text edit.
            if pending.borrow().value.is_none() {
                let field = field.clone();
                window
                    .spawn(async move |cx| {
                        _ = cx.update(|_, cx| {
                            if let Some(field) = field.upgrade() {
                                cx.notify(field.entity_id());
                            }
                        });
                    })
                    .detach();
            }
        })
        .on_highlight(|item, _| {
            if let Some(item) = item {
                log(format!("highlighted {item}"));
            }
        });
        let mut field = Autocomplete::new(options, cx);
        field.set_parts(fruit_parts(label), cx);
        field
    })
}
