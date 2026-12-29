#![allow(clippy::float_cmp)]
use super::*;
use gpui::{
    Context, InteractiveElement, ParentElement, Render, Styled, TestAppContext, canvas, div,
};
use std::cell::Cell;

fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

#[test]
fn placement_props_override_only_the_supplied_component_defaults() {
    let options = PositionProps::default().options(PositionOptions::default());
    assert_eq!((options.side, options.align), (Side::Bottom, Align::Start));
    assert_eq!(
        (options.side_offset, options.align_offset),
        (px(4.), px(0.))
    );

    let options = PositionProps {
        side: Some(Side::Top),
        side_offset: Some(px(8.)),
        ..Default::default()
    }
    .options(PositionOptions {
        side: Side::Right,
        align: Align::Center,
        side_offset: px(0.),
        ..Default::default()
    });
    assert_eq!((options.side, options.align), (Side::Top, Align::Center));
    assert_eq!(options.side_offset, px(8.));
}

// Upstream `test/position.test.ts`.

fn viewport() -> Bounds<Pixels> {
    rect(0., 0., 1000., 800.)
}

fn popup() -> Size<Pixels> {
    size(px(200.), px(300.))
}

fn options() -> Placing {
    (&PositionOptions::default()).into()
}

#[test]
fn opens_below_the_anchor_lined_up_with_its_start() {
    let result = compute_placement(rect(100., 100., 80., 30.), popup(), viewport(), options());
    assert_eq!(result.origin, point(px(100.), px(134.)));
    assert_eq!(result.side, PhysicalSide::Bottom);
}

#[test]
fn a_point_is_a_zero_size_start_anchor() {
    let result = compute_placement(
        rect(100., 100., 0., 0.),
        popup(),
        viewport(),
        Placing {
            side_offset: px(0.),
            ..options()
        },
    );
    assert_eq!(result.origin, point(px(100.), px(100.)));
    assert_eq!(result.side, PhysicalSide::Bottom);
}

#[test]
fn flips_above_when_there_is_no_room_below() {
    let result = compute_placement(rect(100., 700., 80., 30.), popup(), viewport(), options());
    assert_eq!(result.origin.y, px(396.));
    assert_eq!(result.side, PhysicalSide::Top);
}

#[test]
fn stays_below_when_neither_side_fits_but_below_has_more_room() {
    let result = compute_placement(
        rect(100., 300., 80., 30.),
        size(px(200.), px(700.)),
        viewport(),
        options(),
    );
    assert_eq!(result.side, PhysicalSide::Bottom);
}

#[test]
fn shifts_along_the_anchor_to_stay_on_screen() {
    let result = compute_placement(rect(950., 100., 40., 30.), popup(), viewport(), options());
    assert_eq!(result.origin.x, px(1000. - 200. - 8.));
}

#[test]
fn submenus_flip_to_the_left_when_there_is_no_room_on_the_right() {
    let result = compute_placement(
        rect(850., 100., 120., 30.),
        popup(),
        viewport(),
        Placing {
            side: Side::Right,
            side_offset: px(0.),
            ..options()
        },
    );
    assert_eq!(result.origin.x, px(650.));
    assert_eq!(result.side, PhysicalSide::Left);
}

#[test]
fn start_means_the_right_edge_in_right_to_left_layouts() {
    let result = compute_placement(
        rect(500., 100., 80., 30.),
        popup(),
        viewport(),
        Placing {
            rtl: true,
            ..options()
        },
    );
    assert_eq!(result.origin.x, px(580. - 200.));
}

#[test]
fn inline_start_and_inline_end_are_start_and_end() {
    let place = |side, rtl| {
        compute_placement(
            rect(500., 100., 80., 30.),
            popup(),
            viewport(),
            Placing {
                side,
                rtl,
                ..options()
            },
        )
    };
    for rtl in [false, true] {
        assert_eq!(place(Side::InlineStart, rtl), place(Side::Start, rtl));
        assert_eq!(place(Side::InlineEnd, rtl), place(Side::End, rtl));
    }
    assert_eq!(place(Side::InlineStart, false).side, PhysicalSide::Left);
    assert_eq!(place(Side::InlineStart, true).side, PhysicalSide::Right);
}

