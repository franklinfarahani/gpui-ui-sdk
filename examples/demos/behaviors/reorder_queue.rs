// Adapted from UI SDK's play queue reorder example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Div, FontWeight, IntoElement, Rgba, Role, Window, div, prelude::*, px, rgb};
use gpui_ui_sdk::color::{Color, ColorSpace, convert_color, mix_color};

pub(super) const SONGS: &[(&str, &str, &str, &str, u32)] = &[
    ("boats", "Paper Boats", "Lena", "3:24", 0x7cc4f8),
    ("bus", "Night Bus Home", "Theo", "4:02", 0xb9a3f5),
    ("honey", "Salt and Honey", "Amara", "2:51", 0xf59bb5),
    ("windows", "Open Windows", "Jonas", "3:37", 0x8fd694),
    ("kites", "Kite Weather", "Mei", "3:09", 0xf7a86b),
];

pub(super) fn song(key: &str) -> (&'static str, &'static str, &'static str, u32) {
    let &(_, title, artist, length, cover) = SONGS
        .iter()
        .find(|(id, ..)| *id == key)
        .unwrap_or_else(|| panic!("unknown play queue song: {key}"));
    (title, artist, length, cover)
}

fn srgb(color: Rgba) -> Color {
    Color {
        space: ColorSpace::Srgb,
        coords: [color.r, color.g, color.b].map(|channel| Some(f64::from(channel))),
        alpha: f64::from(color.a),
    }
}

fn cover(color: u32, size: f32) -> Div {
    let colors = styles::colors();
    let mixed = mix_color(
        srgb(colors.surface_1),
        srgb(rgb(color)),
        0.6,
        Default::default(),
    );
    let [red, green, blue] = convert_color(mixed, ColorSpace::Srgb)
        .coords
        .map(|channel| channel.unwrap_or_default() as f32);
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_1()
        .border_color(colors.ink.opacity(0.12))
        .bg(Rgba {
            r: red,
            g: green,
            b: blue,
            a: 1.,
        })
}

pub(super) fn layout(list: impl IntoElement, wide: bool) -> Div {
    let colors = styles::colors();
    let now = div()
        .id("now-playing")
        .debug_selector(|| "Now Playing".to_owned())
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .px_4()
        .py_3()
        .border_color(colors.ink.opacity(0.12))
        .when(wide, |now| {
            now.w(px(200.))
                .flex_col()
                .justify_center()
                .gap_4()
                .border_r_1()
                .text_center()
        })
        .when(!wide, |now| now.w_full().border_b_1())
        .bg(colors.tint)
        .child(
            cover(0xf5c542, if wide { 120. } else { 44. }).child(styles::Icon(
                "M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3",
                if wide { 40. } else { 24. },
            )),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(!wide, |text| text.flex_1())
                .child(styles::hint().text_size(px(12.)).child("Now Playing"))
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Slow Morning"),
                )
                .child(styles::hint().text_size(px(12.)).child("Noor")),
        );
    let next = styles::stack()
        .min_w_0()
        .when(wide, |column| column.flex_1())
        .py_4()
        .px_3()
        .child(
            div()
                .id("next-up-heading")
                .role(Role::Heading)
                .px_2()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Next Up"),
        )
        .child(list);
    div()
        .w_full()
        .flex()
        .when(!wide, |view| view.flex_col())
        .rounded_lg()
        .overflow_hidden()
        .bg(colors.surface_1)
        .child(now)
        .child(next)
}

pub(super) fn row(row: Div, key: &str) -> Div {
    let (title, artist, length, color) = song(key);
    row.flex_none()
        .flex()
        .items_center()
        .gap_3()
        .pl_2()
        .pr_3()
        .text_size(px(13.))
        .child(cover(color, 32.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .line_height(px(17.))
                .child(div().truncate().child(title))
                .child(styles::hint().text_size(px(12.)).truncate().child(artist)),
        )
        .child(styles::hint().flex_none().text_size(px(12.)).child(length))
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::reorder_preview::open(super::reorder_preview::QueueKind::PlayQueue, window, cx)
}
