use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::tooltip::{Tooltip, TooltipContent, TooltipTrigger, TooltipTriggerProps};

const DESCRIPTION: &str = "See what's new in 2.0";

struct Preview {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "changelog".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("Changelog".into()),
                text: Some(DESCRIPTION.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("changelog")
                    .role(gpui::Role::Link)
                    .underline()
                    .cursor_pointer()
                    .child("Changelog")
                    .on_click(|_, _, cx| cx.open_url("https://example.com/changelog"))
            },
        );
        let content = TooltipContent::bind(
            &self.tooltip,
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
                    .child(DESCRIPTION)
            },
        );
        div().pt_8().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        tooltip: Tooltip::new(Default::default(), window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
