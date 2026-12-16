//! Gregorian date parsing, formatting and arithmetic for the date controls.

use time::{Date, Duration, Month, UtcOffset, Weekday};

/// Order and separator used when presenting or reading a numeric date.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DateFormat {
    /// Month/day/year.
    #[default]
    MonthDayYear,
    /// Day/month/year.
    DayMonthYear,
    /// Day.month.year.
    DayMonthYearDot,
    /// Year-month-day.
    YearMonthDay,
    /// Year/month/day.
    YearMonthDaySlash,
    /// Year-day-month in Kyrgyz.
    YearDayMonth,
    /// Year-month-day with Korean punctuation.
    Korean,
    /// Year-month-day with a Zulu short form.
    Zulu,
    /// Day.month.year with German field labels.
    German,
    /// Day.month.year with Russian field labels.
    Russian,
    /// Numeric pattern and month names from the bundled Gregorian locale data.
    Localized(&'static str),
    /// Month/day/year with Buddhist years.
    BuddhistMonthDayYear,
    /// Day/month/year with Buddhist years.
    BuddhistDayMonthYear,
    /// Gregorian numeric input with support for named Japanese eras.
    JapaneseEra,
    /// Republic of China year/month/day.
    RepublicOfChina,
}

impl DateFormat {
    /// Selects a numeric date pattern for common BCP 47 language tags.
    pub fn for_locale(locale: &str) -> Self {
        let locale = locale.to_ascii_lowercase();
        if locale.contains("-ca-roc") {
            return Self::RepublicOfChina;
        }
        if locale.contains("-ca-buddhist")
            || (locale.split('-').next() == Some("th") && !locale.contains("-ca-gregory"))
        {
            return if locale.starts_with("en-us") {
                Self::BuddhistMonthDayYear
            } else {
                Self::BuddhistDayMonthYear
            };
        }
        match locale.split('-').next().unwrap_or_default() {
            "en" if locale == "en" || locale.starts_with("en-us") => Self::MonthDayYear,
            "en" if locale == "en-ca" || locale.starts_with("en-ca-") => Self::YearMonthDay,
            "fr" if locale == "fr-ca" || locale.starts_with("fr-ca-") => Self::YearMonthDay,
            "de" => Self::German,
            "ru" => Self::Russian,

            "ja" if locale.contains("-ca-japanese") => Self::JapaneseEra,
            "ja" | "zh" => Self::YearMonthDaySlash,
            "ky" => Self::YearDayMonth,
            "ko" => Self::Korean,
            "zu" => Self::Zulu,
            language => lexicons()
                .get_key_value(language)
                .map_or(Self::DayMonthYear, |(key, _)| Self::Localized(key)),
        }
    }

    pub(super) fn year_offset(self) -> i32 {
        match self {
            Self::BuddhistDayMonthYear | Self::BuddhistMonthDayYear => 543,
            Self::RepublicOfChina => -1911,
            _ => 0,
        }
    }

    /// Returns the separator between the three fields.
    pub fn separator(self) -> char {
        match self {
            Self::DayMonthYearDot | Self::German | Self::Russian | Self::Korean => '.',
            Self::YearMonthDay | Self::YearDayMonth | Self::Zulu => '-',
            Self::Localized(tag) => lexicons().get(tag).map_or('/', |lex| lex.separator),
            _ => '/',
        }
    }

    pub(super) fn order(self) -> [usize; 3] {
        match self {
            Self::MonthDayYear | Self::BuddhistMonthDayYear => [1, 2, 0],
            Self::BuddhistDayMonthYear => [2, 1, 0],
            Self::RepublicOfChina => [0, 1, 2],
            Self::DayMonthYear | Self::DayMonthYearDot | Self::German | Self::Russian => [2, 1, 0],
            Self::YearMonthDay
            | Self::YearMonthDaySlash
            | Self::JapaneseEra
            | Self::Korean
            | Self::Zulu => [0, 1, 2],
            Self::YearDayMonth => [0, 2, 1],
            Self::Localized(tag) => lexicons().get(tag).map_or([2, 1, 0], |lex| lex.order),
        }
    }

    pub(super) fn literal(self) -> String {
        if self == Self::Korean {
            ". ".into()
        } else {
            self.separator().to_string()
        }
    }

    pub(super) fn date_field_hints(self) -> [&'static str; 3] {
        match self {
            Self::German => ["JJJJ", "MM", "TT"],
            Self::Russian => ["ГГГГ", "ММ", "ДД"],
            _ => ["YYYY", "MM", "DD"],
        }
    }

    /// Returns the localized numeric entry hint.
    pub fn placeholder(self) -> String {
        self.join_fields(self.date_field_hints())
    }

    fn join_fields(self, fields: [&str; 3]) -> String {
        let mut text = self
            .order()
            .map(|index| fields[index])
            .join(&self.literal());
        if self == Self::Korean {
            text.push('.');
        }
        text
    }
}

/// Creates a date in the supported civil year range of 1 through 9999.
pub fn iso_date(year: i32, month: u8, day: u8) -> Option<Date> {
    if !(1..=9999).contains(&year) {
        return None;
    }
    Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
}

/// Parses a canonical ISO date.
pub fn parse_iso_date(text: &str) -> Option<Date> {
    let mut fields = text.split('-');
    let (year, month, day) = (fields.next()?, fields.next()?, fields.next()?);
    if fields.next().is_some() || [year.len(), month.len(), day.len()] != [4, 2, 2] {
        return None;
    }
    iso_date(number(year)?, number(month)?, number(day)?)
}

pub(super) fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

pub(super) fn digit_character(character: char) -> Option<char> {
    const ZEROES: [char; 7] = ['0', '０', '٠', '۰', '०', '০', '๐'];
    ZEROES.into_iter().find_map(|zero| {
        let digit = (character as u32).checked_sub(zero as u32)?;
        char::from_digit(digit, 10)
    })
}

