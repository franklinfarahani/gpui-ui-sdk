use super::{
    Spring, choose_snap_target, rubber_band_inverse, rubber_band_slope,
    rubber_band_with_coefficient, solve_spring,
};

/// Parameters for sheet movement. Times are milliseconds and extents are pixels.
#[derive(Clone, Copy, Debug)]
pub struct SheetPhysics {
    /// Spring period in seconds.
    pub response: f64,
    /// Damping for moves without release momentum.
    #[doc(alias = "dampingRatio")]
    pub damping_ratio: f64,
    /// Damping for a fling.
    #[doc(alias = "momentumDampingRatio")]
    pub momentum_damping_ratio: f64,
    /// Per-millisecond decay of projected velocity.
    #[doc(alias = "projectionRate")]
    pub projection_rate: f64,
    /// Minimum fling speed in pixels per millisecond.
    #[doc(alias = "minFlingVelocity")]
    pub min_fling_velocity: f64,
    /// Whether a fling can pass intermediate snap points.
    #[doc(alias = "skipSnapPoints")]
    pub skip_snap_points: bool,
    /// Strength of the sheet’s elastic overshoot.
    #[doc(alias = "rubberBand")]
    pub rubber_band: f64,
    /// Maximum elastic travel, or the container dimension.
    #[doc(alias = "rubberBandDimension")]
    pub rubber_band_dimension: Option<f64>,
    /// Movement required to start a touch or pen drag.
    #[doc(alias = "touchSlop")]
    pub touch_slop: f64,
    /// Movement required to start a mouse drag.
    #[doc(alias = "mouseSlop")]
    pub mouse_slop: f64,
    /// Opacity of the theme color dimming layer.
    pub dim: f64,
    /// Release velocity sampling horizon in milliseconds.
    #[doc(alias = "velocityHorizon")]
    pub velocity_horizon: f64,
}

/// Sheet motion presets.
#[derive(Clone, Copy, Debug)]
pub struct SheetPhysicsPresets {
    /// Physics measured from iOS system sheets.
    pub ios: SheetPhysics,
}

/// Motion presets shared by sheets and their drivers.
#[doc(alias = "sheetPhysics")]
pub const SHEET_PHYSICS: SheetPhysicsPresets = SheetPhysicsPresets {
    ios: SheetPhysics {
        response: 0.34,
        damping_ratio: 1.0,
        momentum_damping_ratio: 0.88,
        projection_rate: 0.99,
        min_fling_velocity: 0.5,
        skip_snap_points: true,
        rubber_band: 1.9,
        rubber_band_dimension: Some(24.0),
        touch_slop: 8.0,
        mouse_slop: 4.0,
        dim: 0.2,
        velocity_horizon: 70.0,
    },
};

impl Default for SheetPhysics {
    fn default() -> Self {
        SHEET_PHYSICS.ios
    }
}

/// Why the sheet moved to a new snap point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SheetSnapReason {
    /// A pointer release or scroll rest.
    Swipe,
    /// A change in content geometry.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
    ContentResize,
    /// A programmatic move.
    Imperative,
}

/// Scroll boundaries under the finger. Absent when it started outside scrollable content.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SheetScroll {
    /// Whether the content is at the edge where the sheet can shrink.
    pub(crate) at_start: bool,
    /// Whether the content has reached the opposite edge.
    pub(crate) at_end: bool,
}

/// Commands for the owning driver to apply after each sheet event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SheetEffect {
    /// Stops the active animation and places the sheet at this extent.
    Move {
        /// Extent in pixels.
        extent: f64,
    },
    /// Animates the sheet with the supplied spring parameters.
    Settle {
        /// Starting extent in pixels.
        from: f64,
        /// Target extent in pixels.
        to: f64,
        /// Velocity in pixels per millisecond.
        velocity: f64,
        /// Spring period in seconds.
        response: f64,
        /// Spring damping ratio.
        damping_ratio: f64,
    },
    /// Scrolls content while the sheet owns the gesture.
    Scroll {
        /// Travel in pixels, positive away from the scroll start.
        delta: f64,
    },
    /// Carries pointer momentum into content scrolling.
    FlingScroll {
        /// Velocity in pixels per millisecond.
        velocity: f64,
    },
    /// Reports a change of snap destination.
    Snap {
        /// Destination index in ascending snap order.
        index: usize,
        /// Input that requested the change.
        reason: SheetSnapReason,
    },
    /// Reports that the sheet will close.
    Dismiss {
        /// Input that requested the change.
        reason: SheetSnapReason,
    },
    /// Reports a swipe that would have closed a dismissible sheet.
    AttemptDismiss,
}

