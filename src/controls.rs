//! State and value calculations for native controls.

/// A bounded numeric domain with a step grid starting at its minimum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    min: f64,
    max: f64,
    step: f64,
    precision: usize,
}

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

impl NumberScale {
    fn project(self, value: f64) -> f64 {
        match self {
            Self::Linear => value,
            Self::Log => value.ln(),
            Self::Custom { to, .. } => to(value),
        }
    }
}

/// Wraps a value into the half-open interval starting at min.
#[must_use]
pub fn wrap(value: f64, min: f64, max: f64) -> f64 {
    if max <= min {
        return min;
    }
    let wrapped = min + (value - min).rem_euclid(max - min);
    if wrapped >= max { min } else { wrapped }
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
pub enum NumberKey {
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
pub struct NumberKeys {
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

impl Number {
    /// Builds a range with finite ordered bounds and a finite nonnegative step.
    /// A step of zero allows continuous values and uses one unit for arrow stepping.
    /// Returns `None` if the span or number of steps exceeds finite floating-point range.
    #[must_use]
    pub fn new(min: f64, max: f64, step: f64) -> Option<Self> {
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
        Some(Self {
            min,
            max,
            step,
            precision: decimal_places(min).max(decimal_places(step)),
        })
    }

    /// Returns the configured bounds.
    #[must_use]
    pub fn bounds(self) -> (f64, f64) {
        (self.min, self.max)
    }

    /// Interval between grid values, or zero for continuous values.
    #[must_use]
    pub fn step_size(self) -> f64 {
        self.step
    }

    /// Returns the highest reachable grid value, or the maximum for a continuous range.
    #[must_use]
    pub fn max_on_grid(self) -> f64 {
        if self.step == 0.0 {
            return self.max;
        }
        self.at_step(self.rounded_grid_position(self.max).floor())
    }

    /// Clamps and rounds to the nearest step. A NaN value resolves to the minimum.
    #[must_use]
    pub fn snap(self, value: f64) -> f64 {
        let value = self.clamp(value);
        if self.step == 0.0 {
            return value;
        }
        self.at_step(self.rounded_grid_position(value).round())
            .min(self.max_on_grid())
    }

    /// Moves by signed steps. The first step from an off-grid value lands on the grid.
    /// Out-of-range drafts are stepped before clamping to the reachable bounds.
    #[must_use]
    pub fn step_by(self, value: f64, steps: i32) -> f64 {
        let value = if value.is_nan() { self.min } else { value };
        if self.step == 0.0 {
            return self.clamp(value + f64::from(steps));
        }
        if steps == 0 {
            return self.snap(value);
        }
        let position = self.rounded_grid_position(value);
        let start = if steps > 0 {
            position.floor()
        } else {
            position.ceil()
        };
        self.at_step(start + f64::from(steps))
            .min(self.max_on_grid())
    }

    /// Computes the target for a key. Returns `None` if the control leaves the key alone.
    #[must_use]
    pub fn key_target(self, value: f64, key: NumberKey, options: NumberKeys) -> Option<f64> {
        self.key_target_with_snap(value, key, options, None)
    }

    /// Bound keys bypass snap points. Other moves stop at the first point ahead
    /// that the step passes or approaches within the threshold.
    #[must_use]
    pub fn key_target_with_snap(
        self,
        value: f64,
        key: NumberKey,
        options: NumberKeys,
        snap: Option<NumberSnap<'_>>,
    ) -> Option<f64> {
        if options.composing {
            return None;
        }
        let horizontal = if options.direction == TrackDirection::RightToLeft {
            -1
        } else {
            1
        };
        let direction = match key {
            NumberKey::Home => return Some(self.min),
            NumberKey::End => return Some(self.max_on_grid()),
            NumberKey::Up | NumberKey::PageUp => 1,
            NumberKey::Down | NumberKey::PageDown => -1,
            NumberKey::Left if !options.vertical_arrows_only => -horizontal,
            NumberKey::Right if !options.vertical_arrows_only => horizontal,
            _ => return None,
        };
        let next = if options.shift || matches!(key, NumberKey::PageUp | NumberKey::PageDown) {
            let default = if self.step > 0.0 {
                self.step * 10.0
            } else {
                10.0
            };
            let amount = options
                .large_step
                .filter(|step| step.is_finite() && *step > 0.0)
                .unwrap_or(default);
            self.snap(value + f64::from(direction) * amount)
        } else if options.alt
            && let Some(step) = options.small_step.filter(|step| *step > 0.0)
            && let Some(range) = Self::new(self.min, self.max, step)
        {
            range.step_by(value, direction)
        } else {
            self.step_by(value, direction)
        };
        let Some(snap) = snap else { return Some(next) };
        let sign = f64::from(direction);
        let limit = next + sign * snap.threshold;
        let stop = snap
            .points
            .iter()
            .copied()
            .filter(|&p| (p - value) * sign > 0. && (limit - p) * sign >= 0.)
            .min_by(|a, b| (a * sign).total_cmp(&(b * sign)));
        Some(stop.map_or(next, |p| self.clamp(p)))
    }

    /// Scrubs on the step grid, optionally attracted to nearby points. Without a
    /// curve the preview jumps to the point. Pass the identity function for
    /// linear attraction or a curve from closeness to pull, each from zero to one.
    #[must_use]
    pub fn scrub_to(
        self,
        value: f64,
        snap: Option<NumberSnap<'_>>,
        ease: Option<fn(f64) -> f64>,
    ) -> NumberScrub {
        let grid = || NumberScrub {
            value: self.snap(value),
            point: None,
        };
        let Some(snap) = snap else { return grid() };
        let distance = |point: f64| (value - point).abs();
        let Some(point) = snap
            .points
            .iter()
            .copied()
            .filter(|&p| distance(p) <= snap.threshold)
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
        else {
            return grid();
        };
        let point = self.clamp(point);
        let value = match ease {
            Some(ease) if snap.threshold > 0. => {
                let pull = ease(1. - distance(point) / snap.threshold);
                self.clamp(value + (point - value) * pull)
            }
            _ => point,
        };
        NumberScrub {
            value,
            point: Some(point),
        }
    }

    /// Converts a value to a clamped track position. A constant domain maps to zero.
    #[must_use]
    pub fn fraction_of(self, value: f64, scale: NumberScale) -> f64 {
        let low = scale.project(self.min);
        let ratio = (scale.project(self.clamp(value)) - low) / (scale.project(self.max) - low);
        if ratio.is_finite() {
            ratio.clamp(0., 1.)
        } else {
            0.
        }
    }

    /// Computes the unsnapped value at a track position between zero and one.
    #[must_use]
    pub fn value_at(self, fraction: f64, scale: NumberScale) -> f64 {
        if fraction <= 0. || self.min == self.max {
            return self.min;
        }
        if fraction >= 1. {
            return self.max;
        }
        let low = scale.project(self.min);
        let point = low + fraction * (scale.project(self.max) - low);
        self.clamp(match scale {
            NumberScale::Linear => point,
            NumberScale::Log => point.exp(),
            NumberScale::Custom { from, .. } => from(point),
        })
    }

    /// Maps a pointer offset from the left or top edge to the nearest slider value.
    /// A nonfinite offset or invalid track length resolves to the minimum.
    #[must_use]
    pub fn pointer_target(self, offset: f64, length: f64, direction: TrackDirection) -> f64 {
        self.scaled_pointer_target(offset, length, direction, NumberScale::Linear)
    }

    /// Converts a track offset through the chosen scale and snaps to the step grid.
    #[must_use]
    pub fn scaled_pointer_target(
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
    pub fn commit_text(self, text: &str, previous: Option<f64>) -> Option<f64> {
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
    pub fn gauge_fraction(self, value: Option<f64>) -> Option<f64> {
        let value = value?;
        if self.max == self.min {
            return Some(if value >= self.max { 1.0 } else { 0.0 });
        }
        Some((self.clamp(value) - self.min) / (self.max - self.min))
    }

    fn clamp(self, value: f64) -> f64 {
        value.max(self.min).min(self.max)
    }

    fn rounded_grid_position(self, value: f64) -> f64 {
        let position = (value - self.min) / self.step;
        let nearest_half = (position * 2.0).round() / 2.0;
        let subtraction_error = value.abs().max(self.min.abs()) * f64::EPSILON;
        let tolerance = subtraction_error / self.step + 2.0 * position.abs() * f64::EPSILON;
        if (position - nearest_half).abs() <= tolerance.min(0.125) {
            nearest_half
        } else {
            position
        }
    }

    fn at_step(self, index: f64) -> f64 {
        let value = index.mul_add(self.step, self.min);
        self.clamp(round_decimal(value, self.precision))
    }
}

fn decimal_places(value: f64) -> usize {
    let decimal = value.to_string();
    decimal
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

fn round_decimal(value: f64, places: usize) -> f64 {
    format!("{value:.places$}").parse().unwrap_or(value)
}

/// A rating made up of equally sized selectable parts within each star.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rating {
    stars: u32,
    parts: u32,
    value: Option<f64>,
}

impl Rating {
    /// Creates an unset rating. The reciprocal of `step` rounds to the nearest
    /// whole number of parts per star, with a minimum of one.
    #[must_use]
    pub fn new(stars: u32, step: f64) -> Option<Self> {
        let parts = step.recip().round().max(1.0);
        if !step.is_finite() || step <= 0.0 || parts > f64::from(u32::MAX) {
            return None;
        }
        Some(Self {
            stars,
            parts: parts as u32,
            value: None,
        })
    }

    /// Returns the selected score, if any.
    #[must_use]
    pub fn value(self) -> Option<f64> {
        self.value
    }

    /// Sets a grid score from zero through the maximum, or clears the selection.
    /// Returns whether the score was accepted.
    pub fn set_value(&mut self, value: Option<f64>) -> bool {
        let Some(value) = value else {
            self.value = None;
            return true;
        };
        let parts = f64::from(self.parts);
        let score = round_decimal((value * parts).round() / parts, 4);
        if !value.is_finite()
            || (score - value).abs() >= 0.0001
            || score < 0.0
            || score > f64::from(self.stars)
        {
            return false;
        }
        self.value = Some(score);
        true
    }

    /// Returns the score selected by a fractional pointer position inside a one-based star.
    #[must_use]
    pub fn pointer_score(self, star: u32, fraction: f64) -> Option<f64> {
        if star == 0 || star > self.stars || !fraction.is_finite() {
            return None;
        }
        let parts = f64::from(self.parts);
        let part = (fraction.clamp(0.0, 1.0) * parts).floor() + 1.0;
        Some(round_decimal(
            f64::from(star - 1) + part.min(parts) / parts,
            4,
        ))
    }

    /// Returns the filled fraction of a one-based star, using a preview score if supplied.
    #[must_use]
    pub fn fill(self, star: u32, preview: Option<f64>) -> f64 {
        if star == 0 || star > self.stars {
            return 0.0;
        }
        let score = preview.or(self.value).unwrap_or(0.0);
        round_decimal(score - f64::from(star - 1), 4).clamp(0.0, 1.0)
    }
}

/// Checkbox state. A switch can use the checked and unchecked variants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    /// The control is off.
    #[default]
    Unchecked,
    /// The control is on.
    Checked,
    /// The control represents a mixture of checked and unchecked children.
    Mixed,
}

impl CheckState {
    /// Returns the result of pressing the control. Mixed becomes checked.
    #[must_use]
    pub fn toggled(self) -> Self {
        match self {
            Self::Checked => Self::Unchecked,
            Self::Unchecked | Self::Mixed => Self::Checked,
        }
    }
}

/// Open state of a standalone disclosure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Disclosure {
    /// Whether the panel is open.
    pub open: bool,
}

impl Disclosure {
    /// Flips the panel's open state and returns the new state.
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }
}

/// Policy for opening and closing accordion panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccordionMode {
    /// At most one panel is open. Pressing it again closes it if collapsible.
    Single {
        /// Whether the open panel can be closed by pressing it.
        collapsible: bool,
    },
    /// Panels open and close independently.
    Multiple,
}

/// Ordered selection of open accordion panel keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accordion<K> {
    mode: AccordionMode,
    open: Vec<K>,
}