/// Parses an ISO date or a numeric date in the supplied format.
pub fn parse_date(text: &str, format: DateFormat) -> Option<Date> {
    parse_date_with_reference(text, format, Some(today_date().year()))
}

/// Parses numeric dates, using the reference year for omitted or short years.
pub fn parse_date_with_reference(
    text: &str,
    format: DateFormat,
    reference_year: Option<i32>,
) -> Option<Date> {
    let normalized: String = text
        .chars()
        .filter(|character| !matches!(character, '\u{200e}' | '\u{200f}' | '\u{061c}'))
        .map(|character| digit_character(character).unwrap_or(character))
        .collect();
    let text = normalized.trim();
    if format != DateFormat::YearDayMonth
        && let Some(date) = parse_iso_date(text)
    {
        return Some(date);
    }
    if format == DateFormat::JapaneseEra
        && let Some((era, remainder)) = japanese_era_prefix(text)
    {
        let remainder = remainder.trim_start();
        let first_year = remainder.strip_prefix('元').map(|rest| format!("1{rest}"));
        let text = first_year.as_deref().unwrap_or(remainder);
        let year = text.split(|c: char| !c.is_ascii_digit()).next()?;
        let year: i32 = number(year)?;
        if year == 0 {
            return None;
        }
        let end_of_year = text.find(|c: char| !c.is_ascii_digit())?;
        let year = era.start.0.checked_add(year - 1)?;
        let date = parse_date_with_reference(
            &format!("{year}{}", &text[end_of_year..]),
            DateFormat::YearMonthDaySlash,
            None,
        )?;
        return (japanese_era(date).map(|actual| actual.start) == Some(era.start)).then_some(date);
    }
    let explicit_roc = (format == DateFormat::RepublicOfChina)
        .then(|| {
            text.strip_prefix("民國")
                .or_else(|| text.strip_prefix("民国"))
        })
        .flatten();
    let text = explicit_roc.unwrap_or(text);
    let offset = format.year_offset();
    let reference_year = if explicit_roc.is_some() {
        None
    } else {
        reference_year.and_then(|y| y.checked_add(offset))
    };
    if text
        .chars()
        .any(|c| c.is_alphabetic() && !matches!(c, '年' | '月' | '日' | '년' | '월' | '일'))
    {
        let language = match format {
            DateFormat::Localized(tag) => tag,
            DateFormat::German => "de",
            DateFormat::Russian => "ru",
            DateFormat::BuddhistDayMonthYear => "th",
            _ => return parse_english_date(text, reference_year, offset),
        };
        return lexicons()
            .get(language)?
            .parse(text, reference_year, offset);
    }
    let order = if format == DateFormat::Zulu && text.contains('/') {
        DateFormat::MonthDayYear.order()
    } else {
        format.order()
    };
    let mut fields = [0; 3];
    let compact = text.bytes().all(|byte| byte.is_ascii_digit()) && matches!(text.len(), 6 | 8);
    let parts: Vec<_> = if compact {
        let mut offset = 0;
        order
            .into_iter()
            .map(|field| {
                let width = if field == 0 && text.len() == 8 { 4 } else { 2 };
                let part = &text[offset..offset + width];
                offset += width;
                part
            })
            .collect()
    } else {
        text.split(|character: char| {
            matches!(
                character,
                '/' | '.' | '-' | '年' | '月' | '日' | '년' | '월' | '일'
            ) || character.is_whitespace()
        })
        .filter(|part| !part.is_empty())
        .collect()
    };
    let fields_in_order: Vec<_> = match parts.len() {
        3 => order.to_vec(),
        2 => {
            fields[0] = reference_year?;
            order.into_iter().filter(|field| *field != 0).collect()
        }
        _ => return None,
    };
    for (field, part) in fields_in_order.into_iter().zip(parts) {
        let value = if field == 0 {
            parse_year(part, reference_year)?
        } else {
            number(part)?
        };
        fields[field] = value;
    }
    if explicit_roc.is_some() && fields[0] < 1 {
        return None;
    }
    iso_date(
        fields[0].checked_sub(offset)?,
        fields[1].try_into().ok()?,
        fields[2].try_into().ok()?,
    )
}

fn parse_year(text: &str, reference_year: Option<i32>) -> Option<i32> {
    let year: i32 = number(text)?;
    if text.len() <= 2
        && let Some(reference) = reference_year
    {
        let upper = i64::from(reference) + 20;
        let year = upper - (upper - i64::from(year)).rem_euclid(100);
        return year.try_into().ok();
    }
    Some(year)
}

#[derive(serde::Deserialize)]
struct Lexicon {
    order: [usize; 3],
    separator: char,
    months: [Vec<String>; 12],
    ignore: Vec<String>,
}

fn lexicons() -> &'static std::collections::BTreeMap<String, Lexicon> {
    static DATA: std::sync::OnceLock<std::collections::BTreeMap<String, Lexicon>> =
        std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("lexicon.json")).expect("Gregorian date lexicon")
    })
}

fn date_words(text: &str) -> Vec<&str> {
    text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | '.' | '/' | '-' | '،' | '’' | '\'' | '॰' | '׳' | '״'
            )
    })
    .filter(|s| !s.is_empty())
    .collect()
}

