use super::*;
use gpui::{Context, Render, TestAppContext};

#[derive(Debug)]
struct Fixture {
    control: ScrollAreaController,
    width: Pixels,
    height: Pixels,
    follow: bool,
    rtl: bool,
}
impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        ScrollArea::new()
            .controller(self.control.clone())
            .stick_to_end(self.follow)
            .rtl(self.rtl)
            .child(
                ScrollAreaViewport::new().w(px(200.)).h(px(180.)).child(
                    ScrollAreaContent::new()
                        .flex_none()
                        .w(self.width)
                        .h(self.height)
                        .child("Content"),
                ),
            )
    }
}

struct TrackFixture(ScrollAreaController);

impl Render for TrackFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let axis = gpui::Orientation::Vertical;
        ScrollArea::new()
            .controller(self.0.clone())
            .r#type(ScrollAreaType::Always)
            .relative()
            .w(px(200.))
            .h(px(180.))
            .child(
                ScrollAreaViewport::new().size_full().child(
                    ScrollAreaContent::new()
                        .flex_none()
                        .w(px(180.))
                        .h(px(900.))
                        .child("Long content"),
                ),
            )
            .child(
                ScrollAreaScrollbar::new(axis)
                    .absolute()
                    .right_0()
                    .top_0()
                    .w(px(16.))
                    .h_full()
                    .child(ScrollAreaThumb::new(axis).w_full()),
            )
    }
}

fn handle(control: &ScrollAreaController) -> ScrollHandle {
    control.0.instance().unwrap().handle().unwrap()
}

