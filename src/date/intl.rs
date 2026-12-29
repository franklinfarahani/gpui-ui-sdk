//! The slice of `Intl` that `date` uses, from ICU data captured by
//! `tools/date-intl.ts`. Rust has no `Intl`, so this stands in for
//! `Intl.DateTimeFormat`, `Intl.NumberFormat`'s digits, `Intl.DisplayNames`'
//! date fields and `Intl.Locale`'s region and extensions, for every locale
//! `Intl.DateTimeFormat` supports.

use super::{DateParts, plain_date::to_days};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

/// How wide a name is: `Intl`'s `"long"`, `"short"` or `"narrow"`, for a
/// weekday option and `month_names`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameWidth {
    /// `"long"`.
    Long,
    /// `"short"`.
    Short,
    /// `"narrow"`.
    Narrow,
}

/// How `weekday_names` writes each day: `"long"`, `"short"`, `"narrow"` or
/// `"two-letter"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeekdayWidth {
    /// `"long"`.
    Long,
    /// `"short"`.
    Short,
    /// `"narrow"`.
    Narrow,
    /// `"two-letter"`.
    TwoLetter,
}

/// How a number field is written: `"numeric"` or `"2-digit"`, for the year and
/// day options.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumericFormat {
    /// `"numeric"`.
    Numeric,
    /// `"2-digit"`.
    TwoDigit,
}

/// How the month option writes a month: `"numeric"`, `"2-digit"`, `"long"`,
/// `"short"` or `"narrow"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MonthFormat {
    /// `"numeric"`.
    Numeric,
    /// `"2-digit"`.
    TwoDigit,
    /// `"long"`.
    Long,
    /// `"short"`.
    Short,
    /// `"narrow"`.
    Narrow,
}

/// A locale's date format, the `dateStyle` option: `"full"`, `"long"`,
/// `"medium"` or `"short"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateStyle {
    /// `"full"`.
    Full,
    /// `"long"`.
    Long,
    /// `"medium"`.
    Medium,
    /// `"short"`.
    Short,
}

/// What a piece of a formatted date is, like `Intl.DateTimeFormatPartTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateTimeFormatPartTypes {
    /// `"day"`.
    Day,
    /// `"dayPeriod"`.
    DayPeriod,
    /// `"era"`.
    Era,
    /// `"hour"`.
    Hour,
    /// `"literal"`.
    Literal,
    /// `"minute"`.
    Minute,
    /// `"month"`.
    Month,
    /// `"second"`.
    Second,
    /// `"timeZoneName"`.
    TimeZoneName,
    /// `"weekday"`.
    Weekday,
    /// `"year"`.
    Year,
    /// `"unknown"`, like the year of a week some locales write.
    Unknown,
    /// `"fractionalSecond"`.
    FractionalSecond,
}

impl DateTimeFormatPartTypes {
    fn from_intl(field: &str) -> Self {
        match field {
            "day" => Self::Day,
            "dayPeriod" => Self::DayPeriod,
            "era" => Self::Era,
            "hour" => Self::Hour,
            "literal" => Self::Literal,
            "minute" => Self::Minute,
            "month" => Self::Month,
            "second" => Self::Second,
            "timeZoneName" => Self::TimeZoneName,
            "weekday" => Self::Weekday,
            "year" => Self::Year,
            "fractionalSecond" => Self::FractionalSecond,
            _ => Self::Unknown,
        }
    }
}

impl NameWidth {
    fn as_str(self) -> &'static str {
        match self {
            Self::Long => "long",
            Self::Short => "short",
            Self::Narrow => "narrow",
        }
    }
}

impl NumericFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::TwoDigit => "2-digit",
        }
    }
}

impl MonthFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::TwoDigit => "2-digit",
            Self::Long => "long",
            Self::Short => "short",
            Self::Narrow => "narrow",
        }
    }
}

impl DateStyle {
    fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Long => "long",
            Self::Medium => "medium",
            Self::Short => "short",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Full => 0,
            Self::Long => 1,
            Self::Medium => 2,
            Self::Short => 3,
        }
    }
}

/// The options of `Intl.DateTimeFormat` that calendar dates use.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DateTimeFormatOptions {
    /// Width of the calendar era.
    pub era: Option<NameWidth>,
    /// Hour at midnight UTC.
    pub hour: Option<NumericFormat>,
    /// Minute at midnight UTC.
    pub minute: Option<NumericFormat>,
    /// Second at midnight UTC.
    pub second: Option<NumericFormat>,
    /// Override the locale's hour cycle.
    pub hour12: Option<bool>,
    /// The weekday's name.
    pub weekday: Option<NameWidth>,
    /// The year.
    pub year: Option<NumericFormat>,
    /// The month, as a number or a name.
    pub month: Option<MonthFormat>,
    /// The day of the month.
    pub day: Option<NumericFormat>,
    /// The locale's own format, without the fields above.
    pub date_style: Option<DateStyle>,
    /// The locale's own UTC midnight time format.
    pub time_style: Option<DateStyle>,
    /// A calendar, like `"gregory"` or `"buddhist"`.
    pub calendar: Option<&'static str>,
    /// A numbering system, like `"latn"` or `"arab"`.
    pub numbering_system: Option<&'static str>,
}

