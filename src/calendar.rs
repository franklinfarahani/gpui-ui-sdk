//! Upstream: `calendar` in `@ui-sdk/core`, `packages/core/src/components/calendar/calendar.ts`.
//!
//! Not ported yet. This module works on `time::Date`, where upstream's value
//! is an ISO date string, a list of them, or a `[start, end]` range.
//! `CalendarOptions` sits at the crate root for now.
//!
//! ```
//! # use gpui_ui_sdk::calendar::*;
//! # let may = time::Date::from_calendar_date(2024, time::Month::May, 1).unwrap();
//! let weeks = grid_weeks(may, GridOptions::default());
//! ```
//!
//! Calendar navigation, month grids, and selection for a GPUI date picker.
//! This module holds the logic, on `time::Date`. The view is
//! [`Calendar`](crate::Calendar).

use time::{Date, Duration, Month, Weekday};

/// Inclusive date limits. When both are set, the minimum takes precedence
/// and the maximum is raised to it if the limits are reversed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DateBounds {
    /// Earliest selectable date.
    pub min: Option<Date>,
    /// Latest selectable date.
    pub max: Option<Date>,
}

impl DateBounds {
    fn limits(self) -> (Date, Date) {
        let min = self.min.unwrap_or(Date::MIN);
        (min, self.max.unwrap_or(Date::MAX).max(min))
    }

    /// Returns whether the date is within the inclusive limits.
    #[must_use]
    pub fn contains(self, date: Date) -> bool {
        self.clamp(date) == date
    }

    /// Moves a date outside the limits to the nearest boundary.
    #[must_use]
    pub fn clamp(self, date: Date) -> Date {
        let (min, max) = self.limits();
        date.clamp(min, max)
    }
}

/// A date rule suitable for matching unavailable days.
pub enum DateMatcher {
    /// One calendar date.
    Date(Date),
    /// An inclusive interval.
    Range {
        /// First date in the interval.
        from: Date,
        /// Last date in the interval.
        to: Date,
    },
    /// Any of these weekdays.
    Weekdays(Vec<Weekday>),
    /// Dates strictly before this date.
    Before(Date),
    /// Dates strictly after this date.
    After(Date),
    /// An application-supplied predicate.
    Predicate(Box<dyn Fn(Date) -> bool>),
}

impl std::fmt::Debug for DateMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Date(date) => f.debug_tuple("Date").field(date).finish(),
            Self::Range { from, to } => f
                .debug_struct("Range")
                .field("from", from)
                .field("to", to)
                .finish(),
            Self::Weekdays(days) => f.debug_tuple("Weekdays").field(days).finish(),
            Self::Before(date) => f.debug_tuple("Before").field(date).finish(),
            Self::After(date) => f.debug_tuple("After").field(date).finish(),
            Self::Predicate(_) => f.write_str("Predicate(..)"),
        }
    }
}

impl DateMatcher {
    /// Returns whether this rule matches the date.
    #[must_use]
    pub fn matches(&self, date: Date) -> bool {
        match self {
            Self::Date(exact) => date == *exact,
            Self::Range { from, to } => (*from..=*to).contains(&date),
            Self::Weekdays(days) => days.contains(&date.weekday()),
            Self::Before(bound) => date < *bound,
            Self::After(bound) => date > *bound,
            Self::Predicate(matches) => matches(date),
        }
    }
}

/// Keys that move focus within the calendar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CalendarKey {
    /// Move one visual column left.
    Left,
    /// Move one visual column right.
    Right,
    /// Move back one week.
    Up,
    /// Move forward one week.
    Down,
    /// Go to the start of the configured week.
    Home,
    /// Go to the end of the configured week.
    End,
    /// Go back a month, or a year when Shift is held.
    PageUp,
    /// Go forward a month, or a year when Shift is held.
    PageDown,
}

fn week_offset(date: Date, week_start: Weekday) -> i64 {
    (i64::from(date.weekday().number_days_from_monday())
        - i64::from(week_start.number_days_from_monday()))
    .rem_euclid(7)
}

fn shift_month(date: Date, months: i32) -> Date {
    let index = date.year() * 12 + i32::from(u8::from(date.month())) - 1 + months;
    let year = index.div_euclid(12);
    if year < Date::MIN.year() {
        return Date::MIN;
    }
    if year > Date::MAX.year() {
        return Date::MAX;
    }
    let month = Month::try_from((index.rem_euclid(12) + 1) as u8).unwrap();
    let day = date.day().min(month.length(year));
    Date::from_calendar_date(year, month, day).unwrap()
}

