//! Upstream: `testing` in `@ui-sdk/core`, `packages/core/src/testing.ts`.
//!
//! Native GPUI has no markup parser or document. [`mount`] builds a view in a
//! test window, and [`check_pattern`] reads a typed accessibility projection.
//! [`check_server`] compares two fresh windowless renders.
//!
//! ```
//! # use gpui_ui_sdk::{testing::*, text::TextInput};
//! # let mut cx = gpui::TestAppContext::single();
//! let mounted = mount(&mut cx, |window, cx| TextInput::new("Name", window, cx));
//! ```
//!
//! Native GPUI test windows, input simulation, and accessibility assertions.

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
mod dialog;
mod pattern;

pub use pattern::{Pattern, PatternNode, PatternSnapshot, check_pattern};

use gpui::{
    App, Context, Entity, EventEmitter, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels,
    PlatformInput, Point, Render, Subscription, TestAppContext, VisualContext as _,
    VisualTestContext, Window,
};
use serde_json::Value;
use std::{cell::RefCell, error::Error, fmt, rc::Rc, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

/// A collection of failed assertions from one check.
#[derive(Debug, PartialEq, Eq)]
pub struct CheckError {
    check: &'static str,
    problems: Vec<String>,
}

impl CheckError {
    /// Returns each failed assertion in the order it was checked.
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    fn finish(check: &'static str, problems: Vec<String>) -> Result<(), Self> {
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Self { check, problems })
        }
    }
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} found {} problem(s)", self.check, self.problems.len())?;
        for problem in &self.problems {
            write!(f, "\n- {problem}")?;
        }
        Ok(())
    }
}

impl Error for CheckError {}

/// Compares two fresh, windowless render projections and returns the first.
///
/// Construct the widget inside the closure on each call. The check detects
/// differences in output across runs. Native Rust cannot intercept clock,
/// randomness, or options reads made inside an arbitrary closure.
///
/// # Errors
///
/// Returns a [`CheckError`] showing both outputs when the two renders differ.
#[doc(alias = "checkServer")]
pub fn check_server<T: PartialEq + fmt::Debug>(
    mut render: impl FnMut() -> T,
) -> Result<T, CheckError> {
    let first = render();
    let second = render();
    if first == second {
        Ok(first)
    } else {
        Err(CheckError {
            check: "check_server",
            problems: vec![format!("fresh renders differ: {first:?} versus {second:?}")],
        })
    }
}

/// Records emitted GPUI events in their dispatch order until the log is dropped.
#[derive(Debug)]
pub struct EventLog<E> {
    events: Rc<RefCell<Vec<E>>>,
    _subscription: Subscription,
}

impl<E> EventLog<E> {
    /// Returns a copy of all recorded events.
    #[must_use]
    pub fn events(&self) -> Vec<E>
    where
        E: Clone,
    {
        self.events.borrow().clone()
    }

    /// Takes the recorded events and resumes recording into an empty log.
    #[must_use]
    pub fn take(&self) -> Vec<E> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
}

type AnnouncementLog = RefCell<Vec<gpui::SharedString>>;

// Like core's mount.ts, every live mount hears platform announcements. Weak
// references also release the log if the view factory unwinds.
#[derive(Default)]
struct AnnouncementLogs(Vec<std::rc::Weak<AnnouncementLog>>);

impl gpui::Global for AnnouncementLogs {}

pub(crate) fn record_announcement(text: &gpui::SharedString, cx: &App) {
    if let Some(logs) = cx.try_global::<AnnouncementLogs>() {
        for log in logs.0.iter().filter_map(std::rc::Weak::upgrade) {
            log.borrow_mut().push(text.clone());
        }
    }
}

/// A GPUI test window and its root view. Dropping the mount closes the window.
pub struct Mounted<V: Render + 'static> {
    root: Option<Entity<V>>,
    cx: VisualTestContext,
    announced: Rc<AnnouncementLog>,
}

impl<V: Render + 'static> std::fmt::Debug for Mounted<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mounted").finish_non_exhaustive()
    }
}

/// Builds a root view in a fresh GPUI test window and draws it.
///
/// # Panics
///
/// Panics if the view factory or rendering panics, or GPUI fails to return
/// the root of the window it just opened. A panic inside GPUI window creation
/// can leave the test app unusable. Dropping a successfully created mount
/// during a caller's unwind still closes its test window.
pub fn mount<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> Mounted<V> {
    let announced = Rc::default();
    cx.update(|app| {
        let logs = &mut app.default_global::<AnnouncementLogs>().0;
        logs.retain(|log| log.strong_count() != 0);
        logs.push(Rc::downgrade(&announced));
    });
    let handle = cx.add_window(build);
    let root = handle.root(cx).expect("mounted root must exist");
    let cx = VisualTestContext::from_window(handle.into(), cx);
    let mut mounted = Mounted {
        root: Some(root),
        cx,
        announced,
    };
    mounted.settle();
    mounted
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, app| window.draw(app).clear(app));
}

#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "input",
        sdk_focus = "listbox",
        sdk_focus = "menus",
        sdk_focus = "overlays",
        sdk_focus = "select"
    )
))]
pub(crate) fn tap(cx: &mut VisualTestContext, position: Point<Pixels>) {
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position,
            ..Default::default()
        });
    }
}

/// Runs ready work and advances the test clock through two frame intervals.
pub fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_millis(17));
        cx.run_until_parked();
        cx.update(|window, app| window.simulate_next_frame(app));
        redraw(cx);
        cx.run_until_parked();
    }
}

impl<V: Render + 'static> Mounted<V> {
    /// Returns the root entity for subscriptions and direct API access.
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        reason = "the handle is taken only during drop"
    )]
    pub fn root(&self) -> &Entity<V> {
        self.root.as_ref().expect("mounted root must exist")
    }

    // Exercise replacement in one window without adding a second public
    // update API. Consumers update the mounted view through its entity.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
    fn replace_root(&mut self, build: impl FnOnce(&mut Window, &mut Context<V>) -> V) {
        self.root = Some(
            self.cx
                .update(|window, app| window.replace_root(app, build)),
        );
        self.settle();
    }

    /// Returns the window context for advanced GPUI testing and subscriptions.
    pub fn context(&mut self) -> &mut VisualTestContext {
        &mut self.cx
    }

    /// Returns messages sent through [`crate::platform::announce`] in this test
    /// app since mounting, including repeats. This records requests, independently
    /// of live region rendering and screen reader delivery.
    #[must_use]
    pub fn announced(&self) -> Vec<gpui::SharedString> {
        self.announced.borrow().clone()
    }

    /// Records a native root event, such as an accepted change or announcement.
    pub fn record<E: Clone + 'static>(&mut self) -> EventLog<E>
    where
        V: EventEmitter<E>,
    {
        let events = Rc::new(RefCell::new(Vec::new()));
        let output = Rc::clone(&events);
        let root = self.root().clone();
        let subscription = self.cx.update(|_, app| {
            app.subscribe(&root, move |_, event: &E, _| {
                output.borrow_mut().push(event.clone());
            })
        });
        EventLog {
            events,
            _subscription: subscription,
        }
    }

    /// Reads the current root view with access to focus and app state.
    pub fn read<R>(&mut self, read: impl FnOnce(&V, &Window, &App) -> R) -> R {
        let root = self.root().clone();
        self.cx
            .update(|window, app| read(root.read(app), window, app))
    }

    /// Enable accessibility, settle a frame and inspect GPUI's native debug tree.
    /// The JSON format is owned by the GPUI version under test.
    ///
    /// # Panics
    ///
    /// Panics when GPUI returns a tree that isn't valid JSON.
    pub fn accessibility_tree(&mut self) -> Option<Value> {
        if !self.cx.update(|window, _| window.is_a11y_active()) {
            self.cx.simulate_accessibility_activation();
        }
        self.settle();
        self.cx
            .update(|window, _| window.debug_a11y_tree_json())
            .map(|json| serde_json::from_str(&json).expect("GPUI returned malformed tree JSON"))
    }

    /// Finds the center of a part tagged with a GPUI debug selector.
    pub fn part(&mut self, selector: &'static str) -> Option<Point<Pixels>> {
        self.cx.debug_bounds(selector).map(|bounds| bounds.center())
    }

    /// Dispatches a space-delimited sequence in GPUI notation, such as `shift-tab enter`,
    /// settling after each key release.
    ///
    /// # Panics
    ///
    /// Panics when a key isn't valid GPUI keystroke notation.
    pub fn keys(&mut self, keys: &str) {
        let os = self.cx.read(App::platform_info).os;
        let strokes = keys
            .split_whitespace()
            .map(|key| {
                Keystroke::parse_with_os(key, os)
                    .unwrap_or_else(|_| panic!("invalid GPUI key: {key}"))
            })
            .collect::<Vec<_>>();
        for stroke in strokes {
            self.dispatch_key(stroke, true);
        }
    }

    /// Types text into the focused view, preserving spaces and Unicode graphemes.
    pub fn type_text(&mut self, text: &str) {
        for grapheme in text.graphemes(true) {
            let key = match grapheme {
                " " => "space",
                "\n" | "\r\n" => "enter",
                "\t" => "tab",
                key => key,
            };
            self.dispatch_key(
                Keystroke {
                    modifiers: Modifiers::default(),
                    key: key.to_owned(),
                    key_char: Some(grapheme.to_owned()),
                },
                false,
            );
        }
    }

    fn dispatch_key(&mut self, mut stroke: Keystroke, navigate: bool) {
        let stroke = self.cx.update(|window, app| {
            if navigate
                && stroke.key == "tab"
                && !(Modifiers {
                    shift: false,
                    ..stroke.modifiers
                })
                .modified()
            {
                // dispatch_keystroke simulates IME input for Tab, which would
                // insert a tab instead of navigating out of an active editor.
                let previous = window.focused(app);
                let result = window.dispatch_event(
                    PlatformInput::KeyDown(gpui::KeyDownEvent {
                        keystroke: stroke.clone(),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    app,
                );
                if result.propagate && !result.default_prevented && previous == window.focused(app)
                {
                    if stroke.modifiers.shift {
                        window.focus_prev(app);
                    } else {
                        window.focus_next(app);
                    }
                }
            } else {
                // Keep the key character on release identical to GPUI's key-down.
                stroke = stroke.with_simulated_ime();
                window.dispatch_keystroke(stroke.clone(), app);
            }
            stroke
        });
        // GPUI may redraw before key-up, especially on a switch from touch
        // to keyboard. Let observers commit the edit from key-down first.
        self.cx.update(|window, app| {
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: stroke }), app);
        });
        self.settle();
    }

    /// Moves the pointer to the target position.
    pub fn hover(&mut self, position: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(position, None, Modifiers::default());
        self.settle();
    }

    /// Moves to a target and clicks it with the primary pointer button.
    pub fn click(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.cx.simulate_mouse_move(position, None, modifiers);
        self.cx.simulate_click(position, modifiers);
        self.settle();
    }

    /// Drags the primary pointer between two window positions.
    pub fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>, modifiers: Modifiers) {
        self.cx.simulate_mouse_move(from, None, modifiers);
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, modifiers);
        self.settle();
        let offset = to - from;
        let distance = f32::from(offset.x).hypot(f32::from(offset.y));
        let threshold = f32::from(crate::drag_and_drop::DRAG_THRESHOLD);
        let steps = ((distance / threshold).ceil() as usize).max(2);
        for step in 1..=steps {
            let next = from + offset * (step as f32 / steps as f32);
            self.cx
                .simulate_mouse_move(next, MouseButton::Left, modifiers);
        }
        self.settle();
        self.cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
        self.settle();
    }

    /// Runs scheduled work in the mounted window.
    pub fn settle(&mut self) {
        settle(&mut self.cx);
    }

    /// Closes the window and releases its root view.
    pub fn unmount(self) {}
}

