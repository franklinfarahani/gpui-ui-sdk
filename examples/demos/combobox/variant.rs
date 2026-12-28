use crate::shared::styles;
use gpui::{Bounds, Div, Pixels, SharedString, Styled as _, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    combobox::{ComboboxController, ComboboxItemState, ComboboxParts},
    lists::{ListData, ListItem},
};
use std::{cell::Cell, rc::Rc};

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
        let below = window.viewport_size().height - field.bottom();
        let available = below.max(field.top()) - px(12.);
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
                .child(label)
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
                                .map(|input| {
                                    if trigger.is_some() {
                                        input.pr_10()
                                    } else {
                                        input.pr_3()
                                    }
                                })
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
                        .child(styles::chevron_down_icon()),
                )
        }));
    }
    parts
}

pub(super) fn parts(label: &'static str, controller: ComboboxController) -> ComboboxParts {
    ComboboxParts {
        input: std::rc::Rc::new(move |input| {
            let input = input.focus_visible(styles::search_focus);
            let controller = controller.clone();
            div().flex().flex_col().gap_2().child(label).child(
                div()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(styles::colors().input_edge)
                    .child(input.flex_1().px_3().py_2())
                    .child(action("Show options").on_click(move |_, window, cx| {
                        controller.focus(window, cx);
                        controller.toggle(Default::default(), window, cx);
                    })),
            )
        }),
        content: std::rc::Rc::new(move || {
            div()
                .max_h(px(220.))
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(styles::colors().input_edge)
                .bg(styles::colors().paper)
        }),
        item: std::rc::Rc::new(|item| row(&item).child(item.label)),
        empty: Some(std::rc::Rc::new(|_| div().p_2().child("No matches."))),
        ..Default::default()
    }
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
