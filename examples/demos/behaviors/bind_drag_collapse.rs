// Adapted from UI SDK's bind-drag-collapse example (Apache-2.0).
use super::bind_drag::{self, Kind};
use crate::shared::styles;
use gpui::{App, Div, IntoElement, Role, Stateful, Window, div, prelude::*, px};
use gpui_ui_sdk::number::{NumberRange, NumberScrub, NumberSnap, ScrubEase, scrub_to};

pub(super) const MIN: f64 = 160.;
const MAX: f64 = 280.;

pub(super) fn width_at(pointer: f64) -> NumberScrub {
    if pointer >= MIN {
        return NumberScrub {
            value: pointer.round().min(MAX),
            point: None,
        };
    }
    scrub_to(
        pointer,
        NumberRange {
            min: 0.,
            max: MIN,
            step: 1.,
            small_step: None,
            large_step: None,
            snap: Some(NumberSnap {
                points: &[0., MIN],
                threshold: MIN / 2.,
            }),
        },
        true,
        ScrubEase::Linear,
    )
}

pub(super) fn step(key: &str, width: f64, opened: f64) -> Option<f64> {
    Some(match key {
        "enter" if width == 0. => opened,
        "enter" => 0.,
        "left" if width - 16. < MIN => 0.,
        "left" => width - 16.,
        "right" if width == 0. => MIN,
        "right" => (width + 16.).min(MAX),
        _ => return None,
    })
}

pub(super) fn layout(root: Div, handle: Stateful<Div>, width: f64, landing: Option<f64>) -> Div {
    let c = styles::colors();
    let hint = match landing {
        Some(0.) => "Release to collapse",
        Some(_) => "Release to open at 160px",
        None if width == 0. => "Drag right a bit to open",
        None => "Drag the divider left to collapse",
    };
    let description = if width == 0. {
        "Collapsed".to_owned()
    } else {
        format!("{} pixels", width.round())
    };
    root.h(px(192.))
        .when(width > 0., |root| {
            root.child(
                div()
                    .id("files")
                    .role(Role::Navigation)
                    .aria_label("Files")
                    .flex()
                    .flex_none()
                    .justify_end()
                    .w(px(width as f32))
                    .overflow_hidden()
                    .bg(c.tint)
                    .when(landing == Some(0.), |s| s.opacity(0.5))
                    .child(
                        div()
                            .w_full()
                            .min_w(px(MIN as f32))
                            .flex_none()
                            .p_3()
                            .children(
                                ["README.md", "package.json", "src", "tests"]
                                    .map(|name| div().py_1().px_2().child(name)),
                            ),
                    ),
            )
        })
        .child(
            handle
                .aria_label("Resize sidebar")
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(MAX)
                .aria_value(description),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_center()
                .p_3()
                .text_center()
                .text_color(c.muted)
                .child(hint),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    bind_drag::open(Kind::Sidebar, window, cx)
}
