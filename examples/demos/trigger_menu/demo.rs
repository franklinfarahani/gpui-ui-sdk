use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    token_input::TokenInput,
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuDataItem, TriggerMenuOptions, TriggerMenuParts,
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
            .id("mention-demo")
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
    preview(
        window,
        cx,
        "Type @ to mention someone…",
        || {
            let people = [
                ("hollis", "Hollis Grant"),
                ("ines", "Inès Moreau"),
                ("kofi", "Kofi Mensah"),
                ("wren", "Wren Takahashi"),
                ("tomasz", "Tomasz Wójcik"),
            ]
            .map(|(value, label)| TriggerMenuDataItem::new(value, label));
            TriggerDefinition::new("@", Vec::from(people))
        },
        false,
    )
}

pub(super) fn preview(
    window: &mut Window,
    cx: &mut App,
    placeholder: &'static str,
    rule: impl FnOnce() -> TriggerDefinition,
    virtualized: bool,
) -> impl IntoElement {
    window.use_keyed_state(placeholder, cx, |window, cx| {
        let rule = rule();
        let editor = cx.new(|cx| {
            TokenInput::new("Message", Vec::new(), window, cx).with_placeholder(placeholder)
        });
        let focus = editor.read(cx).focus_handle(cx);
        let colors = styles::colors();
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "People",
                focus,
                TriggerMenuOptions {
                    triggers: vec![rule],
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
                empty: Rc::new(|_| div().px_2().child("No one found")),
                ..Default::default()
            });
            if virtualized {
                menu = menu.with_virtualized_rows(gpui::px(32.));
            }
            menu.follow_token_editor(Some(&editor), cx);
            menu
        });
        Preview { editor, menu }
    })
}
