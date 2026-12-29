use std::{cell::RefCell, rc::Rc};

use gpui::{App, Bounds, Pixels, Point, ScrollHandle, Window, point, px};

type Inset = dyn Fn(&ScrollTarget) -> ScrollInset;

/// Edge scrolling for a reorder or transfer preview. The drag controller
/// owns placement updates and the hit path excludes the dragged item.
#[derive(Clone)]
pub struct DragScrollOptions {
    /// Recompute the occluded edges of each target before scrolling.
    pub inset: Option<Rc<Inset>>,
    /// Maximum width of an edge band.
    pub edge: Pixels,
    /// Maximum displacement per animation frame.
    pub speed: Pixels,
}

impl std::fmt::Debug for DragScrollOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragScrollOptions")
            .field("edge", &self.edge)
            .field("speed", &self.speed)
            .finish_non_exhaustive()
    }
}

impl Default for DragScrollOptions {
    fn default() -> Self {
        Self {
            inset: None,
            edge: px(48.),
            speed: px(18.),
        }
    }
}

/// Occluded edges of a scrollport, such as those covered by a sticky header.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollInset {
    /// Occlusion along the top edge.
    pub top: Pixels,
    /// Occlusion along the right edge.
    pub right: Pixels,
    /// Occlusion along the bottom edge.
    pub bottom: Pixels,
    /// Occlusion along the left edge.
    pub left: Pixels,
}

/// One scrollport in the active hit path, innermost first.
#[derive(Clone, Debug)]
pub struct ScrollTarget {
    /// A stable identifier for reporting cumulative displacement.
    pub id: usize,
    /// The handle attached to the scrolling GPUI element.
    pub handle: ScrollHandle,
    /// Occluded portions of the scrollport.
    pub inset: ScrollInset,
}

/// Distance scrolled since the first attempt on a given scrollport.
#[derive(Clone, Copy, Debug)]
pub struct Scrolled {
    /// The identifier supplied with the scrollport.
    pub id: usize,
    /// Cumulative displacement, positive toward the end of each axis.
    pub displacement: Point<Pixels>,
}

/// Controls the ramp for edge scrolling.
#[derive(Clone)]
pub struct AutoScrollOptions {
    /// Skip the dragged scrollport, identified by its native id.
    pub ignore: Option<Rc<dyn Fn() -> Option<usize>>>,
    /// Recompute the occluded edges of each target before scrolling.
    pub inset: Option<Rc<Inset>>,
    /// Receives cumulative offsets after each moving frame.
    #[doc(alias = "onScroll")]
    pub on_scroll: Option<Rc<ScrollCallback>>,
    /// Maximum width of an edge band.
    pub edge: Pixels,
    /// Maximum displacement per animation frame.
    pub speed: Pixels,
}

impl std::fmt::Debug for AutoScrollOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutoScrollOptions")
            .field("edge", &self.edge)
            .field("speed", &self.speed)
            .finish_non_exhaustive()
    }
}

impl Default for AutoScrollOptions {
    fn default() -> Self {
        Self::for_drag(DragScrollOptions::default())
    }
}

impl AutoScrollOptions {
    fn for_drag(options: DragScrollOptions) -> Self {
        Self {
            ignore: None,
            inset: options.inset,
            on_scroll: None,
            edge: options.edge,
            speed: options.speed,
        }
    }
}

type HitPath = dyn Fn(Point<Pixels>, &Window, &App) -> Option<Vec<ScrollTarget>>;
type ScrollCallback = dyn Fn(&[Scrolled], &mut Window, &mut App);
type FrameCallback = dyn Fn(&ScrollFrame, &mut Window, &mut App);

struct ScrollFrame {
    reports: Vec<Scrolled>,
    delta: FrameDelta,
}

// At most one scrollport moves per axis. A list may scroll its own
// contents while its outer board scrolls on the other axis.
#[derive(Default)]
pub(crate) struct FrameDelta {
    pub(super) offset: Point<Pixels>,
    pub(super) horizontal: Option<Bounds<Pixels>>,
    pub(super) vertical: Option<Bounds<Pixels>>,
}

#[derive(Debug)]
struct ScrollState {
    point: Point<Pixels>,
    targets: Vec<ScrollTarget>,
    starts: Vec<(ScrollTarget, Point<Pixels>)>,
    epoch: usize,
    scheduled: bool,
}

/// A frame-driven edge scroller.
#[derive(Clone)]
pub struct AutoScroll {
    options: AutoScrollOptions,
    state: Rc<RefCell<ScrollState>>,
    callback: Rc<FrameCallback>,
    hit_path: Option<Rc<HitPath>>,
}

