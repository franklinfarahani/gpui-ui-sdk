use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

/// Appearance of a formatted number.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum NumberStyle {
    /// Plain decimal.
    #[default]
    Decimal,
    /// A fraction displayed as a percentage.
    Percent,
    /// An ISO 4217 code displayed with its currency symbol.
    Currency(String),
    /// An ISO 4217 code displayed with a localized currency name.
    CurrencyName(String),
    /// A unit identifier such as "gigabyte", or a custom suffix.
    Unit(String),
    /// A unit identifier displayed with its localized long name.
    UnitLong(String),
}

/// How the exponent is chosen for a displayed value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NumberNotation {
    /// Render the number without a separate exponent.
    #[default]
    Standard,
    /// One digit before the decimal point.
    Scientific,
    /// Use an exponent divisible by three.
    Engineering,
    /// Locale-specific short magnitudes, such as 1.2M or 123万.
    Compact,
}

/// The role of a segment in a formatted number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberPartKind {
    /// A run of integer digits.
    Integer,
    /// A separator between integer digit groups.
    Group,
    /// The separator before fractional digits.
    Decimal,
    /// The digits after the decimal separator.
    Fraction,
    /// The separator before a power of ten.
    ExponentSeparator,
    /// A negative power of ten.
    ExponentMinusSign,
    /// Absolute exponent digits.
    ExponentInteger,
    /// A localized compact magnitude.
    Compact,
    /// The localized minus sign.
    MinusSign,
    /// A currency symbol or name.
    Currency,
    /// The localized percent sign.
    PercentSign,
    /// A unit symbol or name.
    Unit,
    /// Spacing, direction markers, or caller-provided display text.
    Literal,
}

/// A segment of a formatted number in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberPart {
    /// The display role of this segment.
    pub kind: NumberPartKind,
    /// The localized text of this segment.
    pub value: String,
}

impl NumberPart {
    fn new(kind: NumberPartKind, value: impl Into<String>) -> Self {
        Self {
            kind,
            value: value.into(),
        }
    }
}

/// A locale profile for decimal, percent, currency and unit values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NumberFormatOptions {
    /// BCP 47 language tag.
    pub locale: String,
    /// Number style.
    pub style: NumberStyle,
    /// Override the locale's numbering system, e.g. "hanidec".
    pub numbering_system: Option<String>,
    /// Pad the integer with leading zeros to this width (1 to 21).
    pub minimum_integer_digits: Option<usize>,
    /// Minimum significant digits, including trailing zeros.
    pub minimum_significant_digits: Option<usize>,
    /// Maximum significant digits. Takes precedence over fractional precision.
    pub maximum_significant_digits: Option<usize>,
    /// Standard, compact, scientific or engineering display.
    pub notation: NumberNotation,
    /// Optional minimum fraction digits.
    pub minimum_fraction_digits: Option<usize>,
    /// Optional maximum fraction digits.
    pub maximum_fraction_digits: Option<usize>,
    /// Whether to print digit groups.
    pub grouping: bool,
    /// Whether negative currency values use parentheses.
    pub accounting: bool,
}

impl Default for NumberFormatOptions {
    fn default() -> Self {
        Self {
            locale: "en-US".into(),
            style: NumberStyle::Decimal,
            notation: NumberNotation::Standard,
            numbering_system: None,
            minimum_integer_digits: None,
            minimum_significant_digits: None,
            maximum_significant_digits: None,
            minimum_fraction_digits: None,
            maximum_fraction_digits: None,
            grouping: true,
            accounting: false,
        }
    }
}

// tools/number-intl.ts shares both layouts and localized text across regions.
#[derive(Deserialize)]
struct Data {
    currencies: Vec<String>,
    digits: Vec<usize>,
    units: Vec<String>,
    numbering: HashMap<String, String>,
    tags: HashMap<String, usize>,
    profiles: Vec<Profile>,
    rows: Vec<Vec<i32>>,
    forms: Vec<Vec<usize>>,
    patterns: Vec<Vec<usize>>,
    tokens: Vec<(String, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    decimal: String,
    group: String,
    threshold: usize,
    primary: usize,
    secondary: usize,
    currency_decimal: String,
    currency_group: String,
    minus: String,
    negative: usize,
    exponent: String,
    percent: [usize; 2],
    powers: [(i32, usize); 13],
    currency_layouts: [usize; 8],
    symbols: usize,
    currency_names: usize,
    short: usize,
    long: usize,
    plural: usize,
    padded_plural: usize,
    system: String,
    approximate: String,
    ranges: [(String, bool); 5],
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("intl.json")).expect("generated number profiles")
    })
}

