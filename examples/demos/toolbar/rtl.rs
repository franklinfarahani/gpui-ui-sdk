use super::{Toolbar, command, layout};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new().rtl(true))
        .flex_row_reverse()
        .child(command("undo", "تراجع"))
        .child(command("copy", "نسخ"))
        .child(command("save", "حفظ"))
}
