//! Unstyled scroll area from upstream `packages/core/src/components/scroll-area/scroll-area.ts`.
//!
//! Compose `ScrollArea::new()` with `ScrollAreaViewport::new()` and the
//! app's own children. GPUI's native scroll handle supplies layout and wheel
//! scrolling. Parts expose state for app styles in place of DOM attributes.

use crate::{
    kernel::{
        Controller, Focusable, Primitive, PrimitiveContext, PropKind, PropSchema, SlotDefinition,
        SlotFactory, create_controller,
    },
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, Pixels, Point, ScrollHandle, SharedString, Window, canvas, point, prelude::*,
    px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

mod parts;
pub use parts::*;

/// How scrollbars remain visible.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollAreaType {
    /// Visible whenever the content overflows.
    #[doc(alias = "auto")]
    Auto,
    /// Visible even when the content fits.
    #[doc(alias = "always")]
    Always,
    /// Visible during scrolling and for the hide delay.
    #[doc(alias = "scroll")]
    Scroll,
    /// Visible while hovering or scrolling and for the hide delay.
    #[default]
    #[doc(alias = "hover")]
    Hover,
}

/// How a requested scroll moves.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollAreaScrollBehavior {
    /// Animate to the edge, tracking content that changes size.
    #[default]
    Smooth,
    /// Jump to the edge.
    Instant,
}

/// Configures programmatic scrolling.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollAreaScrollOptions {
    /// Whether to animate the scroll.
    pub behavior: ScrollAreaScrollBehavior,
}

/// Options for a scroll area root.
#[derive(Clone, Debug)]
pub struct ScrollAreaOptions {
    /// Which scrollbars to show.
    pub r#type: ScrollAreaType,
    /// Time scrollbars remain visible after input stops.
    #[doc(alias = "scrollHideDelay")]
    pub scroll_hide_delay: Duration,
    /// Follow the end as content grows, until the user scrolls away.
    #[doc(alias = "stickToEnd")]
    pub stick_to_end: bool,
    /// Drives the area and reads its current position.
    pub controller: Option<ScrollAreaController>,
    /// Reading direction for logical horizontal start and end.
    pub rtl: bool,
    /// Enables primitive diagnostics.
    pub debug: bool,
}

impl Default for ScrollAreaOptions {
    fn default() -> Self {
        Self {
            r#type: ScrollAreaType::Hover,
            scroll_hide_delay: Duration::from_millis(600),
            stick_to_end: false,
            controller: None,
            rtl: false,
            debug: false,
        }
    }
}

/// Shared viewport and content state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScrollAreaState {
    /// Horizontal overflow.
    #[doc(alias = "overflowX")]
    pub overflow_x: bool,
    /// Vertical overflow.
    #[doc(alias = "overflowY")]
    pub overflow_y: bool,
    /// At the main axis's start.
    #[doc(alias = "atStart")]
    pub at_start: bool,
    /// At the main axis's end.
    #[doc(alias = "atEnd")]
    pub at_end: bool,
    /// A scroll is in progress.
    pub scrolling: bool,
    /// The pointer is over the scroll area.
    pub hovering: bool,
    /// The viewport follows its end as content changes.
    pub sticking: bool,
}

/// State available to viewport styles.
pub type ScrollAreaViewportState = ScrollAreaState;
/// State available to content styles.
pub type ScrollAreaContentState = ScrollAreaState;

/// The scroll area's primitive.
pub type ScrollAreaPrimitive = ScrollAreaApi;

/// Behavior of a scroll area.
#[derive(Debug)]
pub struct ScrollAreaApi {
    context: PrimitiveContext<Self>,
    offset: Cell<Point<Pixels>>,
    max: Cell<Point<Pixels>>,
    changed: Cell<[Option<Instant>; 2]>,
    clock: Cell<Instant>,
    visibility_deadline: Cell<[Option<Instant>; 2]>,
    hover_deadline: Cell<Option<Instant>>,
    animation: Cell<u64>,
    animation_target: Cell<Option<bool>>,
    instance: RefCell<std::rc::Weak<crate::kernel::PrimitiveInstance<Self>>>,
    drag: Cell<Option<parts::ThumbDrag>>,
}