impl Lexicon {
    fn parse(&self, text: &str, reference_year: Option<i32>, offset: i32) -> Option<Date> {
        let text = text.to_lowercase();
        let mut words = date_words(&text);
        let mut numbers = Vec::new();
        let mut month = None;
        while let Some(&word) = words.first() {
            if word.bytes().all(|b| b.is_ascii_digit()) {
                numbers.push(word);
            } else if let Some((index, length)) = self
                .months
                .iter()
                .enumerate()
                .flat_map(|(index, names)| {
                    names
                        .iter()
                        .map(move |name| (index, name.trim_end_matches('.'), date_words(name)))
                })
                .filter(|(_, raw, name)| {
                    !name.is_empty()
                        && (words.starts_with(name)
                            || (name.len() == 1
                                && *raw == name[0]
                                && name[0].chars().all(char::is_alphabetic)
                                && name[0].chars().count() >= 3
                                && word.strip_suffix(name[0]).is_some_and(|prefix| {
                                    self.ignore.iter().any(|literal| literal == prefix)
                                })))
                })
                .map(|(index, _, name)| (index, name.len()))
                .max_by_key(|(_, len)| *len)
            {
                if month.replace(index as u8 + 1).is_some() {
                    return None;
                }
                words.drain(..length);
                continue;
            } else if let Some(length) = self
                .ignore
                .iter()
                .map(|literal| date_words(literal))
                .filter(|literal| literal.len() == 1 && words.starts_with(literal))
                .map(|literal| literal.len())
                .max()
            {
                words.drain(..length);
                continue;
            } else if word.chars().count() >= 3 && word.chars().all(char::is_alphabetic) {
                let mut matches = self
                    .months
                    .iter()
                    .enumerate()
                    .filter(|(_, names)| names.iter().any(|name| name.starts_with(word)));
                let (index, _) = matches.next()?;
                if matches.next().is_some() || month.replace(index as u8 + 1).is_some() {
                    return None;
                }
            } else {
                return None;
            }
            words.remove(0);
        }
        let make_date = |year: &str, month, day: &str| {
            iso_date(
                parse_year(year, reference_year)?.checked_sub(offset)?,
                month,
                number(day)?,
            )
        };
        match (month, numbers.as_slice()) {
            (Some(m), [d]) => iso_date(reference_year?.checked_sub(offset)?, m, number(d)?),
            (Some(m), [a, b]) => {
                let (year, day) = if a.len() == 4 { (a, b) } else { (b, a) };
                make_date(year, m, day)
                    .or_else(|| (self.order[0] == 0).then(|| make_date(a, m, b)).flatten())
            }
            (None, [a, b, c]) => {
                let parts = [a, b, c];
                let [year, month, day] = [0, 1, 2].map(|field| {
                    parts[self.order.iter().position(|index| *index == field).unwrap()]
                });
                make_date(year, number(month)?, day)
            }
            _ => None,
        }
    }
}

fn parse_english_date(text: &str, reference_year: Option<i32>, offset: i32) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    const WEEKDAYS: [&str; 7] = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    let lowered = text.to_ascii_lowercase();
    let lowered = if offset == 543 {
        lowered.strip_suffix(" be").unwrap_or(&lowered)
    } else {
        &lowered
    };
    let mut month = None;
    let mut numbers = Vec::new();
    for (index, word) in lowered
        .split(|character: char| {
            character.is_whitespace() || matches!(character, ',' | '.' | '/' | '-')
        })
        .filter(|part| !part.is_empty())
        .enumerate()
    {
        if word.bytes().all(|byte| byte.is_ascii_digit()) {
            numbers.push(word);
        } else if index == 0 && word.len() >= 3 && WEEKDAYS.iter().any(|day| day.starts_with(word))
        {
            continue;
        } else if month.is_none() && word.len() >= 3 {
            month = Some(MONTHS.iter().position(|month| month.starts_with(word))? as u8 + 1);
        } else {
            return None;
        }
    }
    let (day, year) = match numbers.as_slice() {
        [day] => (number(day)?, reference_year?),
        [day, year] => (number(day)?, parse_year(year, reference_year)?),
        _ => return None,
    };
    iso_date(year.checked_sub(offset)?, month?, day)
}

struct JapaneseEra {
    name: &'static str,
    initial: &'static str,
    start: (i32, u8, u8),
}

const JAPANESE_ERAS: [JapaneseEra; 5] = [
    JapaneseEra {
        name: "令和",
        initial: "R",
        start: (2019, 5, 1),
    },
    JapaneseEra {
        name: "平成",
        initial: "H",
        start: (1989, 1, 8),
    },
    JapaneseEra {
        name: "昭和",
        initial: "S",
        start: (1926, 12, 25),
    },
    JapaneseEra {
        name: "大正",
        initial: "T",
        start: (1912, 7, 30),
    },
    JapaneseEra {
        name: "明治",
        initial: "M",
        start: (1868, 9, 8),
    },
];

fn japanese_era(date: Date) -> Option<&'static JapaneseEra> {
    let (year, month, day) = date.to_calendar_date();
    JAPANESE_ERAS
        .iter()
        .find(|era| (year, month.into(), day) >= era.start)
}

fn japanese_era_prefix(text: &str) -> Option<(&'static JapaneseEra, &str)> {
    JAPANESE_ERAS.iter().find_map(|era| {
        let remainder = text.strip_prefix(era.name).or_else(|| {
            text.get(..1)
                .filter(|initial| initial.eq_ignore_ascii_case(era.initial))
                .map(|_| &text[1..])
        })?;
        Some((era, remainder))
    })
}

/// Formats a Gregorian date using the specified field order.
pub fn format_date(date: Date, format: DateFormat) -> String {
    let fields = [
        if format == DateFormat::RepublicOfChina {
            (date.year() + format.year_offset()).to_string()
        } else {
            format!("{:04}", date.year() + format.year_offset())
        },
        format!("{:02}", u8::from(date.month())),
        format!("{:02}", date.day()),
    ];
    format.join_fields(fields.each_ref().map(String::as_str))
}

/// Formats two dates with an en dash between them.
pub fn format_date_range(start: Date, end: Date, format: DateFormat) -> String {
    if start == end {
        return format_date(start, format);
    }
    format!(
        "{} – {}",
        format_date(start, format),
        format_date(end, format)
    )
}

/// Width for a localized month or weekday name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DateNameWidth {
    /// Long name or label.
    Long,
    /// Abbreviated name.
    Short,
    /// Narrow name.
    Narrow,
}

/// Width for a localized weekday name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeekdayNameWidth {
    /// Long name or label.
    Long,
    /// Abbreviated name.
    Short,
    /// Narrow name.
    Narrow,
    /// Two graphemes when all seven abbreviations are distinct.
    TwoLetter,
}