/// Computes the next focused date, clamped to the supplied bounds.
/// Horizontal directions reverse in a right-to-left layout.
#[must_use]
pub fn move_date(
    from: Date,
    key: CalendarKey,
    shift: bool,
    rtl: bool,
    week_start: Weekday,
    bounds: DateBounds,
) -> Date {
    let back = if rtl { 1 } else { -1 };
    let page = if shift { 12 } else { 1 };
    let days = match key {
        CalendarKey::Left => back,
        CalendarKey::Right => -back,
        CalendarKey::Up => -7,
        CalendarKey::Down => 7,
        CalendarKey::Home => -week_offset(from, week_start),
        CalendarKey::End => 6 - week_offset(from, week_start),
        CalendarKey::PageUp => return bounds.clamp(shift_month(from, -page)),
        CalendarKey::PageDown => return bounds.clamp(shift_month(from, page)),
    };
    bounds.clamp(from.saturating_add(Duration::days(days)))
}

/// Options for laying out one month in a calendar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridOptions {
    /// First weekday in each row.
    pub week_start: Weekday,
    /// Generate six rows even when fewer cover the month.
    pub fixed_weeks: bool,
    /// Show days belonging to adjacent months at the edges.
    pub show_outside_days: bool,
    /// This is the first visible month.
    pub first: bool,
    /// This is the last visible month.
    pub last: bool,
}

impl Default for GridOptions {
    fn default() -> Self {
        Self {
            week_start: Weekday::Sunday,
            fixed_weeks: true,
            show_outside_days: false,
            first: true,
            last: true,
        }
    }
}

/// One cell in a month grid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CalendarCell {
    /// The date, or an empty slot beyond the representable date limits.
    pub date: Option<Date>,
    /// Whether the cell belongs to an adjacent month or is empty.
    pub outside: bool,
    /// Whether the cell should render as a placeholder.
    pub hidden: bool,
}

/// Builds the complete weeks for the month containing `month`.
/// Outside dates appear only on the outer edges of the visible months.
///
/// # Panics
///
/// Never in practice: it moves `month` to day 1, which every month has.
#[must_use]
pub fn grid_weeks(month: Date, options: GridOptions) -> Vec<[CalendarCell; 7]> {
    let first = month.replace_day(1).unwrap();
    let leading = week_offset(first, options.week_start);
    let days = i64::from(first.month().length(first.year()));
    let rows = if options.fixed_weeks {
        6
    } else {
        (leading + days + 6) / 7
    };
    (0..rows)
        .map(|row| {
            std::array::from_fn(|column| {
                let offset = row * 7 + column as i64 - leading;
                let date = first.checked_add(Duration::days(offset));
                let outside = offset < 0 || offset >= days;
                let at_edge = if offset < 0 {
                    options.first
                } else {
                    options.last
                };
                CalendarCell {
                    date,
                    outside,
                    hidden: date.is_none() || (outside && !(options.show_outside_days && at_edge)),
                }
            })
        })
        .collect()
}

/// Rules for completing a date range.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RangeRules {
    /// Minimum length in days, counting both endpoints.
    pub min_days: Option<u32>,
    /// Maximum length in days, counting both endpoints.
    pub max_days: Option<u32>,
    /// Allow unavailable dates between the endpoints.
    pub allow_unavailable: bool,
}

/// Single, multiple or two-press range selection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Selection {
    /// Independently toggled dates in chronological order.
    Multiple(std::collections::BTreeSet<Date>),
    /// A single selected date, if any.
    Single(Option<Date>),
    /// Range selection preserves the last committed value while a new range is pending.
    Range {
        /// The last committed range with endpoints in chronological order.
        value: Option<(Date, Date)>,
        /// The first press of the pending range.
        anchor: Option<Date>,
    },
}

impl Selection {
    pub(crate) fn anchor(&self) -> Option<Date> {
        match self {
            Self::Range { anchor, .. } => *anchor,
            _ => None,
        }
    }

    pub(crate) fn with_anchor(self, anchor: Option<Date>) -> Self {
        match self {
            Self::Range { value, .. } => Self::Range { value, anchor },
            selection => selection,
        }
    }

    pub(crate) fn without_anchor(self) -> Self {
        self.with_anchor(None)
    }

