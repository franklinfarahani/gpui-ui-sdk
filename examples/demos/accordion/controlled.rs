// Adapted from UI SDK's controlled Accordion example (Apache-2.0).
use super::{Accordion, AccordionItem, item, section};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    accordion::{AccordionController, create_accordion_controller},
    button::Button,
};

struct Owner {
    value: Vec<SharedString>,
    confirming: bool,
    accordion: AccordionController,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let review = self.accordion.clone();
        let owner = cx.weak_entity();
        let confirm = owner.clone();
        let app = cx.to_async();
        let schedule = app.clone();
        styles::stack()
            .child(
                styles::button(Button::new(), false)
                    .child("Review security")
                    .on_click(move |_, _, cx| {
                        review.open("security", Default::default(), cx);
                    }),
            )
            .when(self.confirming, |view| {
                view.child("Close the security settings?").child(
                    styles::row()
                        .child(
                            styles::button(Button::new(), false)
                                .child("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirming = false;
                                    cx.notify();
                                })),
                        )
                        .child(styles::button(Button::new(), true).child("Close").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.value.retain(|value| value != "security");
                                this.confirming = false;
                                cx.notify();
                            }),
                        )),
                )
            })
            .child(
                div()
                    .id("account-settings")
                    .max_h(gpui::px(215.))
                    .overflow_y_scroll()
                    .child(
                        Accordion::new()
                            .multiple(true)
                            .controller(self.accordion.clone())
                            .value(self.value.clone())
                            .on_value_change(move |items, _| {
                                let items = items.to_vec();
                                let owner = owner.clone();
                                app.spawn(async move |cx| {
                                    cx.update(|cx| {
                                        let _ = owner.update(cx, |this, cx| {
                                            this.value = items;
                                            cx.notify();
                                        });
                                    });
                                })
                                .detach();
                            })
                            .child(item(
                                "account",
                                "Account",
                                "Your name, email address and profile photo.",
                            ))
                            .child(section(
                                AccordionItem::new().value("security").on_open_change(
                                    move |open, details| {
                                        if !open {
                                            details.cancel();
                                            let confirm = confirm.clone();
                                            schedule
                                                .spawn(async move |cx| {
                                                    cx.update(|cx| {
                                                        let _ = confirm.update(cx, |this, cx| {
                                                            this.confirming = true;
                                                            cx.notify();
                                                        });
                                                    });
                                                })
                                                .detach();
                                        }
                                    },
                                ),
                                "Security",
                                div().p_2().child(
                                    "Your password, passkeys and two-factor authentication.",
                                ),
                            ))
                            .child(item(
                                "sessions",
                                "Sessions",
                                "Devices signed in to your account in the last 30 days.",
                            )),
                    ),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Owner {
        value: vec!["account".into()],
        confirming: false,
        accordion: create_accordion_controller(),
    })
}