impl std::fmt::Debug for AutoScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutoScroll")
            .field("options", &self.options)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// Creates an edge scroller that reports cumulative offsets after each moving frame.
#[must_use]
#[doc(alias = "createAutoScroll")]
pub fn create_auto_scroll(mut options: AutoScrollOptions) -> AutoScroll {
    let report = options.on_scroll.take();
    AutoScroll::new(options, move |frame, window, cx| {
        if let Some(report) = &report {
            report(&frame.reports, window, cx);
        }
    })
}

impl AutoScroll {
    fn new(
        options: AutoScrollOptions,
        callback: impl Fn(&ScrollFrame, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            options,
            state: Rc::new(RefCell::new(ScrollState {
                point: Point::default(),
                targets: Vec::new(),
                starts: Vec::new(),
                epoch: 0,
                scheduled: false,
            })),
            callback: Rc::new(callback),
            hit_path: None,
        }
    }

    pub(super) fn for_drag(
        options: DragScrollOptions,
        track: impl Fn(&FrameDelta) + 'static,
    ) -> Self {
        Self::new(AutoScrollOptions::for_drag(options), move |frame, _, _| {
            track(&frame.delta)
        })
    }

    /// Resolves scrollports on each frame using the current window geometry.
    /// Return `None` when the pointer is past the previous target's edge and
    /// an empty path when it is over a different, non-scrolling target.
    #[must_use]
    pub fn with_hit_path(
        mut self,
        resolve: impl Fn(Point<Pixels>, &Window, &App) -> Option<Vec<ScrollTarget>> + 'static,
    ) -> Self {
        self.hit_path = Some(Rc::new(resolve));
        self
    }

    /// Supplies the latest pointer and scrollports under it, excluding the
    /// dragged item. Use `None` past the edge to retain the previous hit path.
    pub fn update(
        &self,
        point: Point<Pixels>,
        targets: Option<Vec<ScrollTarget>>,
        window: &Window,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.point = point;
            if let Some(targets) = targets {
                state.targets = targets;
            }
        }
        self.schedule(window);
    }

    /// Stops animation and clears the offsets from this drag.
    pub fn stop(&self) {
        let mut state = self.state.borrow_mut();
        state.epoch = state.epoch.wrapping_add(1);
        state.scheduled = false;
        state.targets.clear();
        state.starts.clear();
    }

    fn schedule(&self, window: &Window) {
        let epoch = {
            let mut state = self.state.borrow_mut();
            if state.scheduled {
                return;
            }
            state.scheduled = true;
            state.epoch
        };
        let weak = Rc::downgrade(&self.state);
        let callback = Rc::downgrade(&self.callback);
        let options = self.options.clone();
        let hit_path = self.hit_path.as_ref().map(Rc::downgrade);
        window.on_next_frame(move |window, cx| {
            let (Some(state), Some(callback)) = (weak.upgrade(), callback.upgrade()) else {
                return;
            };
            let this = Self {
                options,
                state,
                callback,
                hit_path: hit_path.and_then(|path| path.upgrade()),
            };
            let pointer = {
                let state = this.state.borrow();
                if state.epoch != epoch {
                    return;
                }
                state.point
            };
            let targets = this
                .hit_path
                .as_ref()
                .and_then(|path| path(pointer, window, cx));
            let scrolled = {
                let mut state = this.state.borrow_mut();
                if state.epoch != epoch {
                    return;
                }
                if let Some(targets) = targets {
                    state.targets = targets;
                }
                state.scheduled = false;
                tick(&mut state, &this.options)
            };
            if let Some(scrolled) = scrolled {
                window.refresh();
                (this.callback)(&scrolled, window, cx);
                if this.state.borrow().epoch == epoch {
                    this.schedule(window);
                }
            }
        });
    }
}

fn velocity(at: Pixels, start: Pixels, end: Pixels, options: &AutoScrollOptions) -> Pixels {
    let band = options.edge.min((end - start) / 3.);
    if band <= px(0.) || options.speed <= px(0.) {
        return px(0.);
    }
    let depth = if at < start + band {
        -((start + band - at) / band).min(1.)
    } else if at > end - band {
        ((at - (end - band)) / band).min(1.)
    } else {
        0.
    };
    options.speed * depth
}

fn offset(before: Pixels, delta: Pixels, max: Pixels) -> Pixels {
    if delta == Pixels::ZERO {
        before
    } else {
        (before - delta).clamp(-max, Pixels::ZERO)
    }
}

