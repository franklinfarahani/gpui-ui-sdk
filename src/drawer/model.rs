use super::*;
use crate::motion::snap_points::{
    ResolvedSnapPoint, SnapPointContext, find_snap_index, is_at_or_below, resolve_snap_points,
};
use crate::motion::{Spring, solve_spring};
use web_time::Instant;

#[derive(Clone, Copy)]
struct Motion {
    started: Instant,
    curve: Curve,
    target: f64,
}

#[derive(Clone, Copy)]
enum Curve {
    Spring(Spring),
    Reduced { from: f64, fade: bool },
}

#[derive(Default)]
pub(crate) struct Model {
    pub(super) asleep: Cell<bool>,
    pub(super) initial: Cell<bool>,
    pub(super) point: Cell<Option<SnapPoint>>,
    pub(super) open: Cell<bool>,
    pub(super) interactive: Cell<bool>,
    pub(super) dragging: Cell<bool>,
    pub(super) extent: Cell<f64>,
    pub(super) opacity: Cell<f32>,
    pub(super) wheel: Cell<u64>,
    pub(super) wheel_active: Cell<bool>,
    pub(super) scroll_coast: Cell<u64>,
    pub(super) size: Cell<f64>,
    pub(super) points: RefCell<Vec<ResolvedSnapPoint>>,
    pub(super) gesture: RefCell<Option<surface::Gesture>>,
    pub(super) handle: Cell<Option<Bounds<Pixels>>>,
    pub(super) keep: Cell<bool>,
    pub(super) suppress_click: Cell<bool>,
    pub(super) options: RefCell<Sheet>,
    controlled: Cell<bool>,
    chosen_closed: Cell<bool>,
    entering: Cell<bool>,
    motion: Cell<Option<Motion>>,
}

pub(super) struct Sheet {
    pub side: PhysicalSide,
    pub driver: DrawerDriver,
    pub expand: bool,
    pub physics: SheetPhysics,
    pub scroll: Option<gpui::ScrollHandle>,
    pub dismissible: bool,
    authored: Vec<SnapPoint>,
    default: SnapPoint,
    change: Option<SnapChanged>,
    modal: Modal,
    above: Option<SnapPoint>,
    outside: Option<bool>,
}
impl Default for Sheet {
    fn default() -> Self {
        Self::from(&DrawerOptions::<()>::default())
    }
}
impl<P, R> From<&DrawerOptions<P, R>> for Sheet {
    fn from(o: &DrawerOptions<P, R>) -> Self {
        use DrawerSide::*;
        let side = match o.side {
            Bottom => PhysicalSide::Bottom,
            Top => PhysicalSide::Top,
            Left => PhysicalSide::Left,
            Right => PhysicalSide::Right,
            Start | InlineStart => crate::platform::Side::Start.physical(o.rtl),
            End | InlineEnd => crate::platform::Side::End.physical(o.rtl),
        };
        Self {
            side,
            driver: o.driver,
            expand: o.expand_on_scroll,
            physics: o.physics,
            scroll: o.scroll_handle.clone(),
            dismissible: o.dismissible,
            authored: o.snap_points.clone(),
            default: o
                .default_snap_point
                .or_else(|| o.snap_points.first().copied())
                .unwrap_or(SnapPoint::Content),
            change: o.on_snap_point_change.clone(),
            modal: o.modal.into(),
            above: o.modal_above,
            outside: o.close_on_outside_press,
        }
    }
}

