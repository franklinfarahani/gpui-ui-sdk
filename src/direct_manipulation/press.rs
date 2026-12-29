use crate::motion::Listen;
use gpui::{
    AnyElement, App, AppContext, Context, DispatchPhase, Element, ElementId, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, LongPressEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    StatefulInteractiveElement, Subscription, Task, TouchDragEvent, TouchPhase, Window, accesskit,
    div,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};
use web_time::Instant;

/// Native input that initiates a press.
#[derive(Clone, Debug)]
pub enum PressEvent {
    /// Primary pointer button.
    Mouse(MouseDownEvent),
    /// A tap recognized by GPUI and dispatched at touch release.
    Tap(MouseDownEvent),
    /// A native long press recognized after the platform touch slop and delay.
    Touch(LongPressEvent),
    /// A configured activation key.
    Keyboard(KeyDownEvent),
    /// Standalone accessibility or programmatic activation.
    Click,
}

impl PressEvent {
    fn matches_key(&self, key: &str) -> bool {
        matches!(self, Self::Keyboard(event) if event.keystroke.key == key)
    }
}

/// Why a press finished.
#[derive(Clone, Debug)]
pub enum HoldEnd {
    /// Released the mouse.
    MouseUp(MouseUpEvent),
    /// Released or canceled a native long press.
    Touch(LongPressEvent),
    /// Released the activation key.
    KeyUp(KeyUpEvent),
    /// Motion past tolerance or mouse release outside the window.
    MouseMove(MouseMoveEvent),
    /// Escape canceled the press.
    Escape(KeyDownEvent),
    /// Focus left the control or its window.
    Blur,
    /// A standalone activation finished.
    Click,
}

/// Source of a hold or repeat press.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HoldInput {
    /// Mouse button.
    #[doc(alias = "mouse")]
    Mouse,
    /// Touch gesture.
    #[doc(alias = "touch")]
    Touch,
    /// Pen contact reported by a native host.
    #[doc(alias = "pen")]
    Pen,
    /// Focused key press.
    #[doc(alias = "keyboard")]
    Keyboard,
    /// Accessibility or programmatic activation without a native down event.
    Click,
}

impl PressEvent {
    fn input(&self) -> HoldInput {
        match self {
            Self::Mouse(_) => HoldInput::Mouse,
            Self::Touch(_) | Self::Tap(_) => HoldInput::Touch,
            Self::Keyboard(_) => HoldInput::Keyboard,
            Self::Click => HoldInput::Click,
        }
    }
}

/// The native event and source of a press.
#[derive(Clone, Copy, Debug)]
pub struct HoldDetails<'a> {
    /// Event that started the press.
    pub event: &'a PressEvent,
    /// How this press started.
    pub input: HoldInput,
}

impl<'a> From<&'a PressEvent> for HoldDetails<'a> {
    fn from(event: &'a PressEvent) -> Self {
        Self {
            event,
            input: event.input(),
        }
    }
}

/// The native event and count of a repeat step.
#[derive(Clone, Copy, Debug)]
pub struct RepeatDetails<'a> {
    /// Event behind this step.
    pub event: &'a PressEvent,
    /// How this press started.
    pub input: HoldInput,
    /// One-based repeat count.
    pub count: usize,
}

/// The native event and final count of a repeat press.
#[derive(Clone, Copy, Debug)]
pub struct RepeatEndDetails<'a> {
    /// Event that ended the press.
    pub event: &'a HoldEnd,
    /// How this press started.
    pub input: HoldInput,
    /// Number of delivered steps.
    pub count: usize,
    // NumberInput must not refocus its field after a canceled repeat.
    pub(crate) canceled: bool,
}

/// Details of a completed press.
#[derive(Clone, Debug)]
pub struct HoldEndDetails {
    /// Input which started the press.
    pub input: HoldInput,
    /// Event which ended the press.
    pub event: HoldEnd,
    /// Whether the hold timer fired.
    pub held: bool,
    /// Whether the press was canceled.
    pub canceled: bool,
    // Only the Repeat adapter exposes the final count.
    count: usize,
}

