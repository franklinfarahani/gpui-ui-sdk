use super::{actions, state};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    forms::CheckedState,
    dialog::DialogOptions,
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let open = window
        .use_state(cx, |_, _| Rc::new(Cell::new(false)))
        .read(cx)
        .clone();
    let dialog = state(window, cx, Default::default());
    dialog.root.configure(
        DialogOptions {
            open: Some(open.get()),
            on_open_change: Some(Rc::new({
                let open = open.clone();
                move |next, details| {
                    open.set(next);
                    log(format!(
                        "{} ({:?})",
                        if next { "Opened" } else { "Closed" },
                        details.reason
                    ));
                }
            })),
            on_open_change_complete: Some(Rc::new(|open| {
                log(if open {
                    "Finished opening"
                } else {
                    "Finished closing"
                })
            })),
            ..Default::default()
        },
        window,
        cx,
    );
    let control = Checkbox::new()
        .checked(open.get())
        .on_checked_change(move |next, _, window, _| {
            open.set(*next == CheckedState::Checked);
            window.refresh();
        })
        .flex()
        .items_center()
        .gap_2()
        .child(styles::checkbox_indicator(CheckboxIndicator::new()).child(styles::check_icon()))
        .child("Open");
    let trigger = dialog.trigger("Notification Settings", None, window, cx);
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        dialog
            .shell("Notification settings", "Choose what we email you about.")
            .children(
                [
                    ("Product updates", true),
                    ("Security alerts", true),
                    ("Weekly digest", false),
                ]
                .map(|(label, enabled)| {
                    Checkbox::new()
                        .id(label)
                        .default_checked(enabled)
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            styles::checkbox_indicator(CheckboxIndicator::new())
                                .child(styles::check_icon()),
                        )
                        .child(label)
                }),
            )
            .child(actions().child(dialog.close("Done", true, None)))
    });
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .child(control)
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