impl ScrollAreaApi {
    /// Primitive options schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("type", PropKind::String)
            .with("scrollHideDelay", PropKind::Number)
            .with("stickToEnd", PropKind::Boolean)
            .with("controller", PropKind::Value)
    }
    /// Slot definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(ViewportPart::slot())
            .slot(ContentPart::slot())
            .slot(ScrollbarPart::slot())
            .slot(ThumbPart::slot())
            .slot(CornerPart::slot())
            .slot(ScrollToEndPart::slot())
    }

    fn handle(&self) -> Option<ScrollHandle> {
        self.context
            .element("viewport", None)
            .map(|part| part.scroll().clone())
    }

    /// Whether the viewport is at its start.
    #[must_use]
    #[doc(alias = "isAtStart")]
    pub fn is_at_start(&self) -> bool {
        self.handle()
            .map_or(self.context.store().get().at_start, |handle| {
                edge(&handle, false, self.context.options().rtl)
            })
    }

    /// Whether the viewport is at its end.
    #[must_use]
    #[doc(alias = "isAtEnd")]
    pub fn is_at_end(&self) -> bool {
        self.handle()
            .map_or(self.context.store().get().at_end, |handle| {
                edge(&handle, true, self.context.options().rtl)
            })
    }

    /// Whether content growth follows the end.
    #[must_use]
    #[doc(alias = "isSticking")]
    pub fn is_sticking(&self) -> bool {
        self.context.options().stick_to_end && self.context.store().get().sticking
    }

    /// Scrolls to the beginning.
    #[doc(alias = "scrollToStart")]
    pub fn scroll_to_start(
        &self,
        options: ScrollAreaScrollOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.scroll_edge(false, options, window, cx);
    }

    /// Scrolls to the end and resumes following growing content.
    #[doc(alias = "scrollToEnd")]
    pub fn scroll_to_end(
        &self,
        options: ScrollAreaScrollOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.scroll_edge(true, options, window, cx);
    }

    fn scroll_edge(
        &self,
        end: bool,
        options: ScrollAreaScrollOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(handle) = self.handle() else { return };
        let id = self.animation.get().wrapping_add(1);
        self.animation.set(id);
        self.animation_target.set(None);
        self.set_following(end, cx);
        if options.behavior == ScrollAreaScrollBehavior::Smooth
            && !cx.reduce_motion()
            && let Some(instance) = self.instance.borrow().upgrade()
        {
            self.animation_target.set(Some(end));
            let weak = Rc::downgrade(&instance);
            let start = cx.background_executor().now();
            let offset = handle.offset();
            window.on_next_frame(move |window, cx| {
                animate_edge(&weak, end, id, start, offset, window, cx)
            });
        } else {
            move_to_edge(
                &handle,
                end,
                self.context.options().rtl,
                1.,
                handle.offset(),
            );
            self.measure(window, cx);
        }
    }

    fn set_following(&self, following: bool, cx: &mut App) {
        let next = following && self.context.options().stick_to_end;
        if self
            .context
            .store()
            .update(vec!["metrics"], false, |state| state.sticking = next)
        {
            self.context.notify(cx);
        }
    }

    fn interrupt_animation(&self, handle: &ScrollHandle, cx: &mut App) {
        if self.animation_target.take().is_some() {
            self.animation.set(self.animation.get().wrapping_add(1));
            self.set_following(edge(handle, true, self.context.options().rtl), cx);
        }
    }

    fn measure(&self, window: &mut Window, cx: &mut App) {
        let Some(handle) = self.handle() else { return };
        let now = cx.background_executor().now();
        let max = handle.max_offset();
        let previous_max = self.max.replace(max);
        let previous_offset = self.offset.get();
        let mut state = self.context.store().get();
        let extent_changed = previous_max != max;
        let clamped = point(
            previous_offset.x.clamp(-max.x, px(0.)),
            previous_offset.y.clamp(-max.y, px(0.)),
        );
        let native_moved = handle.offset() != clamped;
        let rtl = self.context.options().rtl;
        if rtl && previous_max.x != max.x {
            let current = handle.offset();
            let logical = previous_offset.x + previous_max.x;
            handle.set_offset(point((logical - max.x).clamp(-max.x, px(0.)), current.y));
        }
        if state.sticking
            && self.animation_target.get().is_none()
            && self.drag.get().is_none()
            && (extent_changed
                || (previous_offset == point(px(0.), px(0.)) && handle.offset() == previous_offset))
        {
            move_to_edge(
                &handle,
                true,
                self.context.options().rtl,
                1.,
                handle.offset(),
            );
        }
        let offset = handle.offset();
        let moved = self.offset.replace(offset) != offset;
        if moved && (!extent_changed || native_moved) {
            let mut changed = self.changed.get();
            let mut deadline = self.visibility_deadline.get();
            let hide = now + self.context.options().scroll_hide_delay;
            for (index, delta) in [offset.x - previous_offset.x, offset.y - previous_offset.y]
                .into_iter()
                .enumerate()
            {
                if delta != px(0.) {
                    changed[index] = Some(now);
                    deadline[index] = Some(hide);
                }
            }
            self.changed.set(changed);
            self.visibility_deadline.set(deadline);
            if self.animation_target.get().is_none() {
                state.sticking = self.context.options().stick_to_end
                    && edge(&handle, true, self.context.options().rtl);
            }
        }
        state.overflow_x = max.x >= px(1.);
        state.overflow_y = max.y >= px(1.);
        state.at_start = edge(&handle, false, self.context.options().rtl);
        state.at_end = edge(&handle, true, self.context.options().rtl);
        state.scrolling = self
            .changed
            .get()
            .into_iter()
            .flatten()
            .any(|at| now.saturating_duration_since(at) < Duration::from_millis(150));
        if state != self.context.store().get() {
            self.context
                .store()
                .update(vec!["metrics"], false, |stored| *stored = state);
        }
        let mut expired = false;
        let mut deadlines = self.visibility_deadline.get();
        for deadline in &mut deadlines {
            if deadline.is_some_and(|at| now >= at) {
                *deadline = None;
                expired = true;
            }
        }
        self.visibility_deadline.set(deadlines);
        if self.hover_deadline.get().is_some_and(|at| now >= at) {
            self.hover_deadline.set(None);
            expired = true;
        }
        if moved
            || extent_changed
            || expired
            || state.scrolling
            || self
                .visibility_deadline
                .get()
                .into_iter()
                .flatten()
                .any(|at| now < at)
            || self.hover_deadline.get().is_some_and(|at| now < at)
        {
            self.context.notify(cx);
            window.refresh();
        }
    }
}