/// Returns stand-alone month names in calendar order.
pub fn month_names(locale: &str, width: DateNameWidth) -> [String; 12] {
    super::labels::labels(locale).months[width as usize].clone()
}

/// Returns weekday names beginning at the supplied first weekday.
pub fn weekday_names(locale: &str, width: WeekdayNameWidth, first: Weekday) -> [String; 7] {
    use unicode_segmentation::UnicodeSegmentation;
    let width_index = match width {
        WeekdayNameWidth::Long => 0,
        WeekdayNameWidth::Short | WeekdayNameWidth::TwoLetter => 1,
        WeekdayNameWidth::Narrow => 2,
    };
    let days = &super::labels::labels(locale).days;
    let first = weekday_index(first);
    let names = std::array::from_fn(|i| days[width_index][(first + i) % 7].to_owned());
    if width != WeekdayNameWidth::TwoLetter {
        return names;
    }
    let shortened = names.each_ref().map(|name| {
        name.trim_end_matches('.')
            .graphemes(true)
            .take(2)
            .collect::<String>()
    });
    if shortened
        .iter()
        .enumerate()
        .any(|(i, name)| shortened[..i].contains(name))
    {
        names
    } else {
        shortened
    }
}

fn weekday_index(day: Weekday) -> usize {
    usize::from(day.number_days_from_sunday())
}

/// Fields to include in a date label or range.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DateLabelStyle {
    #[default]
    /// Full date with weekday.
    Full,
    /// Long name or label.
    Long,
    /// Date with an abbreviated month.
    Medium,
    /// Month and year only.
    MonthYear,
    /// Numeric day only.
    Day,
    /// Numeric month only.
    Month,
    /// Numeric year only.
    Year,
}

/// Formats a display label for a Gregorian civil date.
pub fn format_date_label(date: Date, locale: &str, style: DateLabelStyle) -> String {
    let locale = locale.to_ascii_lowercase();
    let format = DateFormat::for_locale(&locale);
    let (year, month, day) = date.to_calendar_date();
    let month_number = u8::from(month);
    let year = year + format.year_offset();
    use DateLabelStyle::*;
    match style {
        Day => return day.to_string(),
        Month => return month_number.to_string(),
        Year => return year.to_string(),
        _ => {}
    }
    if format == DateFormat::JapaneseEra
        && let Some(era) = japanese_era(date)
    {
        let era_year = year - era.start.0 + 1;
        let era_year = if era_year == 1 {
            "元".to_owned()
        } else {
            era_year.to_string()
        };
        return if style == MonthYear {
            format!("{}{era_year}年{month_number}月", era.name)
        } else {
            format!("{}{era_year}年{month_number}月{day}日", era.name)
        };
    }
    super::labels::render(date, None, &locale, style)
}

/// Formats a localized display range. Returns None if the endpoints are reversed.
pub fn format_date_range_label(
    start: Date,
    end: Date,
    locale: &str,
    style: DateLabelStyle,
) -> Option<String> {
    if start > end {
        return None;
    }
    let first = format_date_label(start, locale, style);
    let last = format_date_label(end, locale, style);
    if first == last {
        return Some(first);
    }
    if matches!(
        style,
        DateLabelStyle::Day | DateLabelStyle::Month | DateLabelStyle::Year
    ) || DateFormat::for_locale(locale) == DateFormat::JapaneseEra
    {
        return Some(format!("{first} – {last}"));
    }
    Some(super::labels::render(start, Some(end), locale, style))
}

/// Returns the first day in the date's month.
pub fn start_of_month(date: Date) -> Date {
    Date::from_calendar_date(date.year(), date.month(), 1).unwrap_or(date)
}

/// Returns the last day in the date's month.
pub fn end_of_month(date: Date) -> Date {
    Date::from_calendar_date(
        date.year(),
        date.month(),
        days_in_month(date.year(), date.month()),
    )
    .unwrap_or(date)
}

/// Checks whether two dates fall in the same year and month.
pub fn is_same_month(a: Date, b: Date) -> bool {
    a.year() == b.year() && a.month() == b.month()
}

/// Returns the weekday numbering used by Sunday-first grids, from zero through six.
pub fn weekday(date: Date) -> u8 {
    date.weekday().number_days_from_sunday()
}

/// Returns the number of days in a Gregorian month.
pub fn days_in_month(year: i32, month: Month) -> u8 {
    month.length(year)
}

/// Adds calendar months, clamping to the destination month and the ISO year limits.
/// Returns None for an input outside years 1 through 9999.
pub fn add_months(date: Date, months: i32) -> Option<Date> {
    if !(1..=9999).contains(&date.year()) {
        return None;
    }
    let index = (date.year() * 12 + i32::from(u8::from(date.month())) - 1).saturating_add(months);
    let year = index.div_euclid(12);
    if year < 1 {
        return iso_date(1, 1, 1);
    }
    if year > 9999 {
        return iso_date(9999, 12, 31);
    }
    let month = Month::try_from(index.rem_euclid(12) as u8 + 1).ok()?;
    iso_date(
        year,
        month.into(),
        date.day().min(days_in_month(year, month)),
    )
}

/// Adds calendar years, clamping February 29 when necessary.
pub fn add_years(date: Date, years: i32) -> Option<Date> {
    add_months(date, years.saturating_mul(12))
}

/// Adds days, clamping to the first and last ISO dates. An invalid input year returns None.
pub fn add_days(date: Date, days: i32) -> Option<Date> {
    let limits = iso_date(1, 1, 1)?..=iso_date(9999, 12, 31)?;
    if !limits.contains(&date) {
        return None;
    }
    Some(
        date.saturating_add(Duration::days(i64::from(days)))
            .clamp(*limits.start(), *limits.end()),
    )
}

/// Returns the signed number of days from start to end.
pub fn days_between(start: Date, end: Date) -> i64 {
    (end - start).whole_days()
}

