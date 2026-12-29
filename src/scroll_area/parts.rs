use super::*;
use crate::drag_and_drop::{BindDragOptions, bind_drag};
use crate::kernel::{On, PartContext};
use gpui::{Bounds, KeyDownEvent, Orientation, Role, ScrollEvent};

fn axis_of(orientation: Orientation) -> &'static str {
    match orientation {
        Orientation::Horizontal => "horizontal",
        _ => "vertical",
    }
}

fn along(orientation: Orientation, point: Point<Pixels>) -> Pixels {
    if orientation == Orientation::Horizontal {
        point.x
    } else {
        point.y
    }
}

fn length(orientation: Orientation, bounds: Bounds<Pixels>) -> Pixels {
    if orientation == Orientation::Horizontal {
        bounds.size.width
    } else {
        bounds.size.height
    }
}

pub(super) fn thumb_geometry(
    track: Pixels,
    visible: Pixels,
    extent: Pixels,
    position: Pixels,
) -> (Pixels, Pixels) {
    if track <= px(0.) || visible + extent <= px(0.) {
        return (px(0.), px(0.));
    }
    let size = (track * (visible / (visible + extent)))
        .max(px(16.))
        .min(track);
    let offset = axis_edges(extent, position).progress * (track - size);
    (offset, size)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ThumbDrag {
    owner: usize,
    pub(super) orientation: Orientation,
    pub(super) offset: Pixels,
}

impl ScrollAreaApi {
    fn geometry(&self, axis: Orientation, bounds: Bounds<Pixels>) -> Option<(Pixels, Pixels)> {
        let handle = self.handle()?;
        let extent = along(axis, handle.max_offset());
        let viewport = self.context.element("viewport", None)?.bounds()?;
        let visible = length(axis, viewport);
        let track = length(axis, bounds);
        Some(thumb_geometry(
            track,
            visible,
            extent,
            -along(axis, handle.offset()),
        ))
    }

    fn finish_thumb_drag(&self, owner: usize) -> bool {
        if self.drag.get().is_some_and(|drag| drag.owner == owner) {
            self.drag.set(None);
            true
        } else {
            false
        }
    }

    pub(super) fn set_axis_offset(
        &self,
        axis: Orientation,
        offset: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(handle) = self.handle() {
            self.interrupt_animation(&handle, cx);
            let value = offset.clamp(-along(axis, handle.max_offset()), px(0.));
            let mut current = handle.offset();
            if axis == Orientation::Horizontal {
                current.x = value
            } else {
                current.y = value
            }
            handle.set_offset(current);
            self.measure(window, cx);
        }
    }
}

macro_rules! basic_part {
    ($part:ident, $alias:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug)]
        pub struct $part;

        #[doc = $doc]
        pub type $alias = PartElement<$part>;

        impl $alias {
            #[doc = $doc]
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "requires an enclosing scroll area"
            )]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
    };
}

/// The native scrolling viewport slot.
#[derive(Debug)]
pub struct ViewportPart;
/// The viewport that scrolls its app-supplied content.
pub type ScrollAreaViewport = PartElement<ViewportPart>;
basic_part!(
    ContentPart,
    ScrollAreaContent,
    "Content whose size sets the scroll range."
);
basic_part!(
    CornerPart,
    ScrollAreaCorner,
    "Corner between two scrollbars."
);
basic_part!(
    ScrollToEndPart,
    ScrollAreaScrollToEnd,
    "Button to return to the end."
);

impl PartSpec for ViewportPart {
    type Primitive = ScrollAreaApi;
    type Props = ();
    type State = ScrollAreaViewportState;

