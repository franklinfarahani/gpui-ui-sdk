use super::*;
use gpui::Div;

/// Options for an action button.
#[derive(Clone, Debug, Default)]
pub struct ToastActionProps {
    /// Replaces the toast's action callback.
    #[doc(alias = "onAction")]
    pub on_action: Option<ToastActionHandler>,
    /// Whether success dismisses the toast.
    pub dismiss: Option<bool>,
}

/// Options for a close button.
#[derive(Clone, Debug, Default)]
pub struct ToastCloseProps {
    /// Runs before dismissal. Pending work holds the countdown.
    pub action: Option<ToastActionHandler>,
}

/// Options for an action bound to a toast ID.
#[derive(Clone, Debug, Default)]
pub struct ToastRegionActionProps {
    /// The toast ID.
    pub toast: Option<SharedString>,
    /// Replaces the toast's callback.
    #[doc(alias = "onAction")]
    pub on_action: Option<ToastActionHandler>,
    /// Whether success dismisses the toast.
    pub dismiss: Option<bool>,
}

/// Options for a close button bound to a toast ID.
#[derive(Clone, Debug, Default)]
pub struct ToastRegionCloseProps {
    /// The toast ID.
    pub toast: Option<SharedString>,
    /// Runs before dismissal.
    pub action: Option<ToastActionHandler>,
}

/// Button state for a custom render function.
#[derive(Clone, Debug, Default)]
pub struct ToastButtonState {
    /// Whether its handler is still running.
    pub pending: bool,
    /// The error from its last failed activation.
    pub error: Option<SharedString>,
}

/// State of a toast action part.
pub type ToastRegionActionState = ToastButtonState;

/// State of a toast close part.
pub type ToastRegionCloseState = ToastButtonState;

/// State of a toast progress part.
#[derive(Clone, Copy, Debug)]
pub struct ToastProgressState {
    /// Whether the countdown has stopped or is held.
    pub paused: bool,
}

/// State of the progress part in the region.
pub type ToastRegionProgressState = ToastProgressState;

/// The region's progress feature.
#[derive(Clone, Copy, Debug)]
pub struct ToastProgress;

/// Opts into rendering toast countdown progress.
#[doc(alias = "toastProgress")]
pub const TOAST_PROGRESS: ToastProgress = ToastProgress;

/// Composes the toast list.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionList;
/// Composes one toast.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionRoot;
/// Composes the toast's title.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionTitle;
/// Composes the toast's description.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionDescription;
/// Composes the toast's progress.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionProgress;
/// Composes the toast's action.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionAction;
/// Composes the toast's close button.
#[derive(Clone, Copy, Debug)]
pub struct ToastRegionClose;

#[derive(Clone, Debug)]
struct Item {
    order: u64,
    state: ToastState,
    toast: Toast,
    progress: Option<f32>,
    running: bool,
    focus: FocusHandle,
    button_focus: [FocusHandle; 2],
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    layout_top: Rc<Cell<Pixels>>,
    button_bounds: Rc<Cell<[Option<Bounds<Pixels>>; 2]>>,
    exit_top: Option<Pixels>,
    offset: Point<Pixels>,
    action: ToastButtonState,
    close: ToastButtonState,
    announce_pending: bool,
}

/// Supplies one frame's toast state and unstyled elements to a render function.
#[derive(Debug)]
pub struct ToastRegionParts {
    entity: gpui::WeakEntity<ToastRegion>,
    state: ToastRegionState,
    focus: FocusHandle,
    label: SharedString,
    shortcut: Option<SharedString>,
    announcement: SharedString,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    items: Vec<Item>,
}

