use super::{Color, ColorSpace, convert_color, js};

/// What `format_color` writes: `Hex`, or a space in its CSS syntax. `Srgb`
/// writes `rgb()`, and the spaces without a function of their own write `color()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorFormat {
    /// `"srgb"`.
    #[doc(alias = "srgb")]
    Srgb,
    /// `"srgb-linear"`.
    #[doc(alias = "srgb-linear")]
    SrgbLinear,
    /// `"display-p3"`.
    #[doc(alias = "display-p3")]
    DisplayP3,
    /// `"hsl"`.
    #[doc(alias = "hsl")]
    Hsl,
    /// `"hwb"`.
    #[doc(alias = "hwb")]
    Hwb,
    /// `"lab"`.
    #[doc(alias = "lab")]
    Lab,
    /// `"lch"`.
    #[doc(alias = "lch")]
    Lch,
    /// `"oklab"`.
    #[doc(alias = "oklab")]
    Oklab,
    /// `"oklch"`.
    #[doc(alias = "oklch")]
    Oklch,
    /// `"xyz-d65"`.
    #[doc(alias = "xyz-d65")]
    XyzD65,
    /// `"xyz-d50"`.
    #[doc(alias = "xyz-d50")]
    XyzD50,
    /// `"hex"`.
    #[doc(alias = "hex")]
    Hex,
}

/// Options for `format_color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorFormatOptions {
    /// Significant digits per channel, counted against the channel's range: 5
    /// writes `rgb(212.41 0 52.94)` and `oklch(0.6276 0.2577 29.23)`.
    /// Defaults to 5.
    pub precision: usize,
}

impl Default for ColorFormatOptions {
    fn default() -> Self {
        Self { precision: 5 }
    }
}

struct Syntax {
    name: &'static str,
    scale: f64,
    ranges: [f64; 3],
    percent: bool,
}

const fn syntax(name: &'static str, scale: f64, ranges: [f64; 3], percent: bool) -> Syntax {
    Syntax {
        name,
        scale,
        ranges,
        percent,
    }
}

impl ColorFormat {
    fn space(self) -> ColorSpace {
        match self {
            Self::Hex | Self::Srgb => ColorSpace::Srgb,
            Self::SrgbLinear => ColorSpace::SrgbLinear,
            Self::DisplayP3 => ColorSpace::DisplayP3,
            Self::Hsl => ColorSpace::Hsl,
            Self::Hwb => ColorSpace::Hwb,
            Self::Lab => ColorSpace::Lab,
            Self::Lch => ColorSpace::Lch,
            Self::Oklab => ColorSpace::Oklab,
            Self::Oklch => ColorSpace::Oklch,
            Self::XyzD65 => ColorSpace::XyzD65,
            Self::XyzD50 => ColorSpace::XyzD50,
        }
    }

    // Each format but `Hex` shares its name with a space; `Hsv` writes `hsl()`.
    fn of(space: ColorSpace) -> Self {
        match space {
            ColorSpace::Srgb => Self::Srgb,
            ColorSpace::SrgbLinear => Self::SrgbLinear,
            ColorSpace::DisplayP3 => Self::DisplayP3,
            ColorSpace::Hsl | ColorSpace::Hsv => Self::Hsl,
            ColorSpace::Hwb => Self::Hwb,
            ColorSpace::Lab => Self::Lab,
            ColorSpace::Lch => Self::Lch,
            ColorSpace::Oklab => Self::Oklab,
            ColorSpace::Oklch => Self::Oklch,
            ColorSpace::XyzD65 => Self::XyzD65,
            ColorSpace::XyzD50 => Self::XyzD50,
        }
    }

    fn syntax(self) -> Syntax {
        match self {
            Self::Srgb => syntax("rgb", 255.0, [255.0, 255.0, 255.0], false),
            Self::Hsl => syntax("hsl", 1.0, [360.0, 100.0, 100.0], true),
            Self::Hwb => syntax("hwb", 1.0, [360.0, 100.0, 100.0], true),
            Self::Lab => syntax("lab", 1.0, [100.0, 125.0, 125.0], false),
            Self::Lch => syntax("lch", 1.0, [100.0, 150.0, 360.0], false),
            Self::Oklab => syntax("oklab", 1.0, [1.0, 0.4, 0.4], false),
            Self::Oklch => syntax("oklch", 1.0, [1.0, 0.4, 360.0], false),
            Self::SrgbLinear => syntax("color(srgb-linear", 1.0, [1.0; 3], false),
            Self::DisplayP3 => syntax("color(display-p3", 1.0, [1.0; 3], false),
            Self::XyzD65 => syntax("color(xyz-d65", 1.0, [1.0; 3], false),
            Self::XyzD50 => syntax("color(xyz-d50", 1.0, [1.0; 3], false),
            Self::Hex => unreachable!("hex has no function syntax"),
        }
    }

