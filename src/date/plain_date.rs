// Calendar dates as ISO strings (`YYYY-MM-DD`), with arithmetic on whole day
// numbers. A date has no time and no time zone, so a time at midnight can't
// shift it a day across time zones and daylight saving.

/// A calendar date as an ISO 8601 string, `YYYY-MM-DD`, like `"2026-10-16"`. What `<input type="date">` submits.
pub type ISODate = String;

/// A calendar date's fields: a year from 1 to 9999, a month from 1 to 12 and a day from 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DateParts {
    /// The year.
    pub year: i32,
    /// The month, from 1 to 12.
    pub month: i32,
    /// The day of the month, from 1.
    pub day: i32,
}

// The first and last dates an ISO string can hold, as day numbers.
const FIRST_DAY: i64 = to_days(1, 1, 1);
const LAST_DAY: i64 = to_days(9999, 12, 31);

/// Whether a value is a real ISO date, like `"2026-10-16"`. `"2026-02-30"` isn't.
#[doc(alias = "isISODate")]
pub fn is_iso_date<'a>(value: impl Into<Option<&'a str>>) -> bool {
    date_parts(value).is_some()
}

/// The year, month and day of an ISO date, or None when it isn't a real date.
#[doc(alias = "dateParts")]
pub fn date_parts<'a>(date: impl Into<Option<&'a str>>) -> Option<DateParts> {
    let date = date.into().filter(|date| !date.is_empty())?;
    let bytes = date.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes[range.clone()]
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| date[range].parse().ok())?
    };
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let parts = DateParts {
        year: digits(0..4)?,
        month: digits(5..7)?,
        day: digits(8..10)?,
    };
    is_real_date(parts).then_some(parts)
}

/// The ISO date of a year, a month from 1 to 12 and a day, or None when there's no such date.
#[doc(alias = "isoDate")]
#[must_use]
pub fn iso_date(year: i32, month: i32, day: i32) -> Option<ISODate> {
    let parts = DateParts { year, month, day };
    is_real_date(parts).then(|| format(parts))
}

/// A value `to_iso_date` converts: an ISO string, a date and time (its own
/// year, month and day, as its user saw them) or anything with a year, month
/// and day.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be read as an ISO date",
    label = "not an ISO string, a date or `DateParts`",
    note = "upstream `toISODate` takes an `ISODate` string, a `Date` or `{{ year, month, day }}`, or null",
    note = "pass a `&str` or `String`, `DateParts`, a `time` or `jiff` date, or an `Option` of one"
)]
pub trait ToISODate {
    /// The ISO date of the value, or None.
    fn to_iso_date(&self) -> Option<ISODate>;
}

impl ToISODate for str {
    fn to_iso_date(&self) -> Option<ISODate> {
        is_iso_date(self).then(|| self.to_owned())
    }
}

impl ToISODate for String {
    fn to_iso_date(&self) -> Option<ISODate> {
        self.as_str().to_iso_date()
    }
}

impl ToISODate for DateParts {
    fn to_iso_date(&self) -> Option<ISODate> {
        iso_date(self.year, self.month, self.day)
    }
}

impl ToISODate for time::Date {
    fn to_iso_date(&self) -> Option<ISODate> {
        iso_date(
            self.year(),
            u8::from(self.month()).into(),
            self.day().into(),
        )
    }
}

impl ToISODate for time::PrimitiveDateTime {
    fn to_iso_date(&self) -> Option<ISODate> {
        self.date().to_iso_date()
    }
}

impl ToISODate for time::OffsetDateTime {
    fn to_iso_date(&self) -> Option<ISODate> {
        self.date().to_iso_date()
    }
}

impl ToISODate for jiff::civil::Date {
    fn to_iso_date(&self) -> Option<ISODate> {
        iso_date(self.year().into(), self.month().into(), self.day().into())
    }
}

impl ToISODate for jiff::Zoned {
    fn to_iso_date(&self) -> Option<ISODate> {
        self.date().to_iso_date()
    }
}

impl<T: ToISODate + ?Sized> ToISODate for &T {
    fn to_iso_date(&self) -> Option<ISODate> {
        (**self).to_iso_date()
    }
}

