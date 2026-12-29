// Names and labels for calendar dates from `Intl`'s locale data. Each date is
// formatted as itself, with no time, so neither the runtime's time zone nor
// daylight saving can move it to another day.

use super::{
    ISODate,
    intl::{
        DateTimeFormat, DateTimeFormatOptions, DateTimeFormatPart, MonthFormat, NameWidth,
        NumericFormat, WeekdayWidth,
    },
    plain_date::{DateParts, parts_of},
};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
use unicode_segmentation::UnicodeSegmentation;

// Calendars that share the Gregorian calendar's months and days, so a
// Gregorian grid labelled in them is right: only the year and era differ, as
// in Thai (Buddhist) or Japanese (era) years. A locale that defaults to
// another calendar, like `fa-IR` (Persian), is formatted in the Gregorian one,
// or the heading would name a different month than the grid shows.
const GREGORIAN_MONTHS: [&str; 5] = ["gregory", "iso8601", "buddhist", "japanese", "roc"];

/// A cached `Intl.DateTimeFormat` for calendar dates in a locale: UTC, and in a calendar whose months match the Gregorian ones.
#[doc(alias = "dateFormatter")]
pub fn date_formatter(
    locale: Option<&str>,
    options: &DateTimeFormatOptions,
) -> &'static DateTimeFormat {
    // Making a formatter costs more than using one, and a month grid formats
    // dozens of labels, so each is made once.
    static FORMATTERS: OnceLock<Mutex<HashMap<String, &'static DateTimeFormat>>> = OnceLock::new();
    let key = format!("{}|{options:?}", locale.unwrap_or_default());
    let formatters = FORMATTERS.get_or_init(Default::default);
    if let Some(formatter) = formatters
        .lock()
        .ok()
        .and_then(|map| map.get(&key).copied())
    {
        return formatter;
    }
    let mut formatter = DateTimeFormat::new(locale, options);
    if !GREGORIAN_MONTHS.contains(&formatter.resolved_options().calendar.as_str()) {
        formatter = DateTimeFormat::new(
            locale,
            &DateTimeFormatOptions {
                calendar: Some("gregory"),
                ..options.clone()
            },
        );
    }
    // Construction can race a second lookup. Only the winning entry needs
    // static storage, and every caller must receive the same formatter.
    let mut map = formatters.lock().unwrap_or_else(|error| error.into_inner());
    map.entry(key)
        .or_insert_with(|| Box::leak(Box::new(formatter)))
}

/// The date `Intl` formats for an ISO date, panicking as upstream throws a `RangeError` when it isn't one.
fn utc(date: &str) -> DateParts {
    parts_of(date)
}

fn long_date() -> DateTimeFormatOptions {
    DateTimeFormatOptions {
        weekday: Some(NameWidth::Long),
        year: Some(NumericFormat::Numeric),
        month: Some(MonthFormat::Long),
        day: Some(NumericFormat::Numeric),
        ..Default::default()
    }
}

fn medium_date() -> DateTimeFormatOptions {
    DateTimeFormatOptions {
        year: Some(NumericFormat::Numeric),
        month: Some(MonthFormat::Short),
        day: Some(NumericFormat::Numeric),
        ..Default::default()
    }
}

fn utc_date(year: i32, month: i32, day: i32) -> DateParts {
    DateParts { year, month, day }
}

/// An ISO date as people read it in a locale, like "October 16, 2026" or
/// "16.10.2026". `options` are `Intl.DateTimeFormat`'s; the default (None) is
/// the locale's long date, the label a calendar's day cells use.
#[doc(alias = "formatDate")]
pub fn format_date(
    date: &str,
    locale: Option<&str>,
    options: Option<DateTimeFormatOptions>,
) -> String {
    date_formatter(locale, &options.unwrap_or_else(long_date)).format(utc(date))
}

