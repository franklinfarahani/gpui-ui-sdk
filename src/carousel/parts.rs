use super::*;
use crate::drag_and_drop::{BindDragOptions, DragBinding, DragEnd, bind_drag};
use crate::kernel::PartContext;
use crate::parts::Mount;
use gpui::{AnyElement, InteractiveElement, StatefulInteractiveElement, Styled};

type Context<P> = PartContext<CarouselApi, P>;

fn enabled<P>(_: &CarouselState, part: &Context<P>) -> bool {
    !part.instance.options().disabled
}

fn key_down(part: &Context<()>, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) {
    let api = part.instance.api();
    let options = part.instance.options();
    if options.disabled {
        return;
    }
    if event.keystroke.modifiers.control
        || event.keystroke.modifiers.alt
        || event.keystroke.modifiers.platform
    {
        return;
    }
    let details = CarouselPageOptions {
        reason: Some(CarouselPageChangeReason::ListNavigation),
        event: Some(InputEvent::Key(event.clone())),
    };
    let consumed = match (event.keystroke.key.as_str(), options.orientation) {
        ("right", CarouselOrientation::Horizontal) | ("down", CarouselOrientation::Vertical) => {
            api.next(details, cx)
        }
        ("left", CarouselOrientation::Horizontal) | ("up", CarouselOrientation::Vertical) => {
            api.previous(details, cx)
        }
        ("home", _) => api.set_page(1, details, cx),
        ("end", _) => api
            .get_page_count()
            .is_some_and(|page| api.set_page(page, details, cx)),
        _ => false,
    };
    if consumed {
        window.prevent_default();
        cx.stop_propagation();
    }
}

fn drag_binding(instance: &Rc<crate::kernel::PrimitiveInstance<CarouselApi>>) -> DragBinding {
    let moved = Rc::downgrade(instance);
    let ended = moved.clone();
    let samples = Rc::new(RefCell::new(crate::motion::create_velocity_tracker(
        Default::default(),
    )));
    let tracking = samples.clone();
    let origin = Rc::new(Cell::new(None::<Instant>));
    let started = origin.clone();
    bind_drag(BindDragOptions {
        threshold: crate::drag_and_drop::DRAG_THRESHOLD,
        cancel_on_escape: true,
        on_move: Some(Box::new(move |sample, _, cx| {
            let Some(api) = moved.upgrade() else {
                return;
            };
            api.motion.set(None);
            if !api.options().drag || api.options().disabled {
                return;
            }
            let start = match api.drag.get() {
                Some((start, _)) => start,
                None => {
                    let start = api.position();
                    api.drag.set(Some((start, api.get_page())));
                    start
                }
            };
            let now = cx.background_executor().now();
            let first = started.get().unwrap_or(now);
            started.set(Some(first));
            let distance = -api.scalar(sample.event.position - sample.origin);
            tracking.borrow_mut().add(
                now.saturating_duration_since(first).as_secs_f64() * 1000.,
                f64::from(distance),
            );
            api.set_position(start + distance);
            api.context.notify(cx);
        })),
        on_end: Some(Box::new(move |end, _, cx| {
            let Some(api) = ended.upgrade() else {
                return;
            };
            let Some((_, start)) = api.drag.take() else {
                return;
            };
            let tracker =
                samples.replace(crate::motion::create_velocity_tracker(Default::default()));
            let velocity = origin.take().map_or(0., |first| {
                tracker.velocity(
                    cx.background_executor()
                        .now()
                        .saturating_duration_since(first)
                        .as_secs_f64()
                        * 1000.,
                )
            });
            match end {
                DragEnd::Canceled(_) => api.scroll_to(start),
                DragEnd::Released(_) => api.release_drag(velocity, cx),
            }
            api.context.notify(cx);
        })),
        ..Default::default()
    })
}

