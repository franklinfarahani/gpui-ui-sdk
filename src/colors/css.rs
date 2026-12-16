use super::{Color, ColorSpace, Rgba, convert_color};
use ColorSpace::*;

#[derive(Clone, Copy)]
enum Channel {
    Hue,
    Number {
        scale: f64,
        percent: f64,
        min: f64,
        max: f64,
    },
}

const fn number(scale: f64, percent: f64, min: f64, max: f64) -> Channel {
    Channel::Number {
        scale,
        percent,
        min,
        max,
    }
}

const UNIT: Channel = number(1.0, 1.0, f64::NEG_INFINITY, f64::INFINITY);
const ALPHA: Channel = number(1.0, 1.0, 0.0, 1.0);
const RGB: Channel = number(1.0 / 255.0, 1.0, 0.0, 1.0);
const PCT: Channel = number(1.0, 100.0, f64::NEG_INFINITY, f64::INFINITY);

fn read_channel(token: &str, channel: Channel) -> Option<Option<f64>> {
    if token == "none" {
        return Some(None);
    }
    let (digits, suffix) = ["grad", "deg", "rad", "turn", "%"]
        .into_iter()
        .find_map(|suffix| token.strip_suffix(suffix).map(|digits| (digits, suffix)))
        .unwrap_or((token, ""));
    let value: f64 = digits.parse().ok()?;
    if !digits.ends_with(|ch: char| ch.is_ascii_digit() || ch == '.') {
        return None;
    }
    let value = match (channel, suffix) {
        (Channel::Hue, "") | (Channel::Hue, "deg") => value,
        (Channel::Hue, "grad") => value * 0.9,
        (Channel::Hue, "rad") => value.to_degrees(),
        (Channel::Hue, "turn") => value * 360.0,
        (
            Channel::Number {
                scale, min, max, ..
            },
            "",
        ) => {
            let value = (value * scale).clamp(min, max);
            return value.is_finite().then_some(Some(value));
        }
        (
            Channel::Number {
                percent, min, max, ..
            },
            "%",
        ) => {
            let value = (value / 100.0 * percent).clamp(min, max);
            return value.is_finite().then_some(Some(value));
        }
        _ => return None,
    };
    value.is_finite().then_some(Some(value.rem_euclid(360.0)))
}

/// Reads CSS hex, named colors and supported CSS Color 4 functions.
pub fn parse_color(text: &str) -> Option<Color> {
    let text = text.trim().to_ascii_lowercase();
    if text == "transparent" {
        return Some(Color::new(Srgb, [0.0; 3], 0.0));
    }
    if text.starts_with('#') {
        return Rgba::from_hex(&text).map(Color::from);
    }
    let Some((name, body)) = text.split_once('(') else {
        let hex = NAMED.split_ascii_whitespace().find_map(|pair| {
            let (name, hex) = pair.split_once(':')?;
            (name == text).then_some(hex)
        })?;
        return Rgba::from_hex(&format!("#{hex}")).map(Color::from);
    };
    let body = body.strip_suffix(')')?;
    if body.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let body = body.trim();
    let legacy = body.contains(',');
    let mut body = body;
    let (space, specs) = match name {
        "rgb" | "rgba" => (Srgb, [RGB; 3]),
        "hsl" | "hsla" => (
            Hsl,
            [Channel::Hue, number(1.0, 100.0, 0.0, f64::INFINITY), PCT],
        ),
        "hwb" => (Hwb, [Channel::Hue, PCT, PCT]),
        "lab" => (
            Lab,
            [
                number(1.0, 100.0, 0.0, 100.0),
                number(1.0, 125.0, f64::NEG_INFINITY, f64::INFINITY),
                number(1.0, 125.0, f64::NEG_INFINITY, f64::INFINITY),
            ],
        ),
        "lch" => (
            Lch,
            [
                number(1.0, 100.0, 0.0, 100.0),
                number(1.0, 150.0, 0.0, f64::INFINITY),
                Channel::Hue,
            ],
        ),
        "oklab" => (
            Oklab,
            [
                ALPHA,
                number(1.0, 0.4, f64::NEG_INFINITY, f64::INFINITY),
                number(1.0, 0.4, f64::NEG_INFINITY, f64::INFINITY),
            ],
        ),
        "oklch" => (
            Oklch,
            [ALPHA, number(1.0, 0.4, 0.0, f64::INFINITY), Channel::Hue],
        ),
        "color" => {
            let (space_name, rest) = body.split_once(|ch: char| ch.is_whitespace())?;
            body = rest;
            let space = match space_name {
                "srgb" => Srgb,
                "srgb-linear" => SrgbLinear,
                "display-p3" => DisplayP3,
                "xyz" | "xyz-d65" => XyzD65,
                "xyz-d50" => XyzD50,
                _ => return None,
            };
            (space, [UNIT; 3])
        }
        _ => return None,
    };
    let channels;
    let alpha;
    if legacy {
        if !matches!(name, "rgb" | "rgba" | "hsl" | "hsla") {
            return None;
        }
        let mut tokens = body.split(',').map(str::trim);
        channels = [tokens.next()?, tokens.next()?, tokens.next()?];
        alpha = tokens.next();
        if tokens.next().is_some() || channels.contains(&"none") || alpha == Some("none") {
            return None;
        }
    } else {
        let (text, opacity) = body
            .split_once('/')
            .map_or((body, None), |(text, alpha)| (text, Some(alpha.trim())));
        let mut tokens = text.split_whitespace();
        channels = [tokens.next()?, tokens.next()?, tokens.next()?];
        if tokens.next().is_some() {
            return None;
        }
        alpha = opacity;
    }
    Some(Color {
        space,
        coords: [
            read_channel(channels[0], specs[0])?,
            read_channel(channels[1], specs[1])?,
            read_channel(channels[2], specs[2])?,
        ],
        alpha: match alpha {
            Some(text) => read_channel(text, ALPHA)?.unwrap_or(0.0),
            None => 1.0,
        },
    })
}