#[test]
fn logical_sides_follow_reading_direction_before_collision_flips() {
    for (side, rtl, preferred) in [
        (Side::Start, false, PhysicalSide::Left),
        (Side::End, false, PhysicalSide::Right),
        (Side::Start, true, PhysicalSide::Right),
        (Side::End, true, PhysicalSide::Left),
    ] {
        let options = Placing {
            side,
            rtl,
            side_offset: px(0.),
            ..options()
        };
        let roomy = compute_placement(rect(450., 300., 100., 40.), popup(), viewport(), options);
        assert_eq!(roomy.side, preferred, "{side:?}, rtl={rtl}");

        let x = if preferred == PhysicalSide::Left {
            10.
        } else {
            890.
        };
        let constrained = compute_placement(rect(x, 300., 100., 40.), popup(), viewport(), options);
        assert_eq!(
            constrained.side,
            preferred.opposite(),
            "{side:?}, rtl={rtl}"
        );
        assert_eq!(
            constrained.origin.x,
            px(if preferred == PhysicalSide::Left {
                110.
            } else {
                690.
            }),
        );
    }
}

#[test]
fn reports_the_space_left_below_for_sizing() {
    let result = compute_placement(rect(100., 100., 80., 30.), popup(), viewport(), options());
    assert_eq!(result.available.height, px(800. - 8. - 134.));
}

#[test]
fn leaves_with_an_anchor_scrolled_off_screen_instead_of_staying_behind_at_the_edge() {
    let result = compute_placement(rect(-600., 100., 80., 30.), popup(), viewport(), options());
    assert_eq!(result.origin.x, px(-600. + 80.));
}

#[test]
fn goes_inside_an_anchor_bigger_than_it_when_neither_side_has_room_like_a_context_area() {
    let result = compute_placement(rect(0., 0., 1000., 800.), popup(), viewport(), options());
    assert_eq!(result.origin, point(px(8.), px(800. - 300. - 8.)));
    assert_eq!(result.side, PhysicalSide::Bottom);
    assert_eq!(result.available.height, px(800. - 16.));
}

#[test]
fn leaves_with_a_big_anchor_scrolled_off_screen() {
    let result = compute_placement(
        rect(0., -2000., 1000., 800.),
        popup(),
        viewport(),
        options(),
    );
    assert_eq!(result.origin.y, px(-2000. + 800. + 4.));
}

#[test]
fn keeps_an_align_offset_that_takes_it_past_the_anchor_when_it_fits() {
    let result = compute_placement(
        rect(100., 100., 80., 30.),
        popup(),
        viewport(),
        Placing {
            align_offset: px(200.),
            ..options()
        },
    );
    assert_eq!(result.origin.x, px(300.));
}

#[test]
fn keeps_to_the_part_of_the_page_a_pinch_zoom_shows() {
    let zoomed = rect(640., 200., 640., 400.);
    let result = compute_placement(rect(1100., 300., 80., 30.), popup(), zoomed, options());
    assert_eq!(result.origin.x, px(640. + 640. - 200. - 8.));
    assert_eq!(result.side, PhysicalSide::Bottom);
    assert_eq!(result.available.height, px(200. + 400. - 8. - 334.));
    let flipped = compute_placement(rect(1100., 500., 80., 30.), popup(), zoomed, options());
    assert_eq!(flipped.origin.y, px(500. - 4. - 300.));
    assert_eq!(flipped.side, PhysicalSide::Top);
}