fn clock_frame(
    instance: &Rc<crate::kernel::PrimitiveInstance<CarouselApi>>,
    window: &mut Window,
    cx: &mut App,
) {
    if !instance.is_playing() || instance.options().disabled {
        instance.clock.borrow_mut().reset();
        return;
    }
    let now = cx.background_executor().now();
    let visible = instance
        .context
        .parts()
        .all("viewport")
        .first()
        .and_then(|part| part.bounds())
        .is_some_and(|bounds| {
            let screen = window.viewport_size();
            bounds.origin.x < screen.width
                && bounds.origin.y < screen.height
                && bounds.origin.x + bounds.size.width > gpui::px(0.)
                && bounds.origin.y + bounds.size.height > gpui::px(0.)
        });
    if !window.is_window_active()
        || !window.is_visible()
        || !visible
        || instance.paused.get()
        || instance.drag.get().is_some()
    {
        instance.clock.borrow_mut().wait(now);
        return;
    }
    let interval = instance.options().interval.max(Duration::from_millis(1));
    let Some((token, duration)) = instance.clock.borrow_mut().begin(now, interval) else {
        return;
    };
    let weak = Rc::downgrade(instance);
    let executor = cx.background_executor().clone();
    window
        .spawn(cx, async move |cx| {
            executor.timer(duration).await;
            let _ = cx.update(|window, cx| {
                let Some(instance) = weak.upgrade().filter(|api| !api.is_destroyed()) else {
                    return;
                };
                if !instance.clock.borrow_mut().expire(token) {
                    return;
                }
                if instance.is_playing()
                    && window.is_window_active()
                    && window.is_visible()
                    && !instance.paused.get()
                    && instance.drag.get().is_none()
                {
                    let details = CarouselPageOptions {
                        reason: Some(CarouselPageChangeReason::Timeout),
                        event: None,
                    };
                    if !instance.can_next() {
                        instance.set_page(1, details, cx);
                    } else {
                        instance.next(details, cx);
                    }
                }
                instance.context.notify(cx);
            });
        })
        .detach();
}

pub(super) fn wheel_matches(
    delta: gpui::ScrollDelta,
    shift: bool,
    axis: CarouselOrientation,
) -> bool {
    let (x, y) = match delta {
        gpui::ScrollDelta::Pixels(point) => (f32::from(point.x), f32::from(point.y)),
        gpui::ScrollDelta::Lines(point) => (point.x, point.y),
    };
    let (x, y) = if shift && x == 0. { (y, 0.) } else { (x, y) };
    match axis {
        CarouselOrientation::Horizontal => x.abs() > 0. && x.abs() >= y.abs(),
        CarouselOrientation::Vertical => y.abs() > 0. && y.abs() >= x.abs(),
    }
}

fn wheel(
    instance: &Rc<crate::kernel::PrimitiveInstance<CarouselApi>>,
    event: &gpui::ScrollEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let options = instance.options();
    if !wheel_matches(event.delta, event.modifiers.shift, options.orientation) {
        return;
    }
    if !options.drag {
        window.prevent_default();
        return;
    }
    instance.motion.set(None);
    let turn = instance.wheel_turn.get().wrapping_add(1);
    instance.wheel_turn.set(turn);
    let weak = Rc::downgrade(instance);
    let executor = cx.background_executor().clone();
    window
        .spawn(cx, async move |cx| {
            executor.timer(Duration::from_millis(120)).await;
            let _ = cx.update(|_, cx| {
                if let Some(api) = weak.upgrade().filter(|api| api.wheel_turn.get() == turn) {
                    api.settle_scroll(CarouselPageChangeReason::Scroll, cx);
                }
            });
        })
        .detach();
}

