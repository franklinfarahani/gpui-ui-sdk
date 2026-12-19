//! Semantic colors for GPUI controls.
//!
//! Colors are RGB values accepted by [`gpui::rgb`]. Install a palette with
//! `cx.set_global(palette)` and call `cx.refresh_windows()` after changing it.
//! Applications that don't install one get [`Palette::LIGHT`].

use gpui::{App, Global, WindowAppearance};

/// The colors of a control and its surrounding surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Outer canvas.
    pub background: u32,
    /// Cards and floating controls.
    pub surface: u32,
    /// Labels and values.
    pub text: u32,
    /// Captions and secondary labels.
    pub muted: u32,
    /// Inactive controls and separators.
    pub border: u32,
    /// Unselected tracks and control groups.
    pub track: u32,
    /// Filled controls and focus rings.
    pub accent: u32,
    /// Text or glyphs over the accent.
    pub on_accent: u32,
    /// Hovered primary button.
    pub accent_hover: u32,
    /// Focused primary button.
    pub accent_focus: u32,
    /// Highlighted rows and summaries.
    pub highlight: u32,
    /// Text over a highlighted surface.
    pub on_highlight: u32,
    /// Selected text and drag targets.
    pub selection: u32,
    /// Ratings and search matches.
    pub warning: u32,
    /// Completed steps.
    pub success: u32,
    /// Rejected drop targets.
    pub danger_surface: u32,
    /// Validation messages and invalid borders.
    pub danger: u32,
}

impl Global for Palette {}

impl Palette {
    /// Neutral light surfaces with a blue accent.
    pub const LIGHT: Self = Self {
        selection: 0xbcd8ff,
        warning: 0xa16207,
        success: 0x18744e,
        danger_surface: 0xfee4e2,
        danger: 0xb42318,
        background: 0xf5f5f5,
        surface: 0xffffff,
        text: 0x171717,
        muted: 0x606060,
        border: 0xd4d4d4,
        track: 0xe8e8e8,
        accent: 0x145fc0,
        on_accent: 0xffffff,
        accent_hover: 0x104e9c,
        accent_focus: 0x0c3975,
        highlight: 0xe6f0ff,
        on_highlight: 0x103f83,
    };

    /// Neutral dark surfaces with a blue accent.
    pub const DARK: Self = Self {
        selection: 0x254875,
        warning: 0xfacc66,
        success: 0x74dbad,
        danger_surface: 0x501f22,
        danger: 0xff918a,
        background: 0x101010,
        surface: 0x191919,
        text: 0xf5f5f5,
        muted: 0xb3b3b3,
        border: 0x444444,
        track: 0x333333,
        accent: 0x70afff,
        on_accent: 0x101010,
        accent_hover: 0x96c5ff,
        accent_focus: 0xc2deff,
        highlight: 0x182e4d,
        on_highlight: 0xbddaff,
    };

    /// The installed application palette, falling back to light surfaces.
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or(Self::LIGHT)
    }

    /// Selects the default palette matching a native window's appearance.
    #[must_use]
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::DARK,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::LIGHT,
        }
    }
}

// Media overlays need fixed contrast against arbitrary image data.
pub(crate) mod media {
    pub(crate) const CANVAS: u32 = 0x202124;
    pub(crate) const HANDLE: u32 = 0xffffff;
    pub(crate) const HANDLE_OUTLINE: u32 = 0x161616;
    pub(crate) const FOCUS: u32 = 0x70baff;
    pub(crate) const MASK: u32 = 0x00000099;
    pub(crate) const GUIDE: u32 = 0xffffff80;
    pub(crate) const CHECKER: u32 = 0xc7c7c7;
}
/// Translucent backdrop over arbitrary content (RGBA).
pub(crate) const SCRIM: u32 = 0x00000066;
