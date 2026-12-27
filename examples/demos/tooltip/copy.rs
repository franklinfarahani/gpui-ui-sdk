use crate::shared::styles;
use gpui::{App, ClipboardItem, Context, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::tooltip::{
    Tooltip, TooltipContent, TooltipOptions, TooltipTrigger, TooltipTriggerProps,
};
use std::{cell::Cell, rc::Rc};

const COMMAND: &str = "cargo add gpui-ui-sdk";

struct Preview {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    copied: Rc<Cell<bool>>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let label = if self.copied.get() { "Copied" } else { "Copy" };
        let view = cx.weak_entity();
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "copy-command".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some(label.into()),
                text: Some(label.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("copy-command")
                    .role(gpui::Role::Button)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .cursor_pointer()
                    .child(label)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(COMMAND.into()));
                        let _ = view.update(cx, |this, cx| {
                            this.copied.set(true);
                            cx.notify();
                        });
                    })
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
                    .child(label)
            },
        );
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .font_family(crate::shared::MONO_FONT)
                    .text_sm()
                    .child(COMMAND),
            )
            .child(trigger)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let copied = Rc::new(Cell::new(false));
        let reset = copied.clone();
        Preview {
            tooltip: Tooltip::new(
                TooltipOptions {
                    close_on_press: false,
                    on_open_change_complete: Some(Rc::new(move |open| {
                        if !open {
                            reset.set(false);
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            ),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            copied,
        }
    })
}