/// Returns the first day of the week containing the date.
pub fn start_of_week(date: Date, first: Weekday) -> Option<Date> {
    let offset = (i32::from(date.weekday().number_days_from_monday())
        - i32::from(first.number_days_from_monday()))
    .rem_euclid(7);
    add_days(date, -offset)
}

/// Returns the last day of the week containing the date.
pub fn end_of_week(date: Date, first: Weekday) -> Option<Date> {
    add_days(start_of_week(date, first)?, 6)
}

/// Returns a locale's first weekday using its region or Unicode first-weekday override.
pub fn first_day_of_week(locale: &str) -> Weekday {
    use Weekday::*;
    let language_tag = locale.to_ascii_lowercase();
    if language_tag.split('-').any(|part| {
        part.is_empty() || part.len() > 8 || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }) {
        return Monday;
    }
    let mut parts = language_tag.split('-');
    let language = parts.next().unwrap_or_default();
    let mut region = None;
    let mut unicode = false;
    while let Some(part) = parts.next() {
        if part.len() == 1 {
            unicode = part == "u";
        } else if unicode && part == "fw" {
            match parts.next() {
                Some("mon") => return Monday,
                Some("tue") => return Tuesday,
                Some("wed") => return Wednesday,
                Some("thu") => return Thursday,
                Some("fri") => return Friday,
                Some("sat") => return Saturday,
                Some("sun") => return Sunday,
                _ => {}
            }
        } else if !unicode && region.is_none() && part.len() == 2 {
            region = Some(part);
        }
    }
    let region = region
        .unwrap_or(match language {
            "en" => "us",
            "ja" => "jp",
            "ko" => "kr",
            "ar" => "eg",
            "fa" => "ir",
            "pt" => "br",
            "hi" => "in",
            "he" => "il",
            "dv" => "mv",
            _ => "",
        })
        .to_ascii_uppercase();
    const SUNDAY: &str = "AG AS BD BR BS BT BW BZ CA CO DM DO ET GT GU HK HN ID IL IN IS JM JP KE KH KR LA MH MM MO MT MX MZ NI NP PA PE PH PK PR PT PY SA SG SV TH TT TW UM US VE VI WS YE ZA ZW";
    const SATURDAY: &str = "AF BH DJ DZ EG IQ IR JO KW LY OM QA SD SY";
    if SUNDAY
        .split_ascii_whitespace()
        .any(|candidate| candidate == region)
    {
        Sunday
    } else if SATURDAY
        .split_ascii_whitespace()
        .any(|candidate| candidate == region)
    {
        Saturday
    } else if region == "MV" {
        Friday
    } else {
        Monday
    }
}

/// Today's civil date in the system time zone. Uses UTC when the system
/// time zone cannot be determined.
pub fn today_date() -> Date {
    let now = time::OffsetDateTime::now_utc();
    civil_date(now, jiff::tz::TimeZone::system()).unwrap_or_else(|| now.date())
}

/// Today's civil date in an IANA zone, or None for an unknown zone.
pub fn today_in_zone(zone: &str) -> Option<Date> {
    date_in_zone(time::OffsetDateTime::now_utc(), zone)
}

/// Converts an instant using the time zone rules in effect at that instant.
/// Returns None for unknown zones or dates outside years 1 through 9999.
pub fn date_in_zone(instant: time::OffsetDateTime, zone: &str) -> Option<Date> {
    civil_date(instant, jiff::tz::TimeZone::get(zone).ok()?)
}

fn civil_date(instant: time::OffsetDateTime, zone: jiff::tz::TimeZone) -> Option<Date> {
    let local = jiff::Timestamp::from_second(instant.unix_timestamp())
        .ok()?
        .to_zoned(zone);
    iso_date(local.year().into(), local.month() as u8, local.day() as u8)
}

/// Returns today's date at the supplied fixed UTC offset.
pub fn today_at_offset(offset: UtcOffset) -> Date {
    date_at_offset(time::OffsetDateTime::now_utc(), offset)
}

/// Returns the civil date for a timestamp at the supplied fixed offset.
pub fn date_at_offset(instant: time::OffsetDateTime, offset: UtcOffset) -> Date {
    instant.to_offset(offset).date()
}

/// Returns the date clamped between optional inclusive bounds.
pub fn clamp_date(date: Date, bounds: crate::calendar::DateBounds) -> Date {
    bounds.clamp(date)
}

