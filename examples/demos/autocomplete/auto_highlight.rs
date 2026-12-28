use super::variant::{fruit_parts, fruits};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::autocomplete::{Autocomplete, AutocompleteOptions};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: fruits(),
                label: Some("Fruit".into()),
                placeholder: Some("Type, then Enter".into()),
                auto_highlight: true,
                r#loop: false,
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Fruit"), cx);
        field
    });
    div().w(px(320.)).max_w_full().child(field)
}
