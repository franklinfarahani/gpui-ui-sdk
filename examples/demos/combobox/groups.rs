// Adapted from UI SDK's grouped combobox example (Apache-2.0).
use super::variant::{search_parts, timezones};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::combobox::{Combobox, ComboboxOptions, ComboboxParts};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(timezones(true));
        options.label = Some("Timezone".into());
        options.placeholder = Some("Search cities…".into());
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                group_label: Rc::new(|label| {
                    div()
                        .px_2()
                        .text_sm()
                        .text_color(styles::colors().muted)
                        .child(label)
                }),
                separator: Rc::new(|| div().my_1().h(px(1.)).bg(styles::colors().line_faint)),
                empty: Some(Rc::new(|_| div().p_2().child("No cities found."))),
                ..search_parts("Timezone", Some("Show timezones"))
            },
            cx,
        );
        combo
    })
}