impl<V: Render + 'static> Drop for Mounted<V> {
    fn drop(&mut self) {
        let unwinding = std::thread::panicking();
        if !unwinding {
            // Let the window-removal transaction release the root and its children.
            drop(self.root.take());
        }
        _ = self
            .cx
            .window_handle()
            .update(&mut self.cx, |_, window, _| window.remove_window());
        if !unwinding {
            self.cx.run_until_parked();
        }
    }
}

/// The reading direction supplied to the view factory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Left-to-right reading order.
    Ltr,
    /// Right-to-left reading order.
    Rtl,
}

/// Observable focus and public state for a directional check.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionOutcome {
    /// The logical identity of the focused part, if any.
    pub focus: Option<String>,
    /// The widget's public state.
    pub state: Value,
}

fn normalize_state(value: &mut Value, direction: Direction) {
    match value {
        Value::Object(fields) => {
            fields.remove("id");
            for (key, value) in fields {
                if direction == Direction::Rtl && matches!(key.as_str(), "direction" | "side") {
                    match value.as_str() {
                        Some("left") => *value = Value::String("right".into()),
                        Some("right") => *value = Value::String("left".into()),
                        _ => {}
                    }
                }
                normalize_state(value, direction);
            }
        }
        Value::Array(values) => {
            for value in values {
                normalize_state(value, direction);
            }
        }
        Value::String(text) => {
            if let Some(suffix) = text.strip_prefix("mount-") {
                let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    text.replace_range(5..6 + digits, "");
                }
            }
        }
        _ => {}
    }
}

