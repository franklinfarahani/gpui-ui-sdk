use super::{item, menu};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::menu::{MenuOptions, MenuSeparator};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        menu(
            "File",
            MenuOptions {
                item_shortcuts: false,
                items: vec![
                    item("new-tab", "New tab", Some("mod+t")).into(),
                    item("new-window", "New window", Some("mod+n")).into(),
                    item("open", "Open…", Some("mod+o")).into(),
                    MenuSeparator::entry(),
                    item("save", "Save", Some("mod+s")).into(),
                    item("save-as", "Save as…", Some("mod+shift+s")).into(),
                    item("print", "Print…", Some("mod+p")).into(),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    })
}
