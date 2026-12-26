use super::*;
use gpui::{App, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    FileInput::new()
        .multiple(true)
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            FileInputDropzone::new()
                .w_full()
                .rounded_lg()
                .p_5()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .border_1()
                .with_state(move |zone, state| {
                    zone.border_color(if state.dragging {
                        colors.ink
                    } else {
                        colors.line
                    })
                })
                .child("↑")
                .child("Drag and drop files here")
                .child(
                    gpui::div()
                        .text_xs()
                        .text_color(colors.muted)
                        .child("Or paste them from your clipboard."),
                )
                .child(trigger("Browse Files")),
        )
        .child(FileInputControl::new())
        .child(files("Files"))
}
