use gpui::{App, IntoElement, Window};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::hold_examples::confirm(
        window,
        cx,
        super::hold_examples::Confirmation {
            key: "confirm-project",
            title: "Delete project",
            description: "Deleting removes this project.",
            label: "Delete Project",
            done: "Project deleted.",
            duration: Duration::from_millis(1500),
        },
    )
}
