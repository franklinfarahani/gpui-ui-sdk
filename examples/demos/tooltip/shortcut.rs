use crate::shared::{log, styles};
use gpui::{AnyElement, App, Context, Entity, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts, register_shortcut},
    tooltip::{
        Tooltip, TooltipContent, TooltipOptions, TooltipShortcut, TooltipTrigger,
        TooltipTriggerProps,
    },
};

struct Command {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    label: &'static str,
    text: &'static str,
    button_text: &'static str,
    message: &'static str,
}

impl Command {
    fn element(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let colors = styles::colors();
        let message = self.message;
        let button_text = self.button_text;
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            self.label.into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                label: Some(self.label.into()),
                text: Some(self.text.into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .id(button_text)
                    .role(gpui::Role::Button)
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .cursor_pointer()
                    .child(button_text)
                    .on_click(move |_, _, _| log(message))
            },
        );
        let mut shortcut_text = None;
        let _ = TooltipShortcut::bind(&self.tooltip, Default::default(), cx, |state| {
            shortcut_text = Some(state.text);
            gpui::Empty.into_any_element()
        });
        let text = self.text;
        let content = TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .text_sm()
                    .bg(colors.ink)
                    .text_color(colors.paper)
                    .child(text)
                    .children(shortcut_text.as_ref().map(|shortcut| {
                        div()
                            .rounded_sm()
                            .px_1()
                            .text_xs()
                            .bg(colors.paper)
                            .text_color(colors.ink)
                            .child(shortcut.clone())
                    }))
            },
        );
        div().child(trigger).children(content).into_any_element()
    }
}

struct Preview {
    commands: [Command; 2],
    shortcuts: Entity<Shortcuts>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        bind_shortcuts(
            div().pt_8().flex().gap_2().children(
                self.commands
                    .iter()
                    .map(|command| command.element(window, cx)),
            ),
            self.shortcuts.clone(),
            |_, _| Default::default(),
        )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let commands = [
            ("Save", "Save", "▣", "mod+s", "Saved"),
            (
                "Share",
                "Share with your team",
                "Share",
                "mod+shift+e",
                "Shared",
            ),
        ]
        .map(|(label, text, button_text, keys, message)| {
            let unregister = register_shortcut(
                keys,
                move |_, _, _| log(message),
                Default::default(),
                window,
                cx,
            );
            cx.on_release(move |_, cx| unregister(cx)).detach();
            Command {
                tooltip: Tooltip::new(
                    TooltipOptions {
                        shortcut: Some(keys.into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
                trigger: cx.focus_handle().tab_stop(true),
                content: cx.focus_handle(),
                label,
                text,
                button_text,
                message,
            }
        });
        Preview {
            commands,
            shortcuts: SHORTCUTS(window, cx),
        }
    })
}
