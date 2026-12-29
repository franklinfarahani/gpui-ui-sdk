use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::date::{NameWidth, date_parts, month_names, today_date};
use gpui_ui_sdk::{
    button::Button,
    kernel::ChangeReason,
    token_input::TokenInput,
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuController, TriggerMenuDataItem,
        TriggerMenuOpenOptions, TriggerMenuOptions, TriggerMenuParts, create_trigger_menu_controller,
    },
};
use std::rc::Rc;

struct Preview {
    editor: Entity<TokenInput>,
    menu: Entity<TriggerMenu>,
    controller: TriggerMenuController,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.clone();
        let editor = self.editor.clone();

        let mention = self.controller.clone();
        let insert = self.controller.clone();
        let button = |label: &'static str| {
            styles::button(Button::new(), false)
                .id(label)
                .aria_label(label)
                .child(label)
        };
        div()
            .id("controller")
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
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(button("Mention").on_click(move |_, window, cx| {
                        let closed = mention.open(
                            TriggerMenuOpenOptions {
                                trigger: Some("@".into()),
                                ..Default::default()
                            },
                            window,
                            cx,
                        );
                        cx.spawn(async move |_| {
                            let reason = ChangeReason::from(closed.await.reason);
                            log(format!("Closed ({})", reason.as_str()));
                        })
                        .detach();
                    }))
                    .child(button("Insert Date").on_click(move |_, window, cx| {
                        insert.focus(window, cx);
                        let today = today_date(None);
                        if let Some(date) = date_parts(today.as_str()) {
                            let months = month_names(Some("en-US"), NameWidth::Long);
                            if let Some(month) = usize::try_from(date.month - 1)
                                .ok()
                                .and_then(|index| months.get(index))
                            {
                                insert.insert(format!("{month} {}", date.day), window, cx);
                            }
                        }
                    })),
            )
            .child(div().text_sm().child("Message"))
            .child(self.editor.clone())
            .child(self.menu.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let editor = cx.new(|cx| {
            TokenInput::new("Message", Vec::new(), window, cx).with_placeholder("Write a message…")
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
        let controller = create_trigger_menu_controller();
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "Suggestions",
                focus,
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new("@", Vec::from(people))],
                    controller: Some(controller.clone()),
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

        Preview {
            editor,
            menu,
            controller,
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::shared::LOGGED;
    use crate::tests::{focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn mention_button_opens_the_editor_and_logs_the_close_result(cx: &mut TestAppContext) {
        let view = mount("trigger-menu/controller", cx);
        press("tab", view);
        assert_eq!(focused(view)["label"], "Mention");
        press("enter", view);
        assert_eq!(focused(view)["value"], "@");
        assert_eq!(nodes("ListBoxOption", view).len(), 5);
        assert!(LOGGED.take().is_empty());
        press("down enter", view);
        assert!(nodes("ListBoxOption", view).is_empty());
        assert_eq!(LOGGED.take(), ["Closed (item-press)"]);
    }
}
