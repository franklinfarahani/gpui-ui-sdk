use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::popover::{
    Popover, PopoverContent, PopoverContentProps, PopoverDescription, PopoverOptions, PopoverTitle,
    PopoverTrigger, PopoverTriggerProps,
};
use std::rc::Rc;
use std::time::Duration;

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
            "hover".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("@kofi"),
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                side_offset: Some(px(8.)),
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
                        "Kofi Mensah",
                        div().child("Kofi Mensah"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Engineering manager, platform team.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Engineering manager, platform team."),
                    ))
                    .child(
                        div().flex().justify_end().child(
                            button("Follow")
                                .id("follow-kofi")
                                .on_click(|_, _, _| crate::shared::log("Followed @kofi")),
                        ),
                    )
            },
        );
        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(
            PopoverOptions {
                open_on_hover: true,
                delay: Some(Duration::from_millis(200)),
                close_delay: Some(Duration::from_millis(150)),
                ..Default::default()
            },
            window,
            cx,
        )),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