    fn slot() -> SlotDefinition<ScrollAreaApi, (), ScrollAreaViewportState> {
        SlotDefinition::new("viewport", |s: &ScrollAreaState, _| *s)
            .scrolls()
            .role(Role::Region)
            .focusable(|state: &ScrollAreaState, _| {
                if state.overflow_x || state.overflow_y {
                    Focusable::Tab
                } else {
                    Focusable::No
                }
            })
            .on(On::KeyDown(viewport_key))
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let api = Rc::downgrade(&part.instance);
        part.instance.instance.replace(api.clone());
        let handle = part.handle.scroll().clone();
        let before_scroll = Rc::new(Cell::new(None));
        let capture_offset = before_scroll.clone();
        let capture_handle = handle.clone();
        let observe = canvas(
            move |_, window, _| {
                let api = api.clone();
                window.on_next_frame(move |window, cx| {
                    if let Some(api) = api.upgrade() {
                        api.measure(window, cx);
                    }
                });
            },
            move |_, (), window, _| {
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, _| {
                    if phase.capture() {
                        capture_offset.set(Some(capture_handle.offset()));
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        let owner = Rc::downgrade(&part.instance);
        mount
            .style(move |viewport| {
                viewport.on_scroll(move |event, window, cx| {
                    let Some(before) = before_scroll.take() else {
                        return;
                    };
                    // GPUI's own wheel listener runs first in bubble order. Keep its
                    // axis handling but consume the event only when the native offset
                    // can move, so an ancestor can scroll when this viewport is at its edge.
                    let max = handle.max_offset();
                    let moved = handle.offset();
                    let next = if event.modifiers.control || window.default_prevented() {
                        before
                    } else {
                        point(moved.x.clamp(-max.x, px(0.)), moved.y.clamp(-max.y, px(0.)))
                    };
                    handle.set_offset(next);
                    if next != before {
                        if let Some(api) = owner.upgrade() {
                            api.interrupt_animation(&handle, cx);
                            api.measure(window, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
            })
            .child(observe)
            .build_with_tab_stop(window, cx)
    }
}

impl ScrollAreaViewport {
    /// Creates a viewport with native scrolling in both axes.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "requires an enclosing scroll area"
    )]
    pub fn new() -> Self {
        Self::with_props(()).overflow_scroll()
    }
}

fn viewport_key(
    part: &PartContext<ScrollAreaApi, ()>,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    // Descendants own their keyboard navigation and text entry. The
    // viewport scrolls by keyboard when it holds the native tab stop.
    if window.default_prevented() || !part.handle.focus().is_focused(window) {
        return;
    }
    let api = &part.instance;
    let Some(handle) = api.handle() else { return };
    let Some(bounds) = part.handle.bounds() else {
        return;
    };
    let max = handle.max_offset();
    let main = if max.y > px(0.) {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    };
    let step = match event.keystroke.key.as_str() {
        "left" => (Orientation::Horizontal, px(40.)),
        "right" => (Orientation::Horizontal, px(-40.)),
        "up" => (Orientation::Vertical, px(40.)),
        "down" => (Orientation::Vertical, px(-40.)),
        "pageup" => (main, length(main, bounds)),
        "pagedown" => (main, -length(main, bounds)),
        "space" if event.keystroke.modifiers.shift => (main, length(main, bounds)),
        "space" => (main, -length(main, bounds)),
        "home" | "end" => {
            if along(main, max) >= px(1.) {
                api.scroll_edge(
                    event.keystroke.key == "end",
                    ScrollAreaScrollOptions {
                        behavior: ScrollAreaScrollBehavior::Instant,
                    },
                    window,
                    cx,
                );
                window.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        _ => return,
    };
    if along(step.0, max) > px(0.) {
        api.set_axis_offset(step.0, along(step.0, handle.offset()) + step.1, window, cx);
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl PartSpec for ContentPart {
    type Primitive = ScrollAreaApi;
    type Props = ();
    type State = ScrollAreaContentState;
    fn slot() -> SlotDefinition<ScrollAreaApi, (), ScrollAreaContentState> {
        SlotDefinition::new("content", |s: &ScrollAreaState, _| *s)
    }
}

impl PartSpec for CornerPart {
    type Primitive = ScrollAreaApi;
    type Props = ();
    type State = ();
    fn slot() -> SlotDefinition<ScrollAreaApi, (), ()> {
        SlotDefinition::new("corner", |_, _| ())
    }
}

/// State for the button that returns to the end.
#[derive(Clone, Copy, Debug)]
pub struct ScrollAreaScrollToEndState {
    /// Whether the viewport is away from the end.
    pub visible: bool,
}

impl PartSpec for ScrollToEndPart {
    type Primitive = ScrollAreaApi;
    type Props = ();
    type State = ScrollAreaScrollToEndState;
    fn slot() -> SlotDefinition<ScrollAreaApi, (), ScrollAreaScrollToEndState> {
        SlotDefinition::new("scroll-to-end", |s: &ScrollAreaState, _| {
            ScrollAreaScrollToEndState {
                visible: !s.at_end && !s.sticking,
            }
        })
        .role(Role::Button)
        .attrs(|state: &ScrollAreaState, _| crate::kernel::Attrs {
            hidden: state.at_end || state.sticking,
            ..Default::default()
        })
        .focusable(|s: &ScrollAreaState, _| {
            if !s.at_end && !s.sticking {
                Focusable::Tab
            } else {
                Focusable::No
            }
        })
        .press(|part, _, window, cx| {
            let state = part.instance.get();
            if state.at_end || state.sticking {
                return;
            }
            if part.handle.focus().is_focused(window)
                && let Some(viewport) = part.instance.context.parts().first("viewport")
            {
                viewport.focus().focus(window, cx);
            }
            part.instance
                .scroll_to_end(ScrollAreaScrollOptions::default(), window, cx)
        })
    }
}

/// Options for the scrollbar.
#[derive(Clone, Copy, Debug)]
pub struct ScrollAreaScrollbarProps {
    /// Axis controlled by the scrollbar.
    pub orientation: Orientation,
}

/// State for scrollbar styling.
#[derive(Clone, Copy, Debug)]
pub struct ScrollAreaScrollbarState {
    /// Axis controlled by the scrollbar.
    pub orientation: Orientation,
    /// A thumb drag is in progress.
    pub dragging: bool,
    /// The pointer is over the scroll area.
    pub hovering: bool,
    /// The viewport is scrolling.
    pub scrolling: bool,
    /// Whether the scrollbar should be shown.
    pub visible: bool,
}

/// The scrollbar slot implementation.
#[derive(Debug)]
pub struct ScrollbarPart;
/// A scrollbar drawn by the app.
pub type ScrollAreaScrollbar = PartElement<ScrollbarPart>;

impl ScrollAreaScrollbar {
    /// Creates a scrollbar on the given axis.
    #[must_use]
    pub fn new(orientation: Orientation) -> Self {
        Self::with_props(ScrollAreaScrollbarProps { orientation })
    }
}

impl PartSpec for ScrollbarPart {
    type Primitive = ScrollAreaApi;
    type Props = ScrollAreaScrollbarProps;
    type State = ScrollAreaScrollbarState;

    fn key(props: &Self::Props, _: &crate::kernel::Scope) -> SharedString {
        axis_of(props.orientation).into()
    }

    fn slot() -> SlotDefinition<ScrollAreaApi, Self::Props, Self::State> {
        SlotDefinition::new(
            "scrollbar",
            |s: &ScrollAreaState, part: &PartContext<ScrollAreaApi, ScrollAreaScrollbarProps>| {
                let axis = part.props.orientation;
                let api = &part.instance;
                let overflow = if axis == Orientation::Horizontal {
                    s.overflow_x
                } else {
                    s.overflow_y
                };
                let dragging = api.drag.get().is_some_and(|drag| drag.orientation == axis);
                let index = usize::from(axis != Orientation::Horizontal);
                let now = api.clock.get();
                let scrolling = api.changed.get()[index].is_some_and(|at| {
                    now.saturating_duration_since(at) < Duration::from_millis(150)
                });
                let recent = api.visibility_deadline.get()[index].is_some_and(|end| now < end);
                let recently_hovered = api.hover_deadline.get().is_some_and(|end| now < end);
                let visible = match api.context.options().r#type {
                    ScrollAreaType::Always => true,
                    ScrollAreaType::Auto => overflow,
                    ScrollAreaType::Hover => {
                        overflow
                            && (dragging || s.hovering || scrolling || recent || recently_hovered)
                    }
                    ScrollAreaType::Scroll => overflow && (dragging || scrolling || recent),
                };
                ScrollAreaScrollbarState {
                    orientation: axis,
                    dragging,
                    hovering: s.hovering,
                    scrolling,
                    visible,
                }
            },
        )
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let owner = Rc::downgrade(&part.instance);
        let track = part.handle.clone();
        let axis = part.props.orientation;
        let key = SharedString::from(format!("scroll-track-{:p}", Rc::as_ptr(&track)));
        let state = window.use_keyed_state(key, cx, |_, _| {
            TrackRepeat::new(owner.clone(), track.clone(), axis)
        });
        let (binding, active, timer) = {
            let state = state.read(cx);
            (
                state.binding.clone(),
                state.active.clone(),
                state.timer.clone(),
            )
        };
        let listener = binding.listener();
        let wheel_owner = owner.clone();
        mount
            .style(move |part| {
                let part = part.on_scroll(move |event, window, cx| {
                    if event.modifiers.control || window.default_prevented() {
                        return;
                    }
                    let Some(api) = wheel_owner.upgrade() else {
                        return;
                    };
                    let Some(handle) = api.handle() else { return };
                    let offset = handle.offset();
                    let max = handle.max_offset();
                    let delta = event.delta.pixel_delta(window.line_height());
                    let next = point(
                        (offset.x + delta.x).clamp(-max.x, px(0.)),
                        (offset.y + delta.y).clamp(-max.y, px(0.)),
                    );
                    if next != offset {
                        handle.set_offset(next);
                        api.interrupt_animation(&handle, cx);
                        api.measure(window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
                part.on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                    if window.default_prevented() {
                        return;
                    }
                    let Some(api) = owner.upgrade() else { return };
                    let Some(bounds) = track.bounds() else { return };
                    let Some(handle) = api.handle() else { return };
                    let pointer = along(axis, event.position);
                    let cursor = pointer - along(axis, bounds.origin);
                    let Some((start, size)) = api.geometry(axis, bounds) else {
                        return;
                    };
                    if event.modifiers.alt {
                        let travel = length(axis, bounds) - size;
                        if travel > px(0.) && binding.press(event) {
                            let progress = ((cursor - size / 2.) / travel).clamp(0., 1.);
                            let offset = -along(axis, handle.max_offset()) * progress;
                            api.set_axis_offset(axis, offset, window, cx);
                            active.set(Some(TrackAction::Jump { offset }));
                        }
                        return;
                    }
                    let Some(direction) = page_direction(cursor, start, size) else {
                        return;
                    };
                    let repeats = page_toward(&api, &track, axis, pointer, direction, window, cx);
                    if repeats && binding.press(event) {
                        let executor = cx.background_executor().clone();
                        let owner = owner.clone();
                        let track = track.clone();
                        let active = active.clone();
                        active.set(Some(TrackAction::Page { pointer, direction }));
                        timer.replace(Some(window.spawn(cx, async move |cx| {
                            let mut delay = Duration::from_millis(400);
                            loop {
                                executor.timer(delay).await;
                                let repeat = cx
                                    .update(|window, cx| {
                                        let Some(TrackAction::Page { pointer, direction }) =
                                            active.get()
                                        else {
                                            return false;
                                        };
                                        owner.upgrade().is_some_and(|api| {
                                            page_toward(
                                                &api, &track, axis, pointer, direction, window, cx,
                                            )
                                        })
                                    })
                                    .unwrap_or(false);
                                if !repeat {
                                    break;
                                }
                                delay = Duration::from_millis(60);
                            }
                        })));
                    }
                })
            })
            .child(listener)
            .build(window, cx)
    }
}

#[derive(Clone, Copy)]
enum TrackAction {
    Jump { offset: Pixels },
    Page { pointer: Pixels, direction: f32 },
}

struct TrackRepeat {
    binding: crate::drag_and_drop::DragBinding,
    active: Rc<Cell<Option<TrackAction>>>,
    timer: Rc<RefCell<Option<gpui::Task<()>>>>,
}

impl TrackRepeat {
    fn new(
        owner: std::rc::Weak<crate::kernel::PrimitiveInstance<ScrollAreaApi>>,
        track: Rc<crate::kernel::PartHandle>,
        axis: Orientation,
    ) -> Self {
        let active = Rc::new(Cell::new(None));
        let moved = active.clone();
        let released = active.clone();
        let timer = Rc::new(RefCell::new(None));
        let cleanup = timer.clone();
        let binding = bind_drag(BindDragOptions {
            on_move: Some(Box::new(move |sample, window, cx| match moved.get() {
                Some(TrackAction::Page { direction, .. }) => {
                    moved.set(Some(TrackAction::Page {
                        pointer: along(axis, gpui::point(sample.x, sample.y)),
                        direction,
                    }));
                }
                Some(TrackAction::Jump { offset }) => {
                    let Some(api) = owner.upgrade() else { return };
                    let Some(handle) = api.handle() else { return };
                    let Some(bounds) = track.bounds() else { return };
                    let Some((_, size)) = api.geometry(axis, bounds) else {
                        return;
                    };
                    let travel = length(axis, bounds) - size;
                    if travel > px(0.) {
                        let delta = along(axis, gpui::point(sample.x, sample.y) - sample.origin);
                        api.set_axis_offset(
                            axis,
                            offset - along(axis, handle.max_offset()) * (delta / travel),
                            window,
                            cx,
                        );
                    }
                }
                None => {}
            })),
            on_end: Some(Box::new(move |_, _, _| {
                released.set(None);
                cleanup.borrow_mut().take();
            })),
            ..BindDragOptions::default()
        });
        Self {
            binding,
            active,
            timer,
        }
    }
}

fn page_direction(cursor: Pixels, start: Pixels, size: Pixels) -> Option<f32> {
    if cursor < start {
        Some(1.)
    } else if cursor > start + size {
        Some(-1.)
    } else {
        None
    }
}

fn page_toward(
    api: &ScrollAreaApi,
    track: &crate::kernel::PartHandle,
    axis: Orientation,
    pointer: Pixels,
    direction: f32,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(bounds) = track.bounds() else {
        return false;
    };
    let Some(handle) = api.handle() else {
        return false;
    };
    let Some((start, size)) = api.geometry(axis, bounds) else {
        return false;
    };
    if page_direction(pointer - along(axis, bounds.origin), start, size) != Some(direction) {
        return false;
    }
    let page = px((f32::from(length(axis, handle.bounds())) * 0.875)
        .round()
        .max(1.));
    let offset = along(axis, handle.offset()) + page * direction;
    api.set_axis_offset(axis, offset, window, cx);
    offset < px(0.) && offset > -along(axis, handle.max_offset())
}

/// Options for a scrollbar thumb.
#[derive(Clone, Copy, Debug)]
pub struct ScrollAreaThumbProps {
    /// Axis controlled by the thumb.
    pub orientation: Orientation,
}

/// State for thumb styles.
#[derive(Clone, Copy, Debug)]
pub struct ScrollAreaThumbState {
    /// Axis controlled by the thumb.
    pub orientation: Orientation,
    /// Whether this thumb is being dragged.
    pub dragging: bool,
}

/// The thumb slot implementation.
#[derive(Debug)]
pub struct ThumbPart;
/// A draggable thumb drawn by the app.
pub type ScrollAreaThumb = PartElement<ThumbPart>;

impl ScrollAreaThumb {
    /// Creates a thumb on the given axis.
    #[must_use]
    pub fn new(orientation: Orientation) -> Self {
        Self::with_props(ScrollAreaThumbProps { orientation })
    }
}

impl PartSpec for ThumbPart {
    type Primitive = ScrollAreaApi;
    type Props = ScrollAreaThumbProps;
    type State = ScrollAreaThumbState;
    fn key(props: &Self::Props, _: &crate::kernel::Scope) -> SharedString {
        axis_of(props.orientation).into()
    }
    fn slot() -> SlotDefinition<ScrollAreaApi, Self::Props, Self::State> {
        SlotDefinition::new(
            "thumb",
            |_, part: &PartContext<ScrollAreaApi, ScrollAreaThumbProps>| {
                let axis = part.props.orientation;
                ScrollAreaThumbState {
                    orientation: axis,
                    dragging: part
                        .instance
                        .drag
                        .get()
                        .is_some_and(|drag| drag.owner == Rc::as_ptr(&part.handle) as usize),
                }
            },
        )
        .bind_native(|part, window, cx| {
            let handle = part.handle.clone();
            let owner = Rc::downgrade(&part.instance);
            let async_window = window.to_async(cx);
            crate::kernel::Subscription::new(move || {
                let Some(api) = owner.upgrade() else { return };
                if api.finish_thumb_drag(Rc::as_ptr(&handle) as usize) {
                    async_window
                        .spawn(async move |window| {
                            let _ = window.update(|window, cx| {
                                api.context.notify(cx);
                                window.refresh();
                            });
                        })
                        .detach();
                }
            })
        })
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let api = &part.instance;
        let axis = part.props.orientation;
        let geometry = api
            .context
            .element("scrollbar", Some(axis_of(axis)))
            .and_then(|part| api.geometry(axis, part.bounds()?));
        let drag_owner = Rc::as_ptr(&part.handle) as usize;
        let key = SharedString::from(format!("scroll-thumb-{drag_owner:x}"));
        let owner = Rc::downgrade(api);
        let binding = window
            .use_keyed_state(key, cx, |_, _| {
                let movement = owner.clone();
                let release = owner.clone();
                bind_drag(BindDragOptions {
                    on_move: Some(Box::new(move |sample, window, cx| {
                        let Some(api) = movement.upgrade() else {
                            return;
                        };
                        let Some(drag) = api.drag.get().filter(|drag| drag.owner == drag_owner)
                        else {
                            return;
                        };
                        let Some(handle) = api.handle() else { return };
                        let Some(bounds) = api
                            .context
                            .element("scrollbar", Some(axis_of(axis)))
                            .and_then(|part| part.bounds())
                        else {
                            return;
                        };
                        let Some((_, size)) = api.geometry(axis, bounds) else {
                            return;
                        };
                        let travel = length(axis, bounds) - size;
                        if travel > px(0.) {
                            let displacement =
                                along(axis, gpui::point(sample.x, sample.y) - sample.origin);
                            let extent = along(axis, handle.max_offset());
                            api.set_axis_offset(
                                axis,
                                drag.offset - extent * (displacement / travel),
                                window,
                                cx,
                            );
                        }
                    })),
                    on_end: Some(Box::new(move |_, window, cx| {
                        if let Some(api) = release.upgrade()
                            && api.finish_thumb_drag(drag_owner)
                        {
                            api.context.notify(cx);
                            window.refresh();
                        }
                    })),
                    ..BindDragOptions::default()
                })
            })
            .read(cx)
            .clone();
        let begin = move |window: &mut Window, cx: &mut App| {
            let Some(api) = owner.upgrade() else {
                return false;
            };
            let Some(handle) = api.handle() else {
                return false;
            };
            api.interrupt_animation(&handle, cx);
            api.drag.set(Some(ThumbDrag {
                owner: drag_owner,
                orientation: axis,
                offset: along(axis, handle.offset()),
            }));
            if let Some(viewport) = api.context.element("viewport", None) {
                viewport.focus().focus(window, cx);
            }
            api.context.notify(cx);
            window.refresh();
            true
        };
        let mouse = binding.clone();
        let begin_mouse = begin.clone();
        let mount = mount
            .style(move |part| {
                part.on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                    if !window.default_prevented()
                        && !window.last_input_was_touch()
                        && mouse.press(event)
                    {
                        begin_mouse(window, cx);
                        cx.stop_propagation();
                    }
                })
            })
            .child(binding.touch_handle(move |_, window, cx| begin(window, cx)))
            .child(binding.listener());
        let Some((offset, size)) = geometry else {
            return mount.build(window, cx);
        };
        if axis == Orientation::Horizontal {
            mount
                .style(|part| part.absolute().left(offset).w(size))
                .build(window, cx)
        } else {
            mount
                .style(|part| part.absolute().top(offset).h(size))
                .build(window, cx)
        }
    }
}