impl Data {
    // Insert the numeric parts once, leaving standalone words without digits.
    fn apply(&self, id: usize, mut number: Vec<NumberPart>, currency: &str) -> Vec<NumberPart> {
        use NumberPartKind::*;
        let mut parts = Vec::new();
        for &token in &self.patterns[id] {
            let (kind, value) = &self.tokens[token];
            let kind = match kind.as_str() {
                "number" => {
                    parts.append(&mut number);
                    continue;
                }
                "currency" => Currency,
                "minusSign" => MinusSign,
                "percentSign" => PercentSign,
                "unit" => Unit,
                "compact" => Compact,
                _ => Literal,
            };
            parts.push(NumberPart::new(
                kind,
                if kind == Currency && value.is_empty() {
                    currency
                } else {
                    value
                },
            ));
        }
        parts
    }
}

impl Profile {
    // Index into the same integer and fractional probes as tools/number-intl.ts.
    fn plural(&self, integer: &str, fraction: &str) -> usize {
        let integer = integer.trim_start_matches('0');
        let integer = if integer.is_empty() { "0" } else { integer };
        let end = &integer[integer.len().saturating_sub(2)..];
        let last = end.parse::<usize>().unwrap_or(0);
        let significant = fraction.trim_end_matches('0');
        let (row, index) = if !significant.is_empty() {
            let sample = match (integer, significant) {
                ("0", "1") => 201,
                ("1", "1") => 202,
                ("2", "1") => 203,
                ("0", "5") => 204,
                _ => 200,
            };
            (self.plural, sample)
        } else if integer.len() > 6 && integer.ends_with("000000") {
            (self.plural, 205)
        } else {
            let row = if fraction.is_empty() {
                self.plural
            } else {
                self.padded_plural
            };
            (row, if integer.len() > 2 { 100 + last } else { last })
        };
        data().rows[row][index] as usize
    }
}

// Decimal point position relative to the shortest round-tripping digits.
// Moving the point in decimal avoids overflow on percent values and keeps
// decimal half ties distinct from the adjacent floating point values.
struct DecimalDigits {
    digits: Vec<u8>,
    point: i32,
}

impl DecimalDigits {
    fn new(value: f64, percent: bool) -> Self {
        let raw = value.abs().to_string();
        let point = raw.find('.').unwrap_or(raw.len());
        let mut digits: Vec<u8> = raw.bytes().filter(|&c| c != b'.').collect();
        let Some(first) = digits.iter().position(|&d| d != b'0') else {
            return Self {
                digits: vec![b'0'],
                point: 1,
            };
        };
        digits.drain(..first);
        Self {
            digits,
            point: point as i32 - first as i32 + if percent { 2 } else { 0 },
        }
    }

    fn round(&mut self, keep: i32) {
        if keep < 0 {
            self.digits.clear();
            self.digits.push(b'0');
            self.point = 1;
            return;
        }
        let keep = keep as usize;
        let Some(&next) = self.digits.get(keep) else {
            return;
        };
        self.digits.truncate(keep);
        if next >= b'5' {
            for digit in self.digits.iter_mut().rev() {
                if *digit < b'9' {
                    *digit += 1;
                    return;
                }
                *digit = b'0';
            }
            self.digits.insert(0, b'1');
            self.point += 1;
        }
    }

    fn split(self, scale: i32, min: i32) -> (String, String) {
        let point = self.point - scale;
        let mut digits = "0".repeat((1 - point).max(0) as usize);
        digits.extend(self.digits.into_iter().map(char::from));
        let width = point.max(1) as usize;
        let total = width + min.max(0) as usize;
        if digits.len() < total {
            digits.push_str(&"0".repeat(total - digits.len()));
        }
        while digits.len() > total && digits.ends_with('0') {
            digits.pop();
        }
        let fraction = digits.split_off(width);
        (digits, fraction)
    }
}

impl NumberFormatOptions {
    /// Constructs a decimal formatter for a language tag.
    pub fn new(locale: impl Into<String>) -> Self {
        Self {
            locale: crate::text::to_locale(&locale.into()).unwrap_or_else(|| "en-US".into()),
            ..Self::default()
        }
    }

