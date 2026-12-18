// JavaScript's `Math` semantics where they differ from Rust's: NaN wins in
// `min`/`max`, +0 beats -0, `round` breaks ties upward, `hypot` scales.

pub(super) fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_positive() { a } else { b }
    } else if a > b {
        a
    } else {
        b
    }
}

pub(super) fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_negative() { a } else { b }
    } else if a < b {
        a
    } else {
        b
    }
}

pub(super) fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

pub(super) fn sign(value: f64) -> f64 {
    if value == 0.0 || value.is_nan() {
        value
    } else {
        value.signum()
    }
}

pub(super) fn hypot(values: &[f64]) -> f64 {
    let mut largest = 0.0_f64;
    let mut one_nan = false;
    for value in values {
        let size = value.abs();
        if size == f64::INFINITY {
            return f64::INFINITY;
        }
        if size.is_nan() {
            one_nan = true;
        } else if size > largest {
            largest = size;
        }
    }
    if one_nan {
        return f64::NAN;
    }
    if largest == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for value in values {
        let scaled = value / largest;
        let summand = scaled * scaled - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * largest
}

// `Number.prototype.toFixed`, with ties away from zero on the exact value.
pub(super) fn to_fixed(value: f64, places: usize) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.abs() >= 1e21 {
        return number_to_string(value);
    }
    let value = if value == 0.0 { 0.0 } else { value };
    let mut text = format!("{value:.places$}");
    // An exact decimal tie times this power of two is an odd integer; one more
    // than a multiple of four is the tie Rust rounds to even, downward.
    let midpoint = value.abs() * 2.0_f64.powi(places as i32 + 1);
    if midpoint % 4.0 == 1.0
        && let Some(digit) = text.pop()
    {
        text.push((digit as u8 + 1) as char);
    }
    text
}

// `String(value)` for the magnitudes `toFixed` hands to it.
fn number_to_string(value: f64) -> String {
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let text = format!("{value:e}");
    match text.split_once('e') {
        Some((mantissa, exponent)) if !exponent.starts_with('-') => {
            format!("{mantissa}e+{exponent}")
        }
        _ => text,
    }
}

// `Number.prototype.toString(16)` for the integers `Math.round` gives.
pub(super) fn to_hex_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return number_to_string(value);
    }
    let magnitude = format!("{:x}", value.abs() as u128);
    if value < 0.0 {
        format!("-{magnitude}")
    } else {
        magnitude
    }
}

// The characters JavaScript's `trim()` and `\s` take as whitespace.
pub(super) fn is_space(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

pub(super) fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

// `text.split(/\s+/)`.
pub(super) fn split_spaces(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(is_space) {
        parts.push(&rest[..start]);
        rest = rest[start..].trim_start_matches(is_space);
    }
    parts.push(rest);
    parts
}
