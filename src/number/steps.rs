use super::{NumberScale, NumberScrub, NumberSnap};

/// Bounds and step. The grid starts at a finite minimum, or at zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepRange {
    /// Lower bound.
    pub min: f64,
    /// Upper bound.
    pub max: f64,
    /// Grid interval, or zero for a continuous range.
    pub step: f64,
}

/// A step range with optional step overrides and snap points.
#[derive(Clone, Copy, Debug)]
pub struct NumberRange<'a> {
    /// Lower bound.
    pub min: f64,
    /// Upper bound.
    pub max: f64,
    /// Regular step size.
    pub step: f64,
    /// Large step, defaulting to ten regular steps.
    #[doc(alias = "largeStep")]
    pub large_step: Option<f64>,
    /// Small step, defaulting to the regular step.
    #[doc(alias = "smallStep")]
    pub small_step: Option<f64>,
    /// Values a move or scrub should land on.
    pub snap: Option<NumberSnap<'a>>,
}

impl From<StepRange> for NumberRange<'_> {
    fn from(range: StepRange) -> Self {
        Self {
            min: range.min,
            max: range.max,
            step: range.step,
            large_step: None,
            small_step: None,
            snap: None,
        }
    }
}

impl From<NumberRange<'_>> for StepRange {
    fn from(range: NumberRange<'_>) -> Self {
        Self {
            min: range.min,
            max: range.max,
            step: range.step,
        }
    }
}

/// A move requested by a key or gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberMove {
    /// Move up one step of the given size.
    Increase(NumberStepSize),
    /// Move down one step of the given size.
    Decrease(NumberStepSize),
    /// Go to the minimum.
    Min,
    /// Go to the highest value on the grid.
    Max,
}

/// Step size requested by a directional move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberStepSize {
    /// Regular step size.
    Step,
    /// Large step size.
    Large,
    /// Small step size.
    Small,
}

/// Pull toward a snap point throughout its attraction distance.
#[derive(Clone, Copy, Debug, Default)]
pub enum ScrubEase {
    /// Jump directly to the point.
    #[default]
    Off,
    /// Pull in proportion to closeness.
    Linear,
    /// Map closeness to pull using a curve.
    Curve(fn(f64) -> f64),
}

/// Keeps a value between the minimum and maximum, propagating a NaN.
#[must_use]
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if value.is_nan() || min.is_nan() || max.is_nan() {
        f64::NAN
    } else {
        let value = if value > min || (value == min && value.is_sign_positive()) {
            value
        } else {
            min
        };
        if value < max || (value == max && value.is_sign_negative()) {
            value
        } else {
            max
        }
    }
}

/// Counts decimal places, including those represented by an exponent.
#[must_use]
#[doc(alias = "decimalsOf")]
pub fn decimals_of(value: f64) -> usize {
    if !value.is_finite() {
        return 0;
    }
    value
        .to_string()
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

/// Rounds to at most one hundred decimal places.
#[must_use]
#[doc(alias = "roundTo")]
pub fn round_to(value: f64, decimals: usize) -> f64 {
    if value == 0.0 {
        return 0.0;
    }
    let decimals = decimals.min(100);
    // JavaScript's toFixed resolves exact halfway values away from zero.
    // Scaling by a power of two is exact. The missing factor of 5^decimals
    // is odd, so multiplying by it preserves whether the fraction is 1/2.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "decimals is bounded by 100"
    )]
    let scaled = value.abs() * 2f64.powi(decimals as i32);
    if scaled.fract() == 0.5 {
        return round_decimal_tie(value, decimals);
    }
    format!("{value:.decimals$}").parse().unwrap_or(value)
}

fn round_decimal_tie(value: f64, decimals: usize) -> f64 {
    // One more decimal digit captures the tie exactly. Remove the final 5
    // and increment the retained decimal digits before parsing back to f64.
    let exact_places = decimals + 1;
    let mut digits = format!("{:.exact_places$}", value.abs()).into_bytes();
    digits.pop();
    let mut carry = true;
    for digit in digits.iter_mut().rev() {
        match *digit {
            b'.' => {}
            b'9' => *digit = b'0',
            _ => {
                *digit += 1;
                carry = false;
                break;
            }
        }
    }
    if carry {
        digits.insert(0, b'1');
    }
    std::str::from_utf8(&digits)
        .ok()
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(value)
        .copysign(value)
}

#[derive(Clone, Copy)]
pub(super) enum GridArithmetic {
    Upstream,
    Native,
}

impl GridArithmetic {
    fn position(self, value: f64, range: StepRange) -> f64 {
        let base = step_base(range);
        let count = (value - base) / range.step;
        if matches!(self, Self::Upstream) {
            return step_count(count);
        }

        // Native controls must recognize both grid points and ties after
        // subtracting a nonzero origin, without discarding large indices.
        let half = (count * 2.0).round() / 2.0;
        let error = value.abs().max(base.abs()) * f64::EPSILON / range.step
            + 2.0 * count.abs() * f64::EPSILON;
        if (count - half).abs() <= error.min(0.125) {
            half
        } else {
            count
        }
    }