/// One piece of a formatted date, as `Intl.DateTimeFormat#formatToParts` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateTimeFormatPart {
    /// What the piece is.
    pub r#type: DateTimeFormatPartTypes,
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
    fields: Option<ExtraFields>,
    entry: &'static [usize],
    eras: &'static [(String, i32, i32)],
    // The pattern for one date, then for ranges whose greatest difference is
    // the day, month, year and era, or None where a range shows one date.
    patterns: Vec<Option<Vec<Token>>>,
    digits: &'static [char],
    calendar: String,
    numbering_system: String,
}

#[derive(Debug)]
struct ExtraFields {
    era: Option<(&'static [[usize; 3]], usize)>,
    eras: &'static [[usize; 3]],
    tokens: &'static [(String, String)],
    patterns: &'static [Vec<usize>],
    time: Option<&'static [usize]>,
    styled: Option<StyledFields>,
    sparse: Option<&'static [usize; 3]>,
    time_only: bool,
    separator: &'static (String, String),
    interval_join: &'static str,
}

#[derive(Debug)]
struct StyledFields {
    instant: &'static [usize],
    interval: &'static [usize],
}

impl ExtraFields {
    fn new(
        tag: &LocaleTag,
        calendar: &str,
        options: &DateTimeFormatOptions,
        has_date: bool,
    ) -> Option<Self> {
        let index = |field| match field {
            None => 0,
            Some(NumericFormat::Numeric) => 1,
            Some(NumericFormat::TwoDigit) => 2,
        };
        let fields = index(options.hour) * 9 + index(options.minute) * 3 + index(options.second);
        if options.era.is_none() && fields == 0 && options.time_style.is_none() {
            return None;
        }
        #[derive(Deserialize)]
        struct Fields {
            profiles: HashMap<String, Vec<usize>>,
            tokens: Vec<(String, String)>,
            patterns: Vec<Vec<usize>>,
            #[serde(rename = "eraProfiles")]
            era_profiles: HashMap<String, HashMap<String, usize>>,
            #[serde(rename = "eraLayouts")]
            era_layouts: Vec<Vec<[usize; 3]>>,
            #[serde(rename = "styleProfiles")]
            style_profiles: HashMap<String, HashMap<String, usize>>,
            #[serde(rename = "styleLayouts")]
            style_layouts: Vec<Vec<[usize; 2]>>,
            #[serde(rename = "sparseProfiles")]
            sparse_profiles: HashMap<String, HashMap<String, usize>>,
            #[serde(rename = "sparseLayouts")]
            sparse_layouts: Vec<Vec<[usize; 3]>>,
        }
        static DATA: OnceLock<Fields> = OnceLock::new();
        let data = DATA.get_or_init(|| {
            serde_json::from_str(include_str!("utc-fields.json")).expect("generated UTC fields")
        });
        let locale = supported(tag).unwrap_or("en");
        let ids = &data.profiles[locale];
        let pattern = |i: usize| data.patterns[ids[i]].as_slice();
        let cycle = match options.hour12 {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        let eras = &data.era_layouts[data.era_profiles[locale][calendar]];
        let sparse = fields > 0
            && options.era.is_none()
            && options.weekday.is_none()
            && options.month.is_none()
            && options.day.is_none();
        Some(Self {
            era: options.era.map(|width| {
                let index = match width {
                    NameWidth::Short => 0,
                    NameWidth::Long => 1,
                    NameWidth::Narrow => 2,
                };
                (eras.as_slice(), index)
            }),
            eras,
            tokens: &data.tokens,
            patterns: &data.patterns,
            time: (fields > 0).then(|| pattern(4 + fields * 3 + cycle)),
            styled: options.time_style.map(|time_style| {
                let date = options.date_style.map_or(0, |style| style.index() + 1);
                let style = (date * 4 + time_style.index()) * 3 + cycle;
                let [instant, interval] =
                    data.style_layouts[data.style_profiles[locale][calendar]][style];
                StyledFields {
                    instant: &data.patterns[instant],
                    interval: &data.patterns[interval],
                }
            }),
            sparse: sparse.then(|| {
                let clock = usize::from(options.hour.is_none());
                &data.sparse_layouts[data.sparse_profiles[locale][calendar]]
                    [index(options.year) * 2 + clock]
            }),
            time_only: !has_date && options.era.is_none(),
            separator: &data.tokens[pattern(3)[0]],
            interval_join: &data.tokens[pattern(0)[0]].1,
        })
    }

    fn era_pattern(&self, era: usize) -> Option<&'static [usize]> {
        let (layout, width) = self.era?;
        Some(self.patterns[layout.get(era)?[width]].as_slice())
    }

