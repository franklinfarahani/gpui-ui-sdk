// Adapted from UI SDK's combobox select-all example (Apache-2.0).
use super::{multi, variant::timezones};
use crate::shared::styles;
use gpui::{App, Div, Window, div, prelude::*, px};
use gpui_ui_sdk::combobox::ComboboxSelection;
use std::rc::Rc;

fn option(highlighted: bool, disabled: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .rounded_md()
        .px_3()
        .py_2()
        .when(disabled, |row| row.opacity(0.5))
        .map(|row| styles::search_option(row, highlighted))
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    multi::field("Timezones", window, cx, |options, parts, _, _| {
        options.items = timezones(false);
        options.placeholder = Some("Add timezones…".into());
        options.default_value = Some(ComboboxSelection::Multiple(vec!["Europe/Paris".into()]));
        parts.group_label = Rc::new(|label| styles::hint().px_3().py_1().text_sm().child(label));
        parts.select_all = Some(Rc::new(|state| {
            option(state.highlighted, state.disabled)
                .child(
                    div()
                        .w(px(14.))
                        .flex_none()
                        .when(state.checked, |icon| icon.child(styles::check_icon()))
                        .when(state.indeterminate, |icon| icon.child(styles::minus_icon())),
                )
                .debug_selector(|| "select-matching".into())
                .child("Select all")
        }));
        parts.group_select_all = Some(Rc::new(|group, state| {
            let label = if state.checked {
                format!("Clear {group}")
            } else {
                format!("Select all in {group}")
            };
            option(state.highlighted, state.disabled)
                .debug_selector(move || format!("select-{group}"))
                .child(label)
        }));
        parts.empty = Some(Rc::new(|_| div().p_2().child("No timezones found.")));
        parts.item = Rc::new(|item| {
            option(item.highlighted, item.disabled)
                .child(
                    div()
                        .w(px(14.))
                        .flex_none()
                        .when(item.selected, |icon| icon.child(styles::check_icon())),
                )
                .child(item.label)
        });
    })
}
