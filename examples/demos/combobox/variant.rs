use crate::shared::styles;
use gpui::{
    App, Bounds, Div, Pixels, RenderOnce, SharedString, Styled as _, WeakEntity, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    combobox::{Combobox, ComboboxItemState, ComboboxOptions, ComboboxParts, ComboboxValue},
    lists::{ListData, ListEntry, ListItem},
};
use std::{cell::Cell, rc::Rc};

const FRAMEWORKS: [(&str, &str); 7] = [
    ("next", "Next.js"),
    ("sveltekit", "SvelteKit"),
    ("nuxt", "Nuxt"),
    ("remix", "Remix"),
    ("astro", "Astro"),
    ("solidstart", "SolidStart"),
    ("qwik", "Qwik City"),
];

pub(super) fn framework_label(value: &gpui_ui_sdk::lists::Value) -> SharedString {
    let key = value.get::<SharedString>().expect("framework identifier");
    FRAMEWORKS
        .iter()
        .find(|(id, _)| key == id)
        .map_or_else(|| key.clone(), |(_, label)| (*label).into())
}

pub(super) fn frameworks() -> ListData {
    FRAMEWORKS
        .into_iter()
        .map(|(value, label)| ListItem::new(value, label).into())
        .collect()
}

pub(super) fn framework_options() -> ComboboxOptions {
    let mut options = ComboboxOptions::default().items(frameworks());
    options.label = Some("Framework".into());
    options.placeholder = Some("Select a framework".into());
    options
}

pub(super) fn framework_parts() -> ComboboxParts {
    framework_parts_with_actions(1)
}

pub(super) fn framework_parts_with_actions(actions: usize) -> ComboboxParts {
    ComboboxParts {
        empty: Some(Rc::new(|_| div().p_2().child("No frameworks found."))),
        ..search_parts_with_actions("Framework", Some("Show frameworks"), actions)
    }
}

// Resolve the label after the root has finished building its trigger.
#[derive(IntoElement)]
pub(super) struct TriggerValue(pub(super) WeakEntity<Combobox>, pub(super) &'static str);

impl RenderOnce for TriggerValue {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(combo) = self.0.upgrade() else {
            return div().child(self.1);
        };
        ComboboxValue::bind(combo.read(cx), &Default::default(), |state| {
            div().child(state.label.unwrap_or_else(|| self.1.into()))
        })
    }
}

pub(super) fn timezones(separators: bool) -> ListData {
    let mut zones = vec![
        ListEntry::Group {
            label: "Americas".into(),
            items: vec![
                ListItem::new("America/New_York", "New York"),
                ListItem::new("America/Chicago", "Chicago"),
                ListItem::new("America/Denver", "Denver"),
                ListItem::new("America/Los_Angeles", "Los Angeles"),
                ListItem::new("America/Sao_Paulo", "São Paulo"),
            ],
        },
        ListEntry::Group {
            label: "Europe".into(),
            items: vec![
                ListItem::new("Europe/London", "London"),
                ListItem::new("Europe/Paris", "Paris"),
                ListItem::new("Europe/Berlin", "Berlin"),
                ListItem::new("Europe/Madrid", "Madrid"),
            ],
        },
        ListEntry::Group {
            label: "Asia & Pacific".into(),
            items: vec![
                ListItem::new("Asia/Tokyo", "Tokyo"),
                ListItem::new("Asia/Singapore", "Singapore"),
                ListItem::new("Asia/Kolkata", "Kolkata"),
                ListItem::new("Australia/Sydney", "Sydney"),
            ],
        },
    ];
    if separators {
        zones.insert(2, ListEntry::Separator);
        zones.insert(1, ListEntry::Separator);
    }
    zones.into()
}

const COUNTRIES: &[(&str, &str, &[&str])] = &[
    ("ar", "Argentina", &["república argentina"]),
    ("au", "Australia", &["oz"]),
    ("at", "Austria", &["österreich"]),
    ("be", "Belgium", &["belgië", "belgique"]),
    ("br", "Brazil", &["brasil"]),
    ("ca", "Canada", &[]),
    ("cl", "Chile", &[]),
    ("dk", "Denmark", &["danmark"]),
    ("fi", "Finland", &["suomi"]),
    ("fr", "France", &[]),
    ("de", "Germany", &["deutschland"]),
    ("gr", "Greece", &["hellas", "ελλάδα"]),
    ("jp", "Japan", &["nippon", "日本"]),
    ("nl", "Netherlands", &["holland", "nederland"]),
    ("es", "Spain", &["españa"]),
    ("se", "Sweden", &["sverige"]),
    ("ch", "Switzerland", &["schweiz", "suisse", "svizzera"]),
];

