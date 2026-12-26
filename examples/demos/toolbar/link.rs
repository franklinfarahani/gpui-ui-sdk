// Adapted from UI SDK's Toolbar link example (Apache-2.0).
use super::{Toolbar, command, layout, separator};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toolbar::ToolbarLink;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = crate::shared::styles::colors();
    let link = |name: &'static str| {
        ToolbarLink::new()
            .key(name)
            .px_2()
            .underline()
            .focus_visible(move |style| style.bg(colors.surface_2))
            .child(name)
            .on_click(move |_, _, _| crate::shared::log(format!("Opened {name}")))
            .on_key_down(move |event, window, _| {
                if event.keystroke.key == "enter" && !event.is_held {
                    crate::shared::log(format!("Opened {name}"));
                    window.prevent_default();
                }
            })
    };
    layout(Toolbar::new())
        .aria_label("Pull request")
        .items_center()
        .child(command("approve", "Approve").on_press(|_, _, _| crate::shared::log("Approved")))
        .child(command("comment", "Comment"))
        .child(separator())
        .child(link("Files Changed"))
        .child(link("Checks"))
}
