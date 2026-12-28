// Adapted from UI SDK's Stick to Bottom examples (Apache-2.0).
mod data;
mod video;

use crate::shared::{MONO_FONT, log, styles};
use gpui::{
    App, Context, Div, Entity, FocusHandle, Render, Role, ScrollHandle, SharedString, Task, Window,
    div, point, prelude::*, px, rgb,
};
use gpui_ui_sdk::{
    button::Button,
    input::Input,
    lists::{ScrollBehavior, StickToBottom, StickToBottomOptions, create_stick_to_bottom},
};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Assistant,
    Chat,
    Build,
    Comments,
}

struct Stream {
    mode: Example,
    tracker: StickToBottom,
    scroll: ScrollHandle,
    focus: FocusHandle,
    task: Option<Task<()>>,
    messages: Vec<String>,
    typed: SharedString,
    missed: usize,
    older: usize,
    next: usize,
    playing: bool,
    removed_height: f64,
    heights: Vec<f64>,
}

impl Stream {
    fn comment(&mut self, text: String) {
        if !self.tracker.get().following {
            self.missed += 1;
        }
        self.messages.push(text);
        self.next += 1;
        if self.messages.len() > 40 {
            self.messages.remove(0);
            if !self.heights.is_empty() {
                self.removed_height += self.heights.remove(0);
            }
        }
    }

    fn now(&mut self) {
        self.tracker.scroll_to_bottom(ScrollBehavior::Auto);
        self.missed = 0;
    }

