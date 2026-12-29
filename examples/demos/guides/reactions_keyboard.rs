use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::reactions::<{ super::KEYBOARD }>()
}