/// CSS serialization syntax.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorFormat {
    /// Hexadecimal sRGB with optional alpha.
    Hex,
    /// The CSS function for a color space. HSV is serialized as HSL.
    Space(ColorSpace),
}

/// Options for CSS serialization.
#[derive(Clone, Copy, Debug)]
pub struct ColorFormatOptions {
    /// Significant digits relative to each coordinate's reference range.
    pub precision: usize,
}

impl Default for ColorFormatOptions {
    fn default() -> Self {
        Self { precision: 5 }
    }
}

fn write_number(value: f64, range: f64, options: ColorFormatOptions) -> String {
    let width = range.log10().floor().max(0.0) as usize + 1;
    let places = options.precision.min(100).saturating_sub(width);
    let mut text = format!("{value:.places$}");
    // A midpoint scaled by this power of two is odd. A remainder of one
    // identifies the ties Rust rounds toward zero and CSS rounds away from it.
    let midpoint = value.abs() * 2.0_f64.powi(places as i32 + 1);
    if midpoint % 4.0 == 1.0
        && let Some(digit) = text.pop()
    {
        text.push((digit as u8 + 1) as char);
    }
    let trimmed = if places == 0 {
        &text
    } else {
        text.trim_end_matches('0').trim_end_matches('.')
    };
    if trimmed == "-0" {
        "0".into()
    } else {
        trimmed.into()
    }
}

