// Adapted from UI SDK's Toggle Groups in a Toolbar example (Apache-2.0).
use super::{Toolbar, layout, separator, tools};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toggle::ToggleGroupOptions;
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new())
        .aria_label("Paragraph")
        .items_center()
        .child(tools(
            "Alignment",
            false,
            ToggleGroupOptions {
                default_value: vec!["left".into()],
                deselectable: false,
                on_value_change: Some(Rc::new(|values, _, _, _| {
                    if let Some(value) = values.first() {
                        crate::shared::log(format!("Align {value}"));
                    }
                })),
                ..Default::default()
            },
            &[
                ("left", "Align left"),
                ("center", "Align center"),
                ("right", "Align right"),
            ],
        ))
        .child(separator())
        .child(tools(
            "List",
            false,
            ToggleGroupOptions {
                on_value_change: Some(Rc::new(|values, _, _, _| {
                    crate::shared::log(match values.first().map(AsRef::as_ref) {
                        Some("bulleted") => "Bulleted list",
                        Some("numbered") => "Numbered list",
                        _ => "No list",
                    });
                })),
                ..Default::default()
            },
            &[("bulleted", "Bulleted list"), ("numbered", "Numbered list")],
        ))
}
