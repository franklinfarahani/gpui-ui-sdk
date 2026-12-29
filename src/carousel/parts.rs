use super::*;
use crate::drag_and_drop::{BindDragOptions, DragBinding, DragEnd, bind_drag};
use crate::kernel::PartContext;
use crate::parts::Mount;
use gpui::{AnyElement, InteractiveElement, IntoElement, StatefulInteractiveElement, Styled};

type Context<P> = PartContext<CarouselApi, P>;

fn enabled<P>(_: &CarouselStore, part: &Context<P>) -> bool {
    !part.instance.options().disabled
}

fn directional_key(key: &str, rtl: bool) -> &str {
    match (rtl, key) {
        (true, "left") => "right",
        (true, "right") => "left",
        _ => key,
    }
}

fn skip_peeks(api: &CarouselApi, shift: bool, window: &mut Window, cx: &mut App) -> bool {
    // GPUI has no inert flag for a painted subtree. During viewport
    // traversal, skip the tab stops of slides that are only peeking in.
    let partial: Vec<_> = api
        .context
        .parts()
        .all("item")
        .into_iter()
        .filter(|slide| slide_visibility(api, slide.key()) == (true, false))
        .collect();
    if partial.is_empty() {
        return false;
    }
    let mut visited = vec![window.focused(cx)];
    loop {
        if shift {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        let next = window.focused(cx);
        if visited.contains(&next)
            || !partial
                .iter()
                .any(|slide| slide.focus().contains_focused(window, cx))
        {
            break;
        }
        visited.push(next);
    }
    true
}

fn key_down(
    part: &Context<CarouselViewportProps>,
    event: &gpui::KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let api = part.instance.api();
    let options = part.instance.options();
    if options.disabled || window.default_prevented() || api.get_page_count().is_none() {
        return;
    }
    if event.keystroke.key == "tab"
        && !event.keystroke.modifiers.alt
        && !event.keystroke.modifiers.control
        && !event.keystroke.modifiers.platform
    {
        if !skip_peeks(api, event.keystroke.modifiers.shift, window, cx) {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        return;
    }
    if event.keystroke.modifiers.control
        || event.keystroke.modifiers.alt
        || event.keystroke.modifiers.platform
        || event.keystroke.modifiers.shift
    {
        return;
    }
    let details = CarouselPageOptions {
        reason: Some(CarouselPageChangeReason::ListNavigation),
        event: Some(InputEvent::Key(event.clone())),
    };
    let focused_slide = api
        .context
        .parts()
        .all("item")
        .into_iter()
        .find(|slide| slide.focus().contains_focused(window, cx));
    let state = api.context.store().get();
    let next = match (
        directional_key(event.keystroke.key.as_str(), options.horizontal_rtl()),
        options.orientation,
    ) {
        ("right", CarouselOrientation::Horizontal) | ("down", CarouselOrientation::Vertical) => {
            state.step(true)
        }
        ("left", CarouselOrientation::Horizontal) | ("up", CarouselOrientation::Vertical) => {
            state.step(false)
        }
        ("home", _) => 1,
        ("end", _) => state.page_count.unwrap_or(1),
        _ => return,
    };
    window.prevent_default();
    cx.stop_propagation();
    if api.set_page(next, details, cx)
        && let Some(focused) = focused_slide
    {
        let incoming = {
            let geometry = api.geometry.borrow();
            geometry
                .pages
                .get(api.get_page().saturating_sub(1))
                .and_then(|page| {
                    let index = if options.horizontal_rtl() {
                        page.0.end - 1
                    } else {
                        page.0.start
                    };
                    geometry.items.get(index)
                })
                .and_then(|(key, _, _)| api.context.parts().get("item", key))
        };
        if let Some(incoming) = incoming.filter(|incoming| !Rc::ptr_eq(incoming, &focused)) {
            incoming.focus().focus(window, cx);
        }
    }
}

fn drag_binding(instance: &Rc<crate::kernel::PrimitiveInstance<CarouselApi>>) -> DragBinding {
    let moved = Rc::downgrade(instance);
    let begin = moved.clone();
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
        on_start: Some(Box::new(move |_, _, _| {
            let Some(api) = begin.upgrade() else {
                return false;
            };
            if !api.options().drag || api.options().disabled {
                return false;
            }
            api.motion.set(None);
            api.wheel_task.borrow_mut().take();
            api.drag.set(Some((api.position(), api.get_page())));
            api.context.store().touch();
            true
        })),
        on_move: Some(Box::new(move |sample, _, cx| {
            let Some(api) = moved.upgrade() else {
                return;
            };
            let Some((start, _)) = api.drag.get() else {
                return;
            };
            let now = cx.background_executor().now();
            let first = started.get().unwrap_or(now);
            started.set(Some(first));
            let distance = -api.scalar(gpui::point(sample.x, sample.y) - sample.origin);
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
            let drag = api.drag.take();
            let Some((_, start)) = drag else {
                api.release_event.take();
                origin.take();
                samples.borrow_mut().reset();
                return;
            };
            api.context.store().touch();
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
                DragEnd::Canceled(..) => {
                    api.release_event.take();
                    api.scroll_to(start);
                }
                DragEnd::Released(..) => api.release_drag(velocity, cx),
            }
            api.context.notify(cx);
        })),
        ..Default::default()
    })
}

