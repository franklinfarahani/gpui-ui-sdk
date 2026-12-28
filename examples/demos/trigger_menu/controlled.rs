use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    token_input::TokenInput,
    trigger_menu::{
        TriggerArgument, TriggerBoundary, TriggerDefinition, TriggerMenu, TriggerMenuDataItem,
        TriggerMenuOptions, TriggerMenuParts,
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
            .id("controlled")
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
            TokenInput::new("Message", Vec::new(), window, cx).with_placeholder("Type @ or /…")
        });
        let focus = editor.read(cx).focus_handle(cx);
        let colors = styles::colors();
        let people = [
            ("hollis", "Hollis Grant"),
            ("ines", "Inès Moreau"),
            ("kofi", "Kofi Mensah"),
            ("wren", "Wren Takahashi"),
            ("tomasz", "Tomasz Wójcik"),
        ]
        .map(|(value, label)| TriggerMenuDataItem::new(value, label));
        let mut status = TriggerMenuDataItem::new("status", "status");
        status.arguments = vec![TriggerArgument {
            name: "status".into(),
            hint: Some("<status>".into()),
            required: true,
            items: Some(
                ["available", "busy", "away"]
                    .into_iter()
                    .map(|item| TriggerMenuDataItem::new(item, item))
                    .collect(),
            ),
            allow_custom_value: true,
        }];
        let mut slash = TriggerDefinition::new("/", vec![status]);
        slash.boundary = TriggerBoundary::Start;
        let app = cx.to_async();
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "Suggestions",
                focus,
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new("@", Vec::from(people)), slash],
                    open: Some(false),
                    shortcut: "ctrl+j".into(),
                    on_open_change: Some(Rc::new({
                        let view: gpui::WeakEntity<TriggerMenu> = cx.weak_entity();
                        let app = app.clone();
                        move |open, _, details| {
                            crate::shared::log(format!(
                                "{} ({:?})",
                                if open { "Opening" } else { "Closing" },
                                details.interaction.reason
                            ));
                            let view = view.clone();
                            app.spawn(async move |cx| {
                                let _ =
                                    view.update(cx, |menu, cx| menu.set_controlled_open(open, cx));
                            })
                            .detach();
                        }
                    })),
                    on_open_change_complete: Some(Rc::new(|open| {
                        crate::shared::log(if open { "Open" } else { "Closed" })
                    })),
                    on_query_change: Some(Rc::new(|query, details| {
                        let tail = details
                            .argument
                            .map_or_else(String::new, |argument| format!(" for {argument}"));
                        crate::shared::log(format!("Query “{query}”{tail}"));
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

        Preview { editor, menu }
    })
}
