// Adapted from UI SDK's stick-comments example (Apache-2.0).
use super::Stream;
use crate::shared::styles;
use gpui::{
    Context, Div, FontWeight, div, linear_color_stop, linear_gradient, prelude::*, px, rgb,
};
use gpui_ui_sdk::button::Button;

const WHEAT: &str = "M3 21 19 5M8 16C4 15 3 11 4 9c3 0 6 2 6 5m2-2c-4-1-5-5-4-7 3 0 6 2 6 5m2-2c-2-4 0-6 3-7 2 3 1 6-3 7m-6 6c4-2 8-1 10 2-3 2-7 2-10-2m4-4c4-2 8-1 10 2-3 2-7 2-10-2";
const PLAY: &str = "M7 4l14 8-14 8Z";
const PAUSE: &str = "M8 5v14m8-14v14";

pub(super) fn panel(live: bool, narrow: bool, cx: &mut Context<Stream>) -> Div {
    let foreground = rgb(0xf4f4f3);
    let colors = styles::colors();
    let dark = colors.paper.r < 0.5;
    let control = if live { "Pause stream" } else { "Play stream" };
    div()
        .debug_selector(|| "livestream-video".to_owned())
        .min_w_0()
        .when(narrow, |video| video.w_full().h(px(168.)).rounded_t_lg())
        .when(!narrow, |video| video.flex_1().h(px(320.)).rounded_l_lg())
        .flex()
        .flex_col()
        .justify_between()
        .p_3()
        .text_color(foreground)
        .text_size(px(13.))
        .bg(linear_gradient(
            160.,
            linear_color_stop(rgb(if dark { 0x3a3937 } else { 0x55534d }), 0.),
            linear_color_stop(rgb(if dark { 0x0c0c0b } else { 0x1c1c1b }), 1.),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(14.))
                        .child("Sourdough at Home"),
                )
                .child("with Nora"),
        )
        .child(
            div()
                .self_center()
                .text_color(foreground.opacity(0.35))
                .child(styles::Icon(WHEAT, 56.)),
        )
        .child(
            styles::row()
                .flex_wrap()
                .child(
                    styles::button(Button::new(), false)
                        .aria_label(control)
                        .size(px(28.))
                        .px_0()
                        .rounded_full()
                        .bg(rgb(0x242423))
                        .border_color(foreground)
                        .text_color(foreground)
                        .focus_visible(styles::search_focus)
                        .child(
                            div()
                                .debug_selector(|| "livestream-play".to_owned())
                                .child(styles::Icon(if live { PAUSE } else { PLAY }, 14.)),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.stream(cx))),
                )
                .child(
                    div()
                        .px_2()
                        .rounded_full()
                        .border_1()
                        .border_color(foreground)
                        .text_size(px(12.))
                        .child(if live { "Live" } else { "Paused" }),
                )
                .child(div().ml_auto().child("1,204 watching")),
        )
}
