use super::{detail, panel, resize, state};
use gpui::{App, ScrollHandle, Window, div, prelude::*};
use gpui_ui_sdk::drawer::{DrawerOptions, SnapPoint};

pub(super) const PLACES: [(&str, &str); 12] = [
    ("Blue Bottle Coffee", "Coffee · 0.2 mi"),
    ("Tartine Bakery", "Bakery · 0.4 mi"),
    ("Dolores Park", "Park · 0.5 mi"),
    ("Mission Dolores", "Landmark · 0.6 mi"),
    ("Ritual Coffee Roasters", "Coffee · 0.7 mi"),
    ("Bi-Rite Creamery", "Ice cream · 0.7 mi"),
    ("Alamo Square", "Park · 1.1 mi"),
    ("The Castro Theatre", "Cinema · 1.2 mi"),
    ("Ferry Building", "Market · 2.3 mi"),
    ("Coit Tower", "Landmark · 2.9 mi"),
    ("Golden Gate Park", "Park · 3.0 mi"),
    ("Lands End", "Trail · 5.4 mi"),
];

const TITLE: &str = "Places nearby";
const HINT: &str = "Drag the drawer, or press the handle, to see more.";

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let scroll = window
        .use_state(cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone();
    let drawer = state(
        window,
        cx,
        DrawerOptions {
            scroll_handle: Some(scroll.clone()),
            snap_points: [0.25, 0.5, 1.].map(SnapPoint::Number).to_vec(),
            default_snap_point: Some(SnapPoint::Number(0.5)),
            expand_on_scroll: true,
            ..Default::default()
        },
    );
    let trigger = drawer.trigger("Find a Place", window, cx);
    let content = drawer.surface(TITLE, HINT, window, cx, |_, window, _| {
        panel()
            .h(window.viewport_size().height)
            .child(resize(&drawer.root))
            .child(drawer.heading(TITLE, HINT))
            .child(
                div()
                    .id("places")
                    .track_scroll(&scroll)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .flex_1()
                    .overflow_y_scroll()
                    .children(PLACES.map(|(name, hint)| div().child(name).child(detail(hint)))),
            )
    });
    div()
        .child(trigger)
        .children(drawer.backdrop())
        .children(content)
}
