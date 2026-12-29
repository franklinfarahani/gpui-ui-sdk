//! Pure functions and sampled physical motion for pointer gestures.

use std::{collections::VecDeque, f64::consts::TAU};

/// Projects the remaining distance for a velocity in pixels per millisecond.
#[doc(alias = "projectDistance")]
#[must_use]
pub fn project_distance(velocity: f64, rate: f64) -> f64 {
    velocity * rate / (1.0 - rate)
}

/// Maps positive overshoot to a resisted distance using the iOS default coefficient.
#[doc(alias = "rubberBand")]
#[must_use]
pub fn rubber_band(overshoot: f64, dimension: f64) -> f64 {
    rubber_band_with_coefficient(overshoot, dimension, 0.55)
}

/// Maps positive overshoot to a resisted distance with a custom coefficient.
#[must_use]
pub fn rubber_band_with_coefficient(overshoot: f64, dimension: f64, coefficient: f64) -> f64 {
    if overshoot <= 0.0 || dimension <= 0.0 {
        return 0.0;
    }
    (1.0 - 1.0 / (overshoot * coefficient / dimension + 1.0)) * dimension
}

/// Returns the input travel that produces the displayed overshoot.
#[must_use]
pub(crate) fn rubber_band_inverse(shown: f64, dimension: f64, coefficient: f64) -> f64 {
    if shown <= 0.0 || dimension <= 0.0 || coefficient <= 0.0 {
        return 0.0;
    }
    let ratio = (shown / dimension).min(0.999999);
    (1.0 / (1.0 - ratio) - 1.0) * dimension / coefficient
}

/// Returns the slope of displayed overshoot as a function of input travel.
#[must_use]
pub(crate) fn rubber_band_slope(overshoot: f64, dimension: f64, coefficient: f64) -> f64 {
    if overshoot <= 0.0 || dimension <= 0.0 {
        return 1.0;
    }
    coefficient / (overshoot * coefficient / dimension + 1.0).powi(2)
}

/// Chooses a resting extent from ascending candidates, including zero if dismissible.
#[must_use]
pub(crate) fn choose_snap_target(
    extent: f64,
    velocity: f64,
    candidates: &[f64],
    rate: f64,
    min_fling_velocity: f64,
    skip_snap_points: bool,
) -> Option<usize> {
    if velocity == 0.0 || velocity.abs() < min_fling_velocity {
        return nearest_snap(candidates, extent);
    }
    let projected = extent + project_distance(velocity, rate);
    let target = nearest_snap(candidates, projected)?;
    if velocity > 0.0 {
        if let Some(next) = candidates
            .iter()
            .position(|&candidate| candidate > extent + 0.5)
        {
            return Some(if skip_snap_points {
                target.max(next)
            } else {
                next
            });
        }
    } else if let Some(next) = candidates
        .iter()
        .rposition(|&candidate| candidate < extent - 0.5)
    {
        return Some(if skip_snap_points {
            target.min(next)
        } else {
            next
        });
    }
    Some(target)
}

pub(super) fn nearest_snap(candidates: &[f64], extent: f64) -> Option<usize> {
    candidates
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - extent).abs().total_cmp(&(*b - extent).abs()))
        .map(|(index, _)| index)
}

/// Dimming ramps from the largest undimmed point to its next snap point.
#[must_use]
pub(crate) fn dim_amount(extent: f64, snap_extents: &[f64], undimmed: Option<usize>) -> f64 {
    let (lower, upper) = match undimmed {
        Some(index) if index < snap_extents.len() => {
            (snap_extents[index], snap_extents.get(index + 1).copied())
        }
        Some(_) => return 0.0,
        None => (0.0, snap_extents.first().copied()),
    };
    match upper {
        Some(upper) if upper > lower => ((extent - lower) / (upper - lower)).clamp(0.0, 1.0),
        _ if extent > lower => 1.0,
        _ => 0.0,
    }
}

/// Fraction of the full travel shown, clamped during overdrag.
#[must_use]
pub(crate) fn progress_amount(extent: f64, largest: f64) -> f64 {
    if largest > 0. {
        (extent / largest).clamp(0., 1.)
    } else {
        0.
    }
}

