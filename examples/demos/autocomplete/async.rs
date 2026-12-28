use crate::shared::styles;
use gpui::{App, SharedString, Task, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{
        Autocomplete, AutocompleteList, AutocompleteOptions, AutocompleteValueChangeReason,
    },
    combobox::ComboboxParts,
    lists::{ListFilter, ListItem, SearchFilter},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const CITIES: [&str; 12] = [
    "Barcelona",
    "Belgrade",
    "Berlin",
    "Bordeaux",
    "Brisbane",
    "Brussels",
    "Budapest",
    "Buenos Aires",
    "Kyoto",
    "Montréal",
    "Osaka",
    "Vancouver",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let root = Rc::new(RefCell::new(None::<WeakEntity<Autocomplete>>));
        let entity = root.clone();
        let task = Rc::new(RefCell::new(None::<Task<()>>));
        let status = Rc::new(RefCell::new(SharedString::from("Type to search.")));
        let message = status.clone();
        let asynchronous = window.to_async(cx);
        let executor = cx.background_executor().clone();
        let options = AutocompleteOptions {
            label: Some("City".into()),
            filter: SearchFilter::List(ListFilter::Off),
            ..Default::default()
        }
        .on_value_change(move |query, details| {
            if details.reason != AutocompleteValueChangeReason::InputChange {
                return;
            }
            let Some(entity) = entity.borrow().clone() else {
                return;
            };
            let query = query.to_lowercase();
            message.replace("Searching…".into());
            let status = message.clone();
            let timer = executor.timer(Duration::from_millis(360));
            task.replace(Some(asynchronous.spawn(async move |cx| {
                timer.await;
                _ = cx.update(|window, cx| {
                    if let Some(entity) = entity.upgrade() {
                        let matches = CITIES
                            .into_iter()
                            .filter(|city| city.to_lowercase().contains(&query))
                            .map(|city| ListItem::new(city, city).into())
                            .collect::<Vec<_>>();
                        status.replace(format!("{} cities", matches.len()).into());
                        entity.update(cx, |root, cx| {
                            AutocompleteList(matches.into()).apply(root, window, cx)
                        });
                    }
                });
            })));
        });
        root.replace(Some(cx.weak_entity()));
        let mut field = Autocomplete::new(options, cx);
        field.set_parts(
            ComboboxParts {
                item: Rc::new(|item| {
                    styles::search_option(div().rounded_md().px_3().py_2(), item.highlighted)
                        .child(item.label)
                }),
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div().flex().flex_col().gap_2().child("City").child(
                        input
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .rounded_md()
                            .px_3()
                            .py_2(),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .p_2()
                        .max_h(px(220.))
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .bg(styles::colors().paper)
                        .rounded_md()
                }),
                status: Some(Rc::new(move |_| {
                    div().text_sm().p_2().child(status.borrow().clone())
                })),
                ..Default::default()
            },
            cx,
        );
        field
    })
}
