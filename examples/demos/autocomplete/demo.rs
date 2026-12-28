use super::variant::{fruit_parts, fruits};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::autocomplete::{Autocomplete, AutocompleteOptions};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: fruits(),
                label: Some("Favorite fruit".into()),
                placeholder: Some("e.g. Mango".into()),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Favorite fruit"), cx);
        field
    });
    div().w(px(320.)).max_w_full().child(field)
}
