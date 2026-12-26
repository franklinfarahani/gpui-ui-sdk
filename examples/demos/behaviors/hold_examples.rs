use crate::shared::styles;
use gpui::{
    Animation, AnimationExt, App, Entity, IntoElement, Role, SharedString, Window, div, prelude::*,
    relative,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{
        BindHoldOptions, BindRepeatOptions, PressBinding, bind_hold, bind_repeat,
    },
};
use std::{rc::Rc, time::Duration};

fn surface(
    binding: &Entity<PressBinding>,
    id: &'static str,
    label: impl Into<SharedString>,
    duration: Option<Duration>,
    cx: &App,
) -> gpui::AnyElement {
    let colors = styles::colors();
    let press = binding.read(cx);
    PressBinding::element(
        binding,
        id,
        div()
            .id(id)
            .debug_selector(move || id.into())
            .relative()
            .overflow_hidden()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .when_some(duration.filter(|_| press.holding()), |button, duration| {
                button.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .bg(colors.surface_2)
                        .with_animation(id, Animation::new(duration), |fill, progress| {
                            fill.w(relative(progress))
                        }),
                )
            })
            .child(div().relative().child(label.into())),
        cx,
    )
}

pub(super) struct Confirmation {
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub label: &'static str,
    pub done: &'static str,
    pub duration: Duration,
}

pub(super) fn confirm(window: &mut Window, cx: &mut App, action: Confirmation) -> impl IntoElement {
    let Confirmation {
        key,
        title,
        description,
        label,
        done,
        duration,
    } = action;
    let result = window.use_keyed_state(
        SharedString::from(format!("hold-result-{key}")),
        cx,
        |_, _| (false, false),
    );
    let pressed = result.clone();
    let completed = result.clone();
    let early = result.clone();
    let binding = window.use_keyed_state(
        SharedString::from(format!("hold-action-{key}")),
        cx,
        |window, cx| {
            bind_hold(
                BindHoldOptions {
                    delay: duration,
                    on_press: Some(Rc::new(move |_, _, cx| {
                        pressed.write(cx, (false, false));
                        true
                    })),
                    on_hold: Some(Rc::new(move |_, _, _, cx| {
                        completed.write(cx, (true, false));
                        false
                    })),
                    on_click: Some(Rc::new(move |_, cx| early.write(cx, (false, true)))),
                    ..Default::default()
                },
                window,
                cx,
            )
        },
    );
    let (confirmed, early) = *result.read(cx);
    let status = if confirmed {
        done
    } else if early {
        "Keep holding until the button fills."
    } else {
        description
    };
    div()
        .id(key)
        .flex()
        .flex_col()
        .gap_2()
        .child(title)
        .child(
            div()
                .id("status")
                .role(Role::Status)
                .aria_label(status)
                .child(status),
        )
        .when(confirmed, |panel| {
            panel.child(
                styles::button(Button::new(), false)
                    .child("Undo")
                    .on_click(move |_, _, cx| result.write(cx, (false, false))),
            )
        })
        .when(!confirmed, |panel| {
            panel.child(surface(
                binding.read(cx),
                "held-demo-button",
                label,
                Some(duration),
                cx,
            ))
        })
}

