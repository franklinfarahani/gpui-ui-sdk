use crate::color::{Hsva, Rgba};

/// Color coordinate systems supported by CSS and the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    /// Gamma-encoded sRGB.
    Srgb,
    /// Linear-light sRGB.
    SrgbLinear,
    /// Gamma-encoded Display P3.
    DisplayP3,
    /// Hue in degrees, saturation and lightness in percent.
    Hsl,
    /// Hue in degrees, saturation and value in percent.
    Hsv,
    /// Hue in degrees, whiteness and blackness in percent.
    Hwb,
    /// CIE Lab with the D50 white point.
    Lab,
    /// Polar CIE Lab with hue in degrees.
    Lch,
    /// Oklab with unit lightness.
    Oklab,
    /// Polar Oklab with hue in degrees.
    Oklch,
    /// XYZ with the D65 white point.
    XyzD65,
    /// XYZ with the D50 white point.
    XyzD50,
}

/// An unpremultiplied color in its original coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// The space that defines the coordinates.
    pub space: ColorSpace,
    /// The three coordinates in CSS order, where absence represents CSS `none`.
    pub coords: [Option<f64>; 3],
    /// Opacity from zero to one.
    pub alpha: f64,
}

impl Color {
    /// Constructs a color with three present coordinates.
    pub fn new(space: ColorSpace, coords: [f64; 3], alpha: f64) -> Self {
        Self {
            space,
            coords: coords.map(Some),
            alpha,
        }
    }

    pub(crate) fn values(self) -> [f64; 3] {
        self.coords.map(|v| v.unwrap_or_default())
    }
}

impl From<Rgba> for Color {
    fn from(color: Rgba) -> Self {
        Self::new(
            ColorSpace::Srgb,
            [color.red, color.green, color.blue],
            color.alpha,
        )
    }
}

impl From<Color> for Rgba {
    fn from(color: Color) -> Self {
        let [red, green, blue] = convert_color(color, ColorSpace::Srgb).values();
        Self {
            red,
            green,
            blue,
            alpha: color.alpha,
        }
    }
}

impl From<Hsva> for Color {
    fn from(color: Hsva) -> Self {
        Self::new(
            ColorSpace::Hsv,
            [color.hue, color.saturation, color.value],
            color.alpha,
        )
    }
}

impl From<Color> for Hsva {
    fn from(color: Color) -> Self {
        let [hue, saturation, value] = convert_color(color, ColorSpace::Hsv).values();
        Self {
            hue,
            saturation,
            value,
            alpha: color.alpha,
        }
    }
}

type Coords = [f64; 3];
type Matrix = [Coords; 3];
const LINEAR_SRGB_TO_XYZ: Matrix = [
    [506752.0 / 1228815.0, 87881.0 / 245763.0, 12673.0 / 70218.0],
    [87098.0 / 409605.0, 175762.0 / 245763.0, 12673.0 / 175545.0],
    [7918.0 / 409605.0, 87881.0 / 737289.0, 1001167.0 / 1053270.0],
];
const XYZ_TO_LINEAR_SRGB: Matrix = [
    [12831.0 / 3959.0, -329.0 / 214.0, -1974.0 / 3959.0],
    [
        -851781.0 / 878810.0,
        1648619.0 / 878810.0,
        36519.0 / 878810.0,
    ],
    [705.0 / 12673.0, -2585.0 / 12673.0, 705.0 / 667.0],
];
const LINEAR_P3_TO_XYZ: Matrix = [
    [
        608311.0 / 1250200.0,
        189793.0 / 714400.0,
        198249.0 / 1000160.0,
    ],
    [
        35783.0 / 156275.0,
        247089.0 / 357200.0,
        198249.0 / 2500400.0,
    ],
    [0.0, 32229.0 / 714400.0, 5220557.0 / 5000800.0],
];
const XYZ_TO_LINEAR_P3: Matrix = [
    [
        446124.0 / 178915.0,
        -333277.0 / 357830.0,
        -72051.0 / 178915.0,
    ],
    [-14852.0 / 17905.0, 63121.0 / 35810.0, 423.0 / 17905.0],
    [11844.0 / 330415.0, -50337.0 / 660830.0, 316169.0 / 330415.0],
];
const D65_TO_D50: Matrix = [
    [
        1.0479297925449969,
        0.022946870601609652,
        -0.05019226628920524,
    ],
    [
        0.02962780877005599,
        0.9904344267538799,
        -0.017073799063418826,
    ],
    [
        -0.009243040646204504,
        0.015055191490298152,
        0.7518742814281371,
    ],
];
const D50_TO_D65: Matrix = [
    [0.955473421488075, -0.02309845494876471, 0.06325924320057072],
    [
        -0.0283697093338637,
        1.0099953980813041,
        0.021041441191917323,
    ],
    [
        0.012314014864481998,
        -0.020507649298898964,
        1.330365926242124,
    ],
];
const XYZ_TO_LMS: Matrix = [
    [0.819022437996703, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];
const LMS_TO_OKLAB: Matrix = [
    [0.210454268309314, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.42859224204858, 0.450593709617411],
    [0.0259040424655478, 0.7827717124575296, -0.8086757548750474],
];
const OKLAB_TO_LMS: Matrix = [
    [1.0, 0.3963377773761749, 0.2158037573099136],
    [1.0, -0.1055613458156586, -0.0638541728258133],
    [1.0, -0.0894841775298119, -1.2914855480194092],
];
const LMS_TO_XYZ: Matrix = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.112286803280317, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];

