use super::{Collapsible, CollapsiblePanel, card};
use crate::shared::{log, styles};
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    collapsible::{CollapsibleChangeOptions, CollapsibleController, create_collapsible_controller},
};

struct Owner {
    open: bool,
    controller: CollapsibleController,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let app = cx.to_async();
        let toggle = self.controller.clone();
        let done = self.controller.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                styles::button(Button::new(), false)
                    .child("Toggle")
                    .on_click(move |_, _, cx| {
                        let _ = toggle.toggle(CollapsibleChangeOptions::default(), cx);
                    }),
            )
            .child(card(
                Collapsible::new()
                    .open(self.open)
                    .controller(self.controller.clone())
                    .on_open_change(move |open, details| {
                        let owner = owner.clone();
                        let reason = details.reason;
                        app.spawn(async move |cx| {
                            cx.update(|cx| {
                                let _ = owner.update(cx, |owner, cx| {
                                    owner.open = open;
                                    log(format!(
                                        "{} ({reason:?})",
                                        if open { "Opened" } else { "Closed" }
                                    ));
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                    }),
                "Recovery codes",
                Some("Each code signs you in once"),
                CollapsiblePanel::new()
                    .child(
                        div().p_2().flex().flex_col().children(
                            ["P7QK-NX4M", "WJ3T-R6YD", "KH9V-F2CP", "ZS8B-M5GT"]
                                .map(|code| div().child(code)),
                        ),
                    )
                    .child(styles::button(Button::new(), false).child("Done").on_click(
                        move |_, window, cx| {
                            if done.close(CollapsibleChangeOptions::default(), cx) {
                                done.focus(window, cx);
                            }
                        },
                    )),
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("controlled-disclosure", cx, |_, _| Owner {
        open: false,
        controller: create_collapsible_controller(),
    })
}