/// Declares the viewport slot.
#[derive(Debug)]
pub struct ViewportPart;
impl PartSpec for ViewportPart {
    type Primitive = CarouselApi;
    type Props = ();
    type State = CarouselViewportState;
    fn slot() -> SlotDefinition<CarouselApi, (), CarouselViewportState> {
        SlotDefinition::new("viewport", |state: &CarouselState, part: &Context<()>| {
            CarouselViewportState {
                orientation: state.orientation,
                dragging: part.instance.drag.get().is_some(),
            }
        })
        .scrolls()
        .focusable(|state, part| {
            if enabled(state, part) {
                Focusable::Tab
            } else {
                Focusable::No
            }
        })
        .on_key_down(key_down)
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let instance = mount.context().instance.clone();
        let api = instance.api();
        if api.motion.get().is_some() {
            window.request_animation_frame();
        }
        let weak = Rc::downgrade(&instance);
        let mount = mount.child(
            gpui::canvas(
                move |_, _, cx| {
                    if let Some(api) = weak
                        .upgrade()
                        .filter(|api| !api.pending_measure.replace(true))
                    {
                        cx.defer(move |cx| {
                            api.pending_measure.set(false);
                            api.on_frame(cx);
                        });
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        if api.first_mount.replace(false)
            && cx.reduce_motion()
            && instance.options().playing.is_none()
        {
            let weak = Rc::downgrade(&instance);
            cx.defer(move |cx| {
                if let Some(api) = weak.upgrade() {
                    let mut state = api.context.store().get();
                    state.playing = false;
                    api.context.store().set(state_patch(state), false);
                    api.context.notify(cx);
                }
            });
        } else {
            clock_frame(&instance, window, cx);
        }
        if instance.options().disabled {
            return mount.build(window, cx);
        }
        let mount = mount.style(|part| match instance.options().orientation {
            CarouselOrientation::Horizontal => part.overflow_x_scroll(),
            CarouselOrientation::Vertical => part.overflow_y_scroll(),
        });
        let mount = if instance.options().drag {
            let binding = instance
                .binding
                .get_or_init(|| drag_binding(&instance))
                .clone();
            mount
                .child(binding.touch_handle(|_, _, _| true))
                .child(binding.listener())
                .style(|part| binding.keyboard(binding.handle(part)))
        } else {
            mount
        };
        let weak = Rc::downgrade(&instance);
        let hover = weak.clone();
        mount
            .style(|part| {
                part.on_hover(move |hovered, _, cx| {
                    if let Some(instance) = hover.upgrade() {
                        instance.paused.set(*hovered);
                        instance.context.notify(cx);
                    }
                })
                .on_scroll(move |event, window, cx| {
                    if let Some(api) = weak.upgrade() {
                        wheel(&api, event, window, cx);
                    }
                })
            })
            .build(window, cx)
    }
}

/// The carousel's unstyled scrollport.
pub type CarouselViewport = PartElement<ViewportPart>;
impl CarouselViewport {
    /// Makes a scrolling viewport. The app supplies its dimensions.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// Declares the content slot.
#[derive(Debug)]
pub struct ContentPart;
impl PartSpec for ContentPart {
    type Primitive = CarouselApi;
    type Props = ();
    type State = CarouselContentState;
    fn slot() -> SlotDefinition<CarouselApi, (), CarouselContentState> {
        SlotDefinition::new("content", |state: &CarouselState, _| CarouselContentState {
            orientation: state.orientation,
        })
        .role(Role::Group)
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let playing = mount.context().instance.is_playing();
        if mount.context().instance.options().disabled {
            return mount.build(window, cx);
        }
        mount
            .style(|part| {
                part.a11y_synthetic_children(move |tree| content_live(tree.parent_node(), playing))
            })
            .build(window, cx)
    }
}
pub(super) fn content_live(node: &mut gpui::accesskit::Node, playing: bool) {
    node.set_live(if playing {
        gpui::accesskit::Live::Off
    } else {
        gpui::accesskit::Live::Polite
    });
}

/// The element that contains carousel items.
pub type CarouselContent = PartElement<ContentPart>;
impl CarouselContent {
    /// Makes the content element.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// Declares the item slot.
#[derive(Debug)]
pub struct ItemPart;
impl PartSpec for ItemPart {
    type Primitive = CarouselApi;
    type Props = SharedString;
    type State = CarouselItemState;
    fn key(props: &SharedString, _: &crate::kernel::Scope) -> SharedString {
        props.clone()
    }
    fn slot() -> SlotDefinition<CarouselApi, SharedString, CarouselItemState> {
        SlotDefinition::new(
            "item",
            |state: &CarouselState, part: &Context<SharedString>| {
                let geometry = part.instance.geometry.borrow();
                let offset = part.instance.position();
                let Some((index, (_, left, right))) = geometry
                    .items
                    .iter()
                    .enumerate()
                    .find(|(_, (key, _, _))| key == &*part.props)
                else {
                    return CarouselItemState {
                        index: -1,
                        ..Default::default()
                    };
                };
                let shift = part.instance.item_shift(&part.props) * (right - left);
                let active = geometry
                    .pages
                    .get(state.page.saturating_sub(1))
                    .is_some_and(|(range, _)| range.contains(&index));
                CarouselItemState {
                    index: index as isize,
                    active,
                    in_view: !part.instance.options().disabled
                        && slide_in_view(left + shift, right + shift, offset, geometry.extent),
                }
            },
        )
        .role(Role::Group)
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let shift = part.instance.item_shift(&part.props);
        let translation = match part.instance.options().orientation {
            CarouselOrientation::Horizontal => (shift, 0.),
            CarouselOrientation::Vertical => (0., shift),
        };
        mount
            .translate(translation.0, translation.1)
            .build(window, cx)
    }
}
/// An unstyled carousel slide.
pub type CarouselItem = PartElement<ItemPart>;
impl CarouselItem {
    /// Creates a slide with a stable part key.
    #[must_use]
    pub fn new(key: impl Into<SharedString>) -> Self {
        Self::with_props(key.into())
    }
}

macro_rules! step {
    ($marker:ident, $part:ident, $slot:literal, $reason:ident, $getter:ident, $action:ident) => {
        #[doc = concat!("Declares the ", $slot, " slot.")]
        #[derive(Debug)]
        pub struct $marker;
        impl PartSpec for $marker {
            type Primitive = CarouselApi;
            type Props = CarouselControlProps;
            type State = CarouselStepState;
            fn controller(props: &Self::Props) -> Option<&Controller<CarouselApi>> {
                props.controller.as_ref().map(|controller| &controller.0)
            }
            fn slot() -> SlotDefinition<CarouselApi, Self::Props, Self::State> {
                SlotDefinition::new($slot, |state: &CarouselState, _| CarouselStepState {
                    disabled: !state.$getter,
                })
                .present(enabled)
                .role(Role::Button)
                .focusable(|_, _| Focusable::Tab)
                .attrs(|state, _| Attrs {
                    disabled: !state.$getter,
                    ..Default::default()
                })
                .press(|part, press, _, cx| {
                    part.instance.$action(
                        CarouselPageOptions {
                            reason: Some(CarouselPageChangeReason::$reason),
                            event: press.event.cloned().map(InputEvent::Click),
                        },
                        cx,
                    );
                })
            }
        }
        #[doc = concat!("The carousel's unstyled ", $slot, " button.")]
        pub type $part = PartElement<$marker>;
        impl $part {
            /// Creates the control.
            #[must_use]
            #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
            pub fn new() -> Self {
                Self::with_props(CarouselControlProps::default())
            }
            /// Connects the control to its external root.
            #[must_use]
            pub fn controller(self, controller: CarouselController) -> Self {
                self.map_props(|props| props.controller = Some(controller))
            }
        }
    };
}
step!(NextPart, CarouselNext, "next", NextPress, can_next, next);
step!(
    PreviousPart,
    CarouselPrevious,
    "previous",
    PreviousPress,
    can_previous,
    previous
);

/// Declares the play toggle slot.
#[derive(Debug)]
pub struct PlayTogglePart;
impl PartSpec for PlayTogglePart {
    type Primitive = CarouselApi;
    type Props = CarouselControlProps;
    type State = CarouselPlayToggleState;
    fn controller(props: &Self::Props) -> Option<&Controller<CarouselApi>> {
        props.controller.as_ref().map(|controller| &controller.0)
    }
    fn slot() -> SlotDefinition<CarouselApi, Self::Props, Self::State> {
        SlotDefinition::new(
            "play-toggle",
            |state: &CarouselState, part: &Context<CarouselControlProps>| CarouselPlayToggleState {
                playing: state.playing,
                paused: part.instance.paused.get(),
            },
        )
        .present(enabled)
        .role(Role::Button)
        .focusable(|_, _| Focusable::Tab)
        .attrs(|state, _| Attrs {
            label: Some(
                if state.playing {
                    "Stop slide rotation"
                } else {
                    "Start slide rotation"
                }
                .into(),
            ),
            ..Default::default()
        })
        .press(|part, press, _, cx| {
            part.instance.set_playing(
                !part.instance.is_playing(),
                CarouselPlayingOptions {
                    reason: Some(CarouselPlayingChangeReason::TogglePress),
                    event: press.event.cloned().map(InputEvent::Click),
                },
                cx,
            );
        })
    }
}
/// The carousel's unstyled autoplay control.
pub type CarouselPlayToggle = PartElement<PlayTogglePart>;
impl CarouselPlayToggle {
    /// Creates the play toggle.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
    pub fn new() -> Self {
        Self::with_props(CarouselControlProps::default())
    }
    /// Connects the control to an external carousel.
    #[must_use]
    pub fn controller(self, controller: CarouselController) -> Self {
        self.map_props(|props| props.controller = Some(controller))
    }
}

fn indicator_key(
    part: &Context<CarouselIndicatorProps>,
    event: &gpui::KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let key = &event.keystroke;
    if key.modifiers.control || key.modifiers.platform || key.modifiers.alt || key.modifiers.shift {
        return;
    }
    let count = part.instance.get_page_count();
    let indicators: Vec<_> = part
        .instance
        .context
        .parts()
        .all("indicator")
        .into_iter()
        .enumerate()
        .filter_map(|(index, handle)| {
            let page = handle
                .props::<CarouselIndicatorProps>()
                .and_then(|props| props.page)
                .unwrap_or(index + 1);
            count
                .is_none_or(|count| page <= count)
                .then_some((handle, page))
        })
        .collect();
    if indicators.is_empty() {
        return;
    }
    let Some(index) = indicators
        .iter()
        .position(|(handle, _)| handle.key() == part.handle.key())
        .or_else(|| {
            part.props
                .page
                .and_then(|current| indicators.iter().position(|(_, page)| *page == current))
        })
    else {
        return;
    };
    let next = match key.key.as_str() {
        "home" => 0,
        "end" => indicators.len() - 1,
        "left" | "up" => (index + indicators.len() - 1) % indicators.len(),
        "right" | "down" => (index + 1) % indicators.len(),
        _ => return,
    };
    if next != index {
        let (handle, page) = &indicators[next];
        part.instance.set_page(
            *page,
            CarouselPageOptions {
                reason: Some(CarouselPageChangeReason::ListNavigation),
                event: Some(InputEvent::Key(event.clone())),
            },
            cx,
        );
        handle.focus().focus(window, cx);
    }
    window.prevent_default();
    cx.stop_propagation();
}

/// Declares the indicator group slot.
#[derive(Debug)]
pub struct IndicatorGroupPart;
impl PartSpec for IndicatorGroupPart {
    type Primitive = CarouselApi;
    type Props = CarouselControlProps;
    type State = CarouselIndicatorGroupState;
    fn controller(props: &Self::Props) -> Option<&Controller<CarouselApi>> {
        props.controller.as_ref().map(|controller| &controller.0)
    }
    fn slot() -> SlotDefinition<CarouselApi, Self::Props, Self::State> {
        SlotDefinition::new("indicator-group", |state: &CarouselState, _| {
            CarouselIndicatorGroupState {
                page: state.page,
                page_count: state.page_count,
            }
        })
        .present(enabled)
        .role(Role::TabList)
    }
}
/// The unstyled group of page indicators.
pub type CarouselIndicatorGroup = PartElement<IndicatorGroupPart>;
impl CarouselIndicatorGroup {
    /// Creates the indicator group.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
    pub fn new() -> Self {
        Self::with_props(CarouselControlProps::default())
    }
    /// Connects the group to an external carousel.
    #[must_use]
    pub fn controller(self, controller: CarouselController) -> Self {
        self.map_props(|props| props.controller = Some(controller))
    }
}

fn indicator_page(part: &Context<CarouselIndicatorProps>) -> usize {
    part.props.page.unwrap_or_else(|| {
        part.instance
            .context
            .parts()
            .all("indicator")
            .iter()
            .position(|handle| Rc::ptr_eq(handle, &part.handle))
            .map_or(0, |index| index + 1)
    })
}

/// Declares the indicator slot.
#[derive(Debug)]
pub struct IndicatorPart;
impl PartSpec for IndicatorPart {
    type Primitive = CarouselApi;
    type Props = CarouselIndicatorProps;
    type State = CarouselIndicatorState;
    fn key(props: &Self::Props, _: &crate::kernel::Scope) -> SharedString {
        props
            .page
            .map_or_else(SharedString::default, |page| page.to_string().into())
    }
    fn slot() -> SlotDefinition<CarouselApi, Self::Props, Self::State> {
        SlotDefinition::new("indicator", |state: &CarouselState, part| {
            let page = indicator_page(part);
            CarouselIndicatorState {
                page,
                selected: page == state.page,
            }
        })
        .present(|state, part| {
            enabled(state, part)
                && state
                    .page_count
                    .is_none_or(|count| indicator_page(part) <= count)
        })
        .role(Role::Tab)
        .on_key_down(indicator_key)
        .focusable(|state, part| {
            if indicator_page(part) == state.page {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|state, part| Attrs {
            label: Some(format!("Go to page {}", indicator_page(part)).into()),
            selected: Some(state.page == indicator_page(part)),
            ..Default::default()
        })
        .press(|part, press, window, cx| {
            part.handle.focus().focus(window, cx);
            let page = indicator_page(part);
            if page > 0 {
                part.instance.set_page(
                    page,
                    CarouselPageOptions {
                        reason: Some(CarouselPageChangeReason::ItemPress),
                        event: press.event.cloned().map(InputEvent::Click),
                    },
                    cx,
                );
            }
        })
    }
}

/// An unstyled button for selecting a page.
pub type CarouselIndicator = PartElement<IndicatorPart>;
impl CarouselIndicator {
    /// Creates an indicator with its page inferred from traversal order.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
    pub fn new() -> Self {
        Self::with_props(CarouselIndicatorProps::default())
    }
    /// Sets which one-based page this indicator selects.
    #[must_use]
    pub fn page(self, page: usize) -> Self {
        self.map_props(|props| props.page = Some(page))
    }
}