    fn era_name(&self, era: usize) -> Option<&'static str> {
        self.era_pattern(era)?
            .iter()
            .map(|&id| &self.tokens[id])
            .find(|(kind, _)| kind == "era")
            .map(|(_, value)| value.as_str())
    }

    fn apply(
        &self,
        mut date: Vec<DateTimeFormatPart>,
        era: usize,
        native: impl Fn(String) -> String,
        include_date: bool,
    ) -> Vec<DateTimeFormatPart> {
        use DateTimeFormatPartTypes as Kind;
        if self.time_only && !include_date {
            date.clear();
        }
        if let Some(style) = &self.styled {
            return style
                .instant
                .iter()
                .map(|&id| &self.tokens[id])
                .filter_map(|(field, value)| {
                    let r#type = Kind::from_intl(field);
                    if value.is_empty() {
                        date.iter().find(|part| part.r#type == r#type).cloned()
                    } else {
                        Some(DateTimeFormatPart {
                            r#type,
                            value: native(value.clone()),
                        })
                    }
                })
                .collect();
        }
        if let Some(pattern) = self.era_pattern(era)
            && self.era_name(era).is_some()
            && !date.iter().any(|part| part.r#type == Kind::Era)
        {
            let year = date.iter().rposition(|part| part.r#type == Kind::Year);
            let index = year.unwrap_or(date.len());
            let parts = pattern
                .iter()
                .map(|&id| &self.tokens[id])
                .filter_map(|(field, value)| match field.as_str() {
                    "year" => year.map(|i| date[i].clone()),
                    "literal" if year.is_none() => None,
                    _ => Some(DateTimeFormatPart {
                        r#type: if field == "era" {
                            Kind::Era
                        } else {
                            Kind::Literal
                        },
                        value: value.clone(),
                    }),
                })
                .collect::<Vec<_>>();
            date.splice(index..index + usize::from(year.is_some()), parts);
        }
        if let Some(pattern) = self.time {
            let mut time = pattern
                .iter()
                .map(|&id| &self.tokens[id])
                .map(|(field, value)| DateTimeFormatPart {
                    r#type: Kind::from_intl(field),
                    value: native(value.clone()),
                })
                .collect::<Vec<_>>();
            if date.is_empty() {
                return time;
            }
            let separator = DateTimeFormatPart {
                r#type: Kind::Literal,
                value: self.separator.1.clone(),
            };
            if self.separator.0 == "timeFirst" {
                time.push(separator);
                time.extend(date);
                return time;
            }
            date.push(separator);
            date.extend(time);
        }
        date
    }
}

// ICU's Buddhist, ROC and Japanese calendars use Julian civil dates before
// the Gregorian cutover. Weekdays still belong to the original UTC instant.
fn julian(date: DateParts) -> DateParts {
    let days = to_days(date.year.into(), date.month.into(), date.day.into()) + 2_440_588 + 32_082;
    let years = (4 * days + 3) / 1461;
    let rest = days - 1461 * years / 4;
    let months = (5 * rest + 2) / 153;
    DateParts {
        year: (years - 4800 + months / 10) as i32,
        month: (months + 3 - 12 * (months / 10)) as i32,
        day: (rest - (153 * months + 2) / 5 + 1) as i32,
    }
}

const KINDS: usize = 5;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawData {
    combos: Vec<Combo>,
    calendars: Vec<String>,
    supported_calendars: Vec<String>,
    eras: HashMap<String, Vec<(String, i32, i32)>>,
    numbering: HashMap<String, String>,
    aliases: HashMap<String, String>,
    region_aliases: HashMap<String, String>,
    regions: HashMap<String, String>,
    names: Vec<NameList>,
    patterns: Vec<String>,
    transforms: Vec<String>,
    sets: Vec<String>,
    entries: Vec<Vec<usize>>,
    locales: HashMap<String, LocaleData>,
}

/// A list of names, or a long one as an earlier list and the names that differ.
#[derive(Deserialize)]
#[serde(untagged)]
enum NameList {
    Names(Vec<String>),
    Changes {
        of: usize,
        set: HashMap<String, String>,
    },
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

impl Combo {
    /// The width this combination asks of a field, as `tools/date-intl.ts` writes it.
    fn width(&self, field: char) -> Option<&'static str> {
        let asked = match field {
            'y' | 'Y' => &self.year,
            'M' => &self.month,
            'd' => &self.day,
            'E' => &self.weekday,
            _ => &None,
        };
        asked.as_deref().map(|width| match width {
            "numeric" => "n",
            "2-digit" => "nn",
            "long" => "L",
            "short" => "S",
            _ => "N",
        })
    }

    /// The combination whose pattern this one's derives from: the same fields,
    /// asking for a long weekday, a numeric year and day, and a numeric or long month.
    fn base(&self) -> Combo {
        let text = |value: &Option<String>, width: &str| value.as_ref().map(|_| width.to_string());
        Combo {
            date_style: None,
            weekday: text(&self.weekday, "long"),
            year: text(&self.year, "numeric"),
            month: self.month.as_ref().map(|month| {
                if matches!(month.as_str(), "numeric" | "2-digit") {
                    "numeric".into()
                } else {
                    "long".into()
                }
            }),
            day: text(&self.day, "numeric"),
        }
    }
}

/// A locale's default calendar and digits, the digits its numbers use when
/// they differ, its likely region, its date field names, and an entry for
/// each calendar `date` formats in.
#[derive(Deserialize)]
struct LocaleData(
    String,
    String,
    String,
    String,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
);

impl LocaleData {
    fn entries(&self) -> [usize; 5] {
        [self.5, self.6, self.7, self.8, self.9]
    }
}

#[derive(Clone, Debug)]
enum Token {
    Literal(String),
    Field {
        field: char,
        end: bool,
        rep: Rep,
        first: Option<String>,
        week: Option<(u32, u32)>,
    },
}

#[derive(Clone, Debug)]
enum Rep {
    Numeric,
    TwoDigit,
    Names(usize),
}

impl Rep {
    fn of(text: &str) -> Self {
        match text {
            "n" => Self::Numeric,
            "nn" => Self::TwoDigit,
            index => Self::Names(index.parse().expect("a name list")),
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Numeric => "n".into(),
            Self::TwoDigit => "nn".into(),
            Self::Names(index) => index.to_string(),
        }
    }
}

/// A set of patterns: how its fields' widths change from a base pattern, and
/// a pattern for each combination and kind, -1 for a range written as its
/// single date, -2 for one its base derives.
struct Set {
    transforms: usize,
    ids: Vec<i32>,
}

struct Data {
    combos: Vec<Combo>,
    bases: Vec<Option<usize>>,
    calendars: Vec<String>,
    supported_calendars: Vec<String>,
    eras: HashMap<String, Vec<(String, i32, i32)>>,
    numbering: HashMap<String, Vec<char>>,
    aliases: HashMap<String, String>,
    region_aliases: HashMap<String, String>,
    regions: HashMap<String, String>,
    names: Vec<Vec<String>>,
    patterns: Vec<String>,
    parsed: Vec<OnceLock<Vec<Token>>>,
    transforms: Vec<HashMap<String, String>>,
    sets: Vec<String>,
    decoded: Vec<OnceLock<Set>>,
    entries: Vec<Vec<usize>>,
    locales: HashMap<String, LocaleData>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let raw: RawData =
            serde_json::from_str(include_str!("intl.json")).expect("valid Intl date data");
        let mut regions = HashMap::new();
        for (region, languages) in raw.regions {
            for language in languages.split(' ') {
                regions.insert(language.to_string(), region.clone());
            }
        }
        let mut names: Vec<Vec<String>> = Vec::with_capacity(raw.names.len());
        for list in raw.names {
            let list = match list {
                NameList::Names(list) => list,
                NameList::Changes { of, mut set } => names[of]
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        set.remove(&index.to_string())
                            .unwrap_or_else(|| name.clone())
                    })
                    .collect(),
            };
            names.push(list);
        }
        let bases = raw
            .combos
            .iter()
            .enumerate()
            .map(|(index, combo)| {
                let base = combo.base();
                raw.combos
                    .iter()
                    .position(|other| *other == base)
                    .filter(|&found| combo.date_style.is_none() && found != index)
            })
            .collect();
        Data {
            bases,
            combos: raw.combos,
            calendars: raw.calendars,
            supported_calendars: raw.supported_calendars,
            eras: raw.eras,
            numbering: raw
                .numbering
                .into_iter()
                .map(|(name, digits)| (name, digits.chars().collect()))
                .collect(),
            aliases: raw.aliases,
            region_aliases: raw.region_aliases,
            regions,
            names,
            parsed: raw.patterns.iter().map(|_| OnceLock::new()).collect(),
            patterns: raw.patterns,
            transforms: raw
                .transforms
                .iter()
                .map(|text| {
                    text.split(',')
                        .filter_map(|entry| entry.split_once('='))
                        .map(|(key, rep)| (key.to_string(), rep.to_string()))
                        .collect()
                })
                .collect(),
            decoded: raw.sets.iter().map(|_| OnceLock::new()).collect(),
            sets: raw.sets,
            entries: raw.entries,
            locales: raw.locales,
        }
    })
}

