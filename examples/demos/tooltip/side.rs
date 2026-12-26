use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    platform::Side,
    tooltip::{Tooltip, TooltipContent, TooltipContentProps, TooltipTrigger, TooltipTriggerProps},
};

const LABEL: &str = "Add to library";

struct Tip {
    root: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    side: Side,
    text: &'static str,
}

struct Preview(Vec<Tip>);

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        div()
            .pt_12()
            .flex()
            .flex_col()
            .gap_3()
            .children(self.0.chunks(2).map(|tips| {
                div().flex().gap_2().children(tips.iter().map(|tip| {
                    let trigger = TooltipTrigger::bind(
                        Some(&tip.root),
                        tip.text.into(),
                        tip.trigger.clone(),
                        None,
                        TooltipTriggerProps {
                            text: Some(LABEL.into()),
                            label: Some(tip.text.into()),
                            ..Default::default()
                        },
                        window,
                        cx,
                        |_| {
                            div()
                                .id(tip.text)
                                .role(gpui::Role::Button)
                                .p_2()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .child(tip.text)
                        },
                    );
                    let content = TooltipContent::bind(
                        &tip.root,
                        tip.content.clone(),
                        TooltipContentProps {
                            side: Some(tip.side),
                            ..Default::default()
                        },
                        window,
                        cx,
                        move |_| {
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .text_sm()
                                .bg(colors.ink)
                                .text_color(colors.paper)
                                .child(LABEL)
                        },
                    );
                    div().child(trigger).children(content)
                }))
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        Preview(
            [
                (Side::Top, "Top"),
                (Side::Left, "Left"),
                (Side::Right, "Right"),
                (Side::Bottom, "Bottom"),
            ]
            .into_iter()
            .map(|(side, text)| Tip {
                root: Tooltip::new(Default::default(), window, cx),
                trigger: cx.focus_handle().tab_stop(true),
                content: cx.focus_handle(),
                side,
                text,
            })
            .collect(),
        )
    })
}
