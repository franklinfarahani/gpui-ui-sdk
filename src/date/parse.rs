// Reading a date someone typed, in the order their locale writes dates. The
// order, separators and month names all come from `Intl`'s data, so
// "16.10.2026" is October 16 in German, "10/16/2026" is in American English,
// and "16 oct 2026" works in French and English alike.

use super::{
    DateParts, ISODate,
    format::{date_formatter, month_names, weekday_names},
    intl::{
        DateStyle, DateTimeFormatOptions, DateTimeFormatPart, DateTimeFormatPartTypes, MonthFormat,
        NameWidth, NumericFormat, WeekdayWidth, date_field_name, number_digits,
        to_locale_lower_case, to_locale_upper_case,
    },
    plain_date::{date_parts, iso_date},
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock},
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// A date field's part, in the order a locale writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateField {
    /// `"year"`.
    #[doc(alias = "year")]
    Year,
    /// `"month"`.
    #[doc(alias = "month")]
    Month,
    /// `"day"`.
    #[doc(alias = "day")]
    Day,
}

impl DateField {
    // The field's name, as `Intl` types its part.
    fn as_str(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Month => "month",
            Self::Day => "day",
        }
    }

    fn of(r#type: DateTimeFormatPartTypes) -> Option<Self> {
        match r#type {
            DateTimeFormatPartTypes::Year => Some(Self::Year),
            DateTimeFormatPartTypes::Month => Some(Self::Month),
            DateTimeFormatPartTypes::Day => Some(Self::Day),
            _ => None,
        }
    }
}

/// How a locale writes a date in numbers, from `date_pattern`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatePattern {
    /// The fields in the locale's order, like `[Month, Day, Year]` in American English.
    pub fields: Vec<DateField>,
    /// What goes between the fields, like `"/"` or `"."`.
    pub separator: String,
    /// A placeholder for an empty field, like `"MM/DD/YYYY"`, `"TT.MM.JJJJ"` in German or `"ДД.ММ.ГГГГ"` in Russian.
    pub placeholder: String,
    /// December 31 of this year in the locale's numeric form, like `"12/31/2026"`, for a hint that shows the order.
    pub example: String,
}

/// The options of `parse_date`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParseDateOptions {
    /// The date whose year a date typed without one takes. Today's by default.
    pub reference_date: Option<ISODate>,
}

// Marks that set text direction, which right-to-left locales put around
// separators. They're invisible, so neither a hint nor a parser should keep them.
fn strip_direction_marks(text: &str) -> String {
    text.replace(['\u{200E}', '\u{200F}', '\u{061C}'], "")
}

const NUMERIC_DATE: DateTimeFormatOptions = DateTimeFormatOptions {
    era: None,
    hour: None,
    minute: None,
    second: None,
    hour12: None,
    weekday: None,
    year: Some(NumericFormat::Numeric),
    month: Some(MonthFormat::TwoDigit),
    day: Some(NumericFormat::TwoDigit),
    date_style: None,
    time_style: None,
    calendar: None,
    numbering_system: None,
};

fn style(date_style: DateStyle) -> DateTimeFormatOptions {
    DateTimeFormatOptions {
        date_style: Some(date_style),
        ..Default::default()
    }
}

fn utc(year: i32, month: i32, day: i32) -> DateParts {
    DateParts { year, month, day }
}

type Cache<T> = OnceLock<Mutex<HashMap<String, T>>>;

fn cached<T: Clone + Send + 'static>(
    cache: &'static Cache<T>,
    locale: Option<&str>,
    read: impl FnOnce() -> T,
) -> T {
    let key = locale.unwrap_or_default().to_owned();
    let map = cache.get_or_init(Default::default);
    if let Some(value) = map.lock().ok().and_then(|map| map.get(&key).cloned()) {
        return value;
    }
    let value = read();
    if let Ok(mut map) = map.lock() {
        map.insert(key, value.clone());
    }
    value
}

