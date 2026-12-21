use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::popover::{
    Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription, PopoverTitle,
    PopoverTrigger, PopoverTriggerProps,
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
            "inline".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("Feedback"),
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                inline: true,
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
                        "Send feedback",
                        div().child("Send feedback"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "The panel sits in the corner box, above its trigger.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("The panel sits in the corner box, above its trigger."),
                    ))
                    .child(div().flex().justify_end().child(PopoverClose::bind(
                        &card,
                        "close-feedback",
                        None,
                        button("Close"),
                    )))
            },
        );
        div()
            .w_full()
            .h(px(190.))
            .flex()
            .items_end()
            .justify_end()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap_2()
                    .children(content)
                    .child(trigger),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
