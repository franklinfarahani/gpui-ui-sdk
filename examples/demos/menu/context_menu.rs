use super::{item, menu};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::menu::{MenuContextTrigger, MenuContextTriggerProps, MenuOptions, MenuSeparator};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut forward = item("forward", "Forward", None);
    forward.disabled = true;
    window.use_state(cx, |window, cx| {
        menu(
            "Page actions",
            MenuOptions {
                items: vec![
                    item("back", "Back", None).into(),
                    forward.into(),
                    item("reload", "Reload", None).into(),
                    MenuSeparator::entry(),
                    item("save", "Save page as…", None).into(),
                    item("print", "Print…", None).into(),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps::default(),
            move |_| {
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(260.))
                    .h(px(100.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .child("Right-click or long-press here")
            },
        ))
    })
}
