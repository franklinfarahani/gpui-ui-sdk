use super::{ResizableOptions, ResizablePanelProps, SplitStyle, details, named_split};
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
        .child(
            div()
                .flex()
                .gap_2()
                .children(["Collapse", "Expand", "240px", "Read"].map(|label| {
                    let controller = controller.clone();
                    styles::button(Button::new(), false)
                        .child(label)
                        .on_click(move |_, _, cx| match label {
                            "Collapse" => {
                                let _ = controller.collapse("details", Default::default(), cx);
                            }
                            "Expand" => {
                                let _ = controller.expand("details", Default::default(), cx);
                            }
                            "240px" => {
                                let _ =
                                    controller.resize("details", px(240.), Default::default(), cx);
                            }
                            _ => log(format!("Layout {:?}", controller.get_layout())),
                        })
                })),
        )
        .child(named_split(
            ResizableOptions {
                controller: Some(controller),
                ..Default::default()
            },
            ResizablePanelProps {
                collapsible: true,
                min_size: Some(20.0.into()),
                ..details()
            },
            ["Files", "Editor"],
            SplitStyle::PanelSize,
        ))
}
