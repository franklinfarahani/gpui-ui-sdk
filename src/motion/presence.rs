use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Size, StatefulInteractiveElement,
    Styled, Task, Window, accesskit, div, px,
};
use std::{cell::Cell, rc::Rc, time::Duration};
use web_time::Instant;

/// Easing and duration for the full span of a presence transition.
#[derive(Debug, Clone, Copy)]
pub struct PresenceMotion {
    /// Full travel duration.
    pub duration: Duration,
    /// Maps elapsed fraction to progress between the start and end values.
    pub easing: fn(f32) -> f32,
}

impl Default for PresenceMotion {
    fn default() -> Self {
        Self {
            duration: Duration::from_millis(180),
            easing: |t| t * t * (3.0 - 2.0 * t),
        }
    }
}

/// Lifecycle of animated content.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PresencePhase {
    /// Absent from the view tree.
    Hidden,
    /// Transitioning into view.
    Entering,
    /// Fully present.
    Shown,
    /// Kept in the view tree until the exit finishes.
    Exiting,
}

type Completion = Box<dyn FnOnce(&mut Window, &mut App)>;

struct Transition {
    start: Instant,
    duration: Duration,
    easing: fn(f32) -> f32,
    from: f32,
    to: f32,
    done: Option<Completion>,
}

impl std::fmt::Debug for Transition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transition")
            .field("start", &self.start)
            .field("duration", &self.duration)
            .field("easing", &self.easing)
            .field("from", &self.from)
            .field("to", &self.to)
            .finish_non_exhaustive()
    }
}

impl Transition {
    fn sample(&self, now: Instant) -> f32 {
        let fraction =
            now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32();
        let progress = (self.easing)(fraction.clamp(0.0, 1.0));
        (self.from + (self.to - self.from) * progress).clamp(0.0, 1.0)
    }
}

/// Observable native presence state and animation lifetime.
#[derive(Debug)]
pub struct Presence {
    target_visible: bool,
    revision: u64,
    transition: Option<Transition>,
    timer: Option<Task<()>>,
}

impl Presence {
    /// Creates initially settled presence state.
    #[must_use]
    pub fn new(visible: bool) -> Self {
        Self {
            target_visible: visible,
            revision: 0,
            transition: None,
            timer: None,
        }
    }

    /// Current phase of the animation.
    #[must_use]
    pub fn phase(&self) -> PresencePhase {
        match (self.target_visible, self.transition.is_some()) {
            (false, false) => PresencePhase::Hidden,
            (true, false) => PresencePhase::Shown,
            (true, true) => PresencePhase::Entering,
            (false, true) => PresencePhase::Exiting,
        }
    }

    /// Current visible fraction, usable for opacity or geometry.
    pub fn progress(&self, cx: &App) -> f32 {
        self.transition
            .as_ref()
            .map_or(if self.target_visible { 1.0 } else { 0.0 }, |transition| {
                transition.sample(cx.background_executor().now())
            })
    }

