//! Native numeric controls and locale-aware display and editing.
mod gauge;
mod number_input;
mod range;

pub use gauge::{Meter, Rating, RatingChanged};
pub use number_input::{
    NumberButtonState, NumberInput, NumberInputChanged, NumberInputCommitted, NumberInputOptions,
    NumberInputReason, NumberInputUpdate, NumberScrubOrientation,
};
pub use range::{RangeSlider, RangeSliderChanged, RangeSliderCommitted, RangeSliderOptions};

use crate::number::NumberKey;
use gpui::Keystroke;

fn number_key(key: &Keystroke) -> Option<NumberKey> {
    if key.modifiers.control || key.modifiers.platform || key.modifiers.function {
        return None;
    }
    crate::number::read_key(&key.key)
}
