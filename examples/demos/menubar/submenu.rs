use super::{entries, menu, preview};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::menu::MenuItem;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    preview(
        "Application",
        Default::default(),
        || {
            vec![
                menu(
                    "File",
                    vec![
                        MenuItem::action("new", "New File").into(),
                        MenuItem::submenu("share", "Share", entries(["Email link", "Messages"]))
                            .into(),
                    ],
                ),
                menu(
                    "Edit",
                    vec![
                        MenuItem::action("undo", "Undo").into(),
                        MenuItem::submenu("find", "Find", entries(["Find…", "Find Next"])).into(),
                    ],
                ),
            ]
        },
        window,
        cx,
    )
}
