use super::variant::{fruit_parts, fruits};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::autocomplete::{Autocomplete, AutocompleteOptions};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                label: Some("Favorite fruit".into()),
                placeholder: Some("e.g. Mango".into()),
                items: fruits(),
                ..Default::default()
            },
            cx,
        );
        let mut parts = fruit_parts("Favorite fruit");
        parts.content_props.enter_duration = Duration::from_millis(200);
        parts.content_props.exit_duration = Duration::from_millis(150);
        field.set_parts(parts, cx);
        field
    })
}
