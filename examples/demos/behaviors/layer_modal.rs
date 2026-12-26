// Adapted from UI SDK's modal layer example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
    platform::{BindLayerOptions, LayerDismissReason, bind_layer, bind_persistent_layer},
};

struct Timer {
    open: bool,
    modal: bool,
    count: usize,
    playing: bool,
}

impl Render for Timer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let player = cx.weak_entity();
        let open = cx.weak_entity();
        let counter = cx.weak_entity();
        let modal = cx.weak_entity();
        let panel = self.open.then(|| {
            let done = cx.weak_entity();
            let close = cx.weak_entity();
            let mut options = BindLayerOptions::new(move |reason, _, _, cx| {
                let reason = match reason {
                    LayerDismissReason::EscapeKey => "escape-key",
                    LayerDismissReason::OutsidePress => "outside-press",
                    LayerDismissReason::WindowBlur => "window-blur",
                };
                log(format!("Dismissed by {reason}"));
                let _ = close.update(cx, |this, cx| {
                    this.open = false;
                    cx.notify();
                });
            });
            options.modal = self.modal;
            options.top_layer = true;
            bind_layer(
                styles::stack()
                    .id("timer-panel")
                    .debug_selector(|| "timer-panel".to_string())
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .child("Remind me in 10 minutes.")
                    .child(styles::button(Button::new(), true).child("Done").on_click(
                        move |_, _, cx| {
                            log("Closed by done");
                            let _ = done.update(cx, |this, cx| {
                                this.open = false;
                                cx.notify();
                            });
                        },
                    )),
                options,
            )
        });
        styles::stack()
            .child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        Checkbox::new()
                            .map(styles::checkbox)
                            .checked(self.modal)
                            .on_checked_change(move |next, _, _, cx| {
                                let _ = modal.update(cx, |this, cx| {
                                    this.modal = *next == true.into();
                                    cx.notify();
                                });
                            })
                            .child(
                                CheckboxIndicator::new()
                                    .map(styles::checkbox_indicator)
                                    .child(styles::check_icon()),
                            ),
                    )
                    .child("Modal"),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        styles::button(Button::new(), false)
                            .child("Set a Timer")
                            .on_click(move |_, _, cx| {
                                let _ = open.update(cx, |this, cx| {
                                    this.open = true;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .child(format!("Count {}", self.count))
                            .on_click(move |_, _, cx| {
                                let _ = counter.update(cx, |this, cx| {
                                    this.count += 1;
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .children(panel)
            .child(bind_persistent_layer(
                styles::stack()
                    .child(if self.playing {
                        "Playing: Rain sounds"
                    } else {
                        "Paused"
                    })
                    .child(
                        styles::button(Button::new(), false)
                            .child(if self.playing { "Pause" } else { "Play" })
                            .on_click(move |_, _, cx| {
                                let _ = player.update(cx, |this, cx| {
                                    this.playing = !this.playing;
                                    cx.notify();
                                });
                            }),
                    ),
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Timer {
        open: false,
        modal: true,
        count: 0,
        playing: true,
    })
}