struct AxisEdges {
    before: Pixels,
    after: Pixels,
    progress: f32,
}

fn axis_edges(extent: Pixels, position: Pixels) -> AxisEdges {
    if extent < px(1.) {
        return AxisEdges {
            before: px(0.),
            after: px(0.),
            progress: 0.,
        };
    }
    let position = position.clamp(px(0.), extent);
    AxisEdges {
        before: position,
        after: extent - position,
        progress: position / extent,
    }
}

fn edge(handle: &ScrollHandle, end: bool, rtl: bool) -> bool {
    let max = handle.max_offset();
    let offset = handle.offset();
    let axis = if max.y >= px(1.) || max.x < px(1.) {
        axis_edges(max.y, -offset.y)
    } else {
        axis_edges(max.x, if rtl { offset.x + max.x } else { -offset.x })
    };
    (if end { axis.after } else { axis.before }) < px(1.)
}

fn move_to_edge(handle: &ScrollHandle, end: bool, rtl: bool, progress: f32, from: Point<Pixels>) {
    let max = handle.max_offset();
    let mut offset = handle.offset();
    let seek = |origin: Pixels, extent: Pixels, far_edge: bool| {
        let origin = origin.clamp(-extent, px(0.));
        let target = if far_edge { -extent } else { px(0.) };
        origin + (target - origin) * progress
    };
    if max.y >= px(1.) || max.x < px(1.) {
        offset.y = seek(from.y, max.y, end);
    } else {
        offset.x = seek(from.x, max.x, end != rtl);
    }
    handle.set_offset(offset);
}

