//! The slice of `Intl` that `date` uses, from ICU data captured by
//! `tools/date-intl.ts`. Rust has no `Intl`, so this stands in for
//! `Intl.DateTimeFormat`, `Intl.NumberFormat`'s digits, `Intl.DisplayNames`'
//! date fields and `Intl.Locale`'s region and extensions.

use super::DateParts;
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

/// The options of `Intl.DateTimeFormat` that calendar dates use. Each value is
/// one `Intl` accepts, like `Some("long")`; any other panics, as `Intl` throws.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DateTimeFormatOptions {
    /// `"long"`, `"short"` or `"narrow"`.
    pub weekday: Option<&'static str>,
    /// `"numeric"` or `"2-digit"`.
    pub year: Option<&'static str>,
    /// `"numeric"`, `"2-digit"`, `"long"`, `"short"` or `"narrow"`.
    pub month: Option<&'static str>,
    /// `"numeric"` or `"2-digit"`.
    pub day: Option<&'static str>,
    /// `"full"`, `"long"`, `"medium"` or `"short"`, without the fields above.
    pub date_style: Option<&'static str>,
    /// A calendar, like `"gregory"` or `"buddhist"`.
    pub calendar: Option<&'static str>,
    /// A numbering system, like `"latn"` or `"arab"`.
    pub numbering_system: Option<&'static str>,
}

/// One piece of a formatted date, as `Intl.DateTimeFormat#formatToParts` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateTimeFormatPart {
    /// `"era"`, `"year"`, `"month"`, `"day"`, `"weekday"` or `"literal"`.
    pub r#type: &'static str,
    /// The text.
    pub value: String,
}

/// What a formatter resolved its locale and options to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedDateTimeFormatOptions {
    /// The calendar the locale or options asked for, like `"persian"` for `fa`.
    pub calendar: String,
    /// The numbering system the digits come from.
    pub numbering_system: String,
}

/// A calendar date formatter for a locale, like `Intl.DateTimeFormat` in UTC.
#[derive(Debug)]
pub struct DateTimeFormat {
    data: &'static LocaleData,
    combo: usize,
    digits: Vec<char>,
    calendar: String,
    numbering_system: String,
}

#[derive(Deserialize)]
struct RawData {
    combos: Vec<Combo>,
    numbering: HashMap<String, String>,
    regions: HashMap<String, String>,
    names: Vec<Vec<String>>,
    patterns: Vec<Vec<serde_json::Value>>,
    locales: HashMap<String, LocaleData>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Combo {
    date_style: Option<String>,
    weekday: Option<String>,
    year: Option<String>,
    month: Option<String>,
    day: Option<String>,
}

#[derive(Deserialize, Debug)]
struct LocaleData {
    calendar: String,
    nu: String,
    digits: String,
    region: String,
    fields: Vec<String>,
    eras: Vec<(String, i32, i32)>,
    formats: Vec<i32>,
}

enum Token {
    Literal(String),
    Field {
        field: char,
        source: u8,
        rep: Rep,
        first: Option<String>,
    },
}

enum Rep {
    Numeric,
    TwoDigit,
    Names(usize),
}

struct Data {
    combos: Vec<Combo>,
    numbering: HashMap<String, String>,
    regions: HashMap<String, String>,
    names: Vec<Vec<String>>,
    patterns: Vec<Vec<Token>>,
    locales: HashMap<String, LocaleData>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let raw: RawData =
            serde_json::from_str(include_str!("intl.json")).expect("valid Intl date data");
        let token = |value: serde_json::Value| match value {
            serde_json::Value::String(text) => Token::Literal(text),
            serde_json::Value::Array(list) => Token::Field {
                field: list[0]
                    .as_str()
                    .and_then(|f| f.chars().next())
                    .unwrap_or('y'),
                source: list[1].as_u64().unwrap_or(0) as u8,
                rep: match &list[2] {
                    serde_json::Value::Number(index) => {
                        Rep::Names(index.as_u64().unwrap_or(0) as usize)
                    }
                    value if value == "2" => Rep::TwoDigit,
                    _ => Rep::Numeric,
                },
                first: list.get(3).and_then(|v| v.as_str()).map(str::to_owned),
            },
            _ => Token::Literal(String::new()),
        };
        Data {
            combos: raw.combos,
            numbering: raw.numbering,
            regions: raw.regions,
            names: raw.names,
            patterns: raw
                .patterns
                .into_iter()
                .map(|pattern| pattern.into_iter().map(token).collect())
                .collect(),
            locales: raw.locales,
        }
    })
}