impl Model {
    pub(super) fn configure<P, R>(&self, o: &DrawerOptions<P, R>, window: &mut Window, cx: &App) {
        if o.open.is_some() || o.snap_point.is_some() || o.controller.is_some() {
            self.asleep.set(false);
        }
        let previous = self.options.replace(Sheet::from(o));
        let sheet = self.options.borrow();
        let reshaped = previous.side != sheet.side
            || previous.driver != sheet.driver
            || previous.expand != sheet.expand
            || previous.above != sheet.above
            || previous.authored != sheet.authored;
        if reshaped {
            self.reset_layout();
        }
        self.controlled.set(o.snap_point.is_some());
        let was = self.point.get();
        if let Some(point) = o.snap_point {
            self.point.set(point);
        } else if let Some(point) = was
            && !sheet.authored.contains(&point)
        {
            let fallback = if sheet.authored.contains(&sheet.default) {
                sheet.default
            } else {
                sheet.authored.first().copied().unwrap_or(sheet.default)
            };
            self.point.set(Some(fallback));
        }
        drop(sheet);
        if reshaped || self.point.get() != was {
            if self.open.get() {
                self.to_target(0., window, cx);
            }
            window.refresh();
        }
    }

    fn reset_layout(&self) {
        self.cancel_wheel();
        self.cancel_scroll_coast();
        self.points.borrow_mut().clear();
        self.gesture.take();
        self.motion.set(None);
        self.dragging.set(false);
        self.size.set(0.);
        self.handle.set(None);
    }