/// How a locale writes a date in numbers: its field order, separator, a placeholder and an example.
#[doc(alias = "datePattern")]
#[must_use]
pub fn date_pattern(locale: Option<&str>) -> DatePattern {
    static PATTERNS: Cache<DatePattern> = OnceLock::new();
    cached(&PATTERNS, locale, || read_pattern(locale))
}

fn read_pattern(locale: Option<&str>) -> DatePattern {
    let year = jiff::Zoned::now().year().into();
    let parts = date_formatter(locale, &NUMERIC_DATE).format_to_parts(utc(year, 12, 31));
    let names = field_names(locale);
    let mut fields = Vec::new();
    let mut separator = String::new();
    let mut placeholder = String::new();
    for part in &parts {
        let value = strip_direction_marks(&part.value);
        if let Some(field) = DateField::of(part.r#type) {
            fields.push(field);
            let letter = &names[field as usize];
            placeholder += &letter.repeat(if field == DateField::Year { 4 } else { 2 });
        } else {
            if fields.len() == 1 && separator.is_empty() {
                separator = value.clone();
            }
            placeholder += &value;
        }
    }
    let example = parts
        .iter()
        .map(|part| strip_direction_marks(&part.value))
        .collect();
    DatePattern {
        fields,
        separator,
        placeholder,
        example,
    }
}

// The letter each field's placeholder repeats: the first letter of its name in
// the locale when the script has capitals ("T" for Tag, "J" for Jahr), else
// the English one.
fn field_names(locale: Option<&str>) -> [String; 3] {
    let letter = |field: DateField, fallback: &str| {
        let first = date_field_name(locale, field.as_str())
            .and_then(|name| name.chars().next())
            .map(|first| to_locale_upper_case(&first.to_string(), locale));
        match first {
            Some(first) if first != to_locale_lower_case(&first, locale) => first,
            _ => fallback.to_owned(),
        }
    };
    [
        letter(DateField::Year, "Y"),
        letter(DateField::Month, "M"),
        letter(DateField::Day, "D"),
    ]
}

fn is_letter_or_mark(c: char) -> bool {
    (c.is_alphabetic() && !c.is_numeric()) || is_combining_mark(c)
}