    fn stream(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            if self.mode == Example::Comments {
                self.task = None;
                self.playing = false;
                cx.notify();
            }
            return;
        }
        let mut output = Vec::new();
        let delay = match self.mode {
            Example::Build => {
                self.messages.clear();
                output = data::build_lines();
                self.now();
                240
            }
            Example::Assistant => {
                let answer = data::ANSWERS[self.next % data::ANSWERS.len()];
                self.next += 1;
                self.messages.push("Assistant:".into());
                output = answer.split(' ').map(str::to_owned).collect();
                self.now();
                70
            }
            Example::Comments => 1000,
            Example::Chat => return,
        };
        self.playing = true;
        self.task = Some(cx.spawn(async move |view, cx| {
            let mut output = output.into_iter();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let more = view.update(cx, |this, cx| {
                    match this.mode {
                        Example::Build => this.messages.push(output.next().unwrap()),
                        Example::Assistant => {
                            let reply = this.messages.last_mut().unwrap();
                            reply.push(' ');
                            reply.push_str(&output.next().unwrap());
                        }
                        Example::Comments => this.comment(data::remark(this.next)),
                        Example::Chat => return false,
                    }
                    this.playing = this.mode == Example::Comments || output.len() > 0;
                    cx.notify();
                    this.playing
                });
                if !matches!(more, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.typed.trim();
        if text.is_empty() || (self.playing && self.mode == Example::Assistant) {
            return;
        }
        let message = format!("You: {text}");
        self.typed = SharedString::default();
        if self.mode == Example::Assistant {
            self.messages.push(message);
            self.stream(cx);
        } else {
            self.now();
            self.comment(message);
        }
        cx.notify();
    }

    fn keyboard(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented() {
            return;
        }
        let old = -f32::from(self.scroll.offset().y);
        let page = f32::from(self.scroll.bounds().size.height);
        let target = match event.keystroke.key.as_str() {
            "end" => {
                self.now();
                None
            }
            "up" => Some(old - 40.),
            "down" => Some(old + 40.),
            "pageup" => Some(old - page),
            "pagedown" => Some(old + page),
            "home" => Some(0.),
            _ => return,
        };
        if let Some(target) = target {
            let end = f32::from(self.scroll.max_offset().y).max(0.);
            let target = target.clamp(0., end);
            if target < old {
                self.tracker.release();
            }
            self.scroll.set_offset(point(px(0.), px(-target)));
            self.tracker.scrolled(f64::from(target));
            if self.tracker.get().at_bottom {
                self.missed = 0;
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, index: usize, line: &str) -> gpui::Stateful<Div> {
        let colors = styles::colors();
        let row = div().debug_selector(move || format!("stream-line-{index}"));
        match self.mode {
            Example::Build => {
                let (seconds, text) = line.split_once(' ').unwrap();
                let tone = match text {
                    "Installed 214 packages"
                    | "No type errors"
                    | "48 tests passed"
                    | "Ready at preview.example.com" => 0x8fd694,
                    "hero.png is larger than 1 MB" => 0xf5c542,
                    _ => 0xdedcd7,
                };
                row.id(("build", index))
                    .flex()
                    .gap_2()
                    .text_color(rgb(tone))
                    .line_height(px(20.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(44.))
                            .text_color(rgb(0xaaa9a5))
                            .child(seconds.to_owned()),
                    )
                    .child(div().flex_1().min_w_0().child(text.to_owned()))
            }
            Example::Chat => {
                let message = SharedString::from(line.to_owned());
                row.id(message.clone())
                    .debug_selector(move || format!("thread-{message}"))
                    .pb_1()
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .bg(colors.tint)
                            .rounded_lg()
                            .child(line.to_owned()),
                    )
            }
            Example::Comments => {
                let id = self.next - self.messages.len() + index;
                let (name, text) = line.split_once(": ").unwrap();
                row.id(("comment", id))
                    .role(Role::ListItem)
                    .aria_label(line.to_owned())
                    .pb(px(6.))
                    .line_height(px(18.))
                    .child(
                        div()
                            .debug_selector(move || format!("stream-message-{id}"))
                            .child(
                                gpui::StyledText::new(format!("{name} {text}")).with_highlights([
                                    (
                                        0..name.len(),
                                        gpui::HighlightStyle {
                                            font_weight: Some(gpui::FontWeight::SEMIBOLD),
                                            ..Default::default()
                                        },
                                    ),
                                ]),
                            ),
                    )
            }
            Example::Assistant => {
                let mine = line.starts_with("You:");
                let writing = self.playing && index + 1 == self.messages.len();
                let text = line.split_once(':').unwrap().1.trim_start();
                row.id(("reply", index))
                    .role(Role::ListItem)
                    .aria_label(line.to_owned())
                    .flex()
                    .pb_4()
                    .when(mine, |row| row.justify_end())
                    .child(
                        div()
                            .min_w_0()
                            .line_height(px(21.))
                            .when(mine, |bubble| {
                                bubble
                                    .max_w(gpui::relative(0.85))
                                    .bg(colors.tint)
                                    .rounded_lg()
                                    .px_3()
                                    .py(px(6.))
                            })
                            .map(|bubble| {
                                if !writing {
                                    return bubble.child(text.to_owned());
                                }
                                // Reserve a trailing space for the cursor at a line break.
                                let end = text.len();
                                let reply = gpui::StyledText::new(format!("{text}  "));
                                let layout = reply.layout().clone();
                                bubble
                                    .relative()
                                    .debug_selector(|| "stream-writing".to_owned())
                                    .child(reply)
                                    .child(
                                        gpui::canvas(
                                            |_, _, _| (),
                                            move |_, _, window, _| {
                                                if let Some(at) = layout.position_for_index(end) {
                                                    let bounds = gpui::Bounds::new(
                                                        at + point(px(3.), px(3.)),
                                                        gpui::size(px(6.), px(14.)),
                                                    );
                                                    window
                                                        .paint_quad(gpui::fill(bounds, colors.ink));
                                                }
                                            },
                                        )
                                        .absolute()
                                        .inset_0(),
                                    )
                            }),
                    )
            }
        }
    }

    fn log_view(&self, height: f32, cx: &Context<Self>) -> Div {
        let view = cx.weak_entity();
        let mode = self.mode;
        let rows = div()
            .p_3()
            .children(
                self.messages
                    .iter()
                    .enumerate()
                    .map(|(i, text)| self.row(i, text)),
            )
            .on_children_prepainted(move |bounds, window, cx| {
                let heights = if mode == Example::Comments {
                    bounds.iter().map(|b| f64::from(b.size.height)).collect()
                } else {
                    Vec::new()
                };
                let view = view.clone();
                window.defer(cx, move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        let before = this.tracker.get();
                        let offset = this.scroll.offset();
                        let viewport = f64::from(this.scroll.bounds().size.height);
                        let extent = viewport + f64::from(this.scroll.max_offset().y);
                        this.heights = heights;
                        this.tracker.resize(
                            extent,
                            viewport,
                            -std::mem::take(&mut this.removed_height),
                        );
                        if !this.tracker.get().unseen {
                            this.missed = 0;
                        }
                        if before != this.tracker.get() || this.scroll.offset() != offset {
                            cx.notify();
                        }
                    });
                });
            });
        let colors = styles::colors();
        let mut panel = div().relative().h(px(height)).w_full().child(
            div()
                .id("stick-log")
                .debug_selector(|| "stick-log".to_owned())
                .role(Role::Log)
                .aria_label(match mode {
                    Example::Build => "Build output",
                    Example::Assistant => "Conversation",
                    Example::Chat => "Thread",
                    Example::Comments => "Live chat",
                })
                .when(mode == Example::Assistant && self.playing, |log| {
                    log.aria_description("Writing")
                })
                .track_focus(&self.focus)
                .tab_stop(true)
                .bg(colors.surface_1)
                .border_2()
                .border_color(colors.surface_1)
                .focus_visible(move |style| style.border_color(colors.input_edge))
                .track_scroll(&self.scroll)
                .overflow_y_scroll()
                .size_full()
                .text_sm()
                .when(mode == Example::Build, |log| {
                    log.bg(rgb(0x1c1c1b))
                        .border_color(rgb(0x1c1c1b))
                        .font_family(MONO_FONT)
                        .text_size(px(12.))
                })
                .when(mode == Example::Chat, |log| {
                    log.border_1().border_color(colors.line).rounded_md()
                })
                .child(rows)
                .on_key_down(cx.listener(Self::keyboard))
                .on_scroll(cx.listener(|_, _, window, cx| {
                    let view = cx.weak_entity();
                    window.defer(cx, move |_, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.tracker.scrolled(-f64::from(this.scroll.offset().y));
                            if this.tracker.get().at_bottom {
                                this.missed = 0;
                            }
                            cx.notify();
                        });
                    });
                })),
        );
        let state = self.tracker.get();
        if matches!(mode, Example::Assistant | Example::Comments)
            && !state.following
            && !state.at_bottom
        {
            let label = match (mode, self.missed) {
                (Example::Assistant, _) => "Jump to latest".to_owned(),
                (_, 0) => "Back to Latest".to_owned(),
                (_, 1) => "1 New Comment".to_owned(),
                (_, n) => format!("{n} New Comments"),
            };
            panel = panel.child(
                div()
                    .absolute()
                    .left_0()
                    .bottom_3()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        styles::button(Button::new(), state.unseen)
                            .rounded_full()
                            .aria_label(label.clone())
                            .child(if mode == Example::Assistant {
                                "↓".to_owned()
                            } else {
                                label
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.now();
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    ),
            );
        }
        panel
    }

    fn composer(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let assistant = self.mode == Example::Assistant;
        let colors = styles::colors();
        styles::row()
            .p_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" && !window.default_prevented() {
                            this.send(cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }))
                    .child(
                        Input::new()
                            .value(self.typed.clone())
                            .w_full()
                            .h(px(34.))
                            .px_2()
                            .border_1()
                            .border_color(colors.input_edge)
                            .rounded_md()
                            .text_sm()
                            .name(if assistant { "question" } else { "comment" })
                            .aria_label(if assistant { "Message" } else { "Comment" })
                            .auto_complete("off")
                            .placeholder(if assistant {
                                "Ask a follow-up"
                            } else {
                                "Say something"
                            })
                            .on_value_change(move |value, _, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.typed = value.clone();
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .child(
                styles::button(Button::new(), assistant)
                    .when(assistant && self.playing, |button| button.opacity(0.65))
                    .disabled(assistant && self.playing)
                    .focusable_when_disabled(true)
                    .aria_label(if assistant { "Send" } else { "Send comment" })
                    .child(if assistant { "Send" } else { "↑" })
                    .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
            )
    }

    fn deployment(&self, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let state = self.tracker.get();
        let status = if self.playing {
            "Building"
        } else {
            "Ready in 10.8s"
        };
        let colors = styles::colors();
        let follow = Button::new()
            .aria_label("Follow Output")
            .render(move |props, _, _, _| {
                props
                    .apply(
                        styles::row()
                            .h(px(34.))
                            .px_3()
                            .border_1()
                            .border_color(colors.ink)
                            .rounded_lg()
                            .text_sm()
                            .bg(colors.surface_1)
                            .when(state.following, |button| {
                                button.bg(colors.ink).text_color(colors.paper)
                            })
                            .child("Follow Output")
                            .when(state.unseen, |button| {
                                button.child(
                                    div()
                                        .debug_selector(|| "stream-unseen".into())
                                        .size(px(6.))
                                        .bg(colors.ink)
                                        .rounded_full(),
                                )
                            }),
                    )
                    .focus_visible(styles::search_focus)
                    .aria_toggled(state.following.into())
            })
            .on_click(cx.listener(|this, _, _, cx| {
                if this.tracker.get().following {
                    this.tracker.release();
                } else {
                    this.now();
                }
                cx.notify();
            }));
        let run = styles::button(Button::new(), false)
            .aria_label("Run Again")
            .when(self.playing, |button| button.opacity(0.65))
            .disabled(self.playing)
            .focusable_when_disabled(true)
            .child("Run Again")
            .on_click(cx.listener(|this, _, _, cx| this.stream(cx)));
        div()
            .id("deployment")
            .role(Role::Group)
            .aria_label("Production build")
            .rounded_lg()
            .overflow_hidden()
            .bg(colors.surface_1)
            .child(
                styles::row()
                    .p_3()
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(112.)).child("Production").child(
                            styles::hint()
                                .id("build-status")
                                .role(Role::Status)
                                .aria_label(status)
                                .child(status),
                        ),
                    )
                    .child(follow)
                    .child(run),
            )
            .child(self.log_view(240., cx))
    }

    fn thread(&self, cx: &Context<Self>) -> Div {
        styles::stack()
            .child(
                styles::row()
                    .flex_wrap()
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Send")
                            .child("Send")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let next = this.messages.len() + 1 - this.older;
                                this.messages.push(format!("Message {next}"));
                                cx.notify();
                            })),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Load Older")
                            .child("Load Older")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tracker.prepend();
                                this.older += 5;
                                this.messages.splice(
                                    0..0,
                                    (0..5).map(|at| format!("Older {}", this.older - at)),
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Let Go")
                            .child("Let Go")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tracker.release();
                                cx.notify();
                            })),
                    ),
            )
            .child(self.log_view(192., cx))
    }
}

