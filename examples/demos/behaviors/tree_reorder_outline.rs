// Adapted from UI SDK's tree reorder example (Apache-2.0).
use super::drag_tree_examples::{self, Example};
use crate::shared::{SANS_FONT, styles};
use gpui::{
    App, Bounds, BoxShadow, ContentMask, Div, FontWeight, IntoElement, PathBuilder, Pixels, Rgba,
    ShapedLine, TextAlign, TextRun, Window, canvas, div, fill, font, hsla, point, prelude::*, px,
    size,
};

pub(super) const KEYS: &str = "Press Space to pick up a section with everything under it. Up and Down move it, Left and Right change its level, Space drops it and Escape puts it back.";

const GRIP: &str = "M9 5h.01M9 12h.01M9 19h.01M15 5h.01M15 12h.01M15 19h.01";

fn minutes(title: &str) -> u8 {
    match title {
        "Welcome" | "Weekly Planning" => 2,
        "How We Work" | "Holidays" => 3,
        "Working Hours" => 4,
        "Meetings" => 5,
        "Time Off" => 1,
        "Equipment" => 6,
        _ => unreachable!("unknown handbook section {title}"),
    }
}

pub(super) fn header() -> Div {
    div()
        .flex()
        .items_baseline()
        .justify_between()
        .gap_2()
        .px_2()
        .pt_2()
        .pb_3()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Team Handbook"),
        )
        .child(styles::hint().child("Outline"))
}

pub(super) fn label(title: &str, number: &str, narrow: bool) -> String {
    if narrow {
        format!("{number} {title}")
    } else {
        format!("{number} {title}, {} min", minutes(title))
    }
}

fn dotted_rule(window: &mut Window, start: gpui::Point<Pixels>, end: Pixels, color: Rgba) {
    if end > start.x {
        let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(1.), px(2.)]);
        path.move_to(start);
        path.line_to(point(end, start.y));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}

pub(super) fn row(title: &str, number: &str, narrow: bool, dragging: bool) -> Div {
    let colors = styles::colors();
    let ink = if dragging { colors.muted } else { colors.ink };
    let grip = if dragging { ink } else { colors.line };
    let secondary = colors.muted;
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(13.))
        .child(
            div()
                .flex()
                .flex_none()
                .mx(px(-2.))
                .text_color(grip)
                .child(styles::Icon(GRIP, 16.)),
        )
        .child(
            div()
                .flex_none()
                .text_color(secondary)
                .child(number.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap_2()
                .overflow_hidden()
                .child(div().truncate().text_color(ink).child(title.to_owned()))
                .when(!narrow, |d| {
                    d.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                dotted_rule(window, bounds.origin, bounds.right(), grip);
                            },
                        )
                        .flex_1()
                        .h(px(1.)),
                    )
                }),
        )
        .when(!narrow, |d| {
            d.child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(secondary)
                    .child(format!("{} min", minutes(title))),
            )
        })
}

fn shape(text: &str, size: Pixels, color: Rgba, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font(SANS_FONT),
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_owned().into(), size, &[run], None)
}

pub(super) fn paint(
    title: &str,
    narrow: bool,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colors = styles::colors();
    window.paint_drop_shadows(
        bounds,
        px(7.).into(),
        &[
            BoxShadow::new(px(0.), px(0.), colors.ink.opacity(0.12).into()).spread_radius(px(1.)),
            BoxShadow::new(px(0.), px(9.), hsla(0., 0., 0.09, 0.2))
                .blur_radius(px(11.))
                .spread_radius(px(-6.)),
        ],
    );
    window.paint_quad(fill(bounds, colors.surface_1).corner_radii(px(7.)));
    let center = point(bounds.left() + px(14.), bounds.center().y);
    for x in [-2., 2.] {
        for y in [-4.67, 0., 4.67] {
            let dot = Bounds::new(
                center + point(px(x - 0.67), px(y - 0.67)),
                size(px(1.34), px(1.34)),
            );
            window.paint_quad(fill(dot, colors.line).corner_radii(px(0.67)));
        }
    }

    let title_text = title;
    let title = shape(title_text, px(13.), colors.ink, window);
    let hint = if narrow {
        None
    } else {
        Some(shape(
            &format!("{} min", minutes(title_text)),
            px(12.),
            colors.muted,
            window,
        ))
    };
    let text_left = bounds.left() + px(28.);
    let text_right = bounds.right() - px(8.);
    let text_top = bounds.center().y - px(10.);
    let right = hint
        .as_ref()
        .map_or(text_right, |hint| text_right - hint.width - px(8.));
    window.with_content_mask(
        Some(ContentMask {
            bounds: Bounds::new(
                point(text_left, bounds.top()),
                size((right - text_left).max(px(0.)), bounds.size.height),
            ),
        }),
        |window| {
            let _ = title.paint(
                point(text_left, text_top),
                px(20.),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        },
    );
    if let Some(hint) = hint {
        dotted_rule(
            window,
            point(text_left + title.width + px(8.), bounds.center().y + px(5.)),
            right,
            colors.line,
        );
        let _ = hint.paint(
            point(text_right - hint.width, text_top),
            px(20.),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_tree_examples::open(Example::Outline, window, cx)
}
