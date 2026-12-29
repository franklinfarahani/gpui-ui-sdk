use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    lists::AsyncOptionsStatus,
    token_input::TokenInput,
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuContent, TriggerMenuDataEntry,
        TriggerMenuOptions, TriggerMenuParts,
    },
};
use std::{rc::Rc, time::Duration};

const CHANNELS: &[&str] = &[
    "announcements",
    "design",
    "design-reviews",
    "engineering",
    "general",
    "launches",
    "support",
];

struct Preview {
    editor: Entity<TokenInput>,
    menu: Entity<TriggerMenu>,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.clone();
        let menu = self.menu.clone();
        div()
            .id("channel-demo")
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
        let colors = styles::colors();
        let executor = cx.background_executor().clone();
        let editor = cx.new(|cx| {
            TokenInput::new("Message", Vec::new(), window, cx)
                .with_placeholder("Type # to link a channel…")
        });
        let focus = editor.read(cx).focus_handle(cx);
        let mut trigger = TriggerDefinition::new("#", Vec::new());
        trigger.r#type = "channel".into();
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "Channels",
                focus,
                TriggerMenuOptions {
                    triggers: vec![trigger],
                    ..Default::default()
                },
                window,
                cx,
            )
            .with_loader("#", move |query| {
                let wait = executor.timer(Duration::from_millis(600));
                async move {
                    wait.await;
                    let query = query.to_lowercase();
                    Ok(CHANNELS
                        .iter()
                        .copied()
                        .filter(|channel| channel.contains(&query))
                        .map(|channel| TriggerMenuDataEntry::Text(channel.into()))
                        .collect())
                }
            })
            .content(TriggerMenuContent::new(Default::default(), move |state| {
                div()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .shadow_lg()
                    .when(*state.status == AsyncOptionsStatus::Loading, |shell| {
                        shell.opacity(0.65)
                    })
            }))
            .parts(TriggerMenuParts {
                item: Rc::new(move |item, state| {
                    div()
                        .px_2()
                        .py_1()
                        .child(item.label.clone())
                        .map(|row| styles::search_option(row, state.highlighted))
                }),
                empty: Rc::new(|state| {
                    div()
                        .px_2()
                        .child(format!("No channels match “{}”", state.query))
                }),
                status: Some(Rc::new(move |state| {
                    div().px_2().text_sm().text_color(colors.muted).when_some(
                        match (state.loading, state.count) {
                            (true, _) => Some("Loading channels…".to_owned()),
                            (false, 0) => None,
                            (false, 1) => Some("1 channel".to_owned()),
                            (false, count) => Some(format!("{count} channels")),
                        },
                        |status, message| {
                            status.child(
                                div()
                                    .id("channel-count")
                                    .role(gpui::Role::Label)
                                    .aria_label(message.clone())
                                    .child(message),
                            )
                        },
                    )
                })),
                ..Default::default()
            });
            menu.follow_token_editor(Some(&editor), cx);
            menu
        });
        Preview { editor, menu }
    })
}
