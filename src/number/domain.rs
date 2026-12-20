use super::{
    NumberArrows, NumberDirection, NumberKeyOptions, NumberOrientation, ScrubEase, StepRange,
    fraction_of, key_move,
    steps::{GridArithmetic, grid_max, grid_move, grid_scrub, grid_step},
    value_at,
};

/// Conversion between track positions and domain values. Custom functions must
/// be finite, monotonic inverses throughout the configured domain.
#[derive(Clone, Copy, Debug, Default)]
pub enum NumberScale {
    /// Equal differences in value occupy equal distances.
    #[default]
    Linear,
    /// Equal ratios occupy equal distances. Requires positive bounds.
    Log,
    /// Map values to a linear space and back.
    Custom {
        /// Converts a domain value to the linear space.
        to: fn(f64) -> f64,
        /// Converts a point in the linear space back to the domain.
        from: fn(f64) -> f64,
    },
}

/// Wraps a value into the half-open interval starting at min.
#[must_use]
pub fn wrap(value: f64, min: f64, max: f64) -> f64 {
    let span = max - min;
    if span <= 0.0 || span.is_nan() {
        return min;
    }
    (((value - min) % span + span) % span) + min
}

/// Direction in which a slider's value increases along the track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackDirection {
    /// Horizontal, increasing to the right.
    #[default]
    LeftToRight,
    /// Horizontal, increasing to the left.
    RightToLeft,
    /// Vertical, increasing toward the top.
    BottomToTop,
}

/// Snap locations and the attraction distance, both expressed in value units.
/// Equal-distance ties favor the first point in the slice.
#[derive(Clone, Copy, Debug)]
pub struct NumberSnap<'a> {
    /// Locations such as chapters on a timeline.
    pub points: &'a [f64],
    /// Maximum distance from a point at which it attracts the scrub position.
    pub threshold: f64,
}

/// A scrub preview and its possible release target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberScrub {
    /// Position to display while scrubbing.
    pub value: f64,
    /// If present, release can land exactly on this point.
    pub point: Option<f64>,
}

/// A keyboard key recognized by a numeric control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumberKey {
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Jump to the minimum.
    Home,
    /// Jump to the highest value on the grid.
    End,
    /// Take a large step up.
    PageUp,
    /// Take a large step down.
    PageDown,
}

/// Numeric keyboard behavior and optional step overrides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NumberKeys {
    /// Slider orientation and writing direction.
    pub direction: TrackDirection,
    /// Reserve horizontal arrows for moving the text caret.
    pub vertical_arrows_only: bool,
    /// Use the large step for arrow keys.
    pub shift: bool,
    /// Use the small step for arrow keys unless Shift is also pressed.
    pub alt: bool,
    /// Ignore keyboard moves while an input method is composing text.
    pub composing: bool,
    /// Large step in value units. Defaults to ten regular steps.
    pub large_step: Option<f64>,
    /// Small step in value units, with its own grid. Defaults to the regular step.
    pub small_step: Option<f64>,
}

impl StepRange {
    /// Builds a range with finite ordered bounds and a finite nonnegative step.
    /// A step of zero allows continuous values and uses one unit for arrow stepping.
    /// Returns `None` if the span or number of steps exceeds finite floating-point range.
    #[must_use]
    pub(crate) fn new(min: f64, max: f64, step: f64) -> Option<Self> {
        let span = max - min;
        if !min.is_finite()
            || !max.is_finite()
            || !span.is_finite()
            || min > max
            || !step.is_finite()
            || step < 0.0
            || (step > 0.0 && !(span / step).is_finite())
        {
            return None;
        }
        Some(Self { min, max, step })
    }

    /// Native controls require a finite, ordered domain. Use the gauge
    /// defaults for missing bounds and collapse an unusable span to its start.
    pub(crate) fn bounded(self) -> Self {
        let min = if self.min.is_finite() { self.min } else { 0.0 };
        let max = if self.max.is_finite() {
            self.max
        } else {
            100.0
        };
        let max = if (max - min).is_finite() {
            max.max(min)
        } else {
            min
        };
        Self::new(min, max, self.step).unwrap_or(Self {
            min,
            max,
            step: 1.0,
        })
    }

    /// Returns the configured bounds.
    #[must_use]
    pub(crate) fn bounds(self) -> (f64, f64) {
        (self.min, self.max)
    }

    /// Interval between grid values, or zero for continuous values.
    #[must_use]
    pub(crate) fn step_size(self) -> f64 {
        self.step
    }

    /// Returns the highest reachable grid value, or the maximum for a continuous range.
    #[must_use]
    pub(crate) fn max_on_grid(self) -> f64 {
        grid_max(self, GridArithmetic::Native)
    }

    /// Clamps and rounds to the nearest step. A NaN value resolves to the minimum.
    #[must_use]
    pub(crate) fn snap(self, value: f64) -> f64 {
        grid_scrub(
            self.clamp(value),
            self.into(),
            false,
            ScrubEase::Off,
            GridArithmetic::Native,
        )
        .value
    }

