//! Native numeric controls and locale-aware display and editing.
mod gauge;
mod locale;
mod number_input;
mod range;

pub use gauge::{Meter, Rating, RatingChanged};
pub use locale::{NumberFormat, NumberPart, NumberPartKind, NumberStyle};
pub use number_input::{
    NumberButtonState, NumberInput, NumberInputChanged, NumberInputCommitted, NumberInputOptions,
    NumberInputReason, NumberInputUpdate, NumberScrubOrientation,
};
pub use range::{
    RangeSlider, RangeSliderChanged, RangeSliderCommitted, RangeSliderOptions, parse_range,
};

use crate::controls::NumberKey;
use gpui::Keystroke;

/// Formats a finite number with caller-provided display text.
pub fn format_number_with(value: Option<f64>, format: impl FnOnce(f64) -> String) -> String {
    value
        .filter(|value| value.is_finite())
        .map_or_else(String::new, format)
}

/// Formats both endpoints using caller-provided display text.
pub fn format_number_range_with(start: f64, end: f64, format: impl Fn(f64) -> String) -> String {
    if !start.is_finite() || !end.is_finite() {
        return String::new();
    }
    format!("{} – {}", format(start), format(end))
}

/// Formats caller-provided display text as a single literal part.
pub fn format_number_to_parts_with(
    value: Option<f64>,
    format: impl FnOnce(f64) -> String,
) -> Vec<NumberPart> {
    value
        .filter(|value| value.is_finite())
        .map(|value| NumberPart {
            kind: NumberPartKind::Literal,
            value: format(value),
        })
        .into_iter()
        .collect()
}

fn number_key(key: &Keystroke) -> Option<NumberKey> {
    if key.modifiers.control || key.modifiers.platform || key.modifiers.function {
        return None;
    }
    Some(match key.key.as_str() {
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