/// The ISO date in text someone typed, or None when it isn't a real date.
/// It reads the locale's order with any separator ("16.10.2026", "16/10/26",
/// "16 10 2026"), digits alone ("16102026"), month names ("16 Oct 2026",
/// "October 16"), the locale's own digits, and ISO dates. A missing year is
/// `reference_date`'s, today's by default. Years read in the locale's calendar,
/// like Buddhist years in Thai, or in a named era, like Japanese "R8/10/16". A
/// month the short date writes in letters, like Hawaiian "5/i/26", reads too.
/// A two-digit year lands in the hundred years that end 20 years after the
/// reference year: "26" is 2026 and "70" is 1970 in 2026.
#[doc(alias = "parseDate")]
#[must_use]
pub fn parse_date(text: &str, locale: Option<&str>, options: ParseDateOptions) -> Option<ISODate> {
    let normalized = to_latin_digits(strip_direction_marks(text).trim(), locale);
    if normalized.is_empty() {
        return None;
    }
    let DatePattern {
        fields, separator, ..
    } = date_pattern(locale);
    // Kyrgyz writes numeric dates year, day, month with dashes, so there a
    // "yyyy-mm-dd" shape is the locale's own and not ISO.
    if !(separator == "-"
        && fields.first() == Some(&DateField::Year)
        && fields.get(1) != Some(&DateField::Month))
        && date_parts(normalized.as_str()).is_some()
    {
        return Some(normalized);
    }
    let reference_year = options
        .reference_date
        .as_deref()
        .and_then(|date| {
            date.chars()
                .take(4)
                .collect::<String>()
                .trim()
                .parse::<i64>()
                .ok()
        })
        .filter(|year| *year != 0)
        .unwrap_or_else(|| jiff::Zoned::now().year().into());

    let mut named_month: Option<i64> = None;
    let mut words = to_locale_lower_case(&normalized, locale);
    let Eras { named, first } = eras(locale).as_ref().clone();
    for (name, _) in &named {
        for word in &first {
            words = words.replace(&format!("{name}{word}"), &format!("{name}1"));
        }
    }
    let era = named
        .iter()
        .find(|(name, _)| word_index(&words, name, true).is_some())
        .cloned();
    if let Some((name, _)) = &era {
        let at = word_index(&words, name, true).unwrap_or(0);
        words = format!("{} {}", &words[..at], &words[at + name.len()..]);
    }
    // Names with a space, apostrophe or number in them, like Irish "deireadh
    // fómhair" or Vietnamese "tháng 10", are found before the text splits.
    for (name, month) in &months(locale).spaced {
        if let Some(at) = word_index(&words, name, false) {
            named_month = Some(*month);
            words = format!("{} {}", &words[..at], &words[at + name.len()..]);
            break;
        }
    }
    let mut numbers: Vec<String> = Vec::new();
    for token in tokens(&words) {
        if token.bytes().all(|b| b.is_ascii_digit()) {
            numbers.push(token);
            continue;
        }
        let month = month_from_name(&token, locale);
        if month.is_some() && named_month.is_none() {
            named_month = month;
        } else if !is_pattern_word(&token, locale) {
            return None;
        }
    }

    let mut values: HashMap<DateField, String> = HashMap::new();
    if let Some(named_month) = named_month {
        if numbers.len() > 2 || numbers.is_empty() {
            return None;
        }
        // With one number beside the name, it's the day: "October 16". Two read
        // in the long date's order, then the numeric one, like Malagasy "2026 Okt 16".
        let orders = if numbers.len() == 1 {
            vec![vec![DateField::Day]]
        } else {
            vec![named_order(locale), fields]
        };
        for order in orders {
            let mut named = HashMap::from([(DateField::Month, named_month.to_string())]);
            for (index, field) in order
                .into_iter()
                .filter(|field| *field != DateField::Month)
                .enumerate()
            {
                if let Some(number) = numbers.get(index) {
                    named.insert(field, number.clone());
                }
            }
            if let Some(date) = date_of(&named, locale, reference_year, era.as_ref()) {
                return Some(date);
            }
        }
        return None;
    } else if numbers.len() == 1 {
        let digits = &numbers[0];
        if digits.len() != 8 && digits.len() != 6 {
            return None;
        }
        let year_length = digits.len() - 4;
        let mut offset = 0;
        for field in &fields {
            let length = if *field == DateField::Year {
                year_length
            } else {
                2
            };
            let end = (offset + length).min(digits.len());
            values.insert(*field, digits[offset.min(end)..end].to_owned());
            offset += length;
        }
    } else if numbers.len() == 2 || numbers.len() == 3 {
        // Zulu writes "2026-10-16" in numbers but "10/16/26" short, so a date
        // typed with the short date's separator reads in the short date's order.
        let short = short_pattern(locale);
        let typed = typed_separator(&normalized);
        let all = if typed.as_deref() == Some(short.separator.as_str())
            && short.separator != separator.trim()
        {
            short.fields
        } else {
            fields
        };
        let order: Vec<DateField> = if numbers.len() == 3 {
            all
        } else {
            all.into_iter()
                .filter(|field| *field != DateField::Year)
                .collect()
        };
        for (field, number) in order.into_iter().zip(&numbers) {
            values.insert(field, number.clone());
        }
    } else {
        return None;
    }

    date_of(&values, locale, reference_year, era.as_ref())
}

