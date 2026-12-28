use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::lists::{GroupType, ListFilter};
use gpui_ui_sdk::{
    token_input::TokenInput,
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuDataEntry, TriggerMenuDataGroup,
        TriggerMenuDataItem, TriggerMenuOptions, TriggerMenuParts, TriggerSpaces,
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
            .id("custom-items")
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
                .with_placeholder("Type @ and a first name…")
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
        let mut people = Vec::from(people);
        people[4].disabled = true;
        for person in &mut people {
            let first_name = person
                .label
                .split_whitespace()
                .next()
                .unwrap_or(person.label.as_ref());
            person.insert = Some(format!("@{first_name} ").into());
        }
        let mut here = TriggerMenuDataItem::new("here", "here");
        here.keywords = vec!["everyone".into(), "channel".into()];
        here.insert = Some("@here ".into());
        let mut mention = TriggerDefinition::new("@", Vec::new());
        mention.spaces = TriggerSpaces::Words(2);
        mention.max_length = 30;
        mention.pattern = Some(|ch| ch.is_alphabetic() || matches!(ch, '.' | '\'' | '-'));
        mention.filter = ListFilter::StartsWith;
        let entries = vec![
            TriggerMenuDataEntry::Group(TriggerMenuDataGroup {
                r#type: GroupType::Group,
                label: "People".into(),
                items: people,
            }),
            TriggerMenuDataEntry::Separator,
            TriggerMenuDataEntry::Item(here),
        ];
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "Suggestions",
                focus,
                TriggerMenuOptions {
                    triggers: vec![mention],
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
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(if item.value.as_ref() == "here" {
                            "♟ Notify everyone here".into()
                        } else {
                            item.label.clone()
                        })
                        .when(item.value.as_ref() != "here", |row| {
                            row.child(div().text_xs().text_color(colors.muted).child(
                                if state.disabled {
                                    "Deactivated".to_owned()
                                } else {
                                    format!("@{}", item.value)
                                },
                            ))
                        })
                        .map(|row| styles::search_option(row, state.highlighted))
                }),

                separator: Rc::new(move || div().h(gpui::px(1.)).my_1().bg(colors.line)),
                ..Default::default()
            })
            .with_data("@", entries);
            menu.follow_token_editor(Some(&editor), cx);
            menu
        });

        Preview { editor, menu }
    })
}