/// Expansion ramps from the second-largest snap point to the largest.
#[must_use]
pub(crate) fn expand_amount(extent: f64, snap_extents: &[f64]) -> f64 {
    let Some((&upper, preceding)) = snap_extents.split_last() else {
        return 0.0;
    };
    let lower = preceding.last().copied().unwrap_or(0.0);
    if upper <= lower {
        return f64::from(extent >= upper);
    }
    ((extent - lower) / (upper - lower)).clamp(0.0, 1.0)
}

/// Sets the center dead zone and clockwise rotation for sector recognition.
#[derive(Debug)]
pub struct SectorOptions {
    /// Distance in pixels inside which a stroke has no direction.
    pub dead_zone: f64,
    /// Rotation in turns clockwise from up.
    pub start: f64,
}

impl Default for SectorOptions {
    fn default() -> Self {
        Self {
            dead_zone: 18.0,
            start: 0.0,
        }
    }
}

/// Returns the closest wedge clockwise from up, or `None` inside the dead zone.
#[doc(alias = "sectorOf")]
#[must_use]
pub fn sector_of(dx: f64, dy: f64, count: usize, options: SectorOptions) -> Option<usize> {
    if count == 0 || dx.hypot(dy) < options.dead_zone {
        return None;
    }
    let turn = (dx.atan2(-dy) / TAU - options.start).rem_euclid(1.0);
    Some((turn * count as f64).round() as usize % count)
}

/// Tuning for a release velocity estimate.
#[derive(Clone, Copy, Debug)]
pub struct VelocityOptions {
    /// Window of timestamps to fit, in milliseconds.
    pub horizon: f64,
    /// Time after the newest sample at which the pointer counts as stopped.
    pub stale_after: f64,
    /// Maximum absolute velocity in pixels per millisecond.
    pub max_speed: f64,
    /// Number of samples to retain.
    pub capacity: usize,
}

impl Default for VelocityOptions {
    fn default() -> Self {
        Self {
            horizon: 70.0,
            stale_after: 40.0,
            max_speed: 8.0,
            capacity: 20,
        }
    }
}

/// A bounded history of pointer positions along one axis.
#[derive(Debug)]
pub struct VelocityTracker {
    options: VelocityOptions,
    samples: VecDeque<(f64, f64)>,
}

/// Creates a tracker for one pointer axis.
#[doc(alias = "createVelocityTracker")]
#[must_use]
pub fn create_velocity_tracker(options: VelocityOptions) -> VelocityTracker {
    VelocityTracker {
        options,
        samples: VecDeque::with_capacity(options.capacity),
    }
}

impl VelocityTracker {
    /// Adds an input sample with a strictly increasing timestamp in milliseconds.
    pub fn add(&mut self, time: f64, position: f64) {
        if !time.is_finite()
            || !position.is_finite()
            || self.options.capacity == 0
            || self.samples.back().is_some_and(|last| time <= last.0)
        {
            return;
        }
        if self.samples.len() == self.options.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back((time, position));
    }

    /// Fits the recent samples and returns speed in pixels per millisecond.
    #[must_use]
    pub fn velocity(&self, now: f64) -> f64 {
        let Some(&(newest, latest_position)) = self.samples.back() else {
            return 0.0;
        };
        if now - newest > self.options.stale_after {
            return 0.0;
        }
        let (mut n, mut s1, mut s2, mut s3, mut s4) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let (mut x0, mut x1, mut x2) = (0.0, 0.0, 0.0);
        for &(time, position) in self
            .samples
            .iter()
            .rev()
            .take_while(|sample| newest - sample.0 <= self.options.horizon)
        {
            let t = time - newest;
            let x = position - latest_position;
            let t2 = t * t;
            n += 1.0;
            s1 += t;
            s2 += t2;
            s3 += t2 * t;
            s4 += t2 * t2;
            x0 += x;
            x1 += x * t;
            x2 += x * t2;
        }
        let determinant =
            n * (s2 * s4 - s3 * s3) - s1 * (s1 * s4 - s3 * s2) + s2 * (s1 * s3 - s2 * s2);
        let linear_determinant = n * s2 - s1 * s1;
        let speed = if n >= 4.0 && determinant.abs() >= 1e-9 {
            (n * (x1 * s4 - s3 * x2) - x0 * (s1 * s4 - s3 * s2) + s2 * (s1 * x2 - x1 * s2))
                / determinant
        } else if linear_determinant > 0.0 {
            (n * x1 - s1 * x0) / linear_determinant
        } else {
            0.0
        };
        let max_speed = self.options.max_speed.max(0.0);
        speed.clamp(-max_speed, max_speed)
    }

