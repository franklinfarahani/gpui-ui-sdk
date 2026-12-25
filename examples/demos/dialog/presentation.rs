use super::{actions, input, state};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{dialog::DialogOptions, input::Input, popups::Presentation};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(
        window,
        cx,
        DialogOptions {
            presentation: Presentation::Sheet,
            ..Default::default()
        },
    );
    let trigger = dialog.trigger("Edit Profile", None, window, cx);
    let content = dialog.surface(Default::default(), window, cx, |_, window, _| {
        dialog
            .shell(
                "Edit profile",
                "Make changes to your profile here. Save when you're done.",
            )
            .w(window.viewport_size().width)
            .child(input("Name", Input::new().default_value("Hollis Grant")))
            .child(input("Username", Input::new().default_value("@hollis")))
            .child(
                actions()
                    .child(dialog.close("Cancel", false, None))
                    .child(dialog.close("Save Changes", true, Some("save"))),
            )
    });
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
