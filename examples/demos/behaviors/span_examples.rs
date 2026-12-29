// Adapted from UI SDK's Create Spans examples (Apache-2.0).
use std::{cell::Cell, collections::HashMap, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, FocusHandle, MouseButton, Pixels, Point, Render,
    Role, ScrollHandle, SharedString, Subscription, Task, Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{
        Span, SpanAction, SpanAxis, SpanCommit, SpanEdge, SpanLane, SpanPatch, SpanTrack, Spans,
        SpansMessageKind, SpansOptions, create_spans, is_span_free, spans_message, stack_spans,
    },
    kernel::InputEvent,
    platform::{AnnounceOptions, announce},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Example {
    Rooms,
    Calendar,
    Week,
    Edit,
    Roadmap,
    Video,
}

#[derive(Clone)]
struct Entry {
    title: &'static str,
    locked: bool,
}

type Initial = (&'static str, &'static str, f64, f64, &'static str, bool);

impl Example {
    fn name(self) -> &'static str {
        match self {
            Self::Rooms => "Room bookings",
            Self::Calendar => "Calendar",
            Self::Week => "Week",
            Self::Edit => "Edit bookings",
            Self::Roadmap => "Roadmap",
            Self::Video => "Video timeline",
        }
    }
    fn tracks(self) -> &'static [&'static str] {
        match self {
            Self::Rooms => &["Atlas", "Birch"],
            Self::Calendar => &["Mon", "Tue", "Wed", "Thu", "Fri"],
            Self::Week => &["Mon", "Tue", "Wed"],
            Self::Edit => &["Atlas"],
            Self::Roadmap => &["Design", "Web", "Mobile"],
            Self::Video => &["Video", "Music", "Titles"],
        }
    }
    fn axis(self) -> SpanAxis {
        if matches!(self, Self::Calendar | Self::Week) {
            SpanAxis::Vertical
        } else {
            SpanAxis::Horizontal
        }
    }
    fn limits(self) -> (f64, f64, f64) {
        match self {
            Self::Rooms | Self::Calendar | Self::Edit => (540., 1020., 30.),
            Self::Week => (480., 840., 30.),
            Self::Roadmap => (0., 8., 1.),
            Self::Video => (0., 30., 1.),
        }
    }
    fn row_height(self) -> Pixels {
        px(match self {
            Self::Week => 360.,
            Self::Calendar => 320.,
            Self::Roadmap | Self::Video => 44.,
            Self::Rooms | Self::Edit => 40.,
        })
    }

    fn label_width(self) -> Pixels {
        px(match self {
            Self::Edit => 0.,
            Self::Calendar => 40.,
            Self::Roadmap | Self::Video => 44.,
            Self::Rooms | Self::Week => 40.,
        })
    }

    fn grid_lines(self) -> usize {
        match self {
            Self::Video | Self::Week => 6,
            _ => 8,
        }
    }

    fn edges(self) -> (bool, bool) {
        match self {
            Self::Edit => (false, false),
            Self::Rooms | Self::Calendar => (false, true),
            Self::Week | Self::Roadmap | Self::Video => (true, true),
        }
    }

    fn ticks(self) -> Vec<String> {
        match self {
            Self::Rooms | Self::Edit => ["9:00", "13:00", "17:00"].map(str::to_owned).into(),
            Self::Calendar => (9..17).map(|hour| format!("{hour}:00")).collect(),
            Self::Week => (8..14).map(|hour| format!("{hour}:00")).collect(),
            Self::Roadmap => (1..8)
                .step_by(2)
                .map(|week| format!("Week {week}"))
                .collect(),
            Self::Video => ["0:00", "0:10", "0:20"].map(str::to_owned).into(),
        }
    }
    fn initial(self) -> &'static [Initial] {
        match self {
            Self::Rooms => &[
                ("standup", "Atlas", 570., 660., "Standup", false),
                ("review", "Birch", 780., 900., "Review", false),
            ],
            Self::Calendar => &[
                ("standup", "Mon", 540., 600., "Standup", false),
                ("design", "Tue", 570., 660., "Design", false),
                ("lunch", "Tue", 720., 780., "Lunch", false),
                ("review", "Wed", 840., 960., "Review", false),
                ("focus", "Thu", 600., 780., "Focus", false),
                ("demo", "Fri", 900., 960., "Demo", false),
            ],
            Self::Week => &[
                ("gym", "Mon", 540., 600., "Gym", false),
                ("call", "Mon", 570., 660., "Call", false),
                ("lunch", "Tue", 720., 780., "Lunch", false),
            ],
            Self::Edit => &[
                ("standup", "Atlas", 570., 660., "Standup", false),
                ("board", "Atlas", 840., 960., "Board meeting", true),
            ],
            Self::Roadmap => &[
                ("research", "Design", 0., 2., "Audit", false),
                ("mockups", "Design", 2., 5., "Mockups", false),
                ("checkout", "Web", 3., 7., "New checkout", false),
                ("widgets", "Mobile", 1., 4., "Widgets", false),
                ("beta", "Mobile", 5., 8., "Beta", false),
            ],
            Self::Video => &[
                ("logo", "Video", 0., 4., "Logo", true),
                ("intro", "Video", 4., 14., "Intro", false),
                ("demo", "Video", 14., 30., "Demo", false),
                ("theme", "Music", 0., 22., "Theme", false),
                ("name", "Titles", 5., 11., "Name", false),
                ("outro", "Titles", 24., 30., "End", false),
            ],
        }
    }

    fn description(self, span: &Span<Entry>) -> String {
        let title = span.data.title;
        if self == Self::Roadmap {
            format!(
                "{title}, {}, week {} to week {}",
                span.track,
                span.start as i32 + 1,
                span.end
            )
        } else if self == Self::Video {
            format!(
                "{title}, 0:{:02} to 0:{:02}",
                span.start as i32, span.end as i32
            )
        } else if self == Self::Edit {
            format!("{title}, {} to {}", clock(span.start), clock(span.end))
        } else if self == Self::Rooms {
            format!(
                "{title}, {}, {} to {}",
                span.track,
                clock(span.start),
                clock(span.end)
            )
        } else {
            format!(
                "{title}, {} {} to {}",
                span.track,
                clock(span.start),
                clock(span.end)
            )
        }
    }
}

