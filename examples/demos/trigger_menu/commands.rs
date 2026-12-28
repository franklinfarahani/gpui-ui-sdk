use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::token_input::TokenSubmitted;
use gpui_ui_sdk::{
    token_input::TokenInput,
    trigger_menu::{
        TriggerAfter, TriggerArgument, TriggerBoundary, TriggerDefinition, TriggerMenu,
        TriggerMenuDataItem, TriggerMenuOptions, TriggerMenuParts,
    },
};
use std::rc::Rc;

struct Preview {
    editor: Entity<TokenInput>,
    menu: Entity<TriggerMenu>,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.clone();
        let editor = self.editor.clone();

        div()
            .id("commands")
            .flex()
            .flex_col()
            .gap_2()
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if editor.read(cx).focus_handle(cx).is_focused(window)
                    && menu.update(cx, |menu, cx| menu.handle_key(&event.keystroke, cx))
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child(div().text_sm().child("Message"))
            .child(self.editor.clone())
            .child(self.menu.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let editor = cx.new(|cx| {
            TokenInput::new("Message", Vec::new(), window, cx)
                .with_placeholder("Type / for commands…")
        });
        let focus = editor.read(cx).focus_handle(cx);
        let colors = styles::colors();
        fn choices(values: &[&'static str]) -> Vec<TriggerMenuDataItem> {
            values
                .iter()
                .copied()
                .map(|value| TriggerMenuDataItem::new(value, value))
                .collect()
        }
        let mut status = TriggerMenuDataItem::new("status", "status");
        status.arguments = vec![
            TriggerArgument {
                name: "status".into(),
                hint: Some("<status>".into()),
                required: true,
                items: Some(choices(&["available", "busy", "away"])),
                allow_custom_value: true,
            },
            TriggerArgument {
                name: "until".into(),
                hint: Some("[until]".into()),
                required: false,
                items: Some(choices(&["30m", "1h", "4h", "today"])),
                allow_custom_value: false,
            },
        ];
        let mut search = TriggerMenuDataItem::new("search", "search");
        search.arguments = vec![TriggerArgument {
            required: true,
            hint: Some("<query>".into()),
            ..TriggerArgument::new("query")
        }];
        let mut away = TriggerMenuDataItem::new("away", "away");
        away.after = TriggerAfter::Submit;
        let mut slash = TriggerDefinition::new(
            "/",
            vec![
                status,
                search,
                away,
                TriggerMenuDataItem::new("clear", "clear"),
            ],
        );
        slash.boundary = TriggerBoundary::Start;
        slash.r#type = "command".into();
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "Suggestions",
                focus,
                TriggerMenuOptions {
                    triggers: vec![slash],
                    on_select: Some(Rc::new(|details| {
                        let mut command = format!("Chose /{}", details.item.value);
                        for value in details.arguments.values() {
                            command.push(' ');
                            command.push_str(value);
                        }
                        crate::shared::log(command);
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(TriggerMenuParts {
                list: Rc::new(move || {
                    div()
                        .p_1()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .shadow_lg()
                }),
                item: Rc::new(move |item, state| {
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_color(colors.ink)
                        .child(item.label.clone())
                        .map(|row| styles::search_option(row, state.highlighted))
                }),

                ..Default::default()
            });
            menu.follow_token_editor(Some(&editor), cx);
            menu
        });
        cx.subscribe(&editor, |_, editor, _: &TokenSubmitted, cx| {
            crate::shared::log(format!("Sent {}", editor.read(cx).text()));
        })
        .detach();
        Preview { editor, menu }
    })
}