    /// Ends the active animation at its destination without calling its completion callback.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        self.transition = None;
        self.timer = None;
        cx.notify();
    }

    /// Wraps present content in a GPUI opacity layer.
    pub fn element(&self, content: impl IntoElement, cx: &App) -> Option<AnyElement> {
        (self.phase() != PresencePhase::Hidden).then(|| {
            div()
                .opacity(self.progress(cx))
                .child(content)
                .into_any_element()
        })
    }

    fn change(
        &mut self,
        visible: bool,
        motion: PresenceMotion,
        done: Option<Completion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if visible
            && self.target_visible
            && !motion.duration.is_zero()
            && !cx.reduce_motion()
            && let Some(transition) = &mut self.transition
        {
            transition.done = done;
            return;
        }
        let from = if visible && self.phase() == PresencePhase::Shown {
            0.0
        } else {
            self.progress(cx)
        };
        let to = if visible { 1.0 } else { 0.0 };
        self.target_visible = visible;
        self.revision += 1;
        let revision = self.revision;
        let weak = cx.weak_entity();
        self.timer = None;
        self.transition = None;
        let duration = motion.duration.mul_f32((to - from).abs());
        if duration.is_zero() || cx.reduce_motion() {
            cx.notify();
            if let Some(done) = done {
                window.defer(cx, move |window, cx| {
                    if weak
                        .upgrade()
                        .is_some_and(|state| state.read(cx).revision == revision)
                    {
                        done(window, cx);
                    }
                });
            }
            return;
        }
        let executor = cx.background_executor().clone();
        let start = executor.now();
        self.transition = Some(Transition {
            start,
            duration,
            easing: motion.easing,
            from,
            to,
            done,
        });
        self.timer = Some(cx.spawn_in(window, async move |weak, async_cx| {
            loop {
                let elapsed = executor.now().saturating_duration_since(start);
                let remaining = duration.saturating_sub(elapsed);
                if remaining.is_zero() {
                    break;
                }
                executor
                    .timer(remaining.min(Duration::from_millis(16)))
                    .await;
                if weak.update(async_cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
            let _ = async_cx.update(|window, cx| {
                let done = weak.update(cx, |state, cx| {
                    if state.revision != revision {
                        return None;
                    }
                    let done = state
                        .transition
                        .take()
                        .and_then(|transition| transition.done);
                    cx.notify();
                    done
                });
                if let Ok(Some(done)) = done
                    && weak
                        .upgrade()
                        .is_some_and(|state| state.read(cx).revision == revision)
                {
                    done(window, cx);
                }
            });
        }));
        cx.notify();
    }
}

/// Animates content into view. Already shown content restarts at zero.
/// Reversal starts from the current visible fraction. A running enter keeps
/// its trajectory and uses the latest completion callback.
#[doc(alias = "animateIn")]
pub fn animate_in(
    presence: &Entity<Presence>,
    motion: PresenceMotion,
    done: Option<Completion>,
    window: &mut Window,
    cx: &mut App,
) {
    presence.update(cx, |presence, cx| {
        presence.change(true, motion, done, window, cx)
    });
}

/// Keeps content present through its exit and calls completion when it can be removed.
#[doc(alias = "animateOut")]
pub fn animate_out(
    presence: &Entity<Presence>,
    motion: PresenceMotion,
    done: Option<Completion>,
    window: &mut Window,
    cx: &mut App,
) {
    presence.update(cx, |presence, cx| {
        presence.change(false, motion, done, window, cx)
    });
}

/// How an existing panel should open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PanelOpening {
    /// Initial mount without motion or a settle callback.
    Mount,
    /// Show immediately and notify that it settled.
    Instant,
    /// Animate into view and notify at the end.
    Animate,
}

type Settled = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type PanelCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// Controls panel transitions, focus return, and optional application find integration.
#[derive(Default)]
pub struct PanelOptions {
    /// Motion for opening and closing.
    pub motion: PresenceMotion,
    /// Focus target when closing a panel containing focus.
    pub trigger: Option<FocusHandle>,
    /// Called after an open or close settles.
    pub on_settled: Option<Settled>,
    /// Called after an animated exit request settles and content can be removed.
    pub on_exited: Option<PanelCallback>,
    /// Called when an application search asks to reveal this panel.
    pub on_reveal: Option<PanelCallback>,
}

impl std::fmt::Debug for PanelOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PanelOptions")
            .field("motion", &self.motion)
            .field("trigger", &self.trigger)
            .finish_non_exhaustive()
    }
}

/// Persistent state for a measured and animated GPUI panel.
#[derive(Debug)]
pub struct PanelBinding {
    options: PanelOptions,
    opening: PanelOpening,
    focus: FocusHandle,
    presence: Entity<Presence>,
    size: Rc<Cell<Option<Size<Pixels>>>>,
    _subscription: gpui::Subscription,
}

/// Binds a panel with an initial open state. An initially open panel starts fully shown.
#[doc(alias = "bindPanel")]
pub fn bind_panel(open: bool, options: PanelOptions, cx: &mut App) -> Entity<PanelBinding> {
    let presence = cx.new(|_| Presence::new(open));
    cx.new(|cx| PanelBinding {
        options,
        opening: PanelOpening::Mount,
        focus: cx.focus_handle(),
        size: Rc::default(),
        _subscription: cx.observe(&presence, |_, _, cx| cx.notify()),
        presence,
    })
}

impl Focusable for PanelBinding {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PanelBinding {
    pub(crate) fn set_motion(&mut self, motion: PresenceMotion) {
        self.options.motion = motion;
    }

    /// Current visibility phase.
    pub fn phase(&self, cx: &App) -> PresencePhase {
        self.presence.read(cx).phase()
    }

    /// Most recently measured natural content size.
    #[must_use]
    pub fn size(&self) -> Option<Size<Pixels>> {
        self.size.get()
    }

    /// Whether the panel is targeted to open.
    #[doc(alias = "isOpen")]
    pub fn is_open(&self, cx: &App) -> bool {
        self.presence.read(cx).target_visible
    }

