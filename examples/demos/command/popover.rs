use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::Command;

use gpui::{Context, Entity, FocusHandle, Focusable, Render};
use gpui_ui_sdk::popover::{
    Popover, PopoverContent, PopoverContentProps, PopoverInitialFocus, PopoverTrigger,
};
use std::rc::Rc;
struct Actions {
    popover: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    command: Entity<Command>,
}
impl Render for Actions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let trigger = PopoverTrigger::bind(
            Some(&self.popover),
            "actions".into(),
            self.trigger.clone(),
            None,
            Default::default(),
            window,
            cx,
            |_| {
                div()
                    .px_3()
                    .py_2()
                    .cursor_pointer()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .child("Actions")
            },
        );
        let command = self.command.clone();
        let content = PopoverContent::bind(
            &self.popover,
            self.content.clone(),
            PopoverContentProps {
                initial_focus: PopoverInitialFocus::Handle(command.focus_handle(cx)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .w(px(256.))
                    .max_w_full()
                    .rounded_md()
                    .bg(colors.paper)
                    .border_1()
                    .border_color(colors.line)
                    .child(command.clone())
            },
        );
        div().child(trigger).children(content)
    }
}
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let popover = Rc::new(Popover::new(Default::default(), window, cx));
        let controller = popover.api().clone();
        let command = super::variant::popup(
            "Search actions",
            "Search actions…",
            window,
            cx,
            move |key, window, cx| {
                crate::shared::log(format!("Ran {key}"));
                controller.close(Default::default(), None, window, cx);
            },
        );
        Actions {
            popover,
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            command,
        }
    })
}
