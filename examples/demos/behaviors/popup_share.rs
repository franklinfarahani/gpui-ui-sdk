use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::popups::DIALOG_PRESET;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::popup_examples::panel(window, cx, "Share", &["Share"], "Done", DIALOG_PRESET)
}