/// A BCP 47 tag, split into what `date` reads from it.
pub(crate) struct LocaleTag {
    /// Lowercase language, script and region, without extensions.
    pub base: String,
    pub language: String,
    pub region: Option<String>,
    /// The tag lowercased, with its extensions.
    pub tag: String,
    calendar: Option<String>,
    numbering: Option<String>,
}

/// Reads a tag the way `new Intl.Locale(tag)` accepts it, or None where it throws.
pub(crate) fn parse_locale(tag: &str) -> Option<LocaleTag> {
    let tag = tag.to_ascii_lowercase();
    let subtags: Vec<&str> = tag.split('-').collect();
    if subtags.iter().any(|subtag| {
        subtag.is_empty() || subtag.len() > 8 || !subtag.bytes().all(|b| b.is_ascii_alphanumeric())
    }) {
        return None;
    }
    let language = subtags[0];
    if !(matches!(language.len(), 2 | 3 | 5..=8)
        && language.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        return None;
    }
    let mut base = vec![language];
    let mut region = None;
    let mut index = 1;
    while let Some(subtag) = subtags.get(index).filter(|subtag| subtag.len() > 1) {
        if subtag.len() == 4 && subtag.bytes().all(|b| b.is_ascii_alphabetic()) && base.len() == 1 {
            base.push(subtag);
        } else if region.is_none()
            && ((subtag.len() == 2 && subtag.bytes().all(|b| b.is_ascii_alphabetic()))
                || (subtag.len() == 3 && subtag.bytes().all(|b| b.is_ascii_digit())))
        {
            region = Some(subtag.to_string());
            base.push(subtag);
        } else {
            base.push(subtag);
        }
        index += 1;
    }
    let keyword = |key: &str| unicode_keyword(&subtags[index..], key);
    Some(LocaleTag {
        base: base.join("-"),
        language: language.to_string(),
        region,
        calendar: keyword("ca"),
        numbering: keyword("nu"),
        tag: tag.clone(),
    })
}

/// The value of a `-u-` extension keyword, like `"buddhist"` for `ca` in `th-u-ca-buddhist`.
pub(crate) fn unicode_keyword(subtags: &[&str], key: &str) -> Option<String> {
    let start = subtags.iter().position(|subtag| *subtag == "u")?;
    let mut rest = subtags[start + 1..]
        .iter()
        .take_while(|subtag| subtag.len() > 1);
    while let Some(subtag) = rest.next() {
        if *subtag == key {
            let value: Vec<&str> = rest.clone().take_while(|s| s.len() > 2).copied().collect();
            return (!value.is_empty()).then(|| value.join("-"));
        }
    }
    None
}

/// The runtime's locale, as `Intl` picks it when none is given: the
/// environment's `LC_ALL`, `LC_TIME` or `LANG`, or `en-US`.
pub(crate) fn default_locale() -> String {
    static LOCALE: OnceLock<String> = OnceLock::new();
    LOCALE
        .get_or_init(|| {
            ["LC_ALL", "LC_TIME", "LANG"]
                .into_iter()
                .filter_map(|name| std::env::var(name).ok())
                .find(|value| !value.is_empty())
                .map(|value| {
                    value
                        .split(['.', '@'])
                        .next()
                        .unwrap_or_default()
                        .replace('_', "-")
                })
                .filter(|tag| parse_locale(tag).is_some())
                .unwrap_or_else(|| "en-US".into())
        })
        .clone()
}

fn resolve(locale: Option<&str>) -> (LocaleTag, &'static str) {
    let requested = locale.map_or_else(default_locale, str::to_owned);
    let tag = parse_locale(&requested)
        .unwrap_or_else(|| panic!("Incorrect locale information provided: {requested}"));
    let locales = &data().locales;
    let key = candidates(&tag)
        .into_iter()
        .chain(candidates(
            &parse_locale(&default_locale()).expect("valid default locale"),
        ))
        .find_map(|key| {
            locales
                .get_key_value(key.as_str())
                .map(|(key, _)| key.as_str())
        })
        .unwrap_or("en");
    (tag, key)
}