fn clock(value: f64) -> String {
    let minute = value as i32;
    format!("{}:{:02}", minute / 60, minute % 60)
}

fn log_bookings(spans: &[Span<Entry>]) {
    crate::shared::log(
        spans
            .iter()
            .map(|span| {
                format!(
                    "{} {}–{}",
                    span.data.title,
                    clock(span.start),
                    clock(span.end)
                )
            })
            .collect::<Vec<_>>()
            .join(" · "),
    );
}

fn span(
    id: &str,
    track: &str,
    start: f64,
    end: f64,
    title: &'static str,
    locked: bool,
) -> Span<Entry> {
    Span {
        id: id.to_owned().into(),
        track: track.to_owned().into(),
        start,
        end,
        data: Entry { title, locked },
    }
}

struct Track {
    example: Example,
    spans: Spans<Entry>,
    bounds: Vec<Rc<Cell<Bounds<Pixels>>>>,
    focus: HashMap<SharedString, FocusHandle>,
    board_focus: FocusHandle,
    viewport: ScrollHandle,
    pointer: Option<Point<Pixels>>,
    scroll_task: Option<Task<()>>,
    activation: Option<Subscription>,
    next: usize,
    hover: Option<(SharedString, f64)>,
}

impl Track {
    fn tracks(&self) -> Vec<SpanTrack> {
        self.example
            .tracks()
            .iter()
            .zip(&self.bounds)
            .map(|(&key, bounds)| SpanTrack {
                id: key.into(),
                bounds: bounds.get(),
            })
            .collect()
    }