    /// Whether the panel is still present for its exit animation.
    #[doc(alias = "isExiting")]
    pub fn is_exiting(&self, cx: &App) -> bool {
        self.phase(cx) == PresencePhase::Exiting
    }

    /// Whether application search can request that this panel open.
    #[must_use]
    #[doc(alias = "isFindable")]
    pub fn is_findable(&self) -> bool {
        self.options.on_reveal.is_some()
    }

    /// The opening mode of the current panel transition.
    #[must_use]
    pub fn opening(&self) -> PanelOpening {
        self.opening
    }

    /// The focus return target for a closing panel.
    #[must_use]
    pub fn trigger(&self) -> Option<&FocusHandle> {
        self.options.trigger.as_ref()
    }

    /// Observes panel changes until the returned subscription is dropped.
    pub fn subscribe(
        panel: &Entity<Self>,
        listener: impl FnMut(Entity<Self>, &mut App) + 'static,
        cx: &mut App,
    ) -> gpui::Subscription {
        cx.observe(panel, listener)
    }

    /// The callback invoked when a transition settles.
    #[must_use]
    pub fn settled(&self) -> Option<&Settled> {
        self.options.on_settled.as_ref()
    }

    /// The callback invoked when exit finishes and content can be removed.
    #[must_use]
    pub fn exited(&self) -> Option<&PanelCallback> {
        self.options.on_exited.as_ref()
    }

    /// Opens or closes the panel, returning focus to its trigger when appropriate.
    pub fn set_open(
        &mut self,
        open: bool,
        how: PanelOpening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.presence.read(cx);
        if current.target_visible == open && how != PanelOpening::Mount {
            return;
        }
        let revision = current.revision + 1;
        if open {
            self.opening = how;
        }
        if !open
            && self.focus.contains_focused(window, cx)
            && let Some(trigger) = &self.options.trigger
        {
            trigger.focus(window, cx);
        }
        let mut motion = self.options.motion;
        if how != PanelOpening::Animate {
            motion.duration = Duration::ZERO;
        }
        let settled = self.settled().cloned();
        let exited = (!open && how == PanelOpening::Animate)
            .then(|| self.exited().cloned())
            .flatten();
        let active = self.presence.downgrade();
        let done: Option<Completion> = (how != PanelOpening::Mount).then(|| {
            Box::new(move |window: &mut Window, cx: &mut App| {
                if let Some(exited) = &exited {
                    exited(window, cx);
                }
                if let Some(settled) = &settled
                    && active
                        .upgrade()
                        .is_some_and(|presence| presence.read(cx).revision == revision)
                {
                    settled(open, window, cx);
                }
            }) as Completion
        });
        if open {
            animate_in(&self.presence, motion, done, window, cx);
        } else {
            animate_out(&self.presence, motion, done, window, cx);
        }
    }

    /// Asks the owner to reveal a closed panel found by application search.
    pub fn reveal(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.phase(cx) != PresencePhase::Hidden {
            return false;
        }
        if let Some(reveal) = &self.options.on_reveal {
            reveal(window, cx);
            return true;
        }
        false
    }

    /// Lays out the panel's natural child at full height and clips it during the transition.
    pub fn element(
        &self,
        id: impl Into<ElementId>,
        content: impl IntoElement,
        cx: &App,
    ) -> Option<AnyElement> {
        let presence = self.presence.read(cx);
        let phase = presence.phase();
        if phase == PresencePhase::Hidden {
            return None;
        }
        let progress = presence.progress(cx);
        let size = self.size.clone();
        let mut panel = div()
            .overflow_hidden()
            .opacity(progress)
            .child(div().flex_none().child(content))
            .on_children_prepainted(move |children, window, _| {
                if let Some(child) = children.first()
                    && size.replace(Some(child.size)) != Some(child.size)
                {
                    window.request_animation_frame();
                }
            })
            .flex()
            .flex_col()
            .id(id)
            .track_focus(&self.focus)
            .role(accesskit::Role::Group);
        if phase != PresencePhase::Shown {
            panel = panel.h(self
                .size
                .get()
                .map_or(px(0.0), |size| size.height * progress));
        }
        Some(panel.into_any_element())
    }
}

/// Whether native find-in-page can reveal hidden elements.
///
/// GPUI has no browser find-in-page. A panel may expose an application search
/// callback through [`PanelOptions::on_reveal`].
#[must_use]
#[doc(alias = "supportsHiddenUntilFound")]
pub const fn supports_hidden_until_found() -> bool {
    false
}
