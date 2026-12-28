use super::variant::{framework_options, framework_parts};
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::combobox::Combobox;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(framework_options(), cx);
        combo.set_parts(framework_parts(), cx);
        combo
    })
}
