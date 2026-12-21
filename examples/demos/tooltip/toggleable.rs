use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::tooltip::{
    Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps,
};

const STORAGE_INFO: &str = "Files in the trash still use storage.";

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
            "storage-info".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("About storage".into()),
                text: Some(STORAGE_INFO.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("storage-info")
                    .role(gpui::Role::Button)
                    .size(px(24.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .child("i")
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
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .text_sm()
                    .child(STORAGE_INFO)
            },
        );
        div()
            .pt_8()
            .flex()
            .gap_2()
            .items_center()
            .child("Storage")
            .child(trigger)
            .children(content)
            .child(
                div()
                    .text_sm()
                    .text_color(colors.muted)
                    .child("12.4 of 15 GB used"),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        tooltip: Tooltip::new(
            TooltipOptions {
                toggleable: true,
                ..Default::default()
            },
            window,
            cx,
        ),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
