use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    label::Label,
    switch::{Switch, SwitchThumb},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Label::new()
                .html_for("updates")
                .child("Email me product updates"),
        )
        .child(
            Switch::new()
                .id("updates")
                .flex()
                .w_10()
                .h_6()
                .p_1()
                .rounded_full()
                .bg(colors.line)
                .with_state(move |track, state| {
                    if state.checked {
                        track.justify_end().bg(colors.ink)
                    } else {
                        track
                    }
                })
                .child(SwitchThumb::new().size_4().rounded_full().bg(colors.paper)),
        )
}
