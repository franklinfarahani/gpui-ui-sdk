use super::{actions, button, state};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::dialog::*;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let trigger = DialogTrigger::bind(
        &dialog.root,
        "details".into(),
        dialog.trigger.clone(),
        DialogTriggerProps {
            shortcut: Some("mod+i".into()),
            ..Default::default()
        },
        window,
        cx,
        |state| {
            let shortcut = DialogShortcut::bind(Default::default(), |state| {
                div().text_xs().ml_2().child(state.text)
            });
            button(
                if state.open {
                    "Viewing"
                } else {
                    "View Details"
                },
                false,
            )
            .child(shortcut)
        },
    );
    let content = dialog.surface(Default::default(), window, cx, |state, _, _| {
        dialog
            .shell(
                "Details",
                if state.nested {
                    "Opened from another dialog."
                } else {
                    "Quarterly report, updated today."
                },
            )
            .child(
                actions()
                    .child(dialog.close("Close", false, None))
                    .child(DialogClose::bind(
                        &dialog.root,
                        "full-page".into(),
                        dialog.done.clone(),
                        DialogCloseProps {
                            role: Some(gpui::Role::Link),
                            label: Some("Open the Full Page".into()),
                            ..Default::default()
                        }
                        .action(|_, _, _, cx| cx.open_url("https://example.com/details")),
                        |_| {
                            div()
                                .id("full-page-link")
                                .role(gpui::Role::Link)
                                .underline()
                                .text_color(styles::colors().muted)
                                .cursor_pointer()
                                .child("Open the Full Page")
                        },
                    )),
            )
    });
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