impl<T: ToISODate> ToISODate for Option<T> {
    fn to_iso_date(&self) -> Option<ISODate> {
        self.as_ref()?.to_iso_date()
    }
}

/// The ISO date of an ISO string, a date and time (its own year, month and
/// day, as the user saw them) or anything with `year`, `month` and `day`.
/// None for anything else.
#[doc(alias = "toISODate")]
pub fn to_iso_date(value: impl ToISODate) -> Option<ISODate> {
    value.to_iso_date()
}

/// The number of days in a month, from 1 to 12, of a year. 0 for a month that doesn't exist.
#[doc(alias = "daysInMonth")]
#[must_use]
pub fn days_in_month(year: i32, month: i32) -> i32 {
    if month == 2 && is_leap_year(year) {
        29
    } else {
        usize::try_from(month - 1)
            .ok()
            .and_then(|index| MONTH_LENGTHS.get(index))
            .copied()
            .unwrap_or(0)
    }
}

const MONTH_LENGTHS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// The date `days` days later, or earlier when negative, kept between years 1 and 9999.
#[doc(alias = "addDays")]
#[must_use]
pub fn add_days(date: &str, days: i64) -> ISODate {
    from_days(clamp_days(days_of(date).saturating_add(days)))
}

/// The date `months` months later, or earlier, keeping the day where it can: January 31 plus a month is the last day of February.
#[doc(alias = "addMonths")]
#[must_use]
pub fn add_months(date: &str, months: i64) -> ISODate {
    let DateParts { year, month, day } = parts_of(date);
    let index = (i64::from(year) * 12 + i64::from(month) - 1).saturating_add(months);
    let next_year = index.div_euclid(12);
    if next_year < 1 {
        return format(from_day_number(FIRST_DAY));
    }
    if next_year > 9999 {
        return format(from_day_number(LAST_DAY));
    }
    let next_year = next_year as i32;
    let next_month = (index - i64::from(next_year) * 12 + 1) as i32;
    format(DateParts {
        year: next_year,
        month: next_month,
        day: day.min(days_in_month(next_year, next_month)),
    })
}

/// The date `years` years later, or earlier: February 29 becomes February 28 in a common year.
#[doc(alias = "addYears")]
#[must_use]
pub fn add_years(date: &str, years: i64) -> ISODate {
    add_months(date, years.saturating_mul(12))
}

/// Days from `from` to `to`: positive when `to` is later.
#[doc(alias = "daysBetween")]
#[must_use]
pub fn days_between(from: &str, to: &str) -> i64 {
    days_of(to) - days_of(from)
}

/// The day of the week, 0 for Sunday to 6 for Saturday, as `Date#getDay` counts.
#[must_use]
pub fn weekday(date: &str) -> u32 {
    // Day 0, January 1 1970, was a Thursday.
    (((days_of(date) + 4) % 7 + 7) % 7) as u32
}

/// The first day of the week `date` is in, for weeks starting on `week_starts_on` (0 for Sunday).
#[doc(alias = "startOfWeek")]
#[must_use]
pub fn start_of_week(date: &str, week_starts_on: u32) -> ISODate {
    add_days(
        date,
        -((i64::from(weekday(date)) - i64::from(week_starts_on) + 7) % 7),
    )
}

/// The last day of the week `date` is in, for weeks starting on `week_starts_on` (0 for Sunday).
#[doc(alias = "endOfWeek")]
#[must_use]
pub fn end_of_week(date: &str, week_starts_on: u32) -> ISODate {
    add_days(&start_of_week(date, week_starts_on), 6)
}

/// The first day of the month `date` is in.
#[doc(alias = "startOfMonth")]
#[must_use]
pub fn start_of_month(date: &str) -> ISODate {
    format!("{}01", date.chars().take(8).collect::<String>())
}

/// The last day of the month `date` is in.
#[doc(alias = "endOfMonth")]
#[must_use]
pub fn end_of_month(date: &str) -> ISODate {
    let DateParts { year, month, .. } = parts_of(date);
    format(DateParts {
        year,
        month,
        day: days_in_month(year, month),
    })
}

