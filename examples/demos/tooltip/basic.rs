use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, canvas, div, point, prelude::*, px};
use gpui_ui_sdk::tooltip::{
    Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps,
};

const LABEL: &str = "Add to library";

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
            "bookmark".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some(LABEL.into()),
                text: Some(LABEL.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("tooltip-target")
                    .id("tooltip-bookmark")
                    .role(gpui::Role::Button)
                    .cursor_pointer()
                    .rounded_md()
                    .size(px(32.))
                    .border_1()
                    .border_color(colors.line)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                let mut path = gpui::PathBuilder::stroke(px(1.5));
                                let at = |x, y| bounds.origin + point(px(x), px(y));
                                path.move_to(at(3., 2.));
                                path.line_to(at(11., 2.));
                                path.line_to(at(11., 13.));
                                path.line_to(at(7., 10.));
                                path.line_to(at(3., 13.));
                                path.close();
                                if let Ok(path) = path.build() {
                                    window.paint_path(path, colors.ink);
                                }
                            },
                        )
                        .size(px(14.)),
                    )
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
                    .child(LABEL)
            },
        );
        div().pt_8().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        tooltip: Tooltip::new(
            TooltipOptions {
                default_open: true,
                ..Default::default()
            },
            window,
            cx,
        ),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}

#[cfg(test)]
mod tests {
    use super::LABEL;
    use crate::tests::{focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn initial_tooltip_closes_on_escape_without_releasing_trigger_focus(cx: &mut TestAppContext) {
        let view = mount("tooltip/basic", cx);
        assert!(!nodes("Tooltip", view).is_empty());
        press("tab escape", view);
        assert_eq!(focused(view)["label"], LABEL);
        assert!(nodes("Tooltip", view).is_empty());
    }
}