    fn start(
        &mut self,
        track: &str,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tracks = self.tracks();
        let Some(track_bounds) = tracks
            .iter()
            .find(|candidate| candidate.id.as_ref() == track)
        else {
            return;
        };
        let bounds = track_bounds.bounds;
        let vertical = self.example.axis() == SpanAxis::Vertical;
        let (offset, extent, across, breadth) = if vertical {
            (
                f64::from(event.position.y - bounds.top()),
                f64::from(bounds.size.height),
                f64::from(event.position.x - bounds.left()),
                f64::from(bounds.size.width),
            )
        } else {
            (
                f64::from(event.position.x - bounds.left()),
                f64::from(bounds.size.width),
                f64::from(event.position.y - bounds.top()),
                f64::from(bounds.size.height),
            )
        };
        if extent <= 0. || breadth <= 0. || self.spans.pointer_held() {
            return;
        }
        let spans = self
            .spans
            .spans_on(track)
            .map(std::borrow::Cow::into_owned)
            .collect::<Vec<_>>();
        let stacked = self.stacked(&spans);
        let (start_edge, end_edge) = self.example.edges();
        let hit = spans.iter().rev().find_map(|span| {
            let style = self.spans.span_style(span, stacked.get(&span.id).copied());
            let start = style.start * extent;
            let end = start + style.size * extent;
            let near = style.across * breadth;
            let far = near + style.breadth * breadth;
            ((start..end).contains(&offset) && (near..far).contains(&across)).then(|| {
                let edge = if !span.data.locked && start_edge && offset - start < 6. {
                    Some(SpanEdge::Start)
                } else if !span.data.locked && end_edge && end - offset < 6. {
                    Some(SpanEdge::End)
                } else {
                    None
                };
                (span.id.clone(), edge)
            })
        });
        if let Some((id, edge)) = hit {
            if let Some(focus) = self.focus.get(&id) {
                focus.focus(window, cx);
            }
            self.spans
                .span_pointerdown(&tracks, &id, edge, event.position);
        } else {
            self.spans.track_pointerdown(
                &tracks,
                track,
                event.position,
                InputEvent::MouseDown(event.clone()),
            );
            if self.spans.pointer_held() {
                self.board_focus.focus(window, cx);
            }
        }
        self.pointer = Some(event.position);
        if self.example == Example::Week && self.spans.pointer_held() {
            let clock = cx.background_executor().clone();
            self.scroll_task = Some(cx.spawn(async move |owner, cx| {
                loop {
                    clock.timer(Duration::from_millis(16)).await;
                    let result = owner.update(cx, |editor: &mut Track, cx| editor.edge_scroll(cx));
                    if !matches!(result, Ok(true)) {
                        break;
                    }
                }
            }));
        }
    }

