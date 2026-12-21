use crate::shared::{
    log,
    styles::{self, check_icon},
};
use gpui::{App, Bounds, Context, FocusHandle, Pixels, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    field::{Field, FieldLabel},
    input::Input,
    kernel::InputEvent,
    label::Label,
    popover::{
        Popover, PopoverClose, PopoverContent, PopoverDescription, PopoverOptions, PopoverTitle,
        PopoverTrigger, PopoverTriggerProps,
    },
};
use std::{cell::Cell, rc::Rc};

struct Preview {
    card: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    open: bool,
    controls: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let app = cx.to_async();
        let owner = cx.weak_entity();
        let bounds = self.controls.clone();
        self.card.configure(
            PopoverOptions {
                open: Some(self.open),
                on_open_change: Some(Rc::new(move |open, details| {
                    let pointer =
                        details
                            .interaction
                            .event
                            .as_ref()
                            .and_then(|event| match event {
                                InputEvent::MouseDown(event) => Some(event.position),
                                InputEvent::MouseMove(event) => Some(event.position),
                                InputEvent::Click(event) => Some(event.position()),
                                _ => None,
                            });
                    if pointer.is_some_and(|point| bounds.get().contains(&point)) {
                        details.cancel();
                        return;
                    }
                    let owner = owner.clone();
                    log(format!(
                        "{} ({:?})",
                        if open { "Opened" } else { "Closed" },
                        details.interaction.reason
                    ));
                    app.spawn(async move |cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.open = open;
                            cx.notify();
                        });
                    })
                    .detach();
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let owner = cx.weak_entity();
        let bounds = self.controls.clone();
        let check = div()
            .on_children_prepainted(move |children, _, _| {
                if let Some(rect) = children.first() {
                    bounds.set(*rect);
                }
            })
            .child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        Checkbox::new()
                            .map(styles::checkbox)
                            .checked(self.open)
                            .on_checked_change(move |next, _, _, cx| {
                                let open = *next == true.into();
                                let _ = owner.update(cx, |this, cx| {
                                    this.open = open;
                                    cx.notify();
                                });
                            })
                            .child(
                                CheckboxIndicator::new()
                                    .map(styles::checkbox_indicator)
                                    .child(check_icon()),
                            ),
                    )
                    .child("Open"),
            );
        let trigger = PopoverTrigger::bind(
            Some(&self.card),
            "set-status".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps::default(),
            window,
            cx,
            |_| {
                div()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .cursor_pointer()
                    .child("Set Status")
            },
        );
        let card = self.card.clone();
        let content = PopoverContent::bind(
            &self.card,
            self.content.clone(),
            Default::default(),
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
                    .child(PopoverTitle::bind(
                        &card,
                        "Set a status",
                        div().child("Set a status"),
                    ))
                    .child(PopoverDescription::bind(
                        &card,
                        "Your team sees it next to your name.",
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child("Your team sees it next to your name."),
                    ))
                    .child(
                        Field::new()
                            .map(styles::field)
                            .child(FieldLabel::new().map(styles::field_label).child("Status"))
                            .child(
                                Input::new()
                                    .default_value("In a meeting")
                                    .h(px(32.))
                                    .px_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(colors.line),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(PopoverClose::bind(
                                &card,
                                "cancel-status",
                                None,
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(colors.line)
                                    .child("Cancel"),
                            ))
                            .child(PopoverClose::bind(
                                &card,
                                "save-status",
                                None,
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(colors.ink)
                                    .text_color(colors.paper)
                                    .child("Save"),
                            )),
                    )
            },
        );
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_2()
            .child(check)
            .child(trigger)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        card: Rc::new(Popover::new(
            PopoverOptions {
                open: Some(false),
                ..Default::default()
            },
            window,
            cx,
        )),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        open: false,
        controls: Rc::default(),
    })
}
