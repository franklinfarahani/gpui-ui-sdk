// Adapted from UI SDK's typeahead-countries example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Render, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    focus::{RovingFocus, RovingFocusKey, RovingFocusOptions, create_roving_focus},
    input::Input,
    kernel::{Parts, commit},
    text::{Typeahead, create_typeahead, is_typeahead_key},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const COUNTRIES: &[(&str, &str, u32)] = &[
    ("Argentina", "9 to 12 days", 24),
    ("Australia", "8 to 11 days", 22),
    ("Austria", "4 to 6 days", 12),
    ("Belgium", "4 to 6 days", 12),
    ("Brazil", "9 to 12 days", 24),
    ("Canada", "5 to 7 days", 14),
    ("Chile", "9 to 12 days", 24),
    ("Denmark", "4 to 6 days", 12),
    ("Egypt", "7 to 10 days", 18),
    ("Finland", "5 to 7 days", 14),
    ("France", "3 to 5 days", 10),
    ("Germany", "3 to 5 days", 10),
    ("Greece", "5 to 7 days", 14),
    ("India", "7 to 10 days", 18),
    ("Ireland", "4 to 6 days", 12),
    ("Italy", "4 to 6 days", 12),
    ("Japan", "6 to 8 days", 16),
    ("Kenya", "8 to 11 days", 22),
    ("Mexico", "6 to 8 days", 16),
    ("Netherlands", "3 to 5 days", 10),
    ("New Zealand", "9 to 12 days", 24),
    ("Norway", "5 to 7 days", 14),
    ("Portugal", "4 to 6 days", 12),
    ("South Africa", "8 to 11 days", 22),
    ("South Korea", "6 to 8 days", 16),
    ("Spain", "4 to 6 days", 12),
    ("Sweden", "5 to 7 days", 14),
    ("Switzerland", "4 to 6 days", 12),
];

struct ShipTo {
    country: Rc<Cell<usize>>,
    roving: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
    search: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
    scroll: ScrollHandle,
}

impl ShipTo {
    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.country.set(index);
        self.roving
            .focus(Some(COUNTRIES[index].0.into()), window, cx);
        self.scroll.scroll_to_item(index);
        cx.notify();
    }
}

impl Render for ShipTo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        self.roving.check();
        let rows = self.roving.items().into_iter().map(|item| {
            let index = *item.props;
            let name = COUNTRIES[index].0;
            let selected = self.country.get() == index;
            let stop = self.roving.tab_index(&item) == 0;
            let focus = item.el.focus().clone();
            div()
                .id(name)
                .debug_selector(move || name.into())
                .track_focus(&focus.clone().tab_stop(stop))
                .tab_stop(stop)
                .role(gpui::Role::ListBoxOption)
                .border_1()
                .border_color(gpui::transparent_black())
                .rounded_sm()
                .aria_label(name)
                .aria_selected(selected)
                .flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1()
                .when(selected, |row| row.bg(colors.tint).border_color(colors.ink))
                .child(name)
                .when(selected, |row| row.child(styles::check_icon()))
                .on_click(cx.listener(move |this, _, window, cx| this.choose(index, window, cx)))
                .on_key_down(
                    cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        if let Some(moved) = this.roving.keydown(event, &focus, false, window, cx) {
                            let next = COUNTRIES.iter().position(|row| moved.key == row.0).unwrap();
                            this.country.set(next);
                            this.scroll.scroll_to_item(next);
                            cx.notify();
                        } else if is_typeahead_key(event) {
                            window.prevent_default();
                            let key = &event.keystroke;
                            let glyph = key.key_char.as_deref().unwrap_or(&key.key);
                            let ch = if glyph == "space" {
                                ' '
                            } else {
                                glyph.chars().next().unwrap()
                            };
                            let labels = COUNTRIES.iter().map(|row| row.0).collect::<Vec<_>>();
                            if let Some(next) =
                                this.search
                                    .search(&labels, Some(index), ch, (this.elapsed)())
                            {
                                this.choose(next, window, cx);
                            }
                        }
                    }),
                )
        });
        let (_, days, cost) = COUNTRIES[self.country.get()];
        let shipping = format!("${cost}.00");
        styles::stack()
            .child(
                Field::new()
                    .child(FieldLabel::new().child("Full name"))
                    .child(
                        Input::new()
                            .default_value("Sam Rivera")
                            .border_1()
                            .border_color(colors.line)
                            .p_1(),
                    ),
            )
            .child("Country")
            .child(
                div()
                    .id("countries")
                    .role(gpui::Role::ListBox)
                    .aria_label("Country")
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .max_h(px(145.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .children(rows),
            )
            .child(
                div()
                    .id("delivery-estimate")
                    .role(gpui::Role::Status)
                    .aria_label(format!("Delivery {days}, Shipping {shipping}"))
                    .flex()
                    .justify_between()
                    .child(div().child("Delivery").child(div().child(days)))
                    .child(div().child("Shipping").child(div().child(shipping))),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let country = Rc::new(Cell::new(
            COUNTRIES
                .iter()
                .position(|row| row.0 == "Australia")
                .unwrap(),
        ));
        let selected = country.clone();
        let stop = Rc::new(RefCell::new(None::<SharedString>));
        let current = stop.clone();
        let mut options = RovingFocusOptions::<usize>::new(
            "country",
            RovingFocusKey {
                get: Rc::new(move || current.borrow().clone()),
                set: Rc::new(move |key| {
                    stop.replace(key);
                }),
            },
        );
        options.remember = false;
        options.preferred = Some(Rc::new(move |item| *item.props == selected.get()));
        options.claims = options.preferred.clone();
        let roving = create_roving_focus(options);
        let parts = Parts::default();
        let bindings = COUNTRIES
            .iter()
            .enumerate()
            .map(|(index, &(name, _, _))| {
                let part = parts.ensure("country", &name.into(), cx);
                commit(&part, Rc::new(index));
                roving.bind(part, window, cx)
            })
            .collect();
        let executor = cx.background_executor().clone();
        let start = executor.now();
        ShipTo {
            country,
            roving,
            _bindings: bindings,
            search: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
            scroll: ScrollHandle::new(),
        }
    })
}
