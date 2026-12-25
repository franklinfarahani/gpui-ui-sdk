//! Tooltip warm timing and nested hover restoration, scoped to a native window.

use super::{PopupBehavior, PopupChangeOptions, PopupController};
use crate::{kernel::ChangeReason, platform::Anchor};
use gpui::{App, Bounds, Global, Pixels, Point, Window, WindowId};
use std::{collections::HashMap, rc::Rc, time::Duration};
use web_time::Instant;

type Close = Box<dyn Fn(ChangeReason, &mut Window, &mut App)>;
type Reopen = Box<dyn Fn(ChangeReason, &mut Window, &mut App)>;

#[derive(Default)]
struct WarmGroup {
    active: Option<WarmPopup>,
    covered: Vec<WarmPopup>,
    closed_at: Option<Instant>,
    escaped: Vec<(usize, Bounds<Pixels>)>,
}

struct WarmPopup {
    id: usize,
    anchor: Option<Anchor>,
    focus: Option<gpui::FocusHandle>,
    is_open: Box<dyn Fn() -> bool>,
    is_mounted: Box<dyn Fn() -> bool>,
    close: Close,
    reopen: Reopen,
}

impl WarmPopup {
    fn inside(&self, outer: &Self) -> bool {
        let Some(inner) = self.anchor.as_ref().and_then(Anchor::rect) else {
            return false;
        };
        outer
            .anchor
            .as_ref()
            .and_then(Anchor::rect)
            .is_some_and(|bounds| {
                bounds != inner
                    && bounds.left() <= inner.left()
                    && bounds.top() <= inner.top()
                    && bounds.right() >= inner.right()
                    && bounds.bottom() >= inner.bottom()
            })
    }

    fn contains(&self, point: Point<Pixels>) -> bool {
        self.anchor
            .as_ref()
            .and_then(Anchor::rect)
            .is_some_and(|bounds| bounds.contains(&point))
    }
}

#[derive(Default)]
struct Groups(HashMap<(WindowId, bool), WarmGroup>);

impl Global for Groups {}

pub(super) fn delay(delay: Duration, window: &Window, cx: &App) -> Duration {
    let warm = cx
        .try_global::<Groups>()
        .and_then(|groups| groups.0.get(&(window.window_handle().window_id(), true)));
    if warm.is_some_and(|group| {
        group.active.as_ref().is_some_and(|popup| (popup.is_open)())
            || group.closed_at.is_some_and(|at| {
                cx.background_executor().now().saturating_duration_since(at)
                    < Duration::from_millis(400)
            })
    }) {
        Duration::ZERO
    } else {
        delay
    }
}

pub(super) fn has_escape_guard(window: &Window, cx: &App) -> bool {
    cx.try_global::<Groups>()
        .and_then(|groups| groups.0.get(&(window.window_handle().window_id(), true)))
        .is_some_and(|group| !group.escaped.is_empty())
}

pub(super) fn moved_after_escape(position: Point<Pixels>, window: &Window, cx: &mut App) {
    if has_escape_guard(window, cx)
        && let Some(group) = cx
            .global_mut::<Groups>()
            .0
            .get_mut(&(window.window_handle().window_id(), true))
    {
        group
            .escaped
            .retain(|(_, bounds)| bounds.contains(&position));
    }
}

pub(super) fn hover_blocked<P, R>(
    controller: &PopupController<P, R>,
    window: &Window,
    cx: &App,
) -> bool {
    let id = Rc::as_ptr(&controller.0) as usize;
    cx.try_global::<Groups>()
        .and_then(|groups| groups.0.get(&(window.window_handle().window_id(), true)))
        .is_some_and(|group| {
            group.escaped.iter().any(|(escaped, bounds)| {
                *escaped == id && bounds.contains(&window.mouse_position())
            })
        })
}

