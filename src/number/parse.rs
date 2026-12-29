use super::{NumberFormatOptions, NumberPartKind, NumberStyle, decimals_of, round_to};
use std::{
    cell::RefCell,
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

struct Symbols {
    group: String,
    decimal: String,
    strip: Vec<String>,
    digits: HashMap<char, char>,
    divisor: f64,
    words: HashMap<String, f64>,
}

thread_local! {
    static SYMBOLS: RefCell<HashMap<NumberFormatOptions, Symbols>> =
        RefCell::new(HashMap::new());
}

fn with_symbols<R>(options: &NumberFormatOptions, read: impl FnOnce(&Symbols) -> R) -> R {
    SYMBOLS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(symbols) = cache.get(options) {
            return read(symbols);
        }
        read(
            cache
                .entry(options.clone())
                .or_insert_with(|| Symbols::new(options)),
        )
    })
}

impl Symbols {
    fn new(options: &NumberFormatOptions) -> Self {
        use NumberPartKind::*;

        // Sample the formatter's plural forms, affixes and separators.
        let mut parts = Vec::new();
        let mut words = HashMap::new();
        for sample in [
            -12345.6, 12345.6, 0., 1., 2., 3., 5., 11., 21., 22., 1.5, 0.1,
        ] {
            let sample_parts = options.format_to_parts(Some(sample));
            if sample > 0.
                && sample.fract() == 0.
                && !sample_parts.iter().any(|part| part.kind == Integer)
            {
                let text: String = sample_parts
                    .iter()
                    .map(|part| part.value.as_str())
                    .collect();
                words.entry(word_key(&text)).or_insert(sample);
            }
            parts.extend(sample_parts);
        }

        let mut strip = Vec::new();
        let mut seen = HashSet::new();
        for part in &parts {
            if matches!(part.kind, Currency | PercentSign | Unit | Literal) {
                let value = part.value.trim_matches(is_space);
                if !value.is_empty() && seen.insert(value) {
                    strip.push(value.to_owned());
                }
            }
        }
        strip.sort_by_key(|value| Reverse(value.encode_utf16().count()));

        // Even a format that hides decimals or grouping accepts the
        // numbering system's separators.
        let mut decimal_options = NumberFormatOptions {
            locale: options.locale.clone(),
            numbering_system: options.numbering_system.clone(),
            minimum_fraction_digits: Some(1),
            ..Default::default()
        };
        let separators = decimal_options.format_to_parts(Some(12345.6));
        let separator = |kind, fallback: &str| {
            parts
                .iter()
                .chain(&separators)
                .find(|part| part.kind == kind)
                .map_or_else(|| fallback.to_owned(), |part| part.value.clone())
        };
        let group = separator(Group, ",");
        let decimal = separator(Decimal, ".");

        decimal_options.grouping = false;
        decimal_options.minimum_fraction_digits = None;
        let digits = ('0'..='9')
            .filter_map(|ascii| {
                let digit = f64::from(ascii.to_digit(10)?);
                let formatted = decimal_options.format(Some(digit));
                let mut chars = formatted.chars();
                let ch = chars.next()?;
                chars.next().is_none().then_some((ch, ascii))
            })
            .collect();

        Self {
            group,
            decimal,
            strip,
            digits,
            divisor: if options.style == NumberStyle::Percent {
                100.
            } else {
                1.
            },
            words,
        }
    }

    fn word_value(&self, text: &str) -> Option<f64> {
        let key = word_key(text);
        if let Some(key) = key.strip_prefix('-') {
            self.words.get(key).map(|value| -*value)
        } else {
            self.words.get(&key).copied()
        }
    }

    fn normalize(&self, text: &str) -> Option<String> {
        let mut text: String = text
            .chars()
            .filter(|&ch| !is_format_character(ch))
            .map(normalize_char)
            .collect();
        let trimmed = text.trim_matches(is_space);
        let parenthesized = trimmed
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
            .is_some_and(|text| !text.contains(['\n', '\r', '\u{2028}', '\u{2029}']));
        text = text
            .chars()
            .map(|ch| self.digits.get(&ch).copied().unwrap_or(ch))
            .collect();

        for symbol in &self.strip {
            text = text.replace(symbol, "");
        }
        let group_is_space = self.group.chars().all(is_space);
        if !group_is_space {
            if text
                .split_once(&self.decimal)
                .is_some_and(|(_, fraction)| fraction.contains(&self.group))
            {
                return None;
            }
            text = text.replace(&self.group, "");
        }
        text.retain(|ch| !is_space(ch));
        if matches!(self.group.as_str(), "'" | "’") {
            text.retain(|ch| !matches!(ch, '\'' | '’'));
        }
        if self.decimal != "." {
            if self.group == "." {
                text.retain(|ch| ch != '.');
            }
            text = text.replace(&self.decimal, ".");
        }
        if text.starts_with(|ch: char| ch.is_ascii_digit()) && text.ends_with('-') {
            text.pop();
            text.insert(0, '-');
        }
        if text.starts_with('+') {
            text.remove(0);
        }
        if parenthesized {
            text.retain(|ch| !matches!(ch, '(' | ')'));
            text.insert(0, '-');
        }
        Some(text)
    }
}

