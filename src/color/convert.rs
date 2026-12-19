use super::js;

/// A color space a `Color` can hold its channels in. The names are CSS's:
/// `color(display-p3 …)`, `oklch(…)` and so on, plus `Hsv`, which CSS has no
/// syntax for but pickers draw their square in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorSpace {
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
    /// `"hsv"`.
    #[doc(alias = "hsv")]
    Hsv,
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
}

/// A color as plain data: its space, three channels and an alpha from 0 to 1.
/// Channels use CSS's ranges: 0 to 1 for `srgb`, `display-p3` and Oklab's
/// lightness, 0 to 100 for percentages, degrees for hues. A `None` channel is
/// missing, CSS's `none`, like the hue of a grey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// The space the channels are in.
    pub space: ColorSpace,
    /// The three channels, in the order CSS writes them.
    pub coords: [Option<f64>; 3],
    /// How opaque the color is, from 0 to 1.
    pub alpha: f64,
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

const D50_WHITE: Coords = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

const KAPPA: f64 = 24389.0 / 27.0;

const EPSILON: f64 = 216.0 / 24389.0;

// Below these, a hue no longer shows, so it's stored as missing, as CSS does.
const ACHROMATIC_LCH: f64 = 0.0015;
const ACHROMATIC_OKLCH: f64 = 0.000004;
const ACHROMATIC_RGB: f64 = 1e-7;

fn multiply(matrix: Matrix, [a, b, c]: Coords) -> Coords {
    matrix.map(|row| row[0] * a + row[1] * b + row[2] * c)
}

