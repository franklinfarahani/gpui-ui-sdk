use super::variant;
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{command::*, kernel::ChangeReason};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Changes {
    value: Option<Option<String>>,
    query: Option<String>,
    pages: Option<Vec<String>>,
}

fn reason(reason: impl Into<CommandValueChangeReason>) -> &'static str {
    ChangeReason::from(reason.into()).as_str()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let command = window.use_state(cx, |window, cx| {
        // A single input can request a new query and highlight together.
        // Apply them once the callbacks have returned to the GPUI owner.
        let changes = Rc::new(RefCell::new(Changes::default()));
        let pending = changes.clone();
        window
            .observe(&cx.entity(), cx, move |view, _, cx| {
                let Changes {
                    value,
                    query,
                    pages,
                } = pending.take();
                if value.is_none() && query.is_none() && pages.is_none() {
                    return;
                }
                let api = CommandApi::new(&view);
                let value = value.unwrap_or_else(|| api.get_value(cx));
                let query = query.unwrap_or_else(|| api.get_query(cx));
                let pages = pages.unwrap_or_else(|| api.get_pages(cx));
                view.update(cx, |command, cx| command.sync(value, query, pages, cx));
            })
            .detach();

        let highlight = changes.clone();
        let search = changes.clone();
        let command = Command::new(
            "Search themes",
            CommandOptions {
                value: Some(Some("dark".into())),
                query: Some(String::new()),
                pages: Some(vec!["theme".into()]),
                on_value_change: Some(Rc::new(move |next, details| {
                    highlight.borrow_mut().value = Some(next.map(str::to_owned));
                    log(format!(
                        "Highlighted {} ({})",
                        next.unwrap_or("nothing"),
                        reason(details.reason)
                    ));
                })),
                on_query_change: Some(Rc::new(move |next, details| {
                    search.borrow_mut().query = Some(next.to_owned());
                    log(format!("Query “{next}” ({})", reason(details.reason)));
                })),
                on_pages_change: Some(Rc::new(move |next, details| {
                    changes.borrow_mut().pages = Some(next.to_vec());
                    log(format!(
                        "Pages [{}] ({})",
                        next.join(", "),
                        reason(details.reason)
                    ));
                })),
                on_action: Some(Rc::new(|key, _| {
                    log(format!("Ran {key}"));
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .compose(variant::theme_pages(), cx)
        .input(variant::input("Search themes…"));
        variant::plain_rows(command, cx)
    });
    variant::frame(command)
}