fn tick(state: &mut ScrollState, options: &AutoScrollOptions) -> Option<ScrollFrame> {
    let mut movement = FrameDelta::default();
    let pointer = state.point;
    let ignore = options.ignore.as_ref().and_then(|read| read());
    for target in &state.targets {
        if Some(target.id) == ignore {
            continue;
        }
        let inset = options
            .inset
            .as_ref()
            .map_or(target.inset, |read| read(target));
        let rect = target.handle.bounds();
        let (left, right, top, bottom) = (rect.left(), rect.right(), rect.top(), rect.bottom());
        let max = target.handle.max_offset();
        let mut delta = Point::default();
        if movement.horizontal.is_none()
            && max.x > px(0.)
            && pointer.y >= top
            && pointer.y <= bottom
        {
            delta.x = velocity(pointer.x, left + inset.left, right - inset.right, options);
        }
        if movement.vertical.is_none() && max.y > px(0.) && pointer.x >= left && pointer.x <= right
        {
            delta.y = velocity(pointer.y, top + inset.top, bottom - inset.bottom, options);
        }
        if delta == Point::default() {
            continue;
        }
        let before = target.handle.offset();
        let after = point(
            offset(before.x, delta.x, max.x),
            offset(before.y, delta.y, max.y),
        );
        if !state.starts.iter().any(|(entry, _)| entry.id == target.id) {
            state.starts.push((target.clone(), before));
        }
        if before != after {
            movement.offset += before - after;
            target.handle.set_offset(after);
            if before.x != after.x {
                movement.horizontal = Some(rect);
            }
            if before.y != after.y {
                movement.vertical = Some(rect);
            }
        }
        if movement.horizontal.is_some() && movement.vertical.is_some() {
            break;
        }
    }
    (movement.horizontal.is_some() || movement.vertical.is_some()).then(|| ScrollFrame {
        delta: movement,
        reports: state
            .starts
            .iter()
            .map(|(target, start)| Scrolled {
                id: target.id,
                displacement: *start - target.handle.offset(),
            })
            .collect(),
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
mod tests {
    use super::*;

    #[test]
    fn velocity_ramps_and_caps_at_the_edges() {
        let options = AutoScrollOptions::default();
        let at = |x| velocity(px(x), px(0.), px(150.), &options);
        assert_eq!(at(-20.), px(-18.));
        assert_eq!(at(24.), px(-9.));
        assert_eq!(at(75.), px(0.));
        assert_eq!(at(126.), px(9.));
        assert_eq!(at(160.), px(18.));
    }

    #[gpui::test]
    fn nested_scrollports_use_live_occlusion_then_scroll_the_outer_port(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{Context, InteractiveElement, Render, Styled, div, prelude::*};
        use std::cell::Cell;

        struct NestedScrollports {
            outer: ScrollHandle,
            inner: ScrollHandle,
        }

        impl Render for NestedScrollports {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("outer")
                    .size(px(180.))
                    .overflow_y_scroll()
                    .track_scroll(&self.outer)
                    .child(
                        div()
                            .id("inner")
                            .size(px(100.))
                            .overflow_y_scroll()
                            .track_scroll(&self.inner)
                            .child(div().h(px(300.))),
                    )
                    .child(div().h(px(360.)))
            }
        }

        let outer = ScrollHandle::new();
        let inner = ScrollHandle::new();
        let (_, cx) = cx.add_window_view(|_, _| NestedScrollports {
            outer: outer.clone(),
            inner: inner.clone(),
        });
        crate::testing::settle(cx);
        assert!(inner.max_offset().y >= px(15.));
        assert!(outer.max_offset().y >= px(60.));
        outer.set_offset(point(px(0.), px(-60.)));
        inner.set_offset(point(px(0.), px(-15.)));
        let ports = [
            ScrollTarget {
                id: 1,
                handle: inner.clone(),
                inset: ScrollInset::default(),
            },
            ScrollTarget {
                id: 2,
                handle: outer.clone(),
                inset: ScrollInset::default(),
            },
        ];
        let occluded = Rc::new(Cell::new(false));
        let reports = Rc::new(RefCell::new(Vec::new()));
        let scroller = create_auto_scroll(AutoScrollOptions {
            inset: Some(Rc::new({
                let occluded = occluded.clone();
                move |port| ScrollInset {
                    top: if occluded.get() {
                        if port.id == 1 { px(40.) } else { px(55.) }
                    } else {
                        px(0.)
                    },
                    ..Default::default()
                }
            })),
            on_scroll: Some(Rc::new({
                let reports = reports.clone();
                move |entries, _, _| {
                    reports.borrow_mut().push(
                        entries
                            .iter()
                            .map(|entry| (entry.id, entry.displacement.y))
                            .collect::<Vec<_>>(),
                    );
                }
            })),
            ..Default::default()
        })
        .with_hit_path({
            let ports = ports.clone();
            move |_, _, _| Some(ports.to_vec())
        });
        cx.update(|window, cx| {
            let pointer = point(
                inner.bounds().left() + px(50.),
                inner.bounds().top() + px(50.),
            );
            scroller.update(pointer, Some(ports.to_vec()), window);
            window.simulate_next_frame(cx);
            assert!(reports.borrow().is_empty());
            assert_eq!(outer.offset().y, px(-60.));

            occluded.set(true);
            scroller.update(pointer, None, window);
            window.simulate_next_frame(cx);
            assert_eq!(inner.offset().y, px(-6.));
            assert_eq!(outer.offset().y, px(-60.));
            window.simulate_next_frame(cx);
            assert_eq!(inner.offset().y, px(0.));
            assert_eq!(outer.offset().y, px(-60.));
            window.simulate_next_frame(cx);
            assert_eq!(outer.offset().y, px(-42.));
            assert_eq!(
                reports.borrow().last().unwrap(),
                &[(1, px(-15.)), (2, px(-18.))]
            );

            let offset = outer.offset();
            scroller.stop();
            window.simulate_next_frame(cx);
            assert_eq!(outer.offset(), offset);
            assert_eq!(reports.borrow().len(), 3);
        });
    }

    #[gpui::test]
    fn native_scrollport_retains_the_edge_and_reports_total_displacement(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{Context, InteractiveElement, Render, Styled, div, prelude::*};

        struct Scrollport(ScrollHandle);
        impl Render for Scrollport {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().pt(px(100.)).child(
                    div()
                        .id("scrollport")
                        .size(px(200.))
                        .overflow_y_scroll()
                        .track_scroll(&self.0)
                        .child(div().h(px(700.))),
                )
            }
        }

        let handle = ScrollHandle::new();
        let (_, cx) = cx.add_window_view(|_, _| Scrollport(handle.clone()));
        cx.run_until_parked();
        assert_eq!(handle.bounds().top(), px(100.));
        assert_eq!(handle.max_offset().y, px(500.));
        let target = ScrollTarget {
            id: 1,
            handle: handle.clone(),
            inset: ScrollInset::default(),
        };
        handle.set_offset(point(px(0.), px(-300.)));
        let reports = Rc::new(RefCell::new(Vec::new()));
        let log = reports.clone();
        let current_path = Rc::new(RefCell::new(None));
        let hit_path = current_path.clone();
        let scroller = create_auto_scroll(AutoScrollOptions {
            on_scroll: Some(Rc::new(move |scrolled, _, _| {
                assert_eq!(scrolled[0].id, 1);
                log.borrow_mut().push(scrolled[0].displacement);
            })),
            ..Default::default()
        })
        .with_hit_path(move |_, _, _| hit_path.borrow().clone());

        let frame = |window: &mut Window, app: &mut App| {
            window.simulate_next_frame(app);
        };
        cx.update(|window, app| {
            scroller.update(point(px(100.), px(-20.)), None, window);
            frame(window, app);
            assert_eq!(handle.offset().y, px(-300.));
            assert!(reports.borrow().is_empty());

            scroller.update(
                point(px(100.), px(200.)),
                Some(vec![target.clone()]),
                window,
            );
            frame(window, app);
            assert!(reports.borrow().is_empty());
            scroller.update(point(px(100.), px(-20.)), None, window);
            frame(window, app);
            assert_eq!(handle.offset().y, px(-282.));
            frame(window, app);
            assert_eq!(handle.offset().y, px(-264.));
            assert_eq!(
                *reports.borrow(),
                [point(px(0.), px(-18.)), point(px(0.), px(-36.))]
            );

            scroller.update(point(px(260.), px(20.)), None, window);
            frame(window, app);
            assert_eq!(handle.offset().y, px(-264.));
            *current_path.borrow_mut() = Some(vec![]);
            scroller.update(point(px(100.), px(60.)), None, window);
            frame(window, app);
            assert_eq!(handle.offset().y, px(-264.));

            *current_path.borrow_mut() = None;
            scroller.update(
                point(px(100.), px(180.)),
                Some(vec![target.clone()]),
                window,
            );
            frame(window, app);
            assert_eq!(handle.offset().y, px(-264.));
            let inset = ScrollInset {
                top: px(40.),
                ..ScrollInset::default()
            };
            scroller.update(
                point(px(100.), px(180.)),
                Some(vec![ScrollTarget { inset, ..target }]),
                window,
            );
            frame(window, app);
            assert!(handle.offset().y > px(-264.));
            let last = handle.offset();
            scroller.stop();
            frame(window, app);
            assert_eq!(handle.offset(), last);
        });
    }
}