type PressCallback = Rc<dyn Fn(HoldDetails<'_>, &mut Window, &mut App) -> bool>;
type StepCallback = Rc<dyn Fn(HoldDetails<'_>, usize, &mut Window, &mut App) -> bool>;
type EndCallback = Rc<dyn Fn(&HoldEndDetails, &mut Window, &mut App)>;
type RepeatCallback = Rc<dyn Fn(RepeatDetails<'_>, &mut Window, &mut App) -> bool>;
type RepeatEndCallback = Rc<dyn Fn(RepeatEndDetails<'_>, &mut Window, &mut App)>;
type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type Disabled = Rc<dyn Fn(&App) -> bool>;

fn activation_keys() -> Vec<String> {
    vec!["space".into(), "enter".into()]
}

/// Configures a short-click and long-press control.
pub struct BindHoldOptions {
    /// Time before the first hold callback. Touch uses GPUI’s native minimum delay.
    pub delay: Duration,
    /// Time between subsequent callbacks, when enabled.
    pub repeat: Option<Duration>,
    /// Pixel distance allowed before the hold starts.
    pub tolerance: f64,
    /// GPUI key names that activate the control.
    pub keys: Vec<String>,
    /// Evaluated at press start and at each timer tick.
    pub disabled: Option<Disabled>,
    /// Returns false to refuse the press.
    #[doc(alias = "onPress")]
    pub on_press: Option<PressCallback>,
    /// Receives the one-based hold count. False stops further ticks.
    #[doc(alias = "onHold")]
    pub on_hold: Option<StepCallback>,
    /// Called once on release or cancellation.
    #[doc(alias = "onEnd")]
    pub on_end: Option<EndCallback>,
    /// Called on short release inside or accessible activation.
    pub on_click: Option<ClickCallback>,
}

impl std::fmt::Debug for BindHoldOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BindHoldOptions")
            .field("delay", &self.delay)
            .field("repeat", &self.repeat)
            .field("tolerance", &self.tolerance)
            .field("keys", &self.keys)
            .finish_non_exhaustive()
    }
}

impl Default for BindHoldOptions {
    fn default() -> Self {
        Self {
            delay: Duration::from_millis(500),
            repeat: None,
            tolerance: 10.0,
            keys: activation_keys(),
            disabled: None,
            on_press: None,
            on_hold: None,
            on_end: None,
            on_click: None,
        }
    }
}

/// Configures a control that steps on press and repeats after a delay.
pub struct BindRepeatOptions {
    /// Delay before repetition starts. Touch uses GPUI’s native minimum delay.
    pub delay: Duration,
    /// Interval between repeats.
    pub repeat: Duration,
    /// GPUI key names that activate the control.
    pub keys: Vec<String>,
    /// Evaluated at press start and at each repeat.
    pub disabled: Option<Disabled>,
    /// Returns false to refuse the press.
    #[doc(alias = "onPress")]
    pub on_press: Option<PressCallback>,
    /// Receives the one-based step number. False stops further repetition.
    #[doc(alias = "onStep")]
    pub on_step: Option<RepeatCallback>,
    /// Called once with the interaction's total step count.
    #[doc(alias = "onEnd")]
    pub on_end: Option<RepeatEndCallback>,
}

impl std::fmt::Debug for BindRepeatOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BindRepeatOptions")
            .field("delay", &self.delay)
            .field("repeat", &self.repeat)
            .field("keys", &self.keys)
            .finish_non_exhaustive()
    }
}

impl Default for BindRepeatOptions {
    fn default() -> Self {
        Self {
            delay: Duration::from_millis(400),
            repeat: Duration::from_millis(60),
            keys: activation_keys(),
            disabled: None,
            on_press: None,
            on_step: None,
            on_end: None,
        }
    }
}

#[derive(Debug)]
struct Press {
    input: PressEvent,
    lease: Weak<()>,
    count: usize,
    held: bool,
    inside: bool,
}

// The native element state stays alive across redraws and cached frames.
type PressLease = Rc<RefCell<Weak<()>>>;

struct MountedPress {
    child: AnyElement,
    id: ElementId,
    lease: PressLease,
}

