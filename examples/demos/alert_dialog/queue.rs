use super::{Question, actions};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    dialog::{AlertDialogOptions, create_confirm},
    overlays::create_overlays,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let (confirm, alert) = window
        .use_state(cx, |window, cx| {
            let confirm = create_confirm::<&'static str>(Some(create_overlays()));
            let alert = Question::new(
                AlertDialogOptions {
                    controller: Some(confirm.controller.clone()),
                    ..Default::default()
                },
                window,
                cx,
            );
            (confirm, Rc::new(alert))
        })
        .read(cx)
        .clone();
    let review = styles::button(
        Button::new().id("review").child("Review Two Projects"),
        false,
    )
    .on_click(move |_, window, cx| {
        let acme = confirm.ask(Some("Acme"), None, window, cx);
        let globex = confirm.ask(Some("Globex"), None, window, cx);
        window
            .spawn(cx, async move |_| {
                let first = acme.await;
                let second = globex.await;
                log(format!(
                    "Acme: {}",
                    if first { "confirmed" } else { "canceled" }
                ));
                log(format!(
                    "Globex: {}",
                    if second { "confirmed" } else { "canceled" }
                ));
            })
            .detach();
    });
    let content = alert.surface(window, cx, |state, _, _| {
        alert
            .shell(
                format!("Archive {}?", state.payload.unwrap_or_default()),
                "Archived projects leave the active list. You can restore them later.",
            )
            .child(
                actions()
                    .child(alert.cancel("Cancel"))
                    .child(alert.answer("Archive")),
            )
    });
    div()
        .child(review)
        .children(alert.backdrop())
        .children(content)
}