impl Render for Stream {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(480.);
        let colors = styles::colors();
        let surface = div()
            .w_full()
            .bg(colors.surface_1)
            .rounded_lg()
            .border_1()
            .border_color(colors.line_faint)
            .overflow_hidden();
        let content = match self.mode {
            Example::Chat => self.thread(cx).id("thread"),
            Example::Build => self.deployment(cx),
            Example::Assistant => surface
                .id("assistant")
                .child(self.log_view(268., cx))
                .child(self.composer(cx)),
            Example::Comments => surface
                .id("livestream")
                .role(Role::Group)
                .aria_label("Sourdough at Home, live stream")
                .flex()
                .when(narrow, |layout| layout.flex_col())
                .child(video::panel(self.playing, narrow, cx))
                .child(
                    div()
                        .when(narrow, |side| side.w_full())
                        .when(!narrow, |side| side.w(px(224.)).flex_none())
                        .child(self.log_view(if narrow { 190. } else { 270. }, cx))
                        .child(self.composer(cx)),
                ),
        };
        div()
            .id("stick-stream")
            .debug_selector(|| "stick-stream".to_owned())
            .child(content)
    }
}

pub(crate) fn open(mode: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let scroll = ScrollHandle::new();
        let mut tracker = create_stick_to_bottom(StickToBottomOptions {
            initial: mode != Example::Chat,
            threshold: if mode == Example::Chat {
                48.
            } else {
                StickToBottomOptions::default().threshold
            },
            on_change: (mode == Example::Chat).then(|| {
                Rc::new(|state: gpui_ui_sdk::lists::StickToBottomState| {
                    log(format!(
                        "{}{}{}",
                        if state.following {
                            "Following"
                        } else {
                            "Not following"
                        },
                        if state.at_bottom { ", at the end" } else { "" },
                        if state.unseen { ", new below" } else { "" }
                    ));
                }) as Rc<dyn Fn(gpui_ui_sdk::lists::StickToBottomState)>
            }),
        });
        tracker.connect(Some(scroll.clone()));
        let messages = match mode {
            Example::Assistant => data::THREAD.map(str::to_owned).into(),
            Example::Chat => (1..=12).map(|index| format!("Message {index}")).collect(),
            Example::Build => data::build_lines(),
            Example::Comments => (0..10).map(data::remark).collect(),
        };
        Stream {
            mode,
            tracker,
            scroll,
            focus: cx.focus_handle().tab_stop(true),
            task: None,
            messages,
            typed: if mode == Example::Assistant {
                data::PROMPT.into()
            } else {
                SharedString::default()
            },
            missed: 0,
            older: 0,
            next: if mode == Example::Comments { 10 } else { 0 },
            removed_height: 0.,
            heights: Vec::new(),
            playing: false,
        }
    })
}
