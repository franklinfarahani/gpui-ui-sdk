// Adapted from UI SDK's spatial-tiles example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, Pixels, Render, Role, ScrollHandle, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, SpatialRect, create_roving_focus, nearest_in_direction},
    kernel::{Parts, commit},
};
use std::{collections::HashSet, rc::Rc};

struct Device {
    key: &'static str,
    name: &'static str,
    on: &'static str,
    off: &'static str,
    icon: &'static str,
    columns: u16,
    rows: u16,
}

const DEVICES: &[Device] = &[
    Device {
        key: "thermostat",
        name: "Thermostat",
        on: "Heating to 21°",
        off: "Off",
        icon: "M9 14V5a3 3 0 1 1 6 0v9a5 5 0 1 1-6 0ZM12 10v8m-1 0h2",
        columns: 2,
        rows: 2,
    },
    Device {
        key: "fan",
        name: "Bedroom Fan",
        on: "Low",
        off: "Off",
        icon: "M12 10c-7-7 7-12 5-4l-3 5m0 1c10-2 7 12 1 6l-3-4m-1 0c-3 10-14 0-6-2l5-1m4 1a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
        columns: 1,
        rows: 2,
    },
    Device {
        key: "door",
        name: "Front Door",
        on: "Locked",
        off: "Unlocked",
        icon: "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 4v3",
        columns: 1,
        rows: 1,
    },
    Device {
        key: "kitchen",
        name: "Kitchen",
        on: "On",
        off: "Off",
        icon: "M9 17c0-3-4-4-4-8a7 7 0 0 1 14 0c0 4-4 5-4 8ZM10 21h4",
        columns: 1,
        rows: 1,
    },
    Device {
        key: "living",
        name: "Living Room",
        on: "On, 80%",
        off: "Off",
        icon: "M4 14 8 3h8l4 11ZM12 14v7m-5 0h10m0-7v3",
        columns: 2,
        rows: 1,
    },
    Device {
        key: "coffee",
        name: "Coffee",
        on: "Brewing",
        off: "Off",
        icon: "M3 9h14v6a5 5 0 0 1-5 5H8a5 5 0 0 1-5-5ZM17 10h2a3 3 0 0 1 0 6h-2M6 3v2m4-2v2m4-2v2",
        columns: 1,
        rows: 1,
    },
    Device {
        key: "speaker",
        name: "Speaker",
        on: "Playing",
        off: "Paused",
        icon: "M5 3h14v18H5zM12 7h.01M16 14a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
        columns: 1,
        rows: 1,
    },
];

// Overlapping spans have no gap. Tiles above or to the left have a negative gap.
fn gap(start: Pixels, end: Pixels, from: Pixels, to: Pixels) -> f64 {
    let distance = if from >= end {
        from - end
    } else if to <= start {
        to - start
    } else {
        px(0.)
    };
    f32::from(distance).into()
}

struct SmartHome {
    group: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
    grid: ScrollHandle,
    on: HashSet<&'static str>,
    viewport: gpui::Size<Pixels>,
}

impl SmartHome {
    fn reveal(&self, key: &str) {
        if let Some(index) = DEVICES.iter().position(|device| device.key == key) {
            self.grid.scroll_to_item(index);
        }
    }
}

impl Render for SmartHome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let viewport = window.viewport_size();
        let resized = self.viewport != viewport;
        self.viewport = viewport;
        let wide = viewport.width >= px(400.);
        let mut grid = div()
            .id("home-controls")
            .role(Role::Group)
            .aria_label("Home controls")
            .grid()
            .grid_cols(if wide { 4 } else { 2 })
            .grid_rows_min_content(if wide { 3 } else { 6 })
            .w_full()
            .gap(px(8.))
            .h(px(if wide { 256. } else { 520. }))
            .max_h((viewport.height - px(24.)).max(px(0.)))
            .overflow_y_scroll()
            .track_scroll(&self.grid);
        for item in self.group.items() {
            let index = *item.props;
            let device = &DEVICES[index];
            if resized && item.el.focus().is_focused(window) {
                self.grid.scroll_to_item(index);
            }
            let on = self.on.contains(device.key);
            let hint = if on { device.on } else { device.off };
            let large = device.rows == 2 && device.columns == 2;
            grid = grid.child(
                spatial_examples::button(
                    &self.group,
                    &item,
                    cx,
                    Self::reveal,
                    move |this, _, cx| {
                        if !this.on.remove(device.key) {
                            this.on.insert(device.key);
                        }
                        cx.notify();
                    },
                )
                .aria_label(format!("{} {hint}", device.name))
                .aria_toggled(gpui::Toggled::from(on))
                .col_span(device.columns)
                .row_span(device.rows)
                .min_w_0()
                .min_h(px(if device.rows == 2 { 168. } else { 80. }))
                .rounded_lg()
                .cursor_pointer()
                .flex()
                .flex_col()
                .justify_between()
                .p_2()
                .border_1()
                .border_color(colors.line)
                .when_else(
                    on,
                    |d| d.bg(colors.ink).text_color(colors.paper),
                    |d| {
                        d.bg(colors.surface_1)
                            .text_color(colors.ink)
                            .hover(move |s| s.bg(colors.tint))
                    },
                )
                .focus_visible(move |s| s.border_2().border_color(colors.muted))
                .child(styles::Icon(device.icon, if large { 24. } else { 16. }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .text_sm()
                        .line_height(px(16.))
                        .when(large, |d| d.text_lg().line_height(px(22.)))
                        .child(device.name)
                        .child(
                            div()
                                .text_xs()
                                .when(large, |d| d.text_sm())
                                .opacity(0.8)
                                .child(hint),
                        ),
                ),
            );
        }
        grid
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let grid = ScrollHandle::new();
        let bounds = grid.clone();
        let mut options = spatial_examples::options::<usize>("tile");
        options.r#move = Some(Rc::new(move |event, ctx| {
            let key = &event.keystroke;
            if key.modifiers.control || key.modifiers.platform {
                return None;
            }
            let direction = match key.key.as_str() {
                "home" => return ctx.items.first().map(|item| item.key.clone()),
                "end" => return ctx.items.last().map(|item| item.key.clone()),
                "left" => [-1., 0.],
                "right" => [1., 0.],
                "up" => [0., -1.],
                "down" => [0., 1.],
                _ => return None,
            };
            let from = bounds.bounds_for_item(*ctx.from.props)?;
            let tiles = ctx.items.into_iter().filter_map(|item| {
                let tile = bounds.bounds_for_item(*item.props)?;
                let x = gap(from.left(), from.right(), tile.left(), tile.right());
                let y = gap(from.top(), from.bottom(), tile.top(), tile.bottom());
                Some((
                    item.key,
                    SpatialRect {
                        left: x,
                        right: x,
                        top: y,
                        bottom: y,
                    },
                ))
            });
            let here = SpatialRect {
                left: 0.,
                right: 0.,
                top: 0.,
                bottom: 0.,
            };
            nearest_in_direction(here, tiles, direction).or(Some(ctx.from.key))
        }));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let mut bindings = Vec::new();
        for (index, device) in DEVICES.iter().enumerate() {
            let part = parts.ensure("tile", &SharedString::from(device.key), cx);
            commit(&part, Rc::new(index));
            bindings.push(group.bind(part, window, cx));
        }
        group.check();
        SmartHome {
            group,
            grid,
            _bindings: bindings,
            on: HashSet::from(["thermostat", "door", "coffee"]),
            viewport: window.viewport_size(),
        }
    })
}
