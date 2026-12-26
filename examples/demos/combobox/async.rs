use super::variant::parts;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, create_combobox_controller},
    lists::{
        AsyncOptionsOptions, AsyncOptionsStatus, ListFilter, ListItem, OptionsPage,
        create_async_options,
    },
};
use std::{rc::Rc, time::Duration};

const MOVIES: [&str; 18] = [
    "The Apartment",
    "The Grand Budapest Hotel",
    "The Iron Giant",
    "The Princess Bride",
    "The Red Shoes",
    "The Third Man",
    "Arrival",
    "Before Sunrise",
    "Cinema Paradiso",
    "Coco",
    "Fantastic Mr. Fox",
    "In the Mood for Love",
    "Inside Out",
    "Kiki's Delivery Service",
    "Moonlight",
    "Paddington",
    "Spirited Away",
    "Wings of Desire",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    movies(window, cx, false)
}

pub(super) fn movies(window: &mut Window, cx: &mut App, paged: bool) -> gpui::Entity<Combobox> {
    window.use_state(cx, |window, cx| {
        let executor = cx.background_executor().clone();
        let source = create_async_options(
            AsyncOptionsOptions {
                immediate: true,
                load: Box::new(move |query, context| {
                    let timer = executor.timer(Duration::from_millis(320));
                    Box::pin(async move {
                        timer.await;
                        let query = query.to_lowercase();
                        let limit = if paged { 6 } else { MOVIES.len() };
                        let matches = MOVIES
                            .into_iter()
                            .filter(|name| name.to_lowercase().contains(&query))
                            .collect::<Vec<_>>();
                        let start = context.page * limit;
                        let items = matches
                            .iter()
                            .skip(start)
                            .take(limit)
                            .map(|&label| ListItem::new(label, label).into())
                            .collect();
                        Ok(OptionsPage {
                            items,
                            has_more: start + limit < matches.len(),
                        })
                    })
                }),
                ..Default::default()
            },
            cx,
        );
        let controller = create_combobox_controller();
        let mut options = ComboboxOptions::default();
        options.label = Some("Movie".into());
        options.placeholder = Some("Search for a movie".into());
        options.controller = Some(controller.clone());
        options.filter = ListFilter::Off;
        let mut parts = parts("Movie", controller);
        parts.status = Some(Rc::new(|state| {
            let message = match state.status {
                AsyncOptionsStatus::Loading => "Searching…".to_owned(),
                AsyncOptionsStatus::Error => "Search failed.".to_owned(),
                AsyncOptionsStatus::Idle => format!("{} results", state.count),
            };
            div().px_3().py_1().text_sm().child(message)
        }));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo.connect_options(source, window, cx);
        combo
    })
}
