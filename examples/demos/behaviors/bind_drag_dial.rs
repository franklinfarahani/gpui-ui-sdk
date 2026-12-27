// Adapted from UI SDK's pointer drag example (Apache-2.0).
use super::drag_pointer_examples::{self, Example};
use crate::shared::styles;
use gpui::{
    App, Bounds, BoxShadow, Div, FontWeight, PathBuilder, Pixels, Point, Rgba, Stateful, Window,
    canvas, div, fill, hsla, point, prelude::*, px, size,
};

pub(super) const SWEEP: f32 = 270.;
const START: f32 = 135.;

fn on_circle(center: Point<Pixels>, radius: Pixels, angle: f32) -> Point<Pixels> {
    let (sin, cos) = angle.to_radians().sin_cos();
    center + point(radius * cos, radius * sin)
}

fn arc(
    window: &mut Window,
    center: Point<Pixels>,
    radius: Pixels,
    sweep: f32,
    width: Pixels,
    color: Rgba,
) {
    if sweep <= 0. {
        return;
    }
    let mut path = PathBuilder::stroke(width);
    path.move_to(on_circle(center, radius, START));
    path.arc_to(
        point(radius, radius),
        px(0.),
        sweep > 180.,
        true,
        on_circle(center, radius, START + sweep),
    );
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn circle(window: &mut Window, center: Point<Pixels>, radius: Pixels, color: Rgba) {
    let bounds = Bounds::new(
        center - point(radius, radius),
        size(radius * 2., radius * 2.),
    );
    window.paint_quad(fill(bounds, color).corner_radii(radius));
}

pub(super) fn layout(handle: Stateful<Div>, volume: f32) -> Div {
    let colors = styles::colors();
    let shown = volume.round();
    let sweep = shown * SWEEP / 100.;
    let dial = handle
        .size(px(136.))
        .rounded_full()
        .focus_visible(styles::search_focus)
        .flex_none()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let center = bounds.center();
                    let scale = f32::from(bounds.size.width) / 120.;
                    let radius = px(54. * scale);
                    let stroke = px(6. * scale);
                    arc(window, center, radius, SWEEP, stroke, colors.line_faint);
                    arc(window, center, radius, sweep, stroke, colors.ink);

                    circle(window, center, px(42.5 * scale), colors.line);
                    circle(window, center, px(41.5 * scale), colors.tint);
                    let mark = on_circle(center, radius, START + sweep);
                    circle(window, mark, px(6. * scale), colors.ink);
                    circle(window, mark, px(4. * scale), colors.surface_1);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(136. / 120. * 24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{shown:.0}")),
        );
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_3()
        .p_6()
        .rounded(px(10.))
        .bg(colors.surface_1)
        .shadow(vec![
            BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
            BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0.09, 0.05)).blur_radius(px(1.)),
        ])
        .child(
            div()
                .size(px(34.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .border_1()
                .border_color(colors.line)
                .child(styles::Icon(
                    "M6 3h12a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM12 7h.01M15 14a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
                    16.,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_grow_1()
                .flex_basis(px(128.))
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Kitchen Speaker"))
                .child(styles::hint().child("Playing Morning Mix")),
        )
        .child(dial)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_pointer_examples::open(Example::Dial, window, cx)
}