    // The last decimal rounding can cross a native bound by one ULP.
    // Clamp the reconstructed value after rounding, as the controls did.
    fn native_step(index: f64, range: StepRange) -> f64 {
        let value = index.mul_add(range.step, range.min);
        let precision = precision_of(range);
        let rounded = format!("{value:.precision$}")
            .parse::<f64>()
            .unwrap_or(value);
        rounded.max(range.min).min(range.max)
    }
}

// JavaScript toPrecision and Rust scientific formatting round real decimal
// ties differently. At these 15-digit ties the scaling factor is exact.
pub(crate) fn step_count(value: f64) -> f64 {
    let formatted = format!("{value:.14e}");
    let rounded = formatted.parse().unwrap_or(value);
    let Some(exponent) = formatted
        .split_once('e')
        .and_then(|(_, exponent)| exponent.parse::<i32>().ok())
    else {
        return rounded;
    };
    let power = 14 - exponent;
    let absolute = value.abs();
    if (0..=22).contains(&power) {
        let scale = 10f64.powi(power);
        let scaled = absolute * scale;
        if scaled.fract() == 0.5 && absolute.mul_add(scale, -scaled) == 0.0 {
            return (scaled.ceil() / scale).copysign(value);
        }
    } else if (-22..0).contains(&power) {
        let scale = 10f64.powi(-power);
        let scaled = absolute / scale;
        if scaled.fract() == 0.5 && scaled.mul_add(scale, -absolute) == 0.0 {
            return (scaled.ceil() * scale).copysign(value);
        }
    }
    rounded
}

fn step_base(range: StepRange) -> f64 {
    if range.min.is_finite() {
        range.min
    } else {
        0.0
    }
}

fn precision_of(range: StepRange) -> usize {
    decimals_of(range.step).max(decimals_of(step_base(range)))
}

/// Highest step on the grid at or below the upper bound.
#[must_use]
#[doc(alias = "maxOnGrid")]
pub fn max_on_grid(range: StepRange) -> f64 {
    grid_max(range, GridArithmetic::Upstream)
}

pub(super) fn grid_max(range: StepRange, arithmetic: GridArithmetic) -> f64 {
    if !range.max.is_finite() || range.step <= 0.0 || range.step.is_nan() {
        return range.max;
    }
    let base = step_base(range);
    let steps = arithmetic.position(range.max, range).floor();
    match arithmetic {
        GridArithmetic::Native => GridArithmetic::native_step(steps, range),
        GridArithmetic::Upstream => round_to(base + steps * range.step, precision_of(range)),
    }
}

fn snap_to_step(value: f64, range: StepRange, arithmetic: GridArithmetic) -> f64 {
    if range.step <= 0.0 || range.step.is_nan() {
        return clamp(value, range.min, range.max);
    }
    let base = step_base(range);
    let position = arithmetic.position(value, range);
    if matches!(arithmetic, GridArithmetic::Native) {
        return GridArithmetic::native_step(position.round(), range)
            .min(grid_max(range, arithmetic));
    }
    let nearest = if position.fract() >= 0.5 || position.fract() < -0.5 {
        position.round()
    } else {
        position.trunc()
    };
    let snapped = round_to(base + nearest * range.step, precision_of(range));
    round_to(
        clamp(snapped, range.min, grid_max(range, arithmetic)),
        precision_of(range),
    )
}

/// Moves by signed steps, landing on the grid from an off-grid starting point.
#[must_use]
#[doc(alias = "stepValue")]
pub fn step_value(value: f64, steps: f64, range: StepRange) -> f64 {
    grid_step(value, steps, range, GridArithmetic::Upstream)
}

pub(super) fn grid_step(
    value: f64,
    steps: f64,
    range: StepRange,
    arithmetic: GridArithmetic,
) -> f64 {
    if range.step <= 0.0 || range.step.is_nan() {
        return clamp(value + steps, range.min, range.max);
    }
    let base = step_base(range);
    let position = arithmetic.position(value, range);
    let from = if steps > 0.0 {
        position.floor()
    } else {
        position.ceil()
    };
    if matches!(arithmetic, GridArithmetic::Native) {
        return GridArithmetic::native_step(from + steps, range).min(grid_max(range, arithmetic));
    }
    let next = base + (from + steps) * range.step;
    round_to(
        clamp(next, range.min, grid_max(range, arithmetic)),
        precision_of(range),
    )
}

