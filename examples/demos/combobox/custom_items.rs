use super::{people, variant::search_parts};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::Combobox;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(people::options("Owner"), cx);
        let mut parts = search_parts("Owner", Some("Show people"));
        parts.empty = Some(Rc::new(|_| div().p_2().child("No people found.")));
        parts.item = Rc::new(|item| {
            let (row, role) = people::person(&item);
            row.child(styles::hint().child(role))
                .when(item.selected, |row| row.child(styles::check_icon()))
        });
        combo.set_parts(parts, cx);
        combo
    })
}
