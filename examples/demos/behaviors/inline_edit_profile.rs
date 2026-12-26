use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(
        window,
        cx,
        "Profile",
        &[("Name", "Alex Morgan"), ("About", "Designer and gardener")],
        true,
    )
}
