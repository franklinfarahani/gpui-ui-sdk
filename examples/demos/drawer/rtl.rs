use super::{panel, state};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::drawer::{DrawerOptions, DrawerSide};

const LINKS: [&str; 5] = ["الرئيسية", "الطلبات", "المنتجات", "العملاء", "الإعدادات"];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let drawer = state(
        window,
        cx,
        DrawerOptions {
            side: DrawerSide::InlineStart,
            rtl: true,
            ..Default::default()
        },
    );
    let trigger = drawer.trigger("القائمة", window, cx);
    let hint = "اسحبها نحو حافتها لإغلاقها.";
    let content = drawer.surface("القائمة", hint, window, cx, |_, window, _| {
        panel()
            .w(px(220.))
            .h(window.viewport_size().height)
            .text_right()
            .child(drawer.heading("القائمة", hint))
            .child(div().flex().flex_col().gap_1().children(LINKS.map(|label| {
                div()
                    .id(label)
                    .tab_index(0)
                    .role(gpui::Role::Link)
                    .underline()
                    .cursor_pointer()
                    .child(label)
                    .on_click(|_, _, cx| cx.open_url("https://example.com"))
                    .on_key_down(|event, _, cx| {
                        if event.keystroke.key == "enter" {
                            cx.open_url("https://example.com");
                        }
                    })
            })))
            .child(drawer.close("إغلاق", true, None))
    });
    div()
        .flex()
        .justify_end()
        .child(trigger)
        .children(drawer.backdrop())
        .children(content)
}
