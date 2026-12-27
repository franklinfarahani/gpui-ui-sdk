use unicode_normalization::UnicodeNormalization;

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
    /// Decimal, scientific or engineering display.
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
            minimum_fraction_digits: None,
            maximum_fraction_digits: None,
            grouping: true,
            accounting: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Grouping {
    Strict,
    Strip,
}

struct Symbols {
    decimal: char,
    group: char,
    zero: char,
    minus: char,
    spaced: bool,
    indian: bool,
}

impl NumberFormatOptions {
    /// Constructs a decimal formatter for a language tag.
    pub fn new(locale: impl Into<String>) -> Self {
        Self {
            locale: crate::text::to_locale(&locale.into()).unwrap_or_else(|| "en-US".into()),
            ..Self::default()
        }
    }

    fn symbols(&self) -> Symbols {
        let locale = self.locale.to_ascii_lowercase();
        let language = locale.split('-').next().unwrap_or_default();
        let spaced = matches!(
            language,
            "fr" | "de" | "ru" | "pl" | "lt" | "sv" | "fi" | "nb" | "uk" | "cs" | "tr"
        );
        let (decimal, group) = if language == "es"
            && locale.split('-').any(|region| {
                matches!(
                    region,
                    "mx" | "us" | "pe" | "do" | "gt" | "pa" | "pr" | "sv" | "hn" | "ni"
                )
            }) {
            ('.', ',')
        } else if locale.starts_with("de-ch") || locale.starts_with("it-ch") {
            ('.', '’')
        } else {
            match language {
                "fr" => (',', '\u{202f}'),
                "ru" | "pl" | "lt" | "sv" | "fi" | "nb" | "uk" | "cs" => (',', '\u{a0}'),
                "de" | "es" | "it" | "pt" | "nl" | "tr" | "id" | "da" => (',', '.'),
                "ar" | "fa" => ('٫', '٬'),
                _ => ('.', ','),
            }
        };
        let zero = match language {
            _ if locale.contains("-nu-latn") => '0',
            "ar" if locale != "ar" && !locale.starts_with("ar-u-")
                || locale.contains("-nu-arab") =>
            {
                '٠'
            }
            "fa" => '۰',
            "bn" => '০',
            _ => '0',
        };
        let (decimal, group) = if zero == '0' && decimal == '٫' {
            ('.', ',')
        } else {
            (decimal, group)
        };
        Symbols {
            decimal,
            group,
            zero,
            minus: if matches!(language, "fa" | "lt" | "sv" | "fi" | "nb") {
                '−'
            } else {
                '-'
            },
            spaced,
            indian: locale.contains("-in") || matches!(language, "hi" | "bn"),
        }
    }

    fn currency_symbol(&self, code: &str) -> String {
        let locale = self.locale.to_ascii_lowercase();
        match code {
            "USD" if locale.starts_with("en") => "$",
            "USD" => "US$",
            "EUR" => "€",
            "GBP" => "£",
            "JPY" if locale.starts_with("ja") => "￥",
            "JPY" => "¥",
            "CNY" if locale.starts_with("zh") => "¥",
            "CNY" => "CN¥",
            "INR" => "₹",
            "KRW" => "₩",
            _ => code,
        }
        .to_owned()
    }

    fn digits(&self) -> (usize, usize) {
        let (min, max) = match &self.style {
            NumberStyle::Percent => (0, 0),
            NumberStyle::Currency(code) | NumberStyle::CurrencyName(code) => {
                let digits = match code.as_str() {
                    "JPY" | "KRW" | "VND" | "CLP" => 0,
                    "KWD" | "BHD" | "JOD" | "OMR" | "TND" => 3,
                    _ => 2,
                };
                (digits, digits)
            }
            _ => (0, 3),
        };
        let default_min = self.maximum_fraction_digits.map_or(min, |max| min.min(max));
        let min = self.minimum_fraction_digits.unwrap_or(default_min).min(340);
        (
            min,
            self.maximum_fraction_digits.unwrap_or(max).clamp(min, 340),
        )
    }

