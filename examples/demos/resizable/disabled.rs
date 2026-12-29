use super::{ResizableOptions, frame, group, handle, panel, panel_props};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    forms::CheckedState,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let lock = window.use_state(cx, |_, _| false);
    let locked = *lock.read(cx);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Checkbox::new()
                .checked(locked)
                .on_checked_change(move |next, _, _, cx| {
                    lock.write(cx, *next == CheckedState::Checked);
                })
                .aria_label("Lock layout")
                .flex()
                .items_center()
                .gap_2()
                .child(
                    styles::checkbox_indicator(CheckboxIndicator::new())
                        .child(styles::check_icon()),
                )
                .child("Lock layout"),
        )
        .child(frame(
            group(ResizableOptions {
                disabled: locked,
                ..Default::default()
            })
            .child(panel(
                panel_props("pinned", None, 15.),
                &["Pinned", "2 notes"],
            ))
            .child(handle("Resize pinned", false, false, true))
            .child(panel(
                panel_props("inbox", None, 15.),
                &["Inbox", "3 unread"],
            ))
            .child(handle("Resize inbox", false, false, false))
            .child(panel(
                panel_props("message", None, 15.),
                &["Message", "From Kofi Mensah"],
            )),
        ))
}
