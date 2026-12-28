use super::variant::search_parts_with_header;
use crate::shared::styles;
use gpui::{App, Role, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::{
        AsyncOptionsOptions, AsyncOptionsStatus, ListEntry, ListFilter, ListItem, SearchFilter,
        create_async_options,
    },
};
use std::{cell::Cell, rc::Rc, time::Duration};

const CITIES: [&str; 20] = [
    "Amsterdam",
    "Athens",
    "Barcelona",
    "Berlin",
    "Boston",
    "Brussels",
    "Buenos Aires",
    "Cairo",
    "Chicago",
    "Copenhagen",
    "Dublin",
    "Lisbon",
    "London",
    "Los Angeles",
    "Madrid",
    "Paris",
    "Prague",
    "Rome",
    "Seoul",
    "Tokyo",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let executor = cx.background_executor().clone();
        let results = create_async_options(
            AsyncOptionsOptions::<ListEntry> {
                debounce: Duration::from_millis(200),
                load: Box::new(move |query, context| {
                    let timer = executor.timer(Duration::from_millis(300));
                    Box::pin(async move {
                        timer.await;
                        if context.signal.aborted() {
                            return Err("Cancelled".into());
                        }
                        let needle = query.trim().to_lowercase();
                        let matches = CITIES
                            .into_iter()
                            .filter(|city| city.to_lowercase().starts_with(&needle))
                            .map(|city| ListItem::new(city, city).into())
                            .collect::<Vec<_>>();
                        Ok(matches.into())
                    })
                }),
                ..Default::default()
            },
            cx,
        );
        let more = results.downgrade();
        let app = window.to_async(cx);
        let options = AutocompleteOptions {
            label: Some("City".into()),
            placeholder: Some("e.g. Paris".into()),
            filter: SearchFilter::List(ListFilter::Off),
            on_load_more: Some(Rc::new(move || {
                let more = more.clone();
                app.spawn(async move |cx| {
                    _ = more.update(cx, |results, cx| results.load_more(cx));
                })
                .detach();
            })),
            ..Default::default()
        };

        let mut field = Autocomplete::new(options.clone(), cx);
        let owner = cx.weak_entity();
        let loading_empty = Rc::new(Cell::new(false));
        let loading = loading_empty.clone();
        window
            .observe(&results, cx, move |source, window, cx| {
                let state = source.read(cx).get_state();
                loading.set(state.items.is_empty() && state.status == AsyncOptionsStatus::Loading);
                let options = AutocompleteOptions {
                    items: state.items.to_vec().into(),
                    status: state.status,
                    ..options.clone()
                };
                _ = owner.update(cx, |field: &mut Autocomplete, cx| {
                    field.set_options(options, window, cx);
                });
            })
            .detach();
        // The mounted owner sees the accepted value after typing or choosing a city.
        window
            .observe(&cx.entity(), cx, move |field, _, cx| {
                let query = field.read(cx).get_value(cx);
                if query.as_ref() != results.read(cx).get_state().query {
                    results.update(cx, |results, cx| {
                        results.set_query(query.to_string(), false, cx)
                    });
                }
            })
            .detach();
        let parts = search_parts_with_header("City", 30.);
        let list = parts.content;
        field.set_parts(
            ComboboxParts {
                content: Rc::new(move || {
                    list().when(loading_empty.get(), |list| list.h_0().p_0().border_0())
                }),
                status_before_list: true,
                status: Some(Rc::new(|state| {
                    let message = if state.loading {
                        "Searching…".to_string()
                    } else {
                        match state.count {
                            0 => return div(),
                            1 => "1 city".to_string(),
                            n => format!("{n} cities"),
                        }
                    };
                    div()
                        .bg(styles::colors().surface_1)
                        .rounded_md()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .child(
                            div()
                                .id("city-results")
                                .role(Role::Label)
                                .aria_label(message.clone())
                                .text_sm()
                                .text_color(styles::colors().muted)
                                .px_3()
                                .py_1()
                                .child(message),
                        )
                })),
                empty: Some(Rc::new(|state| {
                    div().when(state.empty && !state.loading, |row| {
                        row.debug_selector(|| "no-cities".into())
                            .p_2()
                            .child(format!("No cities start with “{}”.", state.query))
                    })
                })),
                ..parts
            },
            cx,
        );
        field
    })
}
