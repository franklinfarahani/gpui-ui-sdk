use super::{Resizable, ResizableHandle, ResizableOptions, ResizablePanel};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let panel = |id, label| ResizablePanel::new(id).child(div().p_2().child(label));
    Resizable::with_options(ResizableOptions {
        default_layout: Some(vec![25., 35., 40.]),
        ..Default::default()
    })
    .flex()
    .h(px(145.))
    .w_full()
    .border_1()
    .border_color(colors.line)
    .child(panel("folders", "Folders"))
    .child(ResizableHandle::new().w_2().h_full().bg(colors.line))
    .child(panel("messages", "Messages"))
    .child(ResizableHandle::new().w_2().h_full().bg(colors.line))
    .child(panel("reading", "Reading pane"))
}

#[cfg(test)]
mod tests {
    use crate::tests::{mount, nodes};
    use gpui::TestAppContext;

    #[gpui::test]
    fn mail_layout_mounts_two_resize_boundaries(cx: &mut TestAppContext) {
        let view = mount("resizable/default-layout", cx);
        let splitters = nodes("Splitter", view);
        assert_eq!(splitters.len(), 2);
        assert_eq!(splitters[0]["numeric_value"], 25.);
    }
}
