use crate::shared::{log, styles};
use gpui::{Context, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::menu::{
    Menu, MenuItem, MenuItemIndicator, MenuItemIndicatorProps, MenuItemKind, MenuItemProps,
    MenuOptions, MenuParts,
};
use gpui_ui_sdk::platform::{ShortcutPlatform, format_shortcut, is_apple};
use std::rc::Rc;

demos!(
    basic,
    submenu,
    shortcuts,
    checkboxes,
    radio_group,
    context_menu,
    disabled,
    arrow,
    animation,
    presentation,
    icons,
    rtl,
    payload
);

fn item(value: &'static str, label: &'static str, shortcut: Option<&'static str>) -> MenuItem {
    MenuItem::from_props(MenuItemProps {
        value: value.into(),
        label: label.into(),
        disabled: false,
        close_on_select: true,
        destructive: false,
        shortcut: shortcut.map(SharedString::from),
        on_select: None,
    })
}

pub(crate) fn menu(
    label: &'static str,
    mut options: MenuOptions,
    window: &mut Window,
    cx: &mut Context<Menu>,
) -> Menu {
    let colors = styles::colors();
    let platform = if is_apple(cx) {
        ShortcutPlatform::Apple
    } else {
        ShortcutPlatform::Other
    };
    if options.on_action.is_none() {
        options.on_action = Some(Rc::new(|value, _| {
            log(format!("Chose {value}"));
            None
        }));
    }
    Menu::from_options(label, options, window, cx).parts(MenuParts {
        trigger: Rc::new(move |state| {
            div()
                .px_3()
                .py_2()
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .child(state.label)
                .when(state.disabled, |d| d.opacity(0.45))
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
            let shortcut = state
                .item
                .shortcut
                .as_ref()
                .map(|keys| format_shortcut(keys, platform));
            let indicator = MenuItemIndicator::bind(
                &state,
                MenuItemIndicatorProps { keep_mounted: true },
                |_| div().w(px(14.)).child("✓"),
            );
            let row = div()
                .min_w(px(160.))
                .px_2()
                .py_1()
                .flex()
                .gap_2()
                .items_center()
                .justify_between()
                .rounded_sm()
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .children(indicator)
                        .child(state.item.label),
                )
                .when_some(shortcut, |d, keys| {
                    d.child(div().text_xs().text_color(colors.muted).child(keys))
                })
                .when(matches!(state.item.kind, MenuItemKind::Submenu(_)), |d| {
                    d.child("›")
                });
            styles::search_option(row, state.highlighted).when(state.disabled, |d| d.opacity(0.45))
        }),
        group_label: Rc::new(move |label| {
            let heading = div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(colors.muted)
                .child(label.clone());
            (label, heading)
        }),
        separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
    })
}