    /// Moves by signed steps. The first step from an off-grid value lands on the grid.
    /// Out-of-range drafts are stepped before clamping to the reachable bounds.
    #[must_use]
    pub(crate) fn step_by(self, value: f64, steps: i32) -> f64 {
        if steps == 0 {
            return self.snap(value);
        }
        let value = if value.is_nan() { self.min } else { value };
        grid_step(value, f64::from(steps), self, GridArithmetic::Native)
    }

    /// Computes the target for a key. Returns `None` if the control leaves the key alone.
    #[must_use]
    pub(crate) fn key_target(self, value: f64, key: NumberKey, options: NumberKeys) -> Option<f64> {
        self.key_target_with_snap(value, key, options, None)
    }

    /// Bound keys bypass snap points. Other moves stop at the first point ahead
    /// that the step passes or approaches within the threshold.
    #[must_use]
    pub(crate) fn key_target_with_snap(
        self,
        value: f64,
        key: NumberKey,
        options: NumberKeys,
        snap: Option<NumberSnap<'_>>,
    ) -> Option<f64> {
        let keys = NumberKeyOptions {
            orientation: if options.direction == TrackDirection::BottomToTop {
                NumberOrientation::Vertical
            } else {
                NumberOrientation::Horizontal
            },
            dir: if options.direction == TrackDirection::RightToLeft {
                NumberDirection::Rtl
            } else {
                NumberDirection::Ltr
            },
            arrows: if options.vertical_arrows_only {
                NumberArrows::Vertical
            } else {
                NumberArrows::All
            },
        };
        let movement = key_move(key, keys, options.shift, options.alt, options.composing)?;
        let value = if value.is_nan() { self.min } else { value };
        Some(grid_move(
            value,
            movement,
            super::NumberRange {
                large_step: options
                    .large_step
                    .filter(|step| step.is_finite() && *step > 0.0)
                    .or_else(|| (self.step == 0.0).then_some(10.0)),
                small_step: options
                    .small_step
                    .filter(|step| Self::new(self.min, self.max, *step).is_some() && *step > 0.0),
                snap,
                ..self.into()
            },
            true,
            GridArithmetic::Native,
        ))
    }

    /// Converts a value to a clamped track position. A constant domain maps to zero.
    #[must_use]
    pub(crate) fn fraction_of(self, value: f64, scale: NumberScale) -> f64 {
        fraction_of(self.clamp(value), self, scale)
    }

    /// Computes the unsnapped value at a track position between zero and one.
    #[must_use]
    pub(crate) fn value_at(self, fraction: f64, scale: NumberScale) -> f64 {
        if fraction <= 0. || self.min == self.max {
            return self.min;
        }
        if fraction >= 1. {
            return self.max;
        }
        self.clamp(value_at(fraction, self, scale))
    }

    /// Converts a track offset through the chosen scale and snaps to the step grid.
    #[must_use]
    pub(crate) fn scaled_pointer_target(
        self,
        offset: f64,
        length: f64,
        direction: TrackDirection,
        scale: NumberScale,
    ) -> f64 {
        if !offset.is_finite() || !length.is_finite() || length <= 0.0 {
            return self.min;
        }
        let fraction = (offset / length).clamp(0.0, 1.0);
        let fraction = match direction {
            TrackDirection::LeftToRight => fraction,
            TrackDirection::RightToLeft | TrackDirection::BottomToTop => 1.0 - fraction,
        };
        self.snap(self.value_at(fraction, scale))
    }