pub(super) fn clock_frame(
    instance: &Rc<crate::kernel::PrimitiveInstance<CarouselApi>>,
    window: &mut Window,
    cx: &mut App,
) {
    if instance.first_mount.replace(false)
        && cx.reduce_motion()
        && instance.options().playing.is_none()
        && instance.is_playing()
    {
        let weak = Rc::downgrade(instance);
        cx.defer(move |cx| {
            if let Some(api) = weak
                .upgrade()
                .filter(|api| !api.is_destroyed() && api.options().playing.is_none())
            {
                api.context
                    .store()
                    .update(vec!["playing"], false, |state| state.playing = false);
                api.context.notify(cx);
            }
        });
        return;
    }
    if !instance.is_playing() || instance.options().disabled {
        instance.paused.set(false);
        instance.clock.borrow_mut().reset();
        return;
    }
    let now = cx.background_executor().now();
    let visible = instance
        .context
        .parts()
        .first("root")
        .and_then(|part| part.bounds())
        .is_some_and(|bounds| {
            let screen = window.viewport_size();
            bounds.origin.x < screen.width
                && bounds.origin.y < screen.height
                && bounds.origin.x + bounds.size.width > gpui::px(0.)
                && bounds.origin.y + bounds.size.height > gpui::px(0.)
        });
    let paused = !window.is_window_active()
        || !window.is_visible()
        || !visible
        || instance.hovered.get()
        || instance.drag.get().is_some();
    if instance.paused.replace(paused) != paused {
        let weak = Rc::downgrade(instance);
        cx.defer(move |_| {
            if let Some(api) = weak.upgrade().filter(|api| !api.is_destroyed()) {
                api.context.store().touch();
            }
        });
    }
    if paused {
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
                    && instance.get_page_count().is_some()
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
        CarouselOrientation::Horizontal => x != 0.,
        CarouselOrientation::Vertical => y != 0.,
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
    if !options.drag || window.default_prevented() {
        return;
    }
    // GPUI otherwise redirects a vertical wheel to a horizontal scroller
    // and does not honor prevent_default for its own overflow adjustment.
    let delta = event.delta.pixel_delta(window.line_height());
    let along = if event.modifiers.shift && delta.x == gpui::px(0.) {
        f32::from(delta.y)
    } else {
        instance.scalar(delta)
    };
    instance.motion.set(None);
    instance.set_position(instance.position() - along);
    instance.context.notify(cx);
    window.prevent_default();
    cx.stop_propagation();
    let weak = Rc::downgrade(instance);
    let event = event.clone();
    let quiet = cx.background_executor().timer(Duration::from_millis(120));
    instance
        .wheel_task
        .replace(Some(window.spawn(cx, async move |cx| {
            quiet.await;
            let _ = cx.update(|_, cx| {
                if let Some(api) = weak.upgrade().filter(|api| !api.is_destroyed()) {
                    api.wheel_task.borrow_mut().take();
                    let options = api.options();
                    if !options.disabled && options.drag && api.drag.get().is_none() {
                        api.settle_scroll(event, cx);
                    }
                }
            });
        })));
}

/// Declares the viewport slot.
#[derive(Debug)]
pub struct ViewportPart;
impl PartSpec for ViewportPart {
    type Primitive = CarouselApi;
    type Props = CarouselViewportProps;
    type State = CarouselViewportState;
    fn slot() -> SlotDefinition<CarouselApi, CarouselViewportProps, CarouselViewportState> {
        SlotDefinition::new(
            "viewport",
            |state: &CarouselStore, part: &Context<CarouselViewportProps>| CarouselViewportState {
                orientation: state.orientation,
                dragging: part.instance.drag.get().is_some(),
            },
        )
        .roles(&[Role::ScrollView])
        .attrs(|state: &CarouselStore, _| Attrs {
            // GPUI needs a role to expose the focused viewport to AccessKit.
            role: (!state.disabled).then_some(Role::ScrollView),
            ..Default::default()
        })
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
        if (!instance.options().drag || instance.options().disabled)
            && let Some(binding) = api.binding.get()
        {
            binding.cancel(window, cx);
        }
        if instance.options().disabled {
            return mount.build(window, cx);
        }
        // A supplied GPUI handle lets the app reveal a slide directly.
        let scroll = mount
            .tracked_scroll()
            .unwrap_or_else(|| mount.context().handle.scroll().clone());
        api.tracked_scroll.replace(Some(scroll.clone()));
        if api.motion.get().is_some() {
            window.request_animation_frame();
        }
        let weak = Rc::downgrade(&instance);
        let release = weak.clone();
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
                move |_, (), window, _| {
                    // DragBinding reports only a position. Capture the original
                    // release before the binding consumes it.
                    let mouse = release.clone();
                    window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, _| {
                        if phase.capture()
                            && event.button == gpui::MouseButton::Left
                            && let Some(api) = mouse.upgrade()
                            && api.drag.get().is_some()
                        {
                            api.release_event
                                .replace(Some(InputEvent::MouseUp(event.clone())));
                        }
                    });
                    window.on_mouse_event(move |event: &gpui::TouchDragEvent, phase, _, _| {
                        if phase.capture()
                            && event.phase == gpui::TouchPhase::Ended
                            && let Some(api) = release.upgrade()
                            && api.drag.get().is_some()
                        {
                            api.release_event
                                .replace(Some(InputEvent::TouchDrag(event.clone())));
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        );
        let mount = mount.style(|part| part.overflow_hidden().track_scroll(&scroll));
        let mount = if instance.options().drag {
            let binding = instance
                .binding
                .get_or_init(|| drag_binding(&instance))
                .clone();
            mount
                .child(binding.touch_handle(|_, _, _| true))
                .child(binding.listener())
                .style(|part| {
                    let owner = Rc::downgrade(&instance);
                    let press = binding.clone();
                    binding.keyboard(part.on_mouse_down(
                        gpui::MouseButton::Left,
                        move |event, window, _| {
                            // A GPUI focusable slide prevents the default on mouse
                            // down to keep its parent from taking focus. It can
                            // still start a drag, unlike a nested text editor.
                            if !window.last_input_was_touch()
                                && (!window.default_prevented()
                                    || owner.upgrade().is_some_and(|api| {
                                        api.context
                                            .parts()
                                            .all("item")
                                            .iter()
                                            .any(|slide| slide.focus().is_focused(window))
                                    }))
                            {
                                let _ = press.press(event);
                            }
                        },
                    ))
                })
        } else {
            mount
        };
        let weak = Rc::downgrade(&instance);
        mount
            .style(|part| {
                part.on_scroll(move |event, window, cx| {
                    if let Some(api) = weak.upgrade() {
                        wheel(&api, event, window, cx);
                    }
                })
            })
            .build_with_tab_stop(window, cx)
    }
}

/// The carousel's unstyled scrollport.
pub type CarouselViewport = PartElement<ViewportPart>;
impl CarouselViewport {
    /// Makes a scrolling viewport. The app supplies its dimensions.
    #[must_use]
    #[expect(clippy::new_without_default, reason = "matches other unstyled parts")]
    pub fn new() -> Self {
        Self::with_props(CarouselViewportProps::default())
    }

    /// Logical insets for page alignment along the scroll axis. GPUI has no
    /// CSS scroll-padding property to measure on the viewport.
    #[must_use]
    pub fn scroll_padding(self, start: gpui::Pixels, end: gpui::Pixels) -> Self {
        self.map_props(|props| {
            props.start = f32::from(start).max(0.);
            props.end = f32::from(end).max(0.);
        })
    }
}

/// Native scroll-padding measurements on the viewport.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarouselViewportProps {
    pub(super) start: f32,
    pub(super) end: f32,
}

/// Declares the content slot.
#[derive(Debug)]
pub struct ContentPart;
impl PartSpec for ContentPart {
    type Primitive = CarouselApi;
    type Props = ();
    type State = CarouselContentState;
    fn slot() -> SlotDefinition<CarouselApi, (), CarouselContentState> {
        SlotDefinition::new("content", |state: &CarouselStore, _| CarouselContentState {
            orientation: state.orientation,
        })
        .roles(&[Role::Group])
        .attrs(|state: &CarouselStore, _| Attrs {
            role: (!state.disabled).then_some(Role::Group),
            ..Default::default()
        })
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let playing = mount.context().instance.is_playing();
        let vertical =
            mount.context().instance.options().orientation == CarouselOrientation::Vertical;
        if mount.context().instance.options().disabled {
            return mount.build(window, cx);
        }
        mount
            .style(|part| {
                let part = if vertical {
                    part.flex().flex_col()
                } else {
                    part.flex()
                };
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
    fn provide(part: &Context<SharedString>) -> crate::kernel::Scope {
        if slide_visibility(&part.instance, &part.props).0 {
            part.around
                .clone()
                .with(Rc::new(crate::parts::SkipTabStops))
        } else {
            part.around.clone()
        }
    }

    fn key(props: &SharedString, _: &crate::kernel::Scope) -> SharedString {
        props.clone()
    }
    fn slot() -> SlotDefinition<CarouselApi, SharedString, CarouselItemState> {
        SlotDefinition::new(
            "item",
            |state: &CarouselStore, part: &Context<SharedString>| {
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
                    index: if part.instance.options().horizontal_rtl() {
                        geometry.items.len() - 1 - index
                    } else {
                        index
                    } as isize,
                    active,
                    in_view: !part.instance.options().disabled
                        && slide_in_view(left + shift, right + shift, offset, geometry.extent),
                }
            },
        )
        .props(PropSchema::default().with("id", PropKind::Id))
        .roles(&[Role::Group])
        .attrs(|state, part| {
            if state.disabled {
                return Attrs::default();
            }
            let items = &part.instance.geometry.borrow().items;
            let label = items
                .iter()
                .position(|(key, _, _)| key == &*part.props)
                .map(|i| {
                    let n = if part.instance.options().horizontal_rtl() {
                        items.len() - i
                    } else {
                        i + 1
                    };
                    format!("{n} of {}", items.len()).into()
                });
            Attrs {
                role: Some(Role::Group),
                label,
                ..Default::default()
            }
        })
        .focusable(|_, _| Focusable::Programmatic)
        .bind_native(|part, window, cx| {
            let owner = Rc::downgrade(&part.instance);
            // Arbitrary GPUI children can register their own tab stops outside
            // the SDK. Also skip these when Tab enters from outside the viewport.
            let key = part.handle.key().clone();
            let handle = part.handle.focus().clone();
            let enter = window.on_focus_in(part.handle.focus(), cx, move |window, cx| {
                if let Some(api) = owner.upgrade()
                    && !handle.is_focused(window)
                    && slide_visibility(&api, &key) == (true, false)
                {
                    skip_peeks(&api, api.tab_backwards.get(), window, cx);
                }
            });
            let owner = Rc::downgrade(&part.instance);
            let blur = window.on_focus_out(part.handle.focus(), cx, move |_, window, cx| {
                if let Some(api) = owner.upgrade() {
                    api.context.notify(cx);
                    window.refresh();
                }
            });
            Subscription::new(move || drop((enter, blur)))
        })
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let shift = part.instance.item_shift(&part.props);
        let options = part.instance.options();
        let translation = match options.orientation {
            CarouselOrientation::Horizontal => (shift, 0.),
            CarouselOrientation::Vertical => (0., shift),
        };
        let (hidden, clipped) = if part.handle.focus().contains_focused(window, cx) {
            (false, false)
        } else {
            slide_visibility(part.instance.api(), &part.props)
        };
        let key = (*part.props).clone();
        // Keep the peek visible. A press pages to it without activating a
        // nested control. Drags still belong to the viewport's session.
        let mount = if hidden && !clipped {
            let owner = Rc::downgrade(&part.instance);
            let slide = key.clone();
            let cover = gpui::div()
                .id("carousel-peek")
                .absolute()
                .inset_0()
                .block_mouse_except_scroll()
                .on_click(move |event, window, cx| {
                    let Some(api) = owner.upgrade() else { return };
                    if window.default_prevented() {
                        return;
                    }
                    let page = {
                        let geometry = api.geometry.borrow();
                        let Some(index) = geometry.items.iter().position(|(k, _, _)| k == &slide)
                        else {
                            return;
                        };
                        geometry
                            .pages
                            .iter()
                            .position(|(range, _)| range.contains(&index))
                    };
                    if let Some(page) = page {
                        api.set_page(
                            page + 1,
                            CarouselPageOptions {
                                reason: Some(CarouselPageChangeReason::ItemPress),
                                event: Some(InputEvent::Click(event.clone())),
                            },
                            cx,
                        );
                    }
                });
            let cover = if options.drag
                && let Some(drag) = part.instance.binding.get()
            {
                drag.handle(cover)
            } else {
                cover
            };
            mount.child(cover)
        } else {
            mount
        };
        let mount = if options.disabled {
            mount
        } else {
            mount.style(|part| {
                part.flex_shrink_0().a11y_synthetic_children(|tree| {
                    tree.parent_node().set_role_description("slide");
                })
            })
        };
        let child = mount
            .translate(translation.0, translation.1)
            .build(window, cx);
        SlideVisibility {
            child,
            key,
            hidden,
            clipped,
        }
        .into_any_element()
    }
}
fn slide_visibility(api: &CarouselApi, key: &SharedString) -> (bool, bool) {
    if api.context.options().disabled {
        return (false, false);
    }
    let shift = api.item_shift(key);
    let geometry = api.geometry.borrow();
    let position = api.position();
    geometry
        .items
        .iter()
        .find(|(item, _, _)| item == key)
        .map_or((false, false), |(_, left, right)| {
            let offset = shift * (right - left);
            let (left, right) = (left + offset, right + offset);
            (
                !slide_in_view(left, right, position, geometry.extent),
                right <= position || left >= position + geometry.extent,
            )
        })
}

// Keep the same layout node and element IDs as slides cross the viewport.
struct SlideVisibility {
    child: AnyElement,
    key: SharedString,
    hidden: bool,
    clipped: bool,
}

impl gpui::Element for SlideVisibility {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        Some(format!("carousel-visibility-{}", self.key).into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<Role> {
        self.hidden.then_some(Role::Group)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        node.set_hidden();
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if !self.clipped {
            self.child.paint(window, cx);
        }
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
                SlotDefinition::new($slot, |state: &CarouselStore, _| CarouselStepState {
                    disabled: !state.root().$getter,
                })
                .present(enabled)
                .role(Role::Button)
                .focusable(|_, _| Focusable::Tab)
                .attrs(|state, _| Attrs {
                    disabled: !state.root().$getter,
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
            |state: &CarouselStore, part: &Context<CarouselControlProps>| CarouselPlayToggleState {
                playing: state.playing,
                paused: state.playing
                    && (part.instance.paused.get() || part.instance.drag.get().is_some()),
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
    let next = match directional_key(key.key.as_str(), part.instance.options().rtl) {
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
        SlotDefinition::new("indicator-group", |state: &CarouselStore, _| {
            CarouselIndicatorGroupState {
                page: state.page,
                page_count: state.page_count,
            }
        })
        .present(enabled)
        .role(Role::TabList)
        // IndicatorPart handles keydown through indicator_key.
        .keys(&[])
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
        SlotDefinition::new("indicator", |state: &CarouselStore, part| {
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
        .props(
            PropSchema::default()
                .with("id", PropKind::Id)
                .with("page", PropKind::Number),
        )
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
