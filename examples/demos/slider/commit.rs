use super::{log, slider};
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::{kernel::ChangeReason, slider::Slider};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Brightness",
        Slider::new()
            .default_value(50.)
            .on_value_commit(|value, details| {
                log(format!(
                    "Saved {} ({})",
                    value.as_ref()[0],
                    ChangeReason::from(details.reason).as_str()
                ));
            }),
        &["Brightness"],
    )
}