// `\p{N}+|[\p{L}\p{M}]+`, the runs of numbers and of letters in the text.
fn tokens(text: &str) -> Vec<String> {
    let mut tokens: Vec<(bool, String)> = Vec::new();
    for c in text.chars() {
        let kind = if c.is_numeric() {
            true
        } else if is_letter_or_mark(c) {
            false
        } else {
            tokens.push((false, String::new()));
            continue;
        };
        match tokens.last_mut() {
            Some((last, token)) if *last == kind && !token.is_empty() => token.push(c),
            _ => tokens.push((kind, c.to_string())),
        }
    }
    tokens
        .into_iter()
        .map(|(_, token)| token)
        .filter(|token| !token.is_empty())
        .collect()
}

// `/\d(\D+)\d/`, trimmed: what a typed date puts between its first two numbers.
fn typed_separator(text: &str) -> Option<String> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = &text[start + 1..];
    let gap = rest.find(|c: char| !c.is_ascii_digit())?;
    let after = &rest[gap..];
    let end = after.find(|c: char| c.is_ascii_digit())?;
    Some(after[..end].trim().to_owned())
}

fn number(text: Option<&String>) -> Option<i64> {
    text?.parse().ok()
}

fn date_of(
    values: &HashMap<DateField, String>,
    locale: Option<&str>,
    reference_year: i64,
    era: Option<&Era>,
) -> Option<ISODate> {
    let month = i32::try_from(number(values.get(&DateField::Month))?).ok()?;
    let day = i32::try_from(number(values.get(&DateField::Day))?).ok()?;
    if let Some((name, offset)) = era {
        let year = number(values.get(&DateField::Year))?.checked_add(i64::from(*offset))?;
        let date = iso_date(i32::try_from(year).ok()?, month, day)?;
        // "平成31年5月1日" names a day after its era ended.
        return era_names_of(&date, locale).contains(name).then_some(date);
    }
    let offset = year_offset(locale);
    let year = match values.get(&DateField::Year) {
        None => reference_year,
        Some(text) => full_year(text, reference_year + offset)? - offset,
    };
    iso_date(i32::try_from(year).ok()?, month, day)
}

// An era's name as a locale writes it in dates, and how many years its first
// year is after year 0, like 2018 for Japanese "令和" and "R".
type Era = (String, i32);

#[derive(Clone, Default)]
struct Eras {
    named: Vec<Era>,
    first: Vec<String>,
}

fn era_styles() -> [DateTimeFormatOptions; 3] {
    [
        NUMERIC_DATE,
        style(DateStyle::Short),
        style(DateStyle::Long),
    ]
}

// A locale's eras, and the words it writes an era's first year with, like Japanese "元".
fn eras(locale: Option<&str>) -> Arc<Eras> {
    static ERA_LISTS: Cache<Arc<Eras>> = OnceLock::new();
    cached(&ERA_LISTS, locale, || Arc::new(read_eras(locale)))
}

