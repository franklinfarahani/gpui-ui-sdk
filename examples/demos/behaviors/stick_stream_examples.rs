use crate::shared::{log, styles};
use gpui::{
    App, Context, Entity, FocusHandle, Render, ScrollHandle, SharedString, Task, Window, canvas,
    div, point, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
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

const HEIGHT: f32 = 170.;
const LINE: f32 = 23.;
const BUILD: [&str; 18] = [
    "Cloning the main branch",
    "Restored the build cache",
    "Installing packages",
    "Installed 214 packages",
    "Checking types",
    "No type errors",
    "Running 48 tests",
    "Tested /pricing",
    "Tested /blog",
    "Tested /docs",
    "48 tests passed",
    "Compiling",
    "Compiled /blog/spring-update",
    "Optimized 38 images",
    "Rendering pages",
    "Uploading 92 files",
    "Checking the new version",
    "Ready at preview.example.com",
];
const ANSWER: [&str; 13] = [
    "Pack light and split the shared gear.",
    "Bring a tent and a sleeping bag each.",
    "Pack a warm layer and rain jacket.",
    "Add spare socks and a warm hat.",
    "Share a small stove, pot and lighter.",
    "Bring simple meals that need hot water.",
    "Carry enough water between reliable sources.",
    "Bring a filter if there is a stream near camp.",
    "Pack a headlamp, first aid kit and sunscreen.",
    "Bring a paper map as a backup.",
    "Weigh each bag before leaving.",
    "Share the load by weight, not item count.",
    "Leave the campsite as you found it.",
];
const COMMENTS: [&str; 12] = [
    "Maya: Hello from the night shift!",
    "Jonas: What flour is that?",
    "Priya: Mine never rises like this",
    "Sam: Taking notes",
    "Lena: How long does it rest?",
    "Omar: Look at those bubbles",
    "Ivy: Can I bake it without a lidded pot?",
    "Maya: First time here, loving it",
    "Jonas: My starter is named Doug",
    "Priya: So that's what folding means",
    "Sam: Does it work with rye?",
    "Lena: Making this at the weekend",
];

struct Stream {
    mode: Example,
    tracker: StickToBottom,
    scroll: ScrollHandle,
    focus: FocusHandle,
    task: Option<Task<()>>,
    messages: Vec<String>,
    typed: SharedString,
    missed: usize,
    sequence: usize,
    playing: bool,
}

impl Stream {
    fn append(&mut self, text: String) {
        if !self.tracker.get().following {
            self.missed += 1;
        }
        self.messages.push(text);
    }

    fn now(&mut self) {
        self.tracker.scroll_to_bottom(ScrollBehavior::Auto);
        self.missed = 0;
    }

    fn stream(&mut self, cx: &mut Context<Self>) {
        if self.mode == Example::Comments && self.playing {
            self.task = None;
            self.playing = false;
            cx.notify();
            return;
        }
        if self.mode == Example::Build {
            self.messages.clear();
        }
        self.now();
        let mode = self.mode;
        self.playing = true;
        let length = match mode {
            Example::Assistant => ANSWER.len(),
            Example::Build => BUILD.len(),
            Example::Comments => usize::MAX,
            Example::Chat => 0,
        };
        self.task = Some(cx.spawn(async move |view, cx| {
            for index in 0..length {
                let wait = match mode {
                    Example::Build => 240,
                    Example::Assistant => 210,
                    _ => 1000,
                };
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                if view
                    .update(cx, |this, cx| {
                        let message = match mode {
                            Example::Build => BUILD[index],
                            Example::Assistant => ANSWER[index],
                            Example::Comments => COMMENTS[(this.sequence + index) % COMMENTS.len()],
                            Example::Chat => return,
                        };
                        this.append(message.to_owned());
                        if index + 1 == length {
                            this.playing = false;
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let text = std::mem::take(&mut self.typed);
        if !text.trim().is_empty() {
            self.append(format!("You: {text}"));
        } else if self.mode == Example::Chat {
            let next = self.messages.len() + 1 - self.sequence;
            self.append(format!("Message {next}"));
        }
        if self.mode == Example::Assistant {
            self.stream(cx);
        }
        cx.notify();
    }

    fn keyboard(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = -f32::from(self.scroll.offset().y);
        let target = match event.keystroke.key.as_str() {
            "end" => {
                self.now();
                None
            }
            "up" => Some(old - LINE),
            "down" => Some(old + LINE),
            "pageup" => Some(old - HEIGHT),
            "pagedown" => Some(old + HEIGHT),
            "home" => Some(0.),
            _ => return,
        };
        if let Some(target) = target {
            let end = (self.messages.len() as f32 * LINE - HEIGHT).max(0.);
            let target = target.clamp(0., end);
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
}

impl Render for Stream {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode;
        let colors = styles::colors();
        let state = self.tracker.get();
        let value = self.missed;
        let view = cx.weak_entity();
        let extent = f64::from(LINE) * self.messages.len() as f64;
        let render = div()
            .id("stick-log")
            .debug_selector(|| "stick-log".to_owned())
            .role(gpui::Role::Log)
            .aria_label(match mode {
                Example::Build => "Build output",
                Example::Assistant => "Conversation",
                Example::Chat => "Thread",
                Example::Comments => "Live chat",
            })
            .track_focus(&self.focus)
            .tab_stop(true)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .h(px(HEIGHT))
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .relative()
            .children(self.messages.iter().enumerate().map(|(index, line)| {
                let row = if mode == Example::Chat {
                    let message = SharedString::from(line.clone());
                    div()
                        .id(message.clone())
                        .debug_selector(move || format!("thread-{message}"))
                } else {
                    div().id(("stream-line", index))
                };
                row.h(px(LINE))
                    .px_1()
                    .text_sm()
                    .truncate()
                    .child(line.clone())
            }))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let owner = view.clone();
                        window.defer(cx, move |_, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                let before = this.tracker.get();
                                let offset = this.scroll.offset();
                                this.tracker
                                    .resize(extent, f64::from(bounds.size.height), 0.);
                                if before != this.tracker.get() || this.scroll.offset() != offset {
                                    cx.notify();
                                }
                            });
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .h(px(HEIGHT))
                .w(px(1.)),
            )
            .on_key_down(cx.listener(|this, event, window, cx| this.keyboard(event, window, cx)))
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
            }));
        let mut actions = styles::row();
        match mode {
            Example::Chat => {
                actions = actions
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Send")
                            .child("Send")
                            .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Load Older")
                            .child("Load Older")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tracker.prepend();
                                let older = this.sequence + 5;
                                this.messages
                                    .splice(0..0, (0..5).map(|at| format!("Older {}", older - at)));
                                this.sequence = older;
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
                    );
            }
            Example::Build | Example::Comments => {
                let run = if mode == Example::Build {
                    "Run Again"
                } else if self.playing {
                    "Pause"
                } else {
                    "Play"
                };
                actions = actions.child(
                    styles::button(Button::new(), false)
                        .aria_label(run)
                        .child(run)
                        .on_click(cx.listener(|this, _, _, cx| this.stream(cx))),
                );
            }
            Example::Assistant => {}
        }
        if mode == Example::Build || (mode != Example::Chat && !state.following) {
            let jump = if mode == Example::Build {
                if state.unseen {
                    "Follow Output · new"
                } else {
                    "Follow Output"
                }
                .to_owned()
            } else if mode == Example::Comments && value > 0 {
                format!("{value} new comments")
            } else {
                "Jump to latest".to_owned()
            };
            actions = actions.child(
                styles::button(Button::new(), state.following)
                    .aria_label(jump.clone())
                    .child(jump)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if mode == Example::Build && this.tracker.get().following {
                            this.tracker.release();
                        } else {
                            this.now();
                        }
                        cx.notify();
                    })),
            );
        }
        let mut shell = styles::stack()
            .id("stick-stream")
            .debug_selector(|| "stick-stream".to_owned())
            .child(match mode {
                Example::Assistant => "Trip assistant",
                Example::Chat => "Thread",
                Example::Build => "Production build",
                Example::Comments => "Sourdough at Home",
            })
            .child(actions)
            .child(render);
        if matches!(mode, Example::Comments | Example::Assistant) {
            let owner = cx.weak_entity();
            let label = if mode == Example::Assistant {
                "Message"
            } else {
                "Comment"
            };
            shell = shell
                .child(Field::new().child(FieldLabel::new().child(label)).child(
                    Input::new().value(self.typed.clone()).on_value_change(
                        move |value, _, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.typed = value.clone();
                                cx.notify();
                            });
                        },
                    ),
                ))
                .child(
                    styles::button(Button::new(), false)
                        .aria_label("Send")
                        .child("Send")
                        .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                )
                .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" && !this.typed.is_empty() {
                        this.send(cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }));
        }
        shell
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
            Example::Assistant => vec![
                "You: I'm taking two friends on their first overnight hike next month.".into(),
                "Assistant: Start with a clear trail, with water close to camp.".into(),
                "You: We found a loop around a lake, about fourteen kilometers.".into(),
                "Assistant: Walk the longer stretch on day one.".into(),
            ],
            Example::Chat => (1..=12).map(|index| format!("Message {index}")).collect(),
            Example::Build => BUILD.iter().map(|line| (*line).to_owned()).collect(),
            Example::Comments => COMMENTS[..8]
                .iter()
                .map(|line| (*line).to_owned())
                .collect(),
        };
        Stream {
            mode,
            tracker,
            scroll,
            focus: cx.focus_handle().tab_stop(true),
            task: None,
            messages,
            typed: SharedString::default(),
            missed: 0,
            sequence: 0,
            playing: false,
        }
    })
}
