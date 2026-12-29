//! Upstream `foundation/number/{format,keys,parse,scale,steps}.ts`.
//!
//! Use `step_value(1.5, 1.0, StepRange { min: 0.0, max: 10.0, step: 1.0 })`
//! to move onto the step grid. Rust uses enums for the tagged options, and
//! locale data instead of the browser's JavaScript formatter.

mod domain;
mod locale;
mod parse;
mod parse_range;
mod steps;

pub(crate) use domain::NumberKey;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
pub(crate) use domain::TrackDirection;
pub use domain::{NumberScale, NumberScrub, NumberSnap, wrap};
pub use locale::{NumberFormatOptions, NumberNotation, NumberPart, NumberPartKind, NumberStyle};
pub use parse_range::parse_range;
pub use steps::*;

use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Localized options or a caller's display function.
#[derive(Clone, Copy)]
pub enum NumberFormat<'a> {
    /// Displays a value using a locale profile.
    Options(&'a NumberFormatOptions),
    /// Displays a value using the supplied function.
    Custom(&'a dyn Fn(f64) -> String),
}

impl std::fmt::Debug for NumberFormat<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Options(options) => f.debug_tuple("Options").field(options).finish(),
            Self::Custom(_) => f.write_str("Custom(..)"),
        }
    }
}

thread_local! {
    static FORMATTERS: RefCell<HashMap<NumberFormatOptions, Rc<NumberFormatOptions>>> = RefCell::default();
}

/// Gets the cached formatter for locale and options on the current thread.
#[must_use]
#[doc(alias = "numberFormatter")]
pub fn number_formatter(
    locale: Option<&str>,
    options: Option<&NumberFormatOptions>,
) -> Rc<NumberFormatOptions> {
    let mut options = options.cloned().unwrap_or_default();
    if let Some(locale) = locale {
        options.locale = crate::text::to_locale(locale).unwrap_or_else(|| "en-US".into());
    }
    FORMATTERS.with(|cache| {
        cache
            .borrow_mut()
            .entry(options.clone())
            .or_insert_with(|| Rc::new(options))
            .clone()
    })
}

/// Displays a finite value in a locale or with a custom formatter.
#[must_use]
#[doc(alias = "formatNumber")]
pub fn format_number(
    value: Option<f64>,
    locale: Option<&str>,
    format: Option<NumberFormat<'_>>,
) -> String {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return String::new();
    };
    match format {
        Some(NumberFormat::Custom(format)) => format(value),
        Some(NumberFormat::Options(options)) => {
            number_formatter(locale, Some(options)).format(Some(value))
        }
        None => number_formatter(locale, None).format(Some(value)),
    }
}

/// Displays both finite endpoints in a locale or with a custom formatter.
#[must_use]
#[doc(alias = "formatNumberRange")]
pub fn format_number_range(
    start: f64,
    end: f64,
    locale: Option<&str>,
    format: Option<NumberFormat<'_>>,
) -> String {
    if !start.is_finite() || !end.is_finite() {
        return String::new();
    }
    match format {
        Some(NumberFormat::Custom(format)) => format!("{} – {}", format(start), format(end)),
        Some(NumberFormat::Options(options)) => {
            number_formatter(locale, Some(options)).format_range(start, end)
        }
        None => number_formatter(locale, None).format_range(start, end),
    }
}

/// Displays a finite value as typed segments.
#[must_use]
#[doc(alias = "formatNumberToParts")]
pub fn format_number_to_parts(
    value: Option<f64>,
    locale: Option<&str>,
    format: Option<NumberFormat<'_>>,
) -> Vec<NumberPart> {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return Vec::new();
    };
    match format {
        Some(NumberFormat::Custom(format)) => vec![NumberPart {
            kind: NumberPartKind::Literal,
            value: format(value),
        }],
        Some(NumberFormat::Options(options)) => {
            number_formatter(locale, Some(options)).format_to_parts(Some(value))
        }
        None => number_formatter(locale, None).format_to_parts(Some(value)),
    }
}

/// Reads a finite number typed in the locale's format.
#[must_use]
#[doc(alias = "parseNumber")]
pub fn parse_number(
    text: &str,
    locale: Option<&str>,
    format: Option<&NumberFormatOptions>,
) -> Option<f64> {
    parse::parse(&number_formatter(locale, format), text)
}

/// Checks whether text could still become a number in the locale's format.
#[must_use]
#[doc(alias = "isPartialNumber")]
pub fn is_partial_number(
    text: &str,
    locale: Option<&str>,
    format: Option<&NumberFormatOptions>,
    allow_negative: bool,
) -> bool {
    parse::partial(&number_formatter(locale, format), text, allow_negative)
}

/// Options for interpreting a numeric keystroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NumberKeyOptions {
    /// Track orientation.
    pub orientation: NumberOrientation,
    /// Writing direction for horizontal tracks.
    pub dir: NumberDirection,
    /// Arrow keys to treat as steps.
    pub arrows: NumberArrows,
}

/// Orientation of a numeric control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberOrientation {
    /// Left and right follow the writing direction.
    #[default]
    Horizontal,
    /// Right always increases the value.
    Vertical,
}

/// Writing direction of a numeric control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberDirection {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left.
    Rtl,
}

/// Arrow keys read as numeric steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberArrows {
    /// All four arrow keys.
    #[default]
    All,
    /// Left and right.
    Horizontal,
    /// Up and down.
    Vertical,
}

/// Reads the numeric move requested by a native key, including Shift and Alt.
#[must_use]
#[doc(alias = "stepFromKey")]
pub fn step_from_key(
    event: &gpui::Keystroke,
    options: NumberKeyOptions,
    composing: bool,
) -> Option<NumberMove> {
    key_move(
        read_key(&event.key)?,
        options,
        event.modifiers.shift,
        event.modifiers.alt,
        composing,
    )
}

pub(crate) fn read_key(key: &str) -> Option<NumberKey> {
    Some(match key {
        "left" => NumberKey::Left,
        "right" => NumberKey::Right,
        "up" => NumberKey::Up,
        "down" => NumberKey::Down,
        "home" => NumberKey::Home,
        "end" => NumberKey::End,
        "pageup" => NumberKey::PageUp,
        "pagedown" => NumberKey::PageDown,
        _ => return None,
    })
}

fn key_move(
    key: NumberKey,
    options: NumberKeyOptions,
    shift: bool,
    alt: bool,
    composing: bool,
) -> Option<NumberMove> {
    if composing {
        return None;
    }
    let size = if shift {
        NumberStepSize::Large
    } else if alt {
        NumberStepSize::Small
    } else {
        NumberStepSize::Step
    };
    let flip =
        options.orientation == NumberOrientation::Horizontal && options.dir == NumberDirection::Rtl;
    let (positive, size) = match key {
        NumberKey::Home => return Some(NumberMove::Min),
        NumberKey::End => return Some(NumberMove::Max),
        NumberKey::PageUp => (true, NumberStepSize::Large),
        NumberKey::PageDown => (false, NumberStepSize::Large),
        NumberKey::Up if options.arrows != NumberArrows::Horizontal => (true, size),
        NumberKey::Down if options.arrows != NumberArrows::Horizontal => (false, size),
        NumberKey::Right if options.arrows != NumberArrows::Vertical => (!flip, size),
        NumberKey::Left if options.arrows != NumberArrows::Vertical => (flip, size),
        _ => return None,
    };
    Some(if positive {
        NumberMove::Increase(size)
    } else {
        NumberMove::Decrease(size)
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "number")))]
mod tests;