    fn profile(&self) -> (&'static Profile, &'static str) {
        let data = data();
        let tag = self.locale.to_ascii_lowercase();
        let (mut base, extensions) = tag.split_once("-u-").unwrap_or((&tag, ""));
        let mut keywords = extensions.split('-');
        let requested = self.numbering_system.as_deref().or_else(|| {
            keywords.find(|&key| key == "nu")?;
            keywords.next()
        });
        let profile = loop {
            if let Some(system) = requested
                && let Some(&i) = data.tags.get(&format!("{base}-u-nu-{system}"))
            {
                break &data.profiles[i];
            }
            if let Some(&i) = data.tags.get(base) {
                break &data.profiles[i];
            }
            let Some((prefix, _)) = base.rsplit_once('-') else {
                break &data.profiles[data.tags["en"]];
            };
            base = prefix;
        };
        let digits = requested
            .and_then(|key| data.numbering.get(key))
            .unwrap_or(&data.numbering[&profile.system]);
        (profile, digits)
    }

    fn currency(&self) -> Option<usize> {
        match &self.style {
            NumberStyle::Currency(code) | NumberStyle::CurrencyName(code) => data()
                .currencies
                .binary_search(&code.to_ascii_uppercase())
                .ok(),
            _ => None,
        }
    }

    fn digits(&self) -> (usize, usize) {
        let (min, max) = match &self.style {
            NumberStyle::Percent => (0, 0),
            NumberStyle::Currency(_) | NumberStyle::CurrencyName(_) => {
                let digits = self.currency().map_or(2, |i| data().digits[i]);
                (digits, digits)
            }
            _ => (0, 3),
        };
        let default_min = self.maximum_fraction_digits.map_or(min, |max| min.min(max));
        let min = self.minimum_fraction_digits.unwrap_or(default_min).min(100);
        (
            min,
            self.maximum_fraction_digits.unwrap_or(max).clamp(min, 100),
        )
    }

    pub(crate) fn with_step_precision(mut self, step: f64) -> Self {
        if self.maximum_fraction_digits.is_none() && self.maximum_significant_digits.is_none() {
            let (_, max) = self.digits();
            let places = super::decimals_of(step);
            let places = if self.style == NumberStyle::Percent {
                places.saturating_sub(2)
            } else {
                places
            };
            self.maximum_fraction_digits = Some(max.max(places));
        }
        self
    }

    fn scale(&self, profile: &Profile, point: i32) -> (i32, Option<usize>) {
        match self.notation {
            NumberNotation::Compact if point > 3 => {
                let (scale, layout) = profile.powers[(point as usize - 4).min(12)];
                (scale, Some(layout))
            }
            NumberNotation::Scientific => (point - 1, None),
            NumberNotation::Engineering => ((point - 1).div_euclid(3) * 3, None),
            _ => (0, None),
        }
    }

    /// Formats a finite value. Empty and nonfinite values display as an empty string.
    #[must_use]
    pub fn format(&self, value: Option<f64>) -> String {
        let parts = self.format_to_parts(value);
        let mut text = String::new();
        // Intl can omit the numeric part and its sign for a standalone word.
        if value.is_some_and(|n| n < 0.)
            && !parts.is_empty()
            && !parts.iter().any(|p| p.kind == NumberPartKind::Integer)
        {
            let signed = self.format_to_parts(Some(-3.));
            if let Some(index) = signed
                .iter()
                .position(|p| p.kind == NumberPartKind::MinusSign)
            {
                for p in &signed[..=index] {
                    text.push_str(&p.value);
                }
            }
        }
        for p in parts {
            text.push_str(&p.value);
        }
        text
    }

