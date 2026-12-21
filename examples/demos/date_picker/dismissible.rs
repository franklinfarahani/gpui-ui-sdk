use gpui::{AnyElement, App, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> AnyElement {
    super::render_example(super::Example::Dismissible, window, cx)
}
