use crate::shared::{log, styles};
use gpui::{
    Animation, AnimationExt, App, AppContext, Entity, Focusable, IntoElement, Role, SharedString,
    Window, div, prelude::*, px, relative,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{
        BindHoldOptions, BindRepeatOptions, PressBinding, bind_hold, bind_repeat,
    },
    platform::{AnnounceOptions, announce},
    text::TextInput,
};
use std::{rc::Rc, time::Duration};

enum Face {
    Hold(Duration),
    Icon(&'static str, bool),
}

fn surface(
    binding: &Entity<PressBinding>,
    id: &'static str,
    label: impl Into<SharedString>,
    face: Face,
    window: &Window,
    cx: &App,
) -> gpui::AnyElement {
    let colors = styles::colors();
    let label = label.into();
    let press = binding.read(cx);
    let focused = window.last_input_was_keyboard() && press.focus_handle(cx).is_focused(window);
    let base = div()
        .id(id)
        .debug_selector(move || id.into())
        .relative()
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(if focused { colors.ink } else { colors.line });
    let tab_stop = !matches!(face, Face::Icon(_, false));
    let content = match face {
        Face::Hold(duration) => base
            .px_3()
            .py_2()
            .text_color(colors.danger)
            .when(press.holding(), |button| {
                let fill = div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .bottom_0()
                    .bg(gpui::Hsla::from(colors.danger).opacity(0.25));
                if press.held() {
                    button.child(fill.w_full())
                } else {
                    button.child(fill.with_animation(
                        id,
                        Animation::new(duration),
                        |fill, progress| fill.w(relative(progress)),
                    ))
                }
            })
            .child(div().relative().child(label.clone())),
        Face::Icon(path, _) => base
            .size(px(34.))
            .when(press.holding(), |button| button.bg(colors.tint))
            .child(styles::Icon(path, 16.)),
    };
    PressBinding::element_tab_stop(binding, id, content, tab_stop, Some(label), cx)
}

pub(super) struct Confirmation {
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub label: &'static str,
    pub done: &'static str,
    pub duration: Duration,
}

pub(super) fn confirm(
    window: &mut Window,
    cx: &mut App,
    action: Confirmation,
    early: Option<&Entity<Option<&'static str>>>,
) -> impl IntoElement {
    let Confirmation {
        key,
        title,
        description,
        label,
        done,
        duration,
    } = action;
    let danger_zone = early.is_some();
    let result = window.use_keyed_state(
        SharedString::from(format!("hold-result-{key}")),
        cx,
        |_, _| false,
    );
    let completed = result.clone();
    let reset_early = early.cloned();
    let set_early = early.cloned();
    let binding = window.use_keyed_state(
        SharedString::from(format!("hold-action-{key}")),
        cx,
        move |window, cx| {
            bind_hold(
                BindHoldOptions {
                    delay: duration,
                    on_press: Some(Rc::new(move |_, _, cx| {
                        if let Some(state) = &reset_early {
                            state.write(cx, None);
                        }
                        true
                    })),
                    on_hold: Some(Rc::new(move |_, _, _, cx| {
                        completed.write(cx, true);
                        if danger_zone {
                            announce(done, AnnounceOptions::default(), cx);
                        }
                        false
                    })),
                    on_end: Some(Rc::new(move |details, _, _| {
                        if !danger_zone && !details.held {
                            log(if details.canceled {
                                "Canceled"
                            } else {
                                "Released before it filled"
                            });
                        }
                    })),
                    on_click: Some(Rc::new(move |_, cx| {
                        if let Some(state) = &set_early {
                            state.write(cx, Some(key));
                            announce(
                                "Keep holding until the button fills.",
                                AnnounceOptions::default(),
                                cx,
                            );
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        },
    );

    let confirmed = *result.read(cx);
    let short_press = early.is_some_and(|state| *state.read(cx) == Some(key));
    let status = if confirmed {
        done
    } else if short_press {
        "Keep holding until the button fills."
    } else {
        description
    };
    let message = styles::hint()
        .id("status")
        .role(Role::Status)
        .aria_label(status)
        .child(status);
    let button = if confirmed {
        styles::button(Button::new(), false)
            .child(if danger_zone { "Undo" } else { "Restore" })
            .on_click(move |_, _, cx| {
                result.write(cx, false);
                if danger_zone {
                    announce(format!("{title}: undone."), AnnounceOptions::default(), cx);
                }
            })
            .into_any_element()
    } else {
        surface(
            binding.read(cx),
            "held-demo-button",
            label,
            Face::Hold(duration),
            window,
            cx,
        )
    };
    let panel = div().id(key).flex().gap_2();
    if danger_zone {
        panel
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(styles::colors().line_faint)
            .when(window.viewport_size().width <= px(480.), |row| {
                row.flex_col()
            })
            .when(window.viewport_size().width > px(480.), |row| {
                row.items_center().justify_between()
            })
            .child(div().flex().flex_col().gap_1().child(title).child(message))
            .child(button)
    } else if confirmed {
        panel.items_center().child(message).child(button)
    } else {
        panel.flex_col().items_start().child(button).child(message)
    }
}

struct Stepper<'a> {
    id: &'static str,
    label: SharedString,
    value: &'a Entity<i32>,
    delta: i32,
    range: std::ops::RangeInclusive<i32>,
    product: Option<&'static str>,
}

fn stepper(window: &mut Window, cx: &mut App, options: Stepper<'_>) -> gpui::AnyElement {
    let Stepper {
        id,
        label,
        value,
        delta,
        range,
        product,
    } = options;
    let tab_stop = product.is_some() || range.contains(&(*value.read(cx) + delta));
    let check = range.clone();
    let current = value.clone();
    let write = value.clone();
    let final_value = value.clone();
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
                on_end: Some(Rc::new(move |_, _, cx| {
                    if let Some(name) = product {
                        announce(
                            format!("{name}: {}", final_value.read(cx)),
                            AnnounceOptions::default(),
                            cx,
                        );
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let icon = if delta < 0 {
        "M5 12h14"
    } else {
        "M5 12h14m-7-7v14"
    };
    surface(
        binding.read(cx),
        id,
        label,
        Face::Icon(icon, tab_stop),
        window,
        cx,
    )
}

pub(super) fn zoom(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let value = window.use_keyed_state("zoom", cx, |_, _| 100);
    let status = format!("{}%", value.read(cx));
    let less = stepper(
        window,
        cx,
        Stepper {
            id: "zoom-out",
            label: "Zoom Out".into(),
            value: &value,
            delta: -5,
            range: 25..=400,
            product: None,
        },
    );
    let more = stepper(
        window,
        cx,
        Stepper {
            id: "zoom-in",
            label: "Zoom In".into(),
            value: &value,
            delta: 5,
            range: 25..=400,
            product: None,
        },
    );
    styles::row()
        .child(less)
        .child(
            div()
                .id("zoom-status")
                .min_w(px(42.))
                .text_center()
                .role(Role::Status)
                .aria_label(status.clone())
                .child(status),
        )
        .child(more)
}

fn money(cents: i32) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

pub(super) fn cart(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let mut total = 0;
    let mut items = 0;
    let mut rows = div().flex().flex_col();
    for (key, name, initial, cents, max, less_id, more_id, icon) in [
        (
            "mug",
            "Stoneware Mug",
            2,
            1800,
            12,
            "mug-less",
            "mug-more",
            "M3 8h14v6a5 5 0 0 1-5 5H8a5 5 0 0 1-5-5zM17 9h2a2 2 0 1 1 0 4h-2M3 22h16",
        ),
        (
            "beans",
            "House Blend Beans",
            1,
            1450,
            6,
            "beans-less",
            "beans-more",
            "M5 18c-4-4 0-13 7-14 7-1 10 4 7 10-3 7-11 8-14 4Zm1 0c4-8 11-5 12-12",
        ),
        (
            "filters",
            "Paper Filters",
            3,
            600,
            24,
            "filters-less",
            "filters-more",
            "M3 4h18l-7 8v6l-4 2v-8z",
        ),
    ] {
        let quantity = window.use_keyed_state(key, cx, |_, _| initial);
        let count = *quantity.read(cx);
        total += count * cents;
        items += count;
        let less = stepper(
            window,
            cx,
            Stepper {
                id: less_id,
                label: format!("Remove one {name}").into(),
                value: &quantity,
                delta: -1,
                range: 1..=max,
                product: Some(name),
            },
        );
        let more = stepper(
            window,
            cx,
            Stepper {
                id: more_id,
                label: format!("Add one {name}").into(),
                value: &quantity,
                delta: 1,
                range: 1..=max,
                product: Some(name),
            },
        );
        let product = styles::row()
            .min_w_0()
            .child(styles::Icon(icon, 18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(name)
                    .child(styles::hint().child(if count == max {
                        format!("Limit of {max} per order")
                    } else {
                        format!("{} each", money(cents))
                    })),
            );
        let controls = styles::row()
            .id(key)
            .role(Role::Group)
            .aria_label(format!("Quantity of {name}"))
            .child(less)
            .child(div().min_w(px(20.)).text_center().child(count.to_string()))
            .child(more);
        let values = styles::row()
            .justify_between()
            .child(controls)
            .child(money(count * cents));
        rows = rows.child(
            div()
                .flex()
                .gap_2()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(colors.line_faint)
                .when(window.viewport_size().width <= px(440.), |row| {
                    row.flex_col()
                })
                .when(window.viewport_size().width > px(440.), |row| {
                    row.items_center().justify_between()
                })
                .child(product)
                .child(values),
        );
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(colors.line_faint)
        .bg(colors.surface_1)
        .child(
            styles::row()
                .justify_between()
                .px_3()
                .py_2()
                .child("Your Cart")
                .child(styles::hint().child(format!("{items} items"))),
        )
        .child(rows)
        .child(
            styles::row()
                .justify_between()
                .border_t_1()
                .border_color(colors.line_faint)
                .px_3()
                .py_2()
                .child("Subtotal")
                .child(money(total)),
        )
}

enum Message {
    Text { sent: bool, text: String },
    Voice(usize),
}

struct Voice {
    seconds: usize,
    recording: bool,
    status: &'static str,
    messages: Vec<Message>,
}

const VOICE_IDLE: &str = "Hold the microphone to record.";
const VOICE_ICON: &str =
    "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3zM5 10v2a7 7 0 0 0 14 0v-2M12 19v3m-3 0h6";

impl Default for Voice {
    fn default() -> Self {
        Self {
            seconds: 0,
            recording: false,
            status: VOICE_IDLE,
            messages: [
                (false, "Are we still on for Saturday?"),
                (true, "Yes! I can bring dessert."),
                (false, "Perfect. Do you remember the way here?"),
            ]
            .into_iter()
            .map(|(sent, text)| Message::Text {
                sent,
                text: text.into(),
            })
            .collect(),
        }
    }
}

fn timestamp(seconds: usize) -> String {
    format!("0:{seconds:02}")
}

pub(super) fn voice(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_keyed_state("voice-state", cx, |_, _| Voice::default());
    let message = window
        .use_keyed_state("voice-message", cx, |window, cx| {
            cx.new(|cx| {
                let mut input = TextInput::new("Message", window, cx);
                input.set_placeholder("Message", cx);
                input
            })
        })
        .read(cx)
        .clone();
    let scroll = window
        .use_keyed_state("voice-scroll", cx, |_, _| gpui::ScrollHandle::new())
        .read(cx)
        .clone();
    let log_focus = window
        .use_keyed_state("voice-log-focus", cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let start = state.clone();
    let tick = state.clone();
    let end = state.clone();
    let early = state.clone();
    let end_scroll = scroll.clone();
    let binding = window.use_keyed_state("voice-press", cx, move |window, cx| {
        bind_hold(
            BindHoldOptions {
                delay: Duration::from_millis(300),
                repeat: Some(Duration::from_secs(1)),
                tolerance: 24.,
                on_press: Some(Rc::new(move |_, _, cx| {
                    start.update(cx, |voice, cx| {
                        voice.status = VOICE_IDLE;
                        voice.seconds = 0;
                        cx.notify();
                    });
                    true
                })),
                on_hold: Some(Rc::new(move |_, count, _, cx| {
                    if count == 1 {
                        announce("Recording.", AnnounceOptions::default(), cx);
                    }
                    tick.update(cx, |voice, cx| {
                        voice.recording = true;
                        voice.seconds = count - 1;
                        voice.status = if voice.seconds < 15 {
                            "Release to send. Escape cancels."
                        } else {
                            "Time's up. Release to send."
                        };
                        cx.notify();
                        voice.seconds < 15
                    })
                })),
                on_end: Some(Rc::new(move |details, _, cx| {
                    if !details.held {
                        return;
                    }
                    end.update(cx, |voice, cx| {
                        voice.recording = false;
                        if details.canceled {
                            voice.status = "Recording discarded.";
                            announce(voice.status, AnnounceOptions::default(), cx);
                        } else {
                            voice.status = VOICE_IDLE;
                            voice.messages.push(Message::Voice(voice.seconds.max(1)));
                            end_scroll.scroll_to_bottom();
                        }
                        cx.notify();
                    });
                })),
                on_click: Some(Rc::new(move |_, cx| {
                    early.update(cx, |voice, cx| {
                        voice.status = "Keep holding to record.";
                        announce(voice.status, AnnounceOptions::default(), cx);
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
    let colors = styles::colors();
    let composer = if voice.recording {
        styles::row()
            .flex_1()
            .px_3()
            .py_2()
            .justify_between()
            .bg(colors.tint)
            .rounded_md()
            .text_color(colors.danger)
            .child("Recording")
            .child(timestamp(voice.seconds))
            .into_any_element()
    } else {
        div()
            .min_w_0()
            .flex_1()
            .child(message.clone())
            .into_any_element()
    };
    let messages = voice
        .messages
        .iter()
        .enumerate()
        .map(|(index, message)| {
            let (sent, content, description) = match message {
                Message::Text { sent, text } => (
                    *sent,
                    div().child(text.clone()),
                    format!("{}: {text}", if *sent { "You" } else { "Maya" }),
                ),
                Message::Voice(seconds) => {
                    let time = timestamp(*seconds);
                    let wave = div()
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .overflow_hidden()
                        .children((0..4 + seconds).map(|index| {
                            div()
                                .flex_none()
                                .w(px(2.))
                                .h(px([6., 14., 10., 4.][index % 4]))
                                .rounded_sm()
                                .bg(colors.paper)
                        }));
                    (
                        true,
                        styles::row()
                            .child(styles::Icon(VOICE_ICON, 14.))
                            .child(wave)
                            .child(time.clone()),
                        format!("You: Voice message · {time}"),
                    )
                }
            };
            div()
                .id(index)
                .role(Role::ListItem)
                .aria_label(description)
                .max_w(relative(0.85))
                .rounded_lg()
                .px_3()
                .py_1()
                .when(sent, |row| {
                    row.self_end().bg(colors.ink).text_color(colors.paper)
                })
                .when(!sent, |row| row.self_start().bg(colors.tint))
                .child(content)
        })
        .collect::<Vec<_>>();
    let status = voice.status;
    let send = state.clone();
    let send_scroll = scroll.clone();
    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(colors.line_faint)
        .bg(colors.surface_1)
        .child(
            styles::row()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(colors.line_faint)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.))
                        .bg(colors.tint)
                        .rounded_full()
                        .child("M"),
                )
                .child("Maya"),
        )
        .child(
            div()
                .id("voice-log")
                .track_focus(&log_focus)
                .role(Role::Log)
                .aria_label("Messages")
                .h(px(200.))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .children(messages),
        )
        .child(
            styles::row()
                .id("voice-composer")
                .border_t_1()
                .border_color(colors.line_faint)
                .px_3()
                .pt_3()
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key != "enter"
                        || event.keystroke.modifiers != gpui::Modifiers::default()
                        || event.is_held
                        || window.default_prevented()
                        || !message.read(cx).focus_handle(cx).is_focused(window)
                    {
                        return;
                    }
                    let text = message.read(cx).value().trim().to_owned();
                    if !text.is_empty() {
                        message.update(cx, |input, cx| input.set_value("", cx));
                        send.update(cx, |voice, cx| {
                            voice.status = VOICE_IDLE;
                            voice.messages.push(Message::Text { sent: true, text });
                            send_scroll.scroll_to_bottom();
                            cx.notify();
                        });
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(composer)
                .child(surface(
                    binding.read(cx),
                    "voice-record",
                    "Record voice message",
                    Face::Icon(VOICE_ICON, true),
                    window,
                    cx,
                )),
        )
        .child(
            styles::hint()
                .id("voice-status")
                .role(Role::Status)
                .aria_label(status)
                .px_3()
                .py_2()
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
                .any(|node| node["label"] == "Launch site deleted.")
        );
    }

    #[gpui::test]
    fn voice_accepts_enter_and_discards_a_canceled_recording(cx: &mut TestAppContext) {
        use crate::tests::{mount, nodes, press};
        let clock = cx.executor();
        let view = mount("behaviors/hold-voice", cx);
        press("tab tab tab enter", view);
        clock.advance_clock(Duration::from_millis(350));
        view.run_until_parked();
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Release to send. Escape cancels.")
        );
        press("escape", view);
        assert!(
            nodes("Status", view)
                .iter()
                .any(|node| node["label"] == "Recording discarded.")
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
