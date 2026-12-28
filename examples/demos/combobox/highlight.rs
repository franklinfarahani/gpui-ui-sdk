use super::variant::{country_parts, keyword_countries, row};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::{Combobox, ComboboxOptions};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(keyword_countries());
        options.label = Some("Country".into());
        options.placeholder = Some("Search countries…".into());
        let mut parts = country_parts();
        parts.item_text = Some(Rc::new(|item, matches| {
            let colors = styles::colors();
            row(&item)
                .child(div().flex().children(matches.segments.into_iter().map(
                    |(text, matched)| {
                        div()
                            .when(matched, |run| {
                                run.bg(colors.tint)
                                    .text_color(colors.ink)
                                    .font_weight(gpui::FontWeight::BOLD)
                            })
                            .child(text)
                    },
                )))
                .when(item.selected, |row| row.child(styles::check_icon()))
        }));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo
    })
}