#[gpui::test]
fn scroll_area_uses_measured_child_extent(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| Fixture {
        control: control.clone(),
        width: px(180.),
        height: px(900.),
        follow: false,
        rtl: false,
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let handle = handle(&control);
    assert!(handle.max_offset().y > px(0.));
    assert!(control.is_at_start());
    assert!(!control.is_at_end());
    let instant = ScrollAreaScrollOptions {
        behavior: ScrollAreaScrollBehavior::Instant,
    };
    cx.update(|window, cx| control.scroll_to_end(instant, window, cx));
    assert_eq!(handle.offset().y, -handle.max_offset().y);
    assert!(control.is_at_end());
    cx.update(|window, cx| control.scroll_to_start(instant, window, cx));
    assert_eq!(handle.offset().y, px(0.));
    assert!(control.is_at_start());
}

#[gpui::test]
fn two_axis_scroll_keeps_offsets_independent(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| Fixture {
        control: control.clone(),
        width: px(500.),
        height: px(500.),
        follow: false,
        rtl: false,
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let handle = handle(&control);
    assert!(handle.max_offset().x > px(80.));
    handle.set_offset(point(px(-80.), px(-40.)));
    cx.update(|window, cx| {
        control.scroll_to_end(
            ScrollAreaScrollOptions {
                behavior: ScrollAreaScrollBehavior::Instant,
            },
            window,
            cx,
        );
    });
    assert_eq!(handle.offset(), point(px(-80.), -handle.max_offset().y));
}

#[gpui::test]
fn following_end_survives_growth_and_resumes_after_returning(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (view, cx) = cx.add_window_view(|_, _| Fixture {
        control: control.clone(),
        width: px(180.),
        height: px(900.),
        follow: true,
        rtl: false,
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(control.is_at_end());
    assert!(control.is_sticking());
    view.update(cx, |view, cx| {
        view.height += px(200.);
        cx.notify();
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(control.is_at_end());
    let instant = ScrollAreaScrollOptions {
        behavior: ScrollAreaScrollBehavior::Instant,
    };
    cx.update(|window, cx| control.scroll_to_start(instant, window, cx));
    assert!(!control.is_sticking());
    cx.update(|window, cx| control.scroll_to_end(instant, window, cx));
    assert!(control.is_sticking());
}

#[test]
fn thumb_geometry_accounts_for_visible_share_minimum_and_edges() {
    let thumb = |position| parts::thumb_geometry(px(200.), px(200.), px(800.), px(position));
    assert_eq!(
        parts::thumb_geometry(px(100.), px(150.), px(0.), px(99.)),
        (px(0.), px(100.))
    );
    assert_eq!(thumb(0.), (px(0.), px(40.)));
    assert_eq!(thumb(400.), (px(80.), px(40.)));
    assert_eq!(thumb(800.), (px(160.), px(40.)));
    assert_eq!(thumb(-50.), thumb(0.));
    assert_eq!(thumb(900.), thumb(800.));
    assert_eq!(
        parts::thumb_geometry(px(200.), px(200.), px(99_800.), px(99_800.)),
        (px(184.), px(16.))
    );
    assert_eq!(
        parts::thumb_geometry(px(0.), px(200.), px(800.), px(0.)),
        (px(0.), px(0.))
    );
    assert_eq!(
        parts::thumb_geometry(px(200.), px(0.), px(0.), px(0.)),
        (px(0.), px(0.))
    );
}

#[gpui::test]
fn non_overflowing_viewport_skips_keyboard_tab_order(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| Fixture {
        control: control.clone(),
        width: px(100.),
        height: px(100.),
        follow: false,
        rtl: false,
    });
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.focus_next(cx);
        assert!(window.focused(cx).is_none());
    });
    assert!(control.is_at_start());
    assert!(control.is_at_end());
}

#[gpui::test]
fn track_presses_and_thumb_drags_update_the_scroll_offset(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| TrackFixture(control.clone()));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let track = control
        .0
        .instance()
        .unwrap()
        .context
        .element("scrollbar", Some("vertical"))
        .unwrap()
        .bounds()
        .unwrap();
    let x = track.origin.x + px(8.);
    let y = track.origin.y;
    let handle = handle(&control);

    cx.simulate_click(point(x, y + px(140.)), Default::default());
    assert!(handle.offset().y < px(0.));
    cx.update(|window, cx| {
        control.scroll_to_start(
            ScrollAreaScrollOptions {
                behavior: ScrollAreaScrollBehavior::Instant,
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));

    let start = point(x, y + px(10.));
    let outside = point(x - px(45.), y + px(80.));
    cx.simulate_mouse_down(start, gpui::MouseButton::Left, Default::default());
    cx.simulate_mouse_move(outside, gpui::MouseButton::Left, Default::default());
    cx.simulate_mouse_up(outside, gpui::MouseButton::Left, Default::default());
    assert!(handle.offset().y < px(-160.));
}

#[gpui::test]
fn held_track_pages_then_releases_without_a_stray_repeat(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| TrackFixture(control.clone()));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let track = control
        .0
        .instance()
        .unwrap()
        .context
        .element("scrollbar", Some("vertical"))
        .unwrap()
        .bounds()
        .unwrap();
    let press = track.origin + point(px(8.), px(170.));
    let handle = handle(&control);

    cx.simulate_mouse_down(press, gpui::MouseButton::Left, Default::default());
    cx.run_until_parked();
    let first = handle.offset().y;
    assert!(first < px(0.));
    executor.advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(handle.offset().y < first);
    cx.simulate_mouse_up(press, gpui::MouseButton::Left, Default::default());
    let settled = handle.offset().y;
    executor.advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(handle.offset().y, settled);
}

#[gpui::test]
fn escape_rolls_back_thumb_drag_and_window_blur_keeps_its_offset(cx: &mut TestAppContext) {
    for cancel in [true, false] {
        let control = create_scroll_area_controller();
        let (_, cx) = cx.add_window_view(|_, _| TrackFixture(control.clone()));
        cx.update(|window, cx| {
            window.activate_window();
            window.refresh();
            window.simulate_next_frame(cx);
            window.simulate_next_frame(cx);
        });
        let api = control.0.instance().unwrap();
        let track = api
            .context
            .element("scrollbar", Some("vertical"))
            .unwrap()
            .bounds()
            .unwrap();
        let start = track.origin + point(px(8.), px(8.));
        let end = start + point(px(0.), px(60.));
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, Default::default());
        cx.update(|window, cx| window.simulate_next_frame(cx));
        let handle = handle(&control);
        let moved = handle.offset().y;
        assert!(moved < px(0.));
        if cancel {
            cx.simulate_keystrokes("escape");
        } else {
            cx.deactivate_window();
        }
        assert_eq!(handle.offset().y, if cancel { px(0.) } else { moved });
        assert!(api.drag.get().is_none());
    }
}

struct VisibilityFixture {
    control: ScrollAreaController,
    kind: ScrollAreaType,
    content_size: Pixels,
    bars: Rc<Cell<[bool; 2]>>,
}

impl Render for VisibilityFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let horizontal = self.bars.clone();
        let vertical = self.bars.clone();
        ScrollArea::new()
            .controller(self.control.clone())
            .r#type(self.kind)
            .relative()
            .w(px(200.))
            .h(px(200.))
            .child(
                ScrollAreaViewport::new().size_full().child(
                    ScrollAreaContent::new()
                        .flex_none()
                        .size(self.content_size)
                        .child("Content"),
                ),
            )
            .child(
                ScrollAreaScrollbar::new(gpui::Orientation::Horizontal)
                    .absolute()
                    .bottom_0()
                    .h(px(12.))
                    .w_full()
                    .with_state(move |bar, state| {
                        let mut flags = horizontal.get();
                        flags[0] = state.visible;
                        horizontal.set(flags);
                        bar
                    }),
            )
            .child(
                ScrollAreaScrollbar::new(gpui::Orientation::Vertical)
                    .absolute()
                    .right_0()
                    .w(px(12.))
                    .h_full()
                    .with_state(move |bar, state| {
                        let mut flags = vertical.get();
                        flags[1] = state.visible;
                        vertical.set(flags);
                        bar
                    }),
            )
    }
}

