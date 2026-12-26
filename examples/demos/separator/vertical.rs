// Adapted from UI SDK's Separator vertical example (Apache-2.0).
use super::vertical_line;
use gpui::{App, Role, Window, div, prelude::*};
use gpui_ui_sdk::button::Button;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let link = |name: &'static str| {
        Button::new()
            .aria_label(name)
            .on_click(move |_, _, _| crate::shared::log(name))
            .render(move |props, _, _, _| {
                props.apply(div().underline().child(name)).role(Role::Link)
            })
    };
    div()
        .id("legal")
        .role(Role::Navigation)
        .aria_label("Legal")
        .flex()
        .items_stretch()
        .gap_2()
        .child(link("Privacy"))
        .child(vertical_line())
        .child(link("Terms"))
        .child(vertical_line())
        .child(link("Cookies"))
}
