//! Gregorian date parsing, formatting and arithmetic for the date controls.

use time::{Date, Month};

/// Order and separator used when presenting or reading a numeric date.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum DateFormat {
    /// Month/day/year.
    #[default]
    MonthDayYear,
    /// Day/month/year.
    DayMonthYear,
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
    #[must_use]
    pub(crate) fn for_locale(locale: &str) -> Self {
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

    pub(crate) fn year_offset(self) -> i32 {
        match self {
            Self::BuddhistDayMonthYear | Self::BuddhistMonthDayYear => 543,
            Self::RepublicOfChina => -1911,
            _ => 0,
        }
    }

    pub(crate) fn order(self) -> [usize; 3] {
        match self {
            Self::MonthDayYear | Self::BuddhistMonthDayYear => [1, 2, 0],
            Self::BuddhistDayMonthYear => [2, 1, 0],
            Self::RepublicOfChina => [0, 1, 2],
            Self::DayMonthYear | Self::German | Self::Russian => [2, 1, 0],
            Self::YearMonthDay
            | Self::YearMonthDaySlash
            | Self::JapaneseEra
            | Self::Korean
            | Self::Zulu => [0, 1, 2],
            Self::YearDayMonth => [0, 2, 1],
            Self::Localized(tag) => lexicons().get(tag).map_or([2, 1, 0], |lex| lex.order),
        }
    }
}

#[cfg(all(
    test,
    any(not(sdk_focus), sdk_focus = "date_input", sdk_focus = "dates")
))]
impl DateFormat {
    /// Returns the separator between the three fields.
    #[must_use]
    fn separator(self) -> char {
        match self {
            Self::German | Self::Russian | Self::Korean => '.',
            Self::YearMonthDay | Self::YearDayMonth | Self::Zulu => '-',
            Self::Localized(tag) => lexicons().get(tag).map_or('/', |lex| lex.separator),
            _ => '/',
        }
    }

    pub(crate) fn literal(self) -> String {
        if self == Self::Korean {
            ". ".into()
        } else {
            self.separator().to_string()
        }
    }

    pub(crate) fn date_field_hints(self) -> [&'static str; 3] {
        match self {
            Self::German => ["JJJJ", "MM", "TT"],
            Self::Russian => ["ГГГГ", "ММ", "ДД"],
            _ => ["YYYY", "MM", "DD"],
        }
    }
}

/// Creates a `time::Date` in the ISO year range of 1 through 9999.
pub(crate) fn civil_date(year: i32, month: u8, day: u8) -> Option<Date> {
    if !(1..=9999).contains(&year) {
        return None;
    }
    Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
}

/// Parses a canonical ISO date into a `time::Date`.
pub(crate) fn parse_iso_date(text: &str) -> Option<Date> {
    let parts = crate::date::date_parts(text)?;
    civil_date(parts.year, parts.month as u8, parts.day as u8)
}

/// Today's civil date in the runtime's time zone.
pub(crate) fn today() -> Date {
    parse_iso_date(&crate::date::today_date(None)).expect("today is an ISO date")
}

pub(crate) fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

pub(crate) fn digit_character(character: char) -> Option<char> {
    const ZEROES: [char; 7] = ['0', '０', '٠', '۰', '०', '০', '๐'];
    ZEROES.into_iter().find_map(|zero| {
        let digit = (character as u32).checked_sub(zero as u32)?;
        char::from_digit(digit, 10)
    })
}

