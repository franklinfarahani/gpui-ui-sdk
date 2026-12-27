// Adapted from UI SDK's home screen reorder example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, BoxShadow, Div, FontWeight, IntoElement, Rgba, Window, div, prelude::*, px, rgb};
use gpui_ui_sdk::color::{Color, ColorSpace, convert_color, mix_color};

pub(super) const PADDING: f32 = 12.;

pub(super) const APPS: &[(&str, &str, u32, &str)] = &[
    (
        "mail",
        "Mail",
        0x7cc4f8,
        "M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM22 6l-10 7L2 6",
    ),
    (
        "calendar",
        "Calendar",
        0xf59bb5,
        "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM8 2v4m8-4v4M3 10h18",
    ),
    (
        "photos",
        "Photos",
        0xf5c542,
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM10 8.5a1.5 1.5 0 1 0-3 0 1.5 1.5 0 1 0 3 0ZM21 15l-4-4L7 21",
    ),
    (
        "camera",
        "Camera",
        0xb8b8b4,
        "M4 6h4l2-3h4l2 3h4a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2ZM16 13a4 4 0 1 0-8 0 4 4 0 1 0 8 0Z",
    ),
    (
        "maps",
        "Maps",
        0x8fd694,
        "M3 6l6-3 6 3 6-3v15l-6 3-6-3-6 3V6ZM9 3v15m6-12v15",
    ),
    (
        "weather",
        "Weather",
        0x9ad5f0,
        "M12 2v2m7 1-1.4 1.4M22 12h-2M5 5l1.4 1.4M15 6a5 5 0 0 1 3 8M7 21h10a3 3 0 1 0-.4-6A5 5 0 0 0 7 14a3.5 3.5 0 1 0 0 7Z",
    ),
    (
        "clock",
        "Clock",
        0xf7a86b,
        "M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0ZM12 6v6l4 2",
    ),
    (
        "notes",
        "Notes",
        0xf2df7a,
        "M4 6h3M4 10h3M4 14h3M4 18h3m11-9V4a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h6m4-10 3 3m-9 6 .6-3.6 6.2-6.2a2.1 2.1 0 0 1 3 3l-6.2 6.2L12 21Z",
    ),
    (
        "music",
        "Music",
        0xf28b82,
        "M9 18V5l11-2v13M9 18c0 1.1-1.3 2-3 2s-3-.9-3-2 1.3-2 3-2 3 .9 3 2Zm11-2c0 1.1-1.3 2-3 2s-3-.9-3-2 1.3-2 3-2 3 .9 3 2Z",
    ),
    (
        "messages",
        "Messages",
        0x9fe0b0,
        "M21 11.5a8.5 8.5 0 0 1-12.3 7.6L3 21l1.9-5.7A8.5 8.5 0 1 1 21 11.5Z",
    ),
    (
        "files",
        "Files",
        0xb9a3f5,
        "M4 20a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h4l3 3h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2Z",
    ),
    (
        "settings",
        "Settings",
        0xc9c9c5,
        "M10.5 2h3l.6 2.6 2 .8 2.3-1.4 2.1 2.1-1.4 2.3.8 2 2.6.6v3l-2.6.6-.8 2 1.4 2.3-2.1 2.1-2.3-1.4-2 .8-.6 2.6h-3l-.6-2.6-2-.8-2.3 1.4-2.1-2.1 1.4-2.3-.8-2-2.6-.6v-3l2.6-.6.8-2-1.4-2.3 2.1-2.1 2.3 1.4 2-.8.6-2.6Z M15 12.5a3 3 0 1 0-6 0 3 3 0 1 0 6 0Z",
    ),
];

const WIFI: &str = "M2 8.8a16 16 0 0 1 20 0M5 12.9a11 11 0 0 1 14 0m-11 4a6 6 0 0 1 8 0M12 21h.01";
const BATTERY: &str =
    "M4 6h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Zm18 4v4M6 10v4m4-4v4";

fn app(key: &str) -> (&'static str, &'static str, u32, &'static str) {
    APPS.iter()
        .copied()
        .find(|(id, ..)| *id == key)
        .unwrap_or_else(|| panic!("unknown home screen app: {key}"))
}

pub(super) fn title(key: &str) -> &'static str {
    app(key).1
}

fn icon_fill(surface: Rgba, app: u32) -> Rgba {
    let srgb = |color: Rgba| Color {
        space: ColorSpace::Srgb,
        coords: [color.r, color.g, color.b].map(|channel| Some(f64::from(channel))),
        alpha: f64::from(color.a),
    };
    let mixed = mix_color(srgb(surface), srgb(rgb(app)), 0.62, Default::default());
    let [r, g, b] = convert_color(mixed, ColorSpace::Srgb)
        .coords
        .map(|channel| channel.unwrap_or_default() as f32);
    Rgba { r, g, b, a: 1. }
}

pub(super) fn tile(tile: Div, key: &str, selected: bool, dragging: bool) -> Div {
    let colors = styles::colors();
    let (_, label, color, path) = app(key);
    let shadow = |y, blur, spread, light_alpha, dark_alpha| {
        let color = if colors.surface_1.r < 0.5 {
            gpui::black().opacity(dark_alpha)
        } else {
            rgb(0x171717).opacity(light_alpha).into()
        };
        BoxShadow::new(px(0.), px(y), color)
            .blur_radius(px(blur))
            .spread_radius(px(spread))
    };
    let inset = BoxShadow::new(px(0.), px(0.), colors.ink.opacity(0.12).into())
        .spread_radius(px(1.))
        .inset();
    let shadows = if dragging {
        vec![
            shadow(9., 11., -6., 0.16, 0.8),
            shadow(2., 2., -1., 0.06, 0.53),
            inset,
        ]
    } else if selected {
        vec![
            BoxShadow::new(px(0.), px(0.), colors.ink.into()).spread_radius(px(4.)),
            BoxShadow::new(px(0.), px(0.), colors.tint.into()).spread_radius(px(2.)),
        ]
    } else {
        vec![shadow(2., 1.5, -1., 0.16, 0.6), inset]
    };
    tile.flex_col()
        .items_center()
        .gap(px(6.))
        .rounded(px(8.))
        .cursor_grab()
        .when(dragging, |tile| tile.cursor_move())
        .text_color(colors.ink)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(14.))
        .child(
            div()
                .flex_none()
                .size(px(48.))
                .rounded(px(12.))
                .bg(icon_fill(colors.surface_1, color))
                .shadow(shadows)
                .flex()
                .items_center()
                .justify_center()
                .child(styles::Icon(path, 22.)),
        )
        .child(label)
}

pub(super) fn layout(grid: impl IntoElement) -> Div {
    let colors = styles::colors();
    div()
        .w_full()
        .min_h(px(320.))
        .pt_2()
        .px(px(PADDING))
        .pb_4()
        .gap_4()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .bg(colors.tint)
        .shadow(vec![
            BoxShadow::new(px(0.), px(1.), colors.ink.opacity(0.05).into()).blur_radius(px(1.)),
            BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
        ])
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .px_1()
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.ink)
                .child(div().flex_1().child("10:30"))
                .child(styles::Icon(WIFI, 16.))
                .child(styles::Icon(BATTERY, 16.)),
        )
        .child(
            div()
                .w_full()
                .flex_grow(1.)
                .flex()
                .items_center()
                .justify_center()
                .child(grid),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::reorder_preview::open(super::reorder_preview::QueueKind::Apps, window, cx)
}
