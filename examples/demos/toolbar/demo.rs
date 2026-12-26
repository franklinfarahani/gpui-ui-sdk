// Adapted from UI SDK's Toolbar formatting example (Apache-2.0).
use super::{Toolbar, command, layout, separator};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toggle::{Toggle, ToggleOptions};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new())
        .aria_label("Formatting")
        .items_center()
        .children(["Bold", "Italic", "Underline"].map(|label| {
            Toggle::with_options(ToggleOptions {
                on_pressed_change: Some(Rc::new(move |pressed, _, _, _| {
                    crate::shared::log(format!("{label} {}", if pressed { "on" } else { "off" }));
                })),
                ..Default::default()
            })
            .aria_label(label)
            .p_2()
            .child(label)
        }))
        .child(separator())
        .child(command("insert-link", "Insert link"))
}
