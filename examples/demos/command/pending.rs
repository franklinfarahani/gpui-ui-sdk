use super::variant;
use crate::shared::{log, styles};
use gpui::{App, TimedTransformation, Window, div, prelude::*, px, svg};
use gpui_ui_sdk::command::*;
use std::{rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let executor = cx.background_executor().clone();
        let deploy_executor = executor.clone();
        let mut deploy = variant::page_item("deploy", "Deploy to production");
        deploy.0.on_select = Some(Rc::new(move |_, _| {
            let wait = deploy_executor.timer(Duration::from_millis(1200));
            Some(Box::pin(async move {
                wait.await;
                log("Deployed to production");
                Ok(())
            }))
        }));
        let mut sync = variant::page_item("sync", "Sync with server");
        sync.0.on_select = Some(Rc::new(move |_, _| {
            let wait = executor.timer(Duration::from_millis(600));
            Some(Box::pin(async move {
                wait.await;
                log("Couldn't sync: offline");
                Err("Offline".into())
            }))
        }));
        Command::new("Search actions", CommandOptions::default(), window, cx)
            .compose(
                vec![CommandPage(Default::default(), vec![deploy, sync])],
                cx,
            )
            .input(variant::input("Search actions…"))
            .list(CommandList::new(|_| div().p_1()))
            .item(move |props, state| {
                div()
                    .h(px(32.))
                    .px_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded_sm()
                    .when(state.highlighted, |row| row.bg(colors.option_fill))
                    .child(props.label.clone())
                    .when(state.pending, |row| {
                        row.child(svg()
                            .data(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-9-9" stroke="black" fill="none" stroke-width="2" stroke-linecap="round"/></svg>"#)
                            .size(px(14.))
                            .text_color(colors.muted)
                            .with_timed_transformation(TimedTransformation::rotation(
                                Duration::from_millis(650), Default::default()
                            )))
                    })
                    .when(!state.pending && state.error.is_some(), |row| {
                        row.child(
                            div()
                                .debug_selector(|| "retry-sync".into()).text_xs()
                                .text_color(colors.muted)
                                .child("Failed, try again"),
                        )
                    })
            })
    });
    variant::frame(command)
}