fn stepper(
    window: &mut Window,
    cx: &mut App,
    id: &'static str,
    value: &Entity<i32>,
    delta: i32,
    range: std::ops::RangeInclusive<i32>,
    label: impl Into<SharedString>,
) -> gpui::AnyElement {
    let check = range.clone();
    let current = value.clone();
    let write = value.clone();
    let binding = window.use_keyed_state(id, cx, move |window, cx| {
        bind_repeat(
            BindRepeatOptions {
                repeat: Duration::from_millis(80),
                disabled: Some(Rc::new(move |cx| {
                    !check.contains(&(*current.read(cx) + delta))
                })),
                on_step: Some(Rc::new(move |_, _, cx| {
                    let next = (*write.read(cx) + delta).clamp(*range.start(), *range.end());
                    write.write(cx, next);
                    range.contains(&(next + delta))
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    surface(binding.read(cx), id, label, None, cx)
}

pub(super) fn zoom(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let value = window.use_keyed_state("zoom", cx, |_, _| 100);
    let status = format!("{}%", value.read(cx));
    let less = stepper(window, cx, "zoom-out", &value, -5, 25..=400, "Zoom Out");
    let more = stepper(window, cx, "zoom-in", &value, 5, 25..=400, "Zoom In");
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(less)
        .child(
            div()
                .id("zoom-status")
                .role(Role::Status)
                .aria_label(status.clone())
                .child(status),
        )
        .child(more)
}

pub(super) fn cart(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let mut total = 0;
    let mut rows = div().flex().flex_col().gap_2().child("Basket");
    for (key, name, initial, cents, max, less_id, more_id) in [
        ("mug", "Stoneware Mug", 2, 1800, 12, "mug-less", "mug-more"),
        (
            "beans",
            "House Blend Beans",
            1,
            1450,
            6,
            "beans-less",
            "beans-more",
        ),
        (
            "filters",
            "Paper Filters",
            3,
            600,
            24,
            "filters-less",
            "filters-more",
        ),
    ] {
        let quantity = window.use_keyed_state(key, cx, |_, _| initial);
        let count = *quantity.read(cx);
        total += count * cents;
        let less = stepper(
            window,
            cx,
            less_id,
            &quantity,
            -1,
            0..=max,
            format!("Decrease {name}"),
        );
        let more = stepper(
            window,
            cx,
            more_id,
            &quantity,
            1,
            0..=max,
            format!("Increase {name}"),
        );
        rows = rows.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(name)
                .child(less)
                .child(
                    div()
                        .id(key)
                        .role(Role::Status)
                        .aria_label(format!("{name}: {count}"))
                        .child(count.to_string()),
                )
                .child(more),
        );
    }
    rows.child(format!("Total ${}.{:02}", total / 100, total % 100))
}

#[derive(Default)]
struct Voice {
    seconds: usize,
    recording: bool,
    status: Option<&'static str>,
    messages: Vec<usize>,
}

pub(super) fn voice(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_keyed_state("voice-state", cx, |_, _| Voice::default());
    let start = state.clone();
    let tick = state.clone();
    let end = state.clone();
    let early = state.clone();
    let binding = window.use_keyed_state("voice-press", cx, |window, cx| {
        bind_hold(
            BindHoldOptions {
                delay: Duration::from_millis(300),
                repeat: Some(Duration::from_secs(1)),
                keys: vec!["space".into()],
                on_press: Some(Rc::new(move |_, _, cx| {
                    start.update(cx, |voice, cx| {
                        voice.status = None;
                        voice.seconds = 0;
                        cx.notify();
                    });
                    true
                })),
                on_hold: Some(Rc::new(move |_, count, _, cx| {
                    tick.update(cx, |voice, cx| {
                        voice.recording = true;
                        voice.seconds = (count - 1).min(15);
                        cx.notify();
                        voice.seconds < 15
                    })
                })),
                on_end: Some(Rc::new(move |details, _, cx| {
                    end.update(cx, |voice, cx| {
                        if details.held {
                            if details.canceled {
                                voice.status = Some("Recording discarded.");
                            } else {
                                voice.messages.push(voice.seconds.max(1));
                                voice.status = Some("Voice message sent.");
                            }
                        }
                        voice.recording = false;
                        cx.notify();
                    })
                })),
                on_click: Some(Rc::new(move |_, cx| {
                    early.update(cx, |voice, cx| {
                        voice.status = Some("Keep holding to record.");
                        cx.notify();
                    })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let voice = state.read(cx);
    let status = if voice.recording {
        let hint = if voice.seconds == 15 {
            "Time's up. Release to send."
        } else {
            "Release to send. Escape cancels."
        };
        format!("0:{:02} · {hint}", voice.seconds)
    } else {
        voice
            .status
            .unwrap_or("Hold the microphone to record.")
            .to_owned()
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .children(
            [
                "Maya: Are we still on for Saturday?",
                "You: Yes! I can bring dessert.",
                "Maya: Perfect. Do you remember the way here?",
            ]
            .map(|text| div().child(text)),
        )
        .children(
            voice
                .messages
                .iter()
                .map(|seconds| div().child(format!("You: Voice message · 0:{seconds:02}"))),
        )
        .child(surface(
            binding.read(cx),
            "voice-record",
            "Microphone",
            None,
            cx,
        ))
        .child(
            div()
                .id("voice-status")
                .role(Role::Status)
                .aria_label(status.clone())
                .child(status),
        )
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, TestAppContext};
    use std::time::Duration;

    #[gpui::test]
    fn hold_confirmation_changes_the_visible_project_status(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let view = crate::tests::mount("behaviors/hold-confirm", cx);
        let at = view.debug_bounds("held-demo-button").unwrap().center();
        view.simulate_mouse_down(at, MouseButton::Left, Default::default());
        view.run_until_parked();
        clock.advance_clock(Duration::from_millis(1600));
        view.run_until_parked();
        view.simulate_mouse_up(at, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(
            crate::tests::nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Project deleted.")
        );
    }

    #[gpui::test]
    fn zoom_buttons_step_once_then_repeat_in_the_mounted_view(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let view = crate::tests::mount("behaviors/hold-repeat", cx);
        crate::tests::click("zoom-in", view);
        assert!(
            crate::tests::nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "105%")
        );
        let at = view.debug_bounds("zoom-in").unwrap().center();
        view.simulate_mouse_down(at, MouseButton::Left, Default::default());
        view.run_until_parked();
        clock.advance_clock(Duration::from_millis(450));
        view.run_until_parked();
        view.simulate_mouse_up(at, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(crate::tests::nodes("Status", view).iter().any(|node| {
            node["label"]
                .as_str()
                .and_then(|label| label.strip_suffix('%'))
                .and_then(|value| value.parse::<u32>().ok())
                .is_some_and(|value| value > 110)
        }));
    }
}
