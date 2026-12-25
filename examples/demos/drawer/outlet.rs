use super::{detail, field, grip, panel, state};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drawer::{DrawerKeyframes, DrawerOutlet, DrawerOutletProps},
    input::{Input, Textarea},
};

const MESSAGES: [(&str, &str); 4] = [
    ("Inès", "The proofs are back from the printer."),
    ("Kofi", "Lunch on Thursday?"),
    ("Wren", "Pushed the fix for the release build."),
    ("Tomasz", "Can you review the launch checklist?"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let drawer = state(window, cx, Default::default());
    let trigger = drawer.trigger("Compose", window, cx);
    let keyframes = DrawerKeyframes::from([
        ("scale".into(), vec!["1".into(), "0.94".into()]),
        ("borderRadius".into(), vec!["0px".into(), "24px".into()]),
    ]);
    let inbox = DrawerOutlet::bind(&drawer.root, DrawerOutletProps { keyframes }, |state| {
        let radius = state
            .keyframes
            .get("borderRadius")
            .and_then(|value| value.trim_end_matches("px").parse::<f32>().ok())
            .unwrap_or(0.);
        let scale = state
            .keyframes
            .get("scale")
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap_or(1.);
        panel()
            .rounded(px(radius))
            .w(px(240. * scale))
            .text_size(px(14. * scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child("Inbox")
                    .child(trigger),
            )
            .children(MESSAGES.map(|(name, hint)| div().child(name).child(detail(hint))))
    });
    let content = drawer.surface(
        "New message",
        "Write a quick note to the team.",
        window,
        cx,
        |_, _, _| {
            panel()
                .child(div().flex().justify_center().child(grip()))
                .child(drawer.heading("New message", "Write a quick note to the team."))
                .child(field("To", Input::new().default_value("Design team")))
                .child(field("Message", Textarea::new().placeholder("What's new?")))
                .child(drawer.close("Send", true, Some("send")))
        },
    );
    div()
        .flex()
        .justify_center()
        .child(inbox)
        .children(drawer.backdrop())
        .children(content)
}
