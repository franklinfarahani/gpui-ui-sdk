use super::{Color, ColorSpace, js, names::NAMED_COLORS};

// What a plain number and 100% mean on a channel, and the range CSS clamps it
// to when it parses.
#[derive(Clone, Copy)]
enum Channel {
    Number {
        number: f64,
        percent: f64,
        min: Option<f64>,
        max: Option<f64>,
    },
    Hue,
}

const fn channel(number: f64, percent: f64, min: Option<f64>, max: Option<f64>) -> Channel {
    Channel::Number {
        number,
        percent,
        min,
        max,
    }
}

const RGB: Channel = channel(1.0 / 255.0, 1.0, Some(0.0), Some(1.0));
const PERCENTAGE: Channel = channel(1.0, 100.0, None, None);
const UNIT: Channel = channel(1.0, 1.0, None, None);
const ALPHA: Channel = channel(1.0, 1.0, Some(0.0), Some(1.0));

fn function(name: &str) -> Option<(ColorSpace, [Channel; 3])> {
    use Channel::Hue;
    Some(match name {
        "rgb" => (ColorSpace::Srgb, [RGB, RGB, RGB]),
        "hsl" => (
            ColorSpace::Hsl,
            [Hue, channel(1.0, 100.0, Some(0.0), None), PERCENTAGE],
        ),
        "hwb" => (ColorSpace::Hwb, [Hue, PERCENTAGE, PERCENTAGE]),
        "lab" => (
            ColorSpace::Lab,
            [
                channel(1.0, 100.0, Some(0.0), Some(100.0)),
                channel(1.0, 125.0, None, None),
                channel(1.0, 125.0, None, None),
            ],
        ),
        "lch" => (
            ColorSpace::Lch,
            [
                channel(1.0, 100.0, Some(0.0), Some(100.0)),
                channel(1.0, 150.0, Some(0.0), None),
                Hue,
            ],
        ),
        "oklab" => (
            ColorSpace::Oklab,
            [
                channel(1.0, 1.0, Some(0.0), Some(1.0)),
                channel(1.0, 0.4, None, None),
                channel(1.0, 0.4, None, None),
            ],
        ),
        "oklch" => (
            ColorSpace::Oklch,
            [
                channel(1.0, 1.0, Some(0.0), Some(1.0)),
                channel(1.0, 0.4, Some(0.0), None),
                Hue,
            ],
        ),
        _ => return None,
    })
}

fn predefined(name: &str) -> Option<ColorSpace> {
    Some(match name {
        "srgb" => ColorSpace::Srgb,
        "srgb-linear" => ColorSpace::SrgbLinear,
        "display-p3" => ColorSpace::DisplayP3,
        "xyz" | "xyz-d65" => ColorSpace::XyzD65,
        "xyz-d50" => ColorSpace::XyzD50,
        _ => return None,
    })
}

fn angle(suffix: &str) -> Option<f64> {
    Some(match suffix {
        "" | "deg" => 1.0,
        "grad" => 0.9,
        "rad" => 180.0 / std::f64::consts::PI,
        "turn" => 360.0,
        _ => return None,
    })
}

// `/^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)(%|deg|grad|rad|turn)?$/`,
// split into the number and its suffix.
fn token(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(end);
    end += whole;
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits(end + 1);
        if whole == 0 && fraction == 0 {
            return None;
        }
        end += 1 + fraction;
    } else if whole == 0 {
        return None;
    }
    if bytes.get(end) == Some(&b'e') {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    let (number, suffix) = text.split_at(end);
    matches!(suffix, "" | "%" | "deg" | "grad" | "rad" | "turn").then_some((number, suffix))
}

// One channel's text as a number, `Some(None)` for `none`, or `None` when the
// channel can't take it, like an angle on a lightness.
fn read_channel(text: &str, channel: Channel) -> Option<Option<f64>> {
    if text == "none" {
        return Some(None);
    }
    let (digits, suffix) = token(text)?;
    let value: f64 = digits.parse().ok()?;
    match channel {
        Channel::Hue => {
            let factor = angle(suffix)?;
            Some(Some((((value * factor) % 360.0) + 360.0) % 360.0))
        }
        Channel::Number { .. } if !suffix.is_empty() && suffix != "%" => None,
        Channel::Number {
            number,
            percent,
            min,
            max,
        } => {
            let scaled = if suffix.is_empty() {
                value * number
            } else {
                (value / 100.0) * percent
            };
            Some(Some(js::min(
                max.unwrap_or(f64::INFINITY),
                js::max(min.unwrap_or(f64::NEG_INFINITY), scaled),
            )))
        }
    }
}

