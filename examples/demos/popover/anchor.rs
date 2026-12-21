use crate::shared::styles::{self, check_icon};
use gpui::{App, Bounds, Context, Div, FocusHandle, Pixels, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    input::{Input, InputType},
    label::Label,
    platform::{Align, Anchor, VirtualAnchor},
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverContentProps, PopoverDescription,
        PopoverTitle, PopoverTrigger, PopoverTriggerProps,
    },
};
use std::{cell::Cell, rc::Rc};

struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    input: Rc<Cell<Bounds<Pixels>>>,
}

fn button(label: &'static str) -> Div {
    let colors = styles::colors();
    div()
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .cursor_pointer()
        .child(label)
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "search-filters".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| button("Filters").id("filters").aria_label("Search filters"),
        );
        let card = self.card.clone();
        let input = self.input.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            PopoverContentProps {
                align: Some(Align::Start),
                side_offset: Some(px(8.)),
                anchor: Some(Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || {
                    input.get()
                })))),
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
                    .child(PopoverTitle::bind(&card, "Filters", div().child("Filters")))
                    .child(PopoverDescription::bind(
                        &card,
                        "Show only these kinds of files.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Show only these kinds of files."),
                    ))
                    .children(
                        [
                            ("Documents", true),
                            ("Images", false),
                            ("Shared with me", true),
                        ]
                        .map(|(label, checked)| {
                            Label::new()
                                .map(styles::check_label)
                                .child(
                                    Checkbox::new()
                                        .id(label)
                                        .map(styles::checkbox)
                                        .default_checked(checked)
                                        .child(
                                            CheckboxIndicator::new()
                                                .map(styles::checkbox_indicator)
                                                .child(check_icon()),
                                        ),
                                )
                                .child(label)
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(PopoverClose::bind(
                                &card,
                                "cancel-filters",
                                None,
                                button("Cancel"),
                            ))
                            .child(PopoverClose::bind(
                                &card,
                                "apply-filters",
                                None,
                                button("Apply").bg(colors.ink).text_color(colors.paper),
                            )),
                    )
            },
        );
        let bounds = self.input.clone();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .on_children_prepainted(move |children, _, _| {
                        if let Some(rect) = children.first() {
                            bounds.set(*rect);
                        }
                    })
                    .child(
                        Input::new()
                            .r#type(InputType::Search)
                            .aria_label("Search files")
                            .placeholder("Search files…")
                            .w(px(208.))
                            .h(px(32.))
                            .px_2()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line),
                    ),
            )
            .child(trigger)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        input: Rc::default(),
    })
}
