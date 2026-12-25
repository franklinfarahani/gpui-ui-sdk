use super::{actions, question};
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let alert = question(window, cx, Default::default());
    let trigger = alert.trigger("Clear History", Some("mod+shift+h"), false, window, cx);
    let content = alert.surface(window, cx, |_, _, _| {
        alert
            .shell(
                "Clear your history?",
                "Recent searches and visited pages are removed from this device.",
            )
            .child(
                actions()
                    .child(alert.cancel("Cancel"))
                    .child(alert.answer("Clear")),
            )
    });
    div()
        .child(trigger)
        .children(alert.backdrop())
        .children(content)
}