/// Applies a numeric move and optionally stops at the first snap point it reaches.
#[must_use]
#[doc(alias = "stepBy")]
pub fn step_by(value: f64, r#move: NumberMove, range: NumberRange<'_>, snap: bool) -> f64 {
    grid_move(value, r#move, range, snap, GridArithmetic::Upstream)
}

pub(super) fn grid_move(
    value: f64,
    r#move: NumberMove,
    range: NumberRange<'_>,
    snap: bool,
    arithmetic: GridArithmetic,
) -> f64 {
    let grid = StepRange::from(range);
    let (direction, size) = match r#move {
        NumberMove::Min => return range.min,
        NumberMove::Max => return grid_max(grid, arithmetic),
        NumberMove::Increase(size) => (1.0, size),
        NumberMove::Decrease(size) => (-1.0, size),
    };
    let next = match size {
        NumberStepSize::Step => grid_step(value, direction, grid, arithmetic),
        NumberStepSize::Large => snap_to_step(
            clamp(
                value + direction * range.large_step.unwrap_or(range.step * 10.0),
                range.min,
                range.max,
            ),
            grid,
            arithmetic,
        ),
        NumberStepSize::Small => grid_step(
            value,
            direction,
            StepRange {
                step: range
                    .small_step
                    .filter(|&step| step != 0.0 && !step.is_nan())
                    .unwrap_or(range.step),
                ..grid
            },
            arithmetic,
        ),
    };
    if let Some(points) = range.snap.filter(|_| snap) {
        points
            .points
            .iter()
            .copied()
            .filter(|point| {
                (point - value) * direction > 0.0
                    && (next + direction * points.threshold - point) * direction >= 0.0
            })
            .min_by(|a, b| (a * direction).total_cmp(&(b * direction)))
            .map_or(next, |point| clamp(point, range.min, range.max))
    } else {
        next
    }
}

/// Finds the nearest snap point or the grid value within the bounds.
#[must_use]
#[doc(alias = "scrubTo")]
pub fn scrub_to(value: f64, range: NumberRange<'_>, snap: bool, ease: ScrubEase) -> NumberScrub {
    grid_scrub(value, range, snap, ease, GridArithmetic::Upstream)
}

pub(super) fn grid_scrub(
    value: f64,
    range: NumberRange<'_>,
    snap: bool,
    ease: ScrubEase,
    arithmetic: GridArithmetic,
) -> NumberScrub {
    let candidate = range.snap.filter(|_| snap).and_then(|snap| {
        snap.points
            .iter()
            .copied()
            .filter(|point| (point - value).abs() <= snap.threshold)
            .min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs()))
            .map(|point| (clamp(point, range.min, range.max), snap.threshold))
    });
    let Some((point, threshold)) = candidate else {
        return NumberScrub {
            value: snap_to_step(value, range.into(), arithmetic),
            point: None,
        };
    };
    let value = if threshold > 0.0 {
        let closeness = 1.0 - (point - value).abs() / threshold;
        match ease {
            ScrubEase::Off => point,
            ScrubEase::Linear => clamp(value + (point - value) * closeness, range.min, range.max),
            ScrubEase::Curve(curve) => clamp(
                value + (point - value) * curve(closeness),
                range.min,
                range.max,
            ),
        }
    } else {
        point
    };
    NumberScrub {
        value,
        point: Some(point),
    }
}

/// Where a value sits along the scale, from zero to one.
#[must_use]
#[doc(alias = "fractionOf")]
pub fn fraction_of(value: f64, range: impl Into<StepRange>, scale: NumberScale) -> f64 {
    let range = range.into();
    let (to, _) = scale_functions(scale);
    let low = to(range.min);
    let fraction = (to(clamp(value, range.min, range.max)) - low) / (to(range.max) - low);
    if fraction.is_finite() {
        clamp(fraction, 0.0, 1.0)
    } else {
        0.0
    }
}

/// The unsnapped value at a fraction along the scale.
#[must_use]
#[doc(alias = "valueAt")]
pub fn value_at(fraction: f64, range: impl Into<StepRange>, scale: NumberScale) -> f64 {
    let range = range.into();
    let (to, from) = scale_functions(scale);
    let low = to(range.min);
    let value = from(low + clamp(fraction, 0.0, 1.0) * (to(range.max) - low));
    clamp(value, range.min, range.max)
}

type ScaleFn = fn(f64) -> f64;

fn scale_functions(scale: NumberScale) -> (ScaleFn, ScaleFn) {
    match scale {
        NumberScale::Linear => (|value| value, |value| value),
        NumberScale::Log => (f64::ln, f64::exp),
        NumberScale::Custom { to, from } => (to, from),
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
mod tests {
    use super::round_to;

    #[test]
    fn fixed_decimal_rounding_matches_javascript_on_exact_ties() {
        let tie = 2f64.powi(-24);
        // Number((2 ** -24).toFixed(23)) has the original f64 bits.
        assert_eq!(round_to(tie, 23), tie);
        assert_eq!(round_to(-tie, 23), -tie);
        assert_eq!(
            round_to(tie.next_down(), 23),
            0.000_000_059_604_644_775_390_62
        );
        assert_eq!(round_to(99.5, 0), 100.0);
        assert_eq!(round_to(1.15, 1), 1.1);
    }
}
