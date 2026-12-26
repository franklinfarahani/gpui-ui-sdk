// Adapted from UI SDK's Create Spans examples (Apache-2.0).
use std::{cell::Cell, collections::HashMap, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, MouseButton, Pixels, Point, Render, Role,
    ScrollHandle, SharedString, Subscription, Task, Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{
        Span, SpanAction, SpanAxis, SpanEdge, SpanLane, SpanPatch, SpanTrack, Spans, SpansOptions,
        create_spans, is_span_free, stack_spans,
    },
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
                "{title}, week {} to week {}",
                span.start as i32 + 1,
                span.end
            )
        } else if self == Self::Video {
            format!(
                "{title}, 0:{:02} to 0:{:02}",
                span.start as i32, span.end as i32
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
    viewport: ScrollHandle,
    pointer: Option<Point<Pixels>>,
    scroll_task: Option<Task<()>>,
    activation: Option<Subscription>,
    next: usize,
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
        let (offset, extent) = if vertical {
            (
                f64::from(event.position.y - bounds.top()),
                f64::from(bounds.size.height),
            )
        } else {
            (
                f64::from(event.position.x - bounds.left()),
                f64::from(bounds.size.width),
            )
        };
        let hit = self
            .spans
            .spans_on(track)
            .filter_map(|span| {
                let style = self.spans.span_style(span, None);
                let start = style.start * extent;
                let end = start + style.size * extent;
                (start..=end).contains(&offset).then(|| {
                    let edge = if offset - start < 6. {
                        Some(SpanEdge::Start)
                    } else if end - offset < 6. {
                        Some(SpanEdge::End)
                    } else {
                        None
                    };
                    (span.id.clone(), edge)
                })
            })
            .last();
        if let Some((id, edge)) = hit {
            if let Some(focus) = self.focus.get(&id) {
                focus.focus(window, cx);
            }
            self.spans
                .span_pointerdown(&tracks, &id, edge, event.position);
        } else {
            self.spans.track_pointerdown(&tracks, track, event.position);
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
        let delta = if pointer.y < bounds.top() + px(18.) {
            px(6.)
        } else if pointer.y > bounds.bottom() - px(18.) {
            px(-6.)
        } else {
            px(0.)
        };
        if delta != px(0.) {
            let mut offset = self.viewport.offset();
            let next = (offset.y + delta).clamp(-self.viewport.max_offset().y, px(0.));
            if next != offset.y {
                offset.y = next;
                self.viewport.set_offset(offset);
                let tracks = self.tracks();
                self.spans.pointer_move(&tracks, pointer);
                cx.notify();
            }
        }
        true
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        self.pointer = None;
        self.scroll_task = None;
        if self.spans.pointer_up() {
            crate::shared::log(format!("Committed {} ranges", self.spans.spans().len()));
        }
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
            ("Later", Some(standup)) => {
                self.spans.update(
                    "standup",
                    SpanPatch {
                        start: Some(standup.start + 30.),
                        end: Some(standup.end + 30.),
                        ..Default::default()
                    },
                );
            }
            ("Longer", Some(standup)) => {
                self.spans.update(
                    "standup",
                    SpanPatch {
                        end: Some(standup.end + 30.),
                        ..Default::default()
                    },
                );
            }
            ("Delete", _) => {
                self.spans.remove("standup");
            }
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
                    spans.push(noon);
                    self.spans.set_value(spans);
                    crate::shared::log("Booked noon");
                } else {
                    crate::shared::log("Noon is taken");
                }
            }
            _ => {}
        }
        if let Some(message) = self.spans.take_announcement() {
            announce(message, AnnounceOptions::default(), cx);
        }
        cx.notify();
    }

    fn lane(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = crate::shared::styles::colors();
        let example = self.example;
        let key = example.tracks()[index];
        let vertical = example.axis() == SpanAxis::Vertical;
        let bounds = self.bounds[index].clone();
        let spans = self.spans.spans_on(key).cloned().collect::<Vec<_>>();
        let stacked = if example == Example::Week {
            stack_spans(&spans)
        } else {
            HashMap::<SharedString, SpanLane>::new()
        };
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
        for span in &spans {
            let style = self.spans.span_style(span, stacked.get(&span.id).copied());
            let handle = self
                .focus
                .entry(span.id.clone())
                .or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone();
            let id = span.id.clone();
            let label = if example == Example::Video
                && self.spans.action(&id) == Some(SpanAction::Resize)
            {
                format!("{}s", span.end - span.start)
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
                .bg(colors.paper)
                .overflow_hidden()
                .text_xs()
                .px_1()
                .child(label)
                .when(span.data.locked, |node| node.text_color(colors.muted))
                .focus_visible(move |style| style.border_color(colors.ink))
                .on_key_down(
                    cx.listener(move |view, event: &gpui::KeyDownEvent, window, cx| {
                        let tracks = view
                            .tracks()
                            .into_iter()
                            .map(|track| track.id)
                            .collect::<Vec<_>>();
                        if view.spans.keydown(&id, &tracks, &event.keystroke)
                            || (event.keystroke.key == "escape" && view.spans.cancel())
                        {
                            window.prevent_default();
                            if let Some(message) = view.spans.take_announcement() {
                                announce(message, AnnounceOptions::default(), cx);
                            }
                            cx.notify();
                        }
                    }),
                );
            children.push(if vertical {
                node.left(offset).top(start).w(width).h(size)
            } else {
                node.left(start).top_1().h(px(28.)).w(size)
            });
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
            .bg(colors.surface_2)
            .border_1()
            .border_color(colors.line)
            .rounded_sm()
            .when(vertical, |lane| {
                lane.w(px(if example == Example::Week { 99. } else { 63. }))
                    .h(px(if example == Example::Week { 340. } else { 260. }))
            })
            .when(!vertical, |lane| lane.w_full().h(px(38.)))
            .child(
                canvas(move |measured, _, _| bounds.set(measured), |_, (), _, _| {})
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
                if !window.is_window_active() && view.spans.cancel() {
                    view.pointer = None;
                    view.scroll_task = None;
                    cx.notify();
                }
            }));
        }
        let example = self.example;
        let vertical = example.axis() == SpanAxis::Vertical;
        let lanes = example
            .tracks()
            .iter()
            .enumerate()
            .map(|(index, &key)| {
                let lane = self.lane(index, cx);
                div()
                    .flex()
                    .gap_1()
                    .when(vertical, |lane| lane.flex_col())
                    .child(
                        div()
                            .text_xs()
                            .when(!vertical, |label| label.w(px(48.)))
                            .child(key),
                    )
                    .child(lane)
            })
            .collect::<Vec<_>>();
        let ruler = div()
            .flex()
            .justify_between()
            .text_xs()
            .when(vertical, |ruler| {
                ruler
                    .flex_col()
                    .pt_4()
                    .h(px(if example == Example::Week { 340. } else { 260. }))
            })
            .children(example.ticks().into_iter().map(|label| div().child(label)));
        let release = |view: &mut Self,
                       _: &gpui::MouseUpEvent,
                       _: &mut Window,
                       cx: &mut Context<Self>| view.finish(cx);
        let tracks = div()
            .id("spans-board")
            .role(Role::Group)
            .aria_label(example.name())
            .flex()
            .gap_1()
            .w_full()
            .max_w(px(395.))
            .when(!vertical, |group| group.flex_col())
            .when(example == Example::Week, |group| {
                group
                    .h(px(208.))
                    .track_scroll(&self.viewport)
                    .overflow_y_scroll()
            })
            .child(ruler)
            .children(lanes)
            .on_mouse_move(cx.listener(|view, event: &gpui::MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    view.pointer = Some(event.position);
                    let tracks = view.tracks();
                    view.spans.pointer_move(&tracks, event.position);
                    cx.notify();
                } else if view.spans.pointer_held() {
                    view.finish(cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release));
        let summary = self
            .spans
            .spans()
            .iter()
            .map(|span| example.description(span))
            .collect::<Vec<_>>()
            .join(" · ");
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .max_w(px(395.))
            .when(example == Example::Edit, |root| {
                root.child(div().flex().gap_1().children(
                    ["Later", "Longer", "Delete", "Book Noon"].map(|label| {
                        crate::shared::styles::button(Button::new(), false)
                            .child(label)
                            .on_click(cx.listener(move |view, _, _, cx| view.action(label, cx)))
                    }),
                ))
            })
            .child(tracks)
            .when(matches!(example, Example::Rooms | Example::Edit), |root| {
                root.child(
                    div()
                        .id("spans-summary")
                        .role(Role::Status)
                        .text_sm()
                        .child(summary),
                )
            })
    }
}

pub(super) fn track(window: &mut Window, cx: &mut App, example: Example) -> impl IntoElement {
    window.use_keyed_state(example.name(), cx, |_, _| {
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
                    Example::Week => "New plan",
                    Example::Roadmap => "New phase",
                    _ => "New booking",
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
                    ..Default::default()
                },
            ),
            bounds: example.tracks().iter().map(|_| Rc::default()).collect(),
            focus: HashMap::new(),
            viewport: ScrollHandle::new(),
            pointer: None,
            scroll_task: None,
            activation: None,
            next: 0,
        }
    })
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, TestAppContext, point, px};

    #[gpui::test]
    fn drawing_a_span_commits_to_the_mounted_track(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/spans", cx);
        let from = view.debug_bounds("spans-track").unwrap().center();
        let to = from + point(px(55.), px(0.));
        view.simulate_mouse_down(from, MouseButton::Left, Default::default());
        view.simulate_mouse_move(to, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(crate::shared::LOGGED.take().is_empty());
        view.simulate_mouse_up(to, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert_eq!(crate::shared::LOGGED.take(), ["Committed 3 ranges"]);
    }
}
