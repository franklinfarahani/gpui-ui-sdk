// Adapted from UI SDK's position example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FocusHandle, Pixels, Point, Render, Window, canvas, div, point,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    platform::{Align, BindLayerOptions, PositionOptions, bind_layer, position},
};

use std::{cell::Cell, rc::Rc};

struct MapPins {
    pin: Option<Point<Pixels>>,
    local: Point<Pixels>,
    map: FocusHandle,
}

impl MapPins {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pin = None;
        self.map.focus(window, cx);
        cx.notify();
    }
}

impl Render for MapPins {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measure = bounds.clone();
        let map = div()
            .id("pin-map")
            .debug_selector(|| "pin-map".to_string())
            .track_focus(&self.map)
            .role(gpui::Role::Button)
            .aria_label("Map, press to drop a pin")
            .relative()
            .w_full()
            .h_24()
            .rounded_md()
            .bg(colors.surface_2)
            .border_1()
            .border_color(colors.line)
            .cursor_pointer()
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .children(self.pin.map(|_| {
                div()
                    .absolute()
                    .left(self.local.x - px(3.))
                    .top(self.local.y - px(3.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(colors.ink)
            }))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                let bounds = bounds.get();
                let center = bounds.center();
                let target = match event {
                    gpui::ClickEvent::Keyboard(_) => center,
                    _ => event.position(),
                };
                this.pin = Some(target);
                this.local = point(target.x - bounds.origin.x, target.y - bounds.origin.y);
                cx.notify();
            }));

        let popup = self.pin.map(|pin| {
            let view = cx.weak_entity();
            let label = format!(
                "Pin at {:.0}, {:.0}",
                f32::from(self.local.x),
                f32::from(self.local.y)
            );
            position(
                pin,
                move |_, _, _| {
                    let done = view.clone();
                    let dismiss = view.clone();
                    bind_layer(
                        styles::stack()
                            .id("pin-card")
                            .debug_selector(|| "pin-card".to_string())
                            .p_2()
                            .bg(colors.paper)
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .child(label.clone())
                            .child(styles::button(Button::new(), true).child("Done").on_click(
                                move |_, window, cx| {
                                    let _ = done.update(cx, |this, cx| this.close(window, cx));
                                },
                            )),
                        BindLayerOptions::new(move |_, _, window, cx| {
                            let _ = dismiss.update(cx, |this, cx| this.close(window, cx));
                        }),
                    )
                },
                PositionOptions {
                    align: Align::Center,
                    ..Default::default()
                },
                None,
            )
        });
        div().child(map).children(popup)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| MapPins {
        pin: None,
        local: point(px(0.), px(0.)),
        map: cx.focus_handle().tab_stop(true),
    })
}
