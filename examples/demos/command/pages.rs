use super::{
    icons::icon,
    variant::{self, page_item},
};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
use std::{cell::RefCell, rc::Rc};

fn pages() -> Vec<CommandPage> {
    let mut pages = variant::theme_pages();
    let mut teams = page_item("teams", "Switch team…");
    teams.0.page = Some("teams".into());
    pages[0].1.push(teams);
    for item in &mut pages[0].1 {
        item.0.group = Some("Workspace".into());
    }
    pages.push(CommandPage(
        CommandPageProps {
            value: Some("teams".into()),
        },
        vec![
            page_item("design", "Design"),
            page_item("engineering", "Engineering"),
            page_item("marketing", "Marketing"),
        ],
    ));
    for CommandPage(_, items) in &mut pages[1..] {
        items.push(page_item("back", "Go back"));
    }
    pages
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let controller = create_command_controller();
        let next = Rc::new(RefCell::new(None));
        let pending = next.clone();
        window
            .observe(&cx.entity(), cx, move |view, _, cx| {
                if let Some(pages) = pending.take() {
                    view.update(cx, |command: &mut Command, cx| {
                        command.sync(None, String::new(), pages, cx)
                    });
                }
            })
            .detach();
        let app = window.to_async(cx);
        let command = Command::new(
            "Search commands",
            CommandOptions {
                controller: Some(controller.clone()),
                pages: Some(Vec::new()),
                on_pages_change: Some(Rc::new(move |pages, _| {
                    next.replace(Some(pages.to_vec()));
                })),
                on_action: Some(Rc::new(move |value, _| {
                    if value == "back" {
                        let controller = controller.clone();
                        app.spawn(async move |cx| {
                            let _ = cx.update(|_, cx| controller.pop(Default::default(), cx));
                        })
                        .detach();
                    }
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .compose(pages(), cx)
        .input(
            CommandInput::new(move |state, editor| {
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.line)
                    .when_some(state.page.clone(), |host, page| {
                        host.child(
                            div().flex().pb_1().child(
                                div()
                                    .rounded_md()
                                    .px_2()
                                    .text_xs()
                                    .bg(colors.option_fill)
                                    .child(page),
                            ),
                        )
                    })
                    .child(editor)
            })
            .placeholder(|state| {
                if state.page.is_some() {
                    "Search… (Backspace to go back)".into()
                } else {
                    "What do you need?".into()
                }
            }),
        )
        .empty(variant::empty());
        command
            .list(CommandList::new(|_| div().p_1()))
            .item(move |props, state| {
                let key = props.value.as_str();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(32.))
                    .rounded_sm()
                    .when(state.highlighted, |row| row.bg(colors.option_fill))
                    .when(matches!(key, "theme" | "teams" | "back"), |row| {
                        row.child(
                            CommandItemIcon(CommandItemIconProps {
                                mirror: key == "back",
                            })
                            .bind(|_| icon(key)),
                        )
                    })
                    .child(props.label.clone())
            })
    });
    variant::frame(command)
}