fn candidates(tag: &LocaleTag) -> Vec<String> {
    let mut keys = Vec::new();
    let mut base = tag.base.as_str();
    loop {
        keys.push(base.to_string());
        if base == tag.language
            && base == "zh"
            && matches!(tag.region.as_deref(), Some("tw" | "hk" | "mo"))
        {
            keys.insert(keys.len() - 1, "zh-hant".into());
        }
        match base.rfind('-') {
            Some(at) => base = &base[..at],
            None => break keys,
        }
    }
}

/// The region a locale most likely means, as `Intl.Locale#maximize` gives it.
pub(crate) fn likely_region(tag: &LocaleTag) -> Option<String> {
    if let Some(region) = &tag.region {
        return Some(region.to_ascii_uppercase());
    }
    let data = data();
    data.locales
        .get(&tag.base)
        .map(|entry| entry.region.clone())
        .or_else(|| data.regions.get(&tag.language).cloned())
        .filter(|region| !region.is_empty())
}

/// A locale's digits from zero to nine, as `Intl.NumberFormat` writes them.
pub(crate) fn number_digits(locale: Option<&str>) -> Vec<char> {
    let (tag, key) = resolve(locale);
    let data = data();
    if let Some(digits) = tag.numbering.as_ref().and_then(|nu| data.numbering.get(nu)) {
        return digits.chars().collect();
    }
    data.locales[key].digits.chars().rev().collect()
}

/// A date field's name in a locale, like `Intl.DisplayNames` of type `dateTimeField`.
pub(crate) fn date_field_name(locale: Option<&str>, field: &str) -> Option<String> {
    let (_, key) = resolve(locale);
    let index = ["year", "month", "day"]
        .iter()
        .position(|name| *name == field)?;
    data().locales[key]
        .fields
        .get(index)
        .filter(|name| !name.is_empty())
        .cloned()
}

fn special_casing(locale: Option<&str>) -> bool {
    let language = locale.map_or_else(default_locale, str::to_owned);
    let language = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(language.as_str(), "tr" | "az")
}

/// `String#toLocaleLowerCase`, with Turkish and Azerbaijani dotted and dotless i.
pub(crate) fn to_locale_lower_case(text: &str, locale: Option<&str>) -> String {
    if special_casing(locale) {
        text.replace('I', "ı").replace('İ', "i").to_lowercase()
    } else {
        text.to_lowercase()
    }
}

/// `String#toLocaleUpperCase`, with Turkish and Azerbaijani dotted and dotless i.
pub(crate) fn to_locale_upper_case(text: &str, locale: Option<&str>) -> String {
    if special_casing(locale) {
        text.replace('i', "İ").to_uppercase()
    } else {
        text.to_uppercase()
    }
}

const GREGORIAN_MONTHS: [&str; 5] = ["gregory", "iso8601", "buddhist", "japanese", "roc"];

fn check(value: Option<&'static str>, allowed: &[&str], name: &str) -> Option<String> {
    value.map(|value| {
        assert!(
            allowed.contains(&value),
            "Value {value} out of range for Intl.DateTimeFormat options property {name}"
        );
        value.to_string()
    })
}

impl DateTimeFormat {
    /// A formatter like `new Intl.DateTimeFormat(locale, { ...options, timeZone: "UTC" })`.
    pub(crate) fn new(locale: Option<&str>, options: &DateTimeFormatOptions) -> Self {
        let numeric = ["numeric", "2-digit"];
        let text = ["long", "short", "narrow"];
        let combo = Combo {
            date_style: check(
                options.date_style,
                &["full", "long", "medium", "short"],
                "dateStyle",
            ),
            weekday: check(options.weekday, &text, "weekday"),
            year: check(options.year, &numeric, "year"),
            month: check(
                options.month,
                &["numeric", "2-digit", "long", "short", "narrow"],
                "month",
            ),
            day: check(options.day, &numeric, "day"),
        };
        let fields = [&combo.weekday, &combo.year, &combo.month, &combo.day];
        assert!(
            combo.date_style.is_none() || fields.iter().all(|field| field.is_none()),
            "Can't set option dateStyle when other date fields are set"
        );
        let combo = if combo.date_style.is_none() && fields.iter().all(|field| field.is_none()) {
            Combo {
                year: Some("numeric".into()),
                month: Some("numeric".into()),
                day: Some("numeric".into()),
                ..combo
            }
        } else {
            combo
        };
        let data = data();
        let (tag, key) = resolve(locale);
        let entry = &data.locales[key];
        let calendar = options
            .calendar
            .map(str::to_owned)
            .or(tag.calendar.clone())
            .unwrap_or_else(|| entry.calendar.clone());
        let effective = if GREGORIAN_MONTHS.contains(&calendar.as_str()) {
            calendar.as_str()
        } else {
            "gregory"
        };
        let own = if GREGORIAN_MONTHS.contains(&entry.calendar.as_str()) {
            entry.calendar.as_str()
        } else {
            "gregory"
        };
        let entry = if effective == own {
            entry
        } else {
            candidates(&tag)
                .into_iter()
                .chain([key.to_string()])
                .find_map(|base| data.locales.get(&format!("{base}-u-ca-{effective}")))
                .unwrap_or(entry)
        };
        let numbering_system = options
            .numbering_system
            .map(str::to_owned)
            .or(tag.numbering)
            .filter(|nu| data.numbering.contains_key(nu))
            .unwrap_or_else(|| entry.nu.clone());
        Self {
            data: entry,
            combo: data
                .combos
                .iter()
                .position(|c| *c == combo)
                .expect("supported date options"),
            digits: data.numbering[&numbering_system].chars().collect(),
            calendar,
            numbering_system,
        }
    }