impl<K: PartialEq> Accordion<K> {
    /// Starts with all panels closed.
    #[must_use]
    pub fn new(mode: AccordionMode) -> Self {
        Self {
            mode,
            open: Vec::new(),
        }
    }

    /// Returns the membership policy for this selection.
    #[must_use]
    pub fn mode(&self) -> AccordionMode {
        self.mode
    }

    /// Returns the currently open panels in opening order.
    #[must_use]
    pub fn open_items(&self) -> &[K] {
        &self.open
    }

    /// Reports whether a panel is open.
    pub fn is_open(&self, key: &K) -> bool {
        self.open.contains(key)
    }

    /// Replaces the selection. In single mode only the first key counts.
    pub fn set_open_items(&mut self, keys: impl IntoIterator<Item = K>) {
        self.open.clear();
        for key in keys {
            if !self.open.contains(&key) {
                self.open.push(key);
            }
            if matches!(self.mode, AccordionMode::Single { .. }) {
                break;
            }
        }
    }

    /// Toggles a panel. Returns whether the selection changed.
    pub fn toggle(&mut self, key: K) -> bool {
        if let Some(index) = self.open.iter().position(|item| *item == key) {
            if self.mode == (AccordionMode::Single { collapsible: false }) {
                return false;
            }
            self.open.remove(index);
        } else {
            if matches!(self.mode, AccordionMode::Single { .. }) {
                self.open.clear();
            }
            self.open.push(key);
        }
        true
    }
}

