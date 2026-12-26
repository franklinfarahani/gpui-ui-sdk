// Adapted from UI SDK's server check (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, Window, accesskit::Role, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    collapsible::{CollapsibleApi, CollapsibleOptions, CollapsiblePanelProps, CollapsibleState},
    kernel::{BaseSlotProps, define_primitive, part_attrs, part_present, part_state},
    label::Label,
};
use std::{rc::Rc, time::Duration};

#[derive(Debug, PartialEq, Eq)]
enum Projection {
    Disclosure {
        trigger: Option<Role>,
        open: bool,
        panel_present: bool,
    },
    Clock {
        timestamp: String,
    },
}

fn project(read_clock: bool, cx: &mut App) -> Option<Projection> {
    if read_clock {
        return Some(Projection::Clock {
            timestamp: format!("{:?}", cx.background_executor().now()),
        });
    }
    let root =
        define_primitive::<CollapsibleApi>().create("details", CollapsibleOptions::default());
    let trigger =
        root.part::<(), CollapsibleState>("trigger", BaseSlotProps::default(), Rc::new(()), cx)?;
    let panel = root.part::<CollapsiblePanelProps, CollapsibleState>(
        "panel",
        BaseSlotProps::default(),
        Rc::new(CollapsiblePanelProps::default()),
        cx,
    )?;
    Some(Projection::Disclosure {
        trigger: part_attrs(&trigger).role,
        open: part_state(&trigger).open,
        panel_present: part_present(&panel),
    })
}

fn compare(first: Option<Projection>, second: Option<Projection>) -> String {
    match (first, second) {
        (Some(first), Some(second)) if first == second => {
            format!("Matching native projections: {first:?}")
        }
        (Some(first), Some(second)) => format!("Fresh renders differ: {first:?} versus {second:?}"),
        _ => "Could not project the disclosure’s native parts.".into(),
    }
}

#[derive(Default)]
struct ServerCheck {
    read_clock: bool,
    result: Option<String>,
    run: u64,
}

impl Render for ServerCheck {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let runner = cx.weak_entity();
        let toggle = runner.clone();
        styles::stack()
            .child(
                div()
                    .id("run-server-check")
                    .debug_selector(|| "run-server-check".into())
                    .child(
                        styles::button(
                            Button::new().aria_label("Check the Native Projection"),
                            true,
                        )
                        .child("Check the Native Projection")
                        .on_click(move |_, window, cx| {
                            let runner = runner.clone();
                            let Ok((read_clock, run)) = runner.update(cx, |view, cx| {
                                view.run = view.run.wrapping_add(1);
                                view.result = None;
                                cx.notify();
                                (view.read_clock, view.run)
                            }) else {
                                return;
                            };
                            let first = project(read_clock, cx);
                            window
                                .spawn(cx, async move |cx| {
                                    if read_clock {
                                        // Compare across clock ticks, even when the host clock rounds its readings.
                                        cx.background_executor()
                                            .timer(Duration::from_millis(20))
                                            .await;
                                    }
                                    let _ = cx.update(|_, cx| {
                                        let second = project(read_clock, cx);
                                        let _ = runner.update(cx, |view, cx| {
                                            if view.run == run {
                                                view.result = Some(compare(first, second));
                                                cx.notify();
                                            }
                                        });
                                    });
                                })
                                .detach();
                        }),
                    ),
            )
            .child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        div()
                            .id("clock-toggle")
                            .debug_selector(|| "clock-toggle".into())
                            .w(gpui::px(16.))
                            .child(
                                Checkbox::new()
                                    .map(styles::checkbox)
                                    .checked(self.read_clock)
                                    .child(
                                        CheckboxIndicator::new()
                                            .map(styles::checkbox_indicator)
                                            .child(styles::check_icon()),
                                    )
                                    .on_checked_change(move |value, _, _, cx| {
                                        let _ = toggle.update(cx, |view, cx| {
                                            view.read_clock = *value == true.into();
                                            view.run = view.run.wrapping_add(1);
                                            view.result = None;
                                            cx.notify();
                                        });
                                    }),
                            ),
                    )
                    .child("Read the clock in attrs"),
            )
            .children(self.result.iter().map(|text| {
                div()
                    .id("server-check-result")
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .child(text.clone())
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("check-server", cx, |_, _| ServerCheck::default())
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, mount, nodes};
    use gpui::TestAppContext;
    use std::time::Duration;

    #[gpui::test]
    fn native_projection_reports_matching_parts_and_the_clock_dependency(cx: &mut TestAppContext) {
        let view = mount("core/check-server", cx);
        click("run-server-check", view);
        let result = nodes("Status", view);
        assert!(
            result
                .iter()
                .any(|node| node["label"].as_str().is_some_and(|text| {
                    text.starts_with("Matching native projections")
                        && text.contains("open: false")
                        && text.contains("panel_present: false")
                })),
            "{result:?}"
        );
        click("clock-toggle", view);
        assert!(
            nodes("Status", view).is_empty(),
            "the checkbox should clear the prior result"
        );
        click("run-server-check", view);
        view.executor().advance_clock(Duration::from_millis(25));
        view.run_until_parked();
        let result = nodes("Status", view);
        assert!(
            result
                .iter()
                .any(|node| node["label"].as_str().is_some_and(|text| {
                    text.starts_with("Fresh renders differ") && text.contains("Clock")
                })),
            "{result:?}"
        );
    }
}
