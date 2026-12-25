use super::{actions, input, state};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::input::Input;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let trigger = dialog.trigger("تعديل الملف الشخصي", None, window, cx);
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        dialog
            .shell("تعديل الملف الشخصي", "أجرِ التغييرات على ملفك الشخصي هنا.")
            .text_right()
            .child(input(
                "الاسم",
                Input::new().default_value("بيدرو دوارتي").text_right(),
            ))
            .child(
                actions()
                    .flex_row_reverse()
                    .child(dialog.close("إلغاء", false, None))
                    .child(dialog.close("حفظ", true, Some("save"))),
            )
    });
    div()
        .flex()
        .justify_end()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
