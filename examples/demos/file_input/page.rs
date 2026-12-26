use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    FileInput::new()
        .multiple(true)
        .w_full()
        .relative()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            styles::row()
                .child("Drop files anywhere.")
                .child(trigger("Upload Files")),
        )
        .child(FileInputControl::new())
        .child(files("Attachments"))
        .child(
            FileInputDropzone::new()
                .target(FileInputDropzoneTarget::Document)
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_center()
                .with_state(|zone, state| {
                    zone.when(state.dragging, |z| {
                        z.bg(styles::colors().paper).child("↑  Drop to attach")
                    })
                }),
        )
}