    /// Applies a day press. Returns whether the selection state changed.
    /// Unavailable dates and dates outside the bounds cannot be endpoints.
    pub fn press(
        &mut self,
        date: Date,
        bounds: DateBounds,
        deselectable: bool,
        rules: RangeRules,
        unavailable: impl Fn(Date) -> bool,
    ) -> bool {
        if !bounds.contains(date) || unavailable(date) {
            return false;
        }
        match self {
            Self::Multiple(dates) => {
                if !dates.remove(&date) {
                    dates.insert(date);
                }
                true
            }
            Self::Single(value) => {
                let next = if deselectable && *value == Some(date) {
                    None
                } else {
                    Some(date)
                };
                let changed = *value != next;
                *value = next;
                changed
            }
            Self::Range { value, anchor } => {
                let Some(start) = *anchor else {
                    *anchor = Some(date);
                    return true;
                };
                let Some(range) = allowed_range(start, date, bounds, rules, unavailable) else {
                    return false;
                };
                *value = Some(range);
                *anchor = None;
                true
            }
        }
    }

    /// Discards a pending range anchor, as when Escape is pressed.
    pub fn cancel_range(&mut self) -> bool {
        match self {
            Self::Range { anchor, .. } => anchor.take().is_some(),
            Self::Single(_) | Self::Multiple(_) => false,
        }
    }
}

