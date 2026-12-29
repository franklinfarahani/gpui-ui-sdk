use super::format_layout;
use super::{
    ResizableOptions, ResizableOrientation, ResizablePanel, frame, group, handle, panel,
    panel_props,
};
use crate::shared::log;
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let editor = group(ResizableOptions {
        orientation: ResizableOrientation::Vertical,
        ..Default::default()
    })
    .text_right()
    .child(panel(
        panel_props("editor", Some(60.), 30.),
        &["page.tsx", "حُفظ للتو"],
    ))
    .child(handle("تغيير حجم المحرر", true, false, false))
    .child(
        panel(
            panel_props("terminal", Some(40.), 30.),
            &["الطرفية", "جاهز على المنفذ 3000"],
        )
        .bg(styles::colors().surface_2),
    );

    frame(
        group(ResizableOptions {
            on_layout_commit: Some(Rc::new(|sizes, details| {
                log(format!(
                    "Committed {} ({:?})",
                    format_layout(sizes),
                    details.reason
                ));
            })),
            ..Default::default()
        })
        .flex_row_reverse()
        .text_right()
        .child(panel(
            panel_props("files", Some(35.), 20.),
            &["الملفات", "page.tsx", "layout.tsx", "globals.css"],
        ))
        .child(handle("تغيير حجم الملفات", false, false, false))
        .child(
            ResizablePanel::with_props(panel_props("workspace", Some(65.), 40.))
                .overflow_hidden()
                .child(editor),
        ),
    )
}

#[cfg(test)]
mod tests {
    use crate::tests::{complete_key, focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn nested_rtl_splitters_move_on_their_own_axes(cx: &mut TestAppContext) {
        let view = mount("resizable/rtl", cx);
        assert_eq!(nodes("Splitter", view).len(), 2);
        press("tab", view);
        assert_eq!(focused(view)["label"], "تغيير حجم الملفات");
        assert_eq!(focused(view)["numeric_value"], 35.);
        complete_key("left", view);
        assert_eq!(focused(view)["numeric_value"], 36.);
        press("tab", view);
        assert_eq!(focused(view)["label"], "تغيير حجم المحرر");
        assert_eq!(focused(view)["numeric_value"], 60.);
        complete_key("down", view);
        assert_eq!(focused(view)["numeric_value"], 61.);
    }
}
