use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::tooltip::{
    Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps,
    create_tooltip_controller,
};

const FORMATS: [(&str, &str); 3] = [("Bold", "B"), ("Italic", "I"), ("Underline", "U")];

struct Preview {
    tooltip: Tooltip<SharedString>,
    triggers: [FocusHandle; 3],
    content: FocusHandle,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let mut row = div()
            .id("formatting")
            .role(gpui::Role::Group)
            .aria_label("Formatting")
            .pt_9()
            .flex()
            .gap_2();
        for (index, (label, glyph)) in FORMATS.into_iter().enumerate() {
            row = row.child(TooltipTrigger::bind(
                None,
                label.into(),
                self.triggers[index].clone(),
                None,
                TooltipTriggerProps {
                    controller: Some(self.tooltip.api().clone()),
                    payload: Some(label.into()),
                    label: Some(label.into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| {
                    div()
                        .id(label)
                        .role(gpui::Role::Button)
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .when(index == 0, |d| d.font_weight(gpui::FontWeight::BOLD))
                        .when(index == 1, |d| d.italic())
                        .when(index == 2, |d| d.underline())
                        .child(glyph)
                },
            ));
        }
        row.children(TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |state| {
                div()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .rounded_md()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .children(state.payload)
            },
        ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let controller = create_tooltip_controller();
        Preview {
            tooltip: Tooltip::new(
                TooltipOptions {
                    controller: Some(controller),
                    ..Default::default()
                },
                window,
                cx,
            ),
            triggers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            content: cx.focus_handle(),
        }
    })
}