    /// Widens display precision to preserve a step in value units.
    #[must_use]
    pub fn with_step_precision(mut self, step: f64) -> Self {
        let (_, max) = self.digits();
        let decimal = step.abs().to_string();
        let places = decimal
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len());
        let places = if self.style == NumberStyle::Percent {
            places.saturating_sub(2)
        } else {
            places
        };
        self.maximum_fraction_digits = Some(max.max(places));
        self
    }

    /// Formats a finite value. Empty and nonfinite values display as an empty string.
    #[must_use]
    pub fn format(&self, value: Option<f64>) -> String {
        self.format_to_parts(value)
            .into_iter()
            .map(|part| part.value)
            .collect()
    }

    /// Formats a finite value into digits, separators, and other display segments.
    #[must_use]
    pub fn format_to_parts(&self, value: Option<f64>) -> Vec<NumberPart> {
        use NumberPartKind::*;

        let Some(value) = value.filter(|x| x.is_finite()) else {
            return Vec::new();
        };
        let symbols = self.symbols();
        let percent = self.style == NumberStyle::Percent;
        let mut exponent = 0_i32;
        let scaled = if self.notation == NumberNotation::Standard {
            value.abs() * if percent { 100. } else { 1. }
        } else if value == 0. {
            0.
        } else {
            // Decimal decomposition also works at subnormal magnitudes, where
            // computing 10^exponent in f64 can underflow.
            let decimal = format!("{:e}", value.abs());
            let Some((digits, power)) = decimal.split_once('e') else {
                return Vec::new();
            };
            let (Ok(digits), Ok(power)) = (digits.parse::<f64>(), power.parse::<i32>()) else {
                return Vec::new();
            };
            exponent = power + if percent { 2 } else { 0 };
            let shift = if self.notation == NumberNotation::Engineering {
                exponent.rem_euclid(3)
            } else {
                0
            };
            exponent -= shift;
            digits * 10_f64.powi(shift)
        };
        let (min, max) = self.digits();
        let multiplier = 10_f64.powi(max as i32);
        let shifted = scaled * multiplier;
        let mut rounded = if max <= 15 && shifted.is_finite() {
            let half = shifted.floor() + 0.5;
            let adjusted = if (shifted - half).abs() <= (shifted * f64::EPSILON).min(0.125) {
                half
            } else {
                shifted
            };
            adjusted.round() / multiplier
        } else {
            scaled
        };
        match self.notation {
            NumberNotation::Scientific if rounded >= 10. => {
                rounded = 1.;
                exponent += 1;
            }
            NumberNotation::Engineering if rounded >= 1000. => {
                rounded = 1.;
                exponent += 3;
            }
            _ => {}
        }
        let raw = format!("{rounded:.max$}");
        let (integer, fraction) = raw.split_once('.').unwrap_or((&raw, ""));
        let fraction = &fraction[..fraction
            .trim_end_matches('0')
            .len()
            .max(min)
            .min(fraction.len())];
        let locale = self.locale.to_ascii_lowercase();
        let language = locale.split('-').next().unwrap_or_default();
        let hanidec = locale.contains("-nu-hanidec");
        let localize = |digits: &str| -> String {
            digits
                .chars()
                .map(|ch| {
                    let Some(digit) = ch.to_digit(10) else {
                        return ch;
                    };
                    if hanidec {
                        return ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九']
                            [digit as usize];
                    }
                    char::from_u32(u32::from(symbols.zero) + digit).unwrap_or(ch)
                })
                .collect()
        };

        let mut parts = Vec::new();
        let arabic_currency = language == "ar" && matches!(self.style, NumberStyle::Currency(_));
        let arabic_digits = symbols.zero == '٠';
        let latin_accounting = arabic_currency && !arabic_digits && self.accounting;
        let accounting = value.is_sign_negative()
            && self.accounting
            && !(arabic_currency && arabic_digits)
            && matches!(
                self.style,
                NumberStyle::Currency(_) | NumberStyle::CurrencyName(_)
            );
        // The Arabic currency patterns place the direction mark on different
        // sides of the sign for the arab and latn numbering systems.
        if latin_accounting {
            parts.push(NumberPart::new(
                Literal,
                if accounting { "(\u{061c}" } else { "\u{061c}" },
            ));
        } else if accounting {
            parts.push(NumberPart::new(Literal, "("));
        } else if value.is_sign_negative() {
            let direction = match language {
                "ar" if arabic_digits => "\u{061c}",
                "ar" if arabic_currency => "\u{200f}\u{200e}",
                "ar" | "fa" | "he" => "\u{200e}",
                _ => "",
            };
            if !direction.is_empty() {
                parts.push(NumberPart::new(Literal, direction));
            }
            parts.push(NumberPart::new(MinusSign, symbols.minus));
        }
        if arabic_currency && !latin_accounting && (arabic_digits || !value.is_sign_negative()) {
            parts.push(NumberPart::new(Literal, "\u{200f}"));
        }

        let mut currency_suffix = None;
        if let NumberStyle::Currency(code) = &self.style {
            let symbol = self.currency_symbol(code);
            if arabic_currency
                || symbols.spaced
                || matches!(language, "es" | "it" | "pt" | "nl" | "da")
            {
                currency_suffix = Some(symbol);
            } else {
                let needs_space = symbol == *code;
                parts.push(NumberPart::new(Currency, symbol));
                if needs_space {
                    parts.push(NumberPart::new(Literal, "\u{a0}"));
                }
            }
        }

        if self.notation == NumberNotation::Standard
            && let NumberStyle::UnitLong(unit) = &self.style
            && let Some((word, _)) = standalone_units(language, unit)
                .iter()
                .find(|(_, number)| f64::from(*number) == rounded && fraction.is_empty())
        {
            parts.push(NumberPart::new(Unit, *word));
            return parts;
        }

        let mut group_start = 0;
        for index in 1..integer.len() {
            let remaining = integer.len() - index;
            if self.grouping
                && (remaining == 3
                    || if symbols.indian {
                        remaining > 3 && (remaining - 3).is_multiple_of(2)
                    } else {
                        remaining.is_multiple_of(3)
                    })
            {
                parts.push(NumberPart::new(
                    Integer,
                    localize(&integer[group_start..index]),
                ));
                parts.push(NumberPart::new(Group, symbols.group));
                group_start = index;
            }
        }
        parts.push(NumberPart::new(Integer, localize(&integer[group_start..])));
        if !fraction.is_empty() {
            parts.push(NumberPart::new(Decimal, symbols.decimal));
            parts.push(NumberPart::new(Fraction, localize(fraction)));
        }
        if self.notation != NumberNotation::Standard {
            parts.push(NumberPart::new(ExponentSeparator, "E"));
            if exponent < 0 {
                parts.push(NumberPart::new(ExponentMinusSign, symbols.minus));
            }
            parts.push(NumberPart::new(
                ExponentInteger,
                localize(&exponent.abs().to_string()),
            ));
        }
        match &self.style {
            NumberStyle::Decimal => {}
            NumberStyle::Percent => {
                if matches!(
                    language,
                    "de" | "fr" | "ru" | "lt" | "sv" | "fi" | "nb" | "uk" | "cs" | "es"
                ) && !locale.starts_with("de-ch")
                {
                    parts.push(NumberPart::new(Literal, "\u{a0}"));
                }
                let symbol = if symbols.decimal == '٫' { '٪' } else { '%' };
                parts.push(NumberPart::new(PercentSign, symbol));
                if language == "ar" && symbols.zero == '٠' {
                    parts.push(NumberPart::new(Literal, "\u{061c}"));
                }
            }
            NumberStyle::Currency(_) => {
                if let Some(symbol) = currency_suffix {
                    if !latin_accounting || symbol.starts_with(char::is_alphabetic) {
                        parts.push(NumberPart::new(Literal, "\u{a0}"));
                    }
                    parts.push(NumberPart::new(Currency, symbol));
                }
            }
            NumberStyle::CurrencyName(code) => {
                let names = currency_names(language, code);
                let index = currency_plural(language, rounded);
                parts.push(NumberPart::new(Literal, " "));
                parts.push(NumberPart::new(Currency, names[index]));
            }
            NumberStyle::Unit(unit) => {
                parts.push(NumberPart::new(Literal, " "));
                parts.push(NumberPart::new(Unit, unit_symbol(unit)));
            }
            NumberStyle::UnitLong(unit) => {
                let names = long_unit_names(language, unit);
                let plural = unit_plural(language, rounded, !fraction.is_empty());
                parts.push(NumberPart::new(Literal, " "));
                parts.push(NumberPart::new(Unit, names[plural]));
            }
        }
        if accounting {
            parts.push(NumberPart::new(Literal, ")"));
        }
        parts
    }

    /// Formats a range, displaying a shared currency, unit, or percent affix once.
    #[must_use]
    pub fn format_range(&self, start: f64, end: f64) -> String {
        if !start.is_finite() || !end.is_finite() {
            return String::new();
        }
        let mut left = self.format_to_parts(Some(start));
        let mut right = self.format_to_parts(Some(end));
        let both_negative = start < 0.0 && end < 0.0;
        if !start.is_sign_negative() && !end.is_sign_negative() {
            let affix = |part: &NumberPart| {
                matches!(
                    part.kind,
                    NumberPartKind::Currency | NumberPartKind::PercentSign | NumberPartKind::Unit
                )
            };
            if left.first() == right.first()
                && right.first().is_some_and(affix)
                && right
                    .iter()
                    .any(|part| part.kind == NumberPartKind::Integer)
            {
                let end = 1 + right[1..]
                    .iter()
                    .take_while(|part| part.kind == NumberPartKind::Literal)
                    .count();
                right.drain(..end);
            } else if let (Some(left_affix), Some(right_affix)) =
                (left.iter().rposition(affix), right.iter().rposition(affix))
            {
                let space = left[..left_affix]
                    .iter()
                    .rev()
                    .take_while(|part| part.kind == NumberPartKind::Literal)
                    .count();
                if left[left_affix] == right[right_affix] && left_affix > space {
                    left.truncate(left_affix - space);
                    if left.first() == right.first()
                        && right
                            .first()
                            .is_some_and(|part| part.kind == NumberPartKind::Literal)
                    {
                        right.remove(0);
                    }
                }
            }
        }
        let mixed_arabic_currency = start.is_sign_negative() != end.is_sign_negative()
            && matches!(self.style, NumberStyle::Currency(_))
            && self
                .locale
                .split('-')
                .next()
                .is_some_and(|tag| tag.eq_ignore_ascii_case("ar"));
        let separator = if both_negative || mixed_arabic_currency {
            " – "
        } else {
            "–"
        };
        left.into_iter()
            .map(|part| part.value)
            .chain(std::iter::once(separator.to_owned()))
            .chain(right.into_iter().map(|part| part.value))
            .collect()
    }

    /// Parses a finite localized value.
    #[must_use]
    pub fn parse(&self, text: &str) -> Option<f64> {
        self.parse_with_grouping(text, Grouping::Strict)
    }

    pub(super) fn parse_with_grouping(&self, text: &str, grouping: Grouping) -> Option<f64> {
        let mut normalized = self.normalize(text, false, grouping)?;
        if self.style == NumberStyle::Percent {
            // Parse at the right scale in one conversion to avoid double rounding.
            normalized.push_str("e-2");
        }
        normalized.parse::<f64>().ok().filter(|n| n.is_finite())
    }

    /// Tests whether text is a complete number or an unfinished numeric edit.
    #[must_use]
    pub fn is_partial(&self, text: &str) -> bool {
        self.is_partial_with_sign(text, true)
    }

    /// Tests an edit with optional support for negative values.
    #[must_use]
    pub fn is_partial_with_sign(&self, text: &str, allow_negative: bool) -> bool {
        self.is_partial_with_grouping(text, allow_negative, Grouping::Strict)
    }

    pub(super) fn is_partial_with_grouping(
        &self,
        text: &str,
        allow_negative: bool,
        grouping: Grouping,
    ) -> bool {
        self.normalize(text, true, grouping)
            .is_some_and(|text| allow_negative || !text.starts_with('-'))
    }

    fn normalize(&self, text: &str, partial: bool, grouping: Grouping) -> Option<String> {
        let symbols = self.symbols();
        let text: String = text
            .nfkc()
            .filter(|ch| {
                !matches!(
                    ch,
                    '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
            })
            .collect();
        let mut text = text.trim().replace(['−', '‒', '–', '﹣', '－'], "-");
        let language = self
            .locale
            .split('-')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if let NumberStyle::UnitLong(unit) = &self.style {
            let word = text.split_whitespace().collect::<String>();
            let (sign, word) = word
                .strip_prefix('-')
                .map_or(("", word.as_str()), |word| ("-", word));
            if let Some((_, value)) = standalone_units(&language, unit)
                .iter()
                .find(|(name, _)| *name == word)
            {
                return Some(format!("{sign}{value}"));
            }
        }
        let negative = self.accounting
            && matches!(
                self.style,
                NumberStyle::Currency(_) | NumberStyle::CurrencyName(_)
            )
            && text.starts_with('(');
        if negative {
            text = text.strip_prefix('(')?.to_owned();
            if text.ends_with(')') {
                text.pop();
            } else if !partial {
                return None;
            }
        }
        let mut sign = None;
        if text.starts_with(['-', '+']) {
            sign = text.chars().next();
            text.remove(0);
        }
        let mut bare = text.trim();
        let mut affixes = match &self.style {
            NumberStyle::Currency(code) | NumberStyle::CurrencyName(code) => vec![
                self.currency_symbol(code).nfkc().collect::<String>(),
                code.clone(),
            ],
            NumberStyle::Unit(unit) => {
                vec![unit_symbol(unit).nfkc().collect(), unit.nfkc().collect()]
            }
            NumberStyle::UnitLong(unit) => long_unit_names(&language, unit)
                .into_iter()
                .chain(
                    standalone_units(&language, unit)
                        .iter()
                        .map(|(word, _)| *word),
                )
                .map(|name| name.nfkc().collect())
                .collect(),
            NumberStyle::Percent => vec!["%".into(), "٪".into()],
            NumberStyle::Decimal => Vec::new(),
        };
        if let NumberStyle::CurrencyName(code) = &self.style {
            affixes.extend(currency_names(&language, code).map(str::to_owned));
        }
        affixes.sort_by_key(|affix| std::cmp::Reverse(affix.len()));
        for affix in &affixes {
            if affix.is_empty() {
                continue;
            }
            if let Some(rest) = bare
                .strip_prefix(affix)
                .or_else(|| bare.strip_suffix(affix))
            {
                bare = rest.trim();
                break;
            }
            if partial && affix.starts_with(bare) {
                bare = "";
                break;
            }
        }
        if bare.starts_with(['-', '+']) && sign.is_none() && !negative {
            sign = bare.chars().next();
            bare = &bare[1..];
        }
        if sign.is_none()
            && !negative
            && let Some(number) = bare
                .strip_suffix('-')
                .filter(|n| n.chars().any(|ch| digit(ch).is_some()))
        {
            sign = Some('-');
            bare = number.trim_end();
        }
        if negative && sign.is_some() {
            return None;
        }
        let mut result = String::new();
        if negative {
            result.push('-');
        } else if let Some(sign) = sign {
            result.push(sign);
        }
        let space_group = symbols.group.is_whitespace();
        if grouping == Grouping::Strip
            && !space_group
            && bare
                .split_once(symbols.decimal)
                .is_some_and(|(_, fraction)| fraction.contains(symbols.group))
        {
            return None;
        }
        let mut decimal = false;
        let mut grouped = false;
        for ch in bare.chars() {
            let is_group = ch == symbols.group || (symbols.group == '’' && ch == '\'');
            if (ch.is_whitespace() && (grouping == Grouping::Strip || !space_group))
                || (grouping == Grouping::Strip && is_group)
            {
                continue;
            }
            if let Some(digit) = digit(ch) {
                result.push(digit);
                grouped = false;
            } else if ch == symbols.decimal || (ch == '.' && symbols.group != '.') {
                if decimal || grouped {
                    return None;
                }
                decimal = true;
                result.push('.');
            } else if is_group || (space_group && ch.is_whitespace()) {
                if decimal || grouped || !result.ends_with(|ch: char| ch.is_ascii_digit()) {
                    return None;
                }
                grouped = true;
            } else {
                return None;
            }
        }
        if grouped && !partial {
            return None;
        }
        Some(result)
    }
}

