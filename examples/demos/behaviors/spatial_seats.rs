// Adapted from UI SDK's spatial-seats example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, Render, Role, SharedString, Subscription, Window, div, prelude::*, px, relative,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, SpatialRect, create_roving_focus, spatial_move},
    kernel::{Parts, commit},
};
use std::rc::Rc;

// Row label, radius, seat count and ticket price.
const ROWS: &[(char, f32, usize, u32)] = &[
    ('A', 3.6, 4, 18),
    ('B', 4.6, 6, 18),
    ('C', 5.6, 8, 18),
    ('D', 6.8, 10, 12),
    ('E', 7.8, 12, 12),
];
const TAKEN: &[&str] = &[
    "A2", "B3", "B4", "C6", "C7", "D1", "D2", "D8", "E5", "E6", "E7",
];

struct Seat {
    row: usize,
    number: usize,
    angle: f64,
    taken: bool,
}

struct Auditorium {
    group: RovingFocus<Seat>,
    _bindings: Vec<Subscription>,
    chosen: Vec<SharedString>,
}

impl Auditorium {
    fn toggle(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        if TAKEN.contains(&key.as_str()) {
            return;
        }
        if let Some(index) = self.chosen.iter().position(|seat| seat == key) {
            self.chosen.remove(index);
        } else {
            self.chosen.push(key.clone());
        }
        cx.notify();
    }
}

impl Render for Auditorium {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let width = (f32::from(window.viewport_size().width).min(448.) - 24.).max(0.);
        let unit = (width / 11.6).min(34.);
        let mut hall = div()
            .relative()
            .w_full()
            .h(px(unit * 6.9))
            .flex_none()
            .child(
                div()
                    .absolute()
                    .left(relative(0.5))
                    .ml(px(-unit * 2.))
                    .w(px(unit * 4.))
                    .h(px(unit * 0.9))
                    .bg(colors.tint)
                    .text_color(colors.muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .child("Stage"),
            );
        for &(label, radius, _, _) in ROWS {
            hall = hall.child(
                div()
                    .absolute()
                    .left(relative(0.5))
                    .ml(px(-unit * 0.4))
                    .top(px((radius - 1.8) * unit))
                    .size(px(unit * 0.8))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(colors.muted)
                    .child(label.to_string()),
            );
        }
        let mut total = 0;
        for item in self.group.items() {
            let seat = &item.props;
            let (row, radius, _, price) = ROWS[seat.row];
            let x = radius * seat.angle.sin() as f32;
            let y = radius * seat.angle.cos() as f32;
            let label = format!(
                "Row {row}, seat {}{}",
                seat.number,
                if seat.taken { ", taken" } else { "" }
            );
            let chosen = self.chosen.contains(&item.key);
            if chosen {
                total += price;
            }
            let key = item.key.clone();
            hall = hall.child(
                spatial_examples::button(
                    &self.group,
                    &item,
                    cx,
                    |_, _| {},
                    move |this, _, cx| this.toggle(&key, cx),
                )
                .aria_label(label)
                .absolute()
                .left(relative(0.5))
                .ml(px((x - 0.4) * unit))
                .top(px((y - 1.8) * unit))
                .size(px(unit * 0.8))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px((unit * 0.34).max(9.)))
                .border_1()
                .border_color(colors.ink)
                .when_else(
                    seat.taken,
                    |button| {
                        button
                            .bg(colors.tint)
                            .border_color(colors.line)
                            .text_color(colors.muted)
                            .a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
                    },
                    |button| {
                        button
                            .cursor_pointer()
                            .aria_toggled(gpui::Toggled::from(chosen))
                            .when_else(
                                chosen,
                                |b| b.bg(colors.ink).text_color(colors.paper),
                                |b| b.hover(move |s| s.bg(colors.tint)),
                            )
                    },
                )
                .focus_visible(move |s| {
                    s.shadow(vec![
                        gpui::BoxShadow::new(px(0.), px(0.), colors.ink.into())
                            .spread_radius(px(2.)),
                    ])
                })
                .child(seat.number.to_string()),
            );
        }
        let mut legend = styles::row()
            .id("legend")
            .role(Role::List)
            .aria_label("Legend")
            .text_xs();
        for (label, fill, edge) in [
            ("Free", colors.surface_1, colors.ink),
            ("Taken", colors.tint, colors.line),
            ("Yours", colors.ink, colors.ink),
        ] {
            legend = legend.child(
                styles::row()
                    .id(label)
                    .role(Role::ListItem)
                    .aria_label(label)
                    .child(div().size(px(12.)).border_1().border_color(edge).bg(fill))
                    .child(label),
            );
        }
        let output = if self.chosen.is_empty() {
            "No seats chosen".to_owned()
        } else {
            let names = self
                .chosen
                .iter()
                .map(SharedString::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{names} · ${total}")
        };
        styles::stack()
            .id("auditorium")
            .role(Role::Group)
            .aria_label("Choose your seats")
            .p_3()
            .rounded_lg()
            .bg(colors.surface_1)
            .child(hall)
            .child(
                styles::row()
                    .w_full()
                    .flex_wrap()
                    .justify_between()
                    .child(legend)
                    .child(
                        div()
                            .id("chosen")
                            .role(Role::Status)
                            .aria_label(output.clone())
                            .child(output),
                    ),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let mut options = spatial_examples::options::<Seat>("seat");
        options.disabled = Some(Rc::new(|item| item.props.taken));
        // Unroll the curved rows for navigation. A horizontal arrow crosses
        // the aisle without landing in the row behind it.
        let nearest = spatial_move::<Seat>(Some(Rc::new(|handle, _| {
            let seat = handle.props::<Seat>()?;
            let x = seat.angle.to_degrees();
            let y = seat.row as f64 * 20.;
            Some(SpatialRect {
                left: x,
                right: x,
                top: y,
                bottom: y,
            })
        })));
        options.r#move = Some(Rc::new(move |event, ctx| {
            let stay = spatial_examples::arrow_fallback(&event.keystroke, &ctx.from.key);
            nearest(event, ctx).or(stay)
        }));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let mut bindings = Vec::new();
        for (row, &(label, radius, count, _)) in ROWS.iter().enumerate() {
            for index in 0..count {
                let number = index + 1;
                let key: SharedString = format!("{label}{number}").into();
                let offset = index as f64 - (count - 1) as f64 / 2.;
                let arc = offset * 0.95 + offset.signum() * 0.425;
                let part = parts.ensure("seat", &key, cx);
                commit(
                    &part,
                    Rc::new(Seat {
                        row,
                        number,
                        angle: arc / f64::from(radius),
                        taken: TAKEN.contains(&key.as_str()),
                    }),
                );
                bindings.push(group.bind(part, window, cx));
            }
        }
        group.check();
        Auditorium {
            group,
            _bindings: bindings,
            chosen: vec!["C4".into(), "C5".into()],
        }
    })
}