#[test]
fn arrow_offset_is_where_the_anchors_center_falls_along_the_edge_facing_it() {
    let popup = rect(100., 200., 200., 80.);
    let offset = |anchor, side| arrow_offset(anchor, popup, side, px(6.));
    assert_eq!(
        offset(rect(150., 150., 40., 20.), PhysicalSide::Bottom),
        px(70.)
    );
    assert_eq!(
        offset(rect(20., 220., 40., 20.), PhysicalSide::Right),
        px(30.)
    );
}

#[test]
fn arrow_offset_stays_arrow_padding_away_from_the_corners() {
    let popup = rect(100., 200., 200., 80.);
    let offset = |anchor, side| arrow_offset(anchor, popup, side, px(6.));
    assert_eq!(
        offset(rect(0., 150., 20., 20.), PhysicalSide::Bottom),
        px(6.)
    );
    assert_eq!(
        offset(rect(400., 150., 20., 20.), PhysicalSide::Top),
        px(194.)
    );
}

#[test]
fn measured_arrow_centers_on_the_facing_edge_and_reports_corner_clamping() {
    let popup = rect(50., 40., 200., 100.);
    let arrow = size(px(12.), px(6.));
    let place = |anchor, popup| compute_arrow(anchor, popup, arrow, PhysicalSide::Bottom, px(6.));
    assert_eq!(
        place(rect(100., 0., 60., 30.), popup),
        ArrowPlacement {
            offset: px(74.),
            clamped: false
        }
    );
    assert_eq!(
        place(rect(0., 0., 10., 30.), rect(40., 40., 200., 100.)),
        ArrowPlacement {
            offset: px(6.),
            clamped: true
        }
    );
    let right = compute_arrow(
        rect(0., 100., 30., 40.),
        rect(40., 60., 200., 100.),
        size(px(6.), px(12.)),
        PhysicalSide::Right,
        px(6.),
    );
    assert_eq!(
        right,
        ArrowPlacement {
            offset: px(54.),
            clamped: false
        }
    );
}

// The rest are this port's own.

#[test]
fn follows_moving_anchors_and_keeps_its_place_when_the_anchor_hides() {
    let mut position = Position::default();
    let first = position.update(
        Some(rect(100., 100., 80., 30.)),
        popup(),
        viewport(),
        options(),
    );
    let moved = position.update(
        Some(rect(100., 700., 80., 30.)),
        popup(),
        viewport(),
        options(),
    );
    assert_ne!(moved, first);
    assert_eq!(position.update(None, popup(), viewport(), options()), moved);
    assert_eq!(position.update(None, popup(), viewport(), options()), moved);
}

#[test]
fn stays_inside_when_only_the_popup_size_changes() {
    let anchor = Some(rect(0., 250., 1000., 300.));
    let mut position = Position::default();
    let first = position.update(anchor, popup(), viewport(), options());
    let grown = position.update(anchor, size(px(200.), px(310.)), viewport(), options());
    assert!(first.inside);
    assert!(grown.inside);
}

#[test]
fn aligns_end_and_center_and_flips_sideways() {
    let popup = size(px(200.), px(120.));
    let anchor = rect(500., 300., 80., 30.);
    let top = Placing {
        side: Side::Top,
        ..options()
    };
    let end = Placing {
        align: Align::End,
        align_offset: px(2.),
        ..top
    };
    let center = Placing {
        align: Align::Center,
        ..top
    };
    assert_eq!(
        compute_placement(anchor, popup, viewport(), end).origin.x,
        px(378.)
    );
    assert_eq!(
        compute_placement(anchor, popup, viewport(), center)
            .origin
            .x,
        px(440.)
    );
    let left = Placing {
        side: Side::Left,
        ..options()
    };
    let beside = compute_placement(rect(500., 740., 80., 30.), popup, viewport(), left);
    assert_eq!(beside.origin, point(px(296.), px(672.)));
    assert_eq!(beside.side, PhysicalSide::Left);
    let flipped = compute_placement(rect(100., 740., 80., 30.), popup, viewport(), left);
    assert_eq!(flipped.origin, point(px(184.), px(672.)));
    assert_eq!(flipped.side, PhysicalSide::Right);
}