/// Whether two dates are in the same month of the same year.
#[doc(alias = "isSameMonth")]
#[must_use]
pub fn is_same_month(a: &str, b: &str) -> bool {
    a.chars().take(7).eq(b.chars().take(7))
}

/// `date`, moved onto `min` or `max` when it's outside them. Either bound may be missing.
#[doc(alias = "clampDate")]
#[must_use]
pub fn clamp_date(date: &str, min: Option<&str>, max: Option<&str>) -> ISODate {
    if let Some(min) = min.filter(|min| !min.is_empty() && date < *min) {
        return min.to_owned();
    }
    if let Some(max) = max.filter(|max| !max.is_empty() && date > *max) {
        return max.to_owned();
    }
    date.to_owned()
}

/// The options of `month_grid`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonthGridOptions {
    /// The day weeks start on, 0 for Sunday, the default.
    pub week_starts_on: Option<u32>,
    /// Whether there are always six weeks, the default.
    pub fixed_weeks: Option<bool>,
}

/// The weeks a month shows in a calendar, each seven ISO dates starting on
/// `week_starts_on` (0 for Sunday). Days of the months around it fill the first
/// and last weeks. With `fixed_weeks`, the default, there are always six, so a
/// calendar keeps its height from month to month.
#[doc(alias = "monthGrid")]
#[must_use]
pub fn month_grid(month: &str, options: MonthGridOptions) -> Vec<Vec<ISODate>> {
    let first = start_of_month(month);
    let start = days_of(&start_of_week(&first, options.week_starts_on.unwrap_or(0)));
    let end = days_of(&end_of_month(&first));
    let count = if options.fixed_weeks == Some(false) {
        (end - start + 1 + 6).div_euclid(7)
    } else {
        6
    };
    (0..count)
        .map(|row| {
            (0..7)
                .map(|column| from_days(clamp_days(start + row * 7 + column)))
                .collect()
        })
        .collect()
}

// Day numbers count days from January 1 1970 in the proleptic Gregorian
// calendar, using Howard Hinnant's civil-from-days algorithms, which need no
// loops: https://howardhinnant.github.io/date_algorithms.html

pub(crate) const fn to_days(year: i64, month: i64, day: i64) -> i64 {
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2).div_euclid(5) + day - 1;
    let day_of_era =
        year_of_era * 365 + year_of_era.div_euclid(4) - year_of_era.div_euclid(100) + day_of_year;
    era * 146097 + day_of_era - 719468
}

fn from_day_number(days: i64) -> DateParts {
    let shifted = days + 719468;
    let era = shifted.div_euclid(146097);
    let day_of_era = shifted - era * 146097;
    let year_of_era = (day_of_era - day_of_era.div_euclid(1460) + day_of_era.div_euclid(36524)
        - day_of_era.div_euclid(146096))
    .div_euclid(365);
    let day_of_year =
        day_of_era - (365 * year_of_era + year_of_era.div_euclid(4) - year_of_era.div_euclid(100));
    let shifted_month = (5 * day_of_year + 2).div_euclid(153);
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let day = day_of_year - (153 * shifted_month + 2).div_euclid(5) + 1;
    DateParts {
        year: (year_of_era + era * 400 + i64::from(month <= 2)) as i32,
        month: month as i32,
        day: day as i32,
    }
}

fn from_days(days: i64) -> ISODate {
    format(from_day_number(days))
}

fn clamp_days(days: i64) -> i64 {
    days.clamp(FIRST_DAY, LAST_DAY)
}

/// The parts of an ISO date, panicking as upstream throws a `RangeError` when it isn't one.
pub(crate) fn parts_of(date: &str) -> DateParts {
    date_parts(date).unwrap_or_else(|| panic!("\"{date}\" is not an ISO date (YYYY-MM-DD)."))
}

fn days_of(date: &str) -> i64 {
    let DateParts { year, month, day } = parts_of(date);
    to_days(year.into(), month.into(), day.into())
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn is_real_date(DateParts { year, month, day }: DateParts) -> bool {
    (1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && day >= 1
        && day <= days_in_month(year, month)
}

fn format(DateParts { year, month, day }: DateParts) -> ISODate {
    format!("{year:04}-{month:02}-{day:02}")
}