use ColorSpace::*;

fn multiply(matrix: Matrix, [a, b, c]: Coords) -> Coords {
    matrix.map(|[x, y, z]| x * a + y * b + z * c)
}

fn to_linear(value: f64) -> f64 {
    if value.abs() <= 0.04045 {
        value / 12.92
    } else {
        value.signum() * ((value.abs() + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(value: f64) -> f64 {
    if value.abs() <= 0.0031308 {
        value * 12.92
    } else {
        value.signum() * (1.055 * value.abs().powf(1.0 / 2.4) - 0.055)
    }
}

fn rgb_extrema([r, g, b]: Coords) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta < 1e-7 {
        f64::NAN
    } else if max == r {
        60.0 * (g - b) / delta
    } else if max == g {
        120.0 + 60.0 * (b - r) / delta
    } else {
        240.0 + 60.0 * (r - g) / delta
    };
    (max, min, hue.rem_euclid(360.0))
}

fn to_cartesian([l, c, h]: Coords) -> Coords {
    let theta = if h.is_nan() { 0.0 } else { h.to_radians() };
    [l, c * theta.cos(), c * theta.sin()]
}

fn to_polar([l, a, b]: Coords, threshold: f64) -> Coords {
    let chroma = a.hypot(b);
    let hue = if chroma < threshold {
        f64::NAN
    } else {
        b.atan2(a).to_degrees().rem_euclid(360.0)
    };
    [l, chroma, hue]
}

const WHITE: Coords = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];
const KAPPA: f64 = 24389.0 / 27.0;
const EPSILON: f64 = 216.0 / 24389.0;

impl ColorSpace {
    fn parent(self) -> Option<Self> {
        Some(match self {
            XyzD65 => return None,
            XyzD50 | SrgbLinear | DisplayP3 | Oklab => XyzD65,
            Srgb => SrgbLinear,
            Hsl | Hsv => Srgb,
            Hwb => Hsv,
            Lab => XyzD50,
            Lch => Lab,
            Oklch => Oklab,
        })
    }

    fn to_parent(self, coords: Coords) -> Coords {
        let [a, b, c] = coords;
        match self {
            XyzD65 => coords,
            XyzD50 => multiply(D50_TO_D65, coords),
            SrgbLinear => multiply(LINEAR_SRGB_TO_XYZ, coords),
            Srgb => coords.map(to_linear),
            DisplayP3 => multiply(LINEAR_P3_TO_XYZ, coords.map(to_linear)),
            Hsl => {
                let l = c / 100.0;
                [0.0, 8.0, 4.0].map(|n| {
                    let k = (n + a / 30.0).rem_euclid(12.0);
                    l - b / 100.0 * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
                })
            }
            Hsv => {
                if (0.0..=100.0).contains(&b) && (0.0..=100.0).contains(&c) {
                    return Color::from(Rgba::from(Hsva {
                        hue: a,
                        saturation: b,
                        value: c,
                        alpha: 1.0,
                    }))
                    .values();
                }
                let v = c / 100.0;
                [5.0, 3.0, 1.0].map(|n| {
                    let k = (n + a / 60.0).rem_euclid(6.0);
                    v - v * b / 100.0 * k.min(4.0 - k).clamp(0.0, 1.0)
                })
            }
            Hwb if b + c >= 100.0 => [a, 0.0, b / (b + c) * 100.0],
            Hwb if c == 100.0 => [a, 0.0, 0.0],
            Hwb => [a, (1.0 - b / (100.0 - c)) * 100.0, 100.0 - c],
            Lab => {
                let y = (a + 16.0) / 116.0;
                let scaled = [y + b / 500.0, y, y - c / 200.0];
                std::array::from_fn(|i| {
                    let value = scaled[i];
                    let cubed = value.powi(3);
                    WHITE[i]
                        * if cubed > EPSILON {
                            cubed
                        } else {
                            (116.0 * value - 16.0) / KAPPA
                        }
                })
            }
            Lch | Oklch => to_cartesian(coords),
            Oklab => multiply(
                LMS_TO_XYZ,
                multiply(OKLAB_TO_LMS, coords).map(|v| v.powi(3)),
            ),
        }
    }

    fn convert_from_parent(self, coords: Coords) -> Coords {
        let [a, b, c] = coords;
        match self {
            XyzD65 => coords,
            XyzD50 => multiply(D65_TO_D50, coords),
            SrgbLinear => multiply(XYZ_TO_LINEAR_SRGB, coords),
            Srgb => coords.map(from_linear),
            DisplayP3 => multiply(XYZ_TO_LINEAR_P3, coords).map(from_linear),
            Hsl => {
                let (max, min, hue) = rgb_extrema(coords);
                let l = (max + min) / 2.0;
                let s = if hue.is_nan() || l == 0.0 || l == 1.0 {
                    0.0
                } else {
                    (max - l) / l.min(1.0 - l)
                };
                let hue = if s < 0.0 {
                    (hue + 180.0).rem_euclid(360.0)
                } else {
                    hue
                };
                [hue, s.abs() * 100.0, l * 100.0]
            }
            Hsv => {
                let (max, min, hue) = rgb_extrema(coords);
                let s = if hue.is_nan() || max == 0.0 {
                    0.0
                } else {
                    (max - min) / max
                };
                [hue, s * 100.0, max * 100.0]
            }
            Hwb => [a, (100.0 - b) * c / 100.0, 100.0 - c],
            Lab => {
                let [x, y, z] = std::array::from_fn(|i| {
                    let v = coords[i] / WHITE[i];
                    if v > EPSILON {
                        v.cbrt()
                    } else {
                        (KAPPA * v + 16.0) / 116.0
                    }
                });
                [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
            }
            Lch => to_polar(coords, 0.0015),
            Oklch => to_polar(coords, 0.000004),
            Oklab => multiply(LMS_TO_OKLAB, multiply(XYZ_TO_LMS, coords).map(f64::cbrt)),
        }
    }

    fn hue_index(self) -> Option<usize> {
        match self {
            Hsl | Hsv | Hwb => Some(0),
            Lch | Oklch => Some(2),
            _ => None,
        }
    }
}

/// Converts a color without clipping. Missing inputs count as zero and powerless hues remain missing.
pub fn convert_color(color: Color, space: ColorSpace) -> Color {
    fn lineage(space: ColorSpace) -> impl Iterator<Item = ColorSpace> {
        std::iter::successors(Some(space), |step| step.parent())
    }
    if color.space == space {
        return color;
    }
    let mut coords = color.values();
    let mut destination: Vec<_> = lineage(space).collect();
    for step in lineage(color.space) {
        if let Some(index) = destination.iter().position(|candidate| *candidate == step) {
            destination.truncate(index);
            break;
        }
        coords = step.to_parent(coords);
    }
    for step in destination.into_iter().rev() {
        coords = step.convert_from_parent(coords);
    }
    Color {
        space,
        coords: coords.map(|v| (!v.is_nan()).then_some(v)),
        alpha: color.alpha,
    }
}

/// The Euclidean distance in Oklab, independent of opacity.
pub fn color_distance(first: Color, second: Color) -> f64 {
    let [a, b, c] = convert_color(first, Oklab).values();
    let [x, y, z] = convert_color(second, Oklab).values();
    (a - x).hypot(b - y).hypot(c - z)
}

/// The WCAG contrast ratio between opaque colors or precomposited samples.
pub fn contrast_ratio(first: Color, second: Color) -> f64 {
    let [a, b] = [first, second].map(|color| convert_color(color, XyzD65).values()[1].max(0.0));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The output gamut of a display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorGamut {
    /// Standard sRGB.
    #[default]
    Srgb,
    /// Wide-gamut Display P3.
    P3,
}

impl ColorGamut {
    fn space(self) -> ColorSpace {
        match self {
            Self::Srgb => Srgb,
            Self::P3 => DisplayP3,
        }
    }
}

/// Checks the gamut with a small tolerance for conversion error.
pub fn is_in_gamut(color: Color, gamut: ColorGamut) -> bool {
    convert_color(color, gamut.space())
        .values()
        .iter()
        .all(|v| (-0.000075..=1.000075).contains(v))
}

/// Maps into a display gamut using the CSS local-MINDE algorithm and returns the original space.
pub fn to_gamut(color: Color, gamut: ColorGamut) -> Color {
    let space = gamut.space();
    let origin = convert_color(color, Oklch);
    let [lightness, chroma, _] = origin.values();
    if lightness >= 1.0 || lightness <= 0.0 {
        let endpoint = if lightness >= 1.0 { 1.0 } else { 0.0 };
        return convert_color(Color::new(space, [endpoint; 3], color.alpha), color.space);
    }
    if is_in_gamut(origin, gamut) {
        return color;
    }

    const JND: f64 = 0.02;
    const EPS: f64 = 0.0001;
    let clip = |current| {
        let channels = convert_color(current, space)
            .values()
            .map(|v| v.clamp(0.0, 1.0));
        Color::new(space, channels, color.alpha)
    };
    let mut clipped = clip(origin);
    if color_distance(clipped, origin) >= JND && chroma.is_finite() {
        let (mut min, mut max) = (0.0, chroma);
        let mut min_in_gamut = true;
        while max - min > EPS {
            let middle = min + (max - min) / 2.0;
            if middle == min || middle == max {
                break;
            }
            let mut current = origin;
            current.coords[1] = Some(middle);
            if min_in_gamut && is_in_gamut(current, gamut) {
                min = middle;
                continue;
            }
            clipped = clip(current);
            let difference = color_distance(clipped, current);
            if difference >= JND {
                max = middle;
            } else if JND - difference < EPS {
                break;
            } else {
                min_in_gamut = false;
                min = middle;
            }
        }
    }
    convert_color(clipped, color.space)
}

/// Direction of interpolation around the hue circle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorHueInterpolation {
    /// Follow the shorter arc.
    #[default]
    Shorter,
    /// Follow the longer arc.
    Longer,
    /// Follow increasing hue angles.
    Increasing,
    /// Follow decreasing hue angles.
    Decreasing,
}

/// Options for premultiplied color interpolation.
#[derive(Clone, Copy, Debug)]
pub struct ColorMixOptions {
    /// Space of interpolation and the result.
    pub space: ColorSpace,
    /// Hue arc for polar spaces.
    pub hue: ColorHueInterpolation,
}

impl Default for ColorMixOptions {
    fn default() -> Self {
        Self {
            space: Oklab,
            hue: ColorHueInterpolation::Shorter,
        }
    }
}

/// Mixes two colors with a normalized weight for the second color.
pub fn mix_color(first: Color, second: Color, amount: f64, options: ColorMixOptions) -> Color {
    use ColorHueInterpolation::*;
    let a = convert_color(first, options.space);
    let b = convert_color(second, options.space);
    let t = amount.clamp(0.0, 1.0);
    let alpha = a.alpha * (1.0 - t) + b.alpha * t;
    let coords = std::array::from_fn(|i| {
        let mut from = a.coords[i].or(b.coords[i])?;
        let mut to = b.coords[i].or(a.coords[i])?;
        if Some(i) == options.space.hue_index() {
            from = from.rem_euclid(360.0);
            to = to.rem_euclid(360.0);
            let delta = to - from;
            match options.hue {
                Shorter if delta > 180.0 => from += 360.0,
                Shorter if delta < -180.0 => to += 360.0,
                Longer if delta > 0.0 && delta < 180.0 => from += 360.0,
                Longer if delta > -180.0 && delta <= 0.0 => to += 360.0,
                Increasing if delta < 0.0 => to += 360.0,
                Decreasing if delta > 0.0 => from += 360.0,
                _ => {}
            }
            Some((from + (to - from) * t).rem_euclid(360.0))
        } else if alpha == 0.0 {
            Some(from + (to - from) * t)
        } else {
            Some((from * a.alpha * (1.0 - t) + to * b.alpha * t) / alpha)
        }
    });
    Color {
        space: options.space,
        coords,
        alpha,
    }
}