fn read_channels(
    texts: &[&str],
    channels: [Channel; 3],
    alpha_text: Option<&str>,
    space: ColorSpace,
) -> Option<Color> {
    if texts.len() != 3 {
        return None;
    }
    let coords = [
        read_channel(texts[0], channels[0]),
        read_channel(texts[1], channels[1]),
        read_channel(texts[2], channels[2]),
    ];
    let opacity = match alpha_text {
        None => Some(Some(1.0)),
        Some(text) => read_channel(text, ALPHA),
    };
    Some(Color {
        space,
        coords: [coords[0]?, coords[1]?, coords[2]?],
        alpha: opacity?.unwrap_or(0.0),
    })
}

fn parse_hex(digits: &str) -> Color {
    let full: String = if digits.len() < 5 {
        digits.chars().flat_map(|digit| [digit, digit]).collect()
    } else {
        digits.into()
    };
    let bytes: Vec<f64> = full
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).unwrap();
            f64::from(u8::from_str_radix(pair, 16).unwrap()) / 255.0
        })
        .collect();
    Color {
        space: ColorSpace::Srgb,
        coords: [Some(bytes[0]), Some(bytes[1]), Some(bytes[2])],
        alpha: bytes.get(3).copied().unwrap_or(1.0),
    }
}

// `body.split("/").map((part) => part.trim())`, destructured into three.
fn split_alpha(body: &str) -> (&str, Option<&str>, Option<&str>) {
    let mut parts = body.split('/').map(js::trim);
    (parts.next().unwrap(), parts.next(), parts.next())
}

fn parse_function(name: &str, body: &str) -> Option<Color> {
    if name == "color" {
        let (channels, alpha_text, extra) = split_alpha(body);
        let parts = js::split_spaces(channels);
        let (space_name, texts) = parts.split_first().unwrap();
        if extra.is_some() {
            return None;
        }
        let space = predefined(space_name)?;
        return read_channels(texts, [UNIT, UNIT, UNIT], alpha_text, space);
    }
    let legacy_name = if name == "rgba" || name == "hsla" {
        &name[..3]
    } else {
        name
    };
    let (space, channels) = function(legacy_name)?;
    if body.contains(',') {
        if space != ColorSpace::Srgb && space != ColorSpace::Hsl {
            return None;
        }
        let parts: Vec<&str> = body.split(',').map(js::trim).collect();
        if parts.len() > 4 || parts.contains(&"none") {
            return None;
        }
        return read_channels(
            &parts[..parts.len().min(3)],
            channels,
            parts.get(3).copied(),
            space,
        );
    }
    let (texts, alpha_text, extra) = split_alpha(body);
    if extra.is_some() {
        return None;
    }
    read_channels(&js::split_spaces(texts), channels, alpha_text, space)
}

/// Reads a CSS color: hex, a named color, `transparent`, or `rgb()`, `hsl()`,
/// `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()` and `color()` in the
/// `srgb`, `srgb-linear`, `display-p3` and `xyz` spaces. The color keeps the
/// space it was written in. Returns `None` for anything else.
#[doc(alias = "parseColor")]
#[must_use]
pub fn parse_color(text: &str) -> Option<Color> {
    read_color(&js::trim(text).to_lowercase())
}

fn is_name(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_lowercase())
}

fn read_color(value: &str) -> Option<Color> {
    if value == "transparent" {
        return Some(Color {
            space: ColorSpace::Srgb,
            coords: [Some(0.0); 3],
            alpha: 0.0,
        });
    }
    if let Some(digits) = value.strip_prefix('#') {
        // `/^#([\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/`
        if matches!(digits.len(), 3 | 4 | 6 | 8)
            && digits
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Some(parse_hex(digits));
        }
    }
    // `/^([a-z]+)\((.*)\)$/`, where `.` stops at a line break.
    if let Some((name, rest)) = value.split_once('(')
        && is_name(name)
        && let Some(body) = rest.strip_suffix(')')
        && !body.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
    {
        return parse_function(name, js::trim(body));
    }
    if !is_name(value) {
        return None;
    }
    let named = NAMED_COLORS.find(&format!(" {value}:"))?;
    let start = named + value.len() + 2;
    Some(parse_hex(&NAMED_COLORS[start..start + 6]))
}
