// Adapted from UI SDK's controlled example (Apache-2.0).
use super::variant::{action, countries, country_parts};
use crate::shared::log;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::{Combobox, ComboboxOptions, ComboboxSelection};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Pending {
    value: Option<ComboboxSelection>,
    query: Option<gpui::SharedString>,
    open: Option<bool>,
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let combo = window
        .use_state(cx, |window, cx| {
            let pending = Rc::new(RefCell::new(Pending::default()));

            let owner = Rc::new(RefCell::new(None::<gpui::WeakEntity<Combobox>>));
            let async_window = window.to_async(cx);
            let mut options = ComboboxOptions::default()
                .items(countries())
                .on_value_change({
                    let pending = pending.clone();
                    move |value, details| {
                        let key = match value {
                            ComboboxSelection::Single(Some(key)) => key
                                .get::<gpui::SharedString>()
                                .map(AsRef::as_ref)
                                .unwrap_or("null"),
                            _ => "null",
                        };
                        log(format!("value: {key} ({})", details.reason.as_ref()));
                        pending.borrow_mut().value = Some(value.clone());
                    }
                })
                .on_query_change({
                    let pending = pending.clone();
                    move |query, details| {
                        log(format!("query: “{query}” ({})", details.reason.as_ref()));
                        pending.borrow_mut().query = Some(query.clone());
                    }
                })
                .on_open_change({
                    let pending = pending.clone();
                    let owner = owner.clone();
                    move |open, details| {
                        log(format!("open: {open} ({})", details.reason.as_ref()));
                        pending.borrow_mut().open = Some(*open);
                        if let Some(combo) = owner.borrow().clone() {
                            async_window
                                .spawn(async move |cx| {
                                    _ = cx.update(|_, cx| {
                                        if let Some(combo) = combo.upgrade() {
                                            cx.notify(combo.entity_id());
                                        }
                                    });
                                })
                                .detach();
                        }
                    }
                });

            options.label = Some("Country".into());
            options.value = Some(ComboboxSelection::Single(Some("fr".into())));
            options.query = Some("France".into());
            options.open = Some(false);
            options.placeholder = Some("Search countries…".into());
            options.debug = true;
            let combo = cx.new(|cx| {
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(country_parts(), cx);
                combo
            });
            owner.replace(Some(combo.downgrade()));
            window
                .observe(&combo, cx, move |combo, window, cx| {
                    let change = pending.take();
                    if change.value.is_none() && change.query.is_none() && change.open.is_none() {
                        return;
                    }
                    combo.update(cx, |combo, cx| {
                        let value = change.value.unwrap_or_else(|| combo.get_value().clone());
                        let query = change.query.unwrap_or_else(|| combo.get_query());
                        let open = change.open.unwrap_or_else(|| combo.is_open());
                        combo.sync(Some(value), Some(query), Some(open), window, cx);
                    });
                })
                .detach();
            combo
        })
        .read(cx)
        .clone();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(action("Choose Japan").on_click({
                    let combo = combo.clone();
                    move |_, window, cx| {
                        combo.update(cx, |combo, cx| {
                            // Keep all three owner inputs controlled. This button changes only value.
                            combo.sync(
                                Some(ComboboxSelection::Single(Some("jp".into()))),
                                Some(combo.get_query()),
                                Some(combo.is_open()),
                                window,
                                cx,
                            );
                        });
                    }
                }))
                .child(action("Open").on_click({
                    let combo = combo.clone();
                    move |_, window, cx| {
                        combo.update(cx, |combo, cx| {
                            combo.sync(
                                Some(combo.get_value().clone()),
                                Some(combo.get_query()),
                                Some(true),
                                window,
                                cx,
                            );
                        });
                    }
                })),
        )
        .child(combo)
}