#[test]
fn transform_origin_is_the_anchor_edge_it_opens_from() {
    let anchor = rect(100., 100., 80., 30.);
    let placement = compute_placement(anchor, popup(), viewport(), options());
    assert_eq!(
        transform_origin(anchor, popup(), placement, false),
        point(px(0.), px(-4.))
    );
    let above = rect(100., 700., 80., 30.);
    let placement = compute_placement(above, popup(), viewport(), options());
    assert_eq!(
        transform_origin(above, popup(), placement, false),
        point(px(0.), px(304.))
    );
}

type Seen = Rc<Cell<Option<(PopupGeometry, Bounds<Pixels>)>>>;

struct Menu {
    at: Point<Pixels>,
    seen: Seen,
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let seen = self.seen.clone();
        div().id("page").size_full().child(position(
            self.at,
            move |geometry, _, _| {
                let seen = seen.clone();
                div()
                    .w(px(200.))
                    .h(px(300.))
                    .child(
                        canvas(
                            move |bounds, _, _| seen.set(Some((geometry, bounds))),
                            |_, _, _, _| {},
                        )
                        .size_full(),
                    )
                    .into_any_element()
            },
            PositionOptions::default(),
            None,
        ))
    }
}

#[gpui::test]
fn position_places_a_popup_at_a_point_and_flips_it_where_there_is_no_room(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(None));
    let (view, cx) = cx.add_window_view(|_, _| Menu {
        at: point(px(100.), px(100.)),
        seen: seen.clone(),
    });
    cx.simulate_resize(size(px(1000.), px(800.)));
    cx.run_until_parked();
    let (geometry, bounds) = seen.get().expect("the popup rendered");
    assert_eq!(geometry.side, PhysicalSide::Bottom);
    assert_eq!(bounds.origin, point(px(100.), px(104.)));
    assert_eq!(geometry.available.height, px(800. - 8. - 104.));

    view.update(cx, |menu, cx| {
        menu.at = point(px(100.), px(700.));
        cx.notify();
    });
    cx.run_until_parked();
    let (geometry, bounds) = seen.get().expect("the popup rendered");
    assert_eq!(geometry.side, PhysicalSide::Top);
    assert_eq!(bounds.origin, point(px(100.), px(700. - 4. - 300.)));
    assert_eq!(geometry.transform_origin, point(px(0.), px(304.)));
}

#[gpui::test]
fn native_scroll_keeps_placement_attached_to_offscreen_anchor(cx: &mut gpui::TestAppContext) {
    use gpui::Context;
    use gpui::{
        InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle,
        StatefulInteractiveElement, Styled, div,
    };
    use std::{cell::RefCell, rc::Rc};

    struct View {
        scroll: ScrollHandle,
        placement: Rc<RefCell<Position>>,
    }

    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let position = self.placement.clone();
            div()
                .id("scroll")
                .size_full()
                .overflow_x_scroll()
                .track_scroll(&self.scroll)
                .child(
                    div()
                        .w(px(1800.))
                        .h(px(200.))
                        .pt(px(100.))
                        .flex_none()
                        .child(div().w(px(80.)).h(px(30.)))
                        .on_children_prepainted(move |children, _, _| {
                            position.borrow_mut().update(
                                children.first().copied(),
                                size(px(200.), px(300.)),
                                rect(0., 0., 1000., 800.),
                                &PositionOptions::default(),
                            );
                        }),
                )
        }
    }

    let placement = Rc::new(RefCell::new(Position::default()));
    let (view, cx) = cx.add_window_view(|_, _| View {
        scroll: ScrollHandle::new(),
        placement: placement.clone(),
    });
    cx.simulate_resize(size(px(1000.), px(800.)));
    cx.update(|window, app| window.draw(app).clear(app));
    assert_eq!(placement.borrow().placement.unwrap().origin.x, px(8.));
    view.update(cx, |view, cx| {
        view.scroll.set_offset(point(px(-600.), px(0.)));
        cx.notify();
    });
    cx.update(|window, app| window.draw(app).clear(app));
    assert_eq!(
        placement.borrow().placement.unwrap().origin,
        point(px(-520.), px(134.))
    );
}

