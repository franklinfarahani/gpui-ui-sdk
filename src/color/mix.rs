use super::{Color, ColorSpace, convert_color, js};

/// Which way a mix goes around the hue wheel, as in CSS `color-mix()`:
/// `Shorter`, `Longer`, `Increasing` or `Decreasing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorHueInterpolation {
    /// `"shorter"`.
    #[default]
    #[doc(alias = "shorter")]
    Shorter,
    /// `"longer"`.
    #[doc(alias = "longer")]
    Longer,
    /// `"increasing"`.
    #[doc(alias = "increasing")]
    Increasing,
    /// `"decreasing"`.
    #[doc(alias = "decreasing")]
    Decreasing,
}

/// Options for `mix_color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorMixOptions {
    /// The space the colors mix in, which the result is in too. Defaults to
    /// `Oklab`.
    pub space: ColorSpace,
    /// Which way the hue goes, in a space with one. Defaults to `Shorter`.
    pub hue: ColorHueInterpolation,
}

impl Default for ColorMixOptions {
    fn default() -> Self {
        Self {
            space: ColorSpace::Oklab,
            hue: ColorHueInterpolation::Shorter,
        }
    }
}

fn hue_index(space: ColorSpace) -> Option<usize> {
    match space {
        ColorSpace::Hsl | ColorSpace::Hsv | ColorSpace::Hwb => Some(0),
        ColorSpace::Lch | ColorSpace::Oklch => Some(2),
        _ => None,
    }
}

fn normalize(hue: f64) -> f64 {
    ((hue % 360.0) + 360.0) % 360.0
}

// CSS Color 4 adjusts the two hues before interpolating, by the method's rule.
fn fix_hues(mut first: f64, mut second: f64, method: ColorHueInterpolation) -> (f64, f64) {
    let delta = second - first;
    match method {
        ColorHueInterpolation::Shorter => {
            if delta > 180.0 {
                first += 360.0;
            } else if delta < -180.0 {
                second += 360.0;
            }
        }
        ColorHueInterpolation::Longer => {
            if delta > 0.0 && delta < 180.0 {
                first += 360.0;
            } else if delta > -180.0 && delta <= 0.0 {
                second += 360.0;
            }
        }
        ColorHueInterpolation::Increasing => {
            if delta < 0.0 {
                second += 360.0;
            }
        }
        ColorHueInterpolation::Decreasing => {
            if delta > 0.0 {
                first += 360.0;
            }
        }
    }
    (first, second)
}

/// Mixes two colors like CSS `color-mix()`: `amount` of the second, from 0 to
/// 1, in Oklab by default. Channels mix premultiplied by alpha, and a channel
/// missing from one color takes the other's.
#[doc(alias = "mixColor")]
#[must_use]
pub fn mix_color(first: Color, second: Color, amount: f64, options: ColorMixOptions) -> Color {
    let space = options.space;
    let hue = hue_index(space);
    let weight = js::min(1.0, js::max(0.0, amount));
    let a = convert_color(first, space);
    let b = convert_color(second, space);
    let alpha = a.alpha + (b.alpha - a.alpha) * weight;
    let coords = std::array::from_fn(|index| {
        let (own, other) = (a.coords[index], b.coords[index]);
        let (from, to) = (own.or(other)?, other.or(own)?);
        if Some(index) == hue {
            let (start, end) = fix_hues(normalize(from), normalize(to), options.hue);
            return Some(normalize(start + (end - start) * weight));
        }
        let mixed = from * a.alpha + (to * b.alpha - from * a.alpha) * weight;
        Some(if alpha == 0.0 {
            from + (to - from) * weight
        } else {
            mixed / alpha
        })
    });
    Color {
        space,
        coords,
        alpha,
    }
}