#[derive(Debug, Clone, Copy)]
struct Origin {
    x: f64,
    y: f64,
    slop: f64,
}

impl Origin {
    fn distance(self, x: f64, y: f64) -> f64 {
        (x - self.x).abs().max((y - self.y).abs())
    }
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    anchor_y: f64,
    anchor_extent: f64,
    last_y: f64,
    scrolling_content: bool,
    resume: Option<(usize, Origin)>,
}

impl Drag {
    fn new(y: f64, extent: f64) -> Self {
        Self {
            anchor_y: y,
            anchor_extent: extent,
            last_y: y,
            scrolling_content: false,
            resume: None,
        }
    }

    fn finger_extent(self, y: f64) -> f64 {
        self.anchor_extent + (self.anchor_y - y)
    }
}

#[derive(Debug, Clone, Copy)]
enum Phase {
    Idle,
    Pending(Origin),
    Dragging(Drag),
    Scrolling {
        last_y: f64,
    },
    Settling {
        target: Option<usize>,
        to: f64,
        spring: Spring,
        start_time: f64,
    },
}

/// Driver-independent sheet state. The driver supplies input coordinates and
/// timestamps, and applies movement, scroll, and settlement effects.
#[derive(Debug)]
pub(crate) struct SheetMachine {
    // Zero is the dismissed extent. Public snap indices exclude it.
    candidates: Vec<f64>,
    dimension: f64,
    dismissible: bool,
    expand_on_scroll: bool,
    physics: SheetPhysics,
    extent: f64,
    resting: Option<usize>,
    phase: Phase,
}

impl SheetMachine {
    /// Creates a sheet with strictly ascending, positive snap extents.
    /// A missing resting index initializes the sheet closed.
    #[must_use]
    pub(crate) fn new(
        snap_extents: &[f64],
        resting: Option<usize>,
        dimension: f64,
        dismissible: bool,
        expand_on_scroll: bool,
        physics: SheetPhysics,
    ) -> Option<Self> {
        if snap_extents.is_empty()
            || snap_extents.iter().any(|x| !x.is_finite() || *x <= 0.0)
            || snap_extents.windows(2).any(|pair| pair[0] >= pair[1])
            || resting.is_some_and(|index| index >= snap_extents.len())
        {
            return None;
        }
        let mut candidates = Vec::with_capacity(snap_extents.len() + 1);
        candidates.push(0.0);
        candidates.extend_from_slice(snap_extents);
        Some(Self {
            candidates,
            dimension,
            dismissible,
            expand_on_scroll,
            physics,
            extent: resting.map_or(0.0, |index| snap_extents[index]),
            resting,
            phase: Phase::Idle,
        })
    }

    // Keep the current extent and drag anchor when the driver remeasures.
    // The next input should use the newly resolved detents.
    pub(crate) fn update_gesture_layout(
        &mut self,
        snap_extents: impl Iterator<Item = f64> + Clone,
        resting: Option<usize>,
        dimension: f64,
        dismissible: bool,
        physics: SheetPhysics,
    ) {
        if !self.candidates[1..]
            .iter()
            .copied()
            .eq(snap_extents.clone())
        {
            self.candidates.truncate(1);
            self.candidates.extend(snap_extents);
        }
        self.resting = resting;
        self.dimension = dimension;
        self.dismissible = dismissible;
        self.physics = physics;
        if let Phase::Dragging(drag) = &mut self.phase {
            drag.resume = drag
                .resume
                .and_then(|(_, origin)| resting.map(|index| (index, origin)));
        }
    }

    /// Samples the extent and its velocity, positive toward larger extents.
    #[must_use]
    pub(crate) fn motion(&self, time: f64) -> (f64, f64) {
        match self.phase {
            Phase::Settling {
                to,
                spring,
                start_time,
                ..
            } => {
                let (offset, velocity) = spring.sample((time - start_time).max(0.0));
                (to + offset, velocity)
            }
            _ => (self.extent, 0.0),
        }
    }

    // A native driver can be rebound between frames. Resume at the sampled
    // extent so catching an in-flight sheet does not jump to its destination.
    pub(crate) fn catch_motion(&mut self, extent: f64, x: f64, y: f64, mouse: bool) {
        let slop = if mouse {
            self.physics.mouse_slop
        } else {
            self.physics.touch_slop
        };
        let mut drag = Drag::new(y, self.unconstrained_extent(extent));
        drag.resume = self.resting.map(|i| (i, Origin { x, y, slop }));
        self.extent = extent;
        self.phase = Phase::Dragging(drag);
    }