#[gpui::test]
fn position_retains_exit_geometry_when_a_native_anchor_detaches(cx: &mut TestAppContext) {
    use crate::kernel::{PartHandle, Parts, Scope};
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, canvas, div};

    struct Anchored {
        handle: Rc<PartHandle>,
        present: bool,
        other: Rc<PartHandle>,
        use_other: bool,
        hide: bool,
        hidden: Rc<Cell<usize>>,
        drawn: Rc<Cell<Option<Bounds<Pixels>>>>,
    }

    impl Render for Anchored {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hidden = self.hidden.clone();
            let drawn = self.drawn.clone();
            let anchor = if self.use_other {
                &self.other
            } else {
                &self.handle
            };
            div()
                .child(crate::parts::wrap(
                    Scope::default(),
                    div().hidden(),
                    Some("other-anchor".into()),
                    vec![self.other.clone()],
                ))
                .children(self.present.then(|| {
                    crate::parts::wrap(
                        Scope::default(),
                        if self.hide {
                            div().hidden()
                        } else {
                            div().w(px(30.)).h(px(20.))
                        },
                        Some("tracked-anchor".into()),
                        vec![self.handle.clone()],
                    )
                }))
                .child(position(
                    anchor.clone(),
                    move |_, _, _| {
                        let drawn = drawn.clone();
                        canvas(move |bounds, _, _| drawn.set(Some(bounds)), |_, _, _, _| {})
                            .size(px(40.))
                            .into_any_element()
                    },
                    PositionOptions::default(),
                    Some(Rc::new(move |_, _| hidden.set(hidden.get() + 1))),
                ))
        }
    }

    let hidden = Rc::new(Cell::new(0));
    let drawn = Rc::new(Cell::new(None));
    let (view, cx) = cx.add_window_view(|_, cx| Anchored {
        handle: Parts::default().ensure("anchor", &"tracked".into(), cx),
        present: true,
        other: Parts::default().ensure("anchor", &"other".into(), cx),
        use_other: false,
        hide: false,
        hidden: hidden.clone(),
        drawn: drawn.clone(),
    });
    crate::testing::settle(cx);
    let geometry = drawn.get().expect("placed popup");
    assert_eq!(hidden.get(), 0);

    // A different, initially hidden part did not lose a rendered box.
    view.update(cx, |view, cx| {
        view.use_other = true;
        cx.notify();
    });
    drawn.set(None);
    crate::testing::settle(cx);
    assert_eq!(drawn.get(), Some(geometry));
    assert_eq!(hidden.get(), 0);
    view.update(cx, |view, cx| {
        view.use_other = false;
        view.hide = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(hidden.get(), 1);
    assert_eq!(drawn.get(), Some(geometry));
    view.update(cx, |view, cx| {
        view.hide = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    hidden.set(0);
    view.update(cx, |view, cx| {
        view.present = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    // A cached frame may still hold the previous element lease. Draw again
    // after GPUI drops it and read the anchored state with the popup still mounted.
    cx.update(|window, _| window.refresh());
    crate::testing::settle(cx);
    view.read_with(cx, |view, _| {
        assert!(Anchor::Element(view.handle.clone()).rect().is_none());
    });
    assert_eq!(hidden.get(), 0);
    assert_eq!(drawn.get(), Some(geometry));

    cx.update(|window, _| window.refresh());
    crate::testing::settle(cx);
    assert_eq!(hidden.get(), 0);
}
