// Adapted from UI SDK's async and infinite Combobox examples (Apache-2.0).
use super::variant::row;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts},
    lists::{
        AsyncOptionsOptions, AsyncOptionsStatus, ListFilter, ListItem, OptionsPage,
        create_async_options,
    },
};
use std::{cell::Cell, rc::Rc, time::Duration};

const MOVIES: [&str; 22] = [
    "The Shawshank Redemption",
    "The Godfather",
    "The Dark Knight",
    "Pulp Fiction",
    "Schindler's List",
    "The Lord of the Rings",
    "Fight Club",
    "Forrest Gump",
    "Inception",
    "The Matrix",
    "Goodfellas",
    "Interstellar",
    "Parasite",
    "Spirited Away",
    "Whiplash",
    "The Prestige",
    "The Departed",
    "Gladiator",
    "Alien",
    "Casablanca",
    "Amélie",
    "Arrival",
];

fn movie_value(title: &str) -> String {
    title
        .to_lowercase()
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    movies(window, cx, false)
}

pub(super) fn movies(window: &mut Window, cx: &mut App, paged: bool) -> gpui::Entity<Combobox> {
    window.use_state(cx, |window, cx| {
        let executor = cx.background_executor().clone();
        let more = Rc::new(Cell::new(false));
        let has_next = more.clone();
        let initial = if paged { "" } else { "the" };
        let source = create_async_options(
            AsyncOptionsOptions {
                immediate: true,
                query: initial.to_owned(),
                debounce: Duration::from_millis(if paged { 200 } else { 300 }),
                load: Box::new(move |query, context| {
                    let timer = executor.timer(Duration::from_millis(500));
                    let has_next = has_next.clone();
                    Box::pin(async move {
                        timer.await;
                        if context.signal.aborted() {
                            return Err("Cancelled".into());
                        }
                        let needle = query.trim().to_lowercase();
                        let limit = if paged { 5 } else { MOVIES.len() };
                        let mut matches = MOVIES
                            .into_iter()
                            .filter(|name| name.to_lowercase().contains(&needle))
                            .skip(context.page * limit);
                        let items = matches
                            .by_ref()
                            .take(limit)
                            .map(|label| ListItem::new(movie_value(label), label).into())
                            .collect();
                        let has_more = matches.next().is_some();
                        has_next.set(has_more);
                        Ok(OptionsPage { items, has_more })
                    })
                }),
                ..Default::default()
            },
            cx,
        );
        let mut options = ComboboxOptions::default();
        options.label = Some("Movie".into());
        options.placeholder = Some("Search movies…".into());
        options.default_query = (!paged).then(|| initial.into());
        options.filter = ListFilter::Off;
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(movie_parts(paged, more), cx);
        combo.connect_options(source, window, cx);
        combo
    })
}

fn movie_parts(paged: bool, more: Rc<Cell<bool>>) -> ComboboxParts {
    let width = Rc::new(Cell::new(px(304.)));
    let anchor_width = width.clone();
    ComboboxParts {
        input: Rc::new(move |input| {
            let anchor_width = anchor_width.clone();
            let colors = styles::colors();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .on_children_prepainted(move |children, _, _| {
                    if let Some(field) = children.last() {
                        anchor_width.set(field.size.width);
                    }
                })
                .child("Movie")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .rounded_md()
                        .bg(colors.surface_1)
                        .border_1()
                        .border_color(colors.input_edge)
                        .child(
                            input
                                .flex_1()
                                .min_w_0()
                                .pl_3()
                                .pr_10()
                                .py_2()
                                .focus_visible(styles::search_focus),
                        ),
                )
        }),
        trigger_label: Some("Show movies".into()),
        trigger: Some(Rc::new(|_, button| {
            div()
                .absolute()
                .right_0()
                .bottom_0()
                .block_mouse_except_scroll()
                .debug_selector(|| "movie-trigger".into())
                .child(
                    button
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.))
                        .child(styles::chevron_down_icon()),
                )
        })),
        content: Rc::new(move || {
            let colors = styles::colors();
            div()
                .debug_selector(|| "movie-list".into())
                .w(width.get())
                .max_h(px(160.))
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(colors.input_edge)
                .bg(colors.surface_1)
                .text_color(colors.ink)
        }),
        item: Rc::new(|item| {
            row(&item)
                .child(item.label.clone())
                .debug_selector(move || format!("movie-{}", movie_value(&item.label)))
                .when(item.selected, |row| row.child(styles::check_icon()))
        }),
        empty_with_state: Some(Rc::new(move |state| {
            div().when(state.empty && !state.loading, |el| {
                let message = if paged {
                    "No movies found.".to_owned()
                } else {
                    format!("No movies match “{}”.", state.query)
                };
                el.p_2().text_sm().child(message)
            })
        })),
        status_before_list: !paged,
        status: Some(Rc::new(move |state| {
            let count = state.count;
            let message = if paged {
                if state.loading {
                    "Loading more…".to_owned()
                } else if more.get() {
                    format!("{count} loaded")
                } else {
                    format!("All {count}")
                }
            } else {
                match state.status {
                    AsyncOptionsStatus::Loading => "Searching…".to_owned(),
                    AsyncOptionsStatus::Error => "Couldn't load movies.".to_owned(),
                    AsyncOptionsStatus::Idle if count == 1 => "1 movie".to_owned(),
                    AsyncOptionsStatus::Idle => format!("{count} movies"),
                }
            };
            let colors = styles::colors();
            div()
                .bg(colors.surface_1)
                .text_color(colors.muted)
                .px_3()
                .py_1()
                .text_sm()
                .child(
                    div()
                        .debug_selector(|| "movie-count".into())
                        .id("movie-count")
                        .role(gpui::Role::Label)
                        .aria_label(message.clone())
                        .child(message),
                )
        })),
        ..Default::default()
    }
}
