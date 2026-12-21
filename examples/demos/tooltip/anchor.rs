use crate::shared::styles;
use gpui::{App, Bounds, Context, FocusHandle, Pixels, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Input,
    platform::{Align, Anchor, Side, VirtualAnchor},
    tooltip::{Tooltip, TooltipContent, TooltipContentProps, TooltipTrigger, TooltipTriggerProps},
};
use std::{cell::Cell, rc::Rc};

const HELP: &str = "We send a POST request here for every new order.";

struct Preview {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    field_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let field_bounds = self.field_bounds.clone();
        let anchor = Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || field_bounds.get())));
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "webhook-help".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("About webhooks".into()),
                text: Some(HELP.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("webhook-help")
                    .role(gpui::Role::Button)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child("ⓘ")
            },
        );
        let content = TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            TooltipContentProps {
                anchor: Some(anchor),
                side: Some(Side::Bottom),
                align: Some(Align::Start),
                ..Default::default()
            },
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
                    .child(HELP)
            },
        );
        let field_bounds = self.field_bounds.clone();
        Field::new()
            .map(styles::field)
            .child(
                FieldLabel::new()
                    .map(styles::field_label)
                    .child("Webhook URL"),
            )
            .child(
                div()
                    .on_children_prepainted(move |bounds, _, _| {
                        if let Some(bounds) = bounds.first() {
                            field_bounds.set(*bounds);
                        }
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Input::new()
                                    .placeholder("https://")
                                    .h(px(32.))
                                    .px_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(colors.line),
                            )
                            .child(trigger),
                    ),
            )
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        tooltip: Tooltip::new(Default::default(), window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        field_bounds: Rc::default(),
    })
}