/// Returns sorted, inclusive endpoints if the range meets the selection rules.
/// Use this to preview a pending range before committing it.
pub fn allowed_range(
    a: Date,
    b: Date,
    bounds: DateBounds,
    rules: RangeRules,
    unavailable: impl Fn(Date) -> bool,
) -> Option<(Date, Date)> {
    let (start, end) = (a.min(b), a.max(b));
    let days = ((end - start).whole_days() + 1) as u32;
    if !bounds.contains(start)
        || !bounds.contains(end)
        || rules.min_days.is_some_and(|min| days < min)
        || rules.max_days.is_some_and(|max| days > max)
        || unavailable(start)
        || (end != start && unavailable(end))
    {
        return None;
    }
    if !rules.allow_unavailable
        && (1..days - 1).any(|offset| unavailable(start + Duration::days(i64::from(offset))))
    {
        return None;
    }
    Some((start, end))
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar")))]
mod tests {
    use super::*;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).unwrap()
    }

    fn feb(day: u8) -> Date {
        date(2024, Month::February, day)
    }

    #[test]
    fn calendar_matchers_accept_dates_ranges_weekdays_and_predicates() {
        let oct = |day| date(2026, Month::October, day);
        let dec = |day| date(2026, Month::December, day);
        let matchers = [
            DateMatcher::Date(oct(24)),
            DateMatcher::Range {
                from: dec(24),
                to: dec(26),
            },
            DateMatcher::Weekdays(vec![Weekday::Sunday]),
            DateMatcher::Predicate(Box::new(|date| date.day() == 13)),
        ];
        let matches = |date| matchers.iter().any(|rule| rule.matches(date));
        assert!(matches(oct(24)));
        assert!(matches(dec(25)));
        assert!(matches(oct(18)));
        assert!(matches(date(2026, Month::November, 13)));
        assert!(!matches(oct(16)));
        assert!(DateMatcher::Before(oct(2)).matches(oct(1)));
        assert!(!DateMatcher::After(oct(1)).matches(oct(1)));
    }

    #[test]
    fn moves_by_days_weeks_and_week_edges() {
        let move_from = |key, rtl| {
            move_date(
                feb(14),
                key,
                false,
                rtl,
                Weekday::Monday,
                DateBounds::default(),
            )
        };
        assert_eq!(move_from(CalendarKey::Left, false), feb(13));
        assert_eq!(move_from(CalendarKey::Right, true), feb(13));
        assert_eq!(move_from(CalendarKey::Up, false), feb(7));
        assert_eq!(move_from(CalendarKey::Down, false), feb(21));
        assert_eq!(move_from(CalendarKey::Home, false), feb(12));
        assert_eq!(move_from(CalendarKey::End, false), feb(18));
    }

    #[test]
    fn pages_by_month_or_year_with_end_of_month_clamping() {
        let page = |from, key, shift| {
            move_date(
                from,
                key,
                shift,
                false,
                Weekday::Sunday,
                DateBounds::default(),
            )
        };
        assert_eq!(
            page(date(2024, Month::January, 31), CalendarKey::PageDown, false),
            feb(29)
        );
        assert_eq!(
            page(date(2024, Month::March, 31), CalendarKey::PageUp, false),
            feb(29)
        );
        assert_eq!(
            page(feb(29), CalendarKey::PageDown, true),
            date(2025, Month::February, 28)
        );
        assert_eq!(page(Date::MIN, CalendarKey::PageUp, true), Date::MIN);
    }

    #[test]
    fn bounds_clamp_focus_and_allow_endpoints() {
        let bounds = DateBounds {
            min: Some(feb(10)),
            max: Some(feb(15)),
        };
        assert!(bounds.contains(feb(10)));
        assert!(bounds.contains(feb(15)));
        assert!(!bounds.contains(feb(16)));
        assert_eq!(
            move_date(
                feb(14),
                CalendarKey::Down,
                false,
                false,
                Weekday::Sunday,
                bounds
            ),
            feb(15)
        );
        assert_eq!(
            move_date(
                feb(11),
                CalendarKey::Up,
                false,
                false,
                Weekday::Sunday,
                bounds
            ),
            feb(10)
        );
    }

    #[test]
    fn month_grid_hides_duplicates_and_keeps_full_weeks() {
        let options = GridOptions {
            show_outside_days: true,
            last: false,
            ..GridOptions::default()
        };
        let weeks = grid_weeks(feb(17), options);
        assert_eq!(weeks.len(), 6);
        assert_eq!(
            weeks[0][0],
            CalendarCell {
                date: Some(date(2024, Month::January, 28)),
                outside: true,
                hidden: false,
            }
        );
        assert_eq!(weeks[4][4].date, Some(feb(29)));
        assert!(weeks[4][5].hidden);
        let natural = grid_weeks(
            feb(1),
            GridOptions {
                fixed_weeks: false,
                ..options
            },
        );
        assert_eq!(natural.len(), 5);
        let edge = grid_weeks(Date::MAX, GridOptions::default());
        assert!(edge.last().unwrap()[6].date.is_none());
    }

    #[test]
    fn single_selection_rejects_blocked_dates_and_can_deselect() {
        let mut selection = Selection::Single(None);
        let bounds = DateBounds {
            min: Some(feb(2)),
            max: None,
        };
        let unavailable = |day| day == feb(3);
        let rules = RangeRules::default();
        assert!(!selection.press(feb(1), bounds, true, rules, unavailable));
        assert!(!selection.press(feb(3), bounds, true, rules, unavailable));
        assert!(selection.press(feb(2), bounds, true, rules, unavailable));
        assert_eq!(selection, Selection::Single(Some(feb(2))));
        assert!(!selection.press(feb(2), bounds, false, rules, unavailable));
        assert!(selection.press(feb(2), bounds, true, rules, unavailable));
        assert_eq!(selection, Selection::Single(None));
    }

    #[test]
    fn range_retries_invalid_end_then_commits_in_date_order() {
        let mut selection = Selection::Range {
            value: Some((feb(1), feb(2))),
            anchor: None,
        };
        let bounds = DateBounds::default();
        let rules = RangeRules {
            min_days: Some(2),
            max_days: Some(4),
            allow_unavailable: false,
        };
        let unavailable = |day| day == feb(11);
        assert!(selection.press(feb(14), bounds, false, rules, unavailable));
        assert!(!selection.press(feb(14), bounds, false, rules, unavailable));
        assert!(!selection.press(feb(9), bounds, false, rules, unavailable));
        assert!(!selection.press(feb(10), bounds, false, rules, unavailable));
        assert_eq!(
            selection,
            Selection::Range {
                value: Some((feb(1), feb(2))),
                anchor: Some(feb(14))
            }
        );
        assert!(selection.press(feb(12), bounds, false, rules, unavailable));
        assert_eq!(
            selection,
            Selection::Range {
                value: Some((feb(12), feb(14))),
                anchor: None
            }
        );
        assert!(selection.press(feb(15), bounds, false, rules, unavailable));
        assert!(selection.cancel_range());
        assert_eq!(
            selection,
            Selection::Range {
                value: Some((feb(12), feb(14))),
                anchor: None
            }
        );
    }

    #[test]
    fn range_preview_counts_endpoints_and_can_allow_unavailable_interior() {
        let rules = RangeRules {
            allow_unavailable: true,
            ..RangeRules::default()
        };
        let bounds = DateBounds::default();
        let unavailable = |day| day == feb(2);
        assert_eq!(
            allowed_range(feb(3), feb(1), bounds, rules, unavailable),
            Some((feb(1), feb(3)))
        );
        assert_eq!(
            allowed_range(feb(2), feb(1), bounds, rules, unavailable),
            None
        );
        assert_eq!(
            allowed_range(feb(1), feb(1), bounds, rules, unavailable),
            Some((feb(1), feb(1)))
        );
    }
}
