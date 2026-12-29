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
/// Load query results and subsequent pages through a cancellable GPUI task.
#[doc(alias = "async-options")]
pub mod async_options {
    pub use crate::lists::{
        AsyncOptions, AsyncOptionsContext, AsyncOptionsOptions, AsyncOptionsState,
        AsyncOptionsStatus, create_async_options,
    };
}
pub mod autocomplete;
pub mod avatar;
#[cfg(test)]
mod basic;
pub mod button;
pub mod calendar;
pub mod canvas;
pub mod carousel;
pub mod checkbox;
mod checks;
pub mod collapsible;
mod collections;
pub mod color;
#[doc(alias = "color-picker")]
pub mod color_picker;
pub mod combobox;
pub mod command;
#[cfg(test)]
mod controls;
pub mod date;
pub mod date_input;
#[doc(alias = "date-picker")]
pub mod date_picker;
mod dates;
pub mod dialog;
/// The shared Alert Dialog entry from Core's `./alert-dialog`.
pub mod alert_dialog {
    pub use crate::dialog::{
        AlertDialogBackdropState, AlertDialogCloseActionDetails, AlertDialogCloseProps,
        AlertDialogCloseState, AlertDialogContentProps, AlertDialogContentState,
        AlertDialogController, AlertDialogOpenChangeReason, AlertDialogOptions,
        AlertDialogPayloadChangeReason, AlertDialogPrimitive, AlertDialogShortcutProps,
        AlertDialogShortcutState, AlertDialogTriggerProps, AlertDialogTriggerState, ConfirmEntry,
        ConfirmOptions, confirm, create_alert_dialog_controller, create_confirm,
    };
}
#[doc(alias = "direct-manipulation")]
pub mod direct_manipulation;
pub mod disclosure;
pub mod drag_and_drop;
pub mod drawer;
mod editors;
pub mod field;
pub mod file_input;
pub mod focus;
pub mod form;
pub mod forms;
pub mod gauge;
/// Gesture physics from the Core `gesture` entry. Options and result types live in [`motion`].
pub mod gesture {
    pub use crate::motion::{
        create_velocity_tracker, project_distance, rubber_band, sector_of, solve_spring,
    };
}
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid", sdk_focus = "selection")))]
mod grid;
#[doc(alias = "hover-card")]
pub mod hover_card;
pub mod image;
#[doc(alias = "image-cropper")]
pub mod image_cropper;
pub mod input;
mod inputs;
pub mod kernel;
pub mod label;
mod layout;
pub mod lists;
pub mod menu;
pub mod menubar;
mod menus;
pub mod meter;
pub mod motion;
mod navigation;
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
pub mod renderer;
pub mod resizable;
mod scroll;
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
pub mod timeline;
pub mod toast;
pub mod toggle;
#[doc(alias = "token-input")]
pub mod token_input;
pub mod toolbar;
pub mod tooltip;
pub mod tree;
#[doc(alias = "trigger-menu")]
pub mod trigger_menu;
pub mod waterfall;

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