fn currency_names<'a>(language: &str, code: &'a str) -> [&'a str; 4] {
    match (language, code) {
        ("fr", "CAD") => [
            "dollar canadien",
            "dollars canadiens",
            "dollars canadiens",
            "dollars canadiens",
        ],
        ("ru", "JPY") => [
            "японская иена",
            "японские иены",
            "японских иен",
            "японские иены",
        ],
        ("lt", "EUR") => ["euras", "eurai", "eurų", "euro"],
        ("en", "USD") => ["US dollar", "US dollars", "US dollars", "US dollars"],
        ("en", "EUR") => ["euro", "euros", "euros", "euros"],
        ("en", "JPY") => ["Japanese yen"; 4],
        ("en", "GBP") => [
            "British pound",
            "British pounds",
            "British pounds",
            "British pounds",
        ],
        _ => [code; 4],
    }
}

fn currency_plural(language: &str, value: f64) -> usize {
    match language {
        "fr" => usize::from(value >= 2.),
        "ru" => unit_plural(language, value, value.fract() != 0.0),
        "lt" if value.fract() != 0.0 => 3,
        "lt" if (11.0..=19.0).contains(&(value % 100.0)) || value % 10.0 == 0.0 => 2,
        "lt" if value % 10.0 == 1.0 => 0,
        _ => usize::from(value != 1.0),
    }
}

