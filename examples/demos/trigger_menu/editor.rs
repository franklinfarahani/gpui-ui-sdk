use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::trigger_menu::{
    TriggerDefinition, TriggerMenu, TriggerMenuDataItem, TriggerMenuOptions, TriggerMenuParts,
};
use gpui_ui_sdk::{
    input::editor::{Textarea, TextareaOptions},
    text::text_field_adapter,
};
use std::rc::Rc;

struct Preview {
    editor: Entity<Textarea>,
    menu: Entity<TriggerMenu>,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.clone();
        let editor = self.editor.clone();

        div()
            .id("editor")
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
            .child(div().text_sm().child("Notes"))
            .child(self.editor.clone())
            .child(self.menu.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let editor = cx.new(|cx| {
            Textarea::new(
                TextareaOptions {
                    label: "Notes".into(),
                    placeholder: "Type @ to mention someone…".into(),
                    ..Default::default()
                },
                cx,
            )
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
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "Suggestions",
                focus,
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new("@", Vec::from(people))],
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
            menu.follow_editor(Rc::new(text_field_adapter(&editor)), window, cx);
            menu
        });

        Preview { editor, menu }
    })
}
