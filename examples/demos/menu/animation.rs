use super::{item, menu};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::menu::{MenuContent, MenuContentProps, MenuItem, MenuOptions, MenuSeparator};
use std::{rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    window.use_state(cx, |window, cx| {
        menu(
            "Animated",
            MenuOptions {
                items: vec![
                    item("back", "Back", None).into(),
                    item("forward", "Forward", None).into(),
                    item("reload", "Reload", None).into(),
                    MenuSeparator::entry(),
                    MenuItem::submenu(
                        "more-tools",
                        "More tools",
                        vec![
                            item("save-page-as", "Save page as…", None).into(),
                            item("developer-tools", "Developer tools", None).into(),
                        ],
                    )
                    .into(),
                ],
                exit_duration: Duration::from_millis(150),
                on_open_change: Some(Rc::new(|open, _| {
                    log(if open { "Opening" } else { "Closing" })
                })),
                on_open_change_complete: Some(Rc::new(|open| {
                    log(if open {
                        "Finished opening"
                    } else {
                        "Finished closing"
                    })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .content(MenuContent::new(
            MenuContentProps {
                keep_mounted: true,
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
        ))
    })
}
