use super::variant::{action, countries, parts};
use crate::shared::log;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::{
    Combobox, ComboboxOptions, ComboboxSelection, create_combobox_controller,
};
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
            let controller = create_combobox_controller();
            let owner = Rc::new(RefCell::new(None::<gpui::WeakEntity<Combobox>>));
            let async_window = window.to_async(cx);
            let mut options = ComboboxOptions::default()
                .items(countries())
                .on_value_change({
                    let pending = pending.clone();
                    move |value, details| {
                        log(format!(
                            "Selection {:?} ({})",
                            value,
                            details.reason.as_str()
                        ));
                        pending.borrow_mut().value = Some(value.clone());
                    }
                })
                .on_query_change({
                    let pending = pending.clone();
                    move |query, details| {
                        log(format!("Query {query:?} ({})", details.reason.as_str()));
                        pending.borrow_mut().query = Some(query.clone());
                    }
                })
                .on_open_change({
                    let pending = pending.clone();
                    let owner = owner.clone();
                    move |open, details| {
                        log(format!("Open {open} ({})", details.reason.as_str()));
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
            options.controller = Some(controller.clone());
            options.label = Some("Country".into());
            options.value = Some(ComboboxSelection::Single(None));
            options.query = Some("".into());
            options.open = Some(false);
            let combo = cx.new(|cx| {
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(parts("Country", controller), cx);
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
        .child(combo.clone())
        .child(action("Choose Germany").on_click({
            let combo = combo.clone();
            move |_, window, cx| {
                combo.update(cx, |combo, cx| {
                    combo.sync(
                        Some(ComboboxSelection::Single(Some("de".into()))),
                        Some("Germany".into()),
                        Some(false),
                        window,
                        cx,
                    );
                })
            }
        }))
        .child(action("Reset").on_click(move |_, window, cx| {
            combo.update(cx, |combo, cx| {
                combo.sync(
                    Some(ComboboxSelection::Single(None)),
                    Some("".into()),
                    Some(false),
                    window,
                    cx,
                );
            })
        }))
}