/// An entry in the pagination strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaginationItem {
    /// A one-based page number.
    Page(usize),
    /// An omitted range before the current window.
    GapStart,
    /// An omitted range after the current window.
    GapEnd,
}

/// Bounded one-based pagination state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pagination {
    page: usize,
    page_count: usize,
}

impl Pagination {
    /// Creates pagination at the given page, clamped to the available range.
    /// Empty pagination keeps page 1 as its cursor and displays no items.
    #[must_use]
    pub fn new(page: usize, page_count: usize) -> Self {
        Self {
            page: page.clamp(1, page_count.max(1)),
            page_count,
        }
    }

    /// Calculates page count from item count and page size, with a minimum of one.
    /// A zero page size produces one page.
    #[must_use]
    pub fn page_count_for(total: usize, page_size: usize) -> usize {
        if page_size == 0 {
            1
        } else {
            total.div_ceil(page_size).max(1)
        }
    }

    /// Returns the current one-based page.
    #[must_use]
    pub fn page(self) -> usize {
        self.page
    }

    /// Sets the current page and returns whether it changed.
    pub fn set_page(&mut self, page: usize) -> bool {
        let next = page.clamp(1, self.page_count.max(1));
        let changed = next != self.page;
        self.page = next;
        changed
    }

    /// Returns the previous page if one exists.
    #[must_use]
    pub fn previous(self) -> Option<usize> {
        (self.page > 1).then(|| self.page - 1)
    }

