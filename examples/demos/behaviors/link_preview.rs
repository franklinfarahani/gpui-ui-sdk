use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::popups::HOVER_CARD_PRESET;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::popup_examples::panel(
        window,
        cx,
        "Link preview",
        &["popup layer", "focus", "motion"],
        "",
        HOVER_CARD_PRESET,
    )
}