impl Data {
    /// A pattern from the text `tools/date-intl.ts` writes it as.
    fn pattern(&self, index: usize) -> &[Token] {
        self.parsed[index].get_or_init(|| parse_pattern(&self.patterns[index]))
    }

    /// A set of patterns, kept as its differences from an earlier set.
    fn set(&self, index: usize) -> &Set {
        self.decoded[index].get_or_init(|| {
            let (transforms, rest) = self.sets[index]
                .split_once('/')
                .expect("a set's transforms");
            let (base, entries) = rest.split_once('|').expect("a set's base and entries");
            let mut ids = if base.is_empty() {
                vec![-1; self.combos.len() * KINDS]
            } else {
                self.set(usize::from_str_radix(base, 36).expect("a base set"))
                    .ids
                    .clone()
            };
            let mut next = 0;
            for entry in entries.split(',').filter(|entry| !entry.is_empty()) {
                let (gap, id) = entry.split_once(':').expect("a set entry");
                if !gap.is_empty() {
                    next += usize::from_str_radix(gap, 36).expect("a gap");
                }
                ids[next] = match id {
                    "-" => -1,
                    "*" => -2,
                    id => i32::from_str_radix(id, 36).expect("a pattern"),
                };
                next += 1;
            }
            Set {
                transforms: usize::from_str_radix(transforms, 36).expect("transforms"),
                ids,
            }
        })
    }