    /// Returns the following page if one exists.
    #[must_use]
    pub fn next_page(self) -> Option<usize> {
        (self.page < self.page_count).then(|| self.page + 1)
    }

    /// Returns a stable-length strip. A gap of one page becomes that page's link.
    pub fn items(self, siblings: usize, boundaries: usize) -> Vec<PaginationItem> {
        use PaginationItem::{GapEnd, GapStart, Page};
        let total = self.page_count;
        let around = siblings.saturating_mul(2);
        let slots = boundaries
            .saturating_mul(2)
            .saturating_add(around)
            .saturating_add(3);
        if total <= slots {
            return (1..=total).map(Page).collect();
        }
        let start = self
            .page
            .saturating_sub(siblings)
            .clamp(boundaries + 2, total - boundaries - 1 - around);
        let end = start + around;
        let last_gap = total - boundaries;
        let mut items: Vec<_> = (1..=boundaries).map(Page).collect();
        items.push(if start > boundaries + 2 {
            GapStart
        } else {
            Page(boundaries + 1)
        });
        items.extend((start..=end).map(Page));
        items.push(if end < last_gap - 1 {
            GapEnd
        } else {
            Page(last_gap)
        });
        if boundaries != 0 {
            items.extend((last_gap + 1..=total).map(Page));
        }
        items
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "controls")))]
mod tests {
    use super::*;