fn read_eras(locale: Option<&str>) -> Eras {
    if era_names_of("2026-10-16", locale).is_empty() {
        return Eras::default();
    }
    let mut offsets: Vec<(String, i32)> = Vec::new();
    let mut counting = HashSet::new();
    let mut first: Vec<String> = Vec::new();
    for year in 1868..=2100 {
        for style in era_styles() {
            let parts = date_formatter(locale, &style).format_to_parts(utc(year, 7, 1));
            let name = parts
                .iter()
                .find(|part| part.r#type == DateTimeFormatPartTypes::Era);
            let written = parts
                .iter()
                .find(|part| part.r#type == DateTimeFormatPartTypes::Year);
            let (Some(name), Some(written)) = (name, written) else {
                continue;
            };
            let era = to_locale_lower_case(&strip_direction_marks(&name.value), locale);
            let Ok(shown) = to_latin_digits(&written.value, locale)
                .trim()
                .parse::<i32>()
            else {
                let word = to_locale_lower_case(&written.value, locale);
                if !first.contains(&word) {
                    first.push(word);
                }
                continue;
            };
            let offset = year - shown;
            // An era that counts down, like "民國前", has no one offset.
            match offsets.iter_mut().find(|(name, _)| *name == era) {
                Some(entry) => {
                    if entry.1 != offset {
                        counting.insert(era);
                    }
                    entry.1 = offset;
                }
                None => offsets.push((era, offset)),
            }
        }
    }
    let mut named: Vec<Era> = offsets
        .into_iter()
        .filter(|(name, _)| !counting.contains(name))
        .collect();
    named.sort_by_key(|(name, _)| std::cmp::Reverse(name.encode_utf16().count()));
    Eras { named, first }
}

fn era_names_of(date: &str, locale: Option<&str>) -> Vec<String> {
    let parts = super::plain_date::parts_of(date);
    era_styles()
        .iter()
        .flat_map(|style| date_formatter(locale, style).format_to_parts(parts))
        .filter(|part| part.r#type == DateTimeFormatPartTypes::Era)
        .map(|part| to_locale_lower_case(&strip_direction_marks(&part.value), locale))
        .collect()
}

// How far the years a locale writes are from Gregorian years, like 543 for
// the Buddhist years of Thai. Japanese years restart with each era, so they read as Gregorian.
fn year_offset(locale: Option<&str>) -> i64 {
    static YEAR_OFFSETS: Cache<i64> = OnceLock::new();
    cached(&YEAR_OFFSETS, locale, || read_year_offset(locale))
}

fn read_year_offset(locale: Option<&str>) -> i64 {
    let formatter = date_formatter(locale, &NUMERIC_DATE);
    let parts = formatter.format_to_parts(utc(2026, 12, 31));
    let year = parts
        .iter()
        .find(|part| part.r#type == DateTimeFormatPartTypes::Year)
        .and_then(|part| {
            to_latin_digits(&part.value, locale)
                .trim()
                .parse::<i64>()
                .ok()
        })
        .unwrap_or(0);
    if year == 0 || formatter.resolved_options().calendar == "japanese" {
        return 0;
    }
    year - 2026
}

fn full_year(text: &str, reference_year: i64) -> Option<i64> {
    let year: i64 = text.parse().ok()?;
    if text.len() > 2 {
        return Some(year);
    }
    // The century that puts a two-digit year 80 years before to 20 after the reference.
    let century = (reference_year + 20).div_euclid(100) * 100;
    Some(if century + year > reference_year + 20 {
        century - 100 + year
    } else {
        century + year
    })
}

#[derive(Clone)]
struct FieldOrders {
    named: Vec<DateField>,
    short: DatePattern,
}

fn field_orders_of(locale: Option<&str>) -> FieldOrders {
    static FIELD_ORDERS: Cache<FieldOrders> = OnceLock::new();
    cached(&FIELD_ORDERS, locale, || {
        let fields_of = |options: &DateTimeFormatOptions| -> Vec<DateField> {
            date_formatter(locale, options)
                .format_to_parts(utc(2026, 10, 16))
                .iter()
                .filter_map(|part| DateField::of(part.r#type))
                .collect()
        };
        let short_parts =
            date_formatter(locale, &style(DateStyle::Short)).format_to_parts(utc(2026, 10, 16));
        let first_field = short_parts
            .iter()
            .position(|part| DateField::of(part.r#type).is_some());
        let separator = first_field
            .and_then(|index| short_parts.get(index + 1))
            .map(|part| strip_direction_marks(&part.value).trim().to_owned())
            .unwrap_or_default();
        FieldOrders {
            named: fields_of(&DateTimeFormatOptions {
                year: Some(NumericFormat::Numeric),
                month: Some(MonthFormat::Long),
                day: Some(NumericFormat::Numeric),
                ..Default::default()
            }),
            short: DatePattern {
                fields: fields_of(&style(DateStyle::Short)),
                separator,
                ..date_pattern(locale)
            },
        }
    })
}

// The order a date with a month name writes its numbers in, like Swedish
// "16 oktober 2026", though its numeric dates go year first.
fn named_order(locale: Option<&str>) -> Vec<DateField> {
    field_orders_of(locale).named
}

fn short_pattern(locale: Option<&str>) -> DatePattern {
    field_orders_of(locale).short
}

// Where a name stands in the text as whole words, or None. An era's name may
// touch its year, like "R8" or "民國115".
fn word_index(text: &str, name: &str, before_digits: bool) -> Option<usize> {
    if name.is_empty() {
        return (!text.chars().next().is_some_and(is_letter_or_mark)).then_some(0);
    }
    text.char_indices()
        .map(|(at, _)| at)
        .filter(|&at| text[at..].starts_with(name))
        .find(|&at| {
            let after = text[at + name.len()..].chars().next();
            let before = text[..at].chars().next_back();
            !after.is_some_and(|c| is_letter_or_mark(c) || (!before_digits && c.is_numeric()))
                && !before.is_some_and(is_letter_or_mark)
        })
}

#[derive(Clone, Default)]
struct MonthLookup {
    lookup: Vec<(String, i64)>,
    index: HashMap<String, usize>,
    spaced: Vec<(String, i64)>,
}

impl MonthLookup {
    fn get(&self, name: &str) -> Option<i64> {
        self.index.get(name).map(|&at| self.lookup[at].1)
    }

    fn set(&mut self, name: String, month: i64) {
        match self.index.get(&name) {
            Some(&at) => self.lookup[at].1 = month,
            None => {
                self.index.insert(name.clone(), self.lookup.len());
                self.lookup.push((name, month));
            }
        }
    }
}

fn months(locale: Option<&str>) -> Arc<MonthLookup> {
    static MONTH_LOOKUPS: Cache<Arc<MonthLookup>> = OnceLock::new();
    cached(&MONTH_LOOKUPS, locale, || {
        let mut found = month_lookup(locale);
        let mut spaced: Vec<(String, i64)> = found
            .lookup
            .iter()
            .filter(|(name, _)| {
                name.chars().any(char::is_alphabetic) && name.chars().any(|c| !is_letter_or_mark(c))
            })
            .cloned()
            .collect();
        spaced.sort_by_key(|(name, _)| std::cmp::Reverse(name.encode_utf16().count()));
        found.spaced = spaced;
        Arc::new(found)
    })
}

// The month a word names, matching the locale's long and short names in both
// grammatical forms, and any unambiguous start of three letters or more. A
// word the locale writes onto the name, like Hebrew "ב" in "באוקטובר", counts.
fn month_from_name(word: &str, locale: Option<&str>) -> Option<i64> {
    let months = months(locale);
    if let Some(exact) = months.get(word) {
        return Some(exact);
    }
    let starts: Vec<usize> = word.char_indices().map(|(at, _)| at).collect();
    for &at in starts.iter().take(starts.len().saturating_sub(2)).skip(1) {
        if let Some(month) = months.get(&word[at..])
            && is_pattern_word(&word[..at], locale)
        {
            return Some(month);
        }
    }
    if word.chars().count() < 3 {
        return None;
    }
    let mut found = None;
    for (name, month) in &months.lookup {
        if name.starts_with(word) {
            if found.is_some_and(|found| found != *month) {
                return None;
            }
            found = Some(*month);
        }
    }
    found
}

fn month_lookup(locale: Option<&str>) -> MonthLookup {
    let mut lookup = MonthLookup::default();
    let mut add = |name: &str, month: i64| {
        let name = to_locale_lower_case(name, locale);
        let name = name.strip_suffix('.').unwrap_or(&name).to_owned();
        lookup.set(name, month);
    };
    for (width, month) in [
        (NameWidth::Long, MonthFormat::Long),
        (NameWidth::Short, MonthFormat::Short),
    ] {
        for (index, name) in month_names(locale, width).iter().enumerate() {
            add(name, index as i64 + 1);
        }
        // Inside a date, some languages use another form: "16 января", not "январь".
        let in_date = date_formatter(
            locale,
            &DateTimeFormatOptions {
                day: Some(NumericFormat::Numeric),
                month: Some(month),
                ..Default::default()
            },
        );
        for index in 0..12 {
            if let Some(name) = month_part(in_date.format_to_parts(utc(2026, index + 1, 16))) {
                add(&name, i64::from(index) + 1);
            }
        }
    }
    // Node's Intl writes Roman months for Hawaiian short dates, while
    // the Bun display data uses digits. Accept both spellings on input.
    if locale.is_some_and(|tag| {
        tag.split('-')
            .next()
            .is_some_and(|language| language.eq_ignore_ascii_case("haw"))
    }) {
        for (index, name) in [
            "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii",
        ]
        .iter()
        .enumerate()
        {
            add(name, index as i64 + 1);
        }
    }
    // Some short dates write the month in letters, like Hawaiian "5/i/26".
    let short = date_formatter(locale, &style(DateStyle::Short));
    for index in 0..12 {
        if let Some(name) = month_part(short.format_to_parts(utc(2026, index + 1, 16)))
            .filter(|name| name.chars().any(char::is_alphabetic))
        {
            add(&name, i64::from(index) + 1);
        }
    }
    lookup
}

fn month_part(parts: Vec<DateTimeFormatPart>) -> Option<String> {
    parts
        .into_iter()
        .find(|part| part.r#type == DateTimeFormatPartTypes::Month)
        .map(|part| part.value)
}

// Words a typed or pasted date may carry besides the month: the ones a locale
// writes between a date's numbers, like Korean "년" or Spanish "de", and
// weekday names, as in "Fri, Oct 16, 2026".
fn is_pattern_word(word: &str, locale: Option<&str>) -> bool {
    static PATTERN_WORDS: Cache<Arc<HashSet<String>>> = OnceLock::new();
    let words = cached(&PATTERN_WORDS, locale, || {
        let mut words = HashSet::new();
        for date_style in [
            DateStyle::Short,
            DateStyle::Medium,
            DateStyle::Long,
            DateStyle::Full,
        ] {
            for part in
                date_formatter(locale, &style(date_style)).format_to_parts(utc(2026, 10, 16))
            {
                if part.r#type == DateTimeFormatPartTypes::Literal {
                    words.extend(
                        tokens(&to_locale_lower_case(&part.value, locale))
                            .into_iter()
                            .filter(|token| token.chars().all(is_letter_or_mark)),
                    );
                }
            }
        }
        for width in [WeekdayWidth::Long, WeekdayWidth::Short] {
            for name in weekday_names(locale, width, 0) {
                let name = to_locale_lower_case(&name, locale);
                words.insert(name.strip_suffix('.').unwrap_or(&name).to_owned());
            }
        }
        Arc::new(words)
    });
    words.contains(word)
}

// The text with the locale's own digits, like Arabic-Indic "١٦", read as Latin ones.
fn to_latin_digits(text: &str, locale: Option<&str>) -> String {
    static DIGIT_MAPS: Cache<Arc<HashMap<char, char>>> = OnceLock::new();
    let latin = cached(&DIGIT_MAPS, locale, || {
        Arc::new(
            number_digits(locale)
                .into_iter()
                .zip('0'..='9')
                .collect::<HashMap<char, char>>(),
        )
    });
    // Full-width digits, which East Asian input methods commit, fold to ASCII.
    text.chars()
        .map(|digit| {
            if let Some(latin) = latin.get(&digit) {
                return latin.to_string();
            }
            if matches!(digit, '\u{FF10}'..='\u{FF19}' | '\u{1D7CE}'..='\u{1D7FF}') {
                return digit.to_string().nfkc().collect();
            }
            digit.to_string()
        })
        .collect()
}