    /// A combination's pattern of a kind, or None where it's the single date's.
    fn pattern_of(&self, set: &Set, combo: usize, kind: usize) -> Option<Vec<Token>> {
        match set.ids[combo * KINDS + kind] {
            -2 => {
                let base = self.bases[combo].expect("a base combination");
                let tokens = self.pattern_of(set, base, kind)?;
                Some(self.derive(tokens, combo, kind, &self.transforms[set.transforms]))
            }
            id if id < 0 => None,
            id => Some(self.pattern(id as usize).to_vec()),
        }
    }

    /// The base's pattern with the widths a combination asks for.
    fn derive(
        &self,
        tokens: Vec<Token>,
        combo: usize,
        kind: usize,
        transforms: &HashMap<String, String>,
    ) -> Vec<Token> {
        let combo = &self.combos[combo];
        tokens
            .into_iter()
            .map(|token| match token {
                Token::Field {
                    field,
                    end,
                    rep,
                    first,
                    week,
                } => {
                    let rep = match combo.width(field) {
                        Some(asked) => {
                            let key = format!(
                                "{field}{}{}{asked}",
                                rep.text(),
                                if kind > 0 { '>' } else { '-' }
                            );
                            match transforms.get(&key) {
                                Some(written) => Rep::of(written),
                                None if !matches!(rep, Rep::Names(_))
                                    && matches!(asked, "n" | "nn") =>
                                {
                                    Rep::of(asked)
                                }
                                None => rep,
                            }
                        }
                        None => rep,
                    };
                    Token::Field {
                        field,
                        end,
                        rep,
                        first,
                        week,
                    }
                }
                literal => literal,
            })
            .collect()
    }
}

fn parse_pattern(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut literal = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        literal.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('{') {
            literal.push('{');
            rest = after;
            continue;
        }
        let close = rest.find('}').expect("a closed field");
        let mut field = &rest[..close];
        rest = &rest[close + 1..];
        if !literal.is_empty() {
            tokens.push(Token::Literal(std::mem::take(&mut literal)));
        }
        let end = field.starts_with('>');
        if end {
            field = &field[1..];
        }
        let mut chars = field.chars();
        let letter = chars.next().expect("a field letter");
        field = chars.as_str();
        let week = field.split_once('@').map(|(before, days)| {
            field = before;
            let digit = |index: usize| days[index..=index].parse().unwrap_or(0);
            (digit(0), digit(1))
        });
        let first = field.split_once('|').map(|(before, word)| {
            field = before;
            word.to_string()
        });
        tokens.push(Token::Field {
            field: letter,
            end,
            rep: Rep::of(field),
            first,
            week,
        });
    }
    literal.push_str(rest);
    if !literal.is_empty() {
        tokens.push(Token::Literal(literal));
    }
    tokens
}

