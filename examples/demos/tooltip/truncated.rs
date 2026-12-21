use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, TextRun, Window, div, prelude::*, px};
use gpui_ui_sdk::tooltip::{
    Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps, TooltipType,
};

const FILES: [&str; 4] = [
    "Quarterly report, final revised version for the board.pdf",
    "Notes.txt",
    "Design review recording, October 2nd.mp4",
    "Budget.xlsx",
];

struct FileRow {
    name: &'static str,
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
}

impl Render for FileRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let name = self.name;
        let width = px(164.);
        let font_size = px(14.);
        let font = window.text_style().font();
        let layout = window.text_system().shape_line(
            name.into(),
            font_size,
            &[TextRun {
                len: name.len(),
                font,
                color: colors.ink.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        self.tooltip.configure(
            TooltipOptions {
                disabled: layout.width <= width,
                r#type: Some(TooltipType::Label),
                ..Default::default()
            },
            window,
            cx,
        );
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            name.into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                text: Some(name.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id(name)
                    .role(gpui::Role::Label)
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_1()
                    .rounded_sm()
                    .child("▤")
                    .child(div().w(width).text_size(font_size).truncate().child(name))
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
                    .child(name)
            },
        );
        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    div().flex().flex_col().gap_1().children(FILES.map(|name| {
        window.use_keyed_state(name, cx, |window, cx| FileRow {
            name,
            tooltip: Tooltip::new(Default::default(), window, cx),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
        })
    }))
}