impl ToastRegionParts {
    pub(super) fn snapshot(region: &ToastRegion, cx: &Context<ToastRegion>) -> Self {
        let now = cx.background_executor().now();
        let expanded = region.expanded();
        let items: Vec<_> = region
            .items
            .iter()
            .filter(|item| item.visible || item.exit.is_some())
            .map(|item| {
                let leaving = item.exit.is_some();
                if !leaving {
                    item.bounds.set(None);
                    item.button_bounds.set([None; 2]);
                }
                let paused = item.lifetime.is_some() && item.countdown.is_none();
                let progress = item.lifetime.map(|total| {
                    let mut remaining = item.remaining.unwrap_or_default();
                    if let Some((start, _)) = &item.countdown {
                        remaining = remaining.saturating_sub(now.saturating_duration_since(*start));
                    }
                    if total.is_zero() {
                        0.
                    } else {
                        remaining.div_duration_f32(total).clamp(0., 1.)
                    }
                });
                let swipe = region
                    .swipe
                    .as_ref()
                    .filter(|swipe| swipe.id == item.id && !leaving)
                    .and_then(|swipe| swipe.axis.map(|axis| (axis, swipe.offset)))
                    .or_else(|| item.exit.as_ref().and_then(|exit| exit.swipe_offset));
                let offset = match swipe {
                    Some((SwipeAxis::Horizontal, distance)) => gpui::point(px(distance), px(0.)),
                    Some((SwipeAxis::Vertical, distance)) => gpui::point(px(0.), px(distance)),
                    None => gpui::point(px(0.), px(0.)),
                };
                let button = |button: ToastButton| {
                    let run = &item.buttons[button.index()];
                    ToastButtonState {
                        pending: run.task.is_some(),
                        error: run.error.clone(),
                    }
                };
                Item {
                    order: item.toast.order,
                    state: ToastState {
                        r#type: item.toast.r#type,
                        index: item.index,
                        front: item.index == 0,
                        expanded,
                        paused: paused && !leaving,
                        leaving,
                    },
                    toast: item.toast.clone(),
                    progress,
                    running: item.countdown.is_some(),
                    focus: item.focus.clone(),
                    button_focus: item.button_focus.clone(),
                    bounds: item.bounds.clone(),
                    layout_top: item.layout_top.clone(),
                    button_bounds: item.button_bounds.clone(),
                    exit_top: item.exit.as_ref().map(|exit| exit.top),
                    offset,
                    action: button(ToastButton::Action),
                    close: button(ToastButton::Close),
                    announce_pending: item.buttons.iter().any(|button| button.announced),
                }
            })
            .collect();
        Self {
            entity: cx.weak_entity(),
            state: ToastRegionState {
                side: region.options.side,
                align: region.options.align,
                expanded,
                toasts: items
                    .iter()
                    .map(|item| ToastItem {
                        toast: item.toast.clone(),
                        index: item.state.index,
                        leaving: item.state.leaving,
                    })
                    .collect(),
            },
            focus: region.focus.clone(),
            label: region.options.label.clone(),
            shortcut: region.options.shortcut.clone(),
            announcement: region.options.pending_announcement.clone(),
            bounds: region.region_bounds.clone(),
            items,
        }
    }

    /// State to use when composing the region.
    #[must_use]
    pub fn state(&self) -> &ToastRegionState {
        &self.state
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.items
            .iter()
            .find(|item| item.toast.id.as_ref() == id && !item.state.leaving)
            .or_else(|| self.items.iter().find(|item| item.toast.id.as_ref() == id))
    }

    /// The state of a toast in this frame.
    #[must_use]
    pub fn root_state(&self, id: &str) -> ToastState {
        self.item(id).map_or(
            ToastState {
                r#type: ToastType::Default,
                index: 0,
                front: false,
                expanded: self.state.expanded,
                paused: false,
                leaving: true,
            },
            |item| item.state,
        )
    }

    /// The action button's state.
    #[must_use]
    pub fn action_state(&self, id: &str) -> ToastButtonState {
        self.item(id)
            .map(|item| item.action.clone())
            .unwrap_or_default()
    }