/// Formats a color as CSS using its own space when no format is given.
pub fn format_color(
    color: Color,
    format: Option<ColorFormat>,
    options: ColorFormatOptions,
) -> String {
    let format = format.unwrap_or(ColorFormat::Space(color.space));
    let space = match format {
        ColorFormat::Hex => Srgb,
        ColorFormat::Space(Hsv) => Hsl,
        ColorFormat::Space(space) => space,
    };
    let bound = matches!(space, Srgb | Hsl | Hwb);
    let mut fitted = if color.space == space {
        color
    } else {
        let source = if bound {
            Color::new(
                Srgb,
                convert_color(color, Srgb)
                    .values()
                    .map(|v| v.clamp(0.0, 1.0)),
                color.alpha,
            )
        } else {
            color
        };
        let mut converted = convert_color(source, space);
        converted.coords = converted.values().map(Some);
        converted
    };
    if bound {
        for (index, value) in fitted.coords.iter_mut().enumerate() {
            if space == Srgb || index != 0 {
                let max = if space == Srgb { 1.0 } else { 100.0 };
                *value = value.map(|v| v.clamp(0.0, max));
            }
        }
    }
    if format == ColorFormat::Hex {
        return Rgba::from(fitted).to_hex();
    }
    let (name, ranges, scale) = match space {
        Srgb => ("rgb(", [255.0; 3], 255.0),
        Hsl | Hsv => ("hsl(", [360.0, 100.0, 100.0], 1.0),
        Hwb => ("hwb(", [360.0, 100.0, 100.0], 1.0),
        Lab => ("lab(", [100.0, 125.0, 125.0], 1.0),
        Lch => ("lch(", [100.0, 150.0, 360.0], 1.0),
        Oklab => ("oklab(", [1.0, 0.4, 0.4], 1.0),
        Oklch => ("oklch(", [1.0, 0.4, 360.0], 1.0),
        SrgbLinear => ("color(srgb-linear ", [1.0; 3], 1.0),
        DisplayP3 => ("color(display-p3 ", [1.0; 3], 1.0),
        XyzD50 => ("color(xyz-d50 ", [1.0; 3], 1.0),
        XyzD65 => ("color(xyz-d65 ", [1.0; 3], 1.0),
    };
    let mut output = name.to_string();
    for (i, value) in fitted.coords.into_iter().enumerate() {
        if i > 0 {
            output.push(' ');
        }
        if let Some(value) = value {
            output.push_str(&write_number(value * scale, ranges[i], options));
            if i > 0 && matches!(space, Hsl | Hwb) {
                output.push('%');
            }
        } else {
            output.push_str("none");
        }
    }
    if fitted.alpha < 1.0 {
        output.push_str(" / ");
        output.push_str(&write_number(fitted.alpha, 1.0, options));
    }
    output.push(')');
    output
}

const NAMED: &str = concat!(
    " aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 azure:f0ffff beige:f5f5dc ",
    "bisque:ffe4c4 black:000000 blanchedalmond:ffebcd blue:0000ff blueviolet:8a2be2 brown:a52a2a ",
    "burlywood:deb887 cadetblue:5f9ea0 chartreuse:7fff00 chocolate:d2691e coral:ff7f50 ",
    "cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff darkblue:00008b darkcyan:008b8b ",
    "darkgoldenrod:b8860b darkgray:a9a9a9 darkgreen:006400 darkgrey:a9a9a9 darkkhaki:bdb76b ",
    "darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 ",
    "darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b darkslategray:2f4f4f ",
    "darkslategrey:2f4f4f darkturquoise:00ced1 darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff ",
    "dimgray:696969 dimgrey:696969 dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 ",
    "forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc ghostwhite:f8f8ff gold:ffd700 ",
    "goldenrod:daa520 gray:808080 green:008000 greenyellow:adff2f grey:808080 honeydew:f0fff0 ",
    "hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 khaki:f0e68c lavender:e6e6fa ",
    "lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 ",
    "lightcyan:e0ffff lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 ",
    "lightpink:ffb6c1 lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa ",
    "lightslategray:778899 lightslategrey:778899 lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 ",
    "limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 mediumaquamarine:66cdaa ",
    "mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db mediumseagreen:3cb371 ",
    "mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc mediumvioletred:c71585 ",
    "midnightblue:191970 mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead ",
    "navy:000080 oldlace:fdf5e6 olive:808000 olivedrab:6b8e23 orange:ffa500 orangered:ff4500 ",
    "orchid:da70d6 palegoldenrod:eee8aa palegreen:98fb98 paleturquoise:afeeee palevioletred:db7093 ",
    "papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f pink:ffc0cb plum:dda0dd powderblue:b0e0e6 ",
    "purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f royalblue:4169e1 ",
    "saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee sienna:a0522d ",
    "silver:c0c0c0 skyblue:87ceeb slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa ",
    "springgreen:00ff7f steelblue:4682b4 tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 ",
    "turquoise:40e0d0 violet:ee82ee wheat:f5deb3 white:ffffff whitesmoke:f5f5f5 yellow:ffff00 ",
    "yellowgreen:9acd32",
);