    pub(crate) fn initially_opening(&self) -> bool {
        self.initial.get()
    }
    pub(crate) fn detach(&self) {
        self.open.set(false);
        self.controlled.set(false);
        self.chosen_closed.set(false);
        self.keep.set(false);
        self.unmount();
        self.options.replace(Sheet::default());
        self.initial.set(true);
    }
    pub(crate) fn unmount(&self) {
        if !self.controlled.get() && !self.chosen_closed.get() {
            self.point.set(None);
        }
        self.interactive.set(false);
        self.extent.set(0.);
        self.reset_layout();
    }
    pub(crate) fn visibility(&self, open: bool, exiting: bool, window: &mut Window, cx: &App) {
        self.cancel_wheel();
        self.cancel_scroll_coast();
        self.open.set(open);
        self.opacity.set(1.);
        self.asleep.set(false);
        self.gesture.take();
        self.dragging.set(false);
        self.chosen_closed.set(false);
        if open {
            if !self.controlled.get() && self.point.get().is_none() {
                self.point.set(Some(self.options.borrow().default));
            }
            self.rest();
            self.entering.set(!self.initial.get());
            if self.size.get() > 0. {
                self.to_target(0., window, cx);
            }
        } else if exiting {
            self.animate(0., 0., window, cx);
        } else {
            self.unmount();
        }
    }
    pub(super) fn uses_scroll_snap(&self, coarse: bool) -> bool {
        let sheet = self.options.borrow();
        sheet.side == PhysicalSide::Bottom
            && match sheet.driver {
                DrawerDriver::Auto => coarse && sheet.above.is_none() && sheet.expand,
                DrawerDriver::Pointer => false,
                DrawerDriver::ScrollSnap => true,
            }
    }
    pub(crate) fn modal(&self) -> Modal {
        if self.interactive.get() {
            Modal::None
        } else {
            self.options.borrow().modal
        }
    }
    pub(crate) fn outside(&self) -> bool {
        self.options
            .borrow()
            .outside
            .unwrap_or_else(|| self.modal() != Modal::None)
    }
    pub(super) fn index(&self) -> Option<usize> {
        find_snap_index(&self.points.borrow(), &self.point.get()?.to_string())
    }
    fn rest(&self) {
        if !self.open.get() {
            return;
        }
        let sheet = self.options.borrow();
        let points = self.points.borrow();
        let interactive = match (self.point.get(), sheet.above) {
            (Some(point), Some(limit)) if !points.is_empty() => {
                is_at_or_below(&points, &point.to_string(), &limit.to_string())
            }
            (Some(point), Some(limit)) => sheet
                .authored
                .iter()
                .position(|p| *p == point)
                .zip(sheet.authored.iter().position(|p| *p == limit))
                .is_some_and(|(i, j)| i <= j),
            _ => false,
        };
        self.interactive.set(interactive);
    }
    pub(super) fn change(
        &self,
        point: SnapPoint,
        options: ChangeOptions<DrawerSnapPointChangeReason>,
        window: &mut Window,
        cx: &App,
    ) -> bool {
        if self.point.get() == Some(point) {
            return false;
        }
        self.asleep.set(false);
        let reason = options.reason.unwrap_or_default();
        let source = match reason {
            DrawerSnapPointChangeReason::Swipe => ChangeReason::Swipe,
            DrawerSnapPointChangeReason::HandleKey => ChangeReason::HandleKey,
            DrawerSnapPointChangeReason::HandlePress => ChangeReason::HandlePress,
            DrawerSnapPointChangeReason::Back => ChangeReason::Back,
            DrawerSnapPointChangeReason::ContentResize => ChangeReason::ContentResize,
            DrawerSnapPointChangeReason::Imperative => ChangeReason::Imperative,
        }
        .source(
            options.event.as_ref().map(InputEvent::source),
            Cause::default(),
        );
        let callback = self.options.borrow().change.clone();
        if let Some(callback) = callback
            && dispatch(
                &point,
                EventDetails {
                    reason,
                    event: options.event,
                    source,
                },
                |value, details| callback(*value, details),
            )
        {
            window.refresh();
            return false;
        }
        window.refresh();
        if self.controlled.get() {
            return false;
        }
        self.point.set(Some(point));
        if self.open.get() {
            self.to_target(0., window, cx);
        } else {
            self.chosen_closed.set(true);
        }
        true
    }
    pub(super) fn step(
        &self,
        index: usize,
        reason: DrawerSnapPointChangeReason,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &App,
    ) {
        let point = self.points.borrow().get(index).map(|p| p.value);
        if let Some(point) = point {
            self.change(
                point,
                ChangeOptions {
                    reason: Some(reason),
                    event,
                },
                window,
                cx,
            );
        }
    }
    pub(crate) fn back(&self, event: Option<InputEvent>, window: &mut Window, cx: &App) -> bool {
        if let Some(i) = self.index().and_then(|i| i.checked_sub(1)) {
            self.step(i, DrawerSnapPointChangeReason::Back, event, window, cx);
            return true;
        }
        false
    }
    pub(super) fn measure(&self, context: SnapPointContext, window: &mut Window, cx: &App) {
        let sheet = self.options.borrow();
        let authored = if sheet.authored.is_empty() {
            &[SnapPoint::Content][..]
        } else {
            &sheet.authored
        };
        let points = resolve_snap_points(authored, context);
        drop(sheet);
        if *self.points.borrow() == points && self.size.get() == context.content {
            return;
        }
        let previous = self.size.replace(context.content);
        let first = previous == 0.;
        let old = self
            .points
            .borrow()
            .get(self.index().unwrap_or(0))
            .map(|p| p.id.clone());
        self.points.replace(points);
        if self.open.get() && self.gesture.borrow().is_none() {
            let enter = self.entering.replace(false);
            // Coincident points share a measured extent. When a resize removes
            // the previous destination, report the surviving authored value.
            if !first
                && let Some(old) = old
                && !self.points.borrow().iter().any(|p| p.id == old)
                && let Some(index) = self.index()
            {
                self.step(
                    index,
                    DrawerSnapPointChangeReason::ContentResize,
                    None,
                    window,
                    cx,
                );
            }
            if first && !enter
                || self.target() == context.content
                    && context.content < previous
                    && self.extent.get() >= context.content
            {
                self.motion.set(None);
                self.extent.set(self.target());
                self.rest();
            } else if !self
                .motion
                .get()
                .is_some_and(|motion| motion.target == self.target())
            {
                self.to_target(0., window, cx);
            }
        }
        window.on_next_frame(|window, _| window.refresh());
    }
    pub(super) fn target(&self) -> f64 {
        self.points
            .borrow()
            .get(self.index().unwrap_or(0))
            .map_or(0., |point| point.extent)
    }
    pub(super) fn to_target(&self, velocity: f64, window: &mut Window, cx: &App) {
        self.cancel_wheel();
        self.animate(self.target(), velocity, window, cx);
    }
    pub(crate) fn nudge(&self, window: &mut Window, cx: &App) {
        if self.motion.get().is_none() && self.extent.get() > 0. && !self.dragging.get() {
            self.to_target(-1.0, window, cx);
        }
    }
    pub(super) fn in_motion(&self) -> bool {
        self.motion.get().is_some()
    }
    pub(super) fn interrupt(&self) {
        self.motion.set(None);
    }
    fn animate(&self, target: f64, velocity: f64, window: &mut Window, cx: &App) {
        if self.open.get() && self.extent.get() > 0. {
            self.opacity.set(1.);
        }
        let physics = self.options.borrow().physics;
        let delta = self.extent.get() - target;
        if self.size.get() == 0. || delta.abs() < 0.01 && velocity == 0. {
            self.motion.set(None);
            self.extent.set(target);
            self.rest();
            return;
        }
        let damping = if velocity.abs() >= physics.min_fling_velocity {
            physics.momentum_damping_ratio
        } else {
            physics.damping_ratio
        };
        self.motion.set(Some(Motion {
            target,
            started: cx.background_executor().now(),
            curve: if cx.reduce_motion() {
                let fade = target == 0. || self.extent.get() == 0.;
                if fade && target > 0. {
                    self.opacity.set(0.);
                }
                Curve::Reduced {
                    from: self.extent.get(),
                    fade,
                }
            } else {
                Curve::Spring(solve_spring(physics.response, damping, delta, velocity))
            },
        }));
        window.refresh();
    }
    pub(super) fn sample(&self, window: &mut Window, cx: &App) {
        let Some(motion) = self.motion.get() else {
            return;
        };
        let t = cx
            .background_executor()
            .now()
            .saturating_duration_since(motion.started)
            .as_secs_f64()
            * 1000.;
        let (extent, done) = match motion.curve {
            Curve::Spring(spring) => {
                let (delta, v) = spring.sample(t);
                (
                    motion.target + delta,
                    t >= 600. || (delta.abs() < 0.25 && v.abs() < 0.01),
                )
            }
            Curve::Reduced { from, fade } => {
                let duration = if fade { 150. } else { 200. };
                let amount = 1. - (1. - (t / duration).min(1.)).powi(3);
                if fade {
                    self.opacity
                        .set(if self.open.get() { amount } else { 1. - amount } as f32);
                }
                (
                    if fade {
                        from.max(motion.target)
                    } else {
                        from + (motion.target - from) * amount
                    },
                    t >= duration,
                )
            }
        };
        if done {
            self.opacity.set(if self.open.get() { 1. } else { 0. });
            self.extent.set(motion.target);
            self.motion.set(None);
            self.rest();
            window.on_next_frame(|window, _| window.refresh());
        } else {
            self.extent.set(extent);
            window.on_next_frame(|window, _| window.refresh());
        }
    }
    pub(super) fn progress(&self) -> f32 {
        self.points.borrow().last().map_or(0., |p| {
            crate::motion::progress_amount(self.extent.get(), p.extent) as f32
        })
    }
}
impl Model {
    pub(super) fn expansion(&self) -> f64 {
        let points = self.points.borrow();
        let Some((last, rest)) = points.split_last() else {
            return 0.;
        };
        crate::motion::expand_amount(
            self.extent.get(),
            &[rest.last().map_or(0., |p| p.extent), last.extent],
        )
    }
    pub(super) fn dim(&self) -> f32 {
        let sheet = self.options.borrow();
        let points = self.points.borrow();
        let threshold = sheet
            .above
            .and_then(|p| find_snap_index(&points, &p.to_string()));
        let extents: Vec<_> = points.iter().map(|p| p.extent).collect();
        crate::motion::dim_amount(self.extent.get(), &extents, threshold) as f32
    }
}