fn is_space(ch: char) -> bool {
    // ECMAScript whitespace and line terminators, including the BOM.
    matches!(ch, '\u{0009}'..='\u{000D}' | ' ' | '\u{00A0}' | '\u{1680}'
        | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}'
        | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

fn is_format_character(ch: char) -> bool {
    matches!(ch, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn normalize_minus(ch: char) -> char {
    match ch {
        '\u{2212}' | '\u{2012}' | '\u{2013}' | '\u{FE63}' | '\u{FF0D}' => '-',
        _ => ch,
    }
}

fn normalize_char(ch: char) -> char {
    match ch {
        '\u{FE62}' | '\u{FF0B}' => '+',
        '０'..='９' | '，' | '．' => char::from_u32(u32::from(ch) - 0xFEE0).unwrap_or(ch),
        _ => normalize_minus(ch),
    }
}

fn word_key(text: &str) -> String {
    text.chars()
        .filter(|&ch| !is_format_character(ch) && !is_space(ch))
        .map(normalize_minus)
        .collect()
}

// Accept the pinned partial grammar. The complete parser also requires a digit.
fn valid_ascii(text: &str) -> bool {
    let text = text.strip_prefix('-').unwrap_or(text);
    let mut decimal = false;
    for ch in text.chars() {
        if ch == '.' && !decimal {
            decimal = true;
        } else if !ch.is_ascii_digit() {
            return false;
        }
    }
    true
}

pub(super) fn parse(options: &NumberFormatOptions, text: &str) -> Option<f64> {
    with_symbols(options, |symbols| {
        if let Some(value) = symbols.word_value(text) {
            return Some(value / symbols.divisor);
        }
        let normalized = symbols.normalize(text)?;
        if !valid_ascii(&normalized) {
            return None;
        }
        let number: f64 = normalized.parse().ok()?;
        let value = number / symbols.divisor;
        value
            .is_finite()
            .then(|| round_to(value, decimals_of(number) + 2))
    })
}

pub(super) fn partial(options: &NumberFormatOptions, text: &str, allow_negative: bool) -> bool {
    with_symbols(options, |symbols| {
        if let Some(value) = symbols.word_value(text) {
            return allow_negative || value >= 0.;
        }
        symbols
            .normalize(text)
            .is_some_and(|text| valid_ascii(&text) && (allow_negative || !text.starts_with('-')))
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
mod tests {
    use super::*;

    #[test]
    fn normalizes_only_the_pinned_characters_and_strips_groups() {
        let en = NumberFormatOptions::default();
        for (input, expected) in [
            ("１，２３４．５", Some(1234.5)),
            ("1,,234,.5", Some(1234.5)),
            ("1.2,3", None),
            ("1²", None),
            ("①", None),
            ("(1)", Some(-1.)),
            ("(1", None),
            ("(\n1)", None),
            ("(\t1)", Some(-1.)),
            ("1-", Some(-1.)),
        ] {
            assert_eq!(parse(&en, input), expected, "{input:?}");
            assert_eq!(partial(&en, input, true), expected.is_some(), "{input:?}");
            assert_eq!(
                partial(&en, input, false),
                expected.is_some_and(|value| value >= 0.),
                "{input:?}"
            );
        }
        for input in ["", ".", "−", "-.", ","] {
            assert_eq!(parse(&en, input), None, "{input:?}");
            assert!(partial(&en, input, true), "{input:?}");
        }
    }

    #[test]
    fn reads_sampled_affixes_and_fallback_separators() {
        let usd = NumberFormatOptions {
            style: NumberStyle::Currency("USD".into()),
            accounting: true,
            ..Default::default()
        };
        assert_eq!(parse(&usd, "12$34"), Some(1234.));
        assert_eq!(parse(&usd, "($1"), Some(1.));
        assert_eq!(parse(&usd, "($1,234.56)"), Some(-1234.56));

        let percent = NumberFormatOptions {
            locale: "de".into(),
            style: NumberStyle::Percent,
            grouping: false,
            maximum_fraction_digits: Some(0),
            ..Default::default()
        };
        assert_eq!(parse(&percent, "12,5 %"), Some(0.125));

        let french = NumberFormatOptions::new("fr-FR");
        assert_eq!(parse(&french, "1  234,5"), Some(1234.5));
        let swiss = NumberFormatOptions::new("de-CH");
        assert_eq!(parse(&swiss, "1’'234.5"), Some(1234.5));
    }

    #[test]
    fn reads_numbering_system_digits_and_signed_standalone_units() {
        let han = NumberFormatOptions {
            locale: "zh".into(),
            numbering_system: Some("hanidec".into()),
            ..Default::default()
        };
        assert_eq!(parse(&han, "一二"), Some(12.));
        assert_eq!(parse(&han, "十二"), None);

        let days = NumberFormatOptions {
            locale: "ar".into(),
            style: NumberStyle::UnitLong("day".into()),
            ..Default::default()
        };
        assert_eq!(parse(&days, "يومان"), Some(2.));
        assert_eq!(parse(&days, "\u{200e}-يومان"), Some(-2.));
        assert!(partial(&days, "يومان", false));
        assert!(!partial(&days, "-يومان", false));
    }
}