    // The formats CSS clamps to sRGB, where a color from a wider space is clipped.
    fn srgb_bound(self) -> bool {
        matches!(self, Self::Hex | Self::Srgb | Self::Hsl | Self::Hwb)
    }
}

fn clamp(value: f64, max: f64) -> f64 {
    js::min(max, js::max(0.0, value))
}

fn write_number(value: f64, range: f64, precision: usize) -> String {
    let digits = if range < 1.0 {
        1
    } else {
        range.log10().floor() as usize + 1
    };
    // `toFixed` throws past 100 digits.
    let text = js::to_fixed(value, precision.saturating_sub(digits).min(100));
    let trimmed = if text.contains('.') {
        match text.trim_end_matches('0') {
            unchanged if unchanged.len() == text.len() => unchanged,
            trimmed => trimmed.strip_suffix('.').unwrap_or(trimmed),
        }
    } else {
        &text
    };
    if trimmed == "-0" {
        "0".into()
    } else {
        trimmed.into()
    }
}

fn clamp_channel(value: Option<f64>, max: f64) -> Option<f64> {
    value.map(|value| clamp(value, max))
}

// The color in the format's space, clipped to the range that format can hold.
// A hue that only went missing in the conversion writes 0, as browsers do.
fn fit(color: Color, format: ColorFormat) -> Color {
    let space = format.space();
    let bound = format.srgb_bound();
    if color.space == space {
        if !bound {
            return color;
        }
        let [first, second, third] = color.coords;
        let max = if space == ColorSpace::Srgb {
            1.0
        } else {
            100.0
        };
        let coords = [
            if space == ColorSpace::Srgb {
                clamp_channel(first, 1.0)
            } else {
                first
            },
            clamp_channel(second, max),
            clamp_channel(third, max),
        ];
        return Color { coords, ..color };
    }
    let mut source = color;
    if bound {
        let srgb = convert_color(color, ColorSpace::Srgb);
        source = Color {
            coords: srgb
                .coords
                .map(|value| Some(clamp(value.unwrap_or(0.0), 1.0))),
            ..srgb
        };
    }
    let converted = convert_color(source, space);
    Color {
        coords: converted.coords.map(|value| Some(value.unwrap_or(0.0))),
        ..converted
    }
}

fn write_hex(Color { coords, alpha, .. }: Color) -> String {
    let mut bytes: Vec<f64> = coords.iter().map(|value| value.unwrap_or(0.0)).collect();
    if alpha < 1.0 {
        bytes.push(alpha);
    }
    let mut text = String::from("#");
    for value in bytes {
        let byte = js::to_hex_string(js::round(value * 255.0));
        if byte.len() < 2 {
            text.push('0');
        }
        text.push_str(&byte);
    }
    text
}

/// Writes a color as CSS: in `format`, or in its own space by default (HSV
/// writes `hsl()`). `hex`, `rgb()`, `hsl()` and `hwb()` hold only sRGB colors,
/// so a wider color is clipped to fit: map it with `to_gamut` first to keep its
/// lightness and hue. A missing channel writes `none`.
#[doc(alias = "formatColor")]
#[must_use]
pub fn format_color(
    color: Color,
    format: Option<ColorFormat>,
    options: ColorFormatOptions,
) -> String {
    let target = format.unwrap_or(ColorFormat::of(color.space));
    let ColorFormatOptions { precision } = options;
    let fitted = fit(color, target);
    if target == ColorFormat::Hex {
        return write_hex(fitted);
    }
    let Syntax {
        name,
        scale,
        ranges,
        percent,
    } = target.syntax();
    let channels: Vec<String> = fitted
        .coords
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let Some(value) = value else {
                return "none".into();
            };
            let text = write_number(value * scale, ranges[index], precision);
            if percent && index > 0 {
                format!("{text}%")
            } else {
                text
            }
        })
        .collect();
    let alpha = if fitted.alpha < 1.0 {
        format!(" / {}", write_number(fitted.alpha, 1.0, precision))
    } else {
        String::new()
    };
    let open = if name.starts_with("color(") { " " } else { "(" };
    format!("{name}{open}{}{alpha})", channels.join(" "))
}
