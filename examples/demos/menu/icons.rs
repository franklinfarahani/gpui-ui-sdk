use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::menu::{
    Menu, MenuEntry, MenuItem, MenuItemIcon, MenuItemIconProps, MenuOptions, MenuParts,
};
use std::rc::Rc;

const SHARE: &str = "M8 10H5v10h14V10h-3M12 15V3M8 7l4-4 4 4";
const LINK: &str = "M10 8l2-2a4 4 0 0 1 6 6l-2 2M14 16l-2 2a4 4 0 0 1-6-6l2-2m1 5 6-6";
const MAIL: &str = "M3 5h18v14H3zM3 7l9 7 9-7";
const REPLY: &str = "M10 5l-6 6 6 6m-6-6h8c5 0 7 3 7 7";
const DOWNLOAD: &str = "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4";
const CODE: &str = "m8 6-6 6 6 6m8-12 6 6-6 6m-2-14-4 16";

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
                    .child(styles::Icon(SHARE, 16.))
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
                    |_| {
                        // This fixture uses left-to-right layout.
                        let path = match state.item.value.as_ref() {
                            "copy-link" => LINK,
                            "email" => MAIL,
                            "reply" => REPLY,
                            "download" => DOWNLOAD,
                            _ => CODE,
                        };
                        div()
                            .text_color(colors.muted)
                            .child(styles::Icon(path, 16.))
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

#[cfg(test)]
mod tests {
    use crate::shared::LOGGED;
    use crate::tests::{mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn share_icons_leave_menu_names_and_typeahead_intact(cx: &mut TestAppContext) {
        let view = mount("menu/icons", cx);
        press("tab down", view);
        let mut labels: Vec<_> = nodes("MenuItem", view)
            .into_iter()
            .map(|node| node["label"].as_str().unwrap().to_owned())
            .collect();
        labels.sort();
        assert_eq!(labels, ["Copy link", "Download", "Email", "Embed", "Reply"]);
        press("r e p enter", view);
        assert!(nodes("MenuItem", view).is_empty());
        assert_eq!(LOGGED.take(), ["Chose reply"]);
    }
}