/// Builds a month grid using the SDK calendar's week and visibility options.
pub fn month_grid(
    date: Date,
    options: crate::calendar::GridOptions,
) -> Vec<[crate::calendar::CalendarCell; 7]> {
    crate::calendar::grid_weeks(date, options)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dates")))]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        parse_iso_date(text).unwrap()
    }

    #[test]
    fn iso_dates_and_civil_arithmetic() {
        assert_eq!(
            date("2026-10-16").to_calendar_date(),
            (2026, Month::October, 16)
        );
        assert_eq!(iso_date(33, 1, 5).unwrap().to_string(), "0033-01-05");
        assert_eq!(iso_date(2026, 2, 30), None);
        assert!(parse_iso_date("2028-02-29").is_some());
        for invalid in ["2026-02-29", "2026-13-01", "2026-1-16", "2026-10-16T00:00"] {
            assert_eq!(parse_iso_date(invalid), None);
        }
        assert_eq!(days_in_month(1900, Month::February), 28);
        assert_eq!(days_in_month(2000, Month::February), 29);
        assert_eq!(add_days(date("2026-10-31"), 1), Some(date("2026-11-01")));
        assert_eq!(add_days(date("2026-03-29"), -1), Some(date("2026-03-28")));
        assert_eq!(add_months(date("2026-01-31"), 1), Some(date("2026-02-28")));
        assert_eq!(add_months(date("0001-01-16"), -1), Some(date("0001-01-01")));
        assert_eq!(add_years(date("2028-02-29"), 1), Some(date("2029-02-28")));
        assert_eq!(add_years(date("9999-06-01"), 1), Some(date("9999-12-31")));
        assert_eq!(days_between(date("2026-03-01"), date("2026-04-01")), 31);
        assert_eq!(days_between(date("2026-10-20"), date("2026-10-16")), -4);
        assert_eq!(weekday(date("2026-10-16")), 5);
        assert_eq!(weekday(date("1969-12-31")), 3);
        assert_eq!(
            start_of_week(date("2026-10-16"), Weekday::Monday),
            Some(date("2026-10-12"))
        );
        assert_eq!(
            end_of_week(date("2026-10-16"), Weekday::Monday),
            Some(date("2026-10-18"))
        );
        assert_eq!(end_of_month(date("2026-02-10")), date("2026-02-28"));
        let day = date("2026-10-16");
        for (min, max, expected) in [
            (Some("2026-10-20"), None, "2026-10-20"),
            (None, Some("2026-10-01"), "2026-10-01"),
            (None, None, "2026-10-16"),
        ] {
            let bounds = crate::calendar::DateBounds {
                min: min.map(date),
                max: max.map(date),
            };
            assert_eq!(clamp_date(day, bounds), date(expected));
        }
    }

    #[test]
    fn month_grids_and_locale_week_start() {
        use crate::calendar::GridOptions;
        use Weekday::*;
        let weeks = month_grid(date("2026-10-16"), GridOptions::default());
        assert_eq!(weeks.len(), 6);
        assert_eq!(
            weeks[0].map(|cell| cell.date.unwrap().to_string()),
            [
                "2026-09-27",
                "2026-09-28",
                "2026-09-29",
                "2026-09-30",
                "2026-10-01",
                "2026-10-02",
                "2026-10-03",
            ]
        );
        assert_eq!(weeks[5][6].date, Some(date("2026-11-07")));
        let monday = GridOptions {
            week_start: Monday,
            ..Default::default()
        };
        assert_eq!(
            month_grid(date("2026-11-01"), monday)[0][0].date,
            Some(date("2026-10-26"))
        );
        let variable = GridOptions {
            fixed_weeks: false,
            ..Default::default()
        };
        for (input, rows) in [("2026-02-01", 4), ("2026-10-01", 5), ("2026-08-01", 6)] {
            assert_eq!(month_grid(date(input), variable).len(), rows);
        }
        for (locale, expected) in [
            ("en-US", Sunday),
            ("en-GB", Monday),
            ("de", Monday),
            ("pt-BR", Sunday),
            ("ar-EG", Saturday),
            ("en-US-u-fw-mon", Monday),
            ("de-u-fw-sun", Sunday),
            ("en-CA", Sunday),
            ("fr-FR", Monday),
            ("fa-IR", Saturday),
            ("dv-MV", Friday),
            ("ja", Sunday),
            ("not a locale!", Monday),
        ] {
            assert_eq!(first_day_of_week(locale), expected);
        }
    }

    #[test]
    fn localized_display_labels_and_ranges() {
        use DateLabelStyle::*;
        let day = date("2026-10-16");
        assert_eq!(
            format_date_label(day, "en-US", Full),
            "Friday, October 16, 2026"
        );
        assert_eq!(
            format_date_label(day, "de", Full),
            "Freitag, 16. Oktober 2026"
        );
        assert_eq!(format_date_label(day, "en-US", Day), "16");
        assert_eq!(format_date_label(date("0033-01-05"), "en-US", Year), "33");
        assert_eq!(format_date_label(day, "fa-IR", Month), "10");
        assert_eq!(format_date_label(day, "th-TH", Year), "2569");
        assert_eq!(
            format_date_label(day, "ja-JP-u-ca-japanese", Long),
            "令和8年10月16日"
        );
        assert_eq!(
            format_date_range_label(day, date("2026-10-20"), "en-US", Medium).as_deref(),
            Some("Oct 16 – 20, 2026")
        );
        let (start, end) = (date("2026-10-01"), date("2026-11-01"));
        assert_eq!(
            format_date_range_label(start, end, "en-US", MonthYear).as_deref(),
            Some("October – November 2026")
        );
        assert_eq!(
            format_date_range_label(start, end, "ru-RU", MonthYear).as_deref(),
            Some("октябрь 2026 г. – ноябрь 2026 г.")
        );
        assert_eq!(
            format_date_range_label(start, start, "en-US", Medium).as_deref(),
            Some("Oct 1, 2026")
        );
        assert_eq!(format_date_range_label(end, start, "en-US", Medium), None);
    }

    #[test]
    fn localized_month_and_weekday_names() {
        use Weekday::*;
        use WeekdayNameWidth::*;
        assert_eq!(month_names("en-US", DateNameWidth::Long)[9], "October");
        assert_eq!(month_names("ru", DateNameWidth::Long)[0], "январь");
        assert_eq!(month_names("en-US", DateNameWidth::Short).len(), 12);
        assert_eq!(
            weekday_names("en-US", Short, Sunday),
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        );
        assert_eq!(weekday_names("en-US", Long, Monday)[0], "Monday");
        assert_eq!(
            weekday_names("en-US", Narrow, Saturday),
            ["S", "S", "M", "T", "W", "T", "F"]
        );
        assert_eq!(
            weekday_names("en-US", TwoLetter, Sunday),
            ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
        );
        assert_eq!(weekday_names("de-DE", TwoLetter, Monday)[0], "Mo");
        assert_eq!(
            weekday_names("ar", TwoLetter, Sunday),
            weekday_names("ar", Short, Sunday)
        );
        for (short, two) in weekday_names("ml", Short, Sunday)
            .into_iter()
            .zip(weekday_names("ml", TwoLetter, Sunday))
        {
            assert!(short.starts_with(&two));
            assert!(!two.ends_with('്'));
        }
    }

    #[test]
    fn named_time_zones_resolve_the_offset_at_the_instant() {
        let instant = date("2026-10-16").with_hms(23, 30, 0).unwrap().assume_utc();
        for (zone, expected) in [
            ("UTC", "2026-10-16"),
            ("Asia/Tokyo", "2026-10-17"),
            ("America/Los_Angeles", "2026-10-16"),
        ] {
            assert_eq!(date_in_zone(instant, zone), Some(date(expected)));
        }
        for (day, expected) in [("2026-01-16", "2026-01-15"), ("2026-07-16", "2026-07-16")] {
            let morning = date(day).with_hms(7, 30, 0).unwrap().assume_utc();
            assert_eq!(
                date_in_zone(morning, "America/Los_Angeles"),
                Some(date(expected))
            );
        }
        assert_eq!(date_in_zone(instant, "Unknown/Zone"), None);
    }

    #[test]
    fn civil_date_at_fixed_offset() {
        let instant = date("2026-10-16").with_hms(23, 30, 0).unwrap().assume_utc();
        for (hours, expected) in [(0, "2026-10-16"), (9, "2026-10-17"), (-7, "2026-10-16")] {
            assert_eq!(
                date_at_offset(instant, UtcOffset::from_hms(hours, 0, 0).unwrap()),
                date(expected)
            );
        }
    }

    #[test]
    fn numeric_locale_order_and_reference_year() {
        let day = Some(date("2026-10-16"));
        for (locale, order, sep) in [
            ("en-US", [1, 2, 0], '/'),
            ("de", [2, 1, 0], '.'),
            ("ja", [0, 1, 2], '/'),
        ] {
            let format = DateFormat::for_locale(locale);
            assert_eq!(format.order(), order);
            assert_eq!(format.separator(), sep);
        }
        assert!(
            !format_date(date("2026-10-16"), DateFormat::for_locale("ar-EG"))
                .contains(['‎', '‏', '؜'])
        );
        for (locale, input) in [
            ("en-US", "10/16/2026"),
            ("de", "16.10.2026"),
            ("en-GB", "16/10/2026"),
            ("fr", "16 10 2026"),
            ("fr", "16-10-2026"),
            ("ja", "2026/10/16"),
            ("ja", "２０２６/１０/１６"),
            ("en-US", "１０/１６/２０２６"),
            ("en-US", "2026-10-16"),
            ("de", " 2026-10-16 "),
            ("en-US", "10162026"),
            ("de", "16102026"),
            ("de", "161026"),
            ("ar-EG", "١٦/١٠/٢٠٢٦"),
            ("en-US", "10/16/26"),
            ("en-US", "10/16"),
        ] {
            assert_eq!(
                parse_date_with_reference(input, DateFormat::for_locale(locale), Some(2026)),
                day,
                "{locale} {input}"
            );
        }
        for (input, expected) in [
            ("3/4/70", "1970-03-04"),
            ("3/4/46", "2046-03-04"),
            ("3/4/47", "1947-03-04"),
        ] {
            assert_eq!(
                parse_date_with_reference(input, DateFormat::MonthDayYear, Some(2026)),
                Some(date(expected))
            );
        }
        assert_eq!(
            parse_date_with_reference("16.10.", DateFormat::German, Some(2027)),
            Some(date("2027-10-16"))
        );
        for invalid in [
            "",
            "02/30/2026",
            "13/13/2026",
            "Octber 16",
            "tomorrow",
            "1/2/3/4",
            "2026",
        ] {
            assert_eq!(
                parse_date(invalid, DateFormat::MonthDayYear),
                None,
                "{invalid}"
            );
        }
    }

    #[test]
    fn pasted_date_styles_with_locale_specific_literals() {
        for (locale, input) in [
            ("sv", "16 oktober 2026"),
            ("th", "16 ตุลาคม 2569"),
            ("hi", "16 अक्टूबर 2026"),
            ("ga", "16 Deireadh Fómhair 2026"),
            ("he", "16 באוקטובר 2026"),
            ("ca", "16 d’octubre del 2026"),
            ("vi", "16 tháng 10, 2026"),
            ("da", "16. oktober 2026"),
            ("da", "fredag den 16. oktober 2026"),
        ] {
            assert_eq!(
                parse_date(input, DateFormat::for_locale(locale)),
                Some(date("2026-10-16")),
                "{locale} {input}"
            );
        }
        assert_eq!(
            parse_date("16 tháng 1, 2026", DateFormat::for_locale("vi")),
            Some(date("2026-01-16"))
        );
        for (locale, input) in [
            ("mg", "2026 Des 10"),
            ("ug", "2026 10-دېكابىر، پەيشەنبە"),
            ("cs", "10. 12. 2026"),
            ("fi", "10.12.2026"),
            ("bg", "10.12.2026 г."),
            ("ja", "2026/12/10"),
        ] {
            assert_eq!(
                parse_date(input, DateFormat::for_locale(locale)),
                Some(date("2026-12-10")),
                "{locale} {input}"
            );
        }
    }

    #[test]
    fn numeric_dates_round_trip_in_every_bundled_locale() {
        let day = date("2026-10-16");
        for locale in lexicons().keys() {
            let format = DateFormat::for_locale(locale);
            let label = format_date(day, format);
            assert_eq!(
                parse_date_with_reference(&label, format, Some(2026)),
                Some(day),
                "{locale} {label}"
            );
        }
    }

    #[test]
    fn named_eras_validate_transitions_and_leap_days() {
        let japanese = DateFormat::for_locale("ja-JP-u-ca-japanese");
        for (input, expected) in [
            ("令和元年5月1日", "2019-05-01"),
            ("H31/4/30", "2019-04-30"),
            ("R2/2/29", "2020-02-29"),
            ("令和8年10月16日", "2026-10-16"),
            ("2026/10/16", "2026-10-16"),
        ] {
            assert_eq!(parse_date(input, japanese), Some(date(expected)), "{input}");
        }
        for input in ["平成31年5月1日", "R1/4/30", "H0/1/1", "R1/2/29"] {
            assert_eq!(parse_date(input, japanese), None, "{input}");
        }
        assert_eq!(
            parse_date("民國113年2月29日", DateFormat::RepublicOfChina),
            Some(date("2024-02-29"))
        );
        assert_eq!(
            parse_date("民國前1年1月1日", DateFormat::RepublicOfChina),
            None
        );
        assert_eq!(
            parse_date("October 16, 2569", DateFormat::BuddhistMonthDayYear),
            Some(date("2026-10-16"))
        );
    }

    #[test]
    fn dates_read_numeric_patterns_and_reject_impossible_days() {
        let day = iso_date(2024, 2, 29).unwrap();
        assert_eq!(
            parse_date("２９.０２.２０２４", DateFormat::DayMonthYearDot),
            Some(day)
        );
        assert_eq!(parse_date("02292024", DateFormat::MonthDayYear), Some(day));
        assert_eq!(
            parse_date("2024-02-29", DateFormat::DayMonthYearDot),
            Some(day)
        );
        assert_eq!(parse_date("29/02/2025", DateFormat::DayMonthYear), None);
        assert_eq!(
            parse_date_with_reference("29/02", DateFormat::DayMonthYear, Some(2024)),
            Some(day)
        );
        assert_eq!(
            parse_date_with_reference("290224", DateFormat::DayMonthYear, Some(2026)),
            Some(day)
        );
    }

    #[test]
    fn localized_numeric_patterns_have_the_right_literals_and_hints() {
        assert_eq!(DateFormat::for_locale("en-US").placeholder(), "MM/DD/YYYY");
        assert_eq!(DateFormat::for_locale("de").placeholder(), "TT.MM.JJJJ");
        assert_eq!(DateFormat::for_locale("ru").placeholder(), "ДД.ММ.ГГГГ");
        assert_eq!(DateFormat::for_locale("ja-JP").placeholder(), "YYYY/MM/DD");
        let date = iso_date(2026, 10, 16);
        assert_eq!(
            parse_date("2026년 10월 16일", DateFormat::for_locale("ko")),
            date
        );
        assert_eq!(
            format_date(date.unwrap(), DateFormat::for_locale("ko")),
            "2026. 10. 16."
        );
    }

    #[test]
    fn locale_order_can_override_iso_and_accept_zulu_short_dates() {
        let kyrgyz = DateFormat::for_locale("ky-KG");
        let zulu = DateFormat::for_locale("zu-ZA");
        let day = iso_date(2026, 1, 5);
        assert_eq!(parse_date("2026-05-01", kyrgyz), day);
        assert_eq!(
            parse_date("2026-05-01", DateFormat::MonthDayYear),
            iso_date(2026, 5, 1)
        );
        assert_eq!(parse_date_with_reference("1/5/26", zulu, Some(2026)), day);
        assert_eq!(parse_date("2026-01-05", zulu), day);
    }

    #[test]
    fn pasted_weekday_labels_keep_the_named_month() {
        assert_eq!(
            parse_date("Friday, October 16, 2026", DateFormat::MonthDayYear),
            iso_date(2026, 10, 16)
        );
        assert_eq!(
            parse_date("Octber 16, 2026", DateFormat::MonthDayYear),
            None
        );
    }

    #[test]
    fn locale_calendar_years_are_converted_once() {
        let date = iso_date(2026, 10, 16).unwrap();
        for (tag, text) in [
            ("th-TH", "16/10/2569"),
            ("th-TH", "16/10/69"),
            ("th-TH", "16/10"),
            ("th-TH", "16 ตุลาคม 2569"),
            ("th-TH", "2026-10-16"),
            ("en-US-u-ca-buddhist", "10/16/2569"),
            ("zh-TW-u-ca-roc", "115/10/16"),
            ("ja-JP-u-ca-japanese", "2026/10/16"),
        ] {
            let format = DateFormat::for_locale(tag);
            assert_eq!(
                parse_date_with_reference(text, format, Some(2026)),
                Some(date),
                "{tag} {text}"
            );
            assert_eq!(parse_date(&format_date(date, format), format), Some(date));
        }
    }

    #[test]
    fn localized_month_names_weekdays_and_connectors() {
        for (tag, text, month) in [
            ("ru", "16 января 2026", 1),
            ("fr", "16 oct. 2026", 10),
            ("es", "16 de octubre de 2026", 10),
            ("da", "fredag den 16. oktober 2026", 10),
            ("vi", "16 tháng 1, 2026", 1),
            ("ga", "16 Deireadh Fómhair 2026", 10),
            ("ja", "2026年10月16日", 10),
            ("ko", "2026년 10월 16일", 10),
            ("en-US", "October 16, 2026", 10),
            ("en-US", "Oct 16 2026", 10),
        ] {
            assert_eq!(
                parse_date(text, DateFormat::for_locale(tag)),
                iso_date(2026, month, 16),
                "{tag} {text}"
            );
        }
        assert_eq!(
            parse_date_with_reference("octo 16", DateFormat::MonthDayYear, Some(2026)),
            iso_date(2026, 10, 16)
        );
        assert_eq!(
            parse_date("16 de octubre de 2026", DateFormat::for_locale("ru")),
            None
        );
    }

    #[test]
    fn week_end_counts_from_the_clamped_start() {
        let first_day = iso_date(1, 1, 1).unwrap();
        assert_eq!(start_of_week(first_day, Weekday::Sunday), Some(first_day));
        assert_eq!(end_of_week(first_day, Weekday::Sunday), iso_date(1, 1, 7));
    }

    #[test]
    fn arithmetic_and_week_locale_handle_edges() {
        let february = iso_date(2024, 2, 29).unwrap();
        assert_eq!(
            add_months(iso_date(2024, 1, 31).unwrap(), 1),
            Some(february)
        );
        assert_eq!(add_years(february, 1), iso_date(2025, 2, 28));
        assert_eq!(
            add_days(iso_date(9999, 12, 31).unwrap(), 1),
            iso_date(9999, 12, 31)
        );
        assert_eq!(first_day_of_week("fr-CA"), Weekday::Sunday);
        assert_eq!(first_day_of_week("en-US-u-fw-thu"), Weekday::Thursday);
    }
}