    fn edge_scroll(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pointer) = self.pointer.filter(|_| self.spans.pointer_held()) else {
            return false;
        };
        let bounds = self.viewport.bounds();
        let delta = if pointer.y < bounds.top() + px(32.) {
            px(6.)
        } else if pointer.y > bounds.bottom() - px(32.) {
            px(-6.)
        } else {
            px(0.)
        };
        if delta != px(0.) {
            let mut offset = self.viewport.offset();
            let next = (offset.y + delta).clamp(-self.viewport.max_offset().y, px(0.));
            if next != offset.y {
                let previous = offset.y;
                offset.y = next;
                self.viewport.set_offset(offset);
                let mut tracks = self.tracks();
                for track in &mut tracks {
                    track.bounds.origin.y += next - previous;
                }
                self.spans.pointer_move(&tracks, pointer, None);
                cx.notify();
            }
        }
        true
    }

    fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.spans.cancel() {
            return false;
        }
        self.pointer = None;
        self.scroll_task = None;
        if let Some(message) = self.spans.take_announcement() {
            announce(message, AnnounceOptions::default(), cx);
        }
        cx.notify();
        true
    }

    fn finish(&mut self, event: InputEvent, cx: &mut Context<Self>) {
        self.pointer = None;
        self.scroll_task = None;
        self.spans.pointer_up(event);
        if let Some(message) = self.spans.take_announcement() {
            announce(message, AnnounceOptions::default(), cx);
        }
        cx.notify();
    }

    fn action(&mut self, label: &str, cx: &mut Context<Self>) {
        let standup = self
            .spans
            .value()
            .iter()
            .find(|span| span.id.as_ref() == "standup")
            .cloned();
        match (label, standup) {
            ("Later", Some(standup)) => self.spans.update(
                "standup",
                SpanPatch {
                    start: Some(standup.start + 30.),
                    end: Some(standup.end + 30.),
                    ..Default::default()
                },
            ),
            ("Longer", Some(standup)) => self.spans.update(
                "standup",
                SpanPatch {
                    end: Some(standup.end + 30.),
                    ..Default::default()
                },
            ),
            ("Delete", _) => self.spans.remove("standup"),
            ("Book Noon", _) => {
                self.next += 1;
                let noon = span(
                    &format!("lunch-{}", self.next),
                    "Atlas",
                    720.,
                    780.,
                    "Lunch",
                    false,
                );
                let mut spans = self.spans.value().to_vec();
                if is_span_free(&spans, &noon) {
                    crate::shared::log("Booked noon");
                    spans.push(noon);
                    log_bookings(&spans);
                    self.spans.set_value(spans);
                } else {
                    crate::shared::log("Noon is taken");
                }
                false
            }
            _ => false,
        };
        if let Some(message) = self.spans.take_announcement() {
            announce(message, AnnounceOptions::default(), cx);
        }
        cx.notify();
    }

    fn stacked(&self, spans: &[Span<Entry>]) -> HashMap<SharedString, SpanLane> {
        if matches!(self.example, Example::Calendar | Example::Week) {
            stack_spans(spans)
        } else {
            HashMap::new()
        }
    }

    fn lane(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = crate::shared::styles::colors();
        let example = self.example;
        let key = example.tracks()[index];
        let vertical = example.axis() == SpanAxis::Vertical;
        let bounds = self.bounds[index].clone();
        let owner = cx.weak_entity();
        let spans = self
            .spans
            .spans_on(key)
            .map(std::borrow::Cow::into_owned)
            .collect::<Vec<_>>();
        let stacked = self.stacked(&spans);
        let extent = if vertical {
            bounds.get().size.height
        } else {
            bounds.get().size.width
        };
        let across = if vertical {
            bounds.get().size.width
        } else {
            bounds.get().size.height
        };
        let mut children = Vec::new();
        for index in 1..example.grid_lines() {
            let offset = extent * index as f32 / example.grid_lines() as f32;
            let line = div().absolute().bg(colors.line);
            children.push(
                if vertical {
                    line.top(offset).left_0().w_full().h(px(1.))
                } else {
                    line.left(offset).top_0().h_full().w(px(1.))
                }
                .into_any_element(),
            );
        }
        for span in &spans {
            let style = self.spans.span_style(span, stacked.get(&span.id).copied());
            let handle = self
                .focus
                .entry(span.id.clone())
                .or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone();
            let id = span.id.clone();
            let action = self.spans.action(&id);
            let label = if example == Example::Video && action == Some(SpanAction::Resize) {
                format!("{}s", span.end - span.start)
            } else if example == Example::Week && action.is_some() {
                format!(
                    "{} {}–{}",
                    span.data.title,
                    clock(span.start),
                    clock(span.end)
                )
            } else {
                span.data.title.to_owned()
            };
            let start = extent * style.start as f32;
            let size = extent * style.size as f32;
            let offset = across * style.across as f32;
            let width = across * style.breadth as f32;
            let node = div()
                .id(span.id.clone())
                .role(Role::Button)
                .aria_label(example.description(span))
                .debug_selector({
                    let id = id.clone();
                    move || id.to_string()
                })
                .track_focus(&handle)
                .absolute()
                .rounded_sm()
                .border_1()
                .border_color(colors.line)
                .bg(if action.is_some() {
                    colors.paper
                } else {
                    colors.surface_2
                })
                .overflow_hidden()
                .text_size(px(
                    if (vertical && width < px(70.)) || (!vertical && size < px(90.)) {
                        10.
                    } else {
                        12.
                    },
                ))
                .line_height(px(14.))
                .px(px(2.))
                .flex()
                .when(vertical, |node| node.flex_col())
                .when(!vertical, |node| node.items_center())
                .cursor(if span.data.locked {
                    CursorStyle::Arrow
                } else if action.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .when(
                    example == Example::Video && span.data.locked && size >= px(50.),
                    |node| {
                        node.gap_1().child(
                            div()
                                .relative()
                                .w(px(9.))
                                .h(px(10.))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(2.))
                                        .top_0()
                                        .w(px(5.))
                                        .h(px(6.))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(colors.muted),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .bottom_0()
                                        .w_full()
                                        .h(px(6.))
                                        .rounded_sm()
                                        .bg(colors.muted),
                                ),
                        )
                    },
                )
                .child(label)
                .when(example == Example::Calendar && width >= px(72.), |node| {
                    node.child(
                        div()
                            .text_color(colors.muted)
                            .text_size(px(10.))
                            .child(format!("{}–{}", clock(span.start), clock(span.end))),
                    )
                })
                .when(span.data.locked, |node| {
                    node.text_color(colors.muted)
                        .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                })
                .focus_visible(move |style| style.border_color(colors.ink))
                .on_key_down(
                    cx.listener(move |view, event: &gpui::KeyDownEvent, window, cx| {
                        let tracks = view
                            .tracks()
                            .into_iter()
                            .map(|track| track.id)
                            .collect::<Vec<_>>();
                        if view.spans.keydown(&id, &tracks, event) {
                            window.prevent_default();
                            if let Some(message) = view.spans.take_announcement() {
                                announce(message, AnnounceOptions::default(), cx);
                            }
                            cx.notify();
                        }
                    }),
                );
            let (start_edge, end_edge) = example.edges();
            let edge = |start: bool| {
                let rule = div().absolute();
                if vertical {
                    rule.left_0()
                        .w_full()
                        .h(px(6.))
                        .cursor(CursorStyle::ResizeUpDown)
                        .when(start, |line| line.top_0())
                        .when(!start, |line| line.bottom_0())
                } else {
                    rule.top_0()
                        .h_full()
                        .w(px(6.))
                        .cursor(CursorStyle::ResizeLeftRight)
                        .when(start, |line| line.left_0().border_r_1())
                        .when(!start, |line| line.right_0().border_l_1())
                        .border_color(colors.line)
                }
            };
            let node = node
                .when(start_edge && !span.data.locked, |node| {
                    node.child(edge(true))
                })
                .when(end_edge && !span.data.locked, |node| {
                    node.child(edge(false))
                });
            children.push(
                if vertical {
                    node.left(offset).top(start).w(width).h(size)
                } else {
                    node.left(start).top_0().h_full().w(size)
                }
                .into_any_element(),
            );
        }
        div()
            .id(("spans-lane", index))
            .role(Role::Group)
            .aria_label(key)
            .debug_selector(move || {
                if index == 0 {
                    "spans-track".into()
                } else {
                    key.into()
                }
            })
            .relative()
            .bg(colors.paper)
            .rounded_sm()
            .flex_1()
            .min_w_0()
            .h(example.row_height())
            .child(
                canvas(
                    move |measured, window, _| {
                        if bounds.replace(measured).size != measured.size {
                            window.on_next_frame(move |_, cx| {
                                let _ = owner.update(cx, |_, cx| cx.notify());
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(children)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event, window, cx| {
                    view.start(key, event, window, cx);
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}

impl Render for Track {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() {
                    view.cancel(cx);
                }
            }));
        }
        let example = self.example;
        let vertical = example.axis() == SpanAxis::Vertical;
        let colors = crate::shared::styles::colors();
        let label = |key: &str| {
            div()
                .w(example.label_width())
                .flex_shrink_0()
                .text_color(colors.muted)
                .text_xs()
                .child(key.to_owned())
        };
        let ruler = div()
            .flex()
            .text_xs()
            .text_color(colors.muted)
            .when(vertical, |ruler| {
                ruler
                    .flex_col()
                    .w(example.label_width())
                    .flex_shrink_0()
                    .text_right()
                    .whitespace_nowrap()
                    .pr_1()
            })
            .when(!vertical, |ruler| ruler.flex_1().justify_between())
            .children(example.ticks().into_iter().map(|tick| {
                div()
                    .when(vertical, |mark| {
                        mark.h(px(if example == Example::Week { 60. } else { 40. }))
                            .pt(px(2.))
                    })
                    .when(
                        matches!(example, Example::Roadmap | Example::Video),
                        |mark| mark.flex_1(),
                    )
                    .child(tick)
            }));
        let (horizontal, vertical_content) = if !vertical {
            let row = |key: &str| {
                div()
                    .flex()
                    .items_center()
                    .when(example != Example::Edit, |row| {
                        row.gap_2().child(label(key))
                    })
            };
            (
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(row("").child(ruler))
                        .children(
                            example
                                .tracks()
                                .iter()
                                .enumerate()
                                .map(|(index, key)| row(key).child(self.lane(index, cx))),
                        ),
                ),
                None,
            )
        } else {
            // Keep the day headings fixed while the week ruler and tracks scroll.
            let heading = div()
                .flex()
                .child(label(""))
                .children(example.tracks().iter().map(|key| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(colors.muted)
                        .pl_1()
                        .child(*key)
                }));
            let lanes = div()
                .flex()
                .child(ruler)
                .children((0..example.tracks().len()).map(|index| self.lane(index, cx)));
            (
                None,
                Some(
                    div().flex().flex_col().gap_2().child(heading).child(
                        div()
                            .id("spans-scroll")
                            .when(example == Example::Week, |group| {
                                group
                                    .h(px(176.))
                                    .track_scroll(&self.viewport)
                                    .overflow_y_scroll()
                            })
                            .child(lanes),
                    ),
                ),
            )
        };
        let release = |view: &mut Self,
                       event: &gpui::MouseUpEvent,
                       _: &mut Window,
                       cx: &mut Context<Self>| {
            view.finish(InputEvent::MouseUp(event.clone()), cx)
        };
        let tracks = div()
            .id("spans-board")
            .role(Role::Group)
            .aria_label(example.name())
            .track_focus(&self.board_focus)
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && view.cancel(cx) {
                    window.prevent_default();
                }
            }))
            .w_full()
            .children(horizontal)
            .children(vertical_content)
            .on_mouse_move(cx.listener(|view, event: &gpui::MouseMoveEvent, _, cx| {
                let tracks = view.tracks();
                if view.example == Example::Week {
                    let hover = tracks
                        .iter()
                        .find(|track| track.bounds.contains(&event.position))
                        .map(|track| {
                            (
                                track.id.clone(),
                                view.spans.value_at(&tracks, &track.id, event.position),
                            )
                        });
                    if hover != view.hover {
                        if let Some((track, value)) = &hover {
                            crate::shared::log(format!("Pointer at {track} {}", clock(*value)));
                        }
                        view.hover = hover;
                    }
                }
                if event.pressed_button == Some(MouseButton::Left) && view.spans.pointer_held() {
                    view.pointer = Some(event.position);
                    view.spans.pointer_move(
                        &tracks,
                        event.position,
                        InputEvent::MouseMove(event.clone()),
                    );
                    cx.notify();
                } else if view.spans.pointer_held() {
                    view.finish(InputEvent::MouseMove(event.clone()), cx);
                }
            }))
            .on_hover(cx.listener(|view, hovered: &bool, _, _| {
                if !*hovered {
                    view.hover = None;
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .when(example == Example::Edit, |root| {
                root.child(div().flex().justify_center().flex_wrap().gap_1().children(
                    ["Later", "Longer", "Delete", "Book Noon"].map(|label| {
                        crate::shared::styles::button(Button::new(), false)
                            .child(label)
                            .on_click(cx.listener(move |view, _, _, cx| view.action(label, cx)))
                    }),
                ))
            })
            .child(tracks)
    }
}

pub(super) fn track(window: &mut Window, cx: &mut App, example: Example) -> impl IntoElement {
    window.use_keyed_state(example.name(), cx, |_, cx| {
        let ids = Cell::new(0);
        let (min, max, step) = example.limits();
        let spans = example
            .initial()
            .iter()
            .map(|&(id, track, start, end, title, locked)| {
                span(id, track, start, end, title, locked)
            })
            .collect();
        let create = (!matches!(example, Example::Video | Example::Edit)).then(|| {
            Box::new(move |span: Span<()>| {
                let id = ids.get() + 1;
                ids.set(id);
                let title = match example {
                    Example::Calendar => "New event",
                    Example::Week => "New",
                    Example::Roadmap => "New phase",
                    _ => "New",
                };
                Some(Span {
                    id: format!("range-{id}").into(),
                    track: span.track,
                    start: span.start,
                    end: span.end,
                    data: Entry {
                        title,
                        locked: false,
                    },
                })
            }) as _
        });
        Track {
            example,
            spans: create_spans(
                spans,
                SpansOptions {
                    min,
                    max,
                    step,
                    create,
                    axis: example.axis(),
                    size: matches!(example, Example::Calendar | Example::Week).then_some(60.),
                    min_size: match example {
                        Example::Week => Some(60.),
                        Example::Video => Some(2.),
                        _ => None,
                    },
                    max_size: (example == Example::Week).then_some(180.),
                    tracks: Some(
                        example
                            .tracks()
                            .iter()
                            .map(|track| (*track).into())
                            .collect(),
                    ),
                    overlap: matches!(example, Example::Calendar | Example::Week),
                    disabled: Some(Box::new(|span| span.data.locked)),
                    label: Some(Box::new(move |span| example.description(span))),
                    set: (example == Example::Edit).then(|| {
                        Box::new(|spans: &[Span<Entry>], _: &_| {
                            log_bookings(spans);
                            SpanCommit::Apply
                        }) as _
                    }),
                    message: match example {
                        Example::Edit => Some(Box::new(|message| {
                            if message.r#type == SpansMessageKind::Change(SpanAction::Delete) {
                                format!("{} is cancelled.", message.span.data.title)
                            } else {
                                spans_message(message)
                            }
                        })),
                        Example::Video => Some(Box::new(|message| {
                            if message.r#type == SpansMessageKind::Change(SpanAction::Resize) {
                                format!(
                                    "{} is {} seconds long.",
                                    message.span.data.title,
                                    message.span.end - message.span.start
                                )
                            } else {
                                spans_message(message)
                            }
                        })),
                        _ => None,
                    },
                    ..Default::default()
                },
            ),
            bounds: example.tracks().iter().map(|_| Rc::default()).collect(),
            focus: HashMap::new(),
            board_focus: cx.focus_handle(),
            viewport: ScrollHandle::new(),
            pointer: None,
            scroll_task: None,
            activation: None,
            next: 0,
            hover: None,
        }
    })
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, TestAppContext, point, px};
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn drawing_a_span_commits_to_the_mounted_track(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/spans", cx);
        settle(view);
        let from = view.debug_bounds("spans-track").unwrap().center();
        let to = from + point(px(55.), px(0.));
        view.simulate_mouse_down(from, MouseButton::Left, Default::default());
        view.simulate_mouse_move(to, MouseButton::Left, Default::default());
        view.run_until_parked();
        let draft = view.debug_bounds("range-1").unwrap();
        view.simulate_mouse_up(to, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert_eq!(view.debug_bounds("range-1"), Some(draft));
    }

    #[gpui::test]
    fn escape_cancels_a_draw_on_empty_space(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/spans", cx);
        settle(view);
        let from = view.debug_bounds("spans-track").unwrap().center();
        let to = from + point(px(55.), px(0.));
        view.simulate_mouse_down(from, MouseButton::Left, Default::default());
        view.simulate_mouse_move(to, MouseButton::Left, Default::default());
        settle(view);
        assert!(view.debug_bounds("range-1").is_some());
        crate::tests::press("escape", view);
        view.simulate_mouse_up(to, MouseButton::Left, Default::default());
        settle(view);
        assert!(view.debug_bounds("range-1").is_none());
    }

    #[gpui::test]
    fn week_moves_the_clicked_stack_lane(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/spans-week", cx);
        settle(view);
        let gym = view.debug_bounds("gym").unwrap();
        let call = view.debug_bounds("call").unwrap();
        assert!(gym.right() <= call.left() || call.right() <= gym.left());

        let from = point(gym.center().x, gym.bottom() - px(12.));
        assert!(from.y > call.top() && from.y < call.bottom());
        let to = from - point(px(0.), px(30.));
        view.simulate_mouse_down(from, MouseButton::Left, Default::default());
        view.simulate_mouse_move(to, MouseButton::Left, Default::default());
        view.simulate_mouse_up(to, MouseButton::Left, Default::default());
        settle(view);
        assert_eq!(view.debug_bounds("gym").unwrap().top(), gym.top() - px(30.));
        assert_eq!(view.debug_bounds("call").unwrap().top(), call.top());
    }
}