    /// Parses and commits a numeric field using Rust decimal syntax.
    /// Blank input clears the value. Invalid input preserves the previous value.
    #[must_use]
    pub(crate) fn commit_text(self, text: &str, previous: Option<f64>) -> Option<f64> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        text.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| self.snap(value))
            .or(previous)
    }

    /// Returns the gauge's unstepped fraction. An absent value is indeterminate.
    /// A degenerate range is full when the value reaches its bound.
    #[must_use]
    pub(crate) fn gauge_fraction(self, value: Option<f64>) -> Option<f64> {
        let value = value?;
        if self.max == self.min {
            return Some(if value >= self.max { 1.0 } else { 0.0 });
        }
        Some((self.clamp(value) - self.min) / (self.max - self.min))
    }

    fn clamp(self, value: f64) -> f64 {
        value.max(self.min).min(self.max)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
mod tests {
    use super::*;

    #[test]
    fn grids_use_minimum_as_origin_and_remove_decimal_noise() {
        let number = StepRange::new(0.1, 1.0, 0.2).unwrap();
        assert_eq!(number.max_on_grid(), 0.9);
        assert_eq!(number.snap(0.4), 0.5);
        assert_eq!(number.snap(999.0), 0.9);
        assert_eq!(number.step_by(0.4, 1), 0.5);
        assert_eq!(number.step_by(0.4, -1), 0.3);
        assert_eq!(StepRange::new(0.0, 0.3, 0.1).unwrap().max_on_grid(), 0.3);
        assert!(StepRange::new(8.0, 1.0, 1.0).is_none());
    }

    #[test]
    fn native_grid_preserves_half_steps_and_exact_large_indices() {
        let range = StepRange::new(100.0, 101.0, 0.1).unwrap();
        assert_eq!(range.snap(100.05), 100.1);
        assert_eq!(range.snap(100.04999), 100.0);
        let large = StepRange::new(0.0, 1_000_000_000_000_001.0, 1.0).unwrap();
        assert_eq!(large.max_on_grid(), large.max);
        assert_eq!(large.snap(large.max), large.max);
        assert_eq!(large.step_by(large.max - 1., 1), large.max);
    }

    #[test]
    fn native_grid_never_rounds_past_the_maximum() {
        let range = StepRange::new(0., 0.29999999999999993, 0.1).unwrap();
        assert_eq!(range.max_on_grid(), range.max);
        assert_eq!(range.snap(range.max), range.max);
        assert_eq!(range.step_by(0.2, 1), range.max);
    }

    #[test]
    fn decimal_steps_make_progress_from_a_nonzero_origin() {
        let range = StepRange::new(10.0, 11.0, 0.1).unwrap();
        let mut value = 10.0;
        for i in 1..=10 {
            value = range.step_by(value, 1);
            assert_eq!(value, f64::from(100 + i) / 10.0);
        }
        for i in (0..10).rev() {
            value = range.step_by(value, -1);
            assert_eq!(value, f64::from(100 + i) / 10.0);
        }
        assert_eq!(StepRange::new(10.0, 10.1, 0.1).unwrap().max_on_grid(), 10.1);
        assert_eq!(
            StepRange::new(10.0, 10.099, 0.1).unwrap().max_on_grid(),
            10.0
        );
        assert_eq!(range.step_by(10.099, 1), 10.1);
        assert_eq!(range.snap(10.15), 10.2);
    }

    #[test]
    fn numeric_wrap_and_snap_boundaries() {
        for (v, expected) in [(370., 10.), (-10., 350.), (360., 0.)] {
            assert_eq!(wrap(v, 0., 360.), expected);
        }
        assert_eq!(wrap(7., 0., 5.), 2.);
        assert_eq!(wrap(3., 2., 2.), 2.);
        let range = StepRange::new(0., 60., 0.1).unwrap();
        assert_eq!(
            super::super::scrub_to(23.456, range.into(), false, ScrubEase::Off),
            NumberScrub {
                value: 23.5,
                point: None
            }
        );
        let snap = Some(NumberSnap {
            points: &[24., 23., 60.],
            threshold: 1.5,
        });
        assert_eq!(
            super::super::scrub_to(
                23.5,
                super::super::NumberRange {
                    snap,
                    ..range.into()
                },
                true,
                ScrubEase::Off
            )
            .point,
            Some(24.)
        );
        assert_eq!(
            range.key_target_with_snap(22., NumberKey::PageUp, NumberKeys::default(), snap),
            Some(23.)
        );
        assert_eq!(
            range.key_target_with_snap(22., NumberKey::End, NumberKeys::default(), snap),
            Some(60.)
        );
    }

    #[test]
    fn keyboard_and_pointer_share_grid_and_direction() {
        let number = StepRange::new(0.0, 19.0, 2.0).unwrap();
        let rtl = NumberKeys {
            direction: TrackDirection::RightToLeft,
            ..NumberKeys::default()
        };
        assert_eq!(number.key_target(8.0, NumberKey::Right, rtl), Some(6.0));
        assert_eq!(number.key_target(8.0, NumberKey::End, rtl), Some(18.0));
        assert_eq!(number.key_target(8.0, NumberKey::PageUp, rtl), Some(18.0));
        let field = NumberKeys {
            vertical_arrows_only: true,
            alt: true,
            small_step: Some(0.5),
            ..rtl
        };
        assert_eq!(number.key_target(8.0, NumberKey::Left, field), None);
        assert_eq!(number.key_target(8.0, NumberKey::Up, field), Some(8.5));
        assert_eq!(
            number.scaled_pointer_target(20.0, 100.0, rtl.direction, NumberScale::Linear),
            16.0
        );
        assert_eq!(
            number.scaled_pointer_target(
                100.0,
                100.0,
                TrackDirection::BottomToTop,
                NumberScale::Linear
            ),
            0.0
        );
        assert_eq!(
            number.scaled_pointer_target(1.0, 0.0, rtl.direction, NumberScale::Linear),
            0.0
        );
    }

    #[test]
    fn field_commit_and_gauge_fraction() {
        let number = StepRange::new(10.0, 30.0, 4.0).unwrap();
        assert_eq!(number.commit_text(" 1.5e1 ", None), Some(14.0));
        assert_eq!(number.commit_text("99", None), Some(30.0));
        assert_eq!(number.commit_text("-", Some(14.0)), Some(14.0));
        assert_eq!(number.commit_text(" ", Some(14.0)), None);
        assert_eq!(number.gauge_fraction(Some(15.0)), Some(0.25));
        assert_eq!(number.gauge_fraction(Some(89.0)), Some(1.0));
        assert_eq!(number.gauge_fraction(None), None);
        let fixed = StepRange::new(3.0, 3.0, 0.0).unwrap();
        assert_eq!(fixed.gauge_fraction(Some(3.0)), Some(1.0));
    }
}
