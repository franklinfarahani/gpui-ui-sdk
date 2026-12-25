use super::{actions, question};
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let alert = question(window, cx, Default::default());
    let trigger = alert.trigger("حذف الحساب", None, false, window, cx);
    let content = alert.surface(window, cx, |_, _, _| {
        alert
            .shell(
                "هل أنت متأكد تمامًا؟",
                "لا يمكن التراجع عن هذا الإجراء. سيؤدي إلى حذف حسابك نهائيًا.",
            )
            .text_right()
            .child(
                actions()
                    .flex_row_reverse()
                    .child(alert.cancel("إلغاء"))
                    .child(alert.answer("متابعة")),
            )
    });
    div()
        .flex()
        .justify_end()
        .child(trigger)
        .children(alert.backdrop())
        .children(content)
}