    /// Formats a finite value into digits, separators, and other display segments.
    #[must_use]
    pub fn format_to_parts(&self, value: Option<f64>) -> Vec<NumberPart> {
        use NumberPartKind::*;
        let Some(value) = value.filter(|x| x.is_finite()) else {
            return Vec::new();
        };
        let (profile, digits) = self.profile();
        let digits: Vec<_> = digits.chars().collect();
        let localize =
            |text: &str| -> String { text.bytes().map(|n| digits[(n - b'0') as usize]).collect() };
        let mut number = DecimalDigits::new(value, self.style == NumberStyle::Percent);
        let (scale, _) = self.scale(profile, number.point);
        let significant =
            self.maximum_significant_digits.is_some() || self.minimum_significant_digits.is_some();
        let compact_default = self.notation == NumberNotation::Compact
            && self.maximum_fraction_digits.is_none()
            && self.minimum_fraction_digits.is_none();
        let (min, max) = self.digits();
        let keep = if significant {
            self.maximum_significant_digits.unwrap_or(21).clamp(1, 21) as i32
        } else if compact_default {
            (number.point - scale).max(2)
        } else {
            number.point - scale + max as i32
        };
        number.round(keep);
        let (scale, compact) = self.scale(profile, number.point);
        let min = if significant {
            self.minimum_significant_digits.unwrap_or(1).clamp(1, 21) as i32
                - (number.point - scale)
        } else if compact_default {
            0
        } else {
            min as i32
        };
        let (mut integer, fraction) = number.split(scale, min);
        let width = self.minimum_integer_digits.unwrap_or(1).clamp(1, 21);
        if width > integer.len() {
            integer.insert_str(0, &"0".repeat(width - integer.len()));
        }
        let mut parts = Vec::new();
        let (group, decimal) = if matches!(
            self.style,
            NumberStyle::Currency(_) | NumberStyle::CurrencyName(_)
        ) {
            (&profile.currency_group, &profile.currency_decimal)
        } else {
            (&profile.group, &profile.decimal)
        };
        let mut start = 0;
        let threshold = if self.notation == NumberNotation::Compact {
            5
        } else {
            profile.threshold
        };
        if self.grouping && threshold > 0 && integer.len() >= threshold {
            for at in 1..integer.len() {
                let remaining = integer.len() - at;
                if remaining >= profile.primary
                    && (remaining - profile.primary).is_multiple_of(profile.secondary)
                {
                    parts.push(NumberPart::new(Integer, localize(&integer[start..at])));
                    parts.push(NumberPart::new(Group, group));
                    start = at;
                }
            }
        }
        parts.push(NumberPart::new(Integer, localize(&integer[start..])));
        if !fraction.is_empty() {
            parts.push(NumberPart::new(Decimal, decimal));
            parts.push(NumberPart::new(Fraction, localize(&fraction)));
        }
        if let Some(layout) = compact {
            parts = data().apply(layout, parts, "");
        } else if matches!(
            self.notation,
            NumberNotation::Scientific | NumberNotation::Engineering
        ) {
            parts.push(NumberPart::new(ExponentSeparator, &profile.exponent));
            if scale < 0 {
                parts.push(NumberPart::new(ExponentMinusSign, &profile.minus));
            }
            parts.push(NumberPart::new(
                ExponentInteger,
                localize(&scale.abs().to_string()),
            ));
        }
        let negative = usize::from(value.is_sign_negative());
        let data = data();
        let named = |row: usize, index: usize, parts| {
            let form = data.rows[row][index] as usize;
            let layout = data.forms[form][profile.plural(&integer, &fraction)];
            data.apply(layout, parts, "")
        };
        match &self.style {
            NumberStyle::Decimal => {}
            NumberStyle::Percent => return data.apply(profile.percent[negative], parts, ""),
            NumberStyle::Currency(code) => {
                let symbol = self
                    .currency()
                    .and_then(|i| usize::try_from(data.rows[profile.symbols][i]).ok())
                    .map_or_else(
                        || code.to_ascii_uppercase(),
                        |id| data.tokens[data.patterns[id][0]].1.clone(),
                    );
                let layout = usize::from(symbol.starts_with(char::is_alphabetic)) * 4
                    + usize::from(self.accounting) * 2
                    + negative;
                return data.apply(profile.currency_layouts[layout], parts, &symbol);
            }
            NumberStyle::CurrencyName(code) => {
                if let Some(i) = self.currency() {
                    parts = named(profile.currency_names, i, parts);
                } else {
                    parts.push(NumberPart::new(Literal, " "));
                    parts.push(NumberPart::new(Currency, code.to_ascii_uppercase()));
                }
            }
            NumberStyle::Unit(unit) | NumberStyle::UnitLong(unit) => {
                if let Some(i) = data.units.iter().position(|u| u == unit) {
                    let row = if matches!(self.style, NumberStyle::UnitLong(_)) {
                        profile.long
                    } else {
                        profile.short
                    };
                    parts = named(row, i, parts);
                } else {
                    parts.push(NumberPart::new(Literal, " "));
                    parts.push(NumberPart::new(Unit, unit));
                }
            }
        }
        if negative == 1 && parts.iter().any(|p| p.kind == Integer) {
            data.apply(profile.negative, parts, "")
        } else {
            parts
        }
    }
    /// Formats both endpoints with the locale's range separator and shared affixes.
    #[must_use]
    pub fn format_range(&self, start: f64, end: f64) -> String {
        use NumberPartKind::*;
        if !start.is_finite() || !end.is_finite() {
            return String::new();
        }
        let mut left = self.format_to_parts(Some(start));
        let mut right = self.format_to_parts(Some(end));
        let (profile, _) = self.profile();
        let style = match self.style {
            NumberStyle::Percent => 1,
            NumberStyle::Currency(_) => 2,
            NumberStyle::CurrencyName(_) | NumberStyle::Unit(_) | NumberStyle::UnitLong(_) => 3,
            NumberStyle::Decimal if self.notation == NumberNotation::Compact => 4,
            NumberStyle::Decimal => 0,
        };
        let (separator, collapse) = &profile.ranges[style];
        let separator = if start < 0. && end < 0. {
            " – "
        } else if left == right {
            let mut text = String::new();
            if left.iter().any(|p| p.kind == Integer) {
                text.push_str(&profile.approximate);
            }
            for p in left {
                text.push_str(&p.value);
            }
            return text;
        } else if start.is_sign_negative() != end.is_sign_negative() {
            " – "
        } else {
            if *collapse {
                let affix = |p: &NumberPart| {
                    matches!(p.kind, Currency | PercentSign | Unit | Compact | Literal)
                };
                let prefix = left
                    .iter()
                    .zip(&right)
                    .take_while(|(a, b)| a == b && affix(a))
                    .count();
                let suffix = left
                    .iter()
                    .rev()
                    .zip(right.iter().rev())
                    .take_while(|(a, b)| a == b && affix(a))
                    .count();
                if prefix + suffix < left.len().min(right.len()) {
                    right.drain(..prefix);
                    left.truncate(left.len() - suffix);
                }
            }
            separator
        };
        left.into_iter()
            .map(|p| p.value)
            .chain(std::iter::once(separator.to_owned()))
            .chain(right.into_iter().map(|p| p.value))
            .collect()
    }

