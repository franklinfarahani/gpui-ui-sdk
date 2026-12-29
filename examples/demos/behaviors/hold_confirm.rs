use gpui::{App, IntoElement, Window};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::hold_examples::confirm(
        window,
        cx,
        super::hold_examples::Confirmation {
            key: "confirm-project",
            title: "Delete project",
            description: "Press and hold to delete",
            label: "Delete Project",
            done: "Launch site deleted.",
            duration: Duration::from_millis(1500),
        },
        None,
    )
}
