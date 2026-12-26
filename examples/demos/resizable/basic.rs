use super::{Resizable, ResizableHandle, ResizableOptions, ResizableOrientation, ResizablePanel};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Resizable::new()
        .flex()
        .w_full()
        .h(px(190.))
        .border_1()
        .border_color(colors.line)
        .child(ResizablePanel::new("files").p_2().child("Files"))
        .child(ResizableHandle::new().w_2().h_full().bg(colors.line))
        .child(
            ResizablePanel::new("workspace").child(
                Resizable::with_options(ResizableOptions {
                    orientation: ResizableOrientation::Vertical,
                    ..Default::default()
                })
                .flex()
                .flex_col()
                .size_full()
                .child(ResizablePanel::new("editor").child(div().p_2().child("page.tsx")))
                .child(ResizableHandle::new().h_2().w_full().bg(colors.line))
                .child(ResizablePanel::new("terminal").child(div().p_2().child("Terminal"))),
            ),
        )
}
