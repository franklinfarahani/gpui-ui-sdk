use gpui::prelude::FluentBuilder;
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use web_time::Instant;

use gpui::{
    AnyElement, App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    TouchDragEvent, TouchPhase, Window,
    accesskit::{Live, Node, Role},
    canvas, div, point, px, relative, rgb,
};

use crate::direct_manipulation::{Span, SpanAxis, SpanEdge, SpanTrack, Spans, stack_spans};

/// A named track in a span editor.
#[derive(Clone, Debug)]
pub struct SpanTrackItem {
    /// Track identity used by spans and navigation.
    pub id: SharedString,
    /// Accessible name of the track.
    pub label: SharedString,
}

/// Customizes the contents of a span while keeping its movement and resize handles.
pub type SpanRenderer<T> = Rc<dyn Fn(&Span<T>, &mut Window, &mut App) -> AnyElement>;

/// An accepted span edit or a cancellation announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanAnnounced(pub String);

/// Edge scrolling relative to the bounds of a GPUI scroll container.
#[derive(Debug, Clone)]
pub struct SpanAutoScroll {
    /// Handle of the scroll container that wraps the editor.
    pub handle: ScrollHandle,
    /// Distance from an edge at which scrolling starts.
    pub edge: Pixels,
    /// Maximum distance scrolled per frame.
    pub speed: Pixels,
}

/// A GPUI range editor with focusable spans, pointer drawing and resize handles.
pub struct SpanEditor<T = ()> {
    editor: Spans<T>,
    tracks: Vec<SpanTrackItem>,
    focus: FocusHandle,
    handles: HashMap<SharedString, FocusHandle>,
    renderer: Option<SpanRenderer<T>>,
    extent: Pixels,
    track_size: Pixels,
    announcement: String,
    announcement_version: u64,
    settle: Option<gpui::Task<()>>,
    activation: Option<Subscription>,
    geometry: Rc<RefCell<Vec<SpanTrack>>>,
    auto_scroll: Option<SpanAutoScroll>,
    pointer: Option<Point<Pixels>>,
    touch: bool,
    scroll_scheduled: bool,
}

impl<T> std::fmt::Debug for SpanEditor<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpanEditor")
            .field("tracks", &self.tracks)
            .field("focus", &self.focus)
            .field("handles", &self.handles)
            .field("extent", &self.extent)
            .field("track_size", &self.track_size)
            .field("announcement", &self.announcement)
            .field("announcement_version", &self.announcement_version)
            .field("settle", &self.settle)
            .field("activation", &self.activation)
            .field("geometry", &self.geometry)
            .field("auto_scroll", &self.auto_scroll)
            .field("pointer", &self.pointer)
            .field("touch", &self.touch)
            .field("scroll_scheduled", &self.scroll_scheduled)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
enum TouchTarget {
    Track,
    Span(Option<SpanEdge>),
}

