use crate::shared::{
    log,
    styles::{self, check_icon},
};
use gpui::{App, Bounds, Context, FocusHandle, Pixels, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    kernel::InputEvent,
    label::Label,
    tooltip::{Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps},
};
use std::{cell::Cell, rc::Rc};

struct Preview {
    card: Tooltip,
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
            TooltipOptions {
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
        let trigger = TooltipTrigger::bind(
            Some(&self.card),
            "export".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("Export".into()),
                text: Some("Download as CSV".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("export")
                    .role(gpui::Role::Button)
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child("Export")
            },
        );
        let content = TooltipContent::bind(
            &self.card,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                div()
                    .rounded_sm()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .child("Download as CSV")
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
        card: Tooltip::new(
            TooltipOptions {
                open: Some(false),
                ..Default::default()
            },
            window,
            cx,
        ),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        open: false,
        controls: Rc::default(),
    })
}
