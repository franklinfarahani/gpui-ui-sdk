use super::listbox::{Mode, picker};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    picker(Mode::Commands, window, cx)
}