    /// The close button's state.
    #[must_use]
    pub fn close_state(&self, id: &str) -> ToastButtonState {
        self.item(id)
            .map(|item| item.close.clone())
            .unwrap_or_default()
    }

    /// The displacement caused by a swipe.
    #[must_use]
    pub fn swipe_offset(&self, id: &str) -> Point<Pixels> {
        self.item(id).map(|item| item.offset).unwrap_or_default()
    }

    /// Binds an element to the region's focus, hover and landmark behavior.
    #[must_use]
    pub fn region(&self, element: Div) -> AnyElement {
        let active = self.items.iter().any(|item| !item.state.leaving);
        let visible = !self.items.is_empty();
        let bounds = self.bounds.clone();
        let entity = self.entity.clone();
        let tab = entity.clone();
        let announcements: Vec<_> = self
            .items
            .iter()
            .filter(|item| !item.state.leaving)
            .filter_map(|item| {
                let text = toast_text(&item.toast);
                (!text.is_empty()).then_some((
                    item.order,
                    item.toast.version,
                    item.toast.priority,
                    text,
                ))
            })
            .collect();
        let pending = (!self.announcement.is_empty()
            && self.items.iter().any(|item| item.announce_pending))
        .then(|| self.announcement.clone());
        let surface = element
            .id("toast-region")
            .debug_selector(|| "toast-region".into())
            .relative()
            .track_focus(&self.focus)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" && !window.default_prevented() {
                    let _ = tab.update(cx, |region, cx| {
                        region.tab_from_region(event.keystroke.modifiers.shift, window, cx)
                    });
                }
            })
            .when(active, |el| {
                el.role(Role::Region)
                    .aria_label(self.label.clone())
                    .a11y_synthetic_children(move |tree| {
                        for (order, version, priority, text) in announcements {
                            let role = if priority == ToastPriority::Assertive {
                                Role::Alert
                            } else {
                                Role::Status
                            };
                            let live = if priority == ToastPriority::Assertive {
                                gpui::accesskit::Live::Assertive
                            } else {
                                gpui::accesskit::Live::Polite
                            };
                            let mut announcement = gpui::accesskit::Node::new(role);
                            announcement.set_label(text);
                            announcement.set_live(live);
                            announcement.set_live_atomic();
                            tree.push_child(
                                tree.synthetic_node_id(("toast-announcement", order, version)),
                                announcement,
                            );
                        }
                        if let Some(pending) = pending {
                            let mut status = gpui::accesskit::Node::new(Role::Status);
                            status.set_label(pending.as_str());
                            status.set_live(gpui::accesskit::Live::Polite);
                            status.set_live_atomic();
                            tree.push_child(tree.synthetic_node_id("toast-pending"), status);
                        }
                    })
                    .when_some(self.shortcut.as_ref(), |el, shortcut| {
                        el.aria_keyshortcuts(crate::platform::aria_keyshortcuts(
                            shortcut,
                            Default::default(),
                        ))
                    })
            })
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, cx| {
                        let next = visible.then_some(area);
                        if bounds.replace(next) != next {
                            window.defer(cx, move |_, cx| {
                                let _ = entity.update(cx, |region, cx| {
                                    if region.hovered
                                        && !region
                                            .region_bounds
                                            .get()
                                            .is_some_and(|bounds| bounds.contains(&region.pointer))
                                    {
                                        region.hovered = false;
                                        region.sync_timers(cx);
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        if visible {
            crate::platform::bind_persistent_layer(surface)
        } else {
            surface.into_any_element()
        }
    }

    /// Gives the list an element identity.
    #[must_use]
    pub fn list(&self, element: Div) -> gpui::Stateful<Div> {
        element
            .id("toast-list")
            .debug_selector(|| "toast-list".into())
    }

    /// Binds one toast's focus, Escape, swipe and announcement behavior.
    #[must_use]
    pub fn root(&self, id: &str, element: Div) -> AnyElement {
        let Some(item) = self.item(id) else {
            return div().into_any_element();
        };
        let root = element
            .id(item.order)
            .relative()
            .left(item.offset.x)
            .top(item.offset.y);
        if item.state.leaving {
            return root
                .when_some(
                    item.exit_top
                        .filter(|_| self.items.iter().any(|item| !item.state.leaving)),
                    |el, top| el.absolute().top(top + item.offset.y).w_full(),
                )
                .into_any_element();
        }
        let down = self.entity.clone();
        let escape = self.entity.clone();
        let id = item.toast.id.clone();
        let swipe_id = id.clone();
        let bounds = item.bounds.clone();
        let layout_top = item.layout_top.clone();
        let region_bounds = self.bounds.clone();
        let y = item.offset.y;
        let dismissible = item.toast.dismissible;
        let name = toast_text(&item.toast);
        root.debug_selector(|| "toast-item".into())
            .track_focus(&item.focus)
            .tab_index(0)
            .role(Role::Group)
            .occlude()
            .when(!name.is_empty(), |el| el.aria_label(name))
            .when(dismissible, |el| {
                el.child(touch_target(
                    self.entity.clone(),
                    id.clone(),
                    item.button_bounds.clone(),
                ))
                .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                    if !window.last_input_was_touch() {
                        let _ = down.update(cx, |this, cx| {
                            this.begin_swipe(
                                &swipe_id,
                                event.position,
                                ToastSwipeInput::Mouse,
                                window,
                                cx,
                            );
                        });
                    }
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !window.default_prevented() {
                        window.prevent_default();
                        cx.stop_propagation();
                        let _ = escape.update(cx, |region, cx| {
                            region.close(
                                &id,
                                ToastDismissReason::EscapeKey,
                                Some(InputEvent::Key(event.clone())),
                                Some(window),
                                cx,
                            );
                        });
                    }
                })
            })
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, _, _| {
                        if area.size.height > px(0.) && area.size.width > px(0.) {
                            bounds.set(Some(area));
                        }
                        if let Some(region) = region_bounds.get() {
                            layout_top.set(area.top() - region.top() - y);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    /// Binds an element as the toast title.
    #[must_use]
    pub fn title(&self, _id: &str, element: Div) -> AnyElement {
        element.id("toast-title").into_any_element()
    }

    /// Binds an element as the toast description.
    #[must_use]
    pub fn description(&self, _id: &str, element: Div) -> AnyElement {
        element.id("toast-description").into_any_element()
    }

    /// Renders countdown progress for a timed toast.
    pub fn progress(
        &self,
        id: &str,
        render: impl FnOnce(f32, ToastProgressState) -> Div,
    ) -> AnyElement {
        if let Some(item) = self.item(id)
            && let Some(value) = item.progress
        {
            render(
                value,
                ToastProgressState {
                    paused: item.state.paused || item.state.leaving,
                },
            )
            .id("toast-progress")
            .when(item.running, |element| {
                element.child(
                    gpui::canvas(
                        |_, _, _| (),
                        |_, _, window, _| window.request_animation_frame(),
                    )
                    .absolute()
                    .size_0(),
                )
            })
            .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    /// Binds an action button or link.
    #[must_use]
    pub fn action(&self, id: &str, props: ToastActionProps, element: Div) -> AnyElement {
        self.button(
            id,
            ToastButton::Action,
            props,
            ToastCloseProps::default(),
            element,
        )
    }

    /// Binds a close or cancel button.
    #[must_use]
    pub fn close(&self, id: &str, props: ToastCloseProps, element: Div) -> AnyElement {
        self.button(
            id,
            ToastButton::Close,
            ToastActionProps::default(),
            props,
            element,
        )
    }

    fn button(
        &self,
        id: &str,
        button: ToastButton,
        action: ToastActionProps,
        close: ToastCloseProps,
        element: Div,
    ) -> AnyElement {
        let Some(item) = self.item(id) else {
            return div().into_any_element();
        };
        let id = item.toast.id.clone();
        let button_focus = item.button_focus[button.index()].clone();
        let state = match button {
            ToastButton::Action => item.action.clone(),
            ToastButton::Close => item.close.clone(),
        };
        let role = if button == ToastButton::Action
            && item
                .toast
                .action
                .as_ref()
                .is_some_and(|action| action.href.is_some())
        {
            Role::Link
        } else {
            Role::Button
        };
        let slot = match button {
            ToastButton::Action => "toast-action",
            ToastButton::Close => "toast-close",
        };
        let entity = self.entity.clone();
        let button_bounds = item.button_bounds.clone();
        let down = entity.clone();
        let swipe_id = id.clone();
        let sync = entity.clone();
        let order = item.order;
        let action_props = action.clone();
        let close_action = close.action.clone();
        element
            .id(slot)
            .when(!item.state.leaving, |el| {
                el.debug_selector(move || slot.into())
                    .track_focus(&button_focus)
                    .tab_index(0)
                    .role(role)
                    .when(state.pending, |el| {
                        el.a11y_synthetic_children(|tree| {
                            let node = tree.parent_node();
                            node.set_busy();
                            node.set_disabled();
                        })
                    })
                    .when_some(state.error, |el, error| el.aria_description(error))
                    .relative()
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |area, _, _, _| {
                                let mut next = button_bounds.get();
                                next[button.index()] = Some(area);
                                button_bounds.set(next);
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |_, _, window, cx| {
                                window.defer(cx, move |_, cx| {
                                    let _ = sync.update(cx, |region, _| {
                                        if let Some(item) = region
                                            .items
                                            .iter_mut()
                                            .find(|item| item.toast.order == order)
                                        {
                                            if button == ToastButton::Action {
                                                item.action_props = action_props;
                                            } else {
                                                item.close_action = close_action;
                                            }
                                        }
                                    });
                                });
                            },
                        )
                        .absolute()
                        .size_0(),
                    )
                    .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                        if !window.last_input_was_touch() {
                            let _ = down.update(cx, |region, cx| {
                                region.begin_swipe(
                                    &swipe_id,
                                    event.position,
                                    ToastSwipeInput::Mouse,
                                    window,
                                    cx,
                                );
                            });
                        }
                    })
                    .on_click(move |event, window, cx| {
                        // GPUI synthesizes a mouse down and up in one dispatch for a tap.
                        // The target's focus handler consumes the down event's default.
                        let tap = matches!(event, gpui::ClickEvent::Mouse(_))
                            && window.last_input_was_touch()
                            && button_focus.is_focused(window);
                        if window.default_prevented() && !tap {
                            return;
                        }
                        let event = if tap {
                            gpui::ClickEvent::Touch(gpui::TouchClickEvent {
                                position: event.position(),
                                tap_count: event.click_count(),
                                long_press: false,
                            })
                        } else {
                            event.clone()
                        };
                        let event = InputEvent::Click(event);
                        let _ = entity.update(cx, |region, cx| {
                            let _ = region.press_button(
                                &id,
                                button,
                                event.source(),
                                Some(event),
                                window,
                                cx,
                            );
                        });
                    })
            })
            .into_any_element()
    }

    pub(super) fn default_content(&self) -> AnyElement {
        self.region(div().child(
            self.list(div().children(self.state.toasts.iter().map(|item| {
                let toast = &item.toast;
                let id = &toast.id;
                self.root(
                    id,
                    div()
                        .children(
                            toast
                                .title
                                .clone()
                                .map(|title| self.title(id, div().child(title))),
                        )
                        .children(
                            toast
                                .description
                                .clone()
                                .map(|description| self.description(id, div().child(description))),
                        )
                        .children(toast.action.as_ref().map(|action| {
                            self.action(
                                id,
                                ToastActionProps::default(),
                                div().child(action.label.clone()),
                            )
                        }))
                        .children(toast.cancel.as_ref().map(|cancel| {
                            self.close(
                                id,
                                ToastCloseProps::default(),
                                div().child(cancel.label.clone()),
                            )
                        })),
                )
            }))),
        ))
        .into_any_element()
    }
}

fn toast_text(toast: &Toast) -> String {
    let title = toast.title.as_deref().unwrap_or_default();
    let description = toast.description.as_deref().unwrap_or_default();
    if title.is_empty() || description.is_empty() {
        return format!("{title}{description}");
    }
    let separator = if title.ends_with(['.', '!', '?', '。', '！', '？']) {
        " "
    } else {
        ". "
    };
    format!("{title}{separator}{description}")
}

fn touch_target(
    entity: gpui::WeakEntity<ToastRegion>,
    id: SharedString,
    buttons: Rc<Cell<[Option<Bounds<Pixels>>; 2]>>,
) -> impl IntoElement {
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if phase.bubble()
                    && event.phase == TouchPhase::Started
                    && !window.default_prevented()
                    && hitbox.is_hovered_at(event.start_position, window)
                {
                    let _ = entity.update(cx, |this, cx| {
                        let button = [ToastButton::Action, ToastButton::Close]
                            .into_iter()
                            .find_map(|button| {
                                buttons.get()[button.index()]
                                    .filter(|bounds| bounds.contains(&event.start_position))
                                    .map(|bounds| (button, bounds))
                            });
                        if this.begin_swipe(
                            &id,
                            event.start_position,
                            ToastSwipeInput::Touch(button),
                            window,
                            cx,
                        ) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

impl ToastRegionList {
    /// Binds a list element in this region.
    #[must_use]
    pub fn bind(parts: &ToastRegionParts, element: Div) -> gpui::Stateful<Div> {
        parts.list(element)
    }
}

impl ToastRegionRoot {
    /// Binds an element to the toast identified by `id`.
    #[must_use]
    pub fn bind(parts: &ToastRegionParts, id: &str, element: Div) -> AnyElement {
        parts.root(id, element)
    }
}

impl ToastRegionTitle {
    /// Binds an element as the title of `id`.
    #[must_use]
    pub fn bind(parts: &ToastRegionParts, id: &str, element: Div) -> AnyElement {
        parts.title(id, element)
    }
}

impl ToastRegionDescription {
    /// Binds an element as the description of `id`.
    #[must_use]
    pub fn bind(parts: &ToastRegionParts, id: &str, element: Div) -> AnyElement {
        parts.description(id, element)
    }
}

impl ToastRegionAction {
    /// Binds an action button with an explicit toast ID.
    #[must_use]
    pub fn bind(
        parts: &ToastRegionParts,
        props: ToastRegionActionProps,
        element: Div,
    ) -> AnyElement {
        if let Some(id) = props.toast {
            parts.action(
                &id,
                ToastActionProps {
                    on_action: props.on_action,
                    dismiss: props.dismiss,
                },
                element,
            )
        } else {
            div().into_any_element()
        }
    }
}

impl ToastRegionClose {
    /// Binds a close button with an explicit toast ID.
    #[must_use]
    pub fn bind(
        parts: &ToastRegionParts,
        props: ToastRegionCloseProps,
        element: Div,
    ) -> AnyElement {
        if let Some(id) = props.toast {
            parts.close(
                &id,
                ToastCloseProps {
                    action: props.action,
                },
                element,
            )
        } else {
            div().into_any_element()
        }
    }
}

impl ToastRegionProgress {
    /// Draws the remaining part of a finite countdown.
    pub fn bind(
        parts: &ToastRegionParts,
        id: &str,
        render: impl FnOnce(f32, ToastProgressState) -> Div,
    ) -> AnyElement {
        parts.progress(id, render)
    }
}
