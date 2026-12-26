use super::{Input, text_field};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    text_field("project", "اسم المشروع", Input::new().text_right()).text_right()
}
