/// Parses the unlocalized slash-separated values used in slider form state.
#[must_use]
#[doc(alias = "parseRange")]
pub fn parse_range(text: &str) -> Option<Vec<f64>> {
    text.split('/').map(parse_value).collect()
}

fn parse_value(text: &str) -> Option<f64> {
    let text = text.trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
    let prefix = text.get(..2).map(str::to_ascii_lowercase);
    let radix = match prefix.as_deref() {
        Some("0x") => 16,
        Some("0o") => 8,
        Some("0b") => 2,
        _ => return text.parse::<f64>().ok().filter(|value| value.is_finite()),
    };
    let digits = &text[2..];
    if digits.is_empty() {
        return None;
    }
    digits.chars().try_fold(0.0, |number, digit| {
        let result = number * f64::from(radix) + f64::from(digit.to_digit(radix)?);
        result.is_finite().then_some(result)
    })
}
