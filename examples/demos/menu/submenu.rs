use super::{item, menu};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::menu::{MenuItem, MenuOptions, MenuSeparator};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        menu(
            "Edit",
            MenuOptions {
                items: vec![
                    item("undo", "Undo", Some("mod+z")).into(),
                    item("redo", "Redo", Some("mod+shift+z")).into(),
                    MenuSeparator::entry(),
                    MenuItem::submenu(
                        "find-tools",
                        "Find",
                        vec![
                            item("find", "Find…", Some("mod+f")).into(),
                            item("find-next", "Find next", Some("mod+g")).into(),
                            item("find-previous", "Find previous", Some("mod+shift+g")).into(),
                        ],
                    )
                    .into(),
                    MenuItem::submenu(
                        "transform",
                        "Transform",
                        vec![
                            MenuItem::submenu(
                                "case",
                                "Case",
                                vec![
                                    item("uppercase", "Uppercase", None).into(),
                                    item("lowercase", "Lowercase", None).into(),
                                ],
                            )
                            .into(),
                            item("trim", "Trim whitespace", None).into(),
                        ],
                    )
                    .into(),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    })
}
