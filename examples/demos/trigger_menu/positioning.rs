use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui::{Bounds, Pixels, px};
use gpui_ui_sdk::platform::{Align, Anchor, Side, VirtualAnchor};
use gpui_ui_sdk::{
    token_input::TokenInput,
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuContent, TriggerMenuContentProps,
        TriggerMenuDataItem, TriggerMenuOptions, TriggerMenuParts,
    },
};
use std::cell::Cell;
use std::rc::Rc;

struct Preview {
    editor: Entity<TokenInput>,
    menu: Entity<TriggerMenu>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.clone();
        let editor = self.editor.clone();
        let bounds = self.bounds.clone();
        div()
            .on_children_prepainted(move |children, _, _| {
                if children.len() >= 2 {
                    bounds.set(children[0].union(&children[1]));
                }
            })
            .id("positioning")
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
            .child(div().text_sm().child("Comment"))
            .child(self.editor.clone())
            .child(self.menu.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let editor = cx.new(|cx| {
            TokenInput::new("Comment", Vec::new(), window, cx)
                .with_placeholder("Type @ to mention someone…")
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
            })
            .content(TriggerMenuContent::new(
                TriggerMenuContentProps {
                    side: Some(Side::Top),
                    align: Some(Align::Start),
                    side_offset: Some(px(8.)),
                    align_offset: Some(px(-5.)),
                    collision_padding: Some(px(16.)),
                    keep_mounted: true,
                    anchor: Some(Anchor::Virtual(VirtualAnchor::Rect(Rc::new({
                        let bounds = bounds.clone();
                        move || bounds.get()
                    })))),
                    ..Default::default()
                },
                move |_| {
                    div()
                        .p_1()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .shadow_lg()
                },
            ));
            menu.follow_token_editor(Some(&editor), cx);
            menu
        });

        Preview {
            editor,
            menu,
            bounds,
        }
    })
}
