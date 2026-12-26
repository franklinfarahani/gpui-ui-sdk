use super::variant::{action, parts, row};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, create_combobox_controller},
    lists::ListItem,
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let items = [
            ("ada", "Ada Lovelace"),
            ("grace", "Grace Hopper"),
            ("barbara", "Barbara Liskov"),
            ("katherine", "Katherine Johnson"),
        ]
        .into_iter()
        .map(|(key, name)| ListItem::new(key, name).into())
        .collect::<Vec<_>>()
        .into();
        let open = Rc::new(Cell::new(false));
        let reported = open.clone();
        let mut options = ComboboxOptions::default()
            .items(items)
            .on_open_change(move |open, _| reported.set(*open));
        options.controller = Some(controller.clone());
        options.label = Some("Reviewer".into());
        let mut parts = parts("Reviewer", controller.clone());
        parts.input = Rc::new(move |input| {
            let input = input.focus_visible(styles::search_focus);
            let open = open.get();
            let controller = controller.clone();
            div().flex().flex_col().gap_2().child("Reviewer").child(
                div()
                    .flex()
                    .items_center()
                    .border_1()
                    .rounded_md()
                    .border_color(styles::colors().input_edge)
                    .child(input.flex_1().px_3().py_2())
                    .child(
                        action(if open { "⌃" } else { "⌄" })
                            .aria_label("Toggle reviewers")
                            .on_click(move |_, window, cx| {
                                controller.focus(window, cx);
                                controller.toggle(Default::default(), window, cx);
                            }),
                    ),
            )
        });
        parts.item = Rc::new(|item| {
            row(&item).child(item.label).child(
                div()
                    .flex()
                    .gap_2()
                    .when(item.highlighted, |row| row.child("Enter"))
                    .when(item.selected, |row| row.child("✓")),
            )
        });

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo
    })
}
