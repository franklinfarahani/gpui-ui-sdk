use super::variant;
use crate::shared::styles;
use gpui::{App, Entity, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    lists::{AsyncOptions, AsyncOptionsOptions, ListFilter, create_async_options},
};
use std::{rc::Rc, time::Duration};

const ISSUES: [&str; 8] = [
    "Fix login redirect",
    "Dark mode flicker",
    "Add billing page",
    "Search is slow",
    "Update dependencies",
    "Crash on upload",
    "Export to CSV",
    "Keyboard shortcuts help",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let executor = cx.background_executor().clone();
        let issues = create_async_options(
            AsyncOptionsOptions::<CommandEntry> {
                debounce: Duration::from_millis(250),
                immediate: true,
                load: Box::new(move |query, context| {
                    let timer = executor.timer(Duration::from_millis(400));
                    Box::pin(async move {
                        timer.await;
                        if context.signal.aborted() {
                            return Err("Aborted".into());
                        }
                        let needle = query.trim().to_lowercase();
                        let items: CommandData = ISSUES
                            .into_iter()
                            .filter(|label| label.to_lowercase().contains(&needle))
                            .map(|label| {
                                CommandDataItem {
                                    label: label.into(),
                                    ..CommandDataItem::new(label.to_lowercase().replace(' ', "-"))
                                }
                                .into()
                            })
                            .collect();
                        Ok(items.into())
                    })
                }),
                ..Default::default()
            },
            cx,
        );
        let owner = cx.weak_entity();
        window
            .observe(&issues, cx, move |issues, window, cx| {
                let options = issue_options(&issues, window, cx);
                _ = owner.update(cx, |command: &mut Command, cx| {
                    command.set_options(options, cx)
                });
            })
            .detach();
        let options = issue_options(&issues, window, cx);
        let command = Command::new("Search issues", options, window, cx)
            .input(variant::input("Search issues…"))
            .status(CommandStatus::new(move |state| {
                let text = if state.loading {
                    "Searching…".to_owned()
                } else if state.count == 1 {
                    "1 issue".to_owned()
                } else {
                    format!("{} issues", state.count)
                };
                div()
                    .debug_selector(|| "issues-status".into())
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(colors.muted)
                    .border_b_1()
                    .border_color(colors.line)
                    .child(
                        div()
                            .id("issue-count")
                            .role(Role::Label)
                            .aria_label(text.clone())
                            .child(text),
                    )
            }))
            .empty(CommandEmpty::new(|state| {
                if !state.empty || state.loading {
                    return div();
                }
                let message = format!("No issues match “{}”.", state.query);
                div().p_3().child(
                    div()
                        .id("no-issues")
                        .role(Role::Label)
                        .aria_label(message.clone())
                        .child(message),
                )
            }));
        variant::plain_rows(command, cx).list(CommandList::new(|_| {
            div()
                .debug_selector(|| "issues-list".into())
                .p_1()
                .max_h(px(224.))
        }))
    });
    variant::frame(command)
}

fn issue_options(
    issues: &Entity<AsyncOptions<CommandEntry>>,
    window: &mut Window,
    cx: &mut App,
) -> CommandOptions {
    let more = issues.downgrade();
    let app = window.to_async(cx);
    let load = app.clone();
    let issues = issues.clone();
    let state = issues.read(cx).get_state();
    CommandOptions {
        items: state.items.to_vec(),
        status: state.status,
        filter: Some(ListFilter::Off.into()),
        on_query_change: Some(Rc::new(move |query, details| {
            let query = query.to_owned();
            let composing = details.composing;
            let issues = issues.clone();
            app.spawn(async move |cx| {
                issues.update(cx, |issues, cx| issues.set_query(query, composing, cx));
            })
            .detach();
        })),
        on_load_more: Some(Rc::new(move || {
            let more = more.clone();
            load.spawn(async move |cx| {
                _ = more.update(cx, |issues, cx| issues.load_more(cx));
            })
            .detach();
        })),
        ..Default::default()
    }
}