#[gpui::test]
fn scroll_visibility_is_axis_specific_and_lingers(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let control = create_scroll_area_controller();
    let bars = Rc::new(Cell::new([false; 2]));
    let (_, cx) = cx.add_window_view(|_, _| VisibilityFixture {
        control: control.clone(),
        kind: ScrollAreaType::Scroll,
        content_size: px(800.),
        bars: bars.clone(),
    });
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    cx.update(|window, cx| {
        let api = control.0.instance().unwrap();
        api.measure(window, cx);
        handle(&control).set_offset(point(px(0.), px(-60.)));
        api.measure(window, cx);
        window.refresh();
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    assert_eq!(bars.get(), [false, true]);
    executor.advance_clock(Duration::from_millis(250));
    cx.update(|window, cx| {
        control.0.instance().unwrap().measure(window, cx);
        window.simulate_next_frame(cx);
    });
    assert_eq!(bars.get(), [false, true]);
    executor.advance_clock(Duration::from_millis(400));
    cx.update(|window, cx| {
        control.0.instance().unwrap().measure(window, cx);
        window.simulate_next_frame(cx);
    });
    assert_eq!(bars.get(), [false, false]);
}

#[gpui::test]
fn always_shows_a_bar_when_content_fits(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let bars = Rc::new(Cell::new([false; 2]));
    let (_, cx) = cx.add_window_view(|_, _| VisibilityFixture {
        control: control.clone(),
        kind: ScrollAreaType::Always,
        content_size: px(50.),
        bars: bars.clone(),
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(control.is_at_start() && control.is_at_end());
    assert_eq!(bars.get(), [true, true]);
}

#[test]
fn scroll_metrics_measure_distances_progress_and_fitting_content() {
    let middle = axis_edges(px(500.), px(120.));
    assert_eq!((middle.before, middle.after), (px(120.), px(380.)));
    assert!((middle.progress - 0.24).abs() < f32::EPSILON);
    let undershoot = axis_edges(px(500.), px(-20.));
    assert_eq!(
        (undershoot.before, undershoot.after, undershoot.progress),
        (px(0.), px(500.), 0.)
    );
    let overshoot = axis_edges(px(500.), px(900.));
    assert_eq!(
        (overshoot.before, overshoot.after, overshoot.progress),
        (px(500.), px(0.), 1.)
    );
    let fits = axis_edges(px(0.5), px(0.25));
    assert_eq!(
        (fits.before, fits.after, fits.progress),
        (px(0.), px(0.), 0.)
    );
}

#[gpui::test]
fn external_scroll_away_from_the_end_releases_following(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| Fixture {
        control: control.clone(),
        width: px(180.),
        height: px(900.),
        follow: true,
        rtl: false,
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(control.is_sticking());
    let scroll = handle(&control);
    cx.update(|window, cx| {
        scroll.set_offset(point(px(0.), -scroll.max_offset().y + px(37.)));
        window.refresh();
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    assert!(!control.is_at_end());
    assert!(!control.is_sticking());
}

#[gpui::test]
fn rtl_horizontal_scroll_starts_on_the_right_and_keys_walk_physically(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| Fixture {
        control: control.clone(),
        width: px(800.),
        height: px(100.),
        follow: false,
        rtl: true,
    });
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
        control
            .0
            .instance()
            .unwrap()
            .context
            .element("viewport", None)
            .unwrap()
            .focus()
            .focus(window, cx);
    });
    let handle = handle(&control);
    assert_eq!(handle.offset().x, -handle.max_offset().x);
    assert!(control.is_at_start());
    cx.simulate_keystrokes("left");
    assert_eq!(handle.offset().x, -handle.max_offset().x + px(40.));
    assert!(!control.is_at_start());
    cx.simulate_keystrokes("end");
    assert_eq!(handle.offset().x, px(0.));
    assert!(control.is_at_end());
    cx.simulate_keystrokes("home");
    assert!(control.is_at_start());
}

#[gpui::test]
fn custom_scrollbar_parts_leave_the_native_accessibility_tree_to_the_viewport(
    cx: &mut TestAppContext,
) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| TrackFixture(control.clone()));
    cx.simulate_accessibility_activation();
    let tree = cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    assert!(tree.contains("Region"));
    assert!(!tree.contains("ScrollBar"));
}

#[gpui::test]
fn auto_and_hover_bars_require_overflow(cx: &mut TestAppContext) {
    let bars = Rc::new(Cell::new([false; 2]));
    let (view, cx) = cx.add_window_view(|_, _| VisibilityFixture {
        control: create_scroll_area_controller(),
        kind: ScrollAreaType::Auto,
        content_size: px(500.),
        bars: bars.clone(),
    });
    let draw = |window: &mut Window, cx: &mut gpui::App| {
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    };
    cx.update(draw);
    assert_eq!(bars.get(), [true; 2]);
    view.update(cx, |view, cx| {
        view.content_size = px(50.);
        cx.notify();
    });
    cx.update(draw);
    assert_eq!(bars.get(), [false; 2]);
    view.update(cx, |view, cx| {
        view.kind = ScrollAreaType::Hover;
        cx.notify();
    });
    cx.update(draw);
    cx.simulate_mouse_move(point(px(40.), px(40.)), None, Default::default());
    cx.update(draw);
    assert_eq!(bars.get(), [false; 2]);
    view.update(cx, |view, cx| {
        view.content_size = px(500.);
        cx.notify();
    });
    cx.update(draw);
    cx.simulate_mouse_move(point(px(60.), px(60.)), None, Default::default());
    cx.update(draw);
    assert_eq!(bars.get(), [true; 2]);
}

struct GutterFixture {
    control: ScrollAreaController,
    outer_wheels: Rc<Cell<usize>>,
}

impl Render for GutterFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::InteractiveElement as _;
        let wheels = self.outer_wheels.clone();
        gpui::div()
            .size_full()
            .on_scroll(move |_, _, _| wheels.set(wheels.get() + 1))
            .child(
                ScrollArea::new()
                    .controller(self.control.clone())
                    .r#type(ScrollAreaType::Always)
                    .relative()
                    .w(px(200.))
                    .h(px(180.))
                    .child(
                        ScrollAreaViewport::new().w(px(180.)).h_full().child(
                            ScrollAreaContent::new()
                                .flex_none()
                                .h(px(900.))
                                .child("Long content"),
                        ),
                    )
                    .child(
                        ScrollAreaScrollbar::new(gpui::Orientation::Vertical)
                            .absolute()
                            .right_0()
                            .top_0()
                            .w(px(16.))
                            .h_full(),
                    )
                    .child(
                        ScrollAreaScrollToEnd::new()
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .child("Jump to latest"),
                    ),
            )
    }
}

