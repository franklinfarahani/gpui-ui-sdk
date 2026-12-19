/// Whether `type` is a button's: `button`, `submit` or `reset`.
///
/// ```
/// # use gpui_ui_sdk::kernel::is_button_type;
/// assert!(is_button_type("submit"));
/// assert!(!is_button_type("text"));
/// ```
#[doc(alias = "isButtonType")]
#[must_use]
pub fn is_button_type(r#type: &str) -> bool {
    matches!(r#type, "button" | "submit" | "reset")
}

/// Whether an element takes a button's `type`: a `<button>`, an `<input>`, or
/// a custom element, which may submit a form by default without one.
///
/// ```
/// # use gpui_ui_sdk::kernel::takes_button_type;
/// assert!(takes_button_type("my-button"));
/// assert!(!takes_button_type("div"));
/// ```
#[doc(alias = "takesButtonType")]
#[must_use]
pub fn takes_button_type(local_name: &str) -> bool {
    local_name == "button" || local_name == "input" || local_name.contains('-')
}
