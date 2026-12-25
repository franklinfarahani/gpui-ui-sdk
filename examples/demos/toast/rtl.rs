use super::{Look, layout, push, queue, region};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::ToastOptions;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .items_end()
        .child(push(
            "إظهار الإشعار",
            &toaster,
            |toaster, _, _| {
                toaster.show(ToastOptions {
                    description: Some("الأحد 3 ديسمبر الساعة 9:00 صباحًا".into()),
                    ..ToastOptions::new("تم إنشاء الحدث")
                });
            },
        ))
        .child(region(
            toaster,
            Default::default(),
            Look {
                rtl: true,
                ..Default::default()
            },
            window,
            cx,
        ))
}
