use crate::shared::styles;
use gpui::{App, Task, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::{Command, CommandData, CommandInput, CommandOptions, CommandStatus},
    lists::AsyncOptionsStatus,
    text::MatchMode,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const ISSUES: [&str; 8] = [
    "Show error for an expired login",
    "Login dialog retains focus",
    "Add login with a security key",
    "Improve loading indicators",
    "Announce keyboard shortcuts",
    "Focus main content after login",
    "Remember selected workspace",
    "Update settings search",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let owner = Rc::new(RefCell::new(None::<WeakEntity<Command>>));
    let weak = owner.clone();
    let outstanding = Rc::new(RefCell::new(None::<Task<()>>));
    let asynchronous = window.to_async(cx);
    let executor = cx.background_executor().clone();
    let root = cx.new(|cx| {
        Command::new(
            "Search issues…",
            CommandOptions {
                filter: Some(MatchMode::Unfiltered),
                on_query_change: Some(Rc::new(move |query, _| {
                    let Some(command) = weak.borrow().clone() else {
                        return;
                    };
                    let query = query.to_lowercase();
                    let timer = executor.timer(Duration::from_millis(360));
                    outstanding.replace(Some(asynchronous.spawn(async move |cx| {
                        _ = cx.update(|_, cx| {
                            if let Some(command) = command.upgrade() {
                                command.update(cx, |command, cx| {
                                    command.set_items(vec![], AsyncOptionsStatus::Loading, cx)
                                });
                            }
                        });
                        timer.await;
                        let items: CommandData = ISSUES
                            .into_iter()
                            .filter(|issue| issue.to_lowercase().contains(&query))
                            .map(Into::into)
                            .collect();
                        _ = cx.update(|_, cx| {
                            if let Some(command) = command.upgrade() {
                                command.update(cx, |command, cx| {
                                    command.set_items(items, AsyncOptionsStatus::Idle, cx)
                                });
                            }
                        });
                    })));
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(CommandInput::new(move |_, editor| {
            div()
                .p_3()
                .border_b_1()
                .border_color(colors.line)
                .child(editor)
        }))
        .status(CommandStatus::new(|state| {
            let text = if state.loading {
                "Searching issues…"
            } else {
                "Issue search"
            };
            div().px_2().py_1().text_sm().child(text)
        }))
    });
    owner.replace(Some(root.downgrade()));
    div()
        .w(px(370.))
        .max_w_full()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .child(root)
}
