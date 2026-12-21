use crate::shared::{log, styles};
use gpui::{App, Context, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Input,
    platform::Side,
    tooltip::{
        Tooltip, TooltipContent, TooltipContentProps, TooltipOptions, TooltipTrigger,
        TooltipTriggerProps,
    },
};

const TIP: &str = "Add a title to publish";

struct Preview {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    title: SharedString,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let blocked = self.title.trim().is_empty();
        self.tooltip.configure(
            TooltipOptions {
                disabled: !blocked,
                ..Default::default()
            },
            window,
            cx,
        );
        let title = self.title.clone();
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "publish".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some("Publish".into()),
                text: blocked.then(|| TIP.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("publish")
                    .role(gpui::Role::Button)
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .child("Publish")
                    .when(blocked, |button| {
                        button
                            .opacity(0.55)
                            .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                    })
                    .when(!blocked, |button| {
                        button
                            .cursor_pointer()
                            .on_click(move |_, _, _| log(format!("Published “{}”", title.trim())))
                    })
            },
        );
        let content = TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            TooltipContentProps {
                side: Some(Side::Right),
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
                    .child(TIP)
            },
        );
        let preview = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_3()
            .child(
                Field::new()
                    .map(styles::field)
                    .child(
                        FieldLabel::new()
                            .map(styles::field_label)
                            .child("Post title"),
                    )
                    .child(
                        Input::new()
                            .value(self.title.clone())
                            .h(px(32.))
                            .px_2()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .on_value_change(move |value, _, _, cx| {
                                let _ = preview.update(cx, |this, cx| {
                                    this.title = value.clone();
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .child(trigger)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Preview {
        tooltip: Tooltip::new(Default::default(), window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        title: SharedString::default(),
    })
}