/// Checks that horizontal arrows swap behavior under right-to-left reading order.
///
/// Builds a fresh view for each arrow and direction, then presses Tab and the
/// arrow. Unhandled Tab events use GPUI's native tab stops.
///
/// # Errors
///
/// Returns a [`CheckError`] if Right changes nothing in left-to-right order
/// or mirrored arrows end with different focus or state.
#[doc(alias = "checkDirection")]
pub fn check_direction<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl Fn(Direction, &mut Window, &mut Context<V>) -> V,
    snapshot: impl Fn(&V, &Window, &App) -> DirectionOutcome,
) -> Result<(), CheckError> {
    let mut press = |direction, arrow| {
        let mut view = mount(cx, |window, cx| build(direction, window, cx));
        view.keys("tab");
        let mut start = view.read(&snapshot);
        view.keys(arrow);
        let mut end = view.read(&snapshot);
        normalize_state(&mut start.state, direction);
        normalize_state(&mut end.state, direction);
        (start, end)
    };

    let mut problems = Vec::new();
    for (forward, mirrored) in [("right", "left"), ("left", "right")] {
        let (ltr_start, ltr_end) = press(Direction::Ltr, forward);
        let (_, rtl_end) = press(Direction::Rtl, mirrored);
        if forward == "right" && ltr_end == ltr_start {
            problems.push("Right changes neither focus nor state in left-to-right order".into());
            break;
        }
        if ltr_end.focus != rtl_end.focus {
            problems.push(format!(
                "{forward} in LTR focuses {:?}, but {mirrored} in RTL focuses {:?}",
                ltr_end.focus, rtl_end.focus,
            ));
        }
        if ltr_end.state != rtl_end.state {
            problems.push(format!(
                "{forward} in LTR leaves state {}, but {mirrored} in RTL leaves state {}",
                ltr_end.state, rtl_end.state,
            ));
        }
    }
    CheckError::finish("check_direction", problems)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
mod tests {
    use super::*;
    use gpui::{
        FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseMoveEvent,
        Orientation, ParentElement, Role, StatefulInteractiveElement, Styled, Toggled, div, point,
        prelude::FluentBuilder, px,
    };
    use serde_json::json;

    struct Fixture {
        focus: FocusHandle,
        checked: bool,
        direction: Direction,
        reversed: bool,
        position: i32,
        text: String,
        moves: Vec<Point<Pixels>>,
    }

    impl EventEmitter<bool> for Fixture {}

    impl Fixture {
        fn new(cx: &mut Context<Self>, direction: Direction, reversed: bool) -> Self {
            Self {
                focus: cx.focus_handle().tab_stop(true),
                checked: false,
                direction,
                reversed,
                position: 0,
                text: String::new(),
                moves: Vec::new(),
            }
        }

        fn pattern(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut node = PatternNode::new("checkbox", Role::CheckBox);
            node.name = "Include archived".into();
            node.focus = Some(self.focus.clone());
            node.tab_stop = true;
            node.toggled = Some(if self.checked {
                Toggled::True
            } else {
                Toggled::False
            });
            PatternSnapshot {
                nodes: vec![node],
                ..Default::default()
            }
        }

        fn outcome(&self, window: &Window, _: &App) -> DirectionOutcome {
            DirectionOutcome {
                focus: self.focus.is_focused(window).then(|| "checkbox".into()),
                state: json!({ "position": self.position }),
            }
        }
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .id("checkbox")
                    .debug_selector(|| "checkbox".into())
                    .w(px(120.))
                    .h(px(100.))
                    .track_focus(&self.focus)
                    .role(Role::CheckBox)
                    .aria_label("Include archived")
                    .aria_toggled(if self.checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.checked = !this.checked;
                        cx.emit(this.checked);
                        this.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "left" | "right" => {
                                let right = event.keystroke.key == "right";
                                let rtl = this.reversed && this.direction == Direction::Rtl;
                                this.position += if right ^ rtl { 1 } else { -1 };
                            }
                            _ => {
                                if let Some(text) = &event.keystroke.key_char {
                                    this.text.push_str(text);
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, _| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            this.moves.push(event.position);
                        }
                    })),
            )
        }
    }

    #[gpui::test]
    fn settle_runs_a_frame_requested_after_input(cx: &mut TestAppContext) {
        struct FrameFixture(FocusHandle, Vec<String>);

        impl Render for FrameFixture {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("frame")
                    .track_focus(&self.0)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, _| {
                        this.1.push(format!(
                            "down {}",
                            event.keystroke.key_char.as_deref().unwrap()
                        ));
                    }))
                    .on_key_up(cx.listener(|this, event: &KeyUpEvent, window, cx| {
                        if event.keystroke.key != "tab" {
                            this.1.push(format!(
                                "up {}",
                                event.keystroke.key_char.as_deref().unwrap()
                            ));
                            cx.on_next_frame(window, |this, _, _| this.1.push("frame".into()));
                        }
                    }))
            }
        }

        let mut view = mount(cx, |_, cx| {
            FrameFixture(cx.focus_handle().tab_stop(true), Vec::new())
        });
        view.keys("tab");
        view.keys("a b");
        view.read(|fixture, _, _| {
            assert_eq!(
                fixture.1,
                ["down a", "up a", "frame", "down b", "up b", "frame"]
            )
        });
        view.context().update(|window, _| {
            window.on_next_frame(|window, cx| window.blur(cx));
        });
        assert!(view.read(|fixture, window, _| fixture.0.is_focused(window)));
        view.settle();
        assert!(!view.read(|fixture, window, _| fixture.0.is_focused(window)));
    }

    #[gpui::test]
    fn reads_rendered_accessibility_nodes(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        let checkbox = |view: &mut Mounted<Fixture>| {
            let tree = view.accessibility_tree().unwrap();
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "CheckBox")
                .expect("rendered checkbox")["aria"]
                .clone()
        };
        let before = checkbox(&mut view);
        assert_eq!(before["label"], "Include archived");
        assert_eq!(before["toggled"], "False");
        let part = view.part("checkbox").unwrap();
        view.click(part, Modifiers::default());
        assert_eq!(checkbox(&mut view)["toggled"], "True");
    }

    #[gpui::test]
    fn unmount_accepts_a_window_already_closed_by_the_view(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        view.context().update(|window, _| window.remove_window());
        assert!(cx.read(|app| app.windows().is_empty()));
        view.unmount();
    }

    #[gpui::test]
    fn mounted_window_closes_when_the_callers_assertion_unwinds(cx: &mut TestAppContext) {
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _mounted = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
            assert_eq!(cx.read(|app| app.windows().len()), 1);
            panic!("example assertion failed");
        }));
        assert_eq!(
            failure.unwrap_err().downcast_ref::<&str>(),
            Some(&"example assertion failed")
        );
        cx.run_until_parked();
        assert!(cx.read(|app| app.windows().is_empty()));
        let mut next = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        next.keys("tab right");
        assert_eq!(next.read(|fixture, _, _| fixture.position), 1);
    }

    struct TracedRoot(&'static str);

    impl Render for TracedRoot {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let label = self.0;
            div().size_full().child(
                div()
                    .id("root")
                    .role(Role::Group)
                    .aria_label("Test fixture")
                    .child(
                        div().child(
                            div()
                                .id(label)
                                .role(Role::Button)
                                .aria_label(label)
                                .debug_selector(move || label.into())
                                .size(px(40.)),
                        ),
                    ),
            )
        }
    }

    #[gpui::test]
    fn replacement_releases_the_old_root_and_traverses_only_the_new_subtree(
        cx: &mut TestAppContext,
    ) {
        let releases = Rc::new(RefCell::new(Vec::new()));
        let root = |label, releases: Rc<RefCell<Vec<_>>>| {
            move |_: &mut Window, cx: &mut Context<TracedRoot>| {
                cx.on_release(move |_, _| releases.borrow_mut().push(label))
                    .detach();
                TracedRoot(label)
            }
        };
        let mut view = mount(cx, root("before", releases.clone()));
        let window = view.context().window_handle();
        assert!(view.part("before").is_some());
        view.replace_root(root("after", releases.clone()));
        assert_eq!(view.context().window_handle(), window);
        assert_eq!(releases.borrow().as_slice(), ["before"]);
        assert!(view.part("before").is_none());
        assert!(view.part("after").is_some());
        let tree = view.accessibility_tree().unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let mut pending = vec![tree["root"].as_str().unwrap()];
        let mut labels = Vec::new();
        while let Some(id) = pending.pop() {
            let node = &nodes[id];
            if let Some(label) = node["aria"]["label"].as_str() {
                labels.push(label);
            }
            if let Some(children) = node["children"].as_array() {
                pending.extend(children.iter().rev().map(|child| child.as_str().unwrap()));
            }
        }
        assert!(labels.contains(&"Test fixture"));
        assert!(labels.contains(&"after") && !labels.contains(&"before"));
        view.unmount();
        assert!(cx.read(|app| app.windows().is_empty()));
        assert_eq!(releases.borrow().as_slice(), ["before", "after"]);
    }

    #[gpui::test]
    fn direction_is_local_to_simultaneous_native_mounts(cx: &mut TestAppContext) {
        let mut ltr = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, false));
        let mut rtl = mount(cx, |_, cx| Fixture::new(cx, Direction::Rtl, false));
        assert_eq!(ltr.read(|view, _, _| view.direction), Direction::Ltr);
        assert_eq!(rtl.read(|view, _, _| view.direction), Direction::Rtl);
        assert_eq!(cx.read(|app| app.windows().len()), 2);
        rtl.unmount();
        assert_eq!(ltr.read(|view, _, _| view.direction), Direction::Ltr);
        assert_eq!(cx.read(|app| app.windows().len()), 1);
    }

    #[gpui::test]
    fn mounts_record_announcements_in_order_for_their_own_lifetime(cx: &mut TestAppContext) {
        use crate::platform::announce;
        let build = |_: &mut Window, cx: &mut Context<Fixture>| {
            announce("Ready", Default::default(), cx);
            Fixture::new(cx, Direction::Ltr, true)
        };
        let first = mount(cx, build);
        let second = mount(cx, build);
        cx.update(|app| {
            announce("", Default::default(), app);
            announce("Saved", Default::default(), app);
        });
        assert_eq!(first.announced(), ["Ready", "Ready", "Saved"]);
        assert_eq!(second.announced(), ["Ready", "Saved"]);
        let log = Rc::downgrade(&first.announced);
        first.unmount();
        assert!(log.upgrade().is_none());
        cx.update(|app| announce("Saved", Default::default(), app));
        assert_eq!(second.announced(), ["Ready", "Saved", "Saved"]);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn mounted_slider_records_live_changes_then_one_settlement(cx: &mut TestAppContext) {
        use crate::{
            agent::{Observation, RequestedChange},
            number::StepRange,
            slider::SliderBinding,
        };
        let mut view = mount(cx, |_, cx| {
            SliderBinding::sample("Volume", StepRange::new(0., 100., 1.).unwrap(), 0., cx)
        });
        let changes = view.record::<RequestedChange>();
        let track = view.context().debug_bounds("slider-track").unwrap();
        let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);
        view.drag(at(0.2), at(0.7), Modifiers::default());
        let events = changes.events();
        let (commit, steps) = events.split_last().unwrap();
        assert!(steps.len() > 1);
        assert!(
            steps
                .iter()
                .all(|event| event.mode == Some(Observation::Live))
        );
        assert_eq!(commit.mode, Some(Observation::Committed));
        assert_eq!(commit.previous, json!(0.0));
        assert_eq!(commit.value, json!(70.0));
        assert_eq!(commit.value, steps.last().unwrap().value);
    }

    #[gpui::test]
    fn native_click_typing_drag_and_teardown(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        let events = view.record::<bool>();
        let part = view.part("checkbox").expect("checkbox layout");
        view.click(part, Modifiers::default());
        assert!(view.read(|view, _, _| view.checked));
        assert_eq!(events.take(), [true]);
        view.type_text("a é 🧑‍💻");
        assert_eq!(view.read(|view, _, _| view.text.clone()), "a é 🧑‍💻");

        let to = point(px(90.), px(70.));
        view.drag(part, to, Modifiers::default());
        assert_eq!(view.read(|view, _, _| view.moves.last().copied()), Some(to));
        // The diagonal is just over 36 px, so it takes 13 moves at most 3 px apart.
        assert_eq!(view.read(|view, _, _| view.moves.len()), 13);
        view.drag(part, part + point(px(1.), px(0.)), Modifiers::default());
        assert_eq!(view.read(|view, _, _| view.moves.len()), 15);
        view.unmount();
        assert!(cx.read(|app| app.windows().is_empty()));
    }

    #[gpui::test]
    fn reports_accessibility_failures_and_restores_toggle_and_focus(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        check_pattern(&mut view, Pattern::Checkbox, Fixture::pattern).unwrap();
        assert!(!view.read(|view, _, _| view.checked));
        assert!(view.read(|_, window, app| window.focused(app).is_none()));

        let error = check_pattern(&mut view, Pattern::Checkbox, |view, window, cx| {
            let mut snapshot = view.pattern(window, cx);
            snapshot.nodes[0].name.clear();
            snapshot.nodes[0].controls.push("missing".into());
            snapshot
        })
        .unwrap_err();
        assert_eq!(error.problems().len(), 2);
        assert!(error.to_string().contains("needs an accessible name"));
        assert!(error.to_string().contains("invalid reference"));
    }

    #[gpui::test]
    fn direction_stops_after_the_first_pair_when_right_does_nothing(cx: &mut TestAppContext) {
        let mounts = std::cell::Cell::new(0);
        let error = check_direction(
            cx,
            |dir, _, cx| {
                mounts.set(mounts.get() + 1);
                Fixture::new(cx, dir, true)
            },
            |view, window, app| DirectionOutcome {
                state: json!({}),
                ..view.outcome(window, app)
            },
        )
        .unwrap_err();
        assert_eq!(mounts.get(), 2);
        assert_eq!(error.problems().len(), 1);
        assert!(
            error
                .to_string()
                .contains("changes neither focus nor state")
        );
        assert!(cx.read(|app| app.windows().is_empty()));
    }

    #[gpui::test]
    fn compares_both_arrows_on_fresh_mounts(cx: &mut TestAppContext) {
        // Public state alone is enough to observe movement without a focused part ID.
        check_direction(
            cx,
            |dir, _, cx| Fixture::new(cx, dir, true),
            |view, window, app| DirectionOutcome {
                focus: None,
                ..view.outcome(window, app)
            },
        )
        .unwrap();
        check_direction(
            cx,
            |dir, _, cx| Fixture::new(cx, dir, true),
            Fixture::outcome,
        )
        .unwrap();
        let error = check_direction(
            cx,
            |dir, _, cx| Fixture::new(cx, dir, false),
            Fixture::outcome,
        )
        .unwrap_err();
        assert_eq!(error.problems().len(), 2);
        assert!(error.to_string().contains("right in LTR"));
    }

    struct ListFixture {
        focus: FocusHandle,
        current: usize,
        home: bool,
        end: bool,
        arrows: bool,
        hidden_middle: bool,
    }

    impl ListFixture {
        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut root = PatternNode::new("options", Role::ListBox);
            root.name = "Options".into();
            root.focus = Some(self.focus.clone());
            root.tab_stop = true;
            root.active_descendant = Some(self.current.to_string());
            let mut nodes = vec![root];
            nodes.extend((0..3).map(|index| {
                let mut node = PatternNode::new(index.to_string(), Role::ListBoxOption);
                node.visible = !self.hidden_middle || index != 1;
                node.name = format!("Option {index}");
                node.parent = Some("options".into());
                node.selected = Some(self.current == index);
                node
            }));
            PatternSnapshot {
                nodes,
                orientation: Orientation::Vertical,
                ..Default::default()
            }
        }
    }

    impl Render for ListFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("listbox")
                .role(Role::ListBox)
                .aria_label("Options")
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    this.current = match event.keystroke.key.as_str() {
                        "down" if this.arrows => ((this.current + 1)..=2)
                            .find(|&index| !this.hidden_middle || index != 1)
                            .unwrap_or(this.current),
                        "up" if this.arrows => (0..this.current)
                            .rev()
                            .find(|&index| !this.hidden_middle || index != 1)
                            .unwrap_or(this.current),
                        "home" if this.home => 0,
                        "end" if this.end => 2,
                        _ => this.current,
                    };
                    cx.notify();
                }))
                .children(
                    (0..3)
                        .filter(|&index| !self.hidden_middle || index != 1)
                        .map(|index| {
                            div()
                                .id(index)
                                .role(Role::ListBoxOption)
                                .child(format!("Option {index}"))
                        }),
                )
        }
    }

    #[gpui::test]
    fn listbox_checks_active_descendant_navigation_and_endpoints(cx: &mut TestAppContext) {
        for (home, end, expected) in [
            (true, true, None),
            (true, false, Some("on end")),
            (false, true, Some("on home")),
        ] {
            let mut view = mount(cx, |_, cx| ListFixture {
                focus: cx.focus_handle().tab_stop(true),
                current: 0,
                home,
                end,
                arrows: true,
                hidden_middle: false,
            });
            let result = check_pattern(&mut view, Pattern::Listbox, ListFixture::snapshot);
            if let Some(diagnostic) = expected {
                assert!(result.unwrap_err().to_string().contains(diagnostic));
            } else {
                result.unwrap();
            }
        }
    }

    #[gpui::test]
    fn listbox_skips_an_unrendered_option_and_a_hidden_group(cx: &mut TestAppContext) {
        for hidden_group in [false, true] {
            let mut view = mount(cx, |_, cx| ListFixture {
                focus: cx.focus_handle().tab_stop(true),
                current: 0,
                home: true,
                end: true,
                arrows: true,
                hidden_middle: true,
            });
            check_pattern(&mut view, Pattern::Listbox, |list, window, app| {
                let mut snapshot = list.snapshot(window, app);
                if hidden_group {
                    let mut group = PatternNode::new("group", Role::Group);
                    group.parent = Some("options".into());
                    group.visible = false;
                    snapshot.nodes[2].visible = true;
                    snapshot.nodes[2].parent = Some("group".into());
                    snapshot.nodes.push(group);
                }
                snapshot
            })
            .unwrap();
            let tree = view.accessibility_tree().unwrap();
            let options = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["aria"]["role"] == "ListBoxOption")
                .count();
            assert_eq!(options, 2);
            view.keys("tab down");
            assert_eq!(view.read(|list, _, _| list.current), 2);
        }
    }

    #[gpui::test]
    fn reports_listbox_arrow_that_leaves_virtual_focus_in_place(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| ListFixture {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            home: true,
            end: true,
            arrows: false,
            hidden_middle: false,
        });
        let error = check_pattern(&mut view, Pattern::Listbox, ListFixture::snapshot).unwrap_err();
        assert_eq!(
            error.problems(),
            ["options did not move to 1 on down; focus stayed on 0"]
        );
    }

    #[gpui::test]
    fn reports_all_missing_listbox_semantics_together(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| ListFixture {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            home: true,
            end: true,
            arrows: true,
            hidden_middle: false,
        });
        let error = check_pattern(&mut view, Pattern::Listbox, |list, window, app| {
            let mut snapshot = list.snapshot(window, app);
            snapshot.nodes[0].name.clear();
            snapshot.nodes[1].selected = None;
            snapshot.nodes[1].tab_stop = true;
            snapshot
        })
        .unwrap_err();
        assert!(
            error
                .problems()
                .iter()
                .any(|problem| problem.contains("needs an accessible name"))
        );
        assert!(
            error
                .problems()
                .iter()
                .any(|problem| problem.contains("needs a selected state"))
        );
        assert!(
            error
                .problems()
                .iter()
                .any(|problem| problem.contains("needs exactly one tab stop"))
        );
    }

    #[derive(Clone, Copy)]
    enum RadioBehavior {
        ReadOnly,
        ChecksNext,
        ChecksSpace,
        ClearsChecked,
        DropsFocus,
    }

    struct RadioFixture {
        handles: [FocusHandle; 2],
        checked: Option<usize>,
        behavior: RadioBehavior,
    }

    impl RadioFixture {
        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut group = PatternNode::new("size", Role::RadioGroup);
            group.name = "Size".into();
            group.read_only = true;
            let mut nodes = vec![group];
            for (index, label) in ["Small", "Medium"].into_iter().enumerate() {
                let mut radio = PatternNode::new(label, Role::RadioButton);
                radio.name = label.into();
                radio.parent = Some("size".into());
                radio.focus = Some(self.handles[index].clone());
                radio.tab_stop = index == 0;
                radio.toggled = Some((self.checked == Some(index)).into());
                nodes.push(radio);
            }
            PatternSnapshot {
                nodes,
                ..Default::default()
            }
        }
    }

    impl Render for RadioFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("size")
                .role(Role::RadioGroup)
                .aria_label("Size")
                .children(
                    ["Small", "Medium"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, label)| {
                            div()
                                .id(index)
                                .track_focus(&self.handles[index])
                                .role(Role::RadioButton)
                                .aria_toggled((self.checked == Some(index)).into())
                                .child(label)
                                .on_key_down(cx.listener(
                                    move |this, event: &KeyDownEvent, window, cx| {
                                        if event.keystroke.key == "space"
                                            && matches!(this.behavior, RadioBehavior::ChecksSpace)
                                        {
                                            this.checked = Some(index);
                                            cx.notify();
                                        }
                                        if !matches!(
                                            event.keystroke.key.as_str(),
                                            "down" | "up" | "right" | "left"
                                        ) {
                                            return;
                                        }
                                        let target = 1 - index;
                                        match this.behavior {
                                            RadioBehavior::ReadOnly => {}
                                            RadioBehavior::ChecksNext
                                            | RadioBehavior::ChecksSpace => {
                                                this.checked = Some(target)
                                            }
                                            RadioBehavior::ClearsChecked => this.checked = None,
                                            RadioBehavior::DropsFocus => {
                                                window.blur(cx);
                                                return;
                                            }
                                        }
                                        this.handles[target].focus(window, cx);
                                        cx.notify();
                                    },
                                ))
                        }),
                )
        }
    }

    #[gpui::test]
    fn radio_checker_probes_space_before_moving_an_unchecked_group(cx: &mut TestAppContext) {
        for (behavior, read_only, diagnostic) in [
            (RadioBehavior::ChecksSpace, false, None),
            (
                RadioBehavior::ChecksNext,
                false,
                Some("Small should be checked after space"),
            ),
            (RadioBehavior::ReadOnly, true, None),
            (
                RadioBehavior::ChecksSpace,
                true,
                Some("Small did not stay unchecked on space"),
            ),
        ] {
            let mut view = mount(cx, |_, cx| RadioFixture {
                handles: [cx.focus_handle().tab_stop(true), cx.focus_handle()],
                behavior,
                checked: None,
            });
            let result = check_pattern(&mut view, Pattern::RadioGroup, |radio, window, cx| {
                let mut snapshot = radio.snapshot(window, cx);
                snapshot.nodes[0].read_only = read_only;
                snapshot
            });
            if let Some(message) = diagnostic {
                assert!(result.unwrap_err().to_string().contains(message));
            } else {
                result.unwrap();
            }
        }
    }

    #[gpui::test]
    fn radio_arrows_check_read_only_state_and_retained_focus(cx: &mut TestAppContext) {
        for (behavior, diagnostic) in [
            (RadioBehavior::ReadOnly, None),
            (
                RadioBehavior::ChecksNext,
                Some("Medium did not stay unchecked on down"),
            ),
            (
                RadioBehavior::ClearsChecked,
                Some("Small did not stay checked on down"),
            ),
            (
                RadioBehavior::DropsFocus,
                Some("size lost accessible focus on down"),
            ),
        ] {
            let mut view = mount(cx, |_, cx| RadioFixture {
                handles: [cx.focus_handle().tab_stop(true), cx.focus_handle()],
                behavior,
                checked: Some(0),
            });
            view.keys("tab");
            let result = check_pattern(&mut view, Pattern::RadioGroup, RadioFixture::snapshot);
            if let Some(diagnostic) = diagnostic {
                assert!(result.unwrap_err().to_string().contains(diagnostic));
            } else {
                result.unwrap();
                assert_eq!(view.read(|radio, _, _| radio.checked), Some(0));
            }
            assert!(view.read(|radio, window, _| radio.handles[0].is_focused(window)));
        }
    }

    #[gpui::test]
    fn radio_navigation_skips_unmounted_choice_and_keeps_focus_after_veto(cx: &mut TestAppContext) {
        use crate::radio::{
            Radio, RadioGroup, RadioGroupOptions, RadioGroupValueChangeReason,
            create_radio_group_controller,
        };

        struct Sizes(RadioGroupOptions);
        impl Render for Sizes {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                RadioGroup::with_options(self.0.clone())
                    .aria_label("Size")
                    .child(Radio::new("s").aria_label("Small").child("Small"))
                    .child(Radio::new("l").aria_label("Large").child("Large"))
            }
        }

        let controller = create_radio_group_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let observed = proposals.clone();
        let mut view = mount(cx, |_, _| {
            let mut options = RadioGroupOptions::default();
            options.default_value = Some("s".into());
            options.controller = Some(controller.clone());
            options.on_value_change = Some(Rc::new(move |value, details| {
                observed
                    .borrow_mut()
                    .push((value.clone(), details.interaction.reason));
                details.cancel();
            }));
            Sizes(options)
        });
        let focused_label = |view: &mut Mounted<Sizes>| {
            let tree = view.accessibility_tree().unwrap();
            for (name, checked) in [("Small", "True"), ("Large", "False")] {
                let node = tree["nodes"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find(|node| node["aria"]["label"] == name)
                    .unwrap();
                assert_eq!(node["aria"]["toggled"], checked, "{name}");
            }
            let focus = tree["gpui_focus"].as_str().unwrap();
            tree["nodes"][focus]["aria"]["label"].clone()
        };
        assert_eq!(
            controller.get_value().as_deref(),
            Some("s"),
            "initial mount"
        );
        view.keys("tab");
        view.settle();
        assert_eq!(focused_label(&mut view), "Small");
        assert_eq!(controller.get_value().as_deref(), Some("s"), "after tab");
        view.keys("down");
        view.settle();
        assert_eq!(focused_label(&mut view), "Large");
        assert_eq!(
            &*proposals.borrow(),
            &[(
                Some("l".into()),
                RadioGroupValueChangeReason::ListNavigation
            )]
        );
        assert_eq!(controller.get_value().as_deref(), Some("s"));
    }

    #[gpui::test]
    fn checks_switch_read_only_against_native_keyboard_events(cx: &mut TestAppContext) {
        use crate::agent::{AgentSwitch, CheckedChange, ToggleOptions};

        for (read_only, reported_read_only) in [(false, false), (true, true), (false, true)] {
            let mut view = mount(cx, |_, cx| {
                AgentSwitch::new(
                    "Wi-Fi",
                    ToggleOptions {
                        default_checked: Some(reported_read_only),
                        read_only,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let events = view.record::<CheckedChange<bool>>();
            view.keys("tab");
            assert!(view.read(|switch, window, app| switch.focus_handle(app).is_focused(window)));
            let result = check_pattern(&mut view, Pattern::Switch, |switch, _, app| {
                let mut node = PatternNode::new("wifi", Role::Switch);
                node.name = "Wi-Fi".into();
                node.focus = Some(switch.focus_handle(app));
                node.toggled = Some(switch.checked().into());
                node.read_only = reported_read_only;
                PatternSnapshot {
                    nodes: vec![node],
                    ..Default::default()
                }
            });
            if !reported_read_only {
                result.unwrap();
                assert_eq!(events.events().len(), 2);
            } else if read_only {
                result.unwrap();
                assert!(events.events().is_empty());
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.problems().len(), 1);
                assert!(
                    error
                        .to_string()
                        .contains("changed its checked state on Space")
                );
                assert_eq!(events.events().len(), 1);
            }
            assert!(view.read(|switch, window, app| switch.focus_handle(app).is_focused(window)));
            assert_eq!(view.read(|switch, _, _| switch.checked()), read_only);
        }
    }

    #[gpui::test]
    fn native_checkbox_pattern_checks_binary_mixed_and_read_only_states(cx: &mut TestAppContext) {
        use crate::{
            agent::{AgentCheckbox, ToggleOptions},
            forms::CheckedState,
        };
        for (initial, read_only) in [
            (CheckedState::Unchecked, false),
            (CheckedState::Indeterminate, false),
            (CheckedState::Unchecked, true),
        ] {
            let mut view = mount(cx, |_, cx| {
                AgentCheckbox::new(
                    "Accept",
                    ToggleOptions {
                        default_checked: Some(initial),
                        read_only,
                        ..Default::default()
                    },
                    cx,
                )
            });
            view.keys("tab");
            check_pattern(&mut view, Pattern::Checkbox, |checkbox, _, app| {
                let mut node = PatternNode::new("accept", Role::CheckBox);
                node.name = "Accept".into();
                node.read_only = read_only;
                node.focus = Some(checkbox.focus_handle(app));
                node.toggled = Some(match checkbox.checked() {
                    CheckedState::Indeterminate => Toggled::Mixed,
                    CheckedState::Checked => Toggled::True,
                    CheckedState::Unchecked => Toggled::False,
                });
                PatternSnapshot {
                    nodes: vec![node],
                    ..Default::default()
                }
            })
            .unwrap();

            assert!(
                view.read(|checkbox, window, app| checkbox.focus_handle(app).is_focused(window))
            );
            if initial == CheckedState::Indeterminate {
                assert_eq!(
                    view.read(|checkbox, _, _| checkbox.checked()),
                    CheckedState::Checked
                );
                view.keys("space");
            }
            assert_eq!(
                view.read(|checkbox, _, _| checkbox.checked()),
                CheckedState::Unchecked
            );
        }
    }

    use crate::tabs::{
        Tabs, TabsActivation, TabsController, TabsList, TabsOptions, TabsOrientation, TabsPanel,
        TabsPanelProps, TabsTab, TabsTabProps, TabsValueChangeReason, create_tabs_controller,
    };

    #[derive(Debug, Clone, PartialEq)]
    struct TabChanged(usize);
    struct SettingsTabs {
        controller: TabsController,
        options: TabsOptions,
        names: &'static [&'static str],
    }
    impl gpui::EventEmitter<TabChanged> for SettingsTabs {}
    impl SettingsTabs {
        fn new(
            names: &'static [&'static str],
            mut options: TabsOptions,
            cx: &mut Context<Self>,
        ) -> Self {
            let controller = create_tabs_controller();
            options.controller = Some(controller.clone());
            let owner = cx.weak_entity();
            let callback = options.on_value_change.take();
            options.on_value_change = Some(Rc::new(move |value, details, window, cx| {
                if let Some(callback) = &callback {
                    callback(value, details, window, cx);
                }
                if let Some(index) = names
                    .iter()
                    .position(|&name| Some(name) == value.as_deref())
                {
                    let _ = owner.update(cx, |_, cx| cx.emit(TabChanged(index)));
                }
            }));
            Self {
                controller,
                options,
                names,
            }
        }
        fn selected(&self) -> Option<usize> {
            let key = self.controller.get_value()?;
            self.names.iter().position(|name| **name == *key)
        }
        fn focused_index(&self, window: &Window) -> Option<usize> {
            let key = self.controller.focused_value(window)?;
            self.names.iter().position(|name| **name == *key)
        }
    }
    impl Render for SettingsTabs {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Tabs::with_options(self.options.clone())
                .id("settings")
                .w_full()
                .child(
                    TabsList::with_props(())
                        .aria_label("Settings")
                        .flex()
                        .w_full()
                        .when(
                            self.options.orientation == TabsOrientation::Vertical,
                            |list| list.flex_col(),
                        )
                        .children(self.names.iter().map(|&name| {
                            TabsTab::with_props(TabsTabProps {
                                value: name.into(),
                                disabled: false,
                            })
                            .flex_1()
                            .h(px(32.))
                            .child(name)
                        })),
                )
                .children(self.names.iter().map(|&name| {
                    let selector = format!("{}-panel", name.to_ascii_lowercase());
                    TabsPanel::with_props(TabsPanelProps {
                        value: name.into(),
                        ..Default::default()
                    })
                    .child(div().id(name).debug_selector(move || selector).child(name))
                }))
        }
    }

    #[gpui::test]
    fn direction_checker_compares_native_tabs_and_slider(cx: &mut TestAppContext) {
        use crate::{
            number::{StepRange, TrackDirection},
            slider::SliderBinding,
        };

        check_direction(
            cx,
            |direction, _, cx| {
                SettingsTabs::new(
                    &["Account", "Password", "Billing"],
                    TabsOptions {
                        default_value: Some(Some("Password".into())),
                        rtl: direction == Direction::Rtl,
                        ..Default::default()
                    },
                    cx,
                )
            },
            |tabs, window, _| DirectionOutcome {
                focus: tabs.focused_index(window).map(|index| index.to_string()),
                state: json!(tabs.selected()),
            },
        )
        .unwrap();

        check_direction(
            cx,
            |direction, _, cx| {
                let track = match direction {
                    Direction::Ltr => TrackDirection::LeftToRight,
                    Direction::Rtl => TrackDirection::RightToLeft,
                };
                SliderBinding::sample("Volume", StepRange::new(0., 100., 1.).unwrap(), 40., cx)
                    .sample_direction(track)
            },
            |slider, window, app| DirectionOutcome {
                focus: slider
                    .focus_handle(app)
                    .is_focused(window)
                    .then(|| "volume".into()),
                state: json!(slider.get_value().as_ref()[0]),
            },
        )
        .unwrap();
        assert!(cx.read(|app| app.windows().is_empty()));
    }

    #[gpui::test]
    fn native_tabs_restore_selection_with_direction_and_manual_activation(cx: &mut TestAppContext) {
        for (rtl, native_rtl, manual, start) in [
            (false, false, false, 0),
            (true, true, false, 1),
            (false, false, true, 0),
            (true, false, false, 0),
        ] {
            let mut view = mount(cx, |_, cx| {
                let names = &["Account", "Password", "Billing"];
                SettingsTabs::new(
                    names,
                    TabsOptions {
                        default_value: Some(Some(names[start].into())),
                        rtl: native_rtl,
                        orientation: if manual {
                            TabsOrientation::Vertical
                        } else {
                            TabsOrientation::Horizontal
                        },
                        activation: if manual {
                            TabsActivation::Manual
                        } else {
                            TabsActivation::Automatic
                        },
                        ..Default::default()
                    },
                    cx,
                )
            });
            view.keys("tab");
            let original_focus = view.read(|_, window, cx| window.focused(cx)).unwrap();
            let events = view.record::<TabChanged>();
            let result = check_pattern(&mut view, Pattern::Tabs, |tabs, window, app| {
                let mut root = PatternNode::new("tabs", Role::TabList);
                root.name = "Settings".into();
                let mut nodes = vec![root];
                for index in 0..3 {
                    let selected = tabs.selected() == Some(index);
                    let mut tab = PatternNode::new(format!("tab-{index}"), Role::Tab);
                    tab.name = ["Account", "Password", "Billing"][index].into();
                    tab.parent = Some("tabs".into());
                    tab.controls.push(format!("panel-{index}"));
                    tab.selected = Some(selected);
                    tab.tab_stop = selected;
                    if tabs.focused_index(window) == Some(index) {
                        tab.focus = window.focused(app);
                    }
                    let mut panel = PatternNode::new(format!("panel-{index}"), Role::TabPanel);
                    panel.visible = selected;
                    nodes.extend([tab, panel]);
                }
                PatternSnapshot {
                    nodes,
                    orientation: if manual {
                        Orientation::Vertical
                    } else {
                        Orientation::Horizontal
                    },
                    direction: if rtl { Direction::Rtl } else { Direction::Ltr },
                }
            });
            if rtl != native_rtl {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("did not move to tab-1 on left")
                );
                continue;
            }
            result.unwrap();
            let changes = events.take();
            assert_eq!(changes.first(), Some(&TabChanged((start + 1) % 3)));
            assert_eq!(changes.last(), Some(&TabChanged(start)));
            assert!(view.read(|_, window, _| original_focus.is_focused(window)));
            assert_eq!(view.read(|tabs, _, _| tabs.selected()), Some(start));
        }
    }

    #[gpui::test]
    fn slider_pattern_checks_read_only_arrow_behavior(cx: &mut TestAppContext) {
        use crate::{
            agent::RequestedChange,
            slider::{SliderBinding, SliderControl, SliderOptions, SliderThumb, SliderTrack},
        };
        for read_only in [true, false] {
            let mut view = mount(cx, |_, cx| {
                SliderBinding::new(
                    "Volume",
                    SliderOptions {
                        default_value: Some(30.0.into()),
                        read_only,
                        ..Default::default()
                    },
                    |slider| {
                        slider.child(
                            SliderControl::new().h_8().w_full().child(
                                SliderTrack::new()
                                    .relative()
                                    .size_full()
                                    .child(SliderThumb::new().size_4().aria_label("Volume")),
                            ),
                        )
                    },
                    cx,
                )
            });
            view.keys("tab");
            let events = view.record::<RequestedChange>();
            let result = check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
                let mut node = PatternNode::new("volume", Role::Slider);
                node.name = "Volume".into();
                node.focus = Some(slider.focus_handle(app));
                node.range = Some((0., 100., slider.get_value().as_ref()[0]));
                node.read_only = true;
                PatternSnapshot {
                    nodes: vec![node],
                    ..Default::default()
                }
            });
            if read_only {
                result.unwrap();
                assert!(events.events().is_empty());
                assert!(
                    view.read(|slider, window, app| slider.focus_handle(app).is_focused(window))
                );
                assert_eq!(
                    view.read(|slider, _, _| slider.get_value().as_ref()[0]),
                    30.
                );
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.problems().len(), 1);
                assert!(
                    error
                        .to_string()
                        .contains("changed its value from 30 to 31 on right")
                );
                assert_eq!(events.take()[0].value, 31.);
            }
        }
    }

    fn check_slider_range(cx: &mut TestAppContext, max: f64, step: f64, start: f64) {
        use crate::{agent::RequestedChange, number::StepRange, slider::SliderBinding};

        let range = StepRange::new(0., max, step).unwrap();
        let mut view = mount(cx, |_, cx| {
            SliderBinding::sample("Volume", range, start, cx)
        });
        let events = view.record::<RequestedChange>();
        assert!(events.events().is_empty());
        check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
            let mut thumb = PatternNode::new("slider", Role::Slider);
            thumb.name = "Volume".into();
            thumb.focus = Some(slider.focus_handle(app));
            thumb.range = Some((0., max, slider.get_value().as_ref()[0]));
            PatternSnapshot {
                nodes: vec![thumb],
                ..Default::default()
            }
        })
        .unwrap();

        let values: Vec<_> = events
            .take()
            .into_iter()
            .filter(|e| e.mode != Some(crate::agent::Observation::Committed))
            .map(|e| e.value.as_f64().unwrap())
            .collect();
        assert_eq!(values.first(), Some(&(start + step)));
        assert_eq!(values.last(), Some(&start));
        assert!(values.windows(2).any(|pair| pair == [max, 0.]));
        let tree = view.accessibility_tree().unwrap();
        let slider = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["role"] == "Slider")
            .expect("rendered slider");
        assert_eq!(slider["aria"]["numeric_value"], start);
        assert!(events.events().is_empty());
    }

    #[gpui::test]
    fn restores_native_slider_across_hundreds_of_steps(cx: &mut TestAppContext) {
        check_slider_range(cx, 1000., 1., 500.);
    }

    #[gpui::test]
    fn restores_native_slider_with_fractional_steps(cx: &mut TestAppContext) {
        check_slider_range(cx, 1., 0.1, 0.5);
    }

    #[gpui::test]
    fn native_slider_stops_at_last_reachable_step(cx: &mut TestAppContext) {
        use crate::{number::StepRange, slider::SliderBinding};

        let range = StepRange::new(0., 10., 3.).unwrap();
        let mut view = mount(cx, |_, cx| SliderBinding::sample("Volume", range, 6., cx));
        view.keys("tab right right");
        assert_eq!(view.read(|slider, _, _| slider.get_value().as_ref()[0]), 9.);
        view.keys("end");
        assert_eq!(view.read(|slider, _, _| slider.get_value().as_ref()[0]), 9.);
        check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
            let mut node = PatternNode::new("slider", Role::Slider);
            node.name = "Volume".into();
            node.focus = Some(slider.focus_handle(app));
            node.range = Some((0., 10., slider.get_value().as_ref()[0]));
            PatternSnapshot {
                nodes: vec![node],
                ..Default::default()
            }
        })
        .unwrap();
        assert_eq!(view.read(|slider, _, _| slider.get_value().as_ref()[0]), 9.);
    }

    #[gpui::test]
    fn tab_moves_from_an_outer_control_into_native_tabs(cx: &mut TestAppContext) {
        use gpui::AppContext;

        struct TabsPage(FocusHandle, Entity<SettingsTabs>);

        impl Render for TabsPage {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(div().id("before").track_focus(&self.0))
                    .child(self.1.clone())
            }
        }

        let mut view = mount(cx, |window, cx| {
            let before = cx.focus_handle().tab_stop(true);
            before.focus(window, cx);
            let tabs = cx.new(|cx| SettingsTabs::new(&["Account"], Default::default(), cx));
            TabsPage(before, tabs)
        });
        assert!(view.read(|page, window, _| page.0.is_focused(window)));
        view.keys("tab");
        assert!(view.read(|page, window, app| page.1.read(app).focused_index(window) == Some(0)));
    }

    #[gpui::test]
    fn dispatches_native_tabs_with_keyboard_and_mouse_change_details(cx: &mut TestAppContext) {
        use crate::kernel::ChangeSource;
        let changes = Rc::new(RefCell::new(Vec::new()));
        let record = changes.clone();
        let mut view = mount(cx, |_, cx| {
            let names = &["Account", "Password"];
            SettingsTabs::new(
                names,
                TabsOptions {
                    on_value_change: Some(Rc::new(move |value, details, _, _| {
                        record.borrow_mut().push((
                            names
                                .iter()
                                .position(|&name| Some(name) == value.as_deref()),
                            details.interaction.reason,
                            details.interaction.source,
                        ));
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        view.keys("tab");
        assert_eq!(
            view.read(|tabs, window, _| tabs.focused_index(window)),
            Some(0)
        );
        view.keys("right");
        assert_eq!(view.read(|tabs, _, _| tabs.selected()), Some(1));
        assert_eq!(
            changes.borrow().last(),
            Some(&(
                Some(1),
                TabsValueChangeReason::ListNavigation,
                ChangeSource::Keyboard
            ))
        );
        assert!(view.part("password-panel").is_some());
        assert!(view.part("account-panel").is_none());

        let width = view.read(|_, window, _| window.viewport_size().width);
        view.click(point(width / 4., px(16.)), Modifiers::default());
        assert_eq!(view.read(|tabs, _, _| tabs.selected()), Some(0));
        assert_eq!(
            changes.borrow().last(),
            Some(&(
                Some(0),
                TabsValueChangeReason::ItemPress,
                ChangeSource::Mouse
            ))
        );
    }

    #[gpui::test]
    fn native_listbox_checks_single_and_multiple_selection_and_typeahead(cx: &mut TestAppContext) {
        use crate::listbox::{
            Listbox, ListboxController, ListboxItem, ListboxOptions, ListboxValue,
            create_listbox_controller,
        };
        const LABELS: [&str; 3] = ["Apple", "Apricot", "Banana"];
        struct Fruit {
            controller: ListboxController,
            multiple: bool,
            changes: Rc<RefCell<Vec<ListboxValue>>>,
        }
        impl Render for Fruit {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let changes = self.changes.clone();
                let mut options = ListboxOptions::default().on_value_change(move |value, _| {
                    changes.borrow_mut().push(value.clone());
                });
                options.multiple = self.multiple;
                options.default_value = Some(if self.multiple {
                    ListboxValue::Multiple(vec!["Apple".into()])
                } else {
                    ListboxValue::Single(Some("Apple".into()))
                });
                Listbox::with_options(options)
                    .id("native-fruit-list")
                    .aria_label("Fruit")
                    .virtual_focus(!self.multiple)
                    .controller(self.controller.clone())
                    .children(LABELS.map(|label| ListboxItem::new(label).child(label)))
            }
        }
        for multiple in [false, true] {
            let controller = create_listbox_controller();
            let changes = Rc::new(RefCell::new(Vec::new()));
            let mut view = mount(cx, |_, _| Fruit {
                multiple,
                controller: controller.clone(),
                changes: changes.clone(),
            });
            if multiple {
                view.keys("tab b space");
                assert_eq!(
                    controller.get_value(),
                    Some(ListboxValue::Multiple(vec![
                        "Apple".into(),
                        "Banana".into()
                    ]))
                );
                view.keys("space");
                assert_eq!(
                    controller.get_value(),
                    Some(ListboxValue::Multiple(vec!["Apple".into()]))
                );
                continue;
            }
            let result = check_pattern(&mut view, Pattern::Listbox, |list, _, _| {
                let current = list.controller.get_value().and_then(|value| match value {
                    ListboxValue::Single(Some(value)) => value.get::<gpui::SharedString>().cloned(),
                    _ => None,
                });
                let highlighted = list
                    .controller
                    .get_highlighted()
                    .and_then(|value| value.get::<gpui::SharedString>().cloned());
                let mut root = PatternNode::new("fruit", Role::ListBox);
                root.name = "Fruit".into();
                root.focus = list.controller.root_focus();
                root.tab_stop = true;
                root.active_descendant = highlighted.map(|key| key.to_string());
                let nodes = std::iter::once(root)
                    .chain(LABELS.into_iter().map(|label| {
                        let mut part = PatternNode::new(label, Role::ListBoxOption);
                        part.focus = list.controller.item_focus(label);
                        part.name = label.into();
                        part.parent = Some("fruit".into());
                        part.selected = Some(current.as_deref() == Some(label));
                        part
                    }))
                    .collect();
                PatternSnapshot {
                    nodes,
                    orientation: Orientation::Vertical,
                    ..Default::default()
                }
            });
            result.unwrap();
            assert_eq!(
                controller.get_value(),
                Some(ListboxValue::Single(Some("Apple".into())))
            );
            assert!(
                changes
                    .borrow()
                    .contains(&ListboxValue::Single(Some("Banana".into())))
            );
        }
    }

    #[gpui::test]
    fn diagnoses_composite_navigation_into_hidden_subtree_and_missing_typeahead(
        cx: &mut TestAppContext,
    ) {
        let mut view = mount(cx, |_, cx| ListFixture {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            home: true,
            end: true,
            arrows: true,
            hidden_middle: false,
        });
        let hidden = check_pattern(&mut view, Pattern::Listbox, |list, w, a| {
            let mut snapshot = list.snapshot(w, a);
            let mut group = PatternNode::new("hidden", Role::Group);
            group.parent = Some("options".into());
            group.visible = false;
            snapshot.nodes[2].parent = Some("hidden".into());
            snapshot.nodes.push(group);
            snapshot
        })
        .unwrap_err();
        assert!(hidden.to_string().contains("lost accessible focus on down"));

        let typeahead = check_pattern(&mut view, Pattern::Listbox, |list, w, a| {
            let mut snapshot = list.snapshot(w, a);
            snapshot.nodes[3].name = "Zebra".into();
            snapshot
        })
        .unwrap_err();
        assert!(
            typeahead
                .to_string()
                .contains("typing 'z' should move focus to 2")
        );
    }

    #[gpui::test]
    fn checks_native_toolbar_roving_focus_and_direction(cx: &mut TestAppContext) {
        use crate::toolbar::{Toolbar, ToolbarButton};

        const LABELS: [&str; 3] = ["Bold", "Italic", "Underline"];

        struct FormatToolbar(bool);
        impl Render for FormatToolbar {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Toolbar::new().aria_label("Format").rtl(self.0).children(
                    LABELS
                        .into_iter()
                        .map(|name| ToolbarButton::new().key(name).child(name)),
                )
            }
        }

        let labels = LABELS;
        let mut view = mount(cx, |_, _| FormatToolbar(false));
        view.keys("tab");
        let first = view.read(|_, window, app| window.focused(app).unwrap());
        view.keys("right");
        let second = view.read(|_, window, app| window.focused(app).unwrap());
        view.keys("right");
        let third = view.read(|_, window, app| window.focused(app).unwrap());
        assert_ne!(first, second);
        assert_ne!(second, third);
        view.keys("home");
        let handles = [first, second, third];
        check_pattern(&mut view, Pattern::Toolbar, |_, _, _| {
            let mut root = PatternNode::new("toolbar", Role::Toolbar);
            root.name = "Format".into();
            let nodes = std::iter::once(root)
                .chain(labels.into_iter().zip(&handles).enumerate().map(
                    |(index, (label, handle))| {
                        let mut part = PatternNode::new(label, Role::Button);
                        part.name = label.into();
                        part.parent = Some("toolbar".into());
                        part.focus = Some(handle.clone());
                        part.tab_stop = index == 0;
                        part
                    },
                ))
                .collect();
            PatternSnapshot {
                nodes,
                ..Default::default()
            }
        })
        .unwrap();
        drop(view);

        let entry = std::cell::RefCell::new(None);
        let new_mount = std::cell::Cell::new(false);
        check_direction(
            cx,
            |direction, _, _| {
                new_mount.set(true);
                FormatToolbar(direction == Direction::Rtl)
            },
            |_, window, app| {
                let focused = window.focused(app);
                if new_mount.replace(false) {
                    entry.replace(focused.clone());
                }
                DirectionOutcome {
                    focus: focused.as_ref().map(|handle| {
                        if Some(handle) == entry.borrow().as_ref() {
                            "entry"
                        } else {
                            "command"
                        }
                        .into()
                    }),
                    state: json!({}),
                }
            },
        )
        .unwrap();
    }

    #[gpui::test]
    fn compares_alignment_values_and_generated_state_ids(cx: &mut TestAppContext) {
        let next_id = std::cell::Cell::new(0);
        check_direction(cx, |dir, _, cx| {
            next_id.set(next_id.get() + 1);
            Fixture::new(cx, dir, true)
        }, |view, window, _| DirectionOutcome {
            focus: view.focus.is_focused(window).then(|| "alignment".into()),
            state: json!({
                "tabStop": format!("mount-{}-alignment", next_id.get()),
                "align": if view.position > 0 { "right" } else if view.position < 0 { "left" } else { "center" }
            }),
        }).unwrap();
        let error = check_direction(cx, |dir, _, cx| Fixture::new(cx, dir, false), |view, window, _| {
            DirectionOutcome {
                focus: view.focus.is_focused(window).then(|| "alignment".into()),
                state: json!({"align": if view.position > 0 { "right" } else if view.position < 0 { "left" } else { "center" }}),
            }
        }).unwrap_err();
        assert!(error.to_string().contains(
            r#"leaves state {"align":"right"}, but left in RTL leaves state {"align":"left"}"#
        ));
        assert!(cx.read(|app| app.windows().is_empty()));
    }

    #[gpui::test]
    fn checks_native_tree_branches_typeahead_and_hidden_descendants(cx: &mut TestAppContext) {
        use crate::tree::{
            Tree, TreeController, TreeGroup, TreeGroupProps, TreeItem, TreeItemProps, TreeOptions,
            create_tree_controller,
        };

        struct Files(TreeOptions, TreeController);

        impl Render for Files {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let item = |value: &'static str, label: &'static str, branch| {
                    TreeItem::with_props(TreeItemProps {
                        value: value.into(),
                        label: Some(label.into()),
                        branch,
                        ..Default::default()
                    })
                    .child(label)
                };
                Tree::with_options(self.0.clone())
                    .id("native-files-pattern")
                    .aria_label("Files")
                    .child(
                        item("src", "Source", true).child(
                            TreeGroup::with_props(TreeGroupProps::default())
                                .child(item("index", "Index", false)),
                        ),
                    )
                    .child(item("docs", "Docs", false))
                    .child(item("readme", "Readme", false))
            }
        }

        let parts = [
            ("src", "Source", None, true),
            ("index", "Index", Some("src"), false),
            ("docs", "Docs", None, false),
            ("readme", "Readme", None, false),
        ];
        for rtl in [false, true] {
            let controller = create_tree_controller();
            let expanded = Rc::new(RefCell::new(Vec::new()));
            let recorded_expansions = expanded.clone();
            let highlighted = Rc::new(RefCell::new(Vec::new()));
            let recorded_highlights = highlighted.clone();
            let leaf = |value: &'static str, label: &'static str| crate::lists::TreeItemData {
                value: value.into(),
                label: label.into(),
                ..Default::default()
            };
            let items = vec![
                crate::lists::TreeItemData {
                    children: Some(vec![leaf("index", "Index")]),
                    ..leaf("src", "Source")
                },
                leaf("docs", "Docs"),
                leaf("readme", "Readme"),
            ];
            let mut view = mount(cx, |_, _| {
                Files(
                    TreeOptions {
                        rtl,
                        items,
                        controller: Some(controller.clone()),
                        on_expanded_change: Some(Rc::new(move |keys, _, _, _| {
                            recorded_expansions.borrow_mut().push(keys.to_vec());
                        })),
                        on_highlight: Some(Rc::new(move |key, _, _, _| {
                            recorded_highlights.borrow_mut().push(key.clone());
                        })),
                        ..Default::default()
                    },
                    controller,
                )
            });
            let project = |tree: &Files, _: &Window, _: &App| {
                let mut root = PatternNode::new("tree", Role::Tree);
                root.name = "Files".into();
                let open = tree.1.is_expanded(&"src".into());
                let mut group = PatternNode::new("src-children", Role::Group);
                group.parent = Some("src".into());
                group.visible = open;
                let mut nodes = vec![root, group];
                nodes.extend(parts.map(|(key, label, parent, branch)| {
                    let mut item = PatternNode::new(key, Role::TreeItem);
                    item.name = label.into();
                    item.focus = tree.1.item_focus(key);
                    item.tab_stop = key == "src";
                    item.parent = Some(
                        if parent.is_some() {
                            "src-children"
                        } else {
                            "tree"
                        }
                        .into(),
                    );
                    item.expanded = branch.then_some(open);
                    item
                }));
                PatternSnapshot {
                    nodes,
                    orientation: Orientation::Vertical,
                    direction: if rtl { Direction::Rtl } else { Direction::Ltr },
                }
            };
            check_pattern(&mut view, Pattern::Tree, project).unwrap();
            assert!(expanded.borrow().contains(&vec!["src".into()]));
            assert!(highlighted.borrow().contains(&"index".into()));
            assert!(view.read(|tree, _, _| tree.1.get_expanded().is_empty()));

            let error = check_pattern(&mut view, Pattern::Tree, |tree, window, app| {
                let mut projection = project(tree, window, app);
                projection.nodes[2].expanded = None;
                projection
            })
            .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("src has child items but no expanded state")
            );
        }
    }

    #[gpui::test]
    fn horizontal_playlist_roves_before_pickup_in_both_directions(cx: &mut TestAppContext) {
        use crate::{
            drag_and_drop::{
                MoveKeyResult, Reorder, ReorderOptions, ReorderOrientation, create_reorder,
            },
            focus::{
                RovingFocus, RovingFocusKey, RovingFocusOptions, create_roving_focus, spatial_move,
            },
            kernel::{Parts, commit},
        };

        struct Playlist {
            rtl: bool,
            _bindings: Vec<Subscription>,
            roving: RovingFocus<()>,
            reorder: Reorder,
        }

        impl Render for Playlist {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .flex()
                    .when(self.rtl, |row| row.flex_row_reverse())
                    .children(self.roving.items().into_iter().map(|item| {
                        let tab_stop = self.roving.tab_index(&item) == 0;
                        let measured = item.el;
                        let key = item.key;
                        let focus = measured.focus().clone().tab_stop(tab_stop);
                        div()
                            .on_children_prepainted(move |bounds, _, _| {
                                measured.measure(bounds[0]);
                            })
                            .child(
                                div()
                                    .w(px(100.))
                                    .h(px(40.))
                                    .track_focus(&focus)
                                    .child(key.clone())
                                    .on_key_down(cx.listener(move |view, event, window, cx| {
                                        let result = view.reorder.keydown(event, &key, view.rtl);
                                        result.apply(window, cx);
                                        if result == MoveKeyResult::Unhandled {
                                            view.roving
                                                .keydown(event, &focus, view.rtl, window, cx);
                                        }
                                    })),
                            )
                    }))
            }
        }

        check_direction(
            cx,
            |direction, window, cx| {
                let stop = Rc::new(RefCell::new(None));
                let read = stop.clone();
                let mut options = RovingFocusOptions::new(
                    "item",
                    RovingFocusKey {
                        get: Rc::new(move || read.borrow().clone()),
                        set: Rc::new(move |key| *stop.borrow_mut() = key),
                    },
                );
                options.orientation = Some(Rc::new(|| crate::navigation::Orientation::Horizontal));
                options.r#move = Some(Rc::new(spatial_move(None)));
                let roving = create_roving_focus(options);
                let parts = Parts::default();
                let labels = ["intro", "verse", "chorus"];
                let bindings = labels
                    .into_iter()
                    .map(|name| {
                        let part = parts.ensure("item", &name.into(), cx);
                        commit(&part, Rc::new(()));
                        roving.bind(part, window, cx)
                    })
                    .collect();
                let reorder = create_reorder(
                    labels.map(String::from).into(),
                    ReorderOptions {
                        orientation: Some(Box::new(|| ReorderOrientation::Horizontal)),
                        ..Default::default()
                    },
                );
                Playlist {
                    rtl: direction == Direction::Rtl,
                    _bindings: bindings,
                    roving,
                    reorder,
                }
            },
            |list, window, _| DirectionOutcome {
                focus: list
                    .roving
                    .items()
                    .into_iter()
                    .find(|item| item.el.focus().is_focused(window))
                    .map(|item| item.key.to_string()),
                state: json!(list.reorder.committed()),
            },
        )
        .unwrap();
    }

    struct PlaylistFixture {
        reorder: Rc<RefCell<crate::drag_and_drop::Reorder>>,
        drag: crate::drag_and_drop::DragBinding,
        first: FocusHandle,
        direction: Direction,
    }

    impl Render for PlaylistFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.drag.listener()).children(
                ["Intro", "Verse", "Chorus"].into_iter().map(|label| {
                    let row = div()
                        .id(label)
                        .debug_selector(move || label.into())
                        .w(px(120.))
                        .h(px(32.))
                        .child(label);
                    match label {
                        "Intro" => row.track_focus(&self.first).on_key_down(cx.listener(
                            |this, event, window, cx| {
                                this.reorder
                                    .borrow_mut()
                                    .keydown(event, "Intro", this.direction == Direction::Rtl)
                                    .apply(window, cx);
                            },
                        )),
                        "Chorus" => self.drag.handle(row),
                        _ => row,
                    }
                }),
            )
        }
    }

    #[gpui::test]
    fn reorders_playlist_with_native_keyboard_and_pointer_dispatch(cx: &mut TestAppContext) {
        use crate::drag_and_drop::{
            BindDragOptions, DragEnd, ReorderOptions, ReorderOrientation, ReorderReason,
            create_reorder, reorder_message, test_drag,
        };
        use gpui::{Bounds, size};

        let labels = ["Intro", "Verse", "Chorus"];
        for (pointer, orientation, direction, keys) in [
            (
                false,
                ReorderOrientation::Vertical,
                Direction::Ltr,
                "tab space down space",
            ),
            (
                false,
                ReorderOrientation::Horizontal,
                Direction::Ltr,
                "tab space right space",
            ),
            (
                false,
                ReorderOrientation::Horizontal,
                Direction::Rtl,
                "tab space left space",
            ),
            (true, ReorderOrientation::Vertical, Direction::Ltr, ""),
        ] {
            let changes = Rc::new(RefCell::new(Vec::new()));
            let announced = Rc::new(RefCell::new(Vec::new()));
            let record_change = changes.clone();
            let record_announcement = announced.clone();
            let reorder = Rc::new(RefCell::new(create_reorder(
                labels.map(String::from).into(),
                ReorderOptions {
                    orientation: Some(Box::new(move || orientation)),
                    set: Some(Box::new(move |order, change| {
                        record_change
                            .borrow_mut()
                            .push((order.to_vec(), change.reason));
                        true
                    })),
                    announce: Some(Box::new(move |message| {
                        record_announcement
                            .borrow_mut()
                            .push(reorder_message(&message));
                    })),
                    ..Default::default()
                },
            )));
            let start = reorder.clone();
            let step = reorder.clone();
            let end = reorder.clone();
            let drag = test_drag(
                BindDragOptions {
                    threshold: px(6.),
                    cancel_on_escape: true,
                    lock: true,
                    ..Default::default()
                },
                move |_, _, _| start.borrow_mut().grab_pointer("Chorus"),
                move |sample, _, _| {
                    let bounds = labels.into_iter().enumerate().map(|(index, label)| {
                        (
                            label,
                            Bounds::new(
                                point(px(0.), px(32. * index as f32)),
                                size(px(120.), px(32.)),
                            ),
                        )
                    });
                    step.borrow_mut().pointer_position(
                        gpui::point(sample.x, sample.y),
                        false,
                        bounds,
                    );
                },
                move |reason, _, _| match reason {
                    DragEnd::Released(_, event) => {
                        end.borrow_mut().drop_pointer(event);
                    }
                    DragEnd::Canceled(..) => {
                        end.borrow_mut().cancel();
                    }
                },
            );
            let mut view = mount(cx, |_, cx| PlaylistFixture {
                reorder: reorder.clone(),
                drag,
                first: cx.focus_handle().tab_stop(true),
                direction,
            });
            let expected = if pointer {
                let from = view.part("Chorus").unwrap();
                let to = view.part("Intro").unwrap();
                view.drag(from, to, Modifiers::default());
                (["Chorus", "Intro", "Verse"], ReorderReason::Drag)
            } else {
                view.keys(keys);
                assert_eq!(
                    announced.borrow().last().unwrap(),
                    "Dropped Intro at position 2 of 3."
                );
                (["Verse", "Intro", "Chorus"], ReorderReason::MoveKey)
            };
            assert_eq!(reorder.borrow().committed(), expected.0);
            assert_eq!(
                *changes.borrow(),
                [(expected.0.map(String::from).to_vec(), expected.1)]
            );
        }
    }

    #[gpui::test]
    fn dialog_probes_tab_boundaries_and_reports_stalled_focus(cx: &mut TestAppContext) {
        struct DialogFixture {
            open: bool,
            stall: bool,
            modal: bool,
            handles: [FocusHandle; 3],
        }

        impl Render for DialogFixture {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(
                        div()
                            .id("outside")
                            .role(Role::Button)
                            .aria_label("After")
                            .track_focus(&self.handles[2]),
                    )
                    .when(self.open, |root| {
                        root.child(
                            div()
                                .id("box")
                                .role(Role::Dialog)
                                .aria_label("Box")
                                .on_key_down(cx.listener(
                                    |this, event: &KeyDownEvent, window, cx| {
                                        match event.keystroke.key.as_str() {
                                            "tab" if this.stall => {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            }
                                            "escape" => {
                                                this.open = false;
                                                cx.notify();
                                            }
                                            _ => {}
                                        }
                                    },
                                ))
                                .children(["one", "two"].into_iter().zip(&self.handles).map(
                                    |(id, handle)| {
                                        div()
                                            .id(id)
                                            .role(Role::Button)
                                            .aria_label(id)
                                            .track_focus(handle)
                                    },
                                )),
                        )
                    })
            }
        }

        for (modal, stall, expected) in [
            (
                true,
                true,
                vec![
                    "box kept focus on one on tab",
                    "box kept focus on one on shift-tab",
                ],
            ),
            (
                true,
                false,
                vec![
                    "box lost modal focus on tab",
                    "box lost modal focus on shift-tab",
                ],
            ),
            (false, false, vec![]),
        ] {
            let mut view = mount(cx, |window, cx| {
                let handles = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
                handles[0].focus(window, cx);
                DialogFixture {
                    open: true,
                    stall,
                    modal,
                    handles,
                }
            });
            let result = check_pattern(&mut view, Pattern::Dialog, |fixture, _, _| {
                let mut dialog = PatternNode::new("box", Role::Dialog);
                dialog.name = "Box".into();
                dialog.modal = fixture.modal;
                dialog.visible = fixture.open;
                let nodes = std::iter::once(dialog)
                    .chain(
                        ["one", "two", "outside"]
                            .into_iter()
                            .zip(&fixture.handles)
                            .map(|(id, handle)| {
                                let mut part = PatternNode::new(id, Role::Button);
                                part.name = id.into();
                                part.focus = Some(handle.clone());
                                part.tab_stop = true;
                                part.parent = (id != "outside").then(|| "box".into());
                                part
                            }),
                    )
                    .collect();
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            });
            if expected.is_empty() {
                result.unwrap();
            } else {
                assert_eq!(result.unwrap_err().problems(), expected);
            }
            assert!(!view.read(|fixture, _, _| fixture.open));
        }
    }

    #[gpui::test]
    fn checks_native_disclosure_enter_space_and_accessible_name(cx: &mut TestAppContext) {
        use crate::basic::{Collapsible, CollapsibleChanged};

        for name in ["Details", ""] {
            let mut view = mount(cx, |_, cx| Collapsible::new(name, false, |_, _| div(), cx));
            let events = view.record::<CollapsibleChanged>();
            let outcome = check_pattern(&mut view, Pattern::Disclosure, |disclosure, _, app| {
                let mut trigger = PatternNode::new("details", Role::DisclosureTriangle);
                trigger.name = name.into();
                trigger.expanded = Some(disclosure.is_open());
                trigger.controls.push("details-panel".into());
                trigger.focus = Some(disclosure.focus_handle(app));
                let mut panel = PatternNode::new("details-panel", Role::Group);
                panel.visible = disclosure.is_open();
                PatternSnapshot {
                    nodes: vec![trigger, panel],
                    ..Default::default()
                }
            });
            if name.is_empty() {
                assert_eq!(
                    outcome.unwrap_err().problems(),
                    ["details (DisclosureTriangle) needs an accessible name"]
                );
            } else {
                outcome.unwrap();
            }
            assert_eq!(
                events.events(),
                [true, false, true, false].map(CollapsibleChanged)
            );
            assert!(!view.read(|disclosure, _, _| disclosure.is_open()));
        }
    }

    #[gpui::test]
    fn checks_native_menu_keyboard_open_escape_reopen_and_activation(cx: &mut TestAppContext) {
        use crate::kernel::ChangeSource;
        use crate::menus::{Menu, MenuEntry, MenuItem, MenuOpenChanged, MenuSelection, MenuSource};
        let labels = ["Copy", "Delete", "Export"];
        let sources = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount(cx, |window, cx| {
            let observed = sources.clone();
            Menu::new(
                "Actions",
                labels
                    .into_iter()
                    .map(|label| MenuEntry::Item(MenuItem::action(label, label)))
                    .collect(),
                window,
                cx,
            )
            .on_open_change(move |open, details| {
                if open {
                    observed.borrow_mut().push(details.source);
                }
            })
        });
        let opening = view.record::<MenuOpenChanged>();
        let selected = view.record::<MenuSelection>();
        view.keys("tab enter");
        assert_eq!(*sources.borrow(), [ChangeSource::Keyboard]);
        assert_eq!(opening.events(), [MenuOpenChanged(Some("Actions".into()))]);
        check_pattern(&mut view, Pattern::Menu, |menu, _, app| {
            let open = menu.value().is_some();
            let mut trigger = PatternNode::new("trigger", Role::Button);
            trigger.name = "Actions".into();
            trigger.expanded = Some(open);
            trigger.controls.push("menu".into());
            trigger.focus = (!open).then(|| menu.focus_handle(app));
            trigger.tab_stop = true;
            let mut popup = PatternNode::new("menu", Role::Menu);
            popup.visible = open;
            popup.focus = open.then(|| menu.focus_handle(app));
            popup.active_descendant = menu.highlighted().map(|item| item.value.to_string());
            let mut nodes = vec![trigger, popup];
            nodes.extend(labels.iter().map(|label| {
                let mut item = PatternNode::new(*label, Role::MenuItem);
                item.name = (*label).into();
                item.parent = Some("menu".into());
                item
            }));
            PatternSnapshot {
                nodes,
                orientation: Orientation::Vertical,
                ..Default::default()
            }
        })
        .unwrap();
        assert_eq!(selected.events().len(), 1);
        assert_eq!(selected.events()[0].source, MenuSource::Keyboard);
        assert_eq!(selected.events()[0].path.last().unwrap().as_ref(), "Copy");
        assert!(view.read(|menu, _, _| menu.value().is_some()));
    }

    struct ComboFixture {
        focus: FocusHandle,
        open: bool,
        active: Option<usize>,
        controls_popup: bool,
        close_popup: bool,
    }

    impl ComboFixture {
        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut control = PatternNode::new("input", Role::EditableComboBox);
            control.name = "Fruit".into();
            control.expanded = Some(self.open);
            control.focus = Some(self.focus.clone());
            control.tab_stop = true;
            if self.controls_popup {
                control.controls.push("popup".into());
            }
            control.active_descendant = self.active.map(|index| format!("fruit-{index}"));
            let mut popup = PatternNode::new("popup", Role::ListBox);
            popup.visible = self.open;
            popup.name = "Suggestions".into();
            let mut nodes = vec![control, popup];
            nodes.extend(["Apple", "Banana", "Cherry"].into_iter().enumerate().map(
                |(index, label)| {
                    let mut part = PatternNode::new(format!("fruit-{index}"), Role::ListBoxOption);
                    part.name = label.into();
                    part.parent = Some("popup".into());
                    part.selected = Some(false);
                    part
                },
            ));
            PatternSnapshot {
                nodes,
                orientation: Orientation::Vertical,
                ..Default::default()
            }
        }
    }

    impl Render for ComboFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    div()
                        .id("input")
                        .role(Role::EditableComboBox)
                        .aria_label("Fruit")
                        .aria_expanded(self.open)
                        .track_focus(&self.focus)
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            match event.keystroke.key.as_str() {
                                "down" => {
                                    this.open = true;
                                    this.active =
                                        Some(this.active.map_or(0, |index| (index + 1).min(2)));
                                }
                                "up" if this.open => {
                                    this.active = this.active.map(|index| index.saturating_sub(1))
                                }
                                "home" | "a" if this.open => this.active = Some(0),
                                "b" if this.open => this.active = Some(1),
                                "end" | "c" if this.open => this.active = Some(2),
                                "escape" if this.close_popup => {
                                    this.open = false;
                                    this.active = None;
                                }
                                _ => return,
                            }
                            cx.notify();
                        })),
                )
                .when(self.open, |root| {
                    root.child(
                        div()
                            .id("popup")
                            .role(Role::ListBox)
                            .aria_label("Suggestions")
                            .children(["Apple", "Banana", "Cherry"].map(|name| {
                                div()
                                    .id(name)
                                    .role(Role::ListBoxOption)
                                    .aria_label(name)
                                    .aria_selected(false)
                            })),
                    )
                })
        }
    }

    #[gpui::test]
    fn checks_open_listbox_with_only_its_combobox_as_tab_stop(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| ComboFixture {
            focus: cx.focus_handle().tab_stop(true),
            open: true,
            active: Some(0),
            controls_popup: true,
            close_popup: true,
        });
        check_pattern(&mut view, Pattern::Listbox, ComboFixture::snapshot).unwrap();
        assert_eq!(view.read(|combo, _, _| combo.active), Some(0));
    }

    #[gpui::test]
    fn checks_controlled_combobox_popup_and_restores_initial_open_state(cx: &mut TestAppContext) {
        for (open, owns, closes, expected) in [
            (false, true, true, None),
            (true, true, true, None),
            (false, false, true, Some("controlled popup")),
            (false, true, false, Some("remains open after Escape")),
        ] {
            let mut view = mount(cx, |_, cx| ComboFixture {
                focus: cx.focus_handle().tab_stop(true),
                open,
                active: open.then_some(0),
                controls_popup: owns,
                close_popup: closes,
            });
            let result = check_pattern(&mut view, Pattern::Combobox, ComboFixture::snapshot);
            if let Some(expected) = expected {
                assert!(result.unwrap_err().to_string().contains(expected));
            } else {
                result.unwrap();
                assert_eq!(view.read(|v, _, _| v.open), open);
                assert!(view.read(|_, w, a| w.focused(a).is_none()));
            }
        }
    }

    #[gpui::test]
    fn windowless_part_reads_and_fresh_render_comparison(cx: &mut TestAppContext) {
        use crate::{
            button::{ButtonApi, ButtonState},
            kernel::{BaseSlotProps, define_primitive, part_attrs, part_state},
        };
        let projections = cx
            .update(|cx| {
                check_server(|| {
                    let button = define_primitive::<ButtonApi>().create("save", Default::default());
                    let root = button
                        .part::<_, ButtonState>("root", BaseSlotProps::default(), Rc::new(()), cx)
                        .unwrap();
                    (part_attrs(&root).role, part_state(&root).pending)
                })
            })
            .unwrap();
        assert_eq!(projections, (Some(Role::Button), false));
        assert!(cx.read(|app| app.windows().is_empty()));
        let mut renders = 0;
        let mismatch = check_server(|| {
            renders += 1;
            renders
        })
        .unwrap_err();
        assert_eq!(mismatch.problems(), ["fresh renders differ: 1 versus 2"]);
    }
}
