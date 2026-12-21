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

// Cargo tracks env! in dep-info. Switching focused modules must invalidate the
// previous test binary even when no source file has changed.
#[cfg(all(test, sdk_focus))]
const _: &str = env!("GPUI_SDK_TEST_MODULES");

pub mod accordion;
pub mod agent;
pub mod autocomplete;
pub mod avatar;
pub mod basic;
pub mod button;
pub mod calendar;
pub mod canvas;
pub mod carousel;
pub mod checkbox;
pub mod checks;
pub mod collapsible;
pub mod collections;
pub mod color;
#[doc(alias = "color-picker")]
pub mod color_picker;
pub mod combobox;
pub mod command;
pub mod controls;
pub mod date;
pub mod date_input;
#[doc(alias = "date-picker")]
pub mod date_picker;
pub mod dates;
#[doc(alias = "direct-manipulation")]
pub mod direct_manipulation;
pub mod disclosure;
pub mod drag_and_drop;
pub mod editors;
pub mod feedback;
pub mod field;
pub mod file_input;
pub mod focus;
pub mod form;
pub mod forms;
pub mod gauge;
pub mod grid;
#[doc(alias = "hover-card")]
pub mod hover_card;
pub mod image;
#[doc(alias = "image-cropper")]
pub mod image_cropper;
pub mod input;
pub mod inputs;
pub mod kernel;
pub mod label;
pub mod layout;
pub mod lists;
pub mod menu;
pub mod menubar;
pub mod menus;
pub mod meter;
pub mod motion;
pub mod navigation;
#[doc(alias = "navigation-menu")]
pub mod navigation_menu;
pub mod number;
#[doc(alias = "number-input")]
pub mod number_input;
pub mod otp_input;
pub mod overlays;
pub mod page;
pub mod pagination;
pub mod parts;
pub mod password_input;
pub mod platform;
pub mod popover;
pub mod popups;
pub mod preferences;
pub mod progress;
pub mod radio;
pub mod rating;
pub mod resizable;
pub mod scroll;
#[doc(alias = "scroll-area")]
pub mod scroll_area;
mod search;
pub mod segmented_control;
pub mod select;
pub mod selection;
pub mod separator;
pub mod shortcuts;
pub mod slider;
pub mod storage;
pub mod switch;
pub mod tabs;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod text;
pub mod theme;
pub mod timeline;
pub mod toggle;
#[doc(alias = "token-input")]
pub mod token_input;
pub mod toolbar;
pub mod tooltip;
pub mod tree;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tree_view")))]
mod tree_view;
#[doc(alias = "trigger-menu")]
pub mod trigger_menu;
pub mod waterfall;
pub mod widgets;

mod foundation;
pub mod listbox;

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
