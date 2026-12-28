use super::variant::{countries, country_parts};
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::combobox::{Combobox, ComboboxAutoHighlight, ComboboxOptions};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(countries());
        options.label = Some("Country".into());
        options.placeholder = Some("Type “sw” and press Enter".into());
        options.auto_highlight = ComboboxAutoHighlight::OnQuery;
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(country_parts(), cx);
        combo
    })
}