impl Element for MountedPress {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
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
        id: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(id) = id {
            window.with_element_state::<(PressLease, Rc<()>), _>(id, |previous, _| {
                let (_, token) = previous
                    .filter(|(owner, _)| Rc::ptr_eq(owner, &self.lease))
                    .unwrap_or_else(|| (self.lease.clone(), Rc::new(())));
                self.lease.replace(Rc::downgrade(&token));
                ((), (self.lease.clone(), token))
            });
        }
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
        self.child.paint(window, cx);
    }
}

/// Persistent event and timer state for a native hold or repeat binding.
#[derive(Debug)]
pub struct PressBinding {
    options: BindHoldOptions,
    repeats_on_press: bool,
    lease: PressLease,
    focus: FocusHandle,
    press: Option<Press>,
    timer: Option<Task<()>>,
    suppressed_key: Option<String>,
    suppress_release: bool,
    touch_started: Option<Instant>,
    _subscriptions: [Subscription; 3],
}

/// Creates a hold binding. Attach it with `PressBinding::element`.
#[doc(alias = "bindHold")]
pub fn bind_hold(
    options: BindHoldOptions,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PressBinding> {
    bind(options, false, window, cx)
}

/// Creates a repeat binding. Attach it with `PressBinding::element`.
#[doc(alias = "bindRepeat")]
pub fn bind_repeat(
    options: BindRepeatOptions,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PressBinding> {
    bind(
        BindHoldOptions {
            delay: options.delay,
            repeat: Some(options.repeat),
            tolerance: f64::INFINITY,
            keys: options.keys,
            disabled: options.disabled,
            on_press: options.on_press,
            on_hold: options.on_step.map(|step| {
                Rc::new(
                    move |details: HoldDetails<'_>, count, window: &mut Window, cx: &mut App| {
                        step(
                            RepeatDetails {
                                event: details.event,
                                input: details.input,
                                count,
                            },
                            window,
                            cx,
                        )
                    },
                ) as StepCallback
            }),
            on_end: options.on_end.map(|end| {
                Rc::new(
                    move |details: &HoldEndDetails, window: &mut Window, cx: &mut App| {
                        end(
                            RepeatEndDetails {
                                event: &details.event,
                                input: details.input,
                                count: details.count,
                                canceled: details.canceled,
                            },
                            window,
                            cx,
                        );
                    },
                ) as EndCallback
            }),
            on_click: None,
        },
        true,
        window,
        cx,
    )
}

fn bind(
    options: BindHoldOptions,
    repeats_on_press: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PressBinding> {
    cx.new(|cx| {
        let focus = cx.focus_handle();
        let blur = cx.on_blur(&focus, window, |this: &mut PressBinding, window, cx| {
            this.finish(HoldEnd::Blur, true, window, cx);
            this.suppressed_key = None;
            this.touch_started = None;
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.finish(HoldEnd::Blur, true, window, cx);
                // The key may be released in another window.
                this.suppressed_key = None;
                this.touch_started = None;
            }
        });
        let owner = window.window_handle();
        let binding = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" || window.window_handle() != owner {
                return;
            }
            let _ = binding.update(cx, |this: &mut PressBinding, cx| {
                if this.finish(
                    HoldEnd::Escape(KeyDownEvent {
                        keystroke: event.keystroke.clone(),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    true,
                    window,
                    cx,
                ) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
        });
        PressBinding {
            options,
            repeats_on_press,
            lease: PressLease::default(),
            focus,
            press: None,
            timer: None,
            suppressed_key: None,
            suppress_release: false,
            touch_started: None,
            _subscriptions: [blur, activation, escape],
        }
    })
}

impl Focusable for PressBinding {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PressBinding {
    /// Whether a press is currently tracked.
    #[must_use]
    pub fn holding(&self) -> bool {
        self.press
            .as_ref()
            .is_some_and(|press| press.lease.strong_count() > 0)
    }

    /// Whether the current press crossed its hold delay.
    #[must_use]
    pub fn held(&self) -> bool {
        self.press
            .as_ref()
            .is_some_and(|press| press.held && press.lease.strong_count() > 0)
    }

    /// Stops the press and timer without an end callback.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.press = None;
        self.timer = None;
        self.suppressed_key = None;
        self.suppress_release = false;
        self.touch_started = None;
        cx.notify();
    }

    /// Performs a standalone activation, like an AccessKit click.
    pub fn activate(&self, window: &mut Window, cx: &mut App) {
        if self.disabled(cx) {
            return;
        }
        if self.repeats_on_press {
            if let Some(step) = &self.options.on_hold {
                step((&PressEvent::Click).into(), 1, window, cx);
            }
            if let Some(end) = &self.options.on_end {
                end(
                    &HoldEndDetails {
                        input: HoldInput::Click,
                        event: HoldEnd::Click,
                        count: 1,
                        held: false,
                        canceled: false,
                    },
                    window,
                    cx,
                );
            }
        } else if let Some(click) = &self.options.on_click {
            click(window, cx);
        }
    }

    fn disabled(&self, cx: &App) -> bool {
        self.options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(cx))
    }

    fn start(
        &mut self,
        input: PressEvent,
        inside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.holding()
            || self.disabled(cx)
            || self
                .options
                .on_press
                .as_ref()
                .is_some_and(|callback| !callback((&input).into(), window, cx))
        {
            return false;
        }
        self.focus.focus(window, cx);
        let mut press = Press {
            input,
            lease: self.lease.borrow().clone(),
            count: 0,
            held: false,
            inside,
        };
        let touch_held = matches!(press.input, PressEvent::Touch(_));
        let tap = matches!(press.input, PressEvent::Tap(_));
        let elapsed = if touch_held {
            self.touch_started.take().map_or(Duration::ZERO, |started| {
                cx.background_executor()
                    .now()
                    .saturating_duration_since(started)
            })
        } else {
            Duration::ZERO
        };
        let delay = self.options.delay.saturating_sub(elapsed);
        let already_held = touch_held && delay.is_zero();
        press.held = already_held;
        let repeat = if tap {
            false
        } else if already_held || (self.repeats_on_press && !touch_held) {
            (self.repeats_on_press && !press.inside) || step(&self.options, &mut press, window, cx)
        } else {
            true
        };
        self.press = Some(press);
        if !self.focus.is_focused(window) {
            self.finish(HoldEnd::Blur, true, window, cx);
        } else if repeat {
            let interval = self.options.repeat.filter(|duration| !duration.is_zero());
            let Some(delay) = (if already_held { interval } else { Some(delay) }) else {
                cx.notify();
                return true;
            };
            let executor = cx.background_executor().clone();
            let deadline = executor.now() + delay;
            self.timer = Some(cx.spawn_in(window, async move |weak, async_cx| {
                executor
                    .timer(deadline.saturating_duration_since(executor.now()))
                    .await;
                loop {
                    let repeating = async_cx
                        .update(|window, cx| {
                            weak.update(cx, |this, cx| this.tick(window, cx))
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    let Some(interval) = interval.filter(|_| repeating) else {
                        break;
                    };
                    executor.timer(interval).await;
                }
            }));
        }
        cx.notify();
        true
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.holding() {
            self.clear(cx);
            return false;
        }
        if !self.focus.is_focused(window) {
            self.finish(HoldEnd::Blur, true, window, cx);
            return false;
        }
        if self.disabled(cx) {
            return false;
        }
        let Some(press) = &mut self.press else {
            return false;
        };
        press.held = true;
        let repeat =
            (self.repeats_on_press && !press.inside) || step(&self.options, press, window, cx);
        if !self.focus.is_focused(window) {
            self.finish(HoldEnd::Blur, true, window, cx);
            return false;
        }
        cx.notify();
        repeat
    }

    fn finish(
        &mut self,
        end: HoldEnd,
        canceled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut press) = self.press.take() else {
            return false;
        };
        self.timer = None;
        if press.lease.strong_count() == 0 {
            return false;
        }
        if canceled {
            match &press.input {
                PressEvent::Mouse(_) => self.suppress_release = true,
                PressEvent::Keyboard(event) if self.focus.is_focused(window) => {
                    self.suppressed_key = Some(event.keystroke.key.clone());
                }
                PressEvent::Keyboard(_)
                | PressEvent::Click
                | PressEvent::Tap(_)
                | PressEvent::Touch(_) => {}
            }
        }
        let consume = press.held || canceled || self.repeats_on_press || self.disabled(cx);
        let may_click = matches!(
            end,
            HoldEnd::MouseUp(_) | HoldEnd::KeyUp(_) | HoldEnd::Touch(_)
        );
        if self.repeats_on_press
            && !press.held
            && !canceled
            && press.inside
            && may_click
            && matches!(press.input, PressEvent::Tap(_) | PressEvent::Touch(_))
            && !self.disabled(cx)
        {
            step(&self.options, &mut press, window, cx);
        }
        if let Some(callback) = &self.options.on_end {
            callback(
                &HoldEndDetails {
                    input: press.input.input(),
                    event: end,
                    held: press.held,
                    canceled,
                    count: press.count,
                },
                window,
                cx,
            );
        }
        if !consume
            && may_click
            && press.inside
            && !self.disabled(cx)
            && let Some(click) = &self.options.on_click
        {
            click(window, cx);
        }
        cx.notify();
        consume
    }

    fn move_mouse(
        &mut self,
        event: &MouseMoveEvent,
        inside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(press) = &mut self.press else {
            return;
        };
        let PressEvent::Mouse(down) = &press.input else {
            return;
        };
        press.inside = inside;
        let delta = event.position - down.position;
        let distance = f64::from(f32::from(delta.x)).hypot(f64::from(f32::from(delta.y)));
        if !event.dragging() {
            self.finish(HoldEnd::MouseMove(event.clone()), false, window, cx);
        } else if !press.held && distance > self.options.tolerance {
            self.finish(HoldEnd::MouseMove(event.clone()), true, window, cx);
        }
    }

    /// Places this binding around focusable button content with native pointer, key, and accessibility listeners.
    pub fn element(
        binding: &Entity<Self>,
        id: impl Into<ElementId>,
        content: impl IntoElement,
        cx: &App,
    ) -> AnyElement {
        Self::element_tab_stop(
            binding,
            id,
            content,
            !binding.read(cx).disabled(cx),
            None,
            cx,
        )
    }

    /// Wraps content with a host-supplied accessible name and Tab policy.
    /// An unavailable action may stay focusable while its binding blocks activation.
    pub fn element_tab_stop(
        binding: &Entity<Self>,
        id: impl Into<ElementId>,
        content: impl IntoElement,
        tab_stop: bool,
        label: Option<gpui::SharedString>,
        cx: &App,
    ) -> AnyElement {
        let this = binding.read(cx);
        let disabled = this.disabled(cx);
        let down = binding.downgrade();
        let key_down = down.clone();
        let key_up = down.clone();
        let activate = down.clone();
        let refused_tap = Rc::new(Cell::new(false));
        let refuse_tap = refused_tap.clone();
        let id = id.into();
        let mut target = div()
            .id(id.clone())
            .track_focus(&this.focus.clone().tab_stop(tab_stop))
            .role(accesskit::Role::Button);
        if let Some(label) = label {
            target = target.aria_label(label);
        }
        if disabled {
            target = target.a11y_synthetic_children(|tree| tree.parent_node().set_disabled());
        }
        let target = target
            .child(content)
            .on_a11y_action(accesskit::Action::Click, move |_, window, cx| {
                let _ = activate.update(cx, |this, cx| this.activate(window, cx));
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                if !window.default_prevented() {
                    let _ = down.update(cx, |this, cx| {
                        let touch = window.last_input_was_touch();
                        let input = if touch {
                            if this.touch_started.take().is_none() {
                                return;
                            }
                            PressEvent::Tap(event.clone())
                        } else {
                            PressEvent::Mouse(event.clone())
                        };
                        if !this.holding()
                            && !this.start(input, true, window, cx)
                            && this.repeats_on_press
                        {
                            if touch {
                                refuse_tap.set(true);
                            } else {
                                this.suppress_release = true;
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                }
            })
            .on_key_down(move |event, window, cx| {
                if window.default_prevented() {
                    return;
                }
                let _ = key_down.update(cx, |this, cx| {
                    let key = &event.keystroke.key;
                    let modifiers = event.keystroke.modifiers;
                    // A fresh down proves that the previous release was missed.
                    if !event.is_held && this.suppressed_key.as_ref() == Some(key) {
                        this.suppressed_key = None;
                    }
                    let consumed = if this.suppressed_key.as_ref() == Some(key)
                        || (this.options.keys.contains(key)
                            && this.holding()
                            && this.press.as_ref().is_some_and(|press| {
                                matches!(press.input, PressEvent::Keyboard(_))
                            })) {
                        true
                    } else if !this.focus.is_focused(window)
                        || event.is_held
                        || modifiers.alt
                        || modifiers.control
                        || modifiers.platform
                    {
                        false
                    } else if this.options.keys.contains(key) {
                        let started =
                            this.start(PressEvent::Keyboard(event.clone()), true, window, cx);
                        if !started && this.repeats_on_press {
                            this.suppressed_key = Some(key.clone());
                        }
                        started || this.repeats_on_press
                    } else {
                        false
                    };
                    if consumed {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
            })
            .on_key_up(move |event, window, cx| {
                let _ = key_up.update(cx, |this, cx| {
                    let key = &event.keystroke.key;
                    if this.suppressed_key.as_ref() == Some(key) {
                        this.suppressed_key = None;
                    } else if this
                        .press
                        .as_ref()
                        .is_some_and(|press| press.input.matches_key(key))
                    {
                        this.finish(HoldEnd::KeyUp(event.clone()), false, window, cx);
                    } else {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                });
            });
        let motion = binding.downgrade();
        let release = motion.clone();
        let child = Listen {
            child: target.into_any_element(),
            listener: Some(Box::new(move |hitbox, window, _| {
                let bounds = hitbox.bounds;
                let touch = motion.clone();
                let touch_origin = motion.clone();
                let touch_hitbox = hitbox.clone();
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.phase == TouchPhase::Started {
                        let _ = touch_origin.update(cx, |this, cx| {
                            this.touch_started = touch_hitbox
                                .is_hovered(window)
                                .then(|| cx.background_executor().now());
                        });
                    }
                });
                let fresh_press = motion.clone();
                // GPUI dispatches a recognized tap as adjacent down/up events.
                // The window's modality can still be touch at a later physical
                // mouse-up, so read it at the synthetic down.
                let tap_release = Rc::new(Cell::new(false));
                let tap_down = tap_release.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        tap_down.set(window.last_input_was_touch());
                        if !tap_down.get() {
                            let _ = fresh_press.update(cx, |this, _| this.suppress_release = false);
                        }
                    }
                });
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    if !phase.bubble() {
                        return;
                    }
                    let Some(binding) = touch.upgrade() else {
                        return;
                    };
                    if event.phase == TouchPhase::Started {
                        if !hitbox.is_hovered(window) || window.default_prevented() {
                            return;
                        }
                        let started = binding.update(cx, |this, cx| {
                            let started = this.touch_started.is_some()
                                && (event.position - event.start_position).magnitude()
                                    <= this.options.tolerance
                                && this.start(
                                    PressEvent::Touch(event.clone()),
                                    bounds.contains(&event.position),
                                    window,
                                    cx,
                                );
                            if !started {
                                this.touch_started = None;
                            }
                            started
                        });
                        if started {
                            window.capture_long_press(&binding);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    } else if window.has_long_press_capture(&binding) {
                        binding.update(cx, |this, cx| {
                            if let Some(press) = &mut this.press
                                && matches!(press.input, PressEvent::Touch(_))
                            {
                                press.inside = bounds.contains(&event.position);
                                let canceled = event.phase == TouchPhase::Cancelled
                                    || (!press.held
                                        && (event.position - event.start_position).magnitude()
                                            > this.options.tolerance);
                                if canceled || event.phase == TouchPhase::Ended {
                                    this.finish(
                                        HoldEnd::Touch(event.clone()),
                                        canceled,
                                        window,
                                        cx,
                                    );
                                }
                            }
                        });
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = motion.update(cx, |this, cx| {
                            this.move_mouse(event, bounds.contains(&event.position), window, cx);
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let _ = release.update(cx, |this, cx| {
                        let touch = tap_release.take();
                        let mut consume = if touch {
                            refused_tap.take()
                        } else {
                            std::mem::take(&mut this.suppress_release)
                        };
                        if let Some(press) = &mut this.press
                            && (match press.input {
                                PressEvent::Mouse(_) => !touch,
                                PressEvent::Tap(_) => touch,
                                _ => false,
                            })
                        {
                            press.inside = bounds.contains(&event.position);
                            consume |= if this.focus.is_focused(window) {
                                this.finish(HoldEnd::MouseUp(event.clone()), false, window, cx)
                            } else {
                                let consumed = this.finish(HoldEnd::Blur, true, window, cx);
                                this.suppress_release = false;
                                consumed
                            };
                        }
                        if consume {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                });
            })),
        }
        .into_any();
        MountedPress {
            child,
            id,
            lease: this.lease.clone(),
        }
        .into_any()
    }
}

fn step(options: &BindHoldOptions, press: &mut Press, window: &mut Window, cx: &mut App) -> bool {
    press.count += 1;
    options
        .on_hold
        .as_ref()
        .is_none_or(|callback| callback((&press.input).into(), press.count, window, cx))
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests {
    use super::*;
    use gpui::{
        InputEvent, Keystroke, Modifiers, Render, Styled, TestAppContext, TouchEvent, TouchId,
        point, px,
    };

    struct View(Entity<PressBinding>);

    impl Render for View {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            PressBinding::element(&self.0, "button", div().w(px(120.)).h(px(40.)), cx)
        }
    }

    #[gpui::test]
    fn a_touch_tap_cannot_release_a_held_mouse_button(cx: &mut TestAppContext) {
        let ends = Rc::new(Cell::new(0));
        let record = ends.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| {
            View(bind_hold(
                BindHoldOptions {
                    on_end: Some(Rc::new(move |end, _, _| {
                        assert_eq!(end.input, HoldInput::Mouse);
                        assert!(!end.canceled);
                        record.set(record.get() + 1);
                    })),
                    ..Default::default()
                },
                window,
                cx,
            ))
        });
        let position = point(px(20.), px(20.));
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| {
            for phase in [TouchPhase::Started, TouchPhase::Ended] {
                window.dispatch_event(
                    TouchEvent {
                        id: TouchId(1),
                        phase,
                        position,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
            }
            assert!(view.read(cx).0.read(cx).holding());
        });
        assert_eq!(ends.get(), 0);
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
        assert_eq!(ends.get(), 1);
    }

    #[gpui::test]
    fn a_new_key_press_replaces_a_canceled_press_with_a_missed_release(cx: &mut TestAppContext) {
        let ends = Rc::new(RefCell::new(Vec::new()));
        let record = ends.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| {
            View(bind_hold(
                BindHoldOptions {
                    on_end: Some(Rc::new(move |end, _, _| {
                        record.borrow_mut().push(end.canceled)
                    })),
                    ..Default::default()
                },
                window,
                cx,
            ))
        });
        cx.update(|window, cx| {
            view.read(cx).0.read(cx).focus_handle(cx).focus(window, cx);
            for (key, is_held) in [
                ("space", false),
                ("escape", false),
                ("space", true),
                ("space", false),
            ] {
                window.dispatch_event(
                    KeyDownEvent {
                        keystroke: Keystroke::parse(key).unwrap(),
                        is_held,
                        prefer_character_input: false,
                    }
                    .to_platform_input(),
                    cx,
                );
            }
            window.dispatch_event(
                KeyUpEvent {
                    keystroke: Keystroke::parse("space").unwrap(),
                }
                .to_platform_input(),
                cx,
            );
        });
        assert_eq!(*ends.borrow(), [true, false]);
    }
}