    #[test]
    fn grids_use_minimum_as_origin_and_remove_decimal_noise() {
        let number = Number::new(0.1, 1.0, 0.2).unwrap();
        assert_eq!(number.max_on_grid(), 0.9);
        assert_eq!(number.snap(0.4), 0.5);
        assert_eq!(number.snap(999.0), 0.9);
        assert_eq!(number.step_by(0.4, 1), 0.5);
        assert_eq!(number.step_by(0.4, -1), 0.3);
        assert_eq!(Number::new(0.0, 0.3, 0.1).unwrap().max_on_grid(), 0.3);
        assert!(Number::new(8.0, 1.0, 1.0).is_none());
    }

    #[test]
    fn decimal_steps_make_progress_from_a_nonzero_origin() {
        let range = Number::new(10.0, 11.0, 0.1).unwrap();
        let mut value = 10.0;
        for i in 1..=10 {
            value = range.step_by(value, 1);
            assert_eq!(value, f64::from(100 + i) / 10.0);
        }
        for i in (0..10).rev() {
            value = range.step_by(value, -1);
            assert_eq!(value, f64::from(100 + i) / 10.0);
        }
        assert_eq!(Number::new(10.0, 10.1, 0.1).unwrap().max_on_grid(), 10.1);
        assert_eq!(Number::new(10.0, 10.099, 0.1).unwrap().max_on_grid(), 10.0);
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
        let range = Number::new(0., 60., 0.1).unwrap();
        assert_eq!(
            range.scrub_to(23.456, None, None),
            NumberScrub {
                value: 23.5,
                point: None
            }
        );
        let snap = Some(NumberSnap {
            points: &[24., 23., 60.],
            threshold: 1.5,
        });
        assert_eq!(range.scrub_to(23.5, snap, None).point, Some(24.));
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
        let number = Number::new(0.0, 19.0, 2.0).unwrap();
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
        assert_eq!(number.pointer_target(20.0, 100.0, rtl.direction), 16.0);
        assert_eq!(
            number.pointer_target(100.0, 100.0, TrackDirection::BottomToTop),
            0.0
        );
        assert_eq!(number.pointer_target(1.0, 0.0, rtl.direction), 0.0);
    }

    #[test]
    fn field_commit_and_gauge_fraction() {
        let number = Number::new(10.0, 30.0, 4.0).unwrap();
        assert_eq!(number.commit_text(" 1.5e1 ", None), Some(14.0));
        assert_eq!(number.commit_text("99", None), Some(30.0));
        assert_eq!(number.commit_text("-", Some(14.0)), Some(14.0));
        assert_eq!(number.commit_text(" ", Some(14.0)), None);
        assert_eq!(number.gauge_fraction(Some(15.0)), Some(0.25));
        assert_eq!(number.gauge_fraction(Some(89.0)), Some(1.0));
        assert_eq!(number.gauge_fraction(None), None);
        let fixed = Number::new(3.0, 3.0, 0.0).unwrap();
        assert_eq!(fixed.gauge_fraction(Some(3.0)), Some(1.0));
    }