    /// The calendar and numbering system this formatter resolved to.
    pub fn resolved_options(&self) -> ResolvedDateTimeFormatOptions {
        ResolvedDateTimeFormatOptions {
            calendar: self.calendar.clone(),
            numbering_system: self.numbering_system.clone(),
        }
    }

    /// A date as text, like `Intl.DateTimeFormat#format`.
    pub fn format(&self, date: DateParts) -> String {
        self.format_to_parts(date)
            .into_iter()
            .map(|part| part.value)
            .collect()
    }

    /// A date's parts, like `Intl.DateTimeFormat#formatToParts`.
    pub fn format_to_parts(&self, date: DateParts) -> Vec<DateTimeFormatPart> {
        self.render(self.data.formats[self.combo * 4], date, date)
    }

    /// A range of dates as one phrase, like `Intl.DateTimeFormat#formatRange`.
    pub fn format_range(&self, start: DateParts, end: DateParts) -> String {
        let kind = if start.year != end.year {
            3
        } else if start.month != end.month {
            2
        } else if start.day != end.day {
            1
        } else {
            0
        };
        let mut pattern = self.data.formats[self.combo * 4 + kind];
        if pattern < 0 {
            pattern = self.data.formats[self.combo * 4];
        }
        self.render(pattern, start, end)
            .into_iter()
            .map(|part| part.value)
            .collect()
    }

    fn render(&self, pattern: i32, start: DateParts, end: DateParts) -> Vec<DateTimeFormatPart> {
        let data = data();
        let native = |text: String| -> String {
            text.chars()
                .map(|c| c.to_digit(10).map_or(c, |d| self.digits[d as usize]))
                .collect()
        };
        data.patterns[pattern as usize]
            .iter()
            .map(|token| match token {
                Token::Literal(text) => DateTimeFormatPart {
                    r#type: "literal",
                    value: text.clone(),
                },
                Token::Field {
                    field,
                    source,
                    rep,
                    first,
                } => {
                    let date = if *source == 2 { end } else { start };
                    let iso = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
                    let era = self
                        .data
                        .eras
                        .iter()
                        .rposition(|(start, ..)| *start <= iso)
                        .unwrap_or(0);
                    let names = |rep: &Rep, index: usize| match rep {
                        Rep::Names(list) => {
                            data.names[*list].get(index).cloned().unwrap_or_default()
                        }
                        _ => String::new(),
                    };
                    let number = |value: i32, rep: &Rep| match rep {
                        Rep::Numeric => native(value.to_string()),
                        Rep::TwoDigit => native(format!("{:02}", value.rem_euclid(100))),
                        Rep::Names(_) => names(rep, value as usize - 1),
                    };
                    let (r#type, value) = match field {
                        'y' => {
                            let (_, sign, offset) = self.data.eras[era];
                            let shown = sign * date.year + offset;
                            match first {
                                Some(text) if shown == 1 => ("year", text.clone()),
                                _ => ("year", number(shown, rep)),
                            }
                        }
                        'M' => ("month", number(date.month, rep)),
                        'd' => ("day", number(date.day, rep)),
                        'E' => ("weekday", names(rep, super::weekday(&iso) as usize)),
                        _ => ("era", names(rep, era)),
                    };
                    DateTimeFormatPart { r#type, value }
                }
            })
            .collect()
    }
}