fn long_unit_names<'a>(language: &str, unit: &'a str) -> [&'a str; 4] {
    match (language, unit) {
        ("ru", "kilometer") => ["километр", "километра", "километров", "километра"],
        ("pl", "kilometer") => ["kilometr", "kilometry", "kilometrów", "kilometra"],
        ("ar", "day") => ["يوم", "أيام", "يومًا", "يوم"],
        ("he", "day") => ["יום", "ימים", "ימים", "ימים"],
        ("en", "kilometer") => ["kilometer", "kilometers", "kilometers", "kilometers"],
        ("en", "day") => ["day", "days", "days", "days"],
        _ => [unit; 4],
    }
}

fn standalone_units(language: &str, unit: &str) -> &'static [(&'static str, u8)] {
    match (language, unit) {
        ("ar", "day") => &[("يوم", 1), ("يومان", 2)],
        ("he", "day") => &[("יומיים", 2)],
        _ => &[],
    }
}

fn unit_plural(language: &str, value: f64, has_fraction: bool) -> usize {
    let last = value % 10.0;
    let last_two = value % 100.0;
    match language {
        "ru" | "pl" if has_fraction => 3,
        "ru" if last == 1.0 && last_two != 11.0 => 0,
        "pl" if value == 1.0 => 0,
        "ru" | "pl" if (2.0..=4.0).contains(&last) && !(12.0..=14.0).contains(&last_two) => 1,
        "ru" | "pl" => 2,
        "ar" if value.fract() == 0.0 && (3.0..=10.0).contains(&last_two) => 1,
        "ar" if value.fract() == 0.0 && (11.0..=99.0).contains(&last_two) => 2,
        "ar" => 3,
        _ => usize::from(value != 1.0 || has_fraction),
    }
}