fn to_linear(value: f64) -> f64 {
    let size = value.abs();
    if size <= 0.04045 {
        value / 12.92
    } else {
        js::sign(value) * ((size + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(value: f64) -> f64 {
    let size = value.abs();
    if size > 0.0031308 {
        js::sign(value) * (1.055 * size.powf(1.0 / 2.4) - 0.055)
    } else {
        12.92 * value
    }
}

fn normalize_hue(hue: f64) -> f64 {
    ((hue % 360.0) + 360.0) % 360.0
}

fn max3([a, b, c]: Coords) -> f64 {
    js::max(js::max(a, b), c)
}

fn min3([a, b, c]: Coords) -> f64 {
    js::min(js::min(a, b), c)
}

fn rgb_hue([red, green, blue]: Coords, max: f64, delta: f64) -> f64 {
    if delta < ACHROMATIC_RGB {
        return f64::NAN;
    }
    if max == red {
        return 60.0 * ((green - blue) / delta + if green < blue { 6.0 } else { 0.0 });
    }
    if max == green {
        return 60.0 * ((blue - red) / delta + 2.0);
    }
    60.0 * ((red - green) / delta + 4.0)
}

fn srgb_to_hsl(rgb: Coords) -> Coords {
    let max = max3(rgb);
    let min = min3(rgb);
    let lightness = (max + min) / 2.0;
    let mut hue = rgb_hue(rgb, max, max - min);
    let mut saturation = if hue.is_nan() || lightness == 0.0 || lightness == 1.0 {
        0.0
    } else {
        (max - lightness) / js::min(lightness, 1.0 - lightness)
    };
    if saturation < 0.0 {
        hue += 180.0;
        saturation = -saturation;
    }
    [normalize_hue(hue), saturation * 100.0, lightness * 100.0]
}

fn hsl_to_srgb([hue, saturation, lightness]: Coords) -> Coords {
    let s = saturation / 100.0;
    let l = lightness / 100.0;
    let channel = |n: f64| {
        let k = (n + hue / 30.0) % 12.0;
        l - s * js::min(l, 1.0 - l) * js::max(-1.0, js::min(js::min(k - 3.0, 9.0 - k), 1.0))
    };
    [channel(0.0), channel(8.0), channel(4.0)]
}

fn srgb_to_hsv(rgb: Coords) -> Coords {
    let max = max3(rgb);
    let delta = max - min3(rgb);
    let hue = rgb_hue(rgb, max, delta);
    [
        normalize_hue(hue),
        if hue.is_nan() || max == 0.0 {
            0.0
        } else {
            (delta / max) * 100.0
        },
        max * 100.0,
    ]
}

fn hsv_to_srgb([hue, saturation, value]: Coords) -> Coords {
    let s = saturation / 100.0;
    let v = value / 100.0;
    let channel = |n: f64| {
        let k = (n + hue / 60.0) % 6.0;
        v - v * s * js::max(0.0, js::min(js::min(k, 4.0 - k), 1.0))
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

fn hsv_to_hwb([hue, saturation, value]: Coords) -> Coords {
    [hue, (100.0 - saturation) * (value / 100.0), 100.0 - value]
}

fn hwb_to_hsv([hue, whiteness, blackness]: Coords) -> Coords {
    let total = whiteness + blackness;
    if total >= 100.0 {
        return [hue, 0.0, (whiteness / total) * 100.0];
    }
    let value = 100.0 - blackness;
    [
        hue,
        if value == 0.0 {
            0.0
        } else {
            (1.0 - whiteness / value) * 100.0
        },
        value,
    ]
}

fn xyz_to_lab(xyz: Coords) -> Coords {
    let [x, y, z] = std::array::from_fn(|index| {
        let scaled = xyz[index] / D50_WHITE[index];
        if scaled > EPSILON {
            scaled.cbrt()
        } else {
            (KAPPA * scaled + 16.0) / 116.0
        }
    });
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

fn lab_to_xyz([lightness, a, b]: Coords) -> Coords {
    let y = (lightness + 16.0) / 116.0;
    let x = a / 500.0 + y;
    let z = y - b / 200.0;
    let cube = |value: f64| value.powf(3.0);
    [
        (if cube(x) > EPSILON {
            cube(x)
        } else {
            (116.0 * x - 16.0) / KAPPA
        }) * D50_WHITE[0],
        (if lightness > KAPPA * EPSILON {
            cube(y)
        } else {
            lightness / KAPPA
        }) * D50_WHITE[1],
        (if cube(z) > EPSILON {
            cube(z)
        } else {
            (116.0 * z - 16.0) / KAPPA
        }) * D50_WHITE[2],
    ]
}

fn to_polar(threshold: f64, [lightness, a, b]: Coords) -> Coords {
    let chroma = js::hypot(&[a, b]);
    let hue = if chroma < threshold {
        f64::NAN
    } else {
        normalize_hue((b.atan2(a) * 180.0) / std::f64::consts::PI)
    };
    [lightness, chroma, hue]
}

fn from_polar([lightness, chroma, hue]: Coords) -> Coords {
    let angle = ((if hue.is_nan() { 0.0 } else { hue }) * std::f64::consts::PI) / 180.0;
    [lightness, chroma * angle.cos(), chroma * angle.sin()]
}

impl ColorSpace {
    // The space each one is defined from; XYZ D65 is the root.
    fn base(self) -> Option<Self> {
        use ColorSpace::*;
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

    fn to_base(self, coords: Coords) -> Coords {
        use ColorSpace::*;
        match self {
            XyzD65 => coords,
            XyzD50 => multiply(D50_TO_D65, coords),
            SrgbLinear => multiply(LINEAR_SRGB_TO_XYZ, coords),
            Srgb => coords.map(to_linear),
            DisplayP3 => multiply(LINEAR_P3_TO_XYZ, coords.map(to_linear)),
            Hsl => hsl_to_srgb(coords),
            Hsv => hsv_to_srgb(coords),
            Hwb => hwb_to_hsv(coords),
            Lab => lab_to_xyz(coords),
            Lch | Oklch => from_polar(coords),
            Oklab => multiply(
                LMS_TO_XYZ,
                multiply(OKLAB_TO_LMS, coords).map(|value| value.powf(3.0)),
            ),
        }
    }

    fn out_of_base(self, coords: Coords) -> Coords {
        use ColorSpace::*;
        match self {
            XyzD65 => coords,
            XyzD50 => multiply(D65_TO_D50, coords),
            SrgbLinear => multiply(XYZ_TO_LINEAR_SRGB, coords),
            Srgb => coords.map(from_linear),
            DisplayP3 => multiply(XYZ_TO_LINEAR_P3, coords).map(from_linear),
            Hsl => srgb_to_hsl(coords),
            Hsv => srgb_to_hsv(coords),
            Hwb => hsv_to_hwb(coords),
            Lab => xyz_to_lab(coords),
            Lch => to_polar(ACHROMATIC_LCH, coords),
            Oklab => multiply(LMS_TO_OKLAB, multiply(XYZ_TO_LMS, coords).map(f64::cbrt)),
            Oklch => to_polar(ACHROMATIC_OKLCH, coords),
        }
    }
}

fn lineage(space: ColorSpace) -> Vec<ColorSpace> {
    std::iter::successors(Some(space), |step| step.base()).collect()
}

/// The same color in another space. A missing channel counts as 0, and a hue
/// that doesn't show, like a grey's, comes back missing.
///
/// # Panics
///
/// Only on a broken internal invariant: every space converts through XYZ D65.
#[doc(alias = "convertColor")]
#[must_use]
pub fn convert_color(color: Color, space: ColorSpace) -> Color {
    if color.space == space {
        return color;
    }
    let from = lineage(color.space);
    let to = lineage(space);
    let meeting = from.iter().position(|step| to.contains(step)).unwrap();
    let mut coords = color.coords.map(|value| value.unwrap_or(0.0));
    for step in &from[..meeting] {
        coords = step.to_base(coords);
    }
    let meeting = to.iter().position(|step| *step == from[meeting]).unwrap();
    for step in to[..meeting].iter().rev() {
        coords = step.out_of_base(coords);
    }
    Color {
        space,
        coords: coords.map(|value| (!value.is_nan()).then_some(value)),
        alpha: color.alpha,
    }
}
