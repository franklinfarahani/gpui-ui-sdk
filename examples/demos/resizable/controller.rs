use super::{
    EDITOR_FILES, EDITOR_PAGE, ResizableOptions, ResizablePanelProps, format_layout, panel,
    panel_props, split,
};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{button::Button, resizable::create_resizable_controller};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_resizable_controller())
        .read(cx)
        .clone();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().flex().flex_wrap().gap_2().children(
            ["Collapse", "Expand", "240px", "Read"].map(|label| {
                let controller = controller.clone();
                styles::button(Button::new(), false)
                    .child(label)
                    .on_click(move |_, _, cx| match label {
                        "Collapse" => {
                            let _ =
                                controller.collapse("controller-sidebar", Default::default(), cx);
                        }
                        "Expand" => {
                            let _ = controller.expand("controller-sidebar", Default::default(), cx);
                        }
                        "240px" => {
                            let _ = controller.resize(
                                "controller-sidebar",
                                px(240.),
                                Default::default(),
                                cx,
                            );
                        }
                        _ => {
                            if let Some(layout) = controller.get_layout() {
                                let collapsed = if controller.is_collapsed("controller-sidebar") {
                                    ", collapsed"
                                } else {
                                    ""
                                };
                                log(format!("Layout {}{collapsed}", format_layout(&layout)));
                            }
                        }
                    })
            }),
        ))
        .child(split(
            ResizableOptions {
                controller: Some(controller),
                ..Default::default()
            },
            panel(
                ResizablePanelProps {
                    collapsible: true,
                    ..panel_props("controller-sidebar", Some(30.), 20.)
                },
                EDITOR_FILES,
            ),
            panel(panel_props("editor", None, 30.), EDITOR_PAGE),
            "Resize files",
            false,
        ))
}
