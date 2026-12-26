// Adapted from UI SDK's Select in a Toolbar example (Apache-2.0).
use super::{Toolbar, command, layout};
use crate::shared::{log, styles};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    lists::ListItem,
    select::{Select, SelectContent, SelectItem, SelectTrigger, SelectValue},
};

const ZOOMS: [&str; 5] = ["50%", "75%", "100%", "150%", "200%"];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let zoom = window.use_keyed_state("toolbar-zoom", cx, |_, _| 2usize);
    let index = *zoom.read(cx);
    let decrease = zoom.clone();
    let increase = zoom.clone();
    let select =
        Select::new()
            .items(ZOOMS.map(|item| ListItem::new(item, item)))
            .value(Some(ZOOMS[index]))
            .on_value_change(move |value, _, _, cx| {
                if let Some(value) = value
                    && let Some(index) = ZOOMS
                        .iter()
                        .position(|candidate| *candidate == value.as_ref())
                {
                    zoom.update(cx, |zoom, cx| {
                        *zoom = index;
                        cx.notify();
                    });
                    log(format!("Zoom {value}"));
                }
            })
            .child(
                SelectTrigger::new()
                    .aria_label("Zoom")
                    .map(styles::trigger)
                    .child(SelectValue::new().map(styles::value)),
            )
            .child(SelectContent::new().map(styles::content).children(
                ZOOMS.map(|label| SelectItem::new(label).map(styles::item).child(label)),
            ));
    layout(Toolbar::new())
        .aria_label("View")
        .items_center()
        .child(
            command("zoom-out", "Zoom out")
                .disabled(index == 0)
                .on_press(move |_, _, cx| {
                    decrease.update(cx, |zoom, cx| {
                        *zoom = zoom.saturating_sub(1);
                        log(format!("Zoom {}", ZOOMS[*zoom]));
                        cx.notify();
                    });
                }),
        )
        .child(select)
        .child(
            command("zoom-in", "Zoom in")
                .disabled(index + 1 == ZOOMS.len())
                .on_press(move |_, _, cx| {
                    increase.update(cx, |zoom, cx| {
                        *zoom = (*zoom + 1).min(ZOOMS.len() - 1);
                        log(format!("Zoom {}", ZOOMS[*zoom]));
                        cx.notify();
                    });
                }),
        )
}
