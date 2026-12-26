// Adapted from UI SDK's Label wrapping example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Label::new()
        .map(styles::check_label)
        .child(
            Checkbox::new().map(styles::checkbox).child(
                CheckboxIndicator::new()
                    .map(styles::checkbox_indicator)
                    .child(styles::check_icon()),
            ),
        )
        .child("Accept terms and conditions")
}
