// Adapted from UI SDK's nearest-city example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, IntoElement, KeyDownEvent, Render, Role, Window, div, prelude::*,
    px, relative,
};
use gpui_ui_sdk::{
    button::Button,
    focus::{SpatialRect, nearest_in_direction},
};

const DIRECTIONS: [(&str, &str, [f64; 2]); 4] = [
    ("North", "up", [0., -1.]),
    ("West", "left", [-1., 0.]),
    ("East", "right", [1., 0.]),
    ("South", "down", [0., 1.]),
];

#[derive(Clone, Copy)]
struct City {
    name: &'static str,
    x: f64,
    y: f64,
}

impl City {
    const fn new(name: &'static str, x: f64, y: f64) -> Self {
        Self { name, x, y }
    }

    fn rect(self) -> SpatialRect {
        SpatialRect {
            left: self.x,
            right: self.x,
            top: self.y,
            bottom: self.y,
        }
    }
}

const CITIES: [City; 6] = [
    City::new("Lisbon", 14., 78.),
    City::new("Paris", 36., 40.),
    City::new("London", 30., 18.),
    City::new("Berlin", 64., 22.),
    City::new("Rome", 62., 74.),
    City::new("Vienna", 78., 46.),
];

struct CityMap {
    chosen: usize,
    focus: FocusHandle,
}

impl CityMap {
    fn go(&mut self, direction: [f64; 2], cx: &mut Context<Self>) {
        let candidates = CITIES
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != self.chosen)
            .map(|(index, city)| (index, city.rect()));
        if let Some(next) = nearest_in_direction(CITIES[self.chosen].rect(), candidates, direction)
        {
            self.chosen = next;
            cx.notify();
        }
    }
}

impl Render for CityMap {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let controls =
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(DIRECTIONS.map(|(label, _, direction)| {
                    styles::button(Button::new(), false)
                        .id(label)
                        .aria_label(label)
                        .child(div().debug_selector(move || label.into()).child(label))
                        .on_click(cx.listener(move |this, _, _, cx| this.go(direction, cx)))
                }));
        let map = div()
            .id("city-map")
            .debug_selector(|| "city-map".into())
            .relative()
            .w_full()
            .max_w(px(288.))
            .h(px(176.))
            .flex_none()
            .rounded_md()
            .bg(colors.tint)
            .role(Role::Image)
            .aria_label(format!("Map, {} chosen", CITIES[self.chosen].name))
            .track_focus(&self.focus)
            .tab_stop(true)
            .focus_visible(move |s| s.border_2().border_color(colors.ink))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if let Some((_, _, direction)) = DIRECTIONS.iter().find(|(_, name, _)| *name == key)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.go(*direction, cx);
                }
            }))
            .children(CITIES.into_iter().enumerate().map(|(index, city)| {
                div()
                    .debug_selector(move || city.name.into())
                    .absolute()
                    .left(relative(city.x as f32 / 100.))
                    .top(relative(city.y as f32 / 100.))
                    .ml(px(-27.))
                    .mt(px(-10.))
                    .w(px(54.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .border_1()
                    .border_color(if index == self.chosen {
                        colors.ink
                    } else {
                        colors.line
                    })
                    .bg(colors.surface_1)
                    .text_xs()
                    .child(city.name)
            }));
        styles::stack().child(controls).child(map)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| CityMap {
        chosen: 1,
        focus: cx.focus_handle().tab_stop(true),
    })
}
