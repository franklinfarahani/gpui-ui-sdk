use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(
        window,
        cx,
        "Product",
        &[
            ("Name", "Canvas tote"),
            ("Price", "12.50"),
            ("SKU", "CT-001"),
        ],
        false,
    )
}
