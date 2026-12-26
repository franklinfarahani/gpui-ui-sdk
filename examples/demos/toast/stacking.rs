use super::{Look, layout, push, queue, region};
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    forms::CheckedState,
    toast::{ToastOptions, ToastRegionOptions},
};
use std::{cell::Cell, rc::Rc};

const NOTICES: [(&str, Option<&str>); 6] = [
    ("Event created", Some("Friday, June 12 at 10:00 AM")),
    ("Message sent", None),
    (
        "Hollis Grant joined",
        Some("They can now edit the Launch plan and see its comments."),
    ),
    ("Changes saved", None),
    ("Invoice sent", Some("Inès Moreau · $240.00")),
    ("Photos uploaded", Some("12 photos added to Summer trip")),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    let count = window
        .use_state(cx, |_, _| Rc::new(Cell::new(0)))
        .read(cx)
        .clone();
    let expanded = window.use_state(cx, |_, _| false);
    let always = *expanded.read(cx);
    layout()
        .child(
            Checkbox::new()
                .checked(always)
                .on_checked_change(move |next, _, _, cx| {
                    expanded.write(cx, *next == CheckedState::Checked)
                })
                .flex()
                .gap_2()
                .items_center()
                .child(
                    styles::checkbox_indicator(CheckboxIndicator::new())
                        .child(styles::check_icon()),
                )
                .child("Always expanded"),
        )
        .child(push("Add Toast", &toaster, move |toaster, _, _| {
            let (title, description) = NOTICES[count.get() % NOTICES.len()];
            count.set(count.get() + 1);
            toaster.show(ToastOptions {
                description: description.map(Into::into),
                ..ToastOptions::new(title)
            });
        }))
        .child(region(
            toaster,
            ToastRegionOptions {
                max_visible: 4,
                expanded: always,
                ..Default::default()
            },
            Look::default(),
            window,
            cx,
        ))
}