/// A range of ISO dates as people read it in a locale, like "Oct 16 – 20, 2026".
#[doc(alias = "formatDateRange")]
pub fn format_date_range(
    start: &str,
    end: &str,
    locale: Option<&str>,
    options: Option<DateTimeFormatOptions>,
) -> String {
    // Browsers write plain spaces where Node's ICU writes thin ones, so a label
    // rendered on the server wouldn't match the one the browser hydrates.
    date_formatter(locale, &options.unwrap_or_else(medium_date))
        .format_range(utc(start), utc(end))
        .replace(['\u{2009}', '\u{202F}'], " ")
}

/// The parts `Intl` formats an ISO date into, for building a label of your own.
#[doc(alias = "formatDateToParts")]
pub fn format_date_to_parts(
    date: &str,
    locale: Option<&str>,
    options: Option<DateTimeFormatOptions>,
) -> Vec<DateTimeFormatPart> {
    date_formatter(locale, &options.unwrap_or_else(long_date)).format_to_parts(utc(date))
}

/// The twelve month names in a locale, January first, in the form that stands
/// alone, as in a month select or a heading: "январь" rather than the "января"
/// of "16 января".
#[doc(alias = "monthNames")]
#[must_use]
pub fn month_names(locale: Option<&str>, width: NameWidth) -> Vec<String> {
    let formatter = date_formatter(
        locale,
        &DateTimeFormatOptions {
            month: Some(match width {
                NameWidth::Long => MonthFormat::Long,
                NameWidth::Short => MonthFormat::Short,
                NameWidth::Narrow => MonthFormat::Narrow,
            }),
            ..Default::default()
        },
    );
    (0..12)
        .map(|index| formatter.format(utc_date(2026, index + 1, 1)))
        .collect()
}

// Two letters of each short name, without its period, unless two days would
// then read the same, as where every short name starts alike. Those keep the
// short names whole.
fn two_letter(names: Vec<String>) -> Vec<String> {
    let cut: Vec<String> = names
        .iter()
        .map(|name| {
            name.strip_suffix('.')
                .unwrap_or(name)
                .graphemes(true)
                .take(2)
                .collect()
        })
        .collect();
    let unique: std::collections::HashSet<&String> = cut.iter().collect();
    if unique.len() == names.len() {
        cut
    } else {
        names
    }
}

/// The seven weekday names in a locale, starting on `week_starts_on` (0 for Sunday).
/// `TwoLetter` gives "Su", "Mo", and the short names in a locale where two
/// letters would repeat.
#[doc(alias = "weekdayNames")]
#[must_use]
pub fn weekday_names(
    locale: Option<&str>,
    width: WeekdayWidth,
    week_starts_on: u32,
) -> Vec<String> {
    let formatter = date_formatter(
        locale,
        &DateTimeFormatOptions {
            weekday: Some(match width {
                WeekdayWidth::Long => NameWidth::Long,
                WeekdayWidth::Short | WeekdayWidth::TwoLetter => NameWidth::Short,
                WeekdayWidth::Narrow => NameWidth::Narrow,
            }),
            ..Default::default()
        },
    );
    // January 4 2026 was a Sunday.
    let names = (0..7)
        .map(|index| formatter.format(utc_date(2026, 1, 4 + ((week_starts_on + index) % 7) as i32)))
        .collect();
    if width == WeekdayWidth::TwoLetter {
        two_letter(names)
    } else {
        names
    }
}

/// Today's ISO date in a time zone, like `"America/New_York"`, or in the
/// runtime's own. A server and a client in different zones can disagree, so
/// render today only on the client, or pass the same zone to both.
#[doc(alias = "todayDate")]
#[must_use]
pub fn today_date(time_zone: Option<&str>) -> ISODate {
    today_at(jiff::Timestamp::now(), time_zone)
}

pub(crate) fn today_at(now: jiff::Timestamp, time_zone: Option<&str>) -> ISODate {
    let zone = match time_zone {
        Some(name) => jiff::tz::TimeZone::get(name)
            .unwrap_or_else(|_| panic!("Invalid time zone specified: {name}")),
        None => jiff::tz::TimeZone::system(),
    };
    let date = now.to_zoned(zone).date();
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}
