use crate::shared::styles;
use gpui::{App, Context, Div, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Input,
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription,
        PopoverInitialFocus, PopoverTitle, PopoverTrigger, PopoverTriggerProps,
    },
};
use std::rc::Rc;

#[derive(Clone, Copy)]
enum Example {
    Rename,
    Publish,
    Status,
}

struct Preview {
    example: Example,
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    confirm: FocusHandle,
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
        let (label, title, description, initial_focus, final_focus) = match self.example {
            Example::Rename => (
                "Rename",
                "Rename file",
                "Focus starts in the first field.",
                PopoverInitialFocus::Auto,
                None,
            ),
            Example::Publish => (
                "Publish",
                "Publish changes?",
                "Focus starts on Publish, not Cancel.",
                PopoverInitialFocus::Handle(self.confirm.clone()),
                None,
            ),
            Example::Status => (
                "Status",
                "All systems normal",
                "Focus stays on the trigger.",
                PopoverInitialFocus::None,
                Some(PopoverInitialFocus::None),
            ),
        };
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            label.into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button(label),
        );
        let card = self.card.clone();
        let action = self.confirm.clone();
        let example = self.example;
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                initial_focus,
                final_focus,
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
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .shadow_lg()
                    .child(PopoverTitle::bind(&card, title, div().child(title)))
                    .child(PopoverDescription::bind(
                        &card,
                        description,
                        div().text_sm().text_color(colors.muted).child(description),
                    ))
                    .when(matches!(example, Example::Rename), |content| {
                        content.child(
                            Field::new()
                                .map(styles::field)
                                .child(FieldLabel::new().map(styles::field_label).child("Name"))
                                .child(
                                    Input::new()
                                        .default_value("Q3 roadmap.pdf")
                                        .h(px(32.))
                                        .px_2()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(colors.line),
                                ),
                        )
                    })
                    .when(!matches!(example, Example::Status), |content| {
                        content.child(
                            div()
                                .flex()
                                .justify_end()
                                .gap_2()
                                .child(PopoverClose::bind(&card, "cancel", None, button("Cancel")))
                                .child(PopoverClose::bind(
                                    &card,
                                    "confirm",
                                    None,
                                    button(if matches!(example, Example::Publish) {
                                        "Publish"
                                    } else {
                                        "Save"
                                    })
                                    .track_focus(&action)
                                    .bg(colors.ink)
                                    .text_color(colors.paper),
                                )),
                        )
                    })
            },
        );
        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    div().flex().flex_wrap().gap_2().children(
        [Example::Rename, Example::Publish, Example::Status].map(|example| {
            window.use_keyed_state(("focus-example", example as usize), cx, |window, cx| {
                Preview {
                    example,
                    card: Rc::new(Popover::new(Default::default(), window, cx)),
                    trigger: cx.focus_handle().tab_stop(true),
                    content: cx.focus_handle(),
                    confirm: cx.focus_handle().tab_stop(true),
                }
            })
        }),
    )
}
