use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    platform::{ShortcutPlatform, is_apple},
};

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
                    .w(px(300.))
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
        let command = palette(window, cx, move |window, cx| {
            controller.close(Default::default(), None, window, cx);
        });
        Actions {
            popover,
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            command,
        }
    })
}

fn palette(
    window: &mut Window,
    cx: &mut App,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> Entity<Command> {
    let app = window.to_async(cx);
    let close = Rc::new(close);
    let colors = styles::colors();
    let platform = if is_apple(cx) {
        ShortcutPlatform::Apple
    } else {
        ShortcutPlatform::Other
    };
    let group = |label: &'static str, items: [(&str, &'static str, Option<&str>); 3]| {
        CommandEntry::Group(CommandDataGroup {
            label: label.into(),
            items: items
                .into_iter()
                .map(|(value, label, shortcut)| CommandDataItem {
                    value: value.into(),
                    label: label.into(),
                    disabled: value == "calculator",
                    shortcut: shortcut.map(String::from),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    };
    cx.new(|cx| {
        Command::new(
            "Search actions…",
            CommandOptions {
                on_action: Some(Rc::new(move |key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    let close = close.clone();
                    app.spawn(async move |cx| {
                        let _ = cx.update(|window, cx| close(window, cx));
                    })
                    .detach();
                    Box::pin(async { Ok(()) })
                })),
                items: vec![
                    group(
                        "Suggestions",
                        [
                            ("calendar", "Calendar", None),
                            ("emoji", "Search Emoji", None),
                            ("calculator", "Calculator", None),
                        ],
                    ),
                    CommandEntry::Separator,
                    group(
                        "Settings",
                        [
                            ("profile", "Profile", Some("mod+p")),
                            ("billing", "Billing", Some("mod+b")),
                            ("settings", "Settings", Some("mod+s")),
                        ],
                    ),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
        .input(CommandInput::new(move |_, editor| {
            div()
                .p_3()
                .border_b_1()
                .border_color(colors.line)
                .child(editor)
        }))
        .list(CommandList::new(|_| div().p_1().max_h(px(312.))))
        .empty(CommandEmpty::new(|_| {
            div().p_4().child("No results found.")
        }))
        .item(move |props, state| {
            let shortcut =
                CommandShortcut::state(&CommandShortcutProps::default(), props, platform);
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.surface_2))
                .when(state.disabled, |row| row.opacity(0.45))
                .child(props.label.clone())
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted)
                        .child(shortcut.text),
                )
        })
    })
}
