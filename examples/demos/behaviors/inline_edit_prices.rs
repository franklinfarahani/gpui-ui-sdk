use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(
        window,
        cx,
        "Prices",
        &[
            ("Small Price", "12"),
            ("Medium Price", "16"),
            ("Large Price", "20"),
            ("Extra Large Price", "24"),
        ],
        false,
    )
}
