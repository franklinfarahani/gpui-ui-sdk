use super::{menu, preview};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    menu::MenuItem,
    menubar::{MenubarOptions, MenubarOrientation},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    preview(
        "Mailbox",
        MenubarOptions {
            orientation: MenubarOrientation::Vertical,
            ..Default::default()
        },
        || {
            ["Inbox", "Drafts", "Archive"]
                .map(|label| {
                    menu(
                        label,
                        vec![
                            MenuItem::action("open", format!("Open {label}")).into(),
                            MenuItem::action("read", "Mark all as read").into(),
                        ],
                    )
                })
                .into()
        },
        window,
        cx,
    )
}