/// Parses numeric dates, using the reference year for omitted or short years.
pub(crate) fn parse_date_with_reference(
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
    civil_date(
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
    #[cfg(all(
        test,
        any(not(sdk_focus), sdk_focus = "date_input", sdk_focus = "dates")
    ))]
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
            civil_date(
                parse_year(year, reference_year)?.checked_sub(offset)?,
                month,
                number(day)?,
            )
        };
        match (month, numbers.as_slice()) {
            (Some(m), [d]) => civil_date(reference_year?.checked_sub(offset)?, m, number(d)?),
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
    civil_date(year.checked_sub(offset)?, month?, day)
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

/// Formats a Gregorian date in numbers, in the format's field order.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dates")))]
fn format_numeric_date(date: Date, format: DateFormat) -> String {
    let fields = [
        if format == DateFormat::RepublicOfChina {
            (date.year() + format.year_offset()).to_string()
        } else {
            format!("{:04}", date.year() + format.year_offset())
        },
        format!("{:02}", u8::from(date.month())),
        format!("{:02}", date.day()),
    ];
    join_fields(format, fields.each_ref().map(String::as_str))
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dates")))]
fn join_fields(format: DateFormat, fields: [&str; 3]) -> String {
    let mut text = format
        .order()
        .map(|index| fields[index])
        .join(&format.literal());
    if format == DateFormat::Korean {
        text.push('.');
    }
    text
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dates")))]
mod tests {
    use super::*;

    fn parse_date(text: &str, format: DateFormat) -> Option<Date> {
        parse_date_with_reference(text, format, Some(today().year()))
    }

    fn placeholder(locale: &str) -> String {
        let format = DateFormat::for_locale(locale);
        join_fields(format, format.date_field_hints())
    }

    fn date(text: &str) -> Date {
        parse_iso_date(text).unwrap()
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
            !format_numeric_date(date("2026-10-16"), DateFormat::for_locale("ar-EG"))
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
            let label = format_numeric_date(day, format);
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
        let day = civil_date(2024, 2, 29).unwrap();
        assert_eq!(
            parse_date("２９.０２.２０２４", DateFormat::German),
            Some(day)
        );
        assert_eq!(parse_date("02292024", DateFormat::MonthDayYear), Some(day));
        assert_eq!(parse_date("2024-02-29", DateFormat::German), Some(day));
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
        assert_eq!(placeholder("en-US"), "MM/DD/YYYY");
        assert_eq!(placeholder("de"), "TT.MM.JJJJ");
        assert_eq!(placeholder("ru"), "ДД.ММ.ГГГГ");
        assert_eq!(placeholder("ja-JP"), "YYYY/MM/DD");
        let date = civil_date(2026, 10, 16);
        assert_eq!(
            parse_date("2026년 10월 16일", DateFormat::for_locale("ko")),
            date
        );
        assert_eq!(
            format_numeric_date(date.unwrap(), DateFormat::for_locale("ko")),
            "2026. 10. 16."
        );
    }

    #[test]
    fn locale_order_can_override_iso_and_accept_zulu_short_dates() {
        let kyrgyz = DateFormat::for_locale("ky-KG");
        let zulu = DateFormat::for_locale("zu-ZA");
        let day = civil_date(2026, 1, 5);
        assert_eq!(parse_date("2026-05-01", kyrgyz), day);
        assert_eq!(
            parse_date("2026-05-01", DateFormat::MonthDayYear),
            civil_date(2026, 5, 1)
        );
        assert_eq!(parse_date_with_reference("1/5/26", zulu, Some(2026)), day);
        assert_eq!(parse_date("2026-01-05", zulu), day);
    }

    #[test]
    fn pasted_weekday_labels_keep_the_named_month() {
        assert_eq!(
            parse_date("Friday, October 16, 2026", DateFormat::MonthDayYear),
            civil_date(2026, 10, 16)
        );
        assert_eq!(
            parse_date("Octber 16, 2026", DateFormat::MonthDayYear),
            None
        );
    }

    #[test]
    fn locale_calendar_years_are_converted_once() {
        let date = civil_date(2026, 10, 16).unwrap();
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
            assert_eq!(
                parse_date(&format_numeric_date(date, format), format),
                Some(date)
            );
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
                civil_date(2026, month, 16),
                "{tag} {text}"
            );
        }
        assert_eq!(
            parse_date_with_reference("octo 16", DateFormat::MonthDayYear, Some(2026)),
            civil_date(2026, 10, 16)
        );
        assert_eq!(
            parse_date("16 de octubre de 2026", DateFormat::for_locale("ru")),
            None
        );
    }
}
