//! Upstream: `color` in `@ui-sdk/core`, `packages/core/src/foundation/color/color.ts`.
//!
//! Upstream `convertColor(parseColor("#f00")!, "oklch")` is:
//!
//! ```
//! # use gpui_ui_sdk::color::*;
//! let red = convert_color(parse_color("#f00").unwrap(), ColorSpace::Oklch);
//! ```
//!
//! Forced adaptations:
//!
//! - Optional options and default parameters → [`ColorFormatOptions`] and
//!   [`ColorMixOptions`] implement `Default` with upstream's defaults, and
//!   [`format_color`] takes `None` for the default format: Rust has no default
//!   parameters.
//!
//! CSS colors as plain data. Read any CSS color, convert it between spaces,
//! write it back as CSS, fit it to a screen's gamut, mix and compare two
//! colors, for any color component of your own.

mod compare;
mod convert;
mod format;
mod gamut;
mod js;
mod mix;
mod names;
mod parse;

pub use compare::{color_distance, contrast_ratio};
pub use convert::{Color, ColorSpace, convert_color};
pub use format::{ColorFormat, ColorFormatOptions, format_color};
pub use gamut::{ColorGamut, is_in_gamut, to_gamut};
pub use mix::{ColorHueInterpolation, ColorMixOptions, mix_color};
pub use parse::parse_color;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "color")))]
mod tests;
