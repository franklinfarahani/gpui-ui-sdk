use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::popover::{
    Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription, PopoverOptions,
    PopoverTitle, PopoverTrigger, PopoverTriggerProps,
};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Input,
    popover::PopoverPresentation,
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
            "presentation".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("Add Reminder"),
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps::default(),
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
                        "New reminder",
                        div().child("New reminder"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "We'll notify you at the time you pick.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("We'll notify you at the time you pick."),
                    ))
                    .child(
                        Field::new()
                            .map(styles::field)
                            .child(
                                FieldLabel::new()
                                    .map(styles::field_label)
                                    .child("Remind me to"),
                            )
                            .child(
                                Input::new()
                                    .default_value("Send the Q3 roadmap")
                                    .h(px(32.))
                                    .px_2()
                                    .border_1()
                                    .border_color(colors.line)
                                    .rounded_md(),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(PopoverClose::bind(
                                &card,
                                "cancel-reminder",
                                None,
                                button("Cancel"),
                            ))
                            .child(PopoverClose::bind(
                                &card,
                                "save-reminder",
                                None,
                                button("Save").bg(colors.ink).text_color(colors.paper),
                            )),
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
                presentation: Some(PopoverPresentation::Sheet),
                ..Default::default()
            },
            window,
            cx,
        )),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
