use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::popover::{
    Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription, PopoverOptions,
    PopoverTitle, PopoverTrigger, PopoverTriggerProps,
};
use std::rc::Rc;

struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
}

fn button(label: &'static str) -> Div {
    let colors = styles::colors();
    div()
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(colors.paper)
        .cursor_pointer()
        .child(label)
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "updates".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("What's New"),
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                keep_mounted: true,
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .w(px(260.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .bg(colors.paper)
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .shadow_lg()
                    .child(PopoverTitle::bind(
                        &card,
                        "What's new",
                        div().child("What's new"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Comments now support threads and reactions.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Comments now support threads and reactions."),
                    ))
                    .child(div().flex().justify_end().child(PopoverClose::bind(
                        &card,
                        "ack-updates",
                        None,
                        button("Got It").bg(colors.ink).text_color(colors.paper),
                    )))
            },
        );
        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(
            PopoverOptions {
                exit_duration: std::time::Duration::from_millis(160),
                on_open_change: Some(Rc::new(|open, _| {
                    crate::shared::log(if open { "Opening" } else { "Closing" })
                })),
                on_open_change_complete: Some(Rc::new(|open| {
                    crate::shared::log(if open { "Open" } else { "Closed" })
                })),
                ..Default::default()
            },
            window,
            cx,
        )),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