    /// Clears the history for a new gesture.
    pub fn reset(&mut self) {
        self.samples.clear();
    }
}

#[derive(Clone, Copy, Debug)]
enum Coefficients {
    Critical {
        omega: f64,
        displacement: f64,
        b: f64,
    },
    Under {
        decay: f64,
        damped: f64,
        displacement: f64,
        b: f64,
    },
    Over {
        slow: f64,
        fast: f64,
        slow_weight: f64,
        fast_weight: f64,
    },
}

/// A damped spring solution, sampled relative to its destination.
#[derive(Clone, Copy, Debug)]
pub struct Spring(Coefficients);

/// Solves a damped spring with period in seconds, displacement in pixels, and velocity in px/ms.
#[doc(alias = "solveSpring")]
#[must_use]
pub fn solve_spring(response: f64, damping_ratio: f64, displacement: f64, velocity: f64) -> Spring {
    let omega = TAU / (response * 1000.0);
    let zeta = damping_ratio;
    Spring(if (zeta - 1.0).abs() < 1e-6 {
        Coefficients::Critical {
            omega,
            displacement,
            b: velocity + omega * displacement,
        }
    } else if zeta < 1.0 {
        let decay = zeta * omega;
        let damped = omega * (1.0 - zeta * zeta).sqrt();
        Coefficients::Under {
            decay,
            damped,
            displacement,
            b: (velocity + decay * displacement) / damped,
        }
    } else {
        let root = (zeta * zeta - 1.0).sqrt();
        let fast = -omega * (zeta + root);
        let slow = -omega * (zeta - root);
        let slow_weight = (velocity - fast * displacement) / (slow - fast);
        Coefficients::Over {
            slow,
            fast,
            slow_weight,
            fast_weight: displacement - slow_weight,
        }
    })
}

impl Spring {
    /// Returns displacement in pixels at time `t` in milliseconds.
    #[must_use]
    pub fn position(self, t: f64) -> f64 {
        self.sample(t).0
    }

    /// Returns velocity in pixels per millisecond at time `t` in milliseconds.
    #[must_use]
    pub fn velocity(self, t: f64) -> f64 {
        self.sample(t).1
    }

    /// Samples displacement and velocity together.
    #[must_use]
    pub(crate) fn sample(self, t: f64) -> (f64, f64) {
        match self.0 {
            Coefficients::Critical {
                omega,
                displacement,
                b,
            } => {
                let envelope = (-omega * t).exp();
                let position = displacement + b * t;
                (envelope * position, envelope * (b - omega * position))
            }
            Coefficients::Under {
                decay,
                damped,
                displacement,
                b,
            } => {
                let (sin, cos) = (damped * t).sin_cos();
                let envelope = (-decay * t).exp();
                let position = displacement * cos + b * sin;
                (
                    envelope * position,
                    envelope * (damped * (b * cos - displacement * sin) - decay * position),
                )
            }
            Coefficients::Over {
                slow,
                fast,
                slow_weight,
                fast_weight,
            } => {
                let a = slow_weight * (slow * t).exp();
                let b = fast_weight * (fast * t).exp();
                (a + b, slow * a + fast * b)
            }
        }
    }

