// Adapted from UI SDK's Menu RTL example (Apache-2.0).
use super::{item, menu};
use crate::shared::styles;
use gpui::{App, Context, Entity, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    menu::{Menu, MenuItem, MenuItemKind, MenuOptions, MenuParts, MenuSelection, MenuSeparator},
    platform::{ShortcutPlatform, format_shortcut, is_apple},
};
use std::rc::Rc;

struct Preview {
    menu: Entity<Menu>,
    action: String,
    _selection: Subscription,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap_2()
            .child(self.menu.clone())
            .child(
                div()
                    .text_sm()
                    .id("menu-rtl-status")
                    .role(gpui::Role::Status)
                    .child(self.action.clone()),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let colors = styles::colors();
        let platform = if is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        let menu = cx.new(|cx| {
            menu(
                "ملف",
                MenuOptions {
                    rtl: true,
                    items: vec![
                        item("new", "جديد", Some("mod+n")).into(),
                        item("open", "فتح…", Some("mod+o")).into(),
                        MenuSeparator::entry(),
                        MenuItem::submenu(
                            "share",
                            "مشاركة",
                            vec![
                                item("email", "البريد الإلكتروني", None).into(),
                                item("copy-link", "نسخ الرابط", None).into(),
                            ],
                        )
                        .into(),
                        MenuSeparator::entry(),
                        item("delete", "حذف", None).into(),
                    ],
                    item_shortcuts: false,
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                trigger: Rc::new(move |state| {
                    div()
                        .px_3()
                        .py_2()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .child(state.label)
                }),
                content: Rc::new(move |_| {
                    div()
                        .p_1()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .bg(colors.paper)
                        .shadow_lg()
                }),
                item: Rc::new(move |state| {
                    let icon = match state.item.value.as_ref() {
                        "new" => "▤",
                        "open" => "□",
                        "share" => "↗",
                        "email" => "✉",
                        "copy-link" => "↔",
                        "delete" => "×",
                        _ => "",
                    };
                    let shortcut = state
                        .item
                        .shortcut
                        .as_ref()
                        .map(|keys| format_shortcut(keys, platform));
                    div()
                        .min_w(px(172.))
                        .flex()
                        .flex_row_reverse()
                        .items_center()
                        .gap_2()
                        .rounded_md()
                        .px_2()
                        .py_1()
                        .map(|row| styles::search_option(row, state.highlighted))
                        .child(div().child(icon))
                        .child(div().flex_1().text_right().child(state.item.label))
                        .when_some(shortcut, |row, keys| row.child(div().text_xs().child(keys)))
                        .when(matches!(state.item.kind, MenuItemKind::Submenu(_)), |row| {
                            row.child("‹")
                        })
                }),
                ..Default::default()
            })
        });
        let selection = cx.subscribe(&menu, |view: &mut Preview, _, event: &MenuSelection, cx| {
            if let Some(action) = event.path.last() {
                view.action = format!("نُفّذ: {action}");
                cx.notify();
            }
        });
        Preview {
            menu,
            action: "اختر عنصرًا".into(),
            _selection: selection,
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::shared::LOGGED;
    use crate::tests::{mount, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn rtl_file_menu_enters_a_submenu_with_left(cx: &mut TestAppContext) {
        let view = mount("menu/rtl", cx);
        press("tab enter down down left enter", view);
        assert!(LOGGED.take().iter().any(|line| line == "Chose email"));
    }
}
