//! Upstream: `forms` in `@ui-sdk/core`, `packages/core/src/foundation/forms/index.ts`.
//!
//! Upstream `reasons: ["file-type", "virus"]` on a `FileRejection` is:
//!
//! ```
//! # use gpui_ui_sdk::forms::*;
//! let reasons = vec![FileRejectionReason::FileType, FileRejectionReason::Other("virus".into())];
//! ```
//!
//! Forced adaptations:
//!
//! - An open string union, `FileRejectionReason | (string & {})` → the
//!   [`FileRejectionReason`] enum plus `Other(SharedString)` for any other
//!   string: a Rust enum can't also be any string.
//!
//! Native form controls and explicit form coordination.

/// Identifier used when associating an external label with its field's control.
#[must_use]
#[doc(alias = "fieldControlId")]
pub fn field_control_id(field_id: &str) -> String {
    format!("{field_id}-control")
}

/// Refresh field parts after a native control reports new validity.
#[doc(alias = "validityChanged")]
pub fn validity_changed(
    field: &crate::kernel::PrimitiveInstance<crate::field::FieldApi>,
    cx: &mut gpui::App,
) {
    field.context().notify(cx);
}

pub(crate) mod files;
mod hints;
mod toggle;

pub use files::{
    FileAccept, FileLike, FileRejection, FileRejectionReason, FileRules, format_file_size,
    relative_path,
};
pub(crate) use files::{collect_paths, drag_paths_match, in_memory_image};
pub use hints::*;
pub use toggle::*;

use gpui::{Context, Focusable, SharedString, Window};

use files::{InMemoryFile, SelectedFile};

#[cfg(test)]
mod legacy;
#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "input",
        sdk_focus = "overlays",
        sdk_focus = "text",
        sdk_focus = "date_input"
    )
))]
pub(crate) use legacy::Field;
#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "input",
        sdk_focus = "overlays",
        sdk_focus = "text"
    )
))]
pub(crate) use legacy::Form;
#[cfg(test)]
pub(crate) use legacy::Violation;

/// A value submitted under a field's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormValue {
    /// A textual value.
    Text(SharedString),
    /// A local selection, including its original path and relative directory.
    File(SelectedFile),
    /// Encoded clipboard or camera contents retained by the submission.
    FileBytes(InMemoryFile),
}

#[cfg(test)]
impl FormValue {
    /// The text of a non-file entry.
    #[must_use]
    pub(crate) fn as_text(&self) -> Option<&SharedString> {
        match self {
            Self::Text(value) => Some(value),
            Self::File(_) | Self::FileBytes(_) => None,
        }
    }
}

impl std::fmt::Display for FormValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Text(value) => value,
            Self::File(file) => file.name(),
            Self::FileBytes(file) => &file.name,
        })
    }
}

/// A submitted form's ordered entries, including repeated names.
pub(crate) type FormEntries = Vec<(SharedString, FormValue)>;

/// The contract for a GPUI entity participating in a form.
pub(crate) trait FormControl: Focusable + Sized + 'static {
    /// Supplies entries in submission order. Disabled controls return no entries.
    #[cfg(test)]
    fn form_values(&self) -> Vec<FormValue>;
    /// Returns active violations. Controls barred from validation return no violations.
    #[cfg(test)]
    fn violations(&self) -> Vec<Violation>;
    /// Called at submission time, including rejected submissions.
    fn on_submit(&mut self, _cx: &mut Context<Self>) {}
    /// Performs submission cleanup while the field is disabled, without submitting a value.
    #[cfg(test)]
    fn on_disabled_submit(&mut self, _cx: &mut Context<Self>) {}
    /// Activates a control through its field label. Groups use the default focus behavior.
    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle(cx).focus(window, cx);
    }
    /// Applies disabled state inherited from a field.
    fn set_field_disabled(&mut self, _disabled: bool, _cx: &mut Context<Self>) {}
    /// Restores the current default.
    fn reset(&mut self, cx: &mut Context<Self>);
}