    /// Finds the first millisecond within 0.5px and 0.02px/ms of rest, up to 10 seconds.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
    pub(super) fn settle_time(self) -> u32 {
        (0..=10_000)
            .find(|&t| {
                let (position, velocity) = self.sample(f64::from(t));
                position.abs() <= 0.5 && velocity.abs() <= 0.02
            })
            .unwrap_or(10_000)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
mod tests {
    use super::*;

    #[test]
    fn sheet_calculations_match_upstream_reference() {
        use serde_json::{Value, json};

        for line in include_str!("../../tests/reference.jsonl").lines() {
            let case: Vec<Value> = serde_json::from_str(line).unwrap();
            let number = |index: usize| case[index].as_f64().unwrap();
            let close = |actual: f64, expected: f64| {
                (actual - expected).abs() <= 1e-10 * expected.abs().max(1.)
            };
            let matches = match case[0].as_str().unwrap() {
                "spring" => {
                    case[5]
                        == solve_spring(number(1), number(2), number(3), number(4)).settle_time()
                }
                "sheet" => {
                    let extent = number(1);
                    let stops = &[100., 340., 600.];
                    close(dim_amount(extent, stops, None), number(2))
                        && close(dim_amount(extent, stops, Some(1)), number(3))
                        && close(expand_amount(extent, stops), number(4))
                        && close(progress_amount(extent, stops[2]), number(5))
                }
                "fling" => {
                    let target = |skip| {
                        choose_snap_target(
                            number(1),
                            number(2),
                            &[0., 100., 340., 600.],
                            0.998,
                            0.25,
                            skip,
                        )
                    };
                    case[4] == json!(target(false)) && case[5] == json!(target(true))
                }
                "resistance" => {
                    close(rubber_band_inverse(number(3), number(2), 0.55), number(4))
                        && close(rubber_band_slope(number(1), number(2), 0.55), number(5))
                }
                _ => continue,
            };
            assert!(matches, "{line}");
        }
    }

    #[test]
    fn ios_projection_and_resistance() {
        assert!((project_distance(1.0, 0.998) - 499.0).abs() < 1e-9);
        assert!((project_distance(1.0, 0.99) - 99.0).abs() < 1e-9);
        for (travel, shown) in [(100.0, 51.5), (200.0, 96.7), (400.0, 172.5)] {
            assert!((rubber_band(travel, 800.0) - shown).abs() < 0.05);
        }
        assert!(rubber_band(1e9, 800.0) < 800.0);
        assert_eq!(sector_of(30.0, -2.0, 4, SectorOptions::default()), Some(1));
        assert_eq!(sector_of(3.0, 4.0, 8, SectorOptions::default()), None);
    }

    #[test]
    fn spring_matches_derivative_and_rest() {
        for damping in [0.7, 1.0, 1.3] {
            let spring = solve_spring(0.5, damping, 200.0, -3.0);
            assert!((spring.position(0.0) - 200.0).abs() < 1e-9);
            assert!((spring.velocity(0.0) + 3.0).abs() < 1e-9);
            for t in [10.0, 30.0, 80.0, 200.0] {
                let numerical = (spring.position(t + 0.001) - spring.position(t - 0.001)) / 0.002;
                assert!((spring.velocity(t) - numerical).abs() < 1e-5);
            }
        }
        assert!((701..760).contains(&solve_spring(0.5, 1.0, 500.0, 0.0).settle_time()));
    }

    #[test]
    fn velocity_options_apply_to_the_retained_samples() {
        let mut tracker = create_velocity_tracker(VelocityOptions {
            capacity: 2,
            max_speed: 3.,
            stale_after: 5.,
            horizon: 10.,
        });
        tracker.add(0., 100.);
        tracker.add(2., 0.);
        tracker.add(4., 10.);
        assert_eq!(tracker.velocity(9.), 3.);
        assert_eq!(tracker.velocity(10.), 0.);
        tracker.add(15., 5.);
        assert_eq!(tracker.velocity(15.), 0.);
        tracker.add(25., 0.);
        assert_eq!(tracker.velocity(25.), -0.5);
    }

    #[test]
    fn tracker_fits_end_slope_with_stale_clamp_and_reset() {
        let mut tracker = create_velocity_tracker(VelocityOptions::default());
        for t in [0.0, 10.0, 20.0, 30.0, 40.0] {
            tracker.add(t, t * t / 40.0);
        }
        tracker.add(40.0, 900.0);
        assert!((tracker.velocity(40.0) - 2.0).abs() < 1e-9);
        assert_eq!(tracker.velocity(81.0), 0.0);
        tracker.reset();
        tracker.add(0.0, 0.0);
        tracker.add(10.0, 900.0);
        assert_eq!(tracker.velocity(10.0), 8.0);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
mod parity_tests {
    use super::*;

    fn jitter(index: usize) -> f64 {
        (((index * 7919) % 11) as f64 / 10.0 - 0.5) * 0.5
    }

    fn sample(rate: f64, end: f64, position: impl Fn(f64) -> f64) -> f64 {
        let step = 1000.0 / rate;
        let mut tracker = create_velocity_tracker(VelocityOptions::default());
        for index in 0..=(end / step).round() as usize {
            let time = index as f64 * step;
            tracker.add(time, position(time) + jitter(index));
        }
        tracker.velocity(end)
    }

    #[test]
    fn release_velocity_agrees_at_three_input_rates() {
        let readings = [60.0, 120.0, 240.0]
            .map(|rate| sample(rate, 150.0, |time| 200.0 * (time / 150.0).powi(3)));
        assert!(readings.iter().all(|v| (3.6..4.4).contains(v)));
        let min = readings.into_iter().fold(f64::INFINITY, f64::min);
        let max = readings.into_iter().fold(f64::NEG_INFINITY, f64::max);
        assert!(max / min < 1.1);
    }

    #[test]
    fn release_velocity_follows_late_acceleration() {
        assert!(
            sample(120.0, 650.0, |time| {
                if time <= 600.0 {
                    0.1 * time
                } else {
                    60.0 + 0.1 * (time - 600.0) + 0.019 * (time - 600.0).powi(2)
                }
            }) >= 1.8
        );
    }

    #[test]
    fn release_velocity_falls_back_to_linear_with_two_or_three_samples() {
        let mut tracker = create_velocity_tracker(VelocityOptions::default());
        tracker.add(0.0, 0.0);
        tracker.add(10.0, 5.0);
        assert_eq!(tracker.velocity(10.0), 0.5);
        tracker.reset();
        for (time, position) in [(0.0, 430.0), (1.3, 315.0), (9.0, 200.0)] {
            tracker.add(time, position);
        }
        assert!(tracker.velocity(9.0) < 0.0);
    }

    #[test]
    fn release_velocity_tolerates_quantization_and_ignores_old_samples() {
        for rate in [60.0, 120.0, 240.0] {
            let velocity = sample(rate, 400.0, |time| {
                time + jitter((time * 3.0).round() as usize) * 2.0
            });
            assert!((velocity - 1.0).abs() < 0.1);
        }
        let mut tracker = create_velocity_tracker(VelocityOptions::default());
        for time in (0..=400).step_by(8).map(f64::from) {
            tracker.add(
                time,
                if time < 200.0 {
                    time * 3.0
                } else {
                    600.0 + time - 200.0
                },
            );
        }
        assert!((tracker.velocity(400.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn projection_chooses_nearest_slow_or_directional_fling_snap() {
        let candidates = [0.0, 300.0, 600.0, 800.0];
        let target = |extent, velocity, skip| {
            choose_snap_target(extent, velocity, &candidates, 0.998, 0.3, skip)
        };
        assert_eq!(target(420.0, 0.1, true), Some(1));
        assert_eq!(target(480.0, -0.1, true), Some(2));
        assert_eq!(target(310.0, 1.0, true), Some(3));
        assert_eq!(target(310.0, 2.0, false), Some(2));
        assert_eq!(target(290.0, -0.8, true), Some(0));
        assert_eq!(
            choose_snap_target(320.0, 0.31, &candidates, 0.9, 0.3, true),
            Some(2)
        );
    }

    #[test]
    fn dim_and_expand_ramp_between_snap_points() {
        let snaps = [160.0, 400.0, 800.0];
        assert_eq!(
            [0.0, 80.0, 600.0].map(|x| dim_amount(x, &snaps, None)),
            [0.0, 0.5, 1.0]
        );
        assert_eq!(
            [400.0, 600.0, 800.0].map(|x| dim_amount(x, &snaps, Some(1))),
            [0.0, 0.5, 1.0]
        );
        assert_eq!(expand_amount(400.0, &snaps), 0.0);
        assert_eq!(expand_amount(700.0, &snaps), 0.75);
        assert_eq!(expand_amount(500.0, &[800.0]), 0.625);
    }

    #[test]
    fn rubber_band_inverse_and_slope_match_the_curve() {
        for travel in [1.0, 50.0, 300.0, 2000.0] {
            assert!(
                (rubber_band_inverse(rubber_band(travel, 800.0), 800.0, 0.55) - travel).abs()
                    < 1e-6
            );
        }
        for travel in [0.001, 40.0, 400.0] {
            let slope =
                (rubber_band(travel + 0.01, 800.0) - rubber_band(travel - 0.001, 800.0)) / 0.011;
            assert!((rubber_band_slope(travel, 800.0, 0.55) - slope).abs() < 0.0005);
        }
    }

    #[test]
    fn only_the_underdamped_spring_overshoots() {
        let minimum = |ratio| {
            let spring = solve_spring(0.5, ratio, 500.0, 0.0);
            (0..1000)
                .map(|t| spring.position(f64::from(t)))
                .fold(f64::INFINITY, f64::min)
        };
        assert!(minimum(0.7) < -1.0);
        assert!(minimum(1.0) >= 0.0);
    }
}
