use super::variant::{countries, parts, row};
use crate::shared::styles;
use gpui::{App, IntoElement, SharedString, Styled as _, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxItemText, ComboboxOptions, create_combobox_controller},
    text::MatchMode,
};
use std::{cell::RefCell, rc::Rc};

pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let query = Rc::new(RefCell::new(SharedString::default()));
    let typed = query.clone();
    let controller = create_combobox_controller();
    let mut options = ComboboxOptions::default()
        .items(countries())
        .on_query_change(move |text, _| {
            typed.replace(text.clone());
        });
    options.controller = Some(controller.clone());
    options.label = Some("Country".into());
    let mut parts = parts("Country", controller);
    parts.item = Rc::new(move |item| {
        let matches = ComboboxItemText::state(&item.label, &query.borrow(), MatchMode::Contains);
        let color = styles::colors().surface_2;
        row(&item).child(div().flex().children(matches.segments.into_iter().map(
            |(text, matched)| {
                div()
                    .when(matched, |run| {
                        run.bg(color).font_weight(gpui::FontWeight::BOLD)
                    })
                    .child(text)
            },
        )))
    });
    cx.new(|cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo
    })
}
