//! sRGB and HSV conversions and the HSV color picker's editing state.

/// An sRGB color with unpremultiplied alpha and channels in 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    /// Red channel.
    pub red: f64,
    /// Green channel.
    pub green: f64,
    /// Blue channel.
    pub blue: f64,
    /// Opacity.
    pub alpha: f64,
}

/// An HSV color with hue in degrees, saturation and value in percent, and alpha in 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsva {
    /// Hue in degrees. A picker slider can hold either endpoint, 0 or 360.
    pub hue: f64,
    /// Saturation in 0..=100.
    pub saturation: f64,
    /// Brightness in 0..=100.
    pub value: f64,
    /// Opacity in 0..=1.
    pub alpha: f64,
}

fn clamp(value: f64, max: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, max)
    }
}

impl Rgba {
    /// Constructs a color from 8-bit sRGB and alpha channels.
    pub fn from_bytes([red, green, blue, alpha]: [u8; 4]) -> Self {
        let channel = |byte: u8| f64::from(byte) / 255.0;
        Self {
            red: channel(red),
            green: channel(green),
            blue: channel(blue),
            alpha: channel(alpha),
        }
    }

    /// Clamps and rounds every channel to an 8-bit value.
    pub fn to_bytes(self) -> [u8; 4] {
        [self.red, self.green, self.blue, self.alpha]
            .map(|channel| (clamp(channel, 1.0) * 255.0).round() as u8)
    }

    /// Parses CSS hex in #RGB, #RGBA, #RRGGBB, or #RRGGBBAA form.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.trim().strip_prefix('#')?.as_bytes();
        let step = match digits.len() {
            3 | 4 => 1,
            6 | 8 => 2,
            _ => return None,
        };
        let mut bytes = [255; 4];
        for (byte, digits) in bytes.iter_mut().zip(digits.chunks_exact(step)) {
            let first = (digits[0] as char).to_digit(16)? as u8;
            *byte = first * 16 + (digits[step - 1] as char).to_digit(16)? as u8;
        }
        Some(Self::from_bytes(bytes))
    }

    /// Writes lowercase CSS hex, including the alpha byte when opacity is below one.
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.to_bytes();
        if clamp(self.alpha, 1.0) == 1.0 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

impl From<Rgba> for Hsva {
    fn from(color: Rgba) -> Self {
        let [r, g, b] = [color.red, color.green, color.blue].map(|x| clamp(x, 1.0));
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let sector = if delta == 0.0 {
            0.0
        } else if max == r {
            (g - b) / delta
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        Self {
            hue: (sector * 60.0).rem_euclid(360.0),
            saturation: if max == 0.0 { 0.0 } else { delta / max * 100.0 },
            value: max * 100.0,
            alpha: clamp(color.alpha, 1.0),
        }
    }
}

impl From<Hsva> for Rgba {
    fn from(color: Hsva) -> Self {
        let hue = if color.hue.is_finite() {
            color.hue.rem_euclid(360.0)
        } else {
            0.0
        };
        let saturation = clamp(color.saturation, 100.0) / 100.0;
        let value = clamp(color.value, 100.0) / 100.0;
        let channel = |n: f64| {
            let k = (n + hue / 60.0) % 6.0;
            value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0)
        };
        Self {
            red: channel(5.0),
            green: channel(3.0),
            blue: channel(1.0),
            alpha: clamp(color.alpha, 1.0),
        }
    }
}

impl Hsva {
    /// Sets the hue slider in degrees, preserving both track endpoints.
    pub fn set_hue(&mut self, degrees: f64) {
        self.hue = clamp(degrees, 360.0);
    }

    /// Sets opacity from a normalized slider position.
    pub fn set_alpha(&mut self, opacity: f64) {
        self.alpha = clamp(opacity, 1.0);
    }

    /// Sets saturation and brightness from a normalized point measured from the top left.
    pub fn set_area(&mut self, x: f64, y: f64, rtl: bool) {
        let x = clamp(x, 1.0);
        self.saturation = 100.0 * if rtl { 1.0 - x } else { x };
        self.value = 100.0 * (1.0 - clamp(y, 1.0));
    }

    /// Returns the normalized area point for the current saturation and brightness.
    pub fn area_position(self, rtl: bool) -> (f64, f64) {
        let x = clamp(self.saturation, 100.0) / 100.0;
        (
            if rtl { 1.0 - x } else { x },
            1.0 - clamp(self.value, 100.0) / 100.0,
        )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "color")))]
mod tests {
    use super::*;

    #[test]
    fn css_hex_forms_and_alpha() {
        assert_eq!(Rgba::from_hex(" #aBc ").unwrap().to_hex(), "#aabbcc");
        assert_eq!(Rgba::from_hex("#0F08").unwrap().to_hex(), "#00ff0088");
        assert_eq!(Rgba::from_hex("#00ff00ff").unwrap().to_hex(), "#00ff00");
        for text in ["ff0000", "#12", "#abcd1", "#１２", "#12345G"] {
            assert!(Rgba::from_hex(text).is_none(), "{text}");
        }
    }

    #[test]
    fn conversions_preserve_channels_and_alpha() {
        for hex in [
            "#ff0000",
            "#00ff00",
            "#0000ff",
            "#000000",
            "#777777",
            "#4020ab7f",
            "#ff000080",
        ] {
            let rgb = Rgba::from_hex(hex).unwrap();
            assert_eq!(Rgba::from(Hsva::from(rgb)).to_hex(), hex);
        }
        assert_eq!(Hsva::from(Rgba::from_bytes([0, 255, 0, 255])).hue, 120.0);
    }

    #[test]
    fn area_axes_and_hue_slider_preserve_other_channels() {
        let mut hsv = Hsva::from(Rgba::from_bytes([0, 0, 0, 128]));
        hsv.set_hue(240.0);
        hsv.set_area(0.0, -0.1, true);
        assert_eq!(hsv.area_position(true), (0.0, 0.0));
        assert_eq!(Rgba::from(hsv).to_hex(), "#0000ff80");
        hsv.set_hue(360.0);
        assert_eq!(hsv.hue, 360.0);
        assert_eq!(Rgba::from(hsv).to_hex(), "#ff000080");
    }
}