fn country_list(with_keywords: impl Fn(&str) -> bool) -> ListData {
    COUNTRIES
        .iter()
        .map(|&(id, label, aliases)| {
            let mut item = ListItem::new(id, label);
            if with_keywords(id) {
                item.keywords = aliases.iter().copied().map(Into::into).collect();
            }
            item.into()
        })
        .collect()
}

pub(super) fn countries() -> ListData {
    country_list(|_| false)
}

pub(super) fn keyword_countries() -> ListData {
    country_list(|_| true)
}

pub(super) fn filter_countries() -> ListData {
    country_list(|id| id != "au")
}

// The popover follows the field even when the demo frame is narrower than 20rem.
#[derive(Clone, Default)]
pub(super) struct SearchPopup(Rc<Cell<Option<(Pixels, Pixels)>>>);

impl SearchPopup {
    pub(super) fn measure(&self, field: &Bounds<Pixels>, window: &Window) {
        self.measure_with_clearance(field, window, px(12.));
    }

    pub(super) fn measure_with_clearance(
        &self,
        field: &Bounds<Pixels>,
        window: &Window,
        clearance: Pixels,
    ) {
        let below = window.viewport_size().height - field.bottom();
        let available = below.max(field.top()) - clearance;
        self.0
            .set(Some((field.size.width, available.clamp(px(40.), px(288.)))));
    }

    pub(super) fn content(&self) -> Div {
        let (width, height) = self.0.get().unwrap_or((px(320.), px(180.)));
        div()
            .w(width)
            .max_h(height)
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(styles::colors().input_edge)
            .bg(styles::colors().paper)
    }
}

pub(super) fn country_parts() -> ComboboxParts {
    ComboboxParts {
        empty: Some(Rc::new(|_| div().p_2().child("No countries found."))),
        ..search_parts("Country", Some("Show countries"))
    }
}

pub(super) fn search_parts(label: &'static str, trigger: Option<&'static str>) -> ComboboxParts {
    search_parts_with_actions(label, trigger, usize::from(trigger.is_some()))
}

fn search_parts_with_actions(
    label: &'static str,
    trigger: Option<&'static str>,
    actions: usize,
) -> ComboboxParts {
    let popup = SearchPopup::default();
    let anchor = popup.clone();
    let mut parts = ComboboxParts {
        input: Rc::new(move |input| {
            let anchor = anchor.clone();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .on_children_prepainted(move |children, window, _| {
                    if let Some(field) = children.last() {
                        anchor.measure(field, window);
                    }
                })
                .when(!label.is_empty(), |column| column.child(label))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .rounded_md()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .bg(styles::colors().surface_1)
                        .child(
                            input
                                .flex_1()
                                .min_w_0()
                                .pl_3()
                                .pr(px(12. + actions as f32 * 36.))
                                .py_2()
                                .focus_visible(styles::search_focus),
                        ),
                )
        }),
        content: Rc::new(move || popup.content()),
        item: Rc::new(|item| {
            row(&item)
                .child(item.label)
                .when(item.selected, |row| row.child(styles::check_icon()))
        }),
        ..Default::default()
    };
    if let Some(trigger) = trigger {
        parts.trigger_label = Some(trigger.into());
        parts.trigger = Some(Rc::new(|_, button| {
            trigger_icon(button, styles::chevron_down_icon())
        }));
    }
    parts
}

pub(super) fn trigger_icon(button: Button, icon: styles::Icon) -> Div {
    div()
        .absolute()
        .right_0()
        .bottom_0()
        .block_mouse_except_scroll()
        .debug_selector(|| "search-trigger".into())
        .child(
            button
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.))
                .child(icon),
        )
}

pub(super) fn row(state: &ComboboxItemState) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .justify_between()
        .rounded_md()
        .px_3()
        .py_2()
        .map(|row| styles::search_option(row, state.highlighted))
}

pub(super) fn action(label: impl Into<SharedString>) -> Button {
    Button::new().px_2().py_1().child(label.into())
}