/// A BCP 47 tag, split into what `date` reads from it.
pub(crate) struct LocaleTag {
    /// Lowercase language, script, region and variants, without extensions.
    pub base: String,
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

/// A tag's language, script, region and variants with `Intl`'s replacements
/// for old subtags, like `he` for `iw`.
fn canonical_base(tag: &LocaleTag) -> String {
    let data = data();
    let mut subtags: Vec<&str> = tag.base.split('-').collect();
    if let Some(language) = data.aliases.get(subtags[0]) {
        subtags[0] = language;
    }
    subtags
        .iter()
        .enumerate()
        .map(|(index, subtag)| match data.region_aliases.get(*subtag) {
            Some(region) if index > 0 => region.as_str(),
            _ => subtag,
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// The supported locale a tag resolves to, by dropping subtags from its end as `Intl` does.
fn supported(tag: &LocaleTag) -> Option<&'static str> {
    let locales = &data().locales;
    let base = canonical_base(tag);
    let subtags: Vec<&str> = base.split('-').collect();
    (1..=subtags.len()).rev().find_map(|count| {
        if count > 1 && subtags[count - 1].len() == 1 {
            return None;
        }
        locales
            .get_key_value(subtags[..count].join("-").as_str())
            .map(|(key, _)| key.as_str())
    })
}

fn resolve(locale: Option<&str>) -> (LocaleTag, &'static LocaleData) {
    let requested = locale.map_or_else(default_locale, str::to_owned);
    let tag = parse_locale(&requested)
        .unwrap_or_else(|| panic!("Incorrect locale information provided: {requested}"));
    let key = supported(&tag)
        .or_else(|| supported(&parse_locale(&default_locale()).expect("valid default locale")))
        .unwrap_or("en");
    (tag, &data().locales[key])
}

/// The region a locale most likely means, as `Intl.Locale#maximize` gives it.
pub(crate) fn likely_region(tag: &LocaleTag) -> Option<String> {
    if let Some(region) = &tag.region {
        return Some(region.to_ascii_uppercase());
    }
    let data = data();
    let base = canonical_base(tag);
    let language = base.split('-').next().unwrap_or_default();
    data.locales
        .get(&base)
        .map(|entry| entry.3.clone())
        .or_else(|| data.regions.get(language).cloned())
        .filter(|region| !region.is_empty())
}

/// A locale's digits from zero to nine, as `Intl.NumberFormat` writes them.
pub(crate) fn number_digits(locale: Option<&str>) -> Vec<char> {
    let (tag, entry) = resolve(locale);
    let data = data();
    if let Some(digits) = tag.numbering.as_ref().and_then(|nu| data.numbering.get(nu)) {
        return digits.clone();
    }
    let nu = if entry.2.is_empty() {
        &entry.1
    } else {
        &entry.2
    };
    data.numbering[nu].clone()
}

/// A date field's name in a locale, like `Intl.DisplayNames` of type `dateTimeField`.
pub(crate) fn date_field_name(locale: Option<&str>, field: &str) -> Option<String> {
    let (_, entry) = resolve(locale);
    let index = ["year", "month", "day"]
        .iter()
        .position(|name| *name == field)?;
    data().names[entry.4]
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

/// The year a date's week belongs to, for weeks starting on `first_day` (0 for
/// Sunday) whose first week has at least `min_days` days of the year.
fn week_year(date: DateParts, first_day: u32, min_days: u32) -> i32 {
    let week_one = |year: i32| {
        let start = to_days(year as i64, 1, 1);
        let offset = ((start + 4).rem_euclid(7) - first_day as i64).rem_euclid(7);
        start - offset + if 7 - offset >= min_days as i64 { 0 } else { 7 }
    };
    let day = to_days(date.year as i64, date.month as i64, date.day as i64);
    if day >= week_one(date.year + 1) {
        date.year + 1
    } else if day < week_one(date.year) {
        date.year - 1
    } else {
        date.year
    }
}

impl DateTimeFormat {
    /// A formatter like `new Intl.DateTimeFormat(locale, { ...options, timeZone: "UTC" })`.
    pub(crate) fn new(locale: Option<&str>, options: &DateTimeFormatOptions) -> Self {
        let has_fields = options.weekday.is_some()
            || options.year.is_some()
            || options.month.is_some()
            || options.day.is_some();
        let has_time_fields =
            options.hour.is_some() || options.minute.is_some() || options.second.is_some();
        assert!(
            (options.date_style.is_none() && options.time_style.is_none())
                || !(has_fields || options.era.is_some() || has_time_fields),
            "Can't set option dateStyle or timeStyle when other date fields are set"
        );
        let numeric = || Some("numeric".to_string());
        let combo = Combo {
            date_style: options.date_style.map(|style| style.as_str().into()),
            weekday: options.weekday.map(|width| width.as_str().into()),
            year: options.year.map(|format| format.as_str().into()),
            month: options.month.map(|format| format.as_str().into()),
            day: options.day.map(|format| format.as_str().into()),
        };
        let combo = if options.date_style.is_none() && !has_fields {
            Combo {
                year: numeric(),
                month: numeric(),
                day: numeric(),
                ..combo
            }
        } else {
            combo
        };
        let data = data();
        let (tag, locale) = resolve(locale);
        let calendar = options
            .calendar
            .map(str::to_owned)
            .or(tag.calendar.clone())
            .filter(|calendar| data.supported_calendars.contains(calendar))
            .unwrap_or_else(|| locale.0.clone());
        // Other calendars' months aren't the Gregorian ones; `date_formatter` asks for those instead.
        let formatted = data
            .calendars
            .iter()
            .position(|known| *known == calendar)
            .unwrap_or(0);
        let fields = ExtraFields::new(
            &tag,
            &data.calendars[formatted],
            options,
            has_fields || options.date_style.is_some(),
        );
        let numbering_system = options
            .numbering_system
            .map(str::to_owned)
            .or(tag.numbering)
            .filter(|nu| data.numbering.contains_key(nu))
            .unwrap_or_else(|| locale.1.clone());
        let combo = data
            .combos
            .iter()
            .position(|c| *c == combo)
            .expect("supported date options");
        let entry = &data.entries[locale.entries()[formatted]];
        let set = data.set(entry[0]);
        Self {
            fields,
            entry,
            eras: &data.eras[&data.calendars[formatted]],
            patterns: (0..KINDS)
                .map(|kind| data.pattern_of(set, combo, kind))
                .collect(),
            digits: &data.numbering[&numbering_system],
            calendar,
            numbering_system,
        }
    }

    /// The calendar and numbering system this formatter resolved to.
    #[must_use]
    pub fn resolved_options(&self) -> ResolvedDateTimeFormatOptions {
        ResolvedDateTimeFormatOptions {
            calendar: self.calendar.clone(),
            numbering_system: self.numbering_system.clone(),
        }
    }

    /// A date as text, like `Intl.DateTimeFormat#format`.
    #[must_use]
    pub fn format(&self, date: DateParts) -> String {
        self.format_to_parts(date)
            .into_iter()
            .map(|part| part.value)
            .collect()
    }

    /// A date's parts, like `Intl.DateTimeFormat#formatToParts`.
    #[must_use]
    pub fn format_to_parts(&self, date: DateParts) -> Vec<DateTimeFormatPart> {
        self.render(0, date, date, false)
    }

    /// A range of dates as one phrase, like `Intl.DateTimeFormat#formatRange`.
    #[must_use]
    pub fn format_range(&self, start: DateParts, end: DateParts) -> String {
        let kind = if self.era(start) != self.era(end) {
            4usize
        } else if start.year != end.year {
            3
        } else if start.month != end.month {
            2
        } else if start.day != end.day {
            1
        } else {
            0
        };
        if kind > 0
            && let Some(fields) = &self.fields
        {
            if let Some(style) = &fields.styled {
                return self.styled_range(fields, style, start, end);
            }
            if let Some(time) = fields.time {
                if let Some(sparse) = fields.sparse {
                    let clock = self.native_digits(
                        time.iter()
                            .map(|&id| fields.tokens[id].1.as_str())
                            .collect(),
                    );
                    let pattern = &fields.patterns[sparse[kind.min(3) - 1]];
                    return self.render_interval(fields, pattern, &clock, start, end);
                }
                let mut range: String = self
                    .render(0, start, start, true)
                    .into_iter()
                    .map(|part| part.value)
                    .collect();
                range.push_str(fields.interval_join);
                range.extend(
                    self.render(0, end, end, true)
                        .into_iter()
                        .map(|part| part.value),
                );
                return range;
            }
        }
        self.render(kind, start, end, false)
            .into_iter()
            .map(|part| part.value)
            .collect()
    }

    fn era(&self, date: DateParts) -> usize {
        let iso = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
        self.eras
            .partition_point(|(start, ..)| *start <= iso)
            .saturating_sub(1)
    }

    fn native_digits(&self, text: String) -> String {
        text.chars()
            .map(|c| c.to_digit(10).map_or(c, |d| self.digits[d as usize]))
            .collect()
    }

    fn calendar_date(&self, instant: DateParts) -> DateParts {
        if matches!(self.calendar.as_str(), "buddhist" | "roc" | "japanese")
            && (instant.year, instant.month, instant.day) < (1582, 10, 15)
        {
            julian(instant)
        } else {
            instant
        }
    }

    fn styled_range(
        &self,
        fields: &ExtraFields,
        style: &StyledFields,
        start: DateParts,
        end: DateParts,
    ) -> String {
        // Some interval patterns represent only the month and year. ICU
        // falls back to the single label if those fields do not change.
        if start.year == end.year
            && start.month == end.month
            && !style
                .interval
                .iter()
                .any(|&id| fields.tokens[id].0.ends_with("/day"))
        {
            return self.format(start);
        }
        self.render_interval(fields, style.interval, "", start, end)
    }

    fn render_interval(
        &self,
        fields: &ExtraFields,
        pattern: &[usize],
        clock: &str,
        start: DateParts,
        end: DateParts,
    ) -> String {
        use DateTimeFormatPartTypes as Kind;
        let start_parts = self.render_date(0, start, start);
        let end_parts = self.render_date(0, end, end);
        let mut text = String::new();
        for (field, value) in pattern.iter().map(|&id| &fields.tokens[id]) {
            if field == "clock" {
                text.push_str(clock);
                continue;
            }
            let Some((side, field)) = field.split_once('/') else {
                text.push_str(&self.native_digits(value.clone()));
                continue;
            };
            let (instant, parts) = if side == "endRange" {
                (end, &end_parts)
            } else {
                (start, &start_parts)
            };
            let r#type = Kind::from_intl(field);
            let era = self.era(instant);
            let date = self.calendar_date(instant);
            let number = match r#type {
                Kind::Day => Some(date.day),
                Kind::Month => Some(date.month),
                Kind::Year => {
                    let (_, sign, offset) = self.eras[era];
                    Some(sign * date.year + offset)
                }
                _ => None,
            };
            let era_width = match value.as_str() {
                "short" => Some(0),
                "long" => Some(1),
                "narrow" => Some(2),
                _ => None,
            };
            if r#type == Kind::Era
                && let Some(width) = era_width
                && let Some((_, name)) = fields.patterns[fields.eras[era][width]]
                    .iter()
                    .map(|&id| &fields.tokens[id])
                    .find(|(field, _)| field == "era")
            {
                text.push_str(name);
            } else if let Some(number) = number.filter(|_| !value.is_empty()) {
                let number = if value == "2-digit" && r#type == Kind::Year {
                    format!("{:02}", number.rem_euclid(100))
                } else if value == "2-digit" {
                    format!("{number:02}")
                } else {
                    number.to_string()
                };
                text.push_str(&self.native_digits(number));
            } else if let Some(part) = parts.iter().find(|part| part.r#type == r#type) {
                text.push_str(&part.value);
            }
        }
        text
    }

    fn render(
        &self,
        kind: usize,
        start: DateParts,
        end: DateParts,
        include_date: bool,
    ) -> Vec<DateTimeFormatPart> {
        let parts = self.render_date(kind, start, end);
        match &self.fields {
            Some(fields) => fields.apply(
                parts,
                self.era(start),
                |text| self.native_digits(text),
                include_date,
            ),
            None => parts,
        }
    }

    fn render_date(
        &self,
        kind: usize,
        start: DateParts,
        end: DateParts,
    ) -> Vec<DateTimeFormatPart> {
        let data = data();
        let pattern = self.patterns[kind]
            .as_ref()
            .or(self.patterns[0].as_ref())
            .expect("a pattern for one date");
        pattern
            .iter()
            .map(|token| match token {
                Token::Literal(text) => DateTimeFormatPart {
                    r#type: DateTimeFormatPartTypes::Literal,
                    value: text.clone(),
                },
                Token::Field {
                    field,
                    end: is_end,
                    rep,
                    first,
                    week,
                } => {
                    let instant = if *is_end { end } else { start };
                    let era = self.era(instant);
                    let date = if matches!(field, 'E' | 'Y') {
                        instant
                    } else {
                        self.calendar_date(instant)
                    };
                    let first = first.as_deref().filter(|word| !word.is_empty());
                    let names = |index: usize| match rep {
                        Rep::Names(list) => data.names[self.entry[1 + list]]
                            .get(index)
                            .cloned()
                            .unwrap_or_default(),
                        _ => String::new(),
                    };
                    // A year with a word for an era's first year has numbers of its own, in Latin digits.
                    let number = |value: i32| {
                        let text = match rep {
                            Rep::Numeric => value.to_string(),
                            Rep::TwoDigit => format!("{:02}", value.rem_euclid(100)),
                            Rep::Names(_) => return names(value as usize - 1),
                        };
                        if first.is_some() {
                            text
                        } else {
                            self.native_digits(text)
                        }
                    };
                    use DateTimeFormatPartTypes as Type;
                    let (r#type, value) = match field {
                        'y' => {
                            let (_, sign, offset) = self.eras[era];
                            match (sign * date.year + offset, first) {
                                (1, Some(word)) => (Type::Year, word.to_string()),
                                (shown, _) => (Type::Year, number(shown)),
                            }
                        }
                        // ICU counts the year of a week in Gregorian years in every calendar.
                        'Y' => {
                            let (first_day, min_days) = week.unwrap_or((1, 4));
                            (Type::Unknown, number(week_year(date, first_day, min_days)))
                        }
                        'M' => (Type::Month, number(date.month)),
                        'd' => (Type::Day, number(date.day)),
                        'E' => {
                            let iso = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
                            (Type::Weekday, names(super::weekday(&iso) as usize))
                        }
                        _ => (
                            Type::Era,
                            self.fields
                                .as_ref()
                                .and_then(|fields| fields.era_name(era))
                                .map_or_else(|| names(era), str::to_owned),
                        ),
                    };
                    DateTimeFormatPart { r#type, value }
                }
            })
            .collect()
    }
}
