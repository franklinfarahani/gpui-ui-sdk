use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::popups::POPOVER_PRESET;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::popup_examples::panel(
        window,
        cx,
        "Person",
        &["Ada", "Jules", "Mira"],
        "Done",
        POPOVER_PRESET,
    )
}
