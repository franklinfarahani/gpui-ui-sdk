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
