use super::{
    people,
    variant::{SearchPopup, trigger_icon},
};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::{Combobox, ComboboxParts};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(people::options("Assignee"), cx);
        let popup = SearchPopup::default();
        let anchor = popup.clone();
        combo.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let anchor = anchor.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .on_children_prepainted(move |children, window, _| {
                            if let Some(field) = children.last() {
                                anchor.measure(field, window);
                            }
                        })
                        .child("Assignee")
                        .child(
                            styles::row()
                                .pl_3()
                                .pr_10()
                                .border_1()
                                .rounded_md()
                                .border_color(styles::colors().input_edge)
                                .bg(styles::colors().surface_1)
                                .child(styles::Icon(
                                    "M21 21l-4.4-4.4M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0",
                                    16.,
                                ))
                                .child(
                                    input
                                        .flex_1()
                                        .min_w_0()
                                        .py_2()
                                        .focus_visible(styles::search_focus),
                                ),
                        )
                }),
                trigger_label: Some("Show people".into()),
                trigger: Some(Rc::new(|state, button| {
                    trigger_icon(
                        button,
                        if state.open {
                            styles::chevron_up_icon()
                        } else {
                            styles::chevron_down_icon()
                        },
                    )
                })),
                content: Rc::new(move || popup.content()),
                empty: Some(Rc::new(|_| div().p_2().child("No one by that name."))),
                item: Rc::new(|item| {
                    let (row, _) = people::person(&item);
                    if item.selected {
                        row.child(styles::check_icon())
                    } else if item.highlighted {
                        row.child(
                            styles::hint()
                                .rounded_sm()
                                .border_1()
                                .border_color(styles::colors().input_edge)
                                .px_1()
                                .debug_selector(|| "people-enter".into())
                                .child("Enter"),
                        )
                    } else {
                        row
                    }
                }),
                ..Default::default()
            },
            cx,
        );
        combo
    })
}
