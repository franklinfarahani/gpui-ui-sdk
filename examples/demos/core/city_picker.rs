// Adapted from UI SDK's city picker example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{
    App, Context, FocusHandle, KeyDownEvent, Render, ScrollHandle, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
    text::{Typeahead, create_typeahead, is_typeahead_key},
};
use std::time::Duration;

const CITIES: &[&str] = &[
    "Nairobi",
    "Naples",
    "New Delhi",
    "New Orleans",
    "New York",
    "Newark",
    "Nice",
];
const DEFAULT_DELAY: Duration = Duration::from_millis(500);
const SLOW_DELAY: Duration = Duration::from_millis(1500);

struct CityPicker {
    search: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    slow: bool,
    current: usize,
    picked: Option<usize>,
}

impl CityPicker {
    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.search.reset();
            return;
        }

        let now = (self.elapsed)();
        if key == "enter" || (key == "space" && !self.search.active(now)) {
            window.prevent_default();
            cx.stop_propagation();
            self.picked = Some(self.current);
            log(format!("Picked {}", CITIES[self.current]));
            cx.notify();
            return;
        }

        if window.default_prevented() || !is_typeahead_key(event) {
            return;
        }
        let glyph = event.keystroke.key_char.as_deref().unwrap_or(key);
        let character = if glyph == "space" {
            ' '
        } else if let Some(character) = glyph.chars().next() {
            character
        } else {
            return;
        };
        window.prevent_default();
        cx.stop_propagation();
        if let Some(next) = self
            .search
            .search(CITIES, Some(self.current), character, now)
        {
            self.current = next;
            self.scroll.scroll_to_item(next);
            cx.notify();
        }
    }

    fn delay_control(&self, cx: &Context<Self>) -> Label {
        let picker = cx.weak_entity();
        Label::new()
            .map(styles::check_label)
            .child(
                Checkbox::new()
                    .map(styles::checkbox)
                    .checked(self.slow)
                    .on_checked_change(move |value, _, _, cx| {
                        let _ = picker.update(cx, |picker, cx| {
                            picker.slow = *value == true.into();
                            let delay = if picker.slow {
                                SLOW_DELAY
                            } else {
                                DEFAULT_DELAY
                            };
                            picker.search = create_typeahead(Some(delay));
                            cx.notify();
                        });
                    })
                    .child(
                        CheckboxIndicator::new()
                            .map(styles::checkbox_indicator)
                            .child(styles::check_icon()),
                    ),
            )
            .child("Wait 1.5 seconds between keys")
    }
}

impl Render for CityPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let rows = CITIES.iter().enumerate().map(|(index, name)| {
            let current = index == self.current;
            div()
                .id(("typeahead-item", index))
                .role(gpui::Role::ListBoxOption)
                .border_1()
                .border_color(gpui::transparent_black())
                .rounded_sm()
                .aria_label(*name)
                .aria_selected(current)
                .when(current, |row| {
                    row.aria_active_descendant()
                        .bg(colors.tint)
                        .border_color(colors.ink)
                })
                .flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1()
                .child(*name)
                .when(self.picked == Some(index), |row| {
                    row.child(
                        div()
                            .id("picked-city")
                            .role(gpui::Role::Status)
                            .aria_label(format!("Picked {name}"))
                            .child(styles::check_icon()),
                    )
                })
        });
        styles::stack().child(self.delay_control(cx)).child(
            div()
                .id("typeahead-list")
                .debug_selector(|| "city-list".into())
                .track_focus(&self.focus)
                .tab_stop(true)
                .role(gpui::Role::ListBox)
                .aria_label("City")
                .track_scroll(&self.scroll)
                .overflow_y_scroll()
                .max_h(px(180.))
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .on_key_down(cx.listener(Self::keydown))
                .children(rows),
        )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let executor = cx.background_executor().clone();
        let start = executor.now();
        CityPicker {
            search: create_typeahead(Some(DEFAULT_DELAY)),
            elapsed: Box::new(move || executor.now().duration_since(start)),
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            slow: false,
            current: 0,
            picked: None,
        }
    })
}