fn animate_edge(
    weak: &std::rc::Weak<crate::kernel::PrimitiveInstance<ScrollAreaApi>>,
    end: bool,
    id: u64,
    start: Instant,
    from: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(api) = weak.upgrade() else { return };
    if api.animation.get() != id {
        return;
    }
    let Some(handle) = api.handle() else { return };
    let elapsed = cx
        .background_executor()
        .now()
        .saturating_duration_since(start)
        .as_secs_f32();
    let progress = (elapsed / 0.25).min(1.);
    move_to_edge(
        &handle,
        end,
        api.context.options().rtl,
        1. - (1. - progress).powi(3),
        from,
    );
    if progress >= 1. {
        api.animation_target.set(None);
    }
    api.measure(window, cx);
    window.refresh();
    if progress < 1. {
        let weak = weak.clone();
        window
            .on_next_frame(move |window, cx| animate_edge(&weak, end, id, start, from, window, cx));
    }
}

impl Primitive for ScrollAreaApi {
    const NAME: &'static str = "scroll-area";
    type Options = ScrollAreaOptions;
    type State = ScrollAreaState;
    type Key = &'static str;

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }
    fn state(options: &Self::Options) -> Self::State {
        ScrollAreaState {
            overflow_x: false,
            overflow_y: false,
            at_start: true,
            at_end: true,
            scrolling: false,
            hovering: false,
            sticking: options.stick_to_end,
        }
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            offset: Cell::default(),
            max: Cell::default(),
            changed: Cell::new([None, None]),
            clock: Cell::new(Instant::now()),
            visibility_deadline: Cell::new([None, None]),
            hover_deadline: Cell::new(None),
            animation: Cell::new(0),
            animation_target: Cell::new(None),
            drag: Cell::new(None),
            instance: RefCell::new(std::rc::Weak::new()),
        }
    }
    fn sync(&self, previous: &Self::Options, context: &PrimitiveContext<Self>) {
        let options = context.options();
        let sticking = options.stick_to_end;
        if options.rtl != previous.rtl
            && let Some(handle) = self.handle()
        {
            let max = handle.max_offset().x;
            let offset = handle.offset();
            handle.set_offset(point(-max - offset.x, offset.y));
            self.offset.set(handle.offset());
        }
        if sticking != previous.stick_to_end {
            if sticking && let Some(handle) = self.handle() {
                move_to_edge(
                    &handle,
                    true,
                    self.context.options().rtl,
                    1.,
                    handle.offset(),
                );
            }
            context
                .store()
                .update(vec!["metrics"], false, |state| state.sticking = sticking);
        }
    }
}

/// Drives the mounted scroll area.
#[derive(Clone, Debug, Default)]
pub struct ScrollAreaController(Controller<ScrollAreaApi>);

/// Creates a controller to pass to the scroll area root.
#[must_use]
#[doc(alias = "createScrollAreaController")]
pub fn create_scroll_area_controller() -> ScrollAreaController {
    ScrollAreaController(create_controller())
}

