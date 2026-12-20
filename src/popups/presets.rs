use super::{Modal, Side};
use gpui::Role;
use std::time::Duration;

/// Interaction pattern selected by a popup preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupBehavior {
    /// Flows from its trigger in the tab order.
    Popover,
    /// Draws independently of its trigger.
    Dialog,
    /// Opens as a pointer or focus preview.
    HoverCard,
    /// Describes the trigger without taking focus.
    Tooltip,
}

/// Shared behavior and defaults for a family of popups.
#[derive(Clone, Copy, Debug)]
pub struct PopupPreset {
    /// Interaction pattern.
    pub behavior: PopupBehavior,
    /// Accessible content role, when it has one.
    pub role: Option<Role>,
    /// Default modality.
    pub modal: Option<Modal>,
    /// Default side of positioned content.
    pub side: Option<Side>,
    /// Time before opening on pointer hover.
    pub delay: Option<Duration>,
    /// Time before closing once the pointer leaves.
    #[doc(alias = "closeDelay")]
    pub close_delay: Option<Duration>,
    /// Time before opening on focus.
    #[doc(alias = "focusDelay")]
    pub focus_delay: Option<Duration>,
    /// Passes the active trigger's payload to content.
    pub payload: bool,
    /// Places content beside the trigger or anchor.
    pub placement: bool,
    /// Supports presentation as a sheet.
    pub presentation: bool,
    /// Supports refusing dismissal.
    pub dismissal: bool,
    /// Opens on a press.
    pub press: bool,
    /// Can open on pointer hover.
    pub hover: bool,
    /// Opens on keyboard focus.
    pub focus: bool,
    /// Participates in warm group timing.
    pub group: bool,
    /// Uses the trigger's label for untitled content.
    #[doc(alias = "triggerName")]
    pub trigger_name: bool,
    /// Clears host defaults. GPUI has no default popover styles.
    #[doc(alias = "resetStyles")]
    pub reset_styles: bool,
    /// Exposes the current input modality.
    pub modality: bool,
}

/// Nonmodal anchored content opened by a button.
#[doc(alias = "popoverPreset")]
pub const POPOVER_PRESET: PopupPreset = PopupPreset {
    behavior: PopupBehavior::Popover,
    role: Some(Role::Dialog),
    modal: Some(Modal::None),
    side: None,
    delay: None,
    close_delay: None,
    focus_delay: None,
    payload: true,
    placement: true,
    presentation: true,
    dismissal: true,
    press: true,
    hover: true,
    focus: false,
    group: false,
    trigger_name: false,
    reset_styles: true,
    modality: false,
};

/// Modal dialog content opened by a button.
#[doc(alias = "dialogPreset")]
pub const DIALOG_PRESET: PopupPreset = PopupPreset {
    behavior: PopupBehavior::Dialog,
    modal: Some(Modal::Full),
    placement: false,
    hover: false,
    trigger_name: true,
    ..POPOVER_PRESET
};

/// Hover and focus preview with delayed closing.
#[doc(alias = "hoverCardPreset")]
pub const HOVER_CARD_PRESET: PopupPreset = PopupPreset {
    behavior: PopupBehavior::HoverCard,
    role: None,
    modal: None,
    delay: Some(Duration::from_millis(600)),
    close_delay: Some(Duration::from_millis(300)),
    presentation: false,
    dismissal: false,
    press: false,
    focus: true,
    ..POPOVER_PRESET
};

/// Hover and focus description that never takes focus.
#[doc(alias = "tooltipPreset")]
pub const TOOLTIP_PRESET: PopupPreset = PopupPreset {
    behavior: PopupBehavior::Tooltip,
    role: Some(Role::Tooltip),
    side: Some(Side::Top),
    close_delay: Some(Duration::ZERO),
    focus_delay: Some(Duration::ZERO),
    group: true,
    ..HOVER_CARD_PRESET
};
