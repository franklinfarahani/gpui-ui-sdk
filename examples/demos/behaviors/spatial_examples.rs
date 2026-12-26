use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::focus::{SpatialRect, nearest_in_direction};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Focus,
    Shelves,
    City,
    Seats,
    Tiles,
}

struct Item {
    caption: String,
    rect: SpatialRect,
    focus: FocusHandle,
    selected: bool,
}

struct Spatial {
    example: Example,
    active: usize,
    items: Vec<Item>,
    surface: FocusHandle,
}

fn fixture(example: Example) -> Vec<(String, SpatialRect)> {
    let mut items = Vec::new();
    let mut add = |label: &str, x: f64, y: f64, w: f64, h: f64| {
        items.push((
            label.to_owned(),
            SpatialRect {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
        ));
    };
    match example {
        Example::Focus => {
            for (label, x, y) in [
                ("Call Hollis", 8., 12.),
                ("Ship docs", 62., 6.),
                ("Lunch", 36., 44.),
                ("Review", 4., 70.),
                ("Gym", 70., 64.),
            ] {
                add(label, x * 3.8, y * 3., 87., 31.);
            }
        }
        Example::City => {
            for (label, x, y) in [
                ("London", 24., 12.),
                ("Paris", 36., 40.),
                ("Madrid", 20., 76.),
                ("Berlin", 64., 22.),
                ("Rome", 62., 74.),
                ("Vienna", 78., 46.),
            ] {
                add(label, x * 4., y * 3., 65., 28.);
            }
        }
        Example::Shelves => {
            for (row, names) in [
                &[
                    "The Paper Kite",
                    "Salt and Cedar",
                    "Quiet Orbit",
                    "Lemon Street",
                    "Low Tide Club",
                    "Nine Lanterns",
                ][..],
                &[
                    "Moth Season",
                    "Tin Robot Summer",
                    "The Slow Train North",
                    "Glass Garden",
                    "Pocket Atlas",
                    "Small Hours",
                    "Copper Moon",
                    "Bright Static",
                    "Winter Bees",
                    "Third Floor Left",
                ][..],
                &[
                    "Kettle",
                    "Two Umbrellas",
                    "Night Bus Home",
                    "Sandbox",
                    "The Last Postcard",
                    "Fold",
                    "Paper Boats",
                    "Echo Room",
                ][..],
            ]
            .into_iter()
            .enumerate()
            {
                for (col, name) in names.iter().enumerate() {
                    add(name, 48. * col as f64, 26. + 94. * row as f64, 44., 66.);
                }
            }
        }
        Example::Seats => {
            for (row, count) in [4, 6, 8, 10, 12].into_iter().enumerate() {
                for index in 0..count {
                    let x = (index as f64 - (count - 1) as f64 / 2.) * 34.;
                    let label = format!("{}{}", (b'A' + row as u8) as char, index + 1);
                    add(
                        &label,
                        210. + x,
                        36. + row as f64 * 41. + x * x / 620.,
                        29.,
                        24.,
                    );
                }
            }
        }
        Example::Tiles => {
            for (name, x, y, width) in [
                ("Thermostat", 0., 0., 205.),
                ("Bedroom Fan", 213., 0., 105.),
                ("Front Door", 326., 0., 105.),
                ("Kitchen", 0., 87., 105.),
                ("Living Room", 113., 87., 205.),
                ("Coffee", 326., 87., 105.),
                ("Speaker", 0., 174., 205.),
            ] {
                add(name, x, y, width, 79.);
            }
        }
    }
    items
}

impl Render for Spatial {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let city = self.example == Example::City;
        let shelves = self.example == Example::Shelves;
        let mut surface = div()
            .id("spatial-surface")
            .role(gpui::Role::Group)
            .aria_label(match self.example {
                Example::Focus => "Notes",
                Example::Shelves => "Shelves",
                Example::City => "City map",
                Example::Seats => "Seat map",
                Example::Tiles => "Home Dashboard",
            })
            .relative()
            .w(px(488.))
            .h(px(306.))
            .when(city, |element| {
                element.track_focus(&self.surface).tab_stop(true)
            })
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.modifiers.alt || key.modifiers.control || key.modifiers.platform {
                    return;
                }
                let direction = match key.key.as_str() {
                    "left" => Some([-1., 0.]),
                    "right" => Some([1., 0.]),
                    "up" => Some([0., -1.]),
                    "down" => Some([0., 1.]),
                    _ => None,
                };
                let next = match key.key.as_str() {
                    "home" => Some(0),
                    "end" => Some(this.items.len() - 1),
                    "enter" | "space"
                        if matches!(
                            this.example,
                            Example::Seats | Example::Tiles | Example::Shelves
                        ) =>
                    {
                        let item = &mut this.items[this.active];
                        item.selected = !item.selected;
                        Some(this.active)
                    }
                    _ => direction.and_then(|direction| {
                        nearest_in_direction(
                            this.items[this.active].rect,
                            this.items
                                .iter()
                                .enumerate()
                                .filter(|(index, _)| *index != this.active)
                                .map(|(index, item)| (index, item.rect)),
                            direction,
                        )
                    }),
                };
                if let Some(next) = next {
                    this.active = next;
                    if this.example != Example::City {
                        this.items[next].focus.focus(window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        if shelves {
            for (row, label) in ["Continue Watching", "New This Week", "Short Films"]
                .into_iter()
                .enumerate()
            {
                surface = surface.child(
                    div()
                        .absolute()
                        .top(px((row * 94) as f32))
                        .text_xs()
                        .child(label),
                );
            }
        }
        for (index, item) in self.items.iter().enumerate() {
            let active = index == self.active;
            let part = div()
                .id(("spatial-item", index))
                .role(gpui::Role::Button)
                .aria_label(item.caption.clone())
                .aria_selected(item.selected || (city && active))
                .when(!city, |element| {
                    element
                        .track_focus(&item.focus.clone().tab_stop(active))
                        .tab_stop(active)
                })
                .absolute()
                .left(px(item.rect.left as f32))
                .top(px(item.rect.top as f32))
                .w(px((item.rect.right - item.rect.left) as f32))
                .h(px((item.rect.bottom - item.rect.top) as f32))
                .text_xs()
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .when(active || item.selected, |element| {
                    element.bg(colors.surface_2)
                })
                .flex()
                .items_center()
                .justify_center()
                .child(item.caption.clone())
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.active = index;
                        if this.example == Example::City {
                            this.surface.focus(window, cx);
                        } else {
                            this.items[index].focus.focus(window, cx);
                        }
                        if matches!(
                            this.example,
                            Example::Seats | Example::Tiles | Example::Shelves
                        ) {
                            this.items[index].selected = !this.items[index].selected;
                        }
                        cx.notify();
                    }),
                );
            surface = surface.child(part);
        }
        surface
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| Spatial {
        example,
        active: usize::from(example == Example::City),
        items: fixture(example)
            .into_iter()
            .map(|(caption, rect)| Item {
                caption,
                rect,
                focus: cx.focus_handle(),
                selected: false,
            })
            .collect(),
        surface: cx.focus_handle().tab_stop(true),
    })
}
