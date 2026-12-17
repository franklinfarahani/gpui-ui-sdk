#![doc = include_str!("../README.md")]
#![doc = include_str!("../PORT.md")]
#![cfg_attr(
    feature = "test-support",
    doc = "\n### Testing support\n\nUse [`testing::mount`] for a native GPUI test window."
)]
#![cfg_attr(
    not(feature = "test-support"),
    doc = "\n### Testing support\n\nEnable the `test-support` feature for native GPUI test windows."
)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

// Cargo tracks env! in dep-info. Switching focused modules must invalidate the
// previous test binary even when no source file has changed.
#[cfg(all(test, sdk_focus))]
const _: &str = env!("GPUI_SDK_TEST_MODULES");

pub mod agent;
pub mod basic;
pub mod calendar;
pub mod checks;
pub mod collections;
pub mod color;
pub mod colors;
pub mod controls;
pub mod crop;
pub mod dates;
pub mod dnd;
pub mod editors;
pub mod feedback;
pub mod forms;
pub mod grid;
pub mod inputs;
pub mod kernel;
pub mod layout;
pub mod manipulation;
pub mod menus;
pub mod motion;
pub mod multiline;
pub mod navigation;
pub mod numeric;
pub mod overlays;
pub mod panes;
pub mod platform;
pub mod position;
pub mod scroll;
pub mod search;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod text;
pub mod theme;
pub mod timeline;
pub mod tree_view;
pub mod widgets;

mod calendar_view;
mod choice;
mod listbox;
mod select;
mod slider;

pub use calendar_view::{Calendar, CalendarOptions, DateChanged};
pub use choice::{ChoiceChanged, ChoiceGroup, ChoiceStyle};
pub use listbox::{ListBox, ListChanged};
pub use select::{
    OptionGroup, PickerFilter, PickerInput, PickerOption, Select, SelectInitialFocus,
    SelectLoadMore, SelectQueryChanged, SelectValuesChanged, SelectionChanged, ValuedPickerOption,
    popup,
};
pub use slider::{Slider, ValueChanged, ValueCommitted};
pub use time;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.nfd()
        .filter(|&c| !is_combining_mark(c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ł' => 'l',
            'ø' => 'o',
            'đ' => 'd',
            'ħ' => 'h',
            'ŧ' => 't',
            _ => c,
        })
        .collect()
}

fn printable_key(stroke: &gpui::Keystroke) -> Option<char> {
    let text = if stroke.key == "space" {
        " "
    } else {
        stroke.key_char.as_deref().unwrap_or(&stroke.key)
    };
    let mut chars = text.chars();
    let ch = chars.next()?;
    (!ch.is_control() && chars.next().is_none()).then_some(ch)
}
