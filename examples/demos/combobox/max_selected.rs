use super::{multi, variant::row};
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::combobox::ComboboxSelection;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    multi::field("Labels (up to 3)", window, cx, |options, parts, _, _| {
        options.items = multi::labels();
        options.placeholder = Some("Add labels…".into());
        options.default_value = Some(ComboboxSelection::Multiple(vec![
            "Bug".into(),
            "Design".into(),
        ]));
        options.max_selected = Some(3);
        parts.item = Rc::new(|item| {
            row(&item)
                .child(item.label.clone())
                .when(item.max_reached, |row| {
                    row.child(
                        styles::hint()
                            .debug_selector(move || format!("limit-{}", item.label))
                            .child("Limit reached"),
                    )
                })
                .when(item.selected, |row| row.child(styles::check_icon()))
        });
    })
}
