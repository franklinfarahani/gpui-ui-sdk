use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::menu::{
    Menu, MenuEntry, MenuItem, MenuItemIcon, MenuItemIconProps, MenuOptions, MenuParts,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    window.use_state(cx, |window, cx| {
        Menu::from_options(
            "Share",
            MenuOptions {
                items: vec![
                    MenuItem::action("copy-link", "Copy link").into(),
                    MenuItem::action("email", "Email").into(),
                    MenuItem::action("reply", "Reply").into(),
                    MenuEntry::Separator,
                    MenuItem::action("download", "Download").into(),
                    MenuItem::action("embed", "Embed").into(),
                ],
                on_action: Some(Rc::new(|value, _| {
                    log(format!("Chose {value}"));
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            trigger: Rc::new(move |state| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .px_3()
                    .py_2()
                    .child("↗")
                    .child(state.label)
            }),
            content: Rc::new(move |_| {
                div()
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .shadow_lg()
            }),
            item: Rc::new(move |state| {
                let icon = MenuItemIcon::bind(
                    &state,
                    MenuItemIconProps {
                        item: None,
                        mirror: state.item.value == "reply",
                    },
                    false,
                    |icon| {
                        let glyph = match state.item.value.as_ref() {
                            "copy-link" => "↔",
                            "email" => "✉",
                            "reply" if icon.mirror => "↪",
                            "reply" => "↩",
                            "download" => "↓",
                            _ => "‹›",
                        };
                        div()
                            .w(px(16.))
                            .text_color(colors.muted)
                            .child(glyph)
                            .into_any_element()
                    },
                );
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .min_w(px(150.))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .when(state.highlighted, |item| item.bg(colors.surface_2))
                    .children(icon)
                    .child(state.item.label)
            }),
            separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
            ..MenuParts::default()
        })
    })
}