impl ScrollAreaController {
    /// Whether the viewport is at its start.
    #[must_use]
    #[doc(alias = "isAtStart")]
    pub fn is_at_start(&self) -> bool {
        self.0.instance().is_some_and(|api| api.is_at_start())
    }
    /// Whether the viewport is at its end.
    #[must_use]
    #[doc(alias = "isAtEnd")]
    pub fn is_at_end(&self) -> bool {
        self.0.instance().is_some_and(|api| api.is_at_end())
    }
    /// Whether the viewport follows the end.
    #[must_use]
    #[doc(alias = "isSticking")]
    pub fn is_sticking(&self) -> bool {
        self.0.instance().is_some_and(|api| api.is_sticking())
    }
    /// Scrolls to the beginning.
    #[doc(alias = "scrollToStart")]
    pub fn scroll_to_start(
        &self,
        options: ScrollAreaScrollOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(api) = self.0.instance() {
            api.scroll_to_start(options, window, cx);
        }
    }
    /// Scrolls to the end.
    #[doc(alias = "scrollToEnd")]
    pub fn scroll_to_end(
        &self,
        options: ScrollAreaScrollOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(api) = self.0.instance() {
            api.scroll_to_end(options, window, cx);
        }
    }
}

/// The scroll area root.
pub type ScrollArea = Root<ScrollAreaApi>;
impl ScrollArea {
    /// Creates a scroll area.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    pub fn new() -> Self {
        Self::make(ScrollAreaOptions::default())
    }

    /// Sets the scrollbar visibility policy.
    #[must_use]
    pub fn r#type(self, value: ScrollAreaType) -> Self {
        self.set(|o| o.r#type = value)
    }
    /// Sets the time before scrollbars hide.
    #[must_use]
    #[doc(alias = "scrollHideDelay")]
    pub fn scroll_hide_delay(self, value: Duration) -> Self {
        self.set(|o| o.scroll_hide_delay = value)
    }
    /// Follows growing content while at the end.
    #[must_use]
    #[doc(alias = "stickToEnd")]
    pub fn stick_to_end(self, value: bool) -> Self {
        self.set(|o| o.stick_to_end = value)
    }
    /// Resolves horizontal start and end against right-to-left text direction.
    #[must_use]
    pub fn rtl(self, value: bool) -> Self {
        self.set(|o| o.rtl = value)
    }

    /// Binds a controller to the root.
    #[must_use]
    pub fn controller(self, value: ScrollAreaController) -> Self {
        self.set(|o| o.controller = Some(value))
    }
}

impl RootPart for ScrollAreaApi {}
impl PartSpec for ScrollAreaApi {
    type Primitive = Self;
    type Props = ();
    type State = ScrollAreaState;

    fn slot() -> SlotDefinition<Self, (), ScrollAreaState> {
        SlotDefinition::<Self, (), ScrollAreaState>::new("root", |s, _| *s)
            .on(crate::kernel::On::KeyDown(|part, event, window, cx| {
                if event.keystroke.key == "escape"
                    && let Some(drag) = part.instance.drag.take()
                {
                    part.instance
                        .set_axis_offset(drag.orientation, drag.offset, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .bind_native(|part, window, cx| {
                let api = Rc::downgrade(&part.instance);
                let observer = cx.new(|_| ());
                let observe = observer.update(cx, |_, cx| {
                    cx.observe_window_activation(window, move |_, window, cx| {
                        if !window.is_window_active()
                            && let Some(api) = api.upgrade()
                            && api.drag.take().is_some()
                        {
                            api.context.notify(cx);
                            window.refresh();
                        }
                    })
                });
                crate::kernel::Subscription::new(move || drop((observer, observe)))
            })
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        mount
            .context()
            .instance
            .clock
            .set(cx.background_executor().now());
        let api = Rc::downgrade(&mount.context().instance);
        mount
            .style(move |element| {
                element.on_hover(move |hovered, window, cx| {
                    if let Some(api) = api.upgrade() {
                        if !*hovered {
                            api.hover_deadline.set(Some(
                                cx.background_executor().now()
                                    + api.context.options().scroll_hide_delay,
                            ));
                        }
                        api.context
                            .store()
                            .update(vec!["metrics"], false, |state| state.hovering = *hovered);
                        api.context.notify(cx);
                        window.refresh();
                    }
                })
            })
            .build(window, cx)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "scroll_area")))]
mod tests;
