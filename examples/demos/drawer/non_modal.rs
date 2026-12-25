use super::{detail, panel, resize, snap_points::PLACES, state};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    drawer::{DrawerOptions, SnapPoint},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let drawer = state(
        window,
        cx,
        DrawerOptions {
            snap_points: vec![SnapPoint::Number(0.2), SnapPoint::Number(0.6)],
            modal_above: Some(SnapPoint::Number(0.2)),
            ..Default::default()
        },
    );
    let selected = window.use_state(cx, |_, _| 0usize);
    let destination = *selected.read(cx);
    let trigger = drawer.trigger("Get Directions", window, cx);
    let title = format!("To {}", PLACES[destination].0);
    let hint = "12 min walk.";
    let content = drawer.surface(title.clone(), hint, window, cx, |state, window, _| {
        let hint = if state.interactive {
            "12 min walk. Pick another place behind the sheet."
        } else {
            "12 min walk. Drag the sheet down to see the places."
        };
        panel()
            .h(window.viewport_size().height * 0.6)
            .child(resize(&drawer.root))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(drawer.heading(title, hint))
                    .child(drawer.close("Done", false, None)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child("Head north on Valencia St.")
                    .child("Turn left onto 18th St.")
                    .child(format!("Arrive at {}.", PLACES[destination].0)),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .children(
            PLACES
                .into_iter()
                .take(5)
                .enumerate()
                .map(|(index, (name, hint))| {
                    let selected = selected.clone();
                    styles::button(
                        Button::new()
                            .id(name)
                            .render(move |props, _, _, _| {
                                props.apply(div()).aria_toggled(if index == destination {
                                    gpui::accesskit::Toggled::True
                                } else {
                                    gpui::accesskit::Toggled::False
                                })
                            })
                            .child(div().flex().flex_col().child(name).child(detail(hint))),
                        false,
                    )
                    .on_click(move |_, _, cx| {
                        selected.update(cx, |selection, cx| {
                            *selection = index;
                            cx.notify();
                        });
                    })
                }),
        )
        .child(trigger)
        .children(drawer.backdrop())
        .children(content)
}