fn unit_symbol(unit: &str) -> &str {
    match unit {
        "millimeter" => "mm",
        "centimeter" => "cm",
        "meter" => "m",
        "kilometer" => "km",
        "kilometer-per-hour" => "km/h",
        "mile-per-hour" => "mph",
        "milligram" => "mg",
        "gram" => "g",
        "kilogram" => "kg",
        "milliliter" => "mL",
        "liter" => "L",
        "kilobyte" => "kB",
        "megabyte" => "MB",
        "gigabyte" => "GB",
        "terabyte" => "TB",
        "celsius" => "°C",
        "fahrenheit" => "°F",
        _ => unit,
    }
}

fn digit(ch: char) -> Option<char> {
    if ch.is_ascii_digit() {
        return Some(ch);
    }
    for zero in ['٠', '۰', '০', '०'] {
        if let Some(offset) = u32::from(ch)
            .checked_sub(u32::from(zero))
            .filter(|n| *n < 10)
        {
            return char::from_digit(offset, 10);
        }
    }
    "〇一二三四五六七八九"
        .chars()
        .position(|digit| digit == ch)
        .and_then(|index| char::from_digit(index as u32, 10))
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
        assert_eq!(usd.format_range(5.0, 10.0), "$5–10");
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
            assert_eq!(days.format_range(2.0, 2.0), format!("{word}–{word}"));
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
        assert_eq!(usd.parse("($1"), None);
        let jpy = NumberFormatOptions {
            style: NumberStyle::Currency("JPY".into()),
            ..NumberFormatOptions::default()
        };
        assert_eq!(jpy.format(Some(1234.5)), "¥1,235");
    }
}
