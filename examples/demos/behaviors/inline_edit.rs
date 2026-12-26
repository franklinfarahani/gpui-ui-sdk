use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(
        window,
        cx,
        "Playlists",
        &[
            ("First playlist", "Morning"),
            ("Second playlist", "On the road"),
            ("Third playlist", "Evening"),
        ],
        false,
    )
}
