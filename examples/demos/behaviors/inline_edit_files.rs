use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(
        window,
        cx,
        "Files",
        &[
            ("First file", "readme.md"),
            ("Second file", "notes.txt"),
            ("Third file", "photo.png"),
        ],
        false,
    )
}
