use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    menu::{Menu, MenuItem, MenuItemKind, MenuItemProps, MenuOptions, MenuParts, MenuSeparator},
    popups::Presentation,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    window.use_state(cx, |window, cx| {
        Menu::from_options(
            "Options",
            MenuOptions {
                presentation: Presentation::Sheet,
                items: vec![
                    MenuItem::action("share", "Share").into(),
                    MenuItem::action("copy-link", "Copy link").into(),
                    MenuItem::submenu(
                        "move",
                        "Move to",
                        vec![
                            MenuItem::action("inbox", "Inbox").into(),
                            MenuItem::action("archive", "Archive").into(),
                        ],
                    )
                    .into(),
                    MenuSeparator::entry(),
                    MenuItem::from_props(MenuItemProps {
                        value: "delete".into(),
                        label: "Delete".into(),
                        disabled: false,
                        close_on_select: true,
                        destructive: true,
                        shortcut: None,
                        on_select: None,
                    })
                    .into(),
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
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .child(state.label)
            }),
            content: Rc::new(move |state| {
                div()
                    .rounded_t_md()
                    .p_2()
                    .bg(colors.paper)
                    .shadow_lg()
                    .child(
                        div()
                            .mx_auto()
                            .my_2()
                            .h(px(4.))
                            .w(px(32.))
                            .rounded_full()
                            .bg(colors.line),
                    )
                    .when(state.nested, |d| d.px_3().py_2().child("Move to"))
            }),
            item: Rc::new(move |state| {
                div()
                    .flex()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded_sm()
                    .child(state.item.label)
                    .when(matches!(state.item.kind, MenuItemKind::Submenu(_)), |d| {
                        d.child("›")
                    })
                    .map(|row| styles::search_option(row, state.highlighted))
                    .when(state.item.destructive, |d| d.text_color(colors.danger))
            }),
            separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
            ..Default::default()
        })
    })
}