pub(super) fn change<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    open: bool,
    reason: ChangeReason,
    replace: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let popup = controller.0.borrow();
    let tooltip = popup.preset.group;
    let hover_card = popup.preset.behavior == PopupBehavior::HoverCard;
    let anchor = popup.anchor.clone();
    let focus = (tooltip && popup.opening_reason == ChangeReason::TriggerFocus)
        .then(|| popup.trigger_focus.clone())
        .flatten();
    drop(popup);
    if !tooltip && !hover_card {
        return;
    }
    let id = Rc::as_ptr(&controller.0) as usize;
    let key = (window.window_handle().window_id(), tooltip);
    let now = cx.background_executor().now();
    let group = cx.default_global::<Groups>().0.entry(key).or_default();
    let current = group.active.as_ref().is_some_and(|active| active.id == id);

    if !open {
        if !current {
            return;
        }
        group.active = None;
        group.closed_at = Some(now);
        if reason != ChangeReason::TriggerHover {
            if tooltip && reason == ChangeReason::EscapeKey {
                group
                    .escaped
                    .extend(group.covered.iter().filter_map(|previous| {
                        let bounds = previous.anchor.as_ref()?.rect()?;
                        bounds
                            .contains(&window.mouse_position())
                            .then_some((previous.id, bounds))
                    }));
            }
            group.covered.clear();
            return;
        }
        while let Some(previous) = group.covered.pop() {
            if !(previous.is_mounted)() {
                continue;
            }
            if previous
                .focus
                .as_ref()
                .is_some_and(|focus| focus.is_focused(window))
            {
                (previous.reopen)(ChangeReason::TriggerFocus, window, cx);
                return;
            }
            if previous.contains(window.mouse_position()) {
                (previous.reopen)(ChangeReason::TriggerHover, window, cx);
                return;
            }
        }
        return;
    }
    if current
        || (!replace && group.active.as_ref().is_some_and(|popup| (popup.is_open)()))
        || (hover_card && !tooltip && reason != ChangeReason::TriggerHover)
    {
        return;
    }
    let previous = group.active.take();
    let popup = Rc::downgrade(&controller.0);
    let mounted = popup.clone();
    let target = popup.clone();
    let resume = popup.clone();
    let active = WarmPopup {
        id,
        anchor,
        focus,
        is_open: Box::new(move || {
            popup
                .upgrade()
                .is_some_and(|popup| popup.borrow().state.open)
        }),
        is_mounted: Box::new(move || {
            mounted
                .upgrade()
                .is_some_and(|popup| popup.borrow().mounts > 0)
        }),
        close: Box::new(move |reason, window, cx| {
            if let Some(popup) = target.upgrade() {
                PopupController(popup).close(
                    PopupChangeOptions {
                        reason: Some(reason),
                        event: None,
                    },
                    None,
                    window,
                    cx,
                );
            }
        }),
        reopen: Box::new(move |reason, window, cx| {
            if let Some(popup) = resume.upgrade() {
                PopupController(popup).change(
                    true,
                    PopupChangeOptions {
                        reason: Some(reason),
                        event: None,
                    },
                    None,
                    window,
                    cx,
                );
            }
        }),
    };
    let previous_is_outer = reason == ChangeReason::TriggerHover
        && previous
            .as_ref()
            .is_some_and(|outer| (outer.is_open)() && active.inside(outer));
    if !previous_is_outer && previous.is_some() {
        group.covered.clear();
    }
    group.active = Some(active);
    if let Some(previous) = previous {
        let close = match reason {
            ChangeReason::TriggerFocus => ChangeReason::FocusOut,
            ChangeReason::TriggerHover => ChangeReason::TriggerHover,
            ChangeReason::TriggerPress => ChangeReason::OutsidePress,
            _ => ChangeReason::Imperative,
        };
        (previous.close)(close, window, cx);
        if previous_is_outer {
            let group = cx.default_global::<Groups>().0.entry(key).or_default();
            group.covered.push(previous);
        }
    }
}
