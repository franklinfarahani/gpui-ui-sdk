// Adapted from UI SDK's vertical Toolbar example (Apache-2.0).
use super::{Toolbar, command, layout, tools};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    toggle::{ToggleGroupOptions, ToggleGroupOrientation},
    toolbar::{ToolbarOrientation, ToolbarSeparator},
};
use std::rc::Rc;

const TOOLS: &[(&str, &str)] = &[
    ("select", "Select"),
    ("draw", "Draw"),
    ("shape", "Shape"),
    ("text", "Text"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new().orientation(ToolbarOrientation::Vertical))
        .aria_label("Canvas")
        .flex_col()
        .w_24()
        .child(tools(
            "Tool",
            true,
            ToggleGroupOptions {
                default_value: vec!["select".into()],
                deselectable: false,
                orientation: ToggleGroupOrientation::Vertical,
                on_value_change: Some(Rc::new(|values, _, _, _| {
                    if let Some(label) = values.first().and_then(|value| {
                        TOOLS
                            .iter()
                            .find(|(key, _)| *key == value.as_ref())
                            .map(|(_, label)| label)
                    }) {
                        crate::shared::log(format!("{label} tool"));
                    }
                })),
                ..Default::default()
            },
            TOOLS,
        ))
        .child(
            ToolbarSeparator::new()
                .w_full()
                .h_px()
                .bg(crate::shared::styles::colors().line),
        )
        .child(
            command("delete", "Delete").on_press(|_, _, _| crate::shared::log("Deleted selection")),
        )
}
