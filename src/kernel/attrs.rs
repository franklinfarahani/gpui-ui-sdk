use gpui::SharedString;
use std::fmt::Write;

/// A value made safe inside an id, like `format!("{id}-item-{}", id_part(value))`.
/// Values may hold spaces or `%`, which would break a reference to the id.
///
/// ```
/// # use gpui_ui_sdk::kernel::id_part;
/// assert_eq!(id_part("New York"), "New%20York");
/// assert_eq!(id_part("plain"), "plain");
/// ```
#[doc(alias = "idPart")]
#[must_use]
pub fn id_part(value: &str) -> SharedString {
    if !value.chars().any(unsafe_id_part) {
        return SharedString::new(value);
    }
    let mut safe = String::with_capacity(value.len() + 8);
    for character in value.chars() {
        if unsafe_id_part(character) {
            let mut bytes = [0; 4];
            for byte in character.encode_utf8(&mut bytes).bytes() {
                let _ = write!(safe, "%{byte:02X}");
            }
        } else {
            safe.push(character);
        }
    }
    safe.into()
}

// JavaScript's `\s` and `%`. Unicode `White_Space` has U+0085 but not U+FEFF;
// `\s` is the other way round.
fn unsafe_id_part(character: char) -> bool {
    match character {
        '%' | '\u{feff}' => true,
        '\u{85}' => false,
        _ => character.is_whitespace(),
    }
}