    #[test]
    fn rating_accepts_available_parts_and_previews_fill() {
        let mut rating = Rating::new(5, 0.5).unwrap();
        assert_eq!(rating.value(), None);
        assert_eq!(rating.pointer_score(3, 0.25), Some(2.5));
        assert_eq!(rating.pointer_score(3, 0.5), Some(3.0));
        assert!(rating.set_value(Some(2.5)));
        assert!(!rating.set_value(Some(2.25)));
        assert_eq!(rating.fill(3, None), 0.5);
        assert_eq!(rating.fill(4, Some(4.0)), 1.0);
        assert_eq!(rating.value(), Some(2.5));
        assert!(rating.set_value(Some(0.0)));
        assert_eq!(rating.value(), Some(0.0));
        assert!(rating.set_value(None));
        assert_eq!(rating.value(), None);
    }

    #[test]
    fn checking_and_disclosure() {
        assert_eq!(CheckState::Mixed.toggled(), CheckState::Checked);
        assert_eq!(CheckState::Checked.toggled(), CheckState::Unchecked);
        assert_eq!(CheckState::Unchecked.toggled(), CheckState::Checked);
        let mut disclosure = Disclosure::default();
        assert!(disclosure.toggle());
        assert!(!disclosure.toggle());
    }

    #[test]
    fn accordion_enforces_mode_on_user_toggles() {
        let mut single = Accordion::new(AccordionMode::Single { collapsible: false });
        single.set_open_items(["a", "b"]);
        assert_eq!(single.open_items(), &["a"]);
        assert!(!single.toggle("a"));
        assert!(single.toggle("b"));
        assert_eq!(single.open_items(), &["b"]);
        let mut collapsible = Accordion::new(AccordionMode::Single { collapsible: true });
        assert!(collapsible.toggle("a"));
        assert!(collapsible.toggle("a"));
        assert!(!collapsible.is_open(&"a"));
        let mut multiple = Accordion::new(AccordionMode::Multiple);
        multiple.set_open_items(["a", "b", "a"]);
        assert_eq!(multiple.open_items(), &["a", "b"]);
        assert!(multiple.toggle("a"));
        assert_eq!(multiple.open_items(), &["b"]);
    }

    #[test]
    fn pagination_has_stable_slots_and_never_hides_a_single_page() {
        use PaginationItem::*;
        let mut pagination = Pagination::new(0, 10);
        assert_eq!(
            pagination.items(1, 1),
            [
                Page(1),
                Page(2),
                Page(3),
                Page(4),
                Page(5),
                GapEnd,
                Page(10)
            ]
        );
        assert_eq!(pagination.previous(), None);
        assert!(pagination.set_page(5));
        assert_eq!(
            pagination.items(1, 1),
            [
                Page(1),
                GapStart,
                Page(4),
                Page(5),
                Page(6),
                GapEnd,
                Page(10)
            ]
        );
        assert_eq!(pagination.next_page(), Some(6));
        assert!(pagination.set_page(99));
        assert_eq!(pagination.page(), 10);
        assert_eq!(pagination.next_page(), None);
        assert_eq!(
            pagination.items(1, 1),
            [
                Page(1),
                GapStart,
                Page(6),
                Page(7),
                Page(8),
                Page(9),
                Page(10)
            ]
        );
        for page in 1..=10 {
            assert_eq!(Pagination::new(page, 10).items(1, 1).len(), 7);
        }
        assert!(Pagination::new(0, 0).items(1, 1).is_empty());
        assert_eq!(Pagination::page_count_for(11, 5), 3);
        assert_eq!(Pagination::new(usize::MAX, usize::MAX).items(0, 0).len(), 3);
    }
}