    pub(crate) fn parse(&self, text: &str) -> Option<f64> {
        super::parse::parse(self, text)
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
    fn is_partial(&self, text: &str) -> bool {
        self.is_partial_with_sign(text, true)
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
    fn is_partial_with_sign(&self, text: &str, allow_negative: bool) -> bool {
        super::parse::partial(self, text, allow_negative)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
mod tests {
    use super::*;

    use crate::number::{NumberFormat, format_number, format_number_range, format_number_to_parts};

    #[test]
    fn regional_number_symbols_and_currency_names_round_trip() {
        let mx = NumberFormatOptions::new("es-MX");
        assert_eq!(mx.format(Some(1234.5)), "1,234.5");
        assert_eq!(mx.parse("1,234.5"), Some(1234.5));
        let mut fr = NumberFormatOptions::new("fr-FR");
        fr.style = NumberStyle::CurrencyName("CAD".into());
        assert_eq!(fr.format(Some(2.)), "2,00 dollars canadiens");
        assert_eq!(fr.parse("2,00 dollars canadiens"), Some(2.));
    }

    #[test]
    fn public_number_formatter_normalizes_posix_locale_and_falls_back() {
        for locale in ["en_US", "en_US.UTF-8", "en-US@posix"] {
            let formatter = crate::number::number_formatter(Some(locale), None);
            assert_eq!(formatter.locale, "en-US");
            assert_eq!(format_number(Some(1234.), Some(locale), None), "1,234");
        }
        assert_eq!(format_number(Some(1234.), Some("??"), None), "1,234");
    }

    #[test]
    fn scientific_parts_preserve_negative_exponents_and_rounding_carry() {
        let mut format = NumberFormatOptions::new("en");
        format.notation = NumberNotation::Scientific;
        assert_eq!(format.format(Some(2500.)), "2.5E3");
        assert_eq!(format.format(Some(0.0000345)), "3.45E-5");
        assert_eq!(format.format(Some(9999.9)), "1E4");
        assert_eq!(format.format(Some(0.)), "0E0");
        assert_eq!(format.parse("2.5E3"), None);
        assert_eq!(
            format.format_to_parts(Some(0.1))[2].kind,
            NumberPartKind::ExponentMinusSign
        );
        format.notation = NumberNotation::Engineering;
        assert_eq!(format.format(Some(0.000042)), "42E-6");
    }

    #[test]
    fn format_number_locale_and_custom() {
        assert_eq!(
            NumberFormatOptions::default().format(Some(1234.5)),
            "1,234.5"
        );
        assert_eq!(
            NumberFormatOptions::new("de-DE").format(Some(1234.5)),
            "1.234,5"
        );
        assert_eq!(
            format_number(
                Some(3.0),
                None,
                Some(NumberFormat::Custom(&|n| format!("{n} items")))
            ),
            "3 items"
        );
        assert_eq!(NumberFormatOptions::default().format(None), "");
    }

    #[test]
    fn display_precision_follows_step_and_currency_defaults() {
        let decimal = NumberFormatOptions::default();
        assert_eq!(
            decimal
                .clone()
                .with_step_precision(0.0001)
                .format(Some(0.0001)),
            "0.0001"
        );
        assert_eq!(
            decimal
                .clone()
                .with_step_precision(1.0)
                .format(Some(1.23456)),
            "1.235"
        );
        let percent = NumberFormatOptions {
            style: NumberStyle::Percent,
            ..decimal.clone()
        };
        assert_eq!(
            percent.with_step_precision(0.001).format(Some(0.125)),
            "12.5%"
        );
        let usd = NumberFormatOptions {
            style: NumberStyle::Currency("USD".into()),
            ..decimal.clone()
        };
        assert_eq!(
            usd.clone().with_step_precision(1.0).format(Some(1.2345)),
            "$1.23"
        );
        assert_eq!(
            usd.with_step_precision(0.001).format(Some(1.2345)),
            "$1.235"
        );
        let jpy = NumberFormatOptions {
            style: NumberStyle::Currency("JPY".into()),
            ..decimal
        };
        assert_eq!(jpy.with_step_precision(1.0).format(Some(1234.5)), "¥1,235");
    }

    #[test]
    fn parse_plain_grouped_and_partial_edits() {
        let en = NumberFormatOptions::default();
        for (text, value) in [
            ("1234.5", Some(1234.5)),
            ("1,234.5", Some(1234.5)),
            ("-.5", Some(-0.5)),
            ("", None),
            ("abc", None),
            ("1.2.3", None),
            ("1,234.98,7654", None),
        ] {
            assert_eq!(en.parse(text), value, "{text}");
        }
        for (text, valid) in [
            ("-", true),
            ("1.", true),
            ("1.5,", false),
            ("1,234.5", true),
            ("1a", false),
        ] {
            assert_eq!(en.is_partial(text), valid, "{text}");
        }
        assert!(!en.is_partial_with_sign("-1", false));
        assert_eq!(NumberFormatOptions::new("de-DE").parse("1,5.3"), None);
        assert_eq!(
            NumberFormatOptions::new("fr-FR").parse("1 234,5"),
            Some(1234.5)
        );
        assert_eq!(NumberFormatOptions::new("fr-FR").parse("12.5"), Some(12.5));
    }

    #[test]
    fn parse_local_digits_signs_and_style_symbols() {
        for (locale, text, value) in [
            ("ja-JP", "１２", 12.0),
            ("ja-JP", "１２．５", 12.5),
            ("zh-CN", "１，２３４", 1234.0),
            ("ja-JP", "－１２", -12.0),
            ("ar-EG", "١٢٣", 123.0),
            ("fa-IR", "۱۲", 12.0),
            ("en-US", "−12", -12.0),
            ("fa-IR", "\u{200e}−۱۲", -12.0),
            ("en-US", "12–", -12.0),
        ] {
            assert_eq!(
                NumberFormatOptions::new(locale).parse(text),
                Some(value),
                "{text}"
            );
        }
        for (locale, style, text, value) in [
            ("ja-JP", NumberStyle::Currency("JPY".into()), "￥１２", 12.0),
            (
                "en-US",
                NumberStyle::Currency("USD".into()),
                "$1,234.50",
                1234.5,
            ),
            ("en-US", NumberStyle::Currency("USD".into()), "-$5", -5.0),
            (
                "de-DE",
                NumberStyle::Currency("EUR".into()),
                "1.234,50 €",
                1234.5,
            ),
            ("en-US", NumberStyle::Percent, "50%", 0.5),
            ("en-US", NumberStyle::Percent, "12.5", 0.125),
            ("en-US", NumberStyle::Unit("kilometer".into()), "5 km", 5.0),
        ] {
            let format = NumberFormatOptions {
                style,
                ..NumberFormatOptions::new(locale)
            };
            assert_eq!(format.parse(text), Some(value), "{text}");
        }
        let usd = NumberFormatOptions {
            style: NumberStyle::Currency("USD".into()),
            ..NumberFormatOptions::default()
        };
        assert!(usd.is_partial("$1,2"));
    }

    #[test]
    fn formats_shared_range_affixes_and_custom_text() {
        let usd = NumberFormatOptions {
            style: NumberStyle::Currency("USD".into()),
            maximum_fraction_digits: Some(0),
            ..NumberFormatOptions::default()
        };
        assert_eq!(usd.format_range(5.0, 10.0), "$5 – $10");
        assert_eq!(
            format_number_range(
                1.0,
                3.0,
                None,
                Some(NumberFormat::Custom(&|n| format!("{n} km")))
            ),
            "1 km – 3 km"
        );
        assert_eq!(usd.format_range(1.0, f64::NAN), "");
    }

    #[test]
    fn long_unit_and_currency_plural_forms_round_trip() {
        for (locale, cases) in [
            (
                "ru",
                &[
                    (1.0, "1 километр"),
                    (2.0, "2 километра"),
                    (5.0, "5 километров"),
                    (21.0, "21 километр"),
                    (50.0, "50 километров"),
                    (1.5, "1,5 километра"),
                ][..],
            ),
            (
                "pl",
                &[
                    (1.0, "1 kilometr"),
                    (2.0, "2 kilometry"),
                    (5.0, "5 kilometrów"),
                    (22.0, "22 kilometry"),
                    (1.5, "1,5 kilometra"),
                ][..],
            ),
        ] {
            let format = NumberFormatOptions {
                style: NumberStyle::UnitLong("kilometer".into()),
                ..NumberFormatOptions::new(locale)
            };
            for &(value, text) in cases {
                assert_eq!(format.format(Some(value)), text);
                assert_eq!(format.parse(text), Some(value));
            }
        }
        let euro = NumberFormatOptions {
            style: NumberStyle::CurrencyName("EUR".into()),
            ..NumberFormatOptions::new("lt")
        };
        assert_eq!(euro.format(Some(2.0)), "2,00 eurai");
        assert_eq!(euro.parse(&euro.format(Some(2.0))), Some(2.0));
        assert_eq!(euro.parse("1,50 euro"), Some(1.5));
    }

    #[test]
    fn standalone_unit_words_round_trip_with_signs() {
        for (locale, word) in [("ar", "يومان"), ("he", "יומיים")] {
            let mut days = NumberFormatOptions {
                style: NumberStyle::UnitLong("day".into()),
                ..NumberFormatOptions::new(locale)
            };
            assert_eq!(days.format(Some(2.0)), word);
            assert_eq!(days.format_range(2.0, 2.0), word);
            assert_ne!(days.format(Some(-2.0)), word);
            for value in [2.0, -2.0, 3.0] {
                let text = days.format(Some(value));
                assert_eq!(days.parse(&text), Some(value));
                assert!(days.is_partial(&text));
                assert_eq!(days.is_partial_with_sign(&text, false), value > 0.0);
            }
            days.maximum_fraction_digits = Some(0);
            assert_eq!(days.parse(&days.format(Some(2.0))), Some(2.0));
        }
        let hanidec = NumberFormatOptions::new("zh-u-nu-hanidec");
        assert_eq!(hanidec.format(Some(-2.0)), "-二");
        assert_eq!(hanidec.parse("-二"), Some(-2.0));
    }

    #[test]
    fn arabic_currency_preserves_direction_sign_and_suffix_in_display_and_edits() {
        use NumberPartKind::*;

        for (locale, code, accounting, amount, text) in [
            ("ar-EG", "EUR", false, 1234.5, "\u{200f}١٬٢٣٤٫٥٠\u{a0}€"),
            (
                "ar-EG",
                "EUR",
                true,
                -1234.5,
                "\u{061c}-\u{200f}١٬٢٣٤٫٥٠\u{a0}€",
            ),
            (
                "ar-SA",
                "USD",
                false,
                -12.,
                "\u{061c}-\u{200f}١٢٫٠٠\u{a0}US$",
            ),
            (
                "ar-EG-u-nu-latn",
                "EUR",
                false,
                -12.,
                "\u{200f}\u{200e}-12.00\u{a0}€",
            ),
            ("ar", "EUR", true, -12., "(\u{061c}12.00€)"),
            ("ar", "USD", true, 12., "\u{061c}12.00\u{a0}US$"),
        ] {
            let format = NumberFormatOptions {
                style: NumberStyle::Currency(code.into()),
                accounting,
                ..NumberFormatOptions::new(locale)
            };
            assert_eq!(format.format(Some(amount)), text, "{locale} {code}");
            assert_eq!(format.parse(text), Some(amount), "{locale} {code}");
            assert!(format.is_partial(text));
        }

        let format = NumberFormatOptions {
            style: NumberStyle::Currency("EUR".into()),
            ..NumberFormatOptions::new("ar-EG")
        };
        let parts = format.format_to_parts(Some(-12.));
        assert_eq!(format.format_range(5., 10.), "\u{200f}٥٫٠٠–١٠٫٠٠\u{a0}€");
        assert_eq!(
            format.format_range(-10., 10.),
            "\u{061c}-\u{200f}١٠٫٠٠\u{a0}€ – \u{200f}١٠٫٠٠\u{a0}€"
        );
        assert_eq!(
            format.format_range(-10., -5.),
            "\u{061c}-\u{200f}١٠٫٠٠\u{a0}€ – \u{061c}-\u{200f}٥٫٠٠\u{a0}€"
        );
        assert_eq!(
            parts
                .iter()
                .map(|part| (part.kind, part.value.as_str()))
                .collect::<Vec<_>>(),
            [
                (Literal, "\u{061c}"),
                (MinusSign, "-"),
                (Literal, "\u{200f}"),
                (Integer, "١٢"),
                (Decimal, "٫"),
                (Fraction, "٠٠"),
                (Literal, "\u{a0}"),
                (Currency, "€")
            ]
        );
    }

    #[test]
    fn format_number_parts_preserves_display_order() {
        use NumberPartKind::*;
        let usd = NumberFormatOptions {
            style: NumberStyle::Currency("USD".into()),
            ..NumberFormatOptions::default()
        };
        let parts = usd.format_to_parts(Some(1234.5));
        assert_eq!(
            parts.iter().map(|part| part.kind).collect::<Vec<_>>(),
            [Currency, Integer, Group, Integer, Decimal, Fraction]
        );
        assert_eq!(
            parts.into_iter().map(|part| part.value).collect::<String>(),
            "$1,234.50"
        );
        assert_eq!(
            format_number_to_parts(
                Some(2.0),
                None,
                Some(NumberFormat::Custom(&|n| format!("{n}×")))
            ),
            [NumberPart::new(Literal, "2×")]
        );
        assert!(usd.format_to_parts(None).is_empty());
    }

    #[test]
    fn localized_editing_and_step_precision() {
        let de = NumberFormatOptions::new("de-DE");
        assert_eq!(de.format(Some(1234.5)), "1.234,5");
        assert_eq!(de.parse("1.234,5"), Some(1234.5));
        assert_eq!(de.parse("1,5.3"), None);
        assert_eq!(
            NumberFormatOptions::new("fr-FR").parse("1 234,5"),
            Some(1234.5)
        );
        assert_eq!(
            NumberFormatOptions::new("de-CH").parse("1’234.5"),
            Some(1234.5)
        );
        assert_eq!(
            NumberFormatOptions::new("ja-JP").parse("－１２．５"),
            Some(-12.5)
        );
        assert_eq!(NumberFormatOptions::new("ar-EG").parse("١٢٣"), Some(123.0));
        let percent = NumberFormatOptions {
            style: NumberStyle::Percent,
            ..de
        }
        .with_step_precision(0.0025);
        assert_eq!(percent.format(Some(0.0025)), "0,25\u{a0}%");
        assert_eq!(percent.parse("12,5 %"), Some(0.125));
    }

    #[test]
    fn percent_parsing_keeps_decimal_precision() {
        let percent = NumberFormatOptions {
            style: NumberStyle::Percent,
            ..NumberFormatOptions::new("de-DE")
        };
        assert_eq!(percent.parse("12,5 %"), Some(0.125));
        assert_eq!(percent.parse("14,2"), Some(0.142));
        assert_eq!(percent.parse("0,29 %"), Some(0.0029));
        assert_eq!(percent.parse("%"), None);
        assert_eq!(
            NumberFormatOptions {
                grouping: false,
                maximum_fraction_digits: Some(0),
                ..NumberFormatOptions::new("de-DE")
            }
            .parse("1,5"),
            Some(1.5)
        );
        assert_eq!(
            NumberFormatOptions {
                style: NumberStyle::Percent,
                ..NumberFormatOptions::default()
            }
            .format_range(-0.05, -0.02),
            "-5% – -2%"
        );
    }

    #[test]
    fn accounting_and_currency() {
        let usd = NumberFormatOptions {
            style: NumberStyle::Currency("USD".into()),
            accounting: true,
            ..NumberFormatOptions::default()
        };
        assert_eq!(usd.format(Some(-1234.56)), "($1,234.56)");
        assert_eq!(usd.parse("($1,234.56)"), Some(-1234.56));
        assert!(usd.is_partial("($1"));
        assert_eq!(usd.parse("($1"), Some(1.));
        let jpy = NumberFormatOptions {
            style: NumberStyle::Currency("JPY".into()),
            ..NumberFormatOptions::default()
        };
        assert_eq!(jpy.format(Some(1234.5)), "¥1,235");
    }
}