impl<T: Clone + 'static> SpanEditor<T> {
    /// Creates a view over a span engine and a list of tracks in keyboard order.
    pub fn new(editor: Spans<T>, tracks: Vec<SpanTrackItem>, cx: &mut Context<Self>) -> Self {
        Self {
            editor,
            tracks,
            focus: cx.focus_handle().tab_stop(true),
            handles: HashMap::new(),
            renderer: None,
            extent: px(320.),
            track_size: px(144.),
            announcement: String::new(),
            announcement_version: 0,
            settle: None,
            activation: None,
            geometry: Rc::default(),
            auto_scroll: None,
            pointer: None,
            touch: false,
            scroll_scheduled: false,
        }
    }

    /// Sets the track length and cross-axis size, in pixels.
    #[must_use]
    pub fn with_track_size(mut self, length: Pixels, breadth: Pixels) -> Self {
        self.extent = length;
        self.track_size = breadth;
        self
    }

    /// Enables edge scrolling in the caller's scroll container.
    #[must_use]
    pub fn with_auto_scroll(mut self, options: SpanAutoScroll) -> Self {
        self.auto_scroll = Some(options);
        self
    }

    /// Supplies a custom body for each span.
    #[must_use]
    pub fn with_renderer(mut self, renderer: SpanRenderer<T>) -> Self {
        self.renderer = Some(renderer);
        self
    }

    /// Returns the engine for reading committed and preview state.
    pub fn editor(&self) -> &Spans<T> {
        &self.editor
    }

    /// Replaces visible track definitions in keyboard order.
    pub fn set_tracks(&mut self, tracks: Vec<SpanTrackItem>, cx: &mut Context<Self>) {
        self.tracks = tracks;
        cx.notify();
    }

    /// Updates the engine from code and refreshes the view and announcement.
    pub fn edit<R>(
        &mut self,
        change: impl FnOnce(&mut Spans<T>) -> R,
        cx: &mut Context<Self>,
    ) -> R {
        let result = change(&mut self.editor);
        self.refresh(cx);
        result
    }

    /// Focuses a visible span by identity.
    pub fn focus_span(&self, id: &str, window: &mut Window, cx: &mut App) -> bool {
        if let Some(handle) = self.handles.get(id) {
            handle.focus(window, cx);
            true
        } else {
            false
        }
    }

    fn touch_target(cx: &Context<Self>, id: SharedString, target: TouchTarget) -> impl IntoElement {
        let start = cx.listener(move |this, event: &TouchDragEvent, window, cx| {
            if this.touch {
                return;
            }
            let geometry = this.geometry.borrow();
            let started = match target {
                TouchTarget::Track => {
                    this.editor
                        .track_pointerdown(&geometry, &id, event.start_position)
                }
                TouchTarget::Span(edge) => {
                    this.editor
                        .span_pointerdown(&geometry, &id, edge, event.start_position)
                }
            };
            drop(geometry);

            // A disabled span still covers the track beneath it.
            if started || matches!(target, TouchTarget::Span(_)) {
                cx.stop_propagation();
            }
            if started {
                this.touch = true;
                match target {
                    TouchTarget::Track => this.focus.focus(window, cx),
                    TouchTarget::Span(_) => {
                        this.focus_span(&id, window, cx);
                    }
                }
                window.prevent_default();
            }
        });
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.phase == TouchPhase::Started
                        && hitbox.is_hovered(window)
                        && !window.default_prevented()
                    {
                        start(event, window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn schedule_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.scroll_scheduled || self.scroll_delta().is_none() {
            return;
        }
        self.scroll_scheduled = true;
        cx.on_next_frame(window, |this, window, cx| {
            this.scroll_scheduled = false;
            if this.scroll_frame() {
                cx.notify();
                this.schedule_scroll(window, cx);
            }
        });
        window.refresh();
    }

    fn scroll_frame(&mut self) -> bool {
        let Some((pointer, offset, delta)) = self.scroll_delta() else {
            return false;
        };
        self.auto_scroll
            .as_ref()
            .unwrap()
            .handle
            .set_offset(offset + delta);
        let mut tracks = self.geometry.borrow_mut();
        for track in tracks.iter_mut() {
            track.bounds.origin += delta;
        }
        self.editor.pointer_move(&tracks, pointer);
        true
    }

    fn scroll_delta(&self) -> Option<(Point<Pixels>, Point<Pixels>, Point<Pixels>)> {
        let options = self.auto_scroll.as_ref()?;
        let pointer = self.pointer?;
        if self.editor.draft()?.id.is_none() || options.edge <= px(0.) {
            return None;
        }
        let bounds = options.handle.bounds();
        let offset = options.handle.offset();
        let limit = options.handle.max_offset();
        let next = point(
            (offset.x
                + edge_scroll(
                    pointer.x,
                    pointer.y,
                    bounds.left(),
                    bounds.right(),
                    bounds.top(),
                    bounds.bottom(),
                    options,
                ))
            .clamp(-limit.x, px(0.)),
            (offset.y
                + edge_scroll(
                    pointer.y,
                    pointer.x,
                    bounds.top(),
                    bounds.bottom(),
                    bounds.left(),
                    bounds.right(),
                    options,
                ))
            .clamp(-limit.y, px(0.)),
        );
        (next != offset).then_some((pointer, offset, next - offset))
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.editor.pointer_held() {
            self.touch = false;
            self.pointer = None;
        }
        if let Some(message) = self.editor.take_announcement() {
            self.announcement = message.clone();
            self.announcement_version += 1;
            cx.emit(SpanAnnounced(message));
        }
        self.settle = self.editor.pending_deadline().map(|deadline| {
            cx.spawn(async move |entity, cx| {
                cx.background_executor()
                    .timer(deadline.saturating_duration_since(Instant::now()))
                    .await;
                let _ = entity.update(cx, |this, cx| {
                    if this.editor.expire_pending(deadline) {
                        cx.notify();
                    }
                });
            })
        });
        cx.notify();
    }
}

fn edge_scroll(
    at: Pixels,
    across: Pixels,
    start: Pixels,
    end: Pixels,
    across_start: Pixels,
    across_end: Pixels,
    options: &SpanAutoScroll,
) -> Pixels {
    let band = options.edge.min((end - start) / 3.);
    if band <= px(0.) || across < across_start || across > across_end {
        return px(0.);
    }
    let before = (start + band - at).max(px(0.));
    let after = (at - end + band).max(px(0.));
    let fraction = (f64::from(before - after) / f64::from(band)).clamp(-1., 1.);
    options.speed * fraction as f32
}

impl<T: 'static> Focusable for SpanEditor<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<T: 'static> EventEmitter<SpanAnnounced> for SpanEditor<T> {}

impl<T: Clone + 'static> Render for SpanEditor<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let vertical = self.editor.options().axis == SpanAxis::Vertical;
        let rtl = self.editor.options().rtl;
        let shortcuts = if vertical {
            "ArrowUp ArrowDown ArrowLeft ArrowRight Shift+ArrowUp Shift+ArrowDown Delete Backspace Escape"
        } else {
            "ArrowUp ArrowDown ArrowLeft ArrowRight Shift+ArrowLeft Shift+ArrowRight Delete Backspace Escape"
        };
        self.activation.get_or_insert_with(|| {
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() && this.editor.cancel() {
                    this.pointer = None;
                    this.refresh(cx);
                }
            })
        });
        self.geometry.borrow_mut().clear();
        let geometries = self.geometry.clone();
        let geometry = geometries.clone();
        let moved = cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
            if this.touch || !this.editor.pointer_held() {
                return;
            }
            if event.pressed_button == Some(MouseButton::Left) {
                this.pointer = Some(event.position);
                if this.editor.pointer_move(&geometry.borrow(), event.position) {
                    cx.notify();
                }
                this.schedule_scroll(window, cx);
            } else {
                this.pointer = None;
                this.editor.cancel();
                this.refresh(cx);
            }
        });
        let released = cx.listener(|this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left && !this.touch && this.editor.pointer_held() {
                this.pointer = None;
                this.editor.pointer_up();
                this.refresh(cx);
            }
        });
        let touched = cx.listener(|this, event: &TouchDragEvent, window, cx| {
            if !this.touch || event.phase == TouchPhase::Started {
                return;
            }
            match event.phase {
                TouchPhase::Moved => {
                    this.pointer = Some(event.position);
                    if this
                        .editor
                        .pointer_move(&this.geometry.borrow(), event.position)
                    {
                        cx.notify();
                    }
                    this.schedule_scroll(window, cx);
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if event.phase == TouchPhase::Ended {
                        this.editor.pointer_up();
                    } else {
                        this.editor.cancel();
                    }
                    this.refresh(cx);
                }
                TouchPhase::Started => {}
            }
            cx.stop_propagation();
        });
        let capture = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        moved(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        released(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        touched(event, window, cx);
                    }
                });
            },
        )
        .absolute()
        .size(px(0.));

        let lanes = stack_spans(self.editor.spans());
        for span in self.editor.spans() {
            self.handles
                .entry(span.id.clone())
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
        }
        self.handles.retain(|id, _| lanes.contains_key(id));
        let order = self
            .tracks
            .iter()
            .map(|track| track.id.clone())
            .collect::<Vec<_>>();
        let version = self.announcement_version;
        let announcement = self.announcement.clone();
        div()
            .id("span-editor")
            .role(Role::Group)
            .aria_label("Span editor")
            .a11y_synthetic_children(move |builder| {
                if !announcement.is_empty() {
                    let mut node = Node::new(Role::Status);
                    node.set_live(Live::Polite);
                    node.set_live_atomic();
                    node.set_label(announcement);
                    builder.push_child(
                        builder.synthetic_node_id(("span-announcement", version)),
                        node,
                    );
                }
            })
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.editor.cancel() {
                    this.pointer = None;
                    this.refresh(cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .relative()
            .flex()
            .gap_1()
            .when(!vertical, |root| root.flex_col())
            .when(vertical && rtl, |root| root.flex_row_reverse())
            .child(capture)
            .children(self.tracks.iter().enumerate().map(|(index, track)| {
                let geometry = geometries.clone();
                let bounds_id = track.id.clone();
                let track_bounds = canvas(
                    move |bounds: Bounds<Pixels>, _, _| {
                        let mut tracks = geometry.borrow_mut();
                        if let Some(track) = tracks.iter_mut().find(|track| track.id == bounds_id) {
                            track.bounds = bounds;
                        } else {
                            tracks.push(SpanTrack {
                                id: bounds_id.clone(),
                                bounds,
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full();
                let track_id = track.id.clone();
                let geometry = geometries.clone();
                div()
                    .id(track.id.clone())
                    .role(Role::Group)
                    .aria_label(track.label.clone())
                    .debug_selector(move || format!("span-track-{index}"))
                    .relative()
                    .w(if vertical {
                        self.track_size
                    } else {
                        self.extent
                    })
                    .h(if vertical {
                        self.extent
                    } else {
                        self.track_size
                    })
                    .bg(rgb(palette.track))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if this.editor.track_pointerdown(
                                &geometry.borrow(),
                                track_id.as_ref(),
                                event.position,
                            ) {
                                this.focus.focus(window, cx);
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .child(track_bounds)
                    .child(Self::touch_target(cx, track.id.clone(), TouchTarget::Track))
                    .children(self.editor.spans_on(track.id.as_ref()).map(|span| {
                        let style = self.editor.span_style(span, lanes.get(&span.id).copied());
                        let handle = self.handles[&span.id].clone();
                        let label = self.editor.label(span);
                        let body = self.renderer.as_ref().map_or_else(
                            || div().p_1().child(label.clone()).into_any_element(),
                            |renderer| renderer(span, window, cx),
                        );
                        let id = span.id.clone();
                        let name = id.clone();
                        let span_order = order.clone();
                        let start = if !vertical && rtl {
                            1. - style.start - style.size
                        } else {
                            style.start
                        };
                        let across = if vertical && rtl {
                            1. - style.across - style.breadth
                        } else {
                            style.across
                        };
                        let edges = [SpanEdge::Start, SpanEdge::End].map(|edge| {
                            let id = span.id.clone();
                            let geometry = geometries.clone();
                            let at_start = (edge == SpanEdge::Start) != (!vertical && rtl);
                            div()
                                .absolute()
                                .when(vertical, |edge| {
                                    edge.w_full()
                                        .h(px(5.))
                                        .cursor_ns_resize()
                                        .when(at_start, |edge| edge.top_0())
                                        .when(!at_start, |edge| edge.bottom_0())
                                })
                                .when(!vertical, |edge| {
                                    edge.h_full()
                                        .w(px(5.))
                                        .cursor_ew_resize()
                                        .when(at_start, |edge| edge.left_0())
                                        .when(!at_start, |edge| edge.right_0())
                                })
                                .child(Self::touch_target(
                                    cx,
                                    span.id.clone(),
                                    TouchTarget::Span(Some(edge)),
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |this, event: &gpui::MouseDownEvent, window, cx| {
                                            if this.editor.span_pointerdown(
                                                &geometry.borrow(),
                                                id.as_ref(),
                                                Some(edge),
                                                event.position,
                                            ) {
                                                this.focus_span(id.as_ref(), window, cx);
                                            }
                                            cx.stop_propagation();
                                        },
                                    ),
                                )
                        });
                        let geometry = geometries.clone();
                        let active = self.editor.action(span.id.as_ref()).is_some();
                        let down_handle = handle.clone();
                        div()
                            .id(span.id.clone())
                            .role(Role::Group)
                            .aria_label(label)
                            .aria_keyshortcuts(shortcuts)
                            .track_focus(&handle)
                            .tab_stop(true)
                            .absolute()
                            .top(relative(if vertical { start } else { across } as f32))
                            .left(relative(if vertical { across } else { start } as f32))
                            .w(relative(
                                if vertical { style.breadth } else { style.size } as f32
                            ))
                            .h(relative(
                                if vertical { style.size } else { style.breadth } as f32
                            ))
                            .bg(rgb(if active {
                                palette.selection
                            } else {
                                palette.highlight
                            }))
                            .border_1()
                            .border_color(rgb(palette.accent))
                            .rounded_md()
                            .overflow_hidden()
                            .focus_visible(|style| style.bg(rgb(palette.selection)))
                            .cursor_move()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(
                                    move |this, event: &gpui::MouseDownEvent, window, cx| {
                                        if !down_handle.contains_focused(window, cx) {
                                            down_handle.focus(window, cx);
                                        }
                                        this.editor.span_pointerdown(
                                            &geometry.borrow(),
                                            id.as_ref(),
                                            None,
                                            event.position,
                                        );
                                        cx.stop_propagation();
                                    },
                                ),
                            )
                            .on_key_down(cx.listener(
                                move |this, event: &KeyDownEvent, window, cx| {
                                    if !window.default_prevented()
                                        && handle.is_focused(window)
                                        && this.editor.keydown(
                                            name.as_ref(),
                                            &span_order,
                                            &event.keystroke,
                                        )
                                    {
                                        this.refresh(cx);
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                },
                            ))
                            .child(body)
                            .child(Self::touch_target(
                                cx,
                                span.id.clone(),
                                TouchTarget::Span(None),
                            ))
                            .children(edges)
                    }))
            }))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "timeline")))]
mod tests {
    use super::*;
    use gpui::AppContext;

    struct ScrollViewport {
        editor: gpui::Entity<SpanEditor>,
        scroll: ScrollHandle,
    }

    impl Render for ScrollViewport {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("test-scroll-viewport")
                .size(px(100.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(self.editor.clone())
        }
    }

    #[gpui::test]
    fn span_scroll_frames_move_the_draft_under_a_stationary_pointer(cx: &mut gpui::TestAppContext) {
        let (viewport, cx) = cx.add_window_view(|_, cx| {
            let scroll = ScrollHandle::new();
            let options = SpanAutoScroll {
                handle: scroll.clone(),
                edge: px(20.),
                speed: px(20.),
            };
            let editor = cx.new(|cx| {
                SpanEditor::new(
                    crate::direct_manipulation::create_spans(
                        vec![Span {
                            id: "a".into(),
                            track: "track".into(),
                            start: 5.,
                            end: 15.,
                            data: (),
                        }],
                        crate::direct_manipulation::SpansOptions::default(),
                    ),
                    vec![SpanTrackItem {
                        id: "track".into(),
                        label: "Track".into(),
                    }],
                    cx,
                )
                .with_track_size(px(300.), px(80.))
                .with_auto_scroll(options)
            });
            ScrollViewport { editor, scroll }
        });
        cx.update(|_, cx| {
            let editor = viewport.read(cx).editor.clone();
            editor.update(cx, |editor, _| {
                let bounds = editor.auto_scroll.as_ref().unwrap().handle.bounds();
                let origin = point(bounds.left() + px(20.), bounds.top() + px(30.));
                let pointer = point(origin.x, bounds.bottom() - px(5.));
                assert!(editor.editor.span_pointerdown(
                    &editor.geometry.borrow(),
                    "a",
                    None,
                    origin
                ));
                assert!(
                    editor
                        .editor
                        .pointer_move(&editor.geometry.borrow(), pointer)
                );
                editor.pointer = Some(pointer);
                let start = editor.editor.spans()[0].start;
                assert!(editor.scroll_frame());
                assert_eq!(editor.editor.spans()[0].start, start + 5.);
                assert!(editor.scroll_frame());
                assert_eq!(editor.editor.spans()[0].start, start + 10.);
                assert!(editor.editor.cancel());
                assert!(!editor.scroll_frame());
                assert_eq!(editor.editor.spans()[0].start, 5.);
            });
        });
    }

    #[test]
    fn span_auto_scroll_limits_edge_bands_and_respects_cross_axis_bounds() {
        let options = SpanAutoScroll {
            handle: ScrollHandle::new(),
            edge: px(30.),
            speed: px(18.),
        };
        let speed_at = |along, across| {
            edge_scroll(
                px(along),
                px(across),
                px(0.),
                px(60.),
                px(10.),
                px(60.),
                &options,
            )
        };
        assert_eq!(speed_at(15., 30.), px(4.5));
        assert_eq!(speed_at(22., 30.), px(0.));
        assert_eq!(speed_at(50., 30.), px(-9.));
        assert_eq!(speed_at(85., 30.), px(-18.));
        assert_eq!(speed_at(85., 65.), px(0.));
    }
}
