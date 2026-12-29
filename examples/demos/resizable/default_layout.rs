use super::{ResizableOptions, frame, group, handle, panel, panel_props};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    frame(
        group(ResizableOptions {
            default_layout: Some(vec![25., 35., 40.]),
            ..Default::default()
        })
        .child(panel(
            panel_props("folders", None, 15.),
            &["Mail", "Inbox", "Drafts", "Sent"],
        ))
        .child(handle("Resize folders", false, false, false))
        .child(panel(
            panel_props("messages", None, 15.),
            &["Inbox", "Hollis Grant", "Inès Moreau", "Kofi Mensah"],
        ))
        .child(handle("Resize inbox", false, false, false))
        .child(panel(
            panel_props("reading", None, 15.),
            &["Quarterly report", "From Hollis Grant"],
        )),
    )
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
        for (title, value) in [("Resize folders", 25.), ("Resize inbox", 35.)] {
            let splitter = splitters
                .iter()
                .find(|node| node["label"] == title)
                .unwrap();
            assert_eq!(splitter["numeric_value"], value);
        }
    }
}
