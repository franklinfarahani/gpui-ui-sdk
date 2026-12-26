use super::variant::{action, countries, parts};
use gpui::{App, IntoElement, Styled as _, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, create_combobox_controller},
    lists::ListFilter,
    text::fuzzy_score,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = create_combobox_controller();
    let mut options = ComboboxOptions::default().items(countries());
    options.controller = Some(controller.clone());
    options.label = Some("Country".into());
    let combo = window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts("Country", controller), cx);
        combo
    });
    let filters = [
        ("Contains", ListFilter::Contains),
        ("Starts with", ListFilter::StartsWith),
        (
            "Fuzzy",
            ListFilter::Rank(Rc::new(|item, query| {
                item.keywords
                    .iter()
                    .map(|keyword| fuzzy_score(keyword, query))
                    .fold(fuzzy_score(&item.label, query), f64::max)
            })),
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .gap_2()
                .child("Filter")
                .children(filters.into_iter().map(|(label, filter)| {
                    let combo = combo.clone();
                    action(label).on_click(move |_, window, cx| {
                        combo.update(cx, |combo, cx| {
                            combo.set_filter(filter.clone(), window, cx);
                            combo.focus(window, cx);
                            combo.set_open(true, Default::default(), window, cx);
                        });
                    })
                })),
        )
        .child(combo)
}