    /// Starts tracking a pointer. Its main-axis coordinate grows toward the attached edge.
    pub(crate) fn down(&mut self, time: f64, x: f64, y: f64, mouse: bool) -> Vec<SheetEffect> {
        let slop = if mouse {
            self.physics.mouse_slop
        } else {
            self.physics.touch_slop
        };
        let origin = Origin { x, y, slop };
        match self.phase {
            Phase::Idle if self.resting.is_some() => self.phase = Phase::Pending(origin),
            Phase::Settling { target, .. } => {
                let (extent, _) = self.motion(time);
                let mut drag = Drag::new(y, self.unconstrained_extent(extent));
                drag.resume = target.map(|index| (index, origin));
                self.phase = Phase::Dragging(drag);
                return self.show(extent);
            }
            _ => {}
        }
        Vec::new()
    }

    /// Updates a tracked drag. Provide scroll boundaries when over scrollable content.
    pub(crate) fn drag_to(
        &mut self,
        x: f64,
        y: f64,
        scroll: Option<SheetScroll>,
    ) -> Vec<SheetEffect> {
        match self.phase {
            Phase::Pending(origin) => {
                let dy = y - origin.y;
                if origin.distance(x, y) < origin.slop {
                    return Vec::new();
                }
                if (x - origin.x).abs() > dy.abs() {
                    self.phase = Phase::Idle;
                    return Vec::new();
                }
                if scroll.is_some_and(|scroll| {
                    if dy < 0.0 {
                        !self.expand_on_scroll || self.extent >= self.largest() - 0.5
                    } else {
                        !scroll.at_start
                    }
                }) {
                    self.phase = Phase::Scrolling { last_y: y };
                    return Vec::new();
                }
                let mut drag = Drag::new(origin.y + dy.signum() * origin.slop, self.extent);
                drag.last_y = y;
                self.phase = Phase::Dragging(drag);
                self.show(self.constrained_extent(drag.finger_extent(y)))
            }
            Phase::Scrolling { last_y } => {
                self.phase = if y > last_y && scroll.is_some_and(|scroll| scroll.at_start) {
                    Phase::Dragging(Drag::new(y, self.extent))
                } else {
                    Phase::Scrolling { last_y: y }
                };
                Vec::new()
            }
            Phase::Dragging(mut drag) => {
                if drag
                    .resume
                    .is_some_and(|(_, origin)| origin.distance(x, y) >= origin.slop)
                {
                    drag.resume = None;
                }
                let largest = self.largest();
                let delta = drag.last_y - y;
                let finger_extent = if drag.scrolling_content {
                    self.extent + delta
                } else {
                    drag.finger_extent(y)
                };
                if let Some(scroll) = scroll {
                    let can_scroll = if delta > 0.0 {
                        !scroll.at_end
                    } else {
                        !scroll.at_start
                    };
                    if drag.scrolling_content && can_scroll {
                        drag.last_y = y;
                        self.phase = Phase::Dragging(drag);
                        return vec![SheetEffect::Scroll { delta }];
                    }
                    if delta > 0.0
                        && finger_extent > largest
                        && self.extent <= largest
                        && !scroll.at_end
                    {
                        let mut effects = if self.extent == largest {
                            Vec::new()
                        } else {
                            self.show(largest)
                        };
                        drag.anchor_y = y;
                        drag.anchor_extent = largest;
                        drag.last_y = y;
                        drag.scrolling_content = true;
                        self.phase = Phase::Dragging(drag);
                        effects.push(SheetEffect::Scroll {
                            delta: finger_extent - largest,
                        });
                        return effects;
                    }
                }
                if drag.scrolling_content {
                    drag.anchor_y = drag.last_y;
                    drag.anchor_extent = self.extent;
                    drag.scrolling_content = false;
                }
                drag.last_y = y;
                self.phase = Phase::Dragging(drag);
                self.show(self.constrained_extent(finger_extent))
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn scrolling_content(&self) -> bool {
        matches!(self.phase, Phase::Scrolling { .. })
    }

    /// Releases a pointer with its measured velocity along the sheet axis.
    pub(crate) fn up(&mut self, time: f64, finger_velocity: f64) -> Vec<SheetEffect> {
        let drag = match self.phase {
            Phase::Pending(_) | Phase::Scrolling { .. } => {
                self.phase = Phase::Idle;
                return Vec::new();
            }
            Phase::Dragging(drag) => drag,
            _ => return Vec::new(),
        };
        if let Some((index, _)) = drag.resume {
            self.resting = Some(index);
            return self.settle(
                Some(index),
                (self.extent, 0.0),
                time,
                SheetSnapReason::Imperative,
            );
        }
        if drag.scrolling_content {
            let index = self.candidates.len() - 2;
            let mut effects = vec![SheetEffect::FlingScroll {
                velocity: -finger_velocity,
            }];
            if self.resting != Some(index) {
                effects.push(SheetEffect::Snap {
                    index,
                    reason: SheetSnapReason::Swipe,
                });
            }
            self.resting = Some(index);
            self.phase = Phase::Idle;
            return effects;
        }
        let overshoot = self.band_offset(self.extent);
        let (dimension, coefficient) = self.band();
        let velocity = -finger_velocity
            * rubber_band_slope(
                rubber_band_inverse(overshoot, dimension, coefficient),
                dimension,
                coefficient,
            );
        let candidate = self.target(self.extent, velocity);
        let target = if self.dismissible {
            candidate.checked_sub(1)
        } else {
            Some(candidate.saturating_sub(1))
        };
        let refused = !self.dismissible
            && self.target(drag.finger_extent(drag.last_y), -finger_velocity) == 0;
        let mut effects = self.settle(
            if refused { Some(0) } else { target },
            (self.extent, velocity),
            time,
            SheetSnapReason::Swipe,
        );
        if refused {
            effects.push(SheetEffect::AttemptDismiss);
        }
        effects
    }

    /// Cancels a gesture, returning to the last resting or interrupted snap.
    pub(crate) fn cancel(&mut self, time: f64) -> Vec<SheetEffect> {
        match self.phase {
            Phase::Dragging(drag) => {
                let target = drag.resume.map(|(index, _)| index).or(self.resting);
                self.settle(
                    target,
                    (self.extent, 0.0),
                    time,
                    SheetSnapReason::Imperative,
                )
                .into_iter()
                .filter(|effect| !matches!(effect, SheetEffect::Dismiss { .. }))
                .collect()
            }
            Phase::Pending(_) | Phase::Scrolling { .. } => {
                self.phase = Phase::Idle;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn show(&mut self, extent: f64) -> Vec<SheetEffect> {
        self.extent = extent;
        vec![SheetEffect::Move { extent }]
    }

    fn settle(
        &mut self,
        target: Option<usize>,
        (from, velocity): (f64, f64),
        time: f64,
        reason: SheetSnapReason,
    ) -> Vec<SheetEffect> {
        let to = target.map_or(0.0, |index| self.candidates[index + 1]);
        let physics = self.physics;
        let damping_ratio = if velocity.abs() >= physics.min_fling_velocity {
            physics.momentum_damping_ratio
        } else {
            physics.damping_ratio
        };
        let spring = solve_spring(physics.response, damping_ratio, from - to, velocity);
        self.extent = from;
        self.phase = Phase::Settling {
            target,
            to,
            spring,
            start_time: time,
        };
        let mut effects = vec![SheetEffect::Settle {
            from,
            to,
            velocity,
            response: physics.response,
            damping_ratio,
        }];
        match target {
            Some(index) if target != self.resting => {
                effects.push(SheetEffect::Snap { index, reason })
            }
            None => effects.push(SheetEffect::Dismiss { reason }),
            _ => {}
        }
        effects
    }

    fn target(&self, extent: f64, velocity: f64) -> usize {
        choose_snap_target(
            extent,
            velocity,
            &self.candidates,
            self.physics.projection_rate,
            self.physics.min_fling_velocity,
            self.physics.skip_snap_points,
        )
        .expect("sheet snap candidates are nonempty")
    }

    fn largest(&self) -> f64 {
        self.candidates[self.candidates.len() - 1]
    }

    fn band(&self) -> (f64, f64) {
        (
            self.physics.rubber_band_dimension.unwrap_or(self.dimension),
            self.physics.rubber_band,
        )
    }

    fn band_offset(&self, extent: f64) -> f64 {
        let largest = self.largest();
        let smallest = self.candidates[1];
        if !self.dismissible && extent < smallest {
            smallest - extent
        } else {
            (extent - largest).max(0.0)
        }
    }

    fn constrained_extent(&self, extent: f64) -> f64 {
        let (dimension, coefficient) = self.band();
        let largest = self.largest();
        let smallest = self.candidates[1];
        if extent > largest {
            largest + rubber_band_with_coefficient(extent - largest, dimension, coefficient)
        } else if !self.dismissible && extent < smallest {
            smallest - rubber_band_with_coefficient(smallest - extent, dimension, coefficient)
        } else {
            extent.max(0.0)
        }
    }

    fn unconstrained_extent(&self, extent: f64) -> f64 {
        let (dimension, coefficient) = self.band();
        let largest = self.largest();
        let smallest = self.candidates[1];
        if extent > largest {
            largest + rubber_band_inverse(extent - largest, dimension, coefficient)
        } else if !self.dismissible && extent < smallest {
            smallest - rubber_band_inverse(smallest - extent, dimension, coefficient)
        } else {
            extent
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
mod tests {
    use super::super::gesture::nearest_snap;
    use super::*;

    // Replay the upstream scroll and programmatic driver events alongside
    // the pointer events used by the GPUI driver.
    impl SheetMachine {
        /// Returns the last snap at which the sheet rested.
        #[must_use]
        fn resting_index(&self) -> Option<usize> {
            self.resting
        }

        /// Records completion of the active settle.
        fn settled(&mut self) {
            if let Phase::Settling { to, target, .. } = self.phase {
                self.extent = to;
                self.resting = target;
                self.phase = Phase::Idle;
            }
        }

        /// Reports the extent where a scroll-driven sheet came to rest.
        fn rest(&mut self, extent: f64) -> Vec<SheetEffect> {
            let previous = self.resting;
            self.phase = Phase::Idle;
            if extent < 1.0 && self.dismissible {
                self.extent = 0.0;
                self.resting = None;
                return vec![SheetEffect::Dismiss {
                    reason: SheetSnapReason::Swipe,
                }];
            }
            self.extent = extent;
            self.resting = nearest_snap(&self.candidates[1..], extent);
            match self.resting {
                Some(index) if previous != Some(index) => vec![SheetEffect::Snap {
                    index,
                    reason: SheetSnapReason::Swipe,
                }],
                _ => Vec::new(),
            }
        }

        /// Retargets the spring, preserving its present position and velocity.
        fn snap_to(
            &mut self,
            index: usize,
            time: f64,
            reason: SheetSnapReason,
        ) -> Vec<SheetEffect> {
            if index >= self.candidates.len() - 1 || matches!(self.phase, Phase::Dragging(_)) {
                return Vec::new();
            }
            self.settle(Some(index), self.motion(time), time, reason)
        }

        /// Dips the resting sheet toward closing and lets it spring back.
        fn nudge(&mut self, time: f64) -> Vec<SheetEffect> {
            if !matches!(self.phase, Phase::Idle) || self.resting.is_none() {
                return Vec::new();
            }
            self.settle(
                self.resting,
                (self.extent, -1.0),
                time,
                SheetSnapReason::Imperative,
            )
        }
    }

    const TOP: Option<SheetScroll> = Some(SheetScroll {
        at_start: true,
        at_end: false,
    });
    const SCROLLED: Option<SheetScroll> = Some(SheetScroll {
        at_start: false,
        at_end: false,
    });

    fn physics() -> SheetPhysics {
        SheetPhysics {
            response: 0.5,
            momentum_damping_ratio: 0.85,
            projection_rate: 0.998,
            min_fling_velocity: 0.3,
            rubber_band: 0.55,
            rubber_band_dimension: None,
            ..SheetPhysics::default()
        }
    }

    fn machine(resting: Option<usize>, dismissible: bool) -> SheetMachine {
        SheetMachine::new(
            &[400.0, 800.0],
            resting,
            874.0,
            dismissible,
            true,
            physics(),
        )
        .unwrap()
    }

    #[test]
    fn tap_and_off_axis_motion_leave_the_sheet_at_rest() {
        let mut sheet = machine(Some(0), true);
        assert!(sheet.down(0.0, 100.0, 500.0, false).is_empty());
        assert!(sheet.drag_to(100.0, 503.0, None).is_empty());
        assert!(sheet.up(16.0, 0.0).is_empty());
        assert_eq!(sheet.resting_index(), Some(0));
        assert_eq!(sheet.motion(16.0), (400.0, 0.0));
        assert!(matches!(sheet.phase, Phase::Idle));
        sheet.down(20.0, 100.0, 500.0, false);
        assert!(sheet.drag_to(130.0, 499.0, None).is_empty());
        assert!(matches!(sheet.phase, Phase::Idle));
    }

    #[test]
    fn sheet_grabs_at_exact_slop_independent_of_input_rate() {
        let mut sheet = machine(Some(0), true);
        sheet.down(0.0, 100.0, 500.0, false);
        assert_eq!(
            sheet.drag_to(100.0, 490.0, None),
            [SheetEffect::Move { extent: 402.0 }]
        );
        assert_eq!(
            sheet.drag_to(100.0, 450.0, None),
            [SheetEffect::Move { extent: 442.0 }]
        );
        let mut single_sample = machine(Some(0), true);
        single_sample.down(0.0, 100.0, 500.0, false);
        assert_eq!(
            single_sample.drag_to(100.0, 470.0, None),
            [SheetEffect::Move { extent: 422.0 }]
        );
    }

    #[test]
    fn slow_release_uses_nearest_snap_and_critical_damping() {
        let mut sheet = machine(Some(0), true);
        sheet.down(0.0, 100.0, 500.0, false);
        sheet.drag_to(100.0, 490.0, None);
        sheet.drag_to(100.0, 350.0, None);
        assert!(matches!(
            sheet.up(210.0, -0.05).as_slice(),
            [SheetEffect::Settle {
                from: 542.0,
                to: 400.0,
                damping_ratio: 1.0,
                ..
            }]
        ));
    }

    fn flick_up(sheet: &mut SheetMachine) -> Vec<SheetEffect> {
        sheet.down(0.0, 100.0, 500.0, false);
        sheet.drag_to(100.0, 490.0, None);
        sheet.drag_to(100.0, 440.0, None);
        sheet.up(48.0, -1.5)
    }

    #[test]
    fn flick_up_uses_momentum_damping_and_can_be_caught_in_flight() {
        let mut sheet = machine(Some(0), true);
        assert!(matches!(
            flick_up(&mut sheet).as_slice(),
            [
                SheetEffect::Settle {
                    to: 800.0,
                    velocity: 1.5,
                    damping_ratio: 0.85,
                    ..
                },
                SheetEffect::Snap {
                    index: 1,
                    reason: SheetSnapReason::Swipe
                },
            ]
        ));
        let caught = sheet.motion(148.0).0;
        assert!((470.0..800.0).contains(&caught));
        assert_eq!(
            sheet.down(148.0, 100.0, 300.0, false),
            [SheetEffect::Move { extent: caught }]
        );
        assert!(matches!(sheet.phase, Phase::Dragging(_)));
    }

    #[test]
    fn flick_down_dismisses_only_if_allowed() {
        let mut sheet = machine(Some(0), true);
        sheet.down(0.0, 100.0, 500.0, false);
        sheet.drag_to(100.0, 510.0, None);
        sheet.drag_to(100.0, 560.0, None);
        assert!(matches!(
            sheet.up(48.0, 1.2).as_slice(),
            [
                SheetEffect::Settle { to: 0.0, .. },
                SheetEffect::Dismiss {
                    reason: SheetSnapReason::Swipe
                },
            ]
        ));

        let mut strict = machine(Some(0), false);
        strict.down(0.0, 100.0, 500.0, false);
        strict.drag_to(100.0, 510.0, None);
        assert_eq!(
            strict.drag_to(100.0, 800.0, None),
            [SheetEffect::Move {
                extent: 400.0 - super::super::rubber_band(292.0, 874.0)
            }]
        );
        assert!(matches!(
            strict.up(210.0, 1.5).as_slice(),
            [
                SheetEffect::Settle { to: 400.0, .. },
                SheetEffect::AttemptDismiss,
            ]
        ));
    }

    #[test]
    fn sheet_rubber_bands_beyond_largest_snap() {
        let mut sheet = machine(Some(1), true);
        sheet.down(0.0, 100.0, 200.0, false);
        sheet.drag_to(100.0, 190.0, None);
        assert_eq!(
            sheet.drag_to(100.0, 90.0, None),
            [SheetEffect::Move {
                extent: 800.0 + super::super::rubber_band(102.0, 874.0)
            }]
        );
        sheet.physics = SheetPhysics::default();
        sheet.drag_to(100.0, -2000.0, None);
        assert!((20.0..24.0).contains(&(sheet.extent - 800.0)));
    }

    #[test]
    fn tapping_an_opening_sheet_resumes_but_dragging_can_dismiss() {
        let mut tapped = machine(None, true);
        tapped.snap_to(0, 0.0, SheetSnapReason::Imperative);
        tapped.down(4.0, 100.0, 500.0, false);
        tapped.drag_to(100.0, 503.0, None);
        assert!(matches!(
            tapped.up(16.0, 0.0).as_slice(),
            [SheetEffect::Settle { to: 400.0, .. }]
        ));
        assert!(matches!(
            tapped.phase,
            Phase::Settling {
                target: Some(0),
                ..
            }
        ));

        let mut dragged = machine(None, true);
        dragged.snap_to(0, 0.0, SheetSnapReason::Imperative);
        dragged.down(4.0, 100.0, 500.0, false);
        dragged.drag_to(100.0, 540.0, None);
        assert!(dragged.up(20.0, 0.0).contains(&SheetEffect::Dismiss {
            reason: SheetSnapReason::Swipe
        }));
    }

    #[test]
    fn pulling_scrolled_content_transfers_to_sheet_when_it_reaches_top() {
        let mut sheet = machine(Some(1), true);
        sheet.down(0.0, 100.0, 200.0, false);
        assert!(sheet.drag_to(100.0, 210.0, SCROLLED).is_empty());
        assert!(sheet.drag_to(100.0, 260.0, SCROLLED).is_empty());
        assert!(sheet.drag_to(100.0, 270.0, TOP).is_empty());
        assert_eq!(
            sheet.drag_to(100.0, 320.0, TOP),
            [SheetEffect::Move { extent: 750.0 }]
        );
    }

    #[test]
    fn pushing_past_largest_scrolls_then_flings_content_on_release() {
        let mut sheet = machine(Some(0), true);
        sheet.down(0.0, 100.0, 500.0, false);
        assert_eq!(
            sheet.drag_to(100.0, 490.0, TOP),
            [SheetEffect::Move { extent: 402.0 }]
        );
        assert_eq!(
            sheet.drag_to(100.0, 100.0, TOP),
            [SheetEffect::Move { extent: 792.0 }]
        );
        assert_eq!(
            sheet.drag_to(100.0, 80.0, TOP),
            [
                SheetEffect::Move { extent: 800.0 },
                SheetEffect::Scroll { delta: 12.0 }
            ]
        );
        assert_eq!(
            sheet.drag_to(100.0, 30.0, SCROLLED),
            [SheetEffect::Scroll { delta: 50.0 }]
        );
        assert_eq!(
            sheet.up(124.0, -2.0),
            [
                SheetEffect::FlingScroll { velocity: 2.0 },
                SheetEffect::Snap {
                    index: 1,
                    reason: SheetSnapReason::Swipe
                },
            ]
        );
        assert_eq!(sheet.resting_index(), Some(1));
        assert_eq!(sheet.motion(124.0), (800.0, 0.0));
        assert!(matches!(sheet.phase, Phase::Idle));
    }

    #[test]
    fn catching_a_settle_can_transfer_to_content_fling() {
        let mut sheet = machine(Some(0), true);
        sheet.snap_to(1, 0.0, SheetSnapReason::Imperative);
        sheet.down(2000.0, 100.0, 500.0, false);
        sheet.drag_to(100.0, 480.0, TOP);
        sheet.drag_to(100.0, 440.0, SCROLLED);
        assert!(
            sheet
                .up(2024.0, -2.0)
                .contains(&SheetEffect::FlingScroll { velocity: 2.0 })
        );
    }

    #[test]
    fn snap_and_scroll_rest_report_reason_and_destination() {
        let mut sheet = machine(Some(0), true);
        assert!(matches!(
            sheet
                .snap_to(1, 0.0, SheetSnapReason::Imperative)
                .as_slice(),
            [
                SheetEffect::Settle {
                    from: 400.0,
                    to: 800.0,
                    ..
                },
                SheetEffect::Snap {
                    index: 1,
                    reason: SheetSnapReason::Imperative
                },
            ]
        ));
        assert_eq!(
            sheet.snap_to(1, 0.0, SheetSnapReason::ContentResize).last(),
            Some(&SheetEffect::Snap {
                index: 1,
                reason: SheetSnapReason::ContentResize,
            })
        );
        assert_eq!(
            sheet.rest(799.0),
            [SheetEffect::Snap {
                index: 1,
                reason: SheetSnapReason::Swipe
            }]
        );
        assert_eq!(
            sheet.rest(0.0),
            [SheetEffect::Dismiss {
                reason: SheetSnapReason::Swipe
            }]
        );
    }

    #[test]
    fn nudge_only_dips_an_open_resting_sheet() {
        let mut sheet = machine(Some(0), true);
        assert!(matches!(
            sheet.nudge(0.0).as_slice(),
            [SheetEffect::Settle {
                from: 400.0,
                to: 400.0,
                velocity: -1.0,
                ..
            }]
        ));
        assert!(sheet.motion(50.0).0 < 400.0);
        sheet.settled();
        assert_eq!(sheet.motion(1000.0), (400.0, 0.0));
        assert!(machine(None, true).nudge(0.0).is_empty());
    }

    #[test]
    fn canceling_a_drag_restores_snap_without_a_release_outcome() {
        let mut sheet = machine(Some(0), true);
        sheet.down(0.0, 100.0, 500.0, false);
        sheet.drag_to(100.0, 800.0, None);
        assert!(matches!(
            sheet.cancel(30.0).as_slice(),
            [SheetEffect::Settle { to: 400.0, .. }]
        ));
        assert!(sheet.up(50.0, 4.0).is_empty());
        sheet.settled();
        assert_eq!(sheet.resting_index(), Some(0));
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Recording {
        name: String,
        geometry: Geometry,
        start: Frame,
        finger: Vec<Finger>,
        sheet: Vec<Frame>,
        outcome: Outcome,
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Geometry {
        dimension: f64,
        snap_points: Vec<Snap>,
        dismissible: bool,
    }

    #[derive(serde::Deserialize)]
    struct Snap {
        id: String,
        extent: f64,
    }

    #[derive(serde::Deserialize)]
    struct Frame {
        #[serde(default)]
        t: f64,
        extent: f64,
    }

    #[derive(serde::Deserialize)]
    struct Finger {
        t: f64,
        y: f64,
        phase: String,
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Outcome {
        snap_point: Option<String>,
    }

    fn interpolate(path: &[Finger], time: f64) -> f64 {
        let index = path.partition_point(|sample| sample.t <= time);
        if index == 0 {
            return path[0].y;
        }
        let left = &path[index - 1];
        let Some(right) = path.get(index) else {
            return left.y;
        };
        left.y + (right.y - left.y) * (time - left.t) / (right.t - left.t)
    }

    fn replay(recording: &Recording) -> (f64, Option<&str>) {
        use super::super::{VelocityOptions, create_velocity_tracker};

        let extents: Vec<_> = recording
            .geometry
            .snap_points
            .iter()
            .map(|point| point.extent)
            .collect();
        let mut sheet = SheetMachine::new(
            &extents,
            nearest_snap(&extents, recording.start.extent),
            recording.geometry.dimension,
            recording.geometry.dismissible,
            true,
            SheetPhysics::default(),
        )
        .unwrap();
        sheet.extent = recording.start.extent;
        let down = &recording.finger[0];
        let lift = recording
            .finger
            .iter()
            .find(|sample| sample.phase == "up")
            .unwrap();
        let mut tracker = create_velocity_tracker(VelocityOptions::default());
        for sample in recording
            .finger
            .iter()
            .filter(|sample| sample.phase != "up")
        {
            tracker.add(sample.t, sample.y);
        }

        let mut started = false;
        let mut released = false;
        let mut settle_end = f64::INFINITY;
        let mut sum_squared = 0.0;
        for frame in &recording.sheet {
            // Measured display lag in the UIKit capture.
            let displayed_time = frame.t - 31.25;
            if !started && displayed_time >= down.t {
                sheet.down(down.t, 0.0, down.y, false);
                started = true;
            }
            if started && !released {
                if frame.t >= lift.t {
                    sheet.drag_to(0.0, interpolate(&recording.finger, lift.t - 31.25), None);
                    sheet.up(lift.t, tracker.velocity(lift.t));
                    if let Phase::Settling { spring, .. } = sheet.phase {
                        settle_end = lift.t + f64::from(spring.settle_time());
                    }
                    released = true;
                } else {
                    sheet.drag_to(0.0, interpolate(&recording.finger, displayed_time), None);
                }
            }
            if frame.t >= settle_end {
                sheet.settled();
            }
            sum_squared += (frame.extent - sheet.motion(frame.t).0).powi(2);
        }
        sheet.settled();
        let landed = sheet
            .resting_index()
            .map(|index| recording.geometry.snap_points[index].id.as_str());
        ((sum_squared / recording.sheet.len() as f64).sqrt(), landed)
    }

    #[test]
    fn ios_sheet_replays_the_24_uikit_gestures() {
        // UIKit simulator recordings from vercel-labs/ui at 21c2516
        // (Apache-2.0), packages/core/test/gesture/goldens, collected into one array.
        let recordings: Vec<Recording> =
            serde_json::from_str(include_str!("sheet_goldens.json")).unwrap();
        assert_eq!(recordings.len(), 24);
        let mut mismatches = Vec::new();
        let mut rms_errors = Vec::new();
        for recording in &recordings {
            let (error, landed) = replay(recording);
            if landed != recording.outcome.snap_point.as_deref() {
                mismatches.push(&recording.name);
            }
            rms_errors.push(error);
        }
        assert!(
            mismatches.len() <= 2,
            "different snap destinations: {mismatches:?}"
        );
        rms_errors.sort_by(f64::total_cmp);
        let median = rms_errors[rms_errors.len() / 2];
        assert!(median < 15.0, "median trajectory error: {median}");
    }
}
