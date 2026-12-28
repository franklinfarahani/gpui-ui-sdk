use super::variant::{SearchPopup, TriggerValue, countries, row};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::combobox::{
    Combobox, ComboboxInputPlacement, ComboboxOptions, ComboboxParts, ComboboxSelection,
};
use std::{cell::RefCell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window
        .use_state(cx, |window, cx| {
            let popup = SearchPopup::default();
            let anchor = popup.clone();
            let pending = Rc::new(RefCell::new(None));
            let combo = cx.new(|cx| {
                let mut options = ComboboxOptions::default()
                    .items(countries())
                    .on_query_change({
                        let pending = pending.clone();
                        move |query, _| {
                            pending.replace(Some(query.clone()));
                        }
                    })
                    .on_open_change({
                        let pending = pending.clone();
                        move |open, _| {
                            if *open {
                                pending.replace(Some("".into()));
                            }
                        }
                    });
                options.label = Some("Search countries".into());
                options.placeholder = Some("Search…".into());
                options.default_value = Some(ComboboxSelection::Single(Some("jp".into())));
                options.query = Some("".into());

                let owner = cx.weak_entity();
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(
                    ComboboxParts {
                        input_placement: ComboboxInputPlacement::Popup,
                        trigger_label: Some("Country".into()),
                        trigger: Some(Rc::new(move |_, button| {
                            let anchor = anchor.clone();
                            div()
                                .w(px(320.))
                                .max_w_full()
                                .on_children_prepainted(move |children, window, _| {
                                    if let Some(field) = children.first() {
                                        // Reserve the editor row above the scrolling results.
                                        anchor.measure_with_clearance(field, window, px(48.));
                                    }
                                })
                                .child(
                                    styles::button(button, false)
                                        .w_full()
                                        .justify_between()
                                        .child(TriggerValue(owner.clone(), "Select a country"))
                                        .child(styles::chevron_down_icon()),
                                )
                        })),
                        input: Rc::new(|input| {
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .py_1()
                                .text_color(styles::colors().muted)
                                .child(styles::Icon(
                                    "M21 21l-4.4-4.4M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0",
                                    16.,
                                ))
                                .child(
                                    input
                                        .flex_1()
                                        .min_w_0()
                                        .py_1()
                                        .text_color(styles::colors().ink)
                                        .focus_visible(styles::search_focus),
                                )
                        }),
                        content: Rc::new(move || popup.content()),
                        empty: Some(Rc::new(|_| div().px_2().child("No countries found."))),
                        item: Rc::new(|item| {
                            row(&item)
                                .child(item.label)
                                .when(item.selected, |item| item.child(styles::check_icon()))
                        }),
                        ..Default::default()
                    },
                    cx,
                );
                combo
            });
            window
                .observe(&combo, cx, move |combo, window, cx| {
                    if let Some(query) = pending.take() {
                        combo.update(cx, |combo, cx| {
                            combo.sync(None, Some(query), None, window, cx)
                        });
                    }
                })
                .detach();
            combo
        })
        .read(cx)
        .clone()
}
