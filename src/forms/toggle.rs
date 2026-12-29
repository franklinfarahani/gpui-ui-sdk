use crate::kernel::{ChangeReason, EventDetails, InputEvent};

/// Whether a checkbox is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckedState {
    /// Not checked.
    #[default]
    Unchecked,
    /// Checked.
    Checked,
    /// Partly checked, like a parent of a group where only some are. A press
    /// makes it checked.
    Indeterminate,
}

impl From<bool> for CheckedState {
    fn from(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

/// What a checkbox and its indicator show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckboxState {
    /// Whether it's checked. False while indeterminate.
    pub checked: bool,
    /// Whether it's indeterminate, for a partly checked group.
    pub indeterminate: bool,
    /// Whether it's disabled, by itself, its group or a field.
    pub disabled: bool,
    /// Whether it stays focusable and submitted, but presses don't change it.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether a form won't submit until it's checked.
    pub required: bool,
}

/// Why a checkbox's checked state changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckboxCheckedChangeReason {
    /// Activation of the control.
    #[doc(alias = "press")]
    Press,
    /// The form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Restored saved state.
    #[doc(alias = "restore")]
    Restore,
    /// A direct API call.
    #[doc(alias = "imperative")]
    Imperative,
}
/// Overrides for a checkbox controller write.
pub type CheckboxChangeOptions = crate::kernel::ChangeOptions<CheckboxCheckedChangeReason>;

impl From<CheckboxCheckedChangeReason> for ChangeReason {
    fn from(reason: CheckboxCheckedChangeReason) -> Self {
        match reason {
            CheckboxCheckedChangeReason::Imperative => Self::Imperative,
            CheckboxCheckedChangeReason::Press => Self::Press,
            CheckboxCheckedChangeReason::Reset => Self::Reset,
            CheckboxCheckedChangeReason::Restore => Self::Restore,
        }
    }
}

pub(crate) fn toggle_details<R: Copy + Into<ChangeReason>>(
    reason: R,
    event: Option<InputEvent>,
) -> EventDetails<R, InputEvent> {
    let source = reason
        .into()
        .source(event.as_ref().map(InputEvent::source), Default::default());
    EventDetails {
        reason,
        event,
        source,
    }
}

pub(crate) fn checkbox_interaction(
    options: CheckboxChangeOptions,
) -> EventDetails<CheckboxCheckedChangeReason, InputEvent> {
    toggle_details(
        options
            .reason
            .unwrap_or(CheckboxCheckedChangeReason::Imperative),
        options.event,
    )
}

/// Why a text field's value changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputValueChangeReason {
    /// The user edited the field.
    #[doc(alias = "input-change")]
    InputChange,
    /// The clear affordance was pressed.
    #[doc(alias = "clear-press")]
    ClearPress,
    /// The form reset.
    #[doc(alias = "reset")]
    Reset,
    /// A direct API call.
    #[doc(alias = "imperative")]
    Imperative,
}