#[gpui::test]
fn wheel_on_sibling_scrollbar_reaches_viewport_and_bubbles_at_edge(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let outer_wheels = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view(|_, _| GutterFixture {
        control: control.clone(),
        outer_wheels: outer_wheels.clone(),
    });
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let handle = handle(&control);
    let wheel = gpui::ScrollEvent {
        position: point(px(190.), px(50.)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-30.))),
        modifiers: Default::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    };
    cx.simulate_event(wheel.clone());
    assert_eq!(handle.offset().y, px(-30.));
    assert_eq!(outer_wheels.get(), 0);
    handle.set_offset(point(px(0.), -handle.max_offset().y));
    cx.simulate_event(wheel);
    assert_eq!(handle.offset().y, -handle.max_offset().y);
    assert_eq!(outer_wheels.get(), 1);
}

#[gpui::test]
fn jump_to_end_moves_keyboard_focus_to_viewport(cx: &mut TestAppContext) {
    let control = create_scroll_area_controller();
    let (_, cx) = cx.add_window_view(|_, _| GutterFixture {
        control: control.clone(),
        outer_wheels: Default::default(),
    });
    let (button, viewport) = cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        let api = control.0.instance().unwrap();
        let parts = api.context.parts();
        let button = parts.first("scroll-to-end").unwrap().focus().clone();
        let viewport = parts.first("viewport").unwrap().focus().clone();
        button.focus(window, cx);
        (button, viewport)
    });
    cx.update(|window, _| assert!(button.is_focused(window)));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    cx.update(|window, _| {
        assert!(
            viewport.is_focused(window),
            "button focused {} offset {:?}",
            button.is_focused(window),
            handle(&control).offset()
        )
    });
}
