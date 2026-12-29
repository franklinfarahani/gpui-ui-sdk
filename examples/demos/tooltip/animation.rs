use crate::shared::{log, styles};
use gpui::{
    Animation, AnimationExt, App, Context, FocusHandle, Render, Window, div, prelude::*, px,
};
use gpui_ui_sdk::tooltip::{
    Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps,
};
use std::{rc::Rc, time::Duration};

struct Preview {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let reduced_motion = cx.reduce_motion();
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "archive".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("Archive".into()),
                text: Some("Archive".into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .id("archive")
                    .role(gpui::Role::Button)
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .px_3()
                    .py_2()
                    .child("▣")
            },
        );
        let content = TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |state| {
                let text = div()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .child("Archive");
                if state.open && state.instant {
                    div().child(text)
                } else {
                    let id = if state.open {
                        "archive-enter"
                    } else {
                        "archive-exit"
                    };
                    div().child(
                        text.relative().with_animation(
                            id,
                            Animation::new(Duration::from_millis(150))
                                .with_easing(|progress| 1. - (1. - progress).powi(3)),
                            move |text, progress| {
                                let visible = if state.open { progress } else { 1. - progress };
                                text.opacity(visible)
                                    .when(!reduced_motion, |text| text.top(px(4. * (1. - visible))))
                            },
                        ),
                    )
                }
            },
        );
        div().pt_8().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        tooltip: Tooltip::new(
            TooltipOptions {
                transition_duration: Duration::from_millis(150),
                on_open_change: Some(Rc::new(|open, _| {
                    log(if open { "Opening" } else { "Closing" })
                })),
                on_open_change_complete: Some(Rc::new(|open| {
                    log(if open { "Open" } else { "Closed" })
                })),
                ..Default::default()
            },
            window,
            cx,
        ),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
