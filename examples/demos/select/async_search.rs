use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Context, SharedString, Task, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    lists::{AsyncOptionsStatus, ListFilter, ListItem},
    select::*,
};
use std::time::Duration;

const COUNTRIES: [(&str, &str); 24] = [
    ("ar", "Argentina"),
    ("au", "Australia"),
    ("at", "Austria"),
    ("be", "Belgium"),
    ("br", "Brazil"),
    ("ca", "Canada"),
    ("cl", "Chile"),
    ("cn", "China"),
    ("dk", "Denmark"),
    ("fi", "Finland"),
    ("fr", "France"),
    ("de", "Germany"),
    ("gr", "Greece"),
    ("in", "India"),
    ("ie", "Ireland"),
    ("it", "Italy"),
    ("jp", "Japan"),
    ("mx", "Mexico"),
    ("nl", "Netherlands"),
    ("no", "Norway"),
    ("pt", "Portugal"),
    ("es", "Spain"),
    ("se", "Sweden"),
    ("ch", "Switzerland"),
];
const PAGE: usize = 6;

/// Stands in for a server: answers a query one page at a time, after 400 ms.
struct Results {
    query: SharedString,
    items: Vec<ListItem>,
    status: AsyncOptionsStatus,
    has_more: bool,
    request: Task<()>,
}

impl Results {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut results = Self {
            query: SharedString::default(),
            items: Vec::new(),
            status: AsyncOptionsStatus::Loading,
            has_more: false,
            request: Task::ready(()),
        };
        results.load(0, cx);
        results
    }

    fn set_query(&mut self, query: SharedString, cx: &mut Context<Self>) {
        self.query = query;
        self.load(0, cx);
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.has_more {
            self.load(self.items.len() / PAGE, cx);
        }
    }

    // Starting a request drops the previous one, so a stale answer never arrives.
    fn load(&mut self, page: usize, cx: &mut Context<Self>) {
        self.status = AsyncOptionsStatus::Loading;
        self.request = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            this.update(cx, |this, cx| this.arrive(page, cx)).ok();
        });
        cx.notify();
    }

    fn arrive(&mut self, page: usize, cx: &mut Context<Self>) {
        let needle = self.query.trim().to_lowercase();
        let found = COUNTRIES.iter().filter(|(_, label)| label.to_lowercase().contains(&needle));
        let mut rest = found.skip(page * PAGE);
        self.items.truncate(page * PAGE);
        let next = rest.by_ref().take(PAGE);
        self.items.extend(next.map(|(value, label)| ListItem::new(*value, *label)));
        self.has_more = rest.next().is_some();
        self.status = AsyncOptionsStatus::Idle;
        cx.notify();
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let results = window.use_state(cx, |_, cx| Results::new(cx));
    let (search, more) = (results.clone(), results.clone());
    let Results {
        query,
        items,
        status,
        ..
    } = results.read(cx);
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Country"))
        .child(
            Select::new()
                .items(items.iter().cloned())
                .filter(ListFilter::Off)
                .status(*status)
                .query(query.clone())
                .on_query_change(move |next, _, _, cx| {
                    search.update(cx, |results, cx| results.set_query(next.clone(), cx))
                })
                .on_load_more(move |_, cx| more.update(cx, |results, cx| results.load_more(cx)))
                .placeholder("Select a country")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content_with_list)
                        .child(
                            SelectInput::new("Search countries")
                                .map(styles::input)
                                .placeholder("Search countries…"),
                        )
                        .child(SelectEmpty::new().map(styles::empty).with_state(
                            |empty, state| {
                                empty.child(format!("No countries match “{}”.", state.query))
                            },
                        ))
                        .child(SelectList::new().map(styles::list).children(items.iter().map(
                            |item| {
                                SelectItem::new(item.value.clone())
                                    .label(item.label.clone())
                                    .map(styles::item)
                                    .child(item.label.clone())
                                    .child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                            },
                        )))
                        .child(SelectStatus::new().map(styles::status).with_state(
                            |status, state| {
                                status.child(match state.status {
                                    AsyncOptionsStatus::Loading => "Loading…".to_owned(),
                                    AsyncOptionsStatus::Error => "Couldn't load countries.".into(),
                                    AsyncOptionsStatus::Idle => format!("{} shown", state.count),
                                })
                            },
                        )),
                ),
        )
}
