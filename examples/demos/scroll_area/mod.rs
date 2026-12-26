use crate::shared::styles;
use gpui::{Div, Orientation, div, prelude::*, px};
use gpui_ui_sdk::scroll_area::{
    ScrollArea, ScrollAreaContent, ScrollAreaScrollbar, ScrollAreaThumb, ScrollAreaViewport,
};

demos!(
    basic,
    both_axes,
    controller,
    edge_fade,
    hide_delay,
    horizontal,
    native_scrollbars,
    render,
    rtl,
    r#type
);

fn area(root: ScrollArea, horizontal: bool, vertical: bool, bars: bool) -> Div {
    let colors = styles::colors();
    let content = ScrollAreaContent::new().flex_none();
    let content = if horizontal && vertical {
        let releases = [
            [
                "v1.12.0",
                "Oct 28, 2026",
                "Latest",
                "18,204",
                "4.3 MB",
                "20+",
            ],
            [
                "v1.11.2",
                "Oct 14, 2026",
                "Stable",
                "26,931",
                "4.2 MB",
                "20+",
            ],
            ["v1.11.1", "Oct 2, 2026", "Stable", "9,412", "4.2 MB", "20+"],
            [
                "v1.11.0",
                "Sep 23, 2026",
                "Stable",
                "31,077",
                "4.2 MB",
                "20+",
            ],
            [
                "v1.10.3",
                "Sep 9, 2026",
                "Stable",
                "12,640",
                "4.1 MB",
                "18+",
            ],
            [
                "v1.10.2",
                "Aug 27, 2026",
                "Stable",
                "8,315",
                "4.1 MB",
                "18+",
            ],
            [
                "v1.10.1",
                "Aug 18, 2026",
                "Stable",
                "5,902",
                "4.1 MB",
                "18+",
            ],
            [
                "v1.10.0",
                "Aug 5, 2026",
                "Stable",
                "22,486",
                "4.0 MB",
                "18+",
            ],
            [
                "v1.9.4",
                "Jul 21, 2026",
                "Deprecated",
                "3,118",
                "3.9 MB",
                "18+",
            ],
            [
                "v1.9.3",
                "Jul 8, 2026",
                "Deprecated",
                "2,764",
                "3.9 MB",
                "18+",
            ],
            [
                "v1.9.2",
                "Jun 24, 2026",
                "Deprecated",
                "1,950",
                "3.9 MB",
                "18+",
            ],
            [
                "v1.9.1",
                "Jun 10, 2026",
                "Deprecated",
                "1,208",
                "3.8 MB",
                "18+",
            ],
        ];
        content.w(px(650.)).children(releases.map(release_row))
    } else if horizontal {
        content.flex().w(px(8. * 76.)).gap_2().children(
            [
                ("Sand", 0xe6d8bf),
                ("Clay", 0xc98b6b),
                ("Rust", 0xa4502f),
                ("Moss", 0x7d8b5a),
                ("Sage", 0xb5c2a3),
                ("Fog", 0xc9d1d6),
                ("Slate", 0x5b6b78),
                ("Ink", 0x2b2f36),
            ]
            .map(|(name, color)| {
                div()
                    .flex_none()
                    .w(px(68.))
                    .p_1()
                    .child(div().h(px(52.)).rounded_md().bg(gpui::rgb(color)))
                    .child(name)
            }),
        )
    } else {
        content.w(px(225.)).children((1..=50).rev().map(|row| {
            div()
                .p_3()
                .border_b_1()
                .border_color(colors.line)
                .child(format!("v1.2.{row}"))
        }))
    };
    let root = root
        .relative()
        .max_w_full()
        .w(px(250.))
        .h(px(if vertical { 170. } else { 110. }))
        .border_1()
        .border_color(colors.line)
        .when(horizontal && vertical, |root| {
            root.child(release_row([
                "Version",
                "Date",
                "Status",
                "Downloads",
                "Size",
                "Node",
            ]))
        })
        .child(
            ScrollAreaViewport::new()
                .w_full()
                .when(horizontal && vertical, |viewport| viewport.h(px(132.)))
                .when(!(horizontal && vertical), |viewport| viewport.h_full())
                .child(content),
        );
    let bar = |axis| {
        let track = ScrollAreaScrollbar::new(axis)
            .absolute()
            .rounded_full()
            .with_state(|track, state| track.opacity(if state.visible { 1. } else { 0. }));
        let thumb = ScrollAreaThumb::new(axis).rounded_full().bg(colors.muted);
        if axis == Orientation::Vertical {
            track
                .right_1()
                .top_1()
                .when(horizontal, |track| track.bottom_4())
                .when(!horizontal, |track| track.bottom_1())
                .w_2()
                .child(thumb.w_full())
        } else {
            track
                .bottom_1()
                .left_1()
                .when(vertical, |track| track.right_4())
                .when(!vertical, |track| track.right_1())
                .h_2()
                .child(thumb.h_full())
        }
    };
    div().w_full().child(
        root.children((bars && vertical).then(|| bar(Orientation::Vertical)))
            .children((bars && horizontal).then(|| bar(Orientation::Horizontal))),
    )
}

fn release_row(cells: [&'static str; 6]) -> Div {
    div()
        .flex()
        .border_b_1()
        .border_color(styles::colors().line)
        .children(cells.map(|cell| div().w(px(108.)).flex_none().px_2().py_1().child(cell)))
}
