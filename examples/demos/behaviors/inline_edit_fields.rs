// Adapted from UI SDK's inline-edit-fields example (Apache-2.0).
use gpui::{App, IntoElement, Window};

pub(super) const PRODUCT: [(&str, &str); 3] =
    [("Name", "Desk lamp"), ("Price", "49"), ("SKU", "LMP-204")];

// Matches Number.isFinite(Number(text)) for decimal and prefixed input.
pub(super) fn valid_price(text: &str) -> bool {
    if text.is_empty() || text.parse::<f64>().is_ok_and(f64::is_finite) {
        return true;
    }
    let radix = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => 16,
        [b'0', b'o' | b'O', ..] => 8,
        [b'0', b'b' | b'B', ..] => 2,
        _ => return false,
    };
    text.len() > 2
        && text[2..]
            .chars()
            .try_fold(0_f64, |n, ch| {
                Some(n * f64::from(radix) + f64::from(ch.to_digit(radix)?))
            })
            .is_some_and(f64::is_finite)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(window, cx, false)
}
